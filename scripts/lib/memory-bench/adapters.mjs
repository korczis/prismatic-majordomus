// The memory adapters a run measures. One interface, the smallest the benchmark needs:
//
//   adapter.open(scenario, ctx) -> session      isolate: a fresh store per scenario
//   session.write(seq, text)    -> { latency_ms }
//   session.read(query)         -> { memories: [{ seq, text }], latency_ms, trace }
//   session.close()
//
// The scenario's instance-setup description, when it has one, is the configure step: it is
// written first, as write 0, through the same path as every other write.
//
// `native-*` adapters store and retrieve through the Majordomus executable and nothing
// else: each write is a curated knowledge record (knowledge/v1) staged in a scratch
// repository's index, which is how the knowledge layer discovers its sources, and each read
// is `majordomus knowledge search`. No adapter sees a label.

import { execFile } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { promisify } from 'node:util';
import { structuredMajordomusAdapter } from './structured.mjs';

const run = promisify(execFile);

export const TOP_K = 10;
export const MAX_TERMS = 8;

const STOPWORDS = new Set((
  'a an and are as at be been being but by can could did do does doing for from had has have '
  + 'having he her hers him his how i if in into is it its just me more most my no nor not of '
  + 'on or our out over own same she should so some such than that the their theirs them then '
  + 'there these they this those through to too under until up very was we were what when '
  + 'where which while who whom whose why will with would you your yours answer answers only '
  + 'one ones currently current now still any all each other also many much again'
).split(' '));

