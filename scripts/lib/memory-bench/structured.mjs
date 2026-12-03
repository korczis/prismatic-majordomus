// The structured store in Majordomus: majordomus-structured-<budget>.
//
// A write is folded by a model into one state of typed objects, as the structured-store
// baseline folds it, and each object of that state is kept as a Majordomus knowledge record:
// one record per object, rewritten when the object changes and removed when it goes. A read
// is one `majordomus knowledge recall --budget N`, exactly as majordomus-recall-N reads, so the
// two differ only in what the store holds: the writes as they came, or the objects a model
// made of them.
//
// What Majordomus contributes is the store and the budgeted recall; the fold is the harness's
// model, its cost charged to the writes. Write 0, the instance setup, is the store's schema:
// it governs every fold and is not stored as a memory. No adapter sees a label.

import { execFile } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { promisify } from 'node:util';
import { STRUCTURED_SYSTEM, isolatedEnv, parseState, structuredMessage } from './adapters.mjs';

const run = promisify(execFile);

// The structured-store rules, and one more: what the setup says will be asked is kept
// computed in the state, so that a read needs the objects and not the history behind them.
// A function, because adapters.mjs and this module import each other.
export function structuredMajordomusSystem() {
  return [
    STRUCTURED_SYSTEM,
    'Where the instance setup says which questions will be asked later, keep the quantities those',
    'questions need up to date in the state, computed by the setup\'s rules. Keep the state',
    'compact: a quantity that accumulates over many statements is one running value on the object',
    'it belongs to (one object per entity), never one object per contribution or per pair.',
  ].join('\n');
}

