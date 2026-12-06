// The files of one paired job, written by scripts/memory-external-run.mjs and read back by its
// `verify` (paired-verify.mjs): the frozen plan, written before any model call; one raw run per
// player and repeat; the per-repeat pair view and its HTML, both derived from the raw runs; and
// the receipt. One module owns their names and shapes, so the runner and the verifier cannot
// drift apart. docs/MEMORY-PAIRED-REPLAY.md describes the job.

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { pair, html } from '../../memory-pair.mjs';
import { byCodeUnit } from './metrics.mjs';

export const PLAN_SCHEMA = 'memory-pair-plan/v1';
export const CAP_RULE = 'appendix-b-utf8-prefix/v1';
// The unit the cap rule charges: real UTF-8 bytes of the rendered bullets, never tokens.
export const CAP_UNIT = 'utf8_bytes';
export const EXTERNAL_PLAYER = 'biocortex-ncm';

export const sha256 = (data) => createHash('sha256').update(data).digest('hex');

export function stable(value) {
  if (Array.isArray(value)) return value.map(stable);
  if (value && typeof value === 'object') {
    return Object.fromEntries(Object.keys(value).sort(byCodeUnit).map((k) => [k, stable(value[k])]));
  }
  return value;
}

export const stableKey = (value) => JSON.stringify(stable(value));

// The bytes a job file holds: a string as it is, anything else as indented JSON.
export function serialise(data) {
  return typeof data === 'string' ? data : `${JSON.stringify(data, null, 2)}\n`;
}

// Writes each file once (never over an existing one), private to the user, and returns the
// sha256 of the bytes written.
export function jobWriter(dir) {
  return (name, data) => {
    const bytes = serialise(data);
    fs.writeFileSync(path.join(dir, name), bytes, { mode: 0o600, flag: 'wx' });
    return sha256(bytes);
  };
}

// The code a paired job runs: both entry points, every module of the benchmark library except
// its tests, and the canonical records the runner reads (the methodology, the pairing policy,
// the pre-registration and the frozen holdout it pins).
const CODE_FILES = [
  '.ai/repo/benchmarks/memory/holdout/v1.json',
  '.ai/repo/benchmarks/memory/methodology.json',
  '.ai/repo/benchmarks/memory/paired-replay.json',
  '.ai/repo/benchmarks/memory/preregistration.json',
  'scripts/memory-external-run.mjs',
  'scripts/memory-pair.mjs',
];
const CODE_DIR = 'scripts/lib/memory-bench';

export function isCodeFile(file) {
  if (CODE_FILES.includes(file)) return true;
  return path.posix.dirname(file) === CODE_DIR && file.endsWith('.mjs')
    && !/\.(test|e2e)\.mjs$/.test(file);
}

// The sha256 of every code file and one digest over them, read from the working tree, or from
// the git objects of `rev` when one is given (the verifier recomputes it that way).
export function codeDigest(root, rev = null) {
  const files = {};
  const sources = rev ? blobsAt(root, rev)
    : [...CODE_FILES, ...fs.readdirSync(path.join(root, CODE_DIR)).map((f) => `${CODE_DIR}/${f}`)]
      .filter((f) => isCodeFile(f) && fs.existsSync(path.join(root, f)))
      .map((f) => [f, fs.readFileSync(path.join(root, f))]);
  for (const [file, bytes] of sources.sort(([a], [b]) => byCodeUnit(a, b))) files[file] = sha256(bytes);
  const digest = sha256(Object.entries(files).map(([file, h]) => `${h}  ${file}\n`).join(''));
  return { sha256: digest, files };
}

// [path, bytes] of every code file at `rev`, in two git processes whatever their number.
function blobsAt(root, rev) {
  const git = (args, input) => execFileSync('git', ['-C', root, ...args],
    { input, stdio: [input ? 'pipe' : 'ignore', 'pipe', 'ignore'], maxBuffer: 256 * 1024 * 1024 });
  const entries = git(['ls-tree', '-r', '-z', rev, '--', ...CODE_FILES, CODE_DIR]).toString('utf8')
    .split('\0').filter(Boolean).map((line) => {
      const [meta, file] = line.split('\t');
      return { file, oid: meta.split(' ')[2] };
    }).filter((e) => isCodeFile(e.file));
  if (!entries.length) return [];
  const batch = git(['cat-file', '--batch'], `${entries.map((e) => e.oid).join('\n')}\n`);
  const out = [];
  let at = 0;
  for (const e of entries) {
    const eol = batch.indexOf(0x0a, at);
    const size = Number(batch.subarray(at, eol).toString('utf8').split(' ')[2]);
    out.push([e.file, batch.subarray(eol + 1, eol + 1 + size)]);
    at = eol + 1 + size + 1;
  }
  return out;
}