export function tokens(text) {
  return (String(text).match(/[A-Za-z0-9][A-Za-z0-9'-]*/g) || [])
    .map((t) => t.replace(/'s$/i, '').replace(/'$/, ''))
    .filter(Boolean);
}

// The adapter's query plan for a literal searcher: the question's content words, names
// first (a capitalised word not at the start of the question), each at most once.
export function queryTerms(query, max = MAX_TERMS) {
  const words = tokens(query);
  const content = words.filter((w) => w.length >= 3 && !STOPWORDS.has(w.toLowerCase()));
  const names = content.filter((w) => /^[A-Z]/.test(w) && words.indexOf(w) > 0);
  const ordered = [...names, ...content];
  const seen = new Set();
  const out = [];
  for (const w of ordered) {
    const k = w.toLowerCase();
    if (seen.has(k)) continue;
    seen.add(k);
    out.push(w);
    if (out.length >= max) break;
  }
  return out;
}

// Rank stored writes by how many query terms each matched, the most recent first among
// equals, keep the best k, and hand them over in write order.
export function rankByHits(hits, k = TOP_K) {
  return [...hits.values()]
    .sort((a, b) => b.terms.size - a.terms.size || b.seq - a.seq)
    .slice(0, k)
    .sort((a, b) => a.seq - b.seq);
}

// ---------------------------------------------------------------- in-process baselines

export class Bm25 {
  constructor({ k1 = 1.2, b = 0.75 } = {}) {
    this.k1 = k1;
    this.b = b;
    this.docs = [];
    this.df = new Map();
  }

  add(seq, text) {
    const terms = tokens(text).map((t) => t.toLowerCase()).filter((t) => !STOPWORDS.has(t));
    const tf = new Map();
    for (const t of terms) tf.set(t, (tf.get(t) || 0) + 1);
    for (const t of tf.keys()) this.df.set(t, (this.df.get(t) || 0) + 1);
    this.docs.push({ seq, text, tf, len: terms.length });
  }

  // every document that matched, best first, with its score
  rank(query) {
    const n = this.docs.length;
    if (n === 0) return [];
    const avg = this.docs.reduce((s, d) => s + d.len, 0) / n;
    const q = [...new Set(tokens(query).map((t) => t.toLowerCase())
      .filter((t) => !STOPWORDS.has(t)))];
    return this.docs
      .map((d) => {
        let score = 0;
        for (const t of q) {
          const f = d.tf.get(t);
          if (!f) continue;
          const df = this.df.get(t);
          const idf = Math.log(1 + (n - df + 0.5) / (df + 0.5));
          score += idf * ((f * (this.k1 + 1)) / (f + this.k1 * (1 - this.b + this.b * (d.len / avg))));
        }
        return { d, score };
      })
      .filter((x) => x.score > 0)
      .sort((a, b) => b.score - a.score || b.d.seq - a.d.seq);
  }

  search(query, k = TOP_K) {
    return this.rank(query)
      .slice(0, k)
      .map((x) => x.d)
      .sort((a, b) => a.seq - b.seq)
      .map(({ seq, text }) => ({ seq, text }));
  }
}

// What `majordomus knowledge recall` charges for a record, by its own rule (lib/knowledge-
// bm25.awk): the bytes of the title and the body, front matter otherwise dropped, divided by
// four and rounded up. Under rule `title-once` (methodology 3) the title is not charged again
// when the first non-blank line of the body begins with it: a record whose title is its first
// sentence hands that sentence over once. Rule `title-and-body` (methodology 1 and 2) charges
// it twice. A baseline held to a token budget is charged the same, so two adapters at one
// budget hand synthesis the same allowance.
export const COST_RULES = ['title-and-body', 'title-once'];

export function recallCost(content, rule) {
  if (!COST_RULES.includes(rule)) throw new Error(`recallCost: unknown cost rule ${rule}`);
  const lines = content.split('\n');
  if (lines[lines.length - 1] === '') lines.pop();
  let txt = '';
  let title = null;
  let pending = false;
  let front = false;
  const charge = (line) => {
    // an empty title never begins a line, as awk's index() finds no empty string
    const once = rule === 'title-once' && title !== '' && line !== null && line.startsWith(title);
    if (!once) txt = `${title}\n${txt}`;
    pending = false;
  };
  lines.forEach((line, i) => {
    if (i === 0 && line === '---') {
      front = true;
      return;
    }
    if (front) {
      if (line === '---') {
        front = false;
        return;
      }
      if (!/^title:[ \t]/.test(line)) return;
      title = line.replace(/^title:[ \t]+/, '').replace(/^["']|["']$/g, '');
      pending = true;
      return;
    }
    if (pending && line !== '') charge(line);
    txt += `${line}\n`;
  });
  if (pending) charge(null);
  return Math.floor((Buffer.byteLength(txt) + 3) / 4);
}

// BM25 held to a token budget: the best-scoring writes while they fit, each charged what
// recall charges for its record, handed over in write order.
export function bm25Budget(budget, costRule) {
  if (!COST_RULES.includes(costRule)) throw new Error(`bm25Budget: unknown cost rule ${costRule}`);
  return {
    name: `bm25@${budget}`,
    kind: 'baseline',
    description: `Okapi BM25 (k1 1.2, b 0.75) over the raw writes, the best-scoring writes while `
      + `they fit ${budget} tokens (each charged as \`knowledge recall\` charges its record, `
      + `cost rule ${costRule}), in write order.`,
    open() {
      const index = new Bm25();
      const costs = new Map();
      return {
        async write(seq, text) {
          const { ms } = timed(() => {
            index.add(seq, text);
            costs.set(seq, recallCost(recordFile(seq, text, '2000-01-01').content, costRule));
          });
          return { latency_ms: ms };
        },
        async read(query) {
          const { value, ms } = timed(() => {
            let used = 0;
            const picked = [];
            for (const { d } of index.rank(query)) {
              const cost = costs.get(d.seq);
              if (used + cost > budget) continue;
              used += cost;
              picked.push(d);
            }
            picked.sort((a, b) => a.seq - b.seq);
            return { memories: picked.map(({ seq, text }) => ({ seq, text })), used };
          });
          return { memories: value.memories, latency_ms: ms,
            trace: { returned: value.memories.length, budget: { tokens: budget, used: value.used } } };
        },
        async close() {},
      };
    },
  };
}

function timed(fn) {
  const t0 = process.hrtime.bigint();
  const value = fn();
  return { value, ms: Number(process.hrtime.bigint() - t0) / 1e6 };
}

export const fullHistory = {
  name: 'full-history',
  kind: 'baseline',
  description: 'Every write so far handed to synthesis in write order: no retrieval, an '
    + 'upper bound for any retrieval layer under the same synthesis and judge.',
  open() {
    const memories = [];
    return {
      async write(seq, text) {
        const { ms } = timed(() => memories.push({ seq, text }));
        return { latency_ms: ms };
      },
      async read() {
        const { value, ms } = timed(() => memories.slice());
        return { memories: value, latency_ms: ms, trace: { returned: value.length } };
      },
      async close() {},
    };
  },
};

export const bm25 = {
  name: 'bm25',
  kind: 'baseline',
  description: `Plain-text retrieval: Okapi BM25 (k1 1.2, b 0.75) over the raw writes, top ${TOP_K}.`,
  open() {
    const index = new Bm25();
    return {
      async write(seq, text) {
        const { ms } = timed(() => index.add(seq, text));
        return { latency_ms: ms };
      },
      async read(query) {
        const { value, ms } = timed(() => index.search(query));
        return { memories: value, latency_ms: ms, trace: { returned: value.length } };
      },
      async close() {},
    };
  },
};

// ---------------------------------------------------------------- Majordomus native

// The environment a scratch repository's majordomus runs in: nothing that names another
// checkout, its share or its server.
export function isolatedEnv(base = process.env) {
  const env = {};
  for (const [k, v] of Object.entries(base)) {
    if (k.startsWith('MAJORDOMUS_') || k.startsWith('GIT_')) continue;
    env[k] = v;
  }
  env.GIT_AUTHOR_NAME = 'memory-bench';
  env.GIT_AUTHOR_EMAIL = 'memory-bench@localhost';
  env.GIT_COMMITTER_NAME = 'memory-bench';
  env.GIT_COMMITTER_EMAIL = 'memory-bench@localhost';
  return env;
}

export function recordFile(seq, text, date) {
  const id = `w${String(seq).padStart(4, '0')}`;
  const firstSentence = text.split(/(?<=[.!?])\s+/)[0].slice(0, 160);
  const front = [
    '---',
    'schema: knowledge/v1',
    `id: ${id}`,
    'kind: knowledge',
    'class: memory',
    `title: ${JSON.stringify(firstSentence)}`,
    `description: ${JSON.stringify(`Write ${seq} of the scenario, as it was given.`)}`,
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

export function nativeAdapter({ name, majordomus = 'majordomus', literal = false, budget = null,
  workRoot }) {
  return {
    name,
    kind: 'majordomus',
    description: budget ? 'Majordomus knowledge records handed over by `majordomus knowledge recall '
      + `--budget ${budget}\`: the whole store when it fits, otherwise BM25 then shared rare `
      + 'words while they fit, in write order.'
      : literal
      ? 'Majordomus as shipped: each write a curated knowledge record, each read one '
        + `\`majordomus knowledge search\` for the question verbatim, its first ${TOP_K} results `
        + 'in the order the search returned them.'
      : `Majordomus knowledge records searched with \`majordomus knowledge search\` once per `
        + `query term (at most ${MAX_TERMS}, names first), records ranked by terms matched, `
        + `top ${TOP_K}.`,
    async open(scenario) {
      const env = isolatedEnv();
      const dir = fs.mkdtempSync(path.join(workRoot || os.tmpdir(), 'mj-memory-'));
      const curated = path.join(dir, '.ai', 'repo', 'knowledge', 'curated');
      await run('git', ['init', '-q'], { cwd: dir, env });
      await run('git', ['commit', '-q', '--allow-empty', '-m', 'scratch'], { cwd: dir, env });
      await run(majordomus, ['init'], { cwd: dir, env });
      fs.mkdirSync(curated, { recursive: true });
      const texts = new Map();
      const date = new Date().toISOString().slice(0, 10);
      const search = async (term) => {
        const { stdout } = await run(majordomus, ['knowledge', 'search', term, '--json'],
          { cwd: dir, env, maxBuffer: 16 * 1024 * 1024 });
        return JSON.parse(stdout).results || [];
      };
      // one recall call; the answer is already in write order and within the budget
      const recall = async (query, t0) => {
        const { stdout } = await run(majordomus, ['knowledge', 'recall', query, '--budget',
          String(budget), '--kind', 'knowledge', '--json'], { cwd: dir, env, maxBuffer: 16 * 1024 * 1024 });
        const answer = JSON.parse(stdout);
        const rungs = {};
        const memories = [];
        let foreign = 0;
        for (const r of answer.results || []) {
          rungs[r.rung] = (rungs[r.rung] || 0) + 1;
          const known = texts.get(r.id);
          if (known) memories.push({ seq: known.seq, text: known.text });
          else foreign += 1;
        }
        return {
          memories,
          latency_ms: Number(process.hrtime.bigint() - t0) / 1e6,
          trace: { terms: answer.terms, budget: answer.budget, rungs, returned: memories.length,
            foreign_results: foreign },
        };
      };
      return {
        dir,
        scenario: scenario.id,
        async write(seq, text) {
          const t0 = process.hrtime.bigint();
          const rec = recordFile(seq, text, date);
          fs.writeFileSync(path.join(curated, rec.name), rec.content);
          await run('git', ['add', path.join(curated, rec.name)], { cwd: dir, env });
          texts.set(`knowledge:${rec.id}`, { seq, text });
          return { latency_ms: Number(process.hrtime.bigint() - t0) / 1e6 };
        },
        async read(query) {
          const t0 = process.hrtime.bigint();
          if (budget) return recall(query, t0);
          const terms = literal ? [query] : queryTerms(query);
          const results = await Promise.all(terms.map(search));
          const hits = new Map();
          let foreign = 0;
          results.forEach((rs, i) => {
            for (const r of rs) {
              const known = texts.get(r.id);
              if (!known) {
                foreign += 1;
                continue;
              }
              if (!hits.has(r.id)) hits.set(r.id, { ...known, terms: new Set() });
              hits.get(r.id).terms.add(terms[i]);
            }
          });
          // the shipped search keeps its own order (its ladder: id, title, path, body); only
          // the adapter's term plan ranks by terms matched
          const ranked = literal ? [...hits.values()].slice(0, TOP_K) : rankByHits(hits);
          return {
            memories: ranked.map(({ seq, text }) => ({ seq, text })),
            latency_ms: Number(process.hrtime.bigint() - t0) / 1e6,
            trace: {
              terms,
              searches: terms.length,
              matched: hits.size,
              returned: ranked.length,
              foreign_results: foreign,
            },
          };
        },
        async close() {
          fs.rmSync(dir, { recursive: true, force: true });
        },
      };
    },
  };
}

// ---------------------------------------------------------------- structured store

export const STRUCTURED_SYSTEM = [
  'You maintain a structured memory store: typed objects and the relations between them, held',
  'as one JSON document. Apply the new statement to the current state and return the complete',
  'updated state. When a schema is given, use its object and relation types, field names and',
  'primary keys. Update fields that change, clear fields that are cleared, delete objects and',
  'relations that are deleted (following the schema\'s on_delete rules), and rename by changing',
  'the key. Keep every fact the statement does not change. Never invent a fact. Output the JSON',
  'document only: no prose, no code fence.',
].join('\n');

export function structuredMessage({ schema, setup, state, statement }) {
  return [
    `Schema:\n${schema || '(none)'}`,
    `Instance setup:\n${setup || '(none)'}`,
    `Current state:\n${JSON.stringify(state)}`,
    `Statement:\n${statement}`,
  ].join('\n\n');
}

export function parseState(text) {
  const body = String(text).trim().replace(/^```(?:json)?\s*/i, '').replace(/\s*```$/, '');
  const value = JSON.parse(body);
  if (value === null || typeof value !== 'object') throw new Error('the state is not an object');
  return value;
}

export function structuredAdapter({ transport, model }) {
  return {
    name: 'structured-store',
    kind: 'baseline',
    description: `LLM-assisted structured reference store, not Majordomus: ${model} folds each `
      + 'write into one JSON state of typed objects and relations under the published schema; '
      + 'a read hands that state to synthesis. Labels are never seen.',
    open(scenario) {
      let state = {};
      let setup = null;
      return {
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
                system: STRUCTURED_SYSTEM,
                message: structuredMessage({ schema: scenario.schema, setup, state, statement: text }),
              });
              usage = {
                input_tokens: usage.input_tokens + reply.usage.input_tokens,
                output_tokens: usage.output_tokens + reply.usage.output_tokens,
                cost_usd: usage.cost_usd + reply.usage.cost_usd,
                models: reply.usage.models,
              };
              state = parseState(reply.text);
              return { latency_ms: Date.now() - t0, usage };
            } catch (e) {
              lastError = e;
            }
          }
          // the write is lost, and recorded as lost: the state stays as it was
          return { latency_ms: Date.now() - t0, usage, error: `ingest: ${lastError.message}` };
        },
        async read() {
          const memories = [];
          if (setup) memories.push({ seq: 0, text: setup });
          memories.push({ seq: -1, text: `Structured store state (JSON): ${JSON.stringify(state)}` });
          return { memories, latency_ms: 0, trace: { state_bytes: JSON.stringify(state).length } };
        },
        async close() {},
      };
    },
  };
}

// The token budgets of the recall sweep, declared before any run (methodology.json carries
// the same list, and a run refuses an adapter it does not declare).
export const RECALL_BUDGETS = [256, 512, 1024];

export function adapters(opts = {}) {
  return {
    ...(opts.transport ? {
      'structured-store': structuredAdapter({ transport: opts.transport, model: opts.structuredModel }),
    } : {}),
    'majordomus-terms': nativeAdapter({ ...opts, name: 'majordomus-terms' }),
    'majordomus-literal': nativeAdapter({ ...opts, name: 'majordomus-literal', literal: true }),
    bm25,
    'full-history': fullHistory,
    ...Object.fromEntries(RECALL_BUDGETS.flatMap((b) => [
      [`majordomus-recall-${b}`, nativeAdapter({ ...opts, name: `majordomus-recall-${b}`, budget: b })],
      [`bm25@${b}`, bm25Budget(b, opts.costRule || 'title-once')],
      ...(opts.transport ? [[`majordomus-structured-${b}`, structuredMajordomusAdapter({ ...opts,
        model: opts.structuredModel, budget: b })]] : []),
    ])),
  };
}