// A list of plain values reads as one, joined by commas, when that is unambiguous (no empty
// value, no comma inside one); any other value or structure as JSON.
const plain = (v) => v === null || typeof v !== 'object';
const joinable = (v) => (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean')
  && String(v) !== '' && !String(v).includes(',');
const scalar = (v) => (Array.isArray(v) && v.length && v.every(joinable) ? v.join(', ')
  : plain(v) ? String(v) : JSON.stringify(v));

// The field that names the objects of a list: the first identifying field (id, key, name,
// title, date, then any other field named like a name, such as full_name) that every element
// holds as a plain non-empty value and no two elements share. None: position. A field that
// points at another object (payer_id) never names this one.
const NAMING = ['id', 'key', 'name', 'title', 'date'];
const NAMING_LIKE = /(^|_)(name|title|code)$/i;
function namingField(list) {
  const objs = list.filter((v) => v !== null && typeof v === 'object' && !Array.isArray(v));
  if (objs.length !== list.length || !objs.length) return null;
  const fields = [...NAMING, ...Object.keys(objs[0]).filter((f) => !NAMING.includes(f) && NAMING_LIKE.test(f))];
  return fields.find((f) => {
    const vals = objs.map((o) => o[f]);
    return vals.every((v) => v != null && plain(v) && String(v) !== '')
      && new Set(vals.map(String)).size === vals.length;
  }) ?? null;
}

// The groups of types a published schema declares at its top level (objects:, relations:),
// read from the schema text: a top-level key that opens a block. A scenario without a schema
// has none, and nothing is unwrapped.
export function schemaGroups(schema) {
  return [...String(schema ?? '').matchAll(/^([A-Za-z_][\w-]*):[ \t]*(?:#.*)?$/gm)].map((m) => m[1]);
}

// A state the model wrapped in a group the schema declares ({ objects: { Employee: [...] } })
// is read as the types of that group; any other key is a type of its own.
const isType = (v) => Array.isArray(v) || (v !== null && typeof v === 'object');
function typesOf(state, groups) {
  const out = [];
  for (const [name, value] of Object.entries(state || {})) {
    if (groups.includes(name) && value !== null && typeof value === 'object' && !Array.isArray(value)) {
      out.push(...Object.entries(value));
    } else out.push([name, value]);
  }
  return out;
}

// One line per object: "<type> <key>: field value; field value". A type that is a list
// gives one object per element, named by its naming field (left out of the fields) or its
// position; a type that is a map gives one per entry; anything else is one object of its own.
// No two objects share an id: a repeated one is numbered.
export function objectsOf(state, groups = []) {
  const out = [];
  const seen = new Map();
  for (const [type, value] of typesOf(state, groups)) {
    let entries;
    let naming = null;
    if (Array.isArray(value)) {
      naming = namingField(value);
      entries = value.map((v, i) => [naming ? String(v[naming]) : String(i + 1), v]);
    } else entries = isType(value) ? Object.entries(value) : [['', value]];
    for (const [key, v] of entries) {
      const fields = v !== null && typeof v === 'object' && !Array.isArray(v)
        ? Object.entries(v).filter(([f, x]) => x != null && f !== naming)
          .map(([f, x]) => `${f} ${scalar(x)}`).join('; ')
        : scalar(v);
      const head = key ? `${type} ${key}` : type;
      const base = JSON.stringify([type, key]);
      const n = (seen.get(base) ?? 0) + 1;
      seen.set(base, n);
      out.push({ id: JSON.stringify([type, key, n]), text: fields ? `${head}: ${fields}` : head });
    }
  }
  return out;
}

export function factRecord(n, text, date) {
  const id = `o${String(n).padStart(4, '0')}`;
  const front = [
    '---',
    'schema: knowledge/v1',
    `id: ${id}`,
    'kind: knowledge',
    'class: memory',
    `title: ${JSON.stringify(Array.from(text).slice(0, 160).join(''))}`,
    `description: ${JSON.stringify('One object of the structured store, as the fold left it.')}`,
    'status: verified',
    'epistemics: observed',
    `date: ${date}`,
    'provenance:',
    '  origin: authored',
    '---',
    '',
    text,
    '',
  ];
  return { id, name: `${id}.md`, content: front.join('\n') };
}

export function structuredMajordomusAdapter({ transport, model, budget, majordomus = 'majordomus',
  workRoot }) {
  return {
    name: `majordomus-structured-${budget}`,
    // reported beside native Majordomus, never as it: the fold is a model, not Majordomus
    kind: 'majordomus-assisted',
    description: `Majordomus as a structured store: ${model} folds each write into typed objects, `
      + 'each object kept as a Majordomus knowledge record; a read is `majordomus knowledge recall '
      + `--budget ${budget}\`. The fold's cost counts toward the writes. Labels are never seen.`,
    async open(scenario) {
      const env = isolatedEnv();
      const dir = fs.mkdtempSync(path.join(workRoot || os.tmpdir(), 'mj-structured-'));
      const curated = path.join(dir, '.ai', 'repo', 'knowledge', 'curated');
      await run('git', ['init', '-q'], { cwd: dir, env });
      await run('git', ['commit', '-q', '--allow-empty', '-m', 'scratch'], { cwd: dir, env });
      await run(majordomus, ['init'], { cwd: dir, env });
      fs.mkdirSync(curated, { recursive: true });
      const date = new Date().toISOString().slice(0, 10);
      let state = {};
      let setup = null;
      // object id -> { n, text }; record id -> object, for what recall answers
      const held = new Map();
      const byRecord = new Map();
      let number = 1;

      const groups = schemaGroups(scenario.schema);
      // The records follow the state: a new object is a new record, a changed one is
      // rewritten, a gone one is removed. New and changed records are written first, each
      // whole into a scratch file renamed over its record, and only then are gone ones
      // removed; the maps change only after their file has, so they always describe the files.
      const scratch = path.join(dir, '.record.tmp');
      const store = async (next) => {
        const now = new Map(objectsOf(next, groups).map((o) => [o.id, o.text]));
        for (const [id, text] of now) {
          const old = held.get(id);
          if (old?.text === text) continue;
          const n = old ? old.n : number++;
          const rec = factRecord(n, text, date);
          fs.writeFileSync(scratch, rec.content);
          fs.renameSync(scratch, path.join(curated, rec.name));
          const h = { n, text };
          held.set(id, h);
          byRecord.set(`knowledge:${rec.id}`, h);
        }
        for (const [id, h] of held) {
          if (now.has(id)) continue;
          fs.rmSync(path.join(curated, `o${String(h.n).padStart(4, '0')}.md`), { force: true });
          byRecord.delete(`knowledge:o${String(h.n).padStart(4, '0')}`);
          held.delete(id);
        }
        await run('git', ['add', '-A', curated], { cwd: dir, env });
      };

      return {
        dir,
        scenario: scenario.id,
        async write(seq, text) {
          if (seq === 0) {
            setup = text;
            return { latency_ms: 0 };
          }
          const t0 = Date.now();
          let usage = { input_tokens: 0, output_tokens: 0, cost_usd: 0, models: [] };
          let lastError = null;
          for (let attempt = 1; attempt <= 2; attempt += 1) {
            try {
              const reply = await transport.call({
                model,
                system: structuredMajordomusSystem(),
                message: structuredMessage({ schema: scenario.schema, setup, state, statement: text }),
              });
              usage = {
                input_tokens: usage.input_tokens + reply.usage.input_tokens,
                output_tokens: usage.output_tokens + reply.usage.output_tokens,
                cost_usd: usage.cost_usd + reply.usage.cost_usd,
                models: reply.usage.models,
              };
              // the fold is applied only once the store holds it; a retry folds from the old state
              const next = parseState(reply.text);
              try {
                await store(next);
              } catch (e) {
                await store(state).catch(() => {});
                throw e;
              }
              state = next;
              return { latency_ms: Date.now() - t0, usage };
            } catch (e) {
              lastError = e;
            }
          }
          // the write is lost, and recorded as lost: the store stays as it was
          return { latency_ms: Date.now() - t0, usage, error: `ingest: ${lastError.message}` };
        },
        async read(query) {
          const t0 = process.hrtime.bigint();
          const { stdout } = await run(majordomus, ['knowledge', 'recall', query, '--budget',
            String(budget), '--kind', 'knowledge', '--json'], { cwd: dir, env, maxBuffer: 16 * 1024 * 1024 });
          const answer = JSON.parse(stdout);
          const rungs = {};
          const memories = [];
          let foreign = 0;
          for (const r of answer.results || []) {
            rungs[r.rung] = (rungs[r.rung] || 0) + 1;
            const h = byRecord.get(r.id);
            if (h) memories.push({ seq: h.n, text: h.text });
            else foreign += 1;
          }
          return {
            memories,
            latency_ms: Number(process.hrtime.bigint() - t0) / 1e6,
            trace: { terms: answer.terms, budget: answer.budget, rungs, returned: memories.length,
              foreign_results: foreign, objects: held.size },
          };
        },
        async close() {
          fs.rmSync(dir, { recursive: true, force: true });
        },
      };
    },
  };
}
