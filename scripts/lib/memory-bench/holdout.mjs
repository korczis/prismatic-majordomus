// The frozen holdout of the paired memory benchmark (.ai/repo/benchmarks/memory/holdout/): a
// small, versioned set of synthetic scenarios written for it alone. Every question carries its
// gold answer, the ids of the writes that establish it and one of the declared kinds. The
// parser accepts exactly the shape the file was written in and throws on anything else, as
// dataset.mjs does for the xmemory bundles; the loader also refuses a file whose sha256 or kind
// distribution is not the one the pre-registration pins, so an edited holdout never reaches a
// run. A new holdout is a new file and a new pre-registration version, never an edit.

import fs from 'node:fs';
import path from 'node:path';
import { sha256, stableKey } from './paired-job.mjs';

export const HOLDOUT_SCHEMA = 'memory-holdout/v1';
export const HOLDOUT_SUITE = 'holdout';

const TOP_KEYS = ['schema', 'id', 'version', 'frozen', 'provenance', 'licence', 'kinds', 'kind_meanings',
  'abstention_answer', 'scenarios'];
const SCENARIO_KEYS = ['id', 'domain', 'actions'];
const WRITE_KEYS = ['op', 'id', 'text'];
const READ_KEYS = ['op', 'kind', 'question', 'answer', 'source_ids'];

const isText = (v) => typeof v === 'string' && v.trim().length > 0;
const sameKeys = (o, keys) => o && typeof o === 'object' && !Array.isArray(o)
  && stableKey(Object.keys(o).sort()) === stableKey([...keys].sort());

function fail(file, where, what) {
  throw new Error(`holdout ${file}: ${where}: ${what}`);
}

function checkTop(h, file) {
  if (!sameKeys(h, TOP_KEYS)) fail(file, 'top level', `keys must be exactly ${TOP_KEYS.join(', ')}`);
  if (h.schema !== HOLDOUT_SCHEMA) fail(file, 'schema', `expected ${HOLDOUT_SCHEMA}, got ${h.schema}`);
  if (!Number.isSafeInteger(h.version) || h.version < 1) fail(file, 'version', 'a positive whole number');
  if (!Array.isArray(h.kinds) || !h.kinds.length || !h.kinds.every(isText) || new Set(h.kinds).size !== h.kinds.length) {
    fail(file, 'kinds', 'a non-empty list of distinct names');
  }
  if (!sameKeys(h.kind_meanings, h.kinds) || !Object.values(h.kind_meanings).every(isText)) {
    fail(file, 'kind_meanings', 'one meaning for every kind and no other');
  }
  if (!isText(h.abstention_answer)) fail(file, 'abstention_answer', 'a sentence');
  if (!Array.isArray(h.scenarios) || !h.scenarios.length) fail(file, 'scenarios', 'a non-empty list');
}

// One read: its kind is declared, its sources are writes made before it, and an abstention
// has the abstention answer and no source while every other kind has at least one.
function checkRead(a, where, h, written, file) {
  if (!sameKeys(a, READ_KEYS)) fail(file, where, `a read has exactly ${READ_KEYS.join(', ')}`);
  if (!h.kinds.includes(a.kind)) fail(file, where, `kind ${a.kind} is not declared`);
  if (!isText(a.question) || !isText(a.answer)) fail(file, where, 'question and answer are sentences');
  if (!Array.isArray(a.source_ids) || new Set(a.source_ids).size !== a.source_ids.length) {
    fail(file, where, 'source_ids is a list of distinct write ids');
  }
  for (const id of a.source_ids) {
    if (!written.has(id)) fail(file, where, `source ${id} is not a write made before the question`);
  }
  const abstains = a.kind === 'abstention';
  if (abstains && (a.answer !== h.abstention_answer || a.source_ids.length)) {
    fail(file, where, 'an abstention has the abstention answer and no gold source');
  }
  if (!abstains && (!a.source_ids.length || a.answer === h.abstention_answer)) {
    fail(file, where, 'a question that is not an abstention has a gold answer and at least one gold source');
  }
}