// A read's identity as the plan freezes it: where it is in the chronology, and hashes of its
// question and reference rather than the text.
export function questionOf(read) {
  return {
    scenario: read.scenario,
    index: read.index,
    after_write: read.after_write,
    query_sha256: sha256(read.query),
    label_sha256: sha256(read.label ?? ''),
  };
}

// Every planned read of the selected scenarios, numbered the way run.mjs replays them: the
// setup write is not counted, each write action advances the chronology by one.
export function planQuestions(scenarios) {
  const questions = [];
  for (const scenario of scenarios) {
    let seq = 0;
    let index = 0;
    for (const action of scenario.actions) {
      if (action.op === 'write') {
        seq += 1;
        continue;
      }
      index += 1;
      questions.push(questionOf({ scenario: scenario.id, index, after_write: seq,
        query: action.query, label: action.label }));
    }
  }
  return questions;
}

// The plan the runner freezes before its first model call. The keys of the first plans keep
// their order and meaning; the inventory, code, players and budget follow them, then the
// registered job the plan claims to be (null for an exploratory job, preregistration.mjs).
export function freezePlan(p) {
  return {
    schema: PLAN_SCHEMA,
    op: p.op,
    suite: p.suite,
    scope: p.scope,
    repeats: p.repeats,
    bytes: p.op === 'pair' ? p.bytes : null,
    rule: p.op === 'pair' ? CAP_RULE : null,
    native_candidate_adapter: p.op === 'pair' ? p.nativeAdapter : null,
    planned_model_calls: p.plannedCalls,
    max_transport_calls: p.budget.max_transport_calls,
    dataset: p.methodology.dataset.commit,
    methodology: p.methodology.version,
    models: p.methodology.models,
    prompts: p.prompts,
    runner: p.runner,
    dirty: p.dirty,
    external: p.external,
    external_launcher_sha256: p.launcherSha,
    config_sha256: p.configSha,
    native: p.native,
    unit: p.op === 'pair' ? CAP_UNIT : null,
    players: p.players,
    scenarios: p.scenarios.map((s) => ({ id: s.id, sha256: s.sha256 })),
    questions: p.questions,
    code: p.code,
    budget: p.budget,
    preregistration: p.preregistration ?? null,
    created: p.created,
  };
}

// The calls one plan makes per model: a synthesis and a judge call per read, side and repeat.
export function plannedCalls(plan) {
  const perModel = plan.questions.length * plan.repeats * plan.players.length;
  const calls = {};
  for (const model of [plan.models.synthesis, plan.models.judge]) {
    calls[model] = (calls[model] ?? 0) + perModel;
  }
  return calls;
}

export const playerFile = (repeat, name) => `${repeat}-${name}.json`;
export const pairFiles = (repeat) => [`pair-${repeat}.json`, `pair-${repeat}.html`];

// What every raw run of the job carries besides the record runSuite returns. A run of the
// frozen holdout names it beside the xmemory commit its prompts were read from.
export function stampRun(run, { methodology, planSha, repeat, bytes, holdout = null }) {
  run.dataset = { repository: methodology.dataset.repository, commit: methodology.dataset.commit };
  if (holdout) run.dataset.holdout = { file: holdout.file, sha256: holdout.sha256 };
  run.methodology_version = methodology.version;
  run.comparison = { plan_sha256: planSha, repeat, context_bytes: bytes, publishable: false };
  return run;
}

export function failuresOf(run) {
  return run.reads.filter((r) => r.error).length + run.writes.filter((w) => w.error).length;
}

// The pair view and its static HTML for one repeat, from the raw runs in the plan's order.
export function pairProjection(runs) {
  const view = pair(...runs);
  return { view, page: html(view) };
}

export function savePair(save, repeat, runs) {
  const { view, page } = pairProjection(runs);
  const [json, htmlFile] = pairFiles(repeat);
  save(json, view);
  save(htmlFile, page);
}

export function receiptOf({ planSha, records, calls, failures, budget }) {
  return { plan_sha256: planSha, records, calls, failures, public_ranking: false, budget };
}