// One scenario of the file, in the shape dataset.mjs gives the xmemory scenarios (so the
// runner, the plan and the adapters take it unchanged), plus the gold of each read.
function scenarioOf(s, h, file) {
  const at = `scenario ${s?.id}`;
  if (!sameKeys(s, SCENARIO_KEYS) || !isText(s.id) || !isText(s.domain)) {
    fail(file, at, `a scenario has exactly ${SCENARIO_KEYS.join(', ')}`);
  }
  if (!Array.isArray(s.actions) || !s.actions.length) fail(file, at, 'actions is a non-empty list');
  const written = new Set();
  const actions = [];
  s.actions.forEach((a, i) => {
    const where = `${at}, action ${i + 1}`;
    if (a?.op === 'write') {
      if (!sameKeys(a, WRITE_KEYS) || !isText(a.text)) fail(file, where, `a write has exactly ${WRITE_KEYS.join(', ')}`);
      if (a.id !== `w${written.size + 1}`) fail(file, where, `writes are numbered w1, w2, ... in order; expected w${written.size + 1}, got ${a.id}`);
      written.add(a.id);
      actions.push({ op: 'write', id: a.id, query: a.text, categories: [] });
    } else if (a?.op === 'read') {
      checkRead(a, where, h, written, file);
      actions.push({ op: 'read', query: a.question, label: a.answer, categories: [a.kind], kind: a.kind,
        source_ids: a.source_ids, gold_seqs: a.source_ids.map((id) => Number(id.slice(1))) });
    } else {
      fail(file, where, `op ${a?.op} is neither write nor read`);
    }
  });
  if (!actions.some((a) => a.op === 'read')) fail(file, at, 'a scenario asks at least one question');
  return { id: s.id, domain: s.domain, file: `${file}#${s.id}`, sha256: sha256(stableKey(s)), setup: null,
    schema: null, actions };
}

// The holdout's bytes -> { file, sha256, record, scenarios }, or an error naming where the
// file leaves its shape.
export function parseHoldout(bytes, file) {
  let h;
  try {
    h = JSON.parse(bytes);
  } catch (e) {
    fail(file, 'JSON', e.message);
  }
  checkTop(h, file);
  const scenarios = h.scenarios.map((s) => scenarioOf(s, h, file));
  const ids = scenarios.map((s) => s.id);
  if (new Set(ids).size !== ids.length) fail(file, 'scenarios', 'scenario ids are distinct');
  return { file, sha256: sha256(bytes), record: h, scenarios };
}

// { kind: number of questions } in the order the file declares its kinds.
export function kindDistribution(holdout) {
  const counts = Object.fromEntries(holdout.record.kinds.map((k) => [k, 0]));
  for (const s of holdout.scenarios) for (const a of s.actions) if (a.op === 'read') counts[a.kind] += 1;
  return counts;
}

// What the holdout holds, measured: writes, reads, the UTF-8 bytes of the write texts and of
// their full history rendered as the synthesis prompt's bullets ('- ' + text, one per line),
// which is what the shared context cap charges.
export function volumeOf(scenarios) {
  const per = {};
  let writes = 0;
  let reads = 0;
  for (const s of scenarios) {
    const texts = s.actions.filter((a) => a.op === 'write').map((a) => a.query);
    const n = s.actions.length - texts.length;
    per[s.id] = { writes: texts.length, reads: n,
      write_bytes: texts.reduce((b, t) => b + Buffer.byteLength(t), 0),
      bullet_bytes: Buffer.byteLength(texts.map((t) => `- ${t}`).join('\n')) };
    writes += texts.length;
    reads += n;
  }
  return { scenarios: scenarios.length, writes, reads, per_scenario: per };
}

// Map 'scenario/index' -> { kind, seqs }: the gold sources of each planned read as write
// sequence numbers, numbered the way run.mjs replays the scenario (no setup write, w1 is 1).
export function goldOf(scenarios) {
  const gold = new Map();
  for (const s of scenarios) {
    let index = 0;
    for (const a of s.actions) {
      if (a.op !== 'read') continue;
      index += 1;
      gold.set(`${s.id}/${index}`, { kind: a.kind, seqs: a.gold_seqs });
    }
  }
  return gold;
}

// The holdout cohort the pre-registration declares, or null.
export function holdoutCohort(record) {
  return (record?.cohorts ?? []).find((c) => c.suite === HOLDOUT_SUITE) ?? null;
}

// The pinned holdout of a pre-registration, read from `root`: refused unless its bytes hash
// to the pinned sha256 and its kinds are distributed as declared.
export function loadHoldout(root, record) {
  const cohort = holdoutCohort(record);
  if (!cohort) throw new Error('holdout: the pre-registration declares no holdout cohort');
  let bytes;
  try {
    bytes = fs.readFileSync(path.join(root, cohort.source));
  } catch {
    throw new Error(`holdout: ${cohort.source} is missing`);
  }
  const got = sha256(bytes);
  if (got !== cohort.sha256) {
    throw new Error(`holdout: ${cohort.source} hashes to ${got}, the pre-registration pins ${cohort.sha256}; `
      + 'a frozen holdout is never edited, a new one is a new file and a new pre-registration version');
  }
  const holdout = parseHoldout(bytes, cohort.source);
  const kinds = kindDistribution(holdout);
  if (stableKey(kinds) !== stableKey(cohort.kinds)) {
    throw new Error(`holdout: kind distribution ${JSON.stringify(kinds)} is not the pre-registered ${JSON.stringify(cohort.kinds)}`);
  }
  return holdout;
}
