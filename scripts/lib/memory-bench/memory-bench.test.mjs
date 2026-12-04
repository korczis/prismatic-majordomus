// The memory benchmark's importer, scoring, retrieval and report, held to fixtures with no
// network, model or credential. The native adapter runs against the Majordomus executable
// when one is on PATH and is skipped, with its reason, when none is.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {
  loadSuite, parseInputs, parseInstanceDescription, parseQuoted, suiteCounts,
} from './dataset.mjs';
import {
  Bm25, RECALL_BUDGETS, adapters, bm25Budget, nativeAdapter, recallCost, isolatedEnv, parseState, queryTerms, rankByHits, recordFile, structuredMessage,
  tokens,
} from './adapters.mjs';
import {
  aggregate, aggregateBy, byCodeUnit, f1, latencySummary, mean, normalise, readCounts, stddev, strictMatch,
} from './metrics.mjs';
import { EMPTY_ANSWER, judgeMessage, loadPrompts, synthesisMessage } from './prompts.mjs';
import { factRecord, objectsOf, schemaGroups, structuredMajordomusSystem } from './structured.mjs';
import { claudeArgs, fakeTransport, pool, usageOf, claudeTransport } from './llm.mjs';
import { runSuite } from './run.mjs';
import { adapterLabel, budgetSummary, buildReport, classify, renderMarkdown } from './report.mjs';
import { executableIdentity, portablePath, portableText } from './identity.mjs';
import {
  atVersion, bestMajordomus, sameSetup, versusCeiling, budgetCurves, designOf, GLOSSARY, headline, measuredWorse, pageData, pairedOf, renderPage, runsByVersion, structuredBudgets, unequalBudgets,
  reproduce, splitwiseHeadline, story, wholeHistory,
} from './page.mjs';

const README = `# x

## Appendix A — LLM judge prompt

\`\`\`
Judge.
===== Query =====
<query>
===== Label (Ground Truth) =====
<label>
===== Prediction =====
<prediction>
\`\`\`

### Response JSON schema

\`\`\`json
{ "type": "object", "properties": { "precision": { "type": "number" } } }
\`\`\`

## Appendix B

### System prompt

\`\`\`
You are a memory retrieval assistant.
\`\`\`
`;

const INPUTS = `- write:
    query: "Alice Smith works at Globex Corp. She is a Software Engineer."

- read:
    query: "What is Alice Smith's job title?"
    categories:
      - single_fact_lookup
    labels:
      single_answer: "Software Engineer"

- write:
    query: "Alice Smith was promoted to Staff Engineer."
    categories:
      - field_change

- read:
    query: "What is Alice's \\"current\\" title?\\nAnswer briefly."
    labels:
      single_answer: "Staff Engineer"
`;

function fixtureDataset() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'memory-bench-test-'));
  for (const d of ['corporate', 'education', 'finance', 'medical']) {
    fs.mkdirSync(path.join(root, 'end_to_end', d, 'inputs'), { recursive: true });
    fs.writeFileSync(path.join(root, 'end_to_end', d, 'inputs', 'data.yml'), INPUTS);
    fs.writeFileSync(path.join(root, 'end_to_end', d, 'dataset.yml'), 'name: x\n');
  }
  const sw = path.join(root, 'splitwise', 'benchmarks', 'splitwise_benchmark_001');
  fs.mkdirSync(path.join(sw, 'inputs'), { recursive: true });
  fs.writeFileSync(path.join(root, 'splitwise', 'benchmarks', 'splitwise_benchmark_001.yml'), 'x: 1\n');
  fs.writeFileSync(path.join(sw, 'inputs', 'data.yml'), INPUTS);
  fs.writeFileSync(path.join(sw, 'dataset.yml'), [
    'instance_setup:',
    '  from_plaintext_description:',
    '    description: |-',
    '      Split every bill evenly.',
    '',
    '      Dates are ISO.',
    'other: 1',
    '',
  ].join('\n'));
  fs.writeFileSync(path.join(root, 'end_to_end', 'README.md'), README);
  return root;
}

test('the importer reads the published shape and refuses anything else', () => {
  const actions = parseInputs(INPUTS);
  assert.equal(actions.length, 4);
  assert.deepEqual(actions.map((a) => a.op), ['write', 'read', 'write', 'read']);
  assert.equal(actions[1].label, 'Software Engineer');
  assert.deepEqual(actions[1].categories, ['single_fact_lookup']);
  assert.deepEqual(actions[2].categories, ['field_change']);
  assert.equal(actions[3].query, 'What is Alice\'s "current" title?\nAnswer briefly.');
  assert.throws(() => parseInputs('    query: "x"\n'), /before the first action/);
  assert.throws(() => parseInputs('- read:\n    query: "x"\n'), /no labels/);
  assert.throws(() => parseInputs('- write:\n    categories:\n      - x\n'), /no query/);
  assert.throws(() => parseInputs('- write:\n    query: "a"\n    query: "b"\n'), /second query/);
  assert.throws(() => parseInputs('- write:\n    query: "a"\n    labels:\n'), /labels on a write/);
  assert.throws(() => parseInputs(
    '- read:\n    query: "a"\n    labels:\n      single_answer: "x"\n      single_answer: "y"\n'),
  /second label/);
  assert.throws(() => parseInputs('- write:\n    query: \'single\'\n'), /double-quoted/);
  assert.throws(() => parseInputs('- write:\n    query: "a"\n    extra: 1\n'), /outside the supported shape/);
  assert.throws(() => parseQuoted('"bad \\x41"', 'w'), /unsupported escape/);
  assert.equal(parseInputs('# comment\n\n- write:\n    query: "a"\n').length, 1);
});

test('the instance description is read from its block scalar', () => {
  const root = fixtureDataset();
  const text = fs.readFileSync(
    path.join(root, 'splitwise', 'benchmarks', 'splitwise_benchmark_001', 'dataset.yml'), 'utf8');
  assert.equal(parseInstanceDescription(text), 'Split every bill evenly.\n\nDates are ISO.');
  assert.equal(parseInstanceDescription('name: x\n'), null);
  const e2e = loadSuite(root, 'end_to_end');
  assert.deepEqual(e2e.map((s) => s.id), ['corporate', 'education', 'finance', 'medical']);
  assert.equal(e2e[0].setup, null);
  assert.match(e2e[0].sha256, /^[0-9a-f]{64}$/);
  const sw = loadSuite(root, 'splitwise');
  assert.deepEqual(sw.map((s) => s.id), ['splitwise_benchmark_001']);
  assert.equal(sw[0].setup, 'Split every bill evenly.\n\nDates are ISO.');
  assert.deepEqual(suiteCounts(e2e), { scenarios: 4, writes: 8, reads: 8 });
  assert.throws(() => loadSuite(root, 'nope'), /unknown suite/);
  fs.rmSync(root, { recursive: true, force: true });
});

test('the prompts are read verbatim and filled without reinterpretation', () => {
  const p = loadPrompts(README);
  assert.match(p.judge, /^Judge\./);
  assert.equal(p.synthesisSystem, 'You are a memory retrieval assistant.');
  assert.equal(p.judgeSchema.type, 'object');
  assert.match(p.sha256.judge, /^[0-9a-f]{64}$/);
  assert.equal(synthesisMessage(['a', 'b'], 'q?'), 'Memories:\n- a\n- b\n\nQuestion: q?');
  const filled = judgeMessage(p.judge, { query: 'Q $& x', label: 'L', prediction: '  ' });
  assert.match(filled, /Q \$& x/);
  assert.match(filled, new RegExp(EMPTY_ANSWER.replace(/[[\]]/g, '\\$&')));
  assert.match(judgeMessage(p.judge, { query: 'q', label: '', prediction: 'P' }), /\[empty answer\]\n===== Prediction =====\nP/);
  assert.throws(() => loadPrompts('nothing'), /heading not found/);
  assert.throws(() => loadPrompts('## Appendix A\n'), /no fenced block/);
  assert.throws(() => loadPrompts(README.replace('<label>', 'x')), /no <label>/);
});

test('per-read counts follow the published formulas', () => {
  const ok = readCounts({ label_facts_count: 2, prediction_facts_count: 3,
    false_positives: ['x'], false_negatives: [] });
  assert.equal(ok.precision, 2 / 3);
  assert.equal(ok.recall, 1);
  assert.equal(ok.exact, false);
  const blank = readCounts({ label_facts_count: 1, prediction_facts_count: 0 });
  assert.equal(blank.precision, 0);
  assert.equal(blank.f1, 0);
  const noLabel = readCounts({ label_facts_count: 0, prediction_facts_count: 1,
    false_positives: [], false_negatives: [] });
  assert.equal(noLabel.recall, 1);
  assert.equal(noLabel.exact, true);
  const clamped = readCounts({ label_facts_count: 1, prediction_facts_count: 1,
    false_positives: ['a', 'b'], false_negatives: ['c', 'd'] });
  assert.equal(clamped.precision, 0);
  assert.equal(clamped.recall, 0);
  assert.equal(f1(0, 0), 0);
});

test('aggregation is micro-averaged and keeps the strict score apart', () => {
  const reads = [
    { domain: 'a', categories: ['x'], prediction: 'p', strict: true,
      counts: readCounts({ label_facts_count: 1, prediction_facts_count: 1, false_positives: [], false_negatives: [] }) },
    { domain: 'b', categories: ['x', 'y'], prediction: '', strict: false,
      counts: readCounts({ label_facts_count: 3, prediction_facts_count: 1, false_positives: ['z'], false_negatives: ['1', '2', '3'] }) },
    { domain: 'b', categories: [], error: 'judge: boom' },
  ];
  const a = aggregate(reads);
  assert.equal(a.reads, 3);
  assert.equal(a.scored, 2);
  assert.equal(a.errors, 1);
  assert.equal(a.micro.precision, 0.5);
  assert.equal(a.micro.recall, 0.25);
  assert.equal(a.accuracy, 0.5);
  assert.equal(a.strict_accuracy, 0.5);
  assert.equal(a.hallucination_rate, 0.5);
  assert.equal(a.unanswered_rate, 0.5);
  assert.equal(a.correct, 1);
  const empty = aggregate([]);
  assert.equal(empty.micro.f1, 0);
  assert.equal(empty.macro_f1, 0);
  const g = aggregateBy(reads, (r) => r.categories);
  assert.deepEqual(Object.keys(g), ['x', 'y']);
  assert.equal(g.x.reads, 2);
  assert.equal(mean([]), null);
  assert.equal(mean([1, 3]), 2);
  assert.equal(stddev([1]), null);
  assert.equal(stddev([1, 3]), Math.SQRT2);
  assert.deepEqual(latencySummary([]), { n: 0, p50_ms: null, p95_ms: null });
  const l = latencySummary([5, 1, 3, Number.NaN, 2, 4]);
  assert.equal(l.n, 5);
  assert.equal(l.p50_ms, 3);
  assert.equal(l.p95_ms, 5);
});

test('the strict match ignores case, punctuation and list order and nothing else', () => {
  assert.equal(strictMatch('Globex Corp, Surge Ltd.', 'surge ltd, Globex Corp'), true);
  assert.equal(strictMatch('Alice and Bob', 'Bob, Alice'), true);
  assert.equal(strictMatch('$120', '120'), true);
  assert.equal(strictMatch('Globex Corp', 'Globex Corp, Initech'), false);
  assert.equal(normalise(undefined), '');
});

test('the query plan puts names first and drops function words', () => {
  assert.deepEqual(tokens("Alice's job-title isn't"), ['Alice', 'job-title', "isn't"]);
  assert.deepEqual(queryTerms("What is Alice Smith's job title?"), ['Alice', 'Smith', 'job', 'title']);
  assert.deepEqual(queryTerms('Who is the CEO of the company Globex and of Globex?'), ['CEO', 'Globex', 'company']);
  assert.equal(queryTerms('one two three four five six seven eight nine ten eleven', 3).length, 3);
  const hits = new Map([
    ['a', { seq: 1, text: 'a', terms: new Set(['x']) }],
    ['b', { seq: 2, text: 'b', terms: new Set(['x', 'y']) }],
    ['c', { seq: 3, text: 'c', terms: new Set(['x']) }],
  ]);
  assert.deepEqual(rankByHits(hits, 2).map((h) => h.seq), [2, 3]);
});

test('BM25 ranks by term weight and returns write order', () => {
  const idx = new Bm25();
  assert.deepEqual(idx.search('anything'), []);
  idx.add(1, 'Alice works at Globex.');
  idx.add(2, 'Bob works at Initech.');
  idx.add(3, 'Alice Alice joined Initech.');
  assert.deepEqual(idx.search('Where does Alice work?').map((d) => d.seq), [1, 3]);
  // the shorter of two documents with one occurrence each weighs more
  assert.deepEqual(idx.search('Initech', 1).map((d) => d.seq), [2]);
  assert.deepEqual(idx.search('zebra'), []);
});

test('the in-process adapters isolate each scenario', async () => {
  const all = adapters();
  for (const name of ['bm25', 'full-history']) {
    const s = await all[name].open({ id: 's' });
    await s.write(1, 'Alice works at Globex.');
    await s.write(2, 'Bob works at Initech.');
    const got = await s.read('Where does Alice work?');
    assert.ok(got.memories.length >= 1, name);
    assert.ok(got.latency_ms >= 0);
    await s.close();
    const fresh = await all[name].open({ id: 't' });
    assert.deepEqual((await fresh.read('Alice')).memories, [], `${name} leaks across scenarios`);
  }
});

test('a scratch repository never inherits another checkout\'s environment', () => {
  const env = isolatedEnv({ PATH: '/bin', MAJORDOMUS_ROOT: '/x', GIT_DIR: '/y', HOME: '/h' });
  assert.equal(env.PATH, '/bin');
  assert.equal(env.MAJORDOMUS_ROOT, undefined);
  assert.equal(env.GIT_DIR, undefined);
  assert.equal(env.GIT_AUTHOR_NAME, 'memory-bench');
  const rec = recordFile(7, 'He said "hi". Then left.', '2026-12-02');
  assert.equal(rec.id, 'w0007');
  assert.match(rec.content, /^title: "He said \\"hi\\"\."$/m);
  assert.match(rec.content, /\nHe said "hi"\. Then left\.\n$/);
});

test('the transport arguments load nothing of the caller', () => {
  const args = claudeArgs({ model: 'm', system: 's', schema: { type: 'object' } });
  assert.ok(args.includes('--strict-mcp-config'));
  assert.equal(args[args.indexOf('--setting-sources') + 1], '');
  assert.equal(args[args.indexOf('--tools') + 1], '');
  assert.equal(args[args.indexOf('--system-prompt') + 1], 's');
  assert.equal(args[args.indexOf('--json-schema') + 1], '{"type":"object"}');
  assert.ok(!claudeArgs({ model: 'm' }).includes('--system-prompt'));
  assert.deepEqual(usageOf({ usage: { input_tokens: 1, cache_creation_input_tokens: 2,
    cache_read_input_tokens: 3, output_tokens: 4 }, total_cost_usd: 0.5, modelUsage: { m: {} } }),
  { input_tokens: 6, output_tokens: 4, cost_usd: 0.5, models: ['m'] });
  assert.deepEqual(usageOf({}), { input_tokens: 0, output_tokens: 0, cost_usd: 0, models: [] });
});

function fakeClaude(dir, body) {
  const bin = path.join(dir, 'fake-claude');
  fs.writeFileSync(bin, `#!/usr/bin/env node\n${body}\n`);
  fs.chmodSync(bin, 0o755);
  return bin;
}

test('the claude transport parses, retries and refuses errors', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'memory-bench-claude-'));
  const good = fakeClaude(dir, `let s='';process.stdin.on('data',d=>s+=d).on('end',()=>{
    console.log(JSON.stringify({result: 'echo:' + s, structured_output: {a: 1},
      usage: {input_tokens: 2, output_tokens: 1}, total_cost_usd: 0.1, modelUsage: {m: {}}}));});`);
  const ok = await claudeTransport({ bin: good }).call({ model: 'm', message: 'hi' });
  assert.equal(ok.text, 'echo:hi');
  assert.deepEqual(ok.structured, { a: 1 });
  assert.equal(ok.attempts, 1);
  const err = fakeClaude(dir, `console.log(JSON.stringify({is_error: true, api_error: 'no_credential'}));`);
  await assert.rejects(claudeTransport({ bin: err, retries: 1 }).call({ model: 'm', message: 'x' }), /no_credential/);
  const garbage = fakeClaude(dir, `console.log('not json');`);
  await assert.rejects(claudeTransport({ bin: garbage, retries: 1 }).call({ model: 'm', message: 'x' }), /unparseable/);
  const slow = fakeClaude(dir, `setTimeout(() => {}, 5000);`);
  await assert.rejects(claudeTransport({ bin: slow, retries: 1, timeoutMs: 100 }).call({ model: 'm', message: 'x' }), /timed out/);
  await assert.rejects(claudeTransport({ bin: path.join(dir, 'absent'), retries: 1 }).call({ model: 'm', message: 'x' }), /ENOENT/);
  fs.rmSync(dir, { recursive: true, force: true });
});

test('the pool keeps input order under concurrency', async () => {
  const out = await pool([30, 10, 20], 2, (ms, i) => new Promise((r) => setTimeout(() => r(i), ms)));
  assert.deepEqual(out, [0, 1, 2]);
  assert.deepEqual(await pool([], 4, () => 1), []);
});

async function fixtureRun(adapterName, transport = fakeTransport(), suite = 'end_to_end') {
  const root = fixtureDataset();
  const prompts = loadPrompts(README);
  const run = await runSuite({
    root, suite, adapter: adapters()[adapterName], transport,
    models: { synthesis: 's', judge: 'j' }, prompts, only: suite === 'end_to_end' ? ['corporate'] : null,
  });
  fs.rmSync(root, { recursive: true, force: true });
  return run;
}

test('a run replays writes before the reads that follow them', async () => {
  const run = await fixtureRun('full-history');
  assert.equal(run.reads.length, 2);
  assert.deepEqual(run.reads.map((r) => r.memories), [[1], [1, 2]]);
  assert.equal(run.reads[1].prediction, 'Alice Smith was promoted to Staff Engineer.');
  assert.equal(run.fake, true);
  assert.equal(run.reads[0].counts.exact, true);
  assert.equal(run.reads[0].memory_texts, undefined);
  const sw = await fixtureRun('full-history', fakeTransport(), 'splitwise');
  assert.equal(sw.writes[0].setup, true);
  assert.deepEqual(sw.reads[0].memories, [0, 1]);
});

test('a failing step is recorded on the read, never scored', async () => {
  const synthesisFails = { name: 'x', async call({ schema }) { if (!schema) throw new Error('down'); return {}; } };
  const a = await fixtureRun('bm25', synthesisFails);
  assert.match(a.reads[0].error, /^synthesis: down/);
  assert.equal(a.reads[0].counts, undefined);
  const judgeFails = {
    name: 'x',
    async call({ schema }) {
      if (schema) return { text: 'not json', structured: null, usage: {}, latency_ms: 0, attempts: 1 };
      return { text: 'a', structured: null, usage: { cost_usd: 0 }, latency_ms: 0, attempts: 1 };
    },
  };
  const b = await fixtureRun('bm25', judgeFails);
  assert.match(b.reads[0].error, /^judge:/);
  const broken = { name: 'broken', kind: 'x', description: 'x', open: () => ({
    write: async () => ({ latency_ms: 0 }),
    read: async () => { throw new Error('nope'); },
    close: async () => {},
  }) };
  const root = fixtureDataset();
  const c = await runSuite({ root, suite: 'end_to_end', adapter: broken, transport: fakeTransport(),
    models: { synthesis: 's', judge: 'j' }, prompts: loadPrompts(README), only: ['corporate'] });
  fs.rmSync(root, { recursive: true, force: true });
  assert.match(c.reads[0].error, /^retrieval: nope/);
});

function realLike(run, name) {
  return { ...run, fake: false, adapter: { ...run.adapter, name },
    source: { commit: 'abc123456789def', majordomus_version: 'fixture-build' } };
}

test('the report derives everything from runs and refuses fake ones', async () => {
  const base = realLike(await fixtureRun('full-history'), 'full-history');
  const other = realLike(await fixtureRun('bm25'), 'bm25');
  other.reads[1].counts = readCounts({ label_facts_count: 1, prediction_facts_count: 1,
    false_positives: ['x'], false_negatives: ['y'] });
  other.reads[1].memories = [];
  const fake = await fixtureRun('bm25');
  const methodology = {
    version: 1, taxonomy_baseline: 'full-history',
    dataset: { repository: 'r', url: 'u', commit: 'c' },
    published: [{ benchmark: 'B', source: 'S', columns: ['f1'], rows: [{ system: 'x', f1: 97.1 }, { system: 'y' }] }],
  };
  const report = buildReport([base, other, fake], methodology);
  assert.equal(report.excluded_fake_runs, 1);
  assert.equal(report.results.length, 2);
  const bm = report.results.find((r) => r.adapter.name === 'bm25');
  assert.deepEqual(bm.taxonomy, { retrieval_empty: 1 });
  assert.equal(bm.failures[0].hallucinated, true);
  assert.equal(bm.cost.per_correct_answer_usd, 0);
  const md = renderMarkdown(report);
  assert.match(md, /Generated by scripts\/memory-bench\.mjs/);
  assert.match(md, /## End-to-end memory \(measured here\)/);
  assert.match(md, /not reproduced here/);
  assert.match(md, /\| x \| 97\.1% \|/);
  assert.match(md, /\| y \| n\/a \|/);
  assert.match(md, /`abc123456789`/);
  assert.match(md, /<1 ms/);
  const store = realLike(await fixtureRun('bm25'), 'structured-store');
  store.reads[1].counts = other.reads[1].counts;
  store.reads[0].retrieval_latency_ms = 12.6;
  const both = buildReport([base, store], methodology);
  assert.deepEqual(both.results.find((x) => x.adapter.name === 'structured-store').taxonomy,
    { ingestion_or_schema_mapping: 1 });
  assert.match(renderMarkdown(both), /13 ms/);
  assert.match(renderMarkdown(buildReport([], methodology)), /n\/a/);
});

test('the failure classes follow the evidence', () => {
  const r = (o) => ({ categories: [], memories: [1], strict: false,
    counts: { exact: false, false_positives: 0 }, ...o });
  assert.equal(classify([r({ error: 'x', counts: undefined })], null), 'unsupported_or_error');
  assert.equal(classify([r({ strict: true })], null), 'judge_artifact');
  assert.equal(classify([r({})], { exactRate: 1 }), 'retrieval_incomplete');
  assert.equal(classify([r({ memories: [] })], { exactRate: 1 }), 'retrieval_empty');
  assert.equal(classify([r({ categories: ['negative_exclusion', 'aggregation'] })], null), 'negative_query');
  assert.equal(classify([r({ categories: ['aggregation'] })], null), 'aggregation');
  assert.equal(classify([r({ categories: ['state'] })], null), 'state_update');
  assert.equal(classify([r({ categories: ['relational'] })], null), 'relation_traversal');
  assert.equal(classify([r({})], { exactRate: 0 }), 'answer_synthesis');
  assert.equal(classify([r({})], { exactRate: 1 }, 'ingestion'), 'ingestion_or_schema_mapping');
});

const majordomusRuns = spawnSync('majordomus', ['--version'], { encoding: 'utf8' }).status === 0;

test('the native adapter stores and finds through majordomus itself', { skip: majordomusRuns ? false : 'majordomus is not on PATH' }, async () => {
  for (const name of ['majordomus-terms', 'majordomus-literal']) {
    const a = adapters({ workRoot: os.tmpdir() })[name];
    const s = await a.open({ id: 'n' });
    await s.write(1, 'Alice Smith works at Globex Corp.');
    await s.write(2, 'Bob Jones works at Initech.');
    if (name === 'majordomus-literal') {
      const got = await s.read('Globex');
      assert.deepEqual(got.memories.map((m) => m.seq), [1], name);
      assert.deepEqual(got.trace.terms, ['Globex']);
    } else {
      // both writes match "work"; the one matching the name too ranks first and both are
      // handed over in write order
      const got = await s.read('Where does Alice Smith work?');
      assert.deepEqual(got.memories.map((m) => m.seq), [1, 2], name);
      assert.deepEqual(got.trace.terms, ['Alice', 'Smith', 'work']);
      assert.equal(got.trace.matched, 2);
    }
    // only the records are staged, so the skeleton init wrote is not a source
    const staged = execFileSync('git', ['diff', '--cached', '--name-only'], { cwd: s.dir, env: isolatedEnv(), encoding: 'utf8' });
    assert.deepEqual(staged.trim().split('\n').map((f) => path.basename(f)), ['w0001.md', 'w0002.md']);
    assert.deepEqual((await s.read('reproduce')).trace.foreign_results, 0);
    // once it is staged, its documents answer a word like this one, and are not memories
    execFileSync('git', ['add', '-A'], { cwd: s.dir, env: isolatedEnv() });
    const foreign = await s.read('reproduce');
    assert.ok(foreign.trace.foreign_results > 0, name);
    assert.deepEqual(foreign.memories, []);
    await s.close();
    assert.equal(fs.existsSync(s.dir), false);
  }
});

test('the structured store folds each write into one state and loses a write visibly', async () => {
  assert.deepEqual(parseState('```json\n{"a": 1}\n```'), { a: 1 });
  assert.throws(() => parseState('3'), /not an object/);
  assert.throws(() => parseState('prose'));
  assert.match(structuredMessage({ schema: null, setup: null, state: {}, statement: 's' }),
    /^Schema:\n\(none\)\n\nInstance setup:\n\(none\)\n\nCurrent state:\n\{\}\n\nStatement:\ns$/);
  const seen = [];
  let fail = false;
  const transport = {
    name: 't',
    async call({ model, system, message }) {
      seen.push({ model, system, message });
      if (fail) return { text: 'not json', usage: { input_tokens: 1, output_tokens: 1, cost_usd: 0.5, models: ['m'] } };
      const n = seen.length;
      return { text: JSON.stringify({ writes: n }), usage: { input_tokens: 2, output_tokens: 3, cost_usd: 0.25, models: ['m'] } };
    },
  };
  assert.equal(adapters().structured, undefined);
  const a = adapters({ transport, structuredModel: 'model-x' })['structured-store'];
  assert.match(a.description, /model-x/);
  const s = await a.open({ id: 'x', schema: 'objects: {}' });
  assert.deepEqual(await s.write(0, 'Split evenly.'), { latency_ms: 0 });
  const w = await s.write(1, 'Alice joined.');
  assert.deepEqual(w.usage, { input_tokens: 2, output_tokens: 3, cost_usd: 0.25, models: ['m'] });
  assert.equal(seen[0].model, 'model-x');
  assert.match(seen[0].system, /structured memory store/);
  assert.match(seen[0].message, /objects: \{\}[\s\S]*Split evenly\.[\s\S]*Alice joined\./);
  fail = true;
  const lost = await s.write(2, 'Bob left.');
  assert.match(lost.error, /^ingest: /);
  assert.equal(lost.usage.cost_usd, 1);
  const got = await s.read('q');
  assert.deepEqual(got.memories.map((m) => m.seq), [0, -1]);
  assert.equal(got.memories[1].text, 'Structured store state (JSON): {"writes":1}');
  await s.close();
  const plain = await a.open({ id: 'y', schema: null });
  assert.deepEqual((await plain.read('q')).memories.map((m) => m.seq), [-1]);
});

test('write cost counts toward the cost of a correct answer', async () => {
  const run = realLike(await fixtureRun('full-history'), 'structured-store');
  run.writes[0].usage = { cost_usd: 1 };
  run.writes[1].error = 'ingest: x';
  run.reads.forEach((r) => { r.synthesis.usage.cost_usd = 0.5; });
  const methodology = { version: 1, taxonomy_baseline: 'full-history', dataset: { repository: 'r', url: 'u', commit: 'c' }, published: [] };
  const [r] = buildReport([run], methodology).results;
  assert.equal(r.cost.write_usd, 1);
  assert.equal(r.write_errors, 1);
  assert.equal(r.cost.per_correct_answer_usd, (1 + 1) / 2);
});

test('the page states only what the report derives, and escapes what it embeds', () => {
  const file = new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url);
  const report = JSON.parse(fs.readFileSync(file, 'utf8'));
  const h = headline(report);
  const best = bestMajordomus(report, 'end_to_end');
  assert.equal(h.adapter, best.adapter.name);
  assert.equal(h.e2e.f1, best.f1.mean);
  for (const r of report.results) {
    if (r.suite === 'end_to_end' && r.adapter.kind === 'majordomus' && !wholeHistory(r)) {
      assert.ok(r.f1.mean <= h.e2e.f1);
    }
  }
  assert.ok(Math.abs(h.xmemory.f1 - 0.971) < 1e-9);
  assert.ok(Math.abs(h.xmemory.accuracy - 0.952) < 1e-9);
  const sw = report.results.find((r) => r.suite === 'splitwise' && r.adapter.name === h.adapter
    && r.methodology_version === best.methodology_version && r.build === best.build);
  assert.equal(h.splitwise.all, sw.accuracy_all_reads.mean);
  const heldOf = (r) => r.partitions?.find((x) => x.name === 'held_out') ?? r.pooled;
  assert.equal(h.splitwise.errors, heldOf(sw).errors);
  const errored = structuredClone(report);
  const ew = errored.results.find((r) => r.suite === 'splitwise' && r.adapter.name === h.adapter
    && r.methodology_version === best.methodology_version && r.build === best.build);
  heldOf(ew).errors = 3;
  assert.match(renderPage(errored), /3 of \d+ reads errored and count as wrong/);
  heldOf(ew).errors = 0;
  assert.doesNotMatch(renderPage(errored), /reads errored/);
  // a result that handed over the whole history is never the headline, in either suite
  for (const suite of ['end_to_end', 'splitwise']) {
    for (const r of report.results.filter((x) => x.suite === suite && x.adapter.kind === 'majordomus')) {
      if (wholeHistory(r)) assert.notEqual(r, bestMajordomus(report, suite));
    }
  }
  assert.ok(report.results.some(wholeHistory), 'the recorded runs hold a whole-history result');
  assert.equal(wholeHistory(best), false);
  // a loss to the ceiling is named only when the paired test of the same version measures one
  const ceilPair = (r) => r.paired.comparisons.find((c) => c.suite === 'end_to_end'
    && c.methodology_version === best.methodology_version && [c.a, c.b].includes(best.label) && [c.a, c.b].includes('full-history'));
  const cpair = ceilPair(report);
  const e2eText = (r) => story(r).find((x) => x.id === 'end-to-end').text;
  if (!cpair.f1.excludes_zero) {
    assert.match(h.title, /within the noise of the full history \(\u2212\d+\.\d\d pp\)/);
    assert.match(h.finding, /Against the full history the paired 95.% interval is \[[^\]]+\], which covers zero: no measured difference\./);
    assert.match(h.finding, /On \d+.% of the questions the whole history fits \d+ tokens, so nothing had to be selected there\./);
    assert.match(e2eText(report), /points more: no measured difference, paired /);
  }
  const lossy = structuredClone(report);
  const lp = ceilPair(lossy);
  const s1 = lp.a === best.label ? -1 : 1;
  lp.f1 = { ...lp.f1, difference: 0.02 * s1, ci: s1 < 0 ? [-0.03, -0.01] : [0.01, 0.03], excludes_zero: true };
  assert.match(headline(lossy).title, /measurably below the full history \(\u22122\.00 pp\)/);
  assert.match(headline(lossy).finding, /\[\u22123\.00 pp, \u22121\.00 pp\], which excludes zero\./);
  assert.match(e2eText(lossy), /points more: a measured loss, paired \u2212/);
  const unpaired = { ...report, paired: { comparisons: report.paired.comparisons.filter((c) => c !== cpair) } };
  assert.match(headline(unpaired).title, /pp from the full history, with no paired test/);
  assert.doesNotMatch(headline(unpaired).finding, /paired 95.% interval/);
  assert.match(e2eText(unpaired), /points more: no measured difference, no paired comparison\./);
  // above its ceiling, with a measured gain: the direction is said, never a loss
  const above = structuredClone(report);
  const ab = bestMajordomus(above, 'end_to_end');
  const abCeil = above.results.find((r) => r.suite === 'end_to_end' && r.adapter.name === 'full-history'
    && r.methodology_version === ab.methodology_version);
  abCeil.f1.mean = ab.f1.mean - 0.02;
  const ap = ceilPair(above);
  const s2 = ap.a === ab.label ? 1 : -1;
  ap.f1 = { ...ap.f1, difference: 0.02 * s2, ci: s2 > 0 ? [0.01, 0.03] : [-0.03, -0.01], excludes_zero: true };
  assert.match(headline(above).title, /measurably above the full history \(\+2\.00 pp\)/);
  assert.match(e2eText(above), /2\.00 points less: a measured gain for the adapter, paired \+2\.00/);
  assert.equal(versusCeiling(above, ab, abCeil).verdict, 'gain');
  // a ceiling under another synthesis or judge is no ceiling of this result
  const otherJudge = structuredClone(report);
  otherJudge.results.filter((r) => r.adapter.name === 'full-history').forEach((r) => { r.llm = { ...r.llm, judge_model: 'another' }; });
  assert.doesNotMatch(headline(otherJudge).finding, /ceiling/);
  assert.doesNotMatch(e2eText(otherJudge), /Handing over the whole history/);
  assert.ok(sameSetup(best, best) && !sameSetup(best, { ...best, dataset_commit: 'x' }));
  const uncapped = { ...report, results: report.results.filter((r) => !(r.adapter.name === 'full-history'
    && r.methodology_version === best.methodology_version)) };
  assert.doesNotMatch(headline(uncapped).finding, /ceiling/);
  const nofit = structuredClone(report);
  bestMajordomus(nofit, 'end_to_end').budget = null;
  assert.doesNotMatch(headline(nofit).finding, /fit the budget whole/);
  const eb = errored.results.find((r) => r.suite === 'end_to_end' && r.adapter.name === h.adapter
    && r.methodology_version === best.methodology_version && r.build === best.build);
  eb.budget = { tokens: 1, mean_used: 1, fits_budget_share: 1, rungs: {} };
  assert.notEqual(headline(errored).adapter === h.adapter && headline(errored).e2e.f1 === h.e2e.f1, true);
  const swAll = errored.results.filter((r) => r.suite === 'splitwise');
  swAll.forEach((r) => { r.budget = { tokens: 1, mean_used: 1, fits_budget_share: 1, rungs: {} }; });
  assert.equal(headline(errored).splitwise, null);
  const steps = reproduce(report).split('\n');
  assert.equal(steps[0], 'scripts/memory-bench.mjs fetch');
  for (const r of report.results) {
    assert.ok(steps.some((l) => l.includes(`--suite ${r.suite} --adapter ${r.adapter.name} `)), r.label);
  }
  const html = renderPage(report);
  assert.match(html, /^<!DOCTYPE html>/);
  assert.match(html, /<td class="(whitespace-nowrap )?py-2 pr-3">End-to-end( <span[^>]*>v\d+<\/span>)?<\/td>/);
  assert.doesNotMatch(html, /end-to_end/);
  const design = designOf();
  assert.equal(design.themeClass, 'dark');
  assert.equal(design.themeKey, 'color-theme');
  assert.ok(html.includes('data-theme-class="dark"'));
  assert.ok(html.includes(design.surface));
  assert.doesNotMatch(html, /\b(text|bg|border)-(gray|blue)-\d/);
  const bare = fs.mkdtempSync(path.join(os.tmpdir(), 'design-'));
  fs.writeFileSync(path.join(bare, 'surface.css'), ':root{}');
  fs.writeFileSync(path.join(bare, 'tokens.yaml'), 'theme:\n  other: x\n');
  assert.deepEqual(designOf(new URL(`file://${bare}/`)), { surface: ':root{}', themeClass: null, themeKey: null });
  fs.rmSync(bare, { recursive: true, force: true });
  assert.ok(html.includes(`<h1>${h.title}</h1>`));
  assert.match(html, /reported by xmemory, not reproduced here/);
  assert.equal(html.match(/echarts\.init\(/g).length, 1);
  const embedded = html.match(/<script type="application\/json" id="bench-data">([^<]*)<\/script>/)[1];
  assert.equal(JSON.parse(embedded).results.length, report.results.length);

  const hostile = structuredClone(report);
  hostile.results[0].failures[0].query = '</script><b>x</b>';
  hostile.dataset.repository = '<i>';
  assert.ok(!pageData(hostile).includes('<'));
  const h2 = renderPage(hostile);
  assert.ok(!h2.includes('</script><b>'));
  assert.ok(h2.includes('&lt;i&gt;'));

  const empty = { ...report, results: [], source_commits: [], majordomus_versions: [], published: [] };
  const he = headline(empty);
  assert.equal(he.e2e, null);
  assert.equal(he.splitwise, null);
  assert.equal(he.xmemory.f1, null);
  const page = renderPage(empty);
  assert.match(page, /has no recorded run/);
  assert.match(page, /not measured/);
  assert.match(page, /the judge here is not recorded/);
});

test('the story states the report\'s figures, and names where Majordomus is measured worse', () => {
  const file = new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url);
  const report = JSON.parse(fs.readFileSync(file, 'utf8'));
  const p100 = (x) => `${(x * 100).toFixed(2)} %`;
  const s = story(report);
  // the structured paragraph is written exactly when the report holds a structured-store run
  const hasStructured = report.results.some((r) => /^majordomus-structured-\d+$/.test(r.adapter.name));
  assert.ok(hasStructured, 'the recorded report holds structured-store runs');
  assert.deepEqual(s.map((x) => x.id), ['method', 'end-to-end', 'splitwise', 'forms', 'structured', 'worse', 'failures', 'cost']);
  const best = bestMajordomus(report, 'end_to_end');
  const e2e = s.find((x) => x.id === 'end-to-end');
  assert.ok(e2e.text.includes(`scores ${p100(best.f1.mean)} micro F1`));
  assert.ok(e2e.text.includes(`at most ${best.budget.tokens} tokens`));
  const bm = report.results.find((r) => r.suite === 'end_to_end' && r.adapter.name === `bm25@${best.budget.tokens}`
    && r.methodology_version === best.methodology_version);
  assert.ok(e2e.text.includes(`scores ${p100(bm.f1.mean)}.`));
  assert.deepEqual(e2e.data[0], [best.label, `${p100(best.f1.mean)} ± ${(best.f1.stddev * 100).toFixed(2)} pt`]);
  // the Splitwise paragraph states the same figure the tile does
  assert.ok(s.find((x) => x.id === 'splitwise').text.includes(p100(headline(report).splitwise.accuracy)));

  // a paired difference turns with its sides; a pair the report lacks is null
  const c = report.paired.comparisons.find((x) => x.f1?.ci);
  const ab = pairedOf(report, c.suite, c.a, c.b, 'f1');
  const ba = pairedOf(report, c.suite, c.b, c.a, 'f1');
  assert.equal(ab.difference, -ba.difference);
  assert.deepEqual(ab.ci, [-ba.ci[1], -ba.ci[0]]);
  assert.equal(pairedOf(report, c.suite, c.a, 'no-such-adapter', 'f1'), null);

  // worse means below a retrieving baseline, with an interval wholly under zero
  const kind = new Map(report.results.map((r) => [r.label || r.adapter.name, r.adapter.kind]));
  const worse = measuredWorse(report);
  assert.ok(worse.length > 0, 'the recorded runs hold a measured loss');
  for (const w of worse) {
    assert.equal(kind.get(w.mine), 'majordomus');
    assert.equal(kind.get(w.other), 'baseline');
    assert.ok(!/^full-history( \(v\d+\))?$/.test(w.other), `${w.other} is the ceiling, not a rival`);
    assert.ok(w.ci[1] < 0, `${w.mine} - ${w.other}`);
  }
  assert.ok(worse.every((w, i) => i === 0 || worse[i - 1].difference <= w.difference));
  // the story counts the losses of its own methodology version only
  const own = measuredWorse(atVersion(report, best.methodology_version));
  assert.ok(own.length <= worse.length);
  if (!own.length) assert.match(s.find((x) => x.id === 'worse').text, /no paired comparison finds a Majordomus adapter below/);
  // a loss at the lead's version is counted and named
  const lost = structuredClone(report);
  const lc = lost.paired.comparisons.find((c) => c.methodology_version === best.methodology_version && c.suite === 'end_to_end'
    && [c.a, c.b].includes(best.label) && [c.a, c.b].some((x) => x.startsWith('bm25@')));
  const sign = lc.a === best.label ? -1 : 1;
  lc.f1 = { ...lc.f1, difference: 0.1 * sign, ci: sign < 0 ? [-0.15, -0.05] : [0.05, 0.15], excludes_zero: true };
  const all = measuredWorse(atVersion(lost, best.methodology_version));
  assert.ok(all.length > 0);
  assert.match(story(lost).find((x) => x.id === 'worse').text, new RegExp(`^Under methodology version \\d+ and each suite.s primary metric \\(micro F1 end-to-end, accuracy on Splitwise\\), ${all.length} paired comparisons? finds?`));
  const none = { ...report, paired: { comparisons: [] } };
  assert.deepEqual(measuredWorse(none), []);
  assert.match(story(none).find((x) => x.id === 'worse').text, /^Under methodology version \d+ and each suite.s primary metric, no paired comparison finds/);
  const w1 = structuredClone(report);
  const src = lc;
  w1.paired.comparisons = [src];
  w1.results = w1.results.map((r) => ({ ...r, methodology_version: best.methodology_version }));
  assert.match(story(w1).find((x) => x.id === 'worse').text, /^Under methodology version \d+ and each suite.s primary metric \(micro F1 end-to-end, accuracy on Splitwise\), 1 paired comparison finds/);
  // an interval the report could not draw is said so
  const coarse = structuredClone(src);
  coarse[PRIMARY_OF(coarse.suite)].ci = null;
  coarse.interval = null;
  const nb = { ...report, paired: { comparisons: [coarse] } };
  assert.deepEqual(measuredWorse(nb), []);

  // the losses card names its metric and the budgets, and does not hide a loss only F1 measures
  const v = best.methodology_version;
  const here = atVersion(report, v);
  const f1Loss = here.paired.comparisons.find((c) => c.suite === 'splitwise' && c.f1.excludes_zero
    && !c.accuracy.excludes_zero && [c.a, c.b].some((l) => l.startsWith('majordomus-recall-'))
    && [c.a, c.b].some((l) => l.startsWith('bm25@')));
  assert.ok(f1Loss, 'the recorded runs hold a Splitwise loss that only F1 measures');
  const mine = [f1Loss.a, f1Loss.b].find((l) => l.startsWith('majordomus-'));
  const rival = [f1Loss.a, f1Loss.b].find((l) => l !== mine);
  assert.ok(measuredWorse(here, 'f1').some((w) => w.mine === mine && w.metric === 'f1'));
  assert.ok(!measuredWorse(here).some((w) => w.mine === mine && w.other === rival && w.suite === 'splitwise'));
  const card = s.find((x) => x.id === 'worse').text;
  assert.match(card, /accuracy −\d+\.\d+.pp \[[^\]]+\] \(unequal budgets, 256 tokens and 1024 tokens\)/);
  assert.ok(card.includes('Under micro F1 on every suite, '), card);
  assert.ok(card.includes(` adding ${mine} against ${rival} on splitwise, F1 `), card);
  // only F1 finds a loss: the card says none under the primary metric, then names it
  const onlyF1 = { ...here, paired: { ...here.paired, comparisons: [f1Loss] } };
  assert.match(story(onlyF1).find((x) => x.id === 'worse').text,
    /^Under methodology version \d+ and each suite.s primary metric, no paired comparison finds .*\. Under micro F1 on every suite, 1 do: .*F1 −7\.04.pp/);
  // equal budgets say nothing; a result without a budget is named so
  assert.equal(unequalBudgets(report, mine, mine), '');
  const fhRow = here.results.find((r) => r.adapter.name === 'full-history');
  assert.match(unequalBudgets(here, mine, fhRow.label || fhRow.adapter.name), /^ \(unequal budgets, \d+ tokens and no budget\)$/);
  // the paired table reads each suite's primary metric, by name
  const table = renderPage(report);
  assert.match(table, /higher in accuracy|no measured difference in accuracy/);
  assert.match(table, /no measured difference in F1/);
  assert.match(table, /\(unequal budgets, 256 tokens and 1024 tokens\)/);
  // runs are counted for the stated version, the others apart
  const total = report.results.reduce((n, r) => n + r.run_count, 0);
  const curRuns = report.results.filter((r) => r.methodology_version === report.methodology_version)
    .reduce((n, r) => n + r.run_count, 0);
  assert.ok(total > curRuns, 'the recorded runs span versions');
  assert.equal(runsByVersion(report), `${curRuns} under version ${report.methodology_version}, ${total - curRuns} under other versions, reported apart`);
  assert.equal(runsByVersion({ ...report, results: report.results.filter((r) => r.methodology_version === report.methodology_version) }),
    `${curRuns} under version ${report.methodology_version}`);
  assert.ok(table.includes(`<code>${curRuns} under version`));
  // reads are counted per run, or said pooled when runs differ
  assert.match(s.map((x) => x.text).join(' '), /over 3 runs of \d+ reads each\./);
  const uneven = structuredClone(report);
  bestMajordomus(uneven, 'end_to_end').pooled.reads += 1;
  assert.match(story(uneven).map((x) => x.text).join(' '), /over 3 runs of \d+ reads pooled\./);
  // the card counts its own version, and says how many losses the other versions hold
  const elsewhere = measuredWorse(report).length - measuredWorse(here).length;
  assert.ok(elsewhere > 0, 'the recorded runs hold losses under other versions');
  assert.ok(card.startsWith(`Under methodology version ${v} and each suite's primary metric`), card);
  assert.match(card, /Earlier or other methodology versions hold \d+ more such loss(es)?, reported apart in the table\./);
  assert.doesNotMatch(story(here).find((x) => x.id === 'worse').text, /Earlier or other methodology versions/);
  // the ceiling's gap is said to be between unequal budgets, in the header and the story
  // and how many runs the ceiling rests on, which may be fewer than the adapter's
  const hc = headline(report);
  assert.ok(hc.finding.includes(`; the full history ${hc.facts.ceiling_runs} run(s).`), hc.finding);
  assert.match(hc.title, /^Within \d+ tokens, Majordomus is /);
  assert.match(s.map((x) => x.text).join(' '), /Handing over the whole history, no budget against its \d+ tokens, scores/);
  assert.match(s.map((x) => x.text).join(' '), /Majordomus minus BM25 in micro F1 is /);
  // accuracy is drawn over every read: an errored read counts wrong in the curves too
  const swCurves = budgetCurves(report, 'splitwise');
  for (const line of swCurves.series) {
    for (const p of line.points) {
      const r = report.results.find((x) => (x.label || x.adapter.name) === p.label && x.suite === 'splitwise');
      assert.equal(p.value, r.accuracy_all_reads.mean, p.label);
    }
  }

  // the budget curves: one line per Majordomus build and one for BM25, points in budget order
  const cur = { ...report, results: report.results.filter((r) => r.methodology_version === report.methodology_version) };
  const cv = budgetCurves(cur, 'splitwise');
  assert.equal(cv.ceiling_label, 'full history');
  assert.match(budgetCurves(report, 'splitwise').ceiling_label, /^full history \(v\d+\)$/);
  assert.deepEqual(cv.budgets, [256, 512, 1024]);
  assert.ok(cv.series.some((x) => x.name === 'bm25' && x.kind === 'baseline'));
  assert.ok(cv.series.every((x) => x.points.every((p, i) => i === 0 || x.points[i - 1].budget < p.budget)));
  assert.ok(cv.series.filter((x) => x.kind === 'majordomus').every((x) => /^majordomus-recall@[0-9a-f]+$/.test(x.name)));
  assert.equal(cv.metric, 'accuracy');
  assert.ok(Math.abs(cv.published - 0.952) < 1e-9);
  // the ceiling is the version's own full history, and none while that is not measured
  const fh = cur.results.filter((r) => r.suite === 'splitwise' && r.adapter.name === 'full-history');
  if (fh.length) assert.ok(fh.some((r) => r.accuracy.mean === cv.ceiling));
  else assert.equal(cv.ceiling, null);
  const swFull = report.results.find((r) => r.suite === 'splitwise' && r.adapter.name === 'full-history');
  const withFull = { ...cur, results: [...cur.results.filter((r) => r.adapter.name !== 'full-history'),
    { ...swFull, methodology_version: report.methodology_version }] };
  assert.equal(budgetCurves(withFull, 'splitwise').ceiling, swFull.accuracy.mean);
  // the Splitwise ceiling is stated for the same half as the figure beside it
  const swText = (r) => story(r).find((x) => x.id === 'splitwise').text;
  const v3fh = cur.results.find((r) => r.suite === 'splitwise' && r.adapter.name === 'full-history');
  if (v3fh?.partitions?.length) {
    const hh = v3fh.partitions.find((x) => x.name === 'held_out').accuracy_all_reads.mean;
    assert.ok(swText(report).includes(`answers ${p100(hh)} of the same half (${p100(v3fh.accuracy_all_reads.mean)} of every read)`), swText(report));
  }
  const noHalves = structuredClone(report);
  noHalves.results.filter((r) => r.adapter.name === 'full-history').forEach((r) => { delete r.partitions; });
  assert.match(swText(noHalves), /of every read; its halves are not measured\./);
  const noHeld = structuredClone(report);
  noHeld.results.forEach((r) => { delete r.partitions; });
  assert.doesNotMatch(swText(noHeld), /of the same half|halves are not measured/);
  const bare = budgetCurves({ ...report, results: [], published: [] }, 'end_to_end');
  assert.deepEqual([bare.budgets, bare.series, bare.ceiling, bare.published], [[], [], null, null]);
  const unbuilt = structuredClone(cur);
  unbuilt.results.filter((r) => r.adapter.kind === 'majordomus').forEach((r) => { r.build = null; });
  assert.ok(budgetCurves(unbuilt, 'end_to_end').series.some((x) => x.name === 'majordomus-recall'));

  // the page carries the story, the curves, the comparisons and the glossary
  const html = renderPage(report);
  for (const para of s) assert.ok(html.includes(`id="story-${para.id}"`), para.id);
  for (const [term] of GLOSSARY) assert.ok(html.includes(`<span>${term}</span>`), term);
  assert.match(html, /data-accordion="collapse"/);
  assert.match(html, /alpinejs@3\.17\.1\/dist\/cdn\.min\.js/);
  for (const id of ['budget', 'rungs', 'halves', 'tokens', 'forest']) assert.ok(html.includes(`id="chart-${id}"`), id);
  const data = JSON.parse(pageData(report));
  assert.equal(data.paired.length, report.paired.comparisons.length);
  assert.deepEqual(data.curves.splitwise, budgetCurves(report, 'splitwise'));
  assert.deepEqual(JSON.parse(pageData({ ...report, paired: undefined })).paired, []);

  // a report without Majordomus runs says what is not measured, and states no cost
  const bareStory = story({ ...report, results: report.results.filter((r) => r.adapter.kind !== 'majordomus') });
  assert.match(bareStory.find((x) => x.id === 'end-to-end').text, /not measured/);
  assert.match(bareStory.find((x) => x.id === 'splitwise').text, /not measured/);
  assert.match(bareStory.find((x) => x.id === 'failures').text, /not measured/);
  assert.equal(bareStory.find((x) => x.id === 'cost'), undefined);
  const noLlm = story({ ...report, results: [] });
  assert.match(noLlm[0].text, /synthesis model \(not recorded\)/);
});

test('the story never mixes two methodology versions', () => {
  const file = new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url);
  const report = JSON.parse(fs.readFileSync(file, 'utf8'));
  const versions = new Set(report.results.map((r) => r.methodology_version));
  assert.ok(versions.size > 1, 'the recorded runs span methodologies');
  const lead = bestMajordomus(report, 'end_to_end');
  const at = atVersion(report, lead.methodology_version);
  assert.ok(at.results.length > 0 && at.results.every((r) => r.methodology_version === lead.methodology_version));
  // the ceiling the end-to-end paragraph states is the full history of the lead's version
  // (absent while the version has no full-history run: then no ceiling is stated at all)
  const withCeiling = structuredClone(report);
  const older = withCeiling.results.find((r) => r.suite === 'end_to_end' && r.adapter.name === 'full-history');
  withCeiling.results.push({ ...structuredClone(older), methodology_version: lead.methodology_version,
    label: 'full-history', f1: { ...older.f1, mean: 0.987654 } });
  const fh = atVersion(withCeiling, lead.methodology_version).results
    .filter((r) => r.suite === 'end_to_end' && r.adapter.name === 'full-history')
    .sort((a, b) => b.run_count - a.run_count)[0];
  const e2e = story(withCeiling).find((x) => x.id === 'end-to-end');
  assert.deepEqual(e2e.data.find(([k]) => k === 'full-history'), ['full-history', `${(fh.f1.mean * 100).toFixed(2)} %`]);
  const bare = structuredClone(report);
  bare.results = bare.results.filter((r) => !(r.adapter.name === 'full-history' && r.methodology_version === lead.methodology_version));
  assert.equal(story(bare).find((x) => x.id === 'end-to-end').data.find(([k]) => k === 'full-history'), undefined);
  // a comparison that names another version is left out; one that names none is kept
  const tagged = structuredClone(report);
  const own = (c) => c.methodology_version === lead.methodology_version;
  const i = report.paired.comparisons.findIndex(own);
  const j = report.paired.comparisons.findIndex((c) => !own(c));
  tagged.paired.comparisons[i].methodology_version = lead.methodology_version + 1;
  delete tagged.paired.comparisons[j].methodology_version;
  const kept = atVersion(tagged, lead.methodology_version).paired.comparisons;
  assert.equal(kept.length, report.paired.comparisons.filter(own).length);
  assert.ok(kept.includes(tagged.paired.comparisons[j]) && !kept.includes(tagged.paired.comparisons[i]));
  assert.equal(atVersion({ ...report, paired: undefined }, 2).paired, undefined);
  // the methodology line says when the story's version is not the report's current one
  const later = { ...report, methodology_version: lead.methodology_version + 1 };
  const same = { ...report, methodology_version: lead.methodology_version };
  assert.equal(story(later)[0].data[0][1], `measured under version ${lead.methodology_version}; version ${lead.methodology_version + 1} has no Majordomus result eligible for the headline yet`);
  assert.match(headline(later).finding, new RegExp(`\\(measured under version ${lead.methodology_version}; version ${lead.methodology_version + 1} has no Majordomus result eligible for the headline yet\\)`));
  assert.equal(headline(same).older, null);
  assert.equal(story(same)[0].data[0][1], `version ${lead.methodology_version}`);
  // budget curves split a family that spans versions
  const mixed = structuredClone(report);
  mixed.results.find((r) => r.suite === 'end_to_end' && r.adapter.name === 'bm25@256').methodology_version = 9;
  const names = budgetCurves(mixed, 'end_to_end').series.map((x) => x.name);
  assert.ok(names.includes('bm25 (v9)') && names.some((n) => /^bm25 \(v\d\)$/.test(n) && n !== 'bm25 (v9)'), names.join(', '));
  const single = { ...report, results: report.results.filter((r) => r.methodology_version === report.methodology_version) };
  assert.ok(budgetCurves(single, 'end_to_end').series.every((x) => !/\(v\d+\)$/.test(x.name)));
  assert.equal(JSON.parse(pageData(report)).version, report.methodology_version);
});

test('the headline is the current methodology\'s, even when an older one scored higher', () => {
  const file = new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url);
  const report = JSON.parse(fs.readFileSync(file, 'utf8'));
  const old = bestMajordomus(report, 'end_to_end');
  const v = old.methodology_version;
  // a newer version's run of the same adapter that scores lower still takes the headline
  const fixture = structuredClone(report);
  fixture.methodology_version = v + 1;
  const newer = { ...structuredClone(old), methodology_version: v + 1, label: `${old.adapter.name}@new`,
    f1: { ...old.f1, mean: old.f1.mean - 0.2 } };
  const newerSw = { ...structuredClone(report.results.find((r) => r.suite === 'splitwise' && r.adapter.name === old.adapter.name && !wholeHistory(r))),
    methodology_version: v + 1, label: `${old.adapter.name}@new` };
  newerSw.accuracy_all_reads = { ...newerSw.accuracy_all_reads, mean: 0.5 };
  const ceiling = { ...structuredClone(report.results.find((r) => r.suite === 'end_to_end' && r.adapter.name === 'full-history')),
    methodology_version: v + 1 };
  ceiling.f1 = { ...ceiling.f1, mean: 0.99 };
  fixture.results.push(newer, newerSw, ceiling);
  const best = bestMajordomus(fixture, 'end_to_end');
  assert.equal(best.methodology_version, v + 1);
  assert.ok(best.f1.mean < old.f1.mean);
  const h = headline(fixture);
  assert.equal(h.e2e.f1, newer.f1.mean);
  assert.equal(h.version, v + 1);
  assert.equal(h.older, null);
  assert.equal(h.splitwise.accuracy, 0.5);
  assert.equal(h.facts.ceiling, 0.99);
  assert.match(h.title, /the full history/);
  assert.ok(renderPage(fixture).includes(`<h1>${h.title}</h1>`));
  // the current version without a Majordomus run: the newest older version, and the page says so
  const pending = { ...report, methodology_version: v + 1 };
  assert.equal(bestMajordomus(pending, 'end_to_end').methodology_version, v);
  assert.match(headline(pending).finding, new RegExp(`version ${v + 1} has no Majordomus result eligible for the headline yet`));
  // a headline result with no full-history beside it states its runs and its version
  const lone = { ...pending, results: [old] };
  assert.match(headline(lone).finding, new RegExp(`^${old.adapter.name}, ${old.run_count} run\\(s\\) \\(measured under version ${v}`));
});

test('the story reads the Splitwise row by question form and names the structured store', () => {
  const file = new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url);
  const report = JSON.parse(fs.readFileSync(file, 'utf8'));
  // without the breakdown or a structured run, neither paragraph is written
  const bare = structuredClone(report);
  bare.results = bare.results.filter((r) => !/^majordomus-structured-/.test(r.adapter.name));
  bare.results.forEach((r) => { delete r.by_form; });
  assert.ok(!story(bare).some((x) => x.id === 'forms' || x.id === 'structured'));
  const fx = structuredClone(report);
  fx.results = fx.results.filter((r) => !/^majordomus-structured-/.test(r.adapter.name));
  const lead = bestMajordomus(fx, 'end_to_end');
  const sw = fx.results.filter((r) => r.suite === 'splitwise' && r.adapter.name === lead.adapter.name
    && r.methodology_version === lead.methodology_version && !wholeHistory(r))
    .sort((a, b) => (a.runs.at(-1) < b.runs.at(-1) ? 1 : -1))[0];
  sw.by_form = { count: { reads: 100, accuracy_all_reads: 0.42 }, lookup: { reads: 100, accuracy_all_reads: 0.95 },
    aggregate: { reads: 50, accuracy_all_reads: 0.02 } };
  const forms = story(fx).find((x) => x.id === 'forms');
  assert.match(forms.text, /answers 95\.00.% of 100 lookups, 42\.00.% of 100 counts, 2\.00.% of 50 aggregates such as balances on Splitwise/);
  assert.deepEqual(forms.data.map(([k]) => k), ['lookup (100 reads)', 'count (100 reads)', 'aggregate (50 reads)']);
  // a structured run at a budget recall also ran, and one at a budget it did not
  const mk = (b, acc, cost) => ({ ...structuredClone(sw), adapter: { name: `majordomus-structured-${b}`, kind: 'majordomus' },
    label: `majordomus-structured-${b}`, budget: { ...sw.budget, tokens: b },
    accuracy_all_reads: { ...sw.accuracy_all_reads, mean: acc }, cost: { ...sw.cost, per_correct_answer_usd: cost } });
  fx.results.push(mk(512, 0.9, 0.01), mk(256, 0.8, null), mk(77, 0.5, null));
  const st = story(fx).find((x) => x.id === 'structured');
  const recall256 = fx.results.find((r) => r.suite === 'splitwise' && r.adapter.name === 'majordomus-recall-256'
    && r.methodology_version === lead.methodology_version);
  assert.match(st.text, new RegExp(`answers 50\\.00.% at 77 tokens; 80\\.00.% at 256 tokens \\(recall: ${(recall256.accuracy_all_reads.mean * 100).toFixed(2)}.%\\); 90\\.00.% at 512 tokens`));
  assert.match(st.text, /charged to the writes\.$/);
  assert.deepEqual(st.data.map(([k]) => k), ['majordomus-structured-77', 'majordomus-structured-256', 'majordomus-structured-512']);
  fx.results.find((r) => r.adapter.name === 'majordomus-structured-77').cost.per_correct_answer_usd = 0.02;
  assert.match(story(fx).find((x) => x.id === 'structured').text, /: \$0\.0200 per correct answer at 77 tokens\.$/);
  // a structured run without a recorded budget says so
  fx.results = fx.results.filter((r) => !/structured-(77|256|512)/.test(r.adapter.name));
  fx.results.push({ ...mk(9, 0.4, null), budget: null, adapter: { name: 'majordomus-structured-9', kind: 'majordomus' } });
  assert.match(story(fx).find((x) => x.id === 'structured').text, /40\.00.% at an unrecorded budget of/);
  assert.ok(renderPage(fx).includes('id="chart-forms"'));
});

test('the page keeps versions, builds and kinds apart where the review found them mixed', () => {
  const file = new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url);
  const report = JSON.parse(fs.readFileSync(file, 'utf8'));
  const lead = bestMajordomus(report, 'end_to_end');
  const v = lead.methodology_version;
  // the budget curves' ceiling is the full history of the curves' own version
  const ceil = structuredClone(report);
  const old = ceil.results.find((r) => r.suite === 'end_to_end' && r.adapter.name === 'full-history' && r.methodology_version !== v);
  assert.equal(budgetCurves({ ...ceil, results: ceil.results.filter((r) => !(r.adapter.name === 'full-history' && r.methodology_version === v)) }, 'end_to_end').ceiling, null);
  ceil.results.push({ ...structuredClone(old), methodology_version: v, f1: { ...old.f1, mean: 0.912345 } });
  assert.equal(budgetCurves(ceil, 'end_to_end').ceiling, 0.912345);
  assert.equal(budgetCurves({ ...report, results: [] }, 'end_to_end').ceiling, null);
  // one run measures no spread, and the page says so instead of writing 0.00
  const one = structuredClone(report);
  const l1 = bestMajordomus(one, 'end_to_end');
  l1.f1.stddev = null;
  assert.match(story(one).find((x) => x.id === 'end-to-end').data[0][1], /, spread not measured$/);
  assert.ok(renderPage(one).includes('spread not measured over'));
  // the headline states how many of its questions fit the budget whole, when it has a budget
  const lb = bestMajordomus(report, 'end_to_end');
  assert.match(renderPage(report), new RegExp(`${(lb.budget.fits_budget_share * 100).toFixed(0)}.% of the questions fit ${lb.budget.tokens} tokens whole`));
  const nob = structuredClone(report);
  bestMajordomus(nob, 'end_to_end').budget = null;
  assert.equal(headline(nob).e2e.budget, null);
  assert.ok(!renderPage(nob).includes('tokens whole;'));
  // model-assisted Majordomus is one family over the budgets, drawn as Majordomus is; the
  // recorded structured runs are set aside so that the fixture alone decides the family
  const fx = structuredClone(report);
  fx.results = fx.results.filter((r) => !/^majordomus-structured-/.test(r.adapter.name));
  const sw = (n) => fx.results.find((r) => r.suite === 'splitwise' && r.adapter.name === n && r.methodology_version === v
    && r.build === lead.build);
  for (const b of [256, 512, 1024]) {
    fx.results.push({ ...structuredClone(sw(`majordomus-recall-${b}`)), adapter: { name: `majordomus-structured-${b}`, kind: 'majordomus-assisted' },
      label: `majordomus-structured-${b}@${lead.build}`, accuracy_all_reads: { mean: 0.5 + b / 4096 } });
  }
  const fam = budgetCurves(fx, 'splitwise').series.find((x) => x.kind === 'majordomus-assisted');
  assert.match(fam.name, new RegExp(`^majordomus-structured@${lead.build}( \\(v${v}\\))?$`));
  assert.deepEqual(fam.points.map((p) => p.budget), [256, 512, 1024]);
  // beside a structured row, the recall row of the same build
  const st = story(fx).find((x) => x.id === 'structured');
  assert.ok(st.text.includes(`(recall: ${(sw('majordomus-recall-1024').accuracy_all_reads.mean * 100).toFixed(2)} %)`), st.text);
  assert.ok(renderPage(fx).includes('kind === \'majordomus-assisted\' ? t.pal[3]'));
  // by question form, the largest structured budget beside recall at the same budget and build
  const rc1024 = sw('majordomus-recall-1024');
  const st1024 = fx.results.find((r) => r.adapter.name === 'majordomus-structured-1024');
  st1024.by_form = { count: { reads: 100, accuracy_all_reads: 0.9 }, aggregate: { reads: 50, accuracy_all_reads: 0.8 } };
  const stf = story(fx).find((x) => x.id === 'structured').text;
  assert.ok(rc1024.by_form.count && rc1024.by_form.aggregate);
  assert.match(stf, /By the form of the question at 1024 tokens: counts 90\.00.%/);
  assert.ok(stf.includes(`aggregates such as balances 80.00`), stf);
  assert.ok(stf.includes(`(recall: ${(rc1024.by_form.aggregate.accuracy_all_reads * 100).toFixed(2)}`), stf);
  delete st1024.by_form;
  fx.results.filter((r) => /^majordomus-structured/.test(r.adapter.name)).forEach((r) => { delete r.by_form; });
  assert.doesNotMatch(story(fx).find((x) => x.id === 'structured').text, /By the form of the question/);
});

const PRIMARY_OF = (suite) => (suite === 'end_to_end' ? 'f1' : 'accuracy');

// ---------------------------------------------------------------- paired differences

function pairedRun(adapter, exactByRead, { scenarios = 4, perScenario = 3, error = null } = {}) {
  const reads = [];
  for (let s = 0; s < scenarios; s += 1) {
    for (let i = 0; i < perScenario; i += 1) {
      const key = `s${s}#${i}`;
      const exact = exactByRead(key, s, i);
      reads.push({
        scenario: `s${s}`, index: i, domain: 'd', categories: [], memories: [], query: 'q',
        label: 'l', prediction: exact ? 'l' : 'x', error: error && error(key) ? 'boom' : null,
        counts: error && error(key) ? null : {
          label_facts: 1, prediction_facts: 1, false_positives: exact ? 0 : 1,
          false_negatives: exact ? 0 : 1, precision: exact ? 1 : 0, recall: exact ? 1 : 0,
          f1: exact ? 1 : 0, exact,
        },
      });
    }
  }
  return {
    run_id: `${adapter}-${reads.length}`, suite: 'end_to_end', fake: false, adapter: { name: adapter },
    llm: { synthesis_model: 's', judge_model: 'j' }, methodology_version: 1,
    dataset: { commit: 'c' }, writes: [], reads,
  };
}

test('a paired difference resamples scenarios with a seed and reads A minus B', async () => {
  const { pairedDifference } = await import('./report.mjs');
  const good = pairedRun('a', () => true, { scenarios: 12 });
  const bad = pairedRun('b', (k, s, i) => i === 0, { scenarios: 12 });
  const d = pairedDifference([good], [bad], { iterations: 500, seed: 7 });
  assert.equal(d.scenarios, 12);
  assert.equal(d.reads, 36);
  assert.equal(d.unpaired_reads, 0);
  assert.equal(d.f1.a, 1);
  assert.ok(Math.abs(d.f1.b - 1 / 3) < 1e-12);
  assert.ok(Math.abs(d.accuracy.difference - 2 / 3) < 1e-12);
  // every scenario differs by the same amount, so every resample does too
  assert.ok(Math.abs(d.f1.ci[0] - d.f1.difference) < 1e-12);
  assert.ok(Math.abs(d.f1.ci[1] - d.f1.difference) < 1e-12);
  assert.equal(d.f1.excludes_zero, true);
  assert.equal(d.interval, 'percentile bootstrap');
  assert.deepEqual(pairedDifference([good], [bad], { iterations: 500, seed: 7 }), d);
});

test('a paired difference that covers zero is no difference, and few scenarios say so', async () => {
  const { pairedDifference, renderPaired } = await import('./report.mjs');
  // a wins scenario 0, b wins scenario 1: the resamples straddle zero
  const a = pairedRun('a', (k, s) => s === 0, { scenarios: 2 });
  const b = pairedRun('b', (k, s) => s === 1, { scenarios: 2 });
  const d = pairedDifference([a], [b], { iterations: 2000, seed: 1 });
  assert.equal(d.f1.difference, 0);
  assert.ok(d.f1.ci[0] < 0 && d.f1.ci[1] > 0);
  assert.equal(d.f1.excludes_zero, false);
  assert.match(d.interval, /^coarse: only 2 scenarios/);
  const md = renderPaired({ confidence: 0.95, iterations: 2000, seed: 1,
    comparisons: [{ suite: 'end_to_end', a: 'a', b: 'b', ...d }] }, 'end_to_end').join('\n');
  assert.match(md, /no measured F1 difference; coarse: only 2 scenarios/);
  assert.deepEqual(renderPaired({ comparisons: [] }, 'end_to_end'), []);
});

test('repeated runs are averaged per read before scenarios are resampled', async () => {
  const { pairedDifference, readTotals } = await import('./report.mjs');
  const right = pairedRun('a', () => true);
  const wrong = pairedRun('a', () => false);
  const t = readTotals([right, wrong]).get('s0#0').totals;
  assert.equal(t.exact, 0.5);
  assert.equal(t.scored, 1);
  const d = pairedDifference([right, wrong], [right], { iterations: 100, seed: 3 });
  assert.equal(d.runs.a, 2);
  assert.equal(d.reads, 12);
  assert.ok(Math.abs(d.accuracy.difference + 0.5) < 1e-12);
});

test('an errored read lowers the scored share, unpaired reads are counted, one scenario has no interval', async () => {
  const { pairedDifference, scoreTotals } = await import('./report.mjs');
  const a = pairedRun('a', () => true, { scenarios: 1, error: (k) => k === 's0#0' });
  const b = pairedRun('b', () => true, { scenarios: 1, perScenario: 4 });
  const d = pairedDifference([a], [b], { iterations: 10, seed: 1 });
  assert.equal(d.reads, 2);
  assert.equal(d.unpaired_reads, 1);
  assert.equal(d.unanswered_reads, 1);
  assert.equal(d.errors.a, 0);
  assert.equal(d.f1.ci, null);
  assert.equal(d.interval, 'not computed: fewer than two paired scenarios');
  assert.deepEqual(scoreTotals({ predFacts: 0, predCorrect: 0, labelFacts: 0, labelCaptured: 0,
    exact: 0, scored: 0 }), { f1: 0, accuracy: 0 });
});

test('a read one side never answered is left out of both sides, so it makes no difference', async () => {
  const { pairedDifference } = await import('./report.mjs');
  // B answered every read and missed the first of each scenario; A is the same system with the
  // read it would have missed errored instead: the comparison must find no difference at all
  const b = pairedRun('b', (k, s, i) => i !== 0, { scenarios: 12 });
  const a = pairedRun('a', (k, s, i) => i !== 0, { scenarios: 12, error: (k) => k.endsWith('#0') });
  const d = pairedDifference([a], [b], { iterations: 200, seed: 3 });
  assert.equal(d.reads, 24);
  assert.equal(d.unanswered_reads, 12);
  assert.equal(d.f1.difference, 0);
  assert.equal(d.accuracy.difference, 0);
  assert.deepEqual(d.accuracy.ci, [0, 0]);
});

test('the report compares every adapter pair inside one cohort and never across cohorts', async () => {
  const { pairedComparisons } = await import('./report.mjs');
  const runs = [pairedRun('a', () => true), pairedRun('b', () => false), pairedRun('c', () => true),
    { ...pairedRun('d', () => true), methodology_version: 2 }, { ...pairedRun('e', () => true), fake: true }];
  const p = pairedComparisons(runs, { iterations: 50 });
  assert.deepEqual(p.comparisons.map((c) => `${c.a}-${c.b}`), ['a-b', 'a-c', 'b-c']);
  assert.equal(p.seed, 20261202);
  const methodology = { version: 1, taxonomy_baseline: 'a', dataset: { repository: 'r', url: 'u', commit: 'c' }, published: [] };
  const report = buildReport(runs.slice(0, 2), methodology);
  assert.deepEqual(report.paired.comparisons.map((c) => `${c.a}-${c.b}`), ['a-b']);
  assert.match(renderMarkdown(report), /### Paired differences \(95% interval\)[\s\S]*`a` \| `b` \| 4 \/ 12/);
  // a report over two versions names the older version's rows and comparisons, never merges them
  const v2 = (r) => ({ ...r, methodology_version: 2, run_id: `${r.run_id}-v2` });
  const mixed = buildReport([...runs.slice(0, 2), v2(runs[0]), v2(runs[1])],
    { ...methodology, version: 2 });
  assert.deepEqual(mixed.results.map((r) => r.label).sort(), ['a', 'a (v1)', 'b', 'b (v1)']);
  assert.deepEqual(mixed.paired.comparisons.map((c) => `${c.a}-${c.b}@${c.methodology_version}`),
    ['a (v1)-b (v1)@1', 'a-b@2']);
  assert.equal(adapterLabel({ adapter: { name: 'x' } }, 3), 'x (v?)');
  assert.equal(adapterLabel({ adapter: { name: 'x' }, methodology_version: 3 }, 3), 'x');
  assert.equal(adapterLabel({ adapter: { name: 'x' }, methodology_version: 2 }), 'x');
  assert.equal(pairedComparisons([{ ...runs[0], methodology_version: undefined }, { ...runs[1], methodology_version: undefined }], { iterations: 5 })
    .comparisons[0].methodology_version, null);
});

test('the seeded generator is reproducible and uniform enough to resample', async () => {
  const { seededRandom } = await import('./report.mjs');
  const x = seededRandom(42);
  const y = seededRandom(42);
  const xs = Array.from({ length: 1000 }, () => x());
  assert.deepEqual(xs.slice(0, 5), Array.from({ length: 5 }, () => y()));
  assert.ok(xs.every((v) => v >= 0 && v < 1));
  assert.ok(Math.abs(xs.reduce((s, v) => s + v, 0) / xs.length - 0.5) < 0.05);
});

test('two builds of Majordomus are reported apart, and each still finds its baseline', async () => {
  const { adapterLabel, buildOf } = await import('./report.mjs');
  const base = { ...pairedRun('full-history', () => true), source: { majordomus_sha256: 'f'.repeat(64) } };
  base.adapter.kind = 'baseline';
  const old = { ...pairedRun('majordomus-terms', (k, s, i) => i > 0) };
  old.adapter.kind = 'majordomus';
  const fresh = { ...pairedRun('majordomus-terms', () => true), source: { majordomus_sha256: 'ab'.repeat(32) } };
  fresh.adapter = { name: 'majordomus-terms', kind: 'majordomus' };
  assert.equal(buildOf(base), '', 'a baseline does not depend on the executable');
  assert.equal(buildOf(old), '', 'a run recorded before the runner took the hash');
  assert.equal(adapterLabel(fresh), 'majordomus-terms@abababababab');
  const methodology = { version: 1, taxonomy_baseline: 'full-history', dataset: { repository: 'r', url: 'u', commit: 'c' }, published: [] };
  const report = buildReport([base, old, fresh], methodology);
  assert.deepEqual(report.results.map((r) => r.label).sort(),
    ['full-history', 'majordomus-terms', 'majordomus-terms@abababababab']);
  const before = report.results.find((r) => r.label === 'majordomus-terms');
  assert.equal(before.build, null);
  assert.deepEqual(before.taxonomy, { retrieval_empty: 4 }, 'the baseline was found across builds');
  assert.ok(report.paired.comparisons.some((c) => c.a === 'majordomus-terms' && c.b === 'majordomus-terms@abababababab'));
  assert.match(renderMarkdown(report), /`majordomus-terms@abababababab`/);

  const html = renderPage(report);
  const data = JSON.parse(html.match(/id="bench-data">([^<]*)<\/script>/)[1]);
  assert.ok(data.results.some((r) => r.adapter.name === 'majordomus-terms@abababababab'));
  assert.match(html, /Which differences are measured/);
  assert.match(html, /no measured difference|higher/);
  assert.match(renderPage({ ...report, paired: { comparisons: [] } }), /No paired comparison/);
});

test('a budgeted baseline is charged what recall charges, and keeps to its budget', async () => {
  const carol = recordFile(4, 'Carol paid 12 dollars for drinks.', '2026-12-02').content;
  // title-and-body (versions 1 and 2), the cost knowledge recall printed: title and body, bytes over four
  assert.equal(recallCost(carol, 'title-and-body'), 18);
  // title-once (version 3): the title is the body's first sentence, so it is charged once
  assert.equal(recallCost(carol, 'title-once'), 9);
  assert.equal(recallCost('no front matter\n', 'title-once'), 4);
  assert.equal(recallCost('---\ntitle: \'q\'\nid: x\n---\nab', 'title-and-body'), 2, 'quotes and other keys dropped');
  // a body that does not begin with its title is charged both, blank lines before it skipped
  assert.equal(recallCost('---\ntitle: abc\n---\n\nxyz\n', 'title-once'), 3);
  // the title is free only at the start of the body, not anywhere in it
  const inside = '---\ntitle: abcdefgh\n---\nxyz abcdefgh\n';
  assert.equal(recallCost(inside, 'title-once'), recallCost(inside, 'title-and-body'));
  const atStart = '---\ntitle: abcdefgh\n---\nabcdefgh xyz\n';
  assert.ok(recallCost(atStart, 'title-once') < recallCost(atStart, 'title-and-body'));
  assert.equal(recallCost('---\ntitle: abc\n---\n\nabc and more\n', 'title-once'), 4);
  // an empty title or one with no body is charged as before
  assert.equal(recallCost('---\ntitle: ""\n---\nabc\n', 'title-once'), 2);
  assert.equal(recallCost('---\ntitle: abcdefg\n---\n', 'title-once'), 2);
  assert.throws(() => recallCost(carol, 'by-guess'), /unknown cost rule by-guess/);
  assert.throws(() => bm25Budget(30), /unknown cost rule undefined/);
  assert.match(bm25Budget(30, 'title-and-body').description, /cost rule title-and-body/);
  // costs 17, 9 and 5 under title-once
  const a = bm25Budget(15, 'title-once');
  assert.equal(a.name, 'bm25@15');
  const s = a.open();
  await s.write(1, 'Bob paid 30 dollars for pizza for the whole group on Friday night.');
  await s.write(2, 'Carol paid 12 dollars for drinks.');
  await s.write(3, 'Dave likes pizza.');
  const r = await s.read('Who paid for the pizza?');
  // write 1 scores best but costs more than the budget; the two that fit come in write order
  assert.deepEqual(r.memories.map((m) => m.seq), [2, 3]);
  assert.equal(r.trace.budget.used, 14);
  assert.equal(r.trace.budget.tokens, 15);
  await s.close();
});

test('the recall adapter hands over what knowledge recall answered, in its order', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mb-recall-'));
  const bin = path.join(dir, 'majordomus');
  // a stand-in for the executable: init succeeds, recall answers two records and one foreign
  fs.writeFileSync(bin, `#!/usr/bin/env node
const a = process.argv.slice(2);
if (a[0] === 'knowledge' && a[1] === 'recall') {
  if (!a.includes('--budget') || a[a.indexOf('--budget') + 1] !== '64') process.exit(9);
  process.stdout.write(JSON.stringify({ terms: ['pizza'], budget: { tokens: 64, used: 30, fits: false },
    results: [{ id: 'knowledge:w0001', rung: 'bm25' }, { id: 'knowledge:w0002', rung: 'expansion' },
      { id: 'knowledge:elsewhere', rung: 'bm25' }] }));
}
`);
  fs.chmodSync(bin, 0o755);
  const adapter = nativeAdapter({ name: 'majordomus-recall-64', majordomus: bin, budget: 64, workRoot: dir });
  assert.match(adapter.description, /knowledge recall --budget 64/);
  const s = await adapter.open({ id: 'x' });
  await s.write(1, 'Bob paid for pizza.');
  await s.write(2, 'Bob is in the Friday group.');
  const r = await s.read('Who paid for the pizza?');
  assert.deepEqual(r.memories.map((m) => m.seq), [1, 2]);
  assert.deepEqual(r.trace.rungs, { bm25: 2, expansion: 1 });
  assert.equal(r.trace.foreign_results, 1);
  assert.equal(r.trace.budget.used, 30);
  await s.close();
  fs.rmSync(dir, { recursive: true, force: true });

  assert.deepEqual(budgetSummary([{ trace: {} }]), null);
  const b = budgetSummary([
    { trace: { budget: { tokens: 64, used: 64, fits: true }, rungs: { 'fits-budget': 3 } } },
    { trace: { budget: { tokens: 64, used: 30, fits: false }, rungs: { bm25: 1 } } },
  ]);
  assert.deepEqual(b, { tokens: 64, mean_used: 47, fits_budget_share: 0.5, rungs: { 'fits-budget': 3, bm25: 1 } });
  assert.equal(budgetSummary([{ trace: { budget: { tokens: 8, used: 8 } } }]).fits_budget_share, null);

  const traced = (name, fits, rungs) => {
    const run = pairedRun(name, () => true);
    run.reads.forEach((x) => { x.trace = { budget: { tokens: 64, used: 10, fits }, rungs }; });
    return run;
  };
  const methodology = { version: 1, taxonomy_baseline: 'x', dataset: { repository: 'r', url: 'u', commit: 'c' }, published: [] };
  const md = renderMarkdown(buildReport([traced('recall', true, { 'fits-budget': 2 }),
    traced('plain', undefined, undefined)], methodology));
  assert.match(md, /### Token budget/);
  assert.match(md, /`recall` \| 64 \| 10 \| 100\.00% \| fits-budget 24/);
  assert.match(md, /`plain` \| 64 \| 10 \| n\/a \| n\/a/);
});

test('the structured store keeps one Majordomus record per object and recalls them', async () => {
  // objects: a list by its identifying field or position, a map by its keys, a scalar alone;
  // a plain list reads joined, a structure as JSON; an empty field is left out
  assert.deepEqual(objectsOf({
    outings: [{ date: '2026-01-20', type: 'Pizza', attendees: ['Ann', 'Bo'], note: null }, { total: 5 }],
    balances: { Ann: { net: -5 }, Bo: 3 },
    rule: 'split evenly',
    meta: { by: { nested: { deep: 1 } }, name: 'x' },
  }).map((o) => o.text), [
    'outings 1: date 2026-01-20; type Pizza; attendees Ann, Bo',
    'outings 2: total 5',
    'balances Ann: net -5',
    'balances Bo: 3',
    'rule: split evenly',
    'meta by: nested {"deep":1}',
    'meta name: x',
  ]);
  const texts = (state) => objectsOf(state).map((o) => o.text);
  assert.deepEqual(texts({ people: [{ name: 'Ann' }] }), ['people Ann']);
  assert.deepEqual(objectsOf(null), []);
  // a naming field must be unique: two outings on one date are two objects, by position
  assert.deepEqual(texts({ outings: [{ date: 'd', type: 'Pizza' }, { date: 'd', type: 'Sushi' }] }),
    ['outings 1: date d; type Pizza', 'outings 2: date d; type Sushi']);
  // a field named like a name, when the usual ones repeat; a field pointing elsewhere never names
  assert.deepEqual(texts({ Payment: [{ payer_id: 'Ann', amount: 5 }, { payer_id: 'Bo', amount: 7 }] }),
    ['Payment 1: payer_id Ann; amount 5', 'Payment 2: payer_id Bo; amount 7']);
  assert.deepEqual(texts({ Teacher: [{ full_name: 'Ann Lee', title: 'lecturer' }, { full_name: 'Bo Ng', title: 'lecturer' }] }),
    ['Teacher Ann Lee: title lecturer', 'Teacher Bo Ng: title lecturer']);
  // a value equal to the key is kept; a field not named like an identifier never names
  assert.deepEqual(texts({ items: [{ id: 3, qty: 3 }], scores: [{ points: 1 }], people: [{ name: 'Ann', team: ['Ann'] }] }),
    ['items 3: qty 3', 'scores 1: points 1', 'people Ann: team Ann']);
  assert.deepEqual(texts({ items: [{ id: 2, qty: 1 }, { qty: 7 }], mixed: [1, { a: 1 }] }),
    ['items 1: id 2; qty 1', 'items 2: qty 7', 'mixed 1: 1', 'mixed 2: a 1']);
  // a state wrapped in a group the schema declares is read as the group's types, whatever
  // their shape; a repeated id is numbered; nothing else is unwrapped
  const groups = schemaGroups('xmd_version: 1\nobjects:  # the types\n  Employee:\n    key: full_name\nrelations:\n  works: {}\n');
  assert.deepEqual(groups, ['objects', 'relations']);
  assert.deepEqual(schemaGroups(null), []);
  const wrapped = objectsOf({ objects: { Employee: [{ full_name: 'Ann' }, { full_name: 'Bo' }], Company: { Acme: { size: 3 } } },
    relations: [{ from: 'Ann', to: 'Acme' }], Employee: { Ann: 1 } }, groups);
  assert.deepEqual(wrapped.map((o) => o.text), ['Employee Ann', 'Employee Bo', 'Company Acme: size 3',
    'relations 1: from Ann; to Acme', 'Employee Ann: 1']);
  assert.equal(new Set(wrapped.map((o) => o.id)).size, 5);
  assert.deepEqual(texts({ balances: { Ann: [1, 2], Bo: [] } }), ['balances Ann: 1, 2', 'balances Bo: []']);
  assert.deepEqual(texts({ objects: { T: [{ name: 'x' }] } }), ['objects T: [{"name":"x"}]']);
  // a plain list joins only when that is unambiguous
  assert.deepEqual(texts({ l: { a: ['a, b'], b: [null, 'b'], c: ['', 'b'], d: [true, 2] } }),
    ['l a: ["a, b"]', 'l b: [null,"b"]', 'l c: ["","b"]', 'l d: true, 2']);
  // a title is cut at a character, never inside one
  const long = `${'a'.repeat(159)}\u{1F600}tail`;
  assert.match(factRecord(1, long, 'd').content, new RegExp(`title: "a{159}\u{1F600}"`, 'u'));
  const rec = factRecord(7, 'balances Ann: net -5', '2026-12-03');
  assert.equal(rec.name, 'o0007.md');
  assert.match(rec.content, /^---\nschema: knowledge\/v1\nid: o0007\n[\s\S]*title: "balances Ann: net -5"[\s\S]*---\n\nbalances Ann: net -5\n$/);
  assert.match(structuredMajordomusSystem(), /structured memory store[\s\S]*questions will be asked later/);

  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mb-structured-'));
  const bin = path.join(dir, 'majordomus');
  // a stand-in for the executable: recall answers every record the store holds, and one foreign
  fs.writeFileSync(bin, `#!/usr/bin/env node
const fs = require('node:fs');
const a = process.argv.slice(2);
if (a[0] === 'knowledge' && a[1] === 'recall') {
  if (a[a.indexOf('--budget') + 1] !== '256') process.exit(9);
  const d = '.ai/repo/knowledge/curated';
  const ids = fs.readdirSync(d).sort().map((f) => 'knowledge:' + f.replace(/\\.md$/, ''));
  process.stdout.write(JSON.stringify({ terms: ['ann'], budget: { tokens: 256, used: 9, fits: true },
    results: [...ids, 'knowledge:elsewhere'].map((id) => ({ id, rung: 'fits-budget' })) }));
}
`);
  fs.chmodSync(bin, 0o755);
  const states = [{ balances: { Ann: { net: 5 }, Bo: { net: -5 } } }, { balances: { Ann: { net: 0 } } }];
  const seen = [];
  let fail = false;
  const transport = {
    async call({ model, system, message }) {
      seen.push({ model, system, message });
      if (fail) return { text: 'not json', usage: { input_tokens: 1, output_tokens: 1, cost_usd: 0.5, models: ['m'] } };
      return { text: JSON.stringify(states[seen.length - 1]), usage: { input_tokens: 2, output_tokens: 3, cost_usd: 0.25, models: ['m'] } };
    },
  };
  const a = adapters({ transport, structuredModel: 'model-x', majordomus: bin, workRoot: dir })['majordomus-structured-256'];
  assert.equal(adapters()['majordomus-structured-256'], undefined);
  assert.equal(a.kind, 'majordomus-assisted');
  assert.match(a.description, /model-x folds each write[\s\S]*knowledge recall --budget 256/);
  const s = await a.open({ id: 'x', schema: null });
  const curated = path.join(s.dir, '.ai', 'repo', 'knowledge', 'curated');
  assert.deepEqual(await s.write(0, 'Split evenly.'), { latency_ms: 0 });
  const w1 = await s.write(1, 'Ann paid 10 for Ann and Bo.');
  assert.deepEqual(w1.usage, { input_tokens: 2, output_tokens: 3, cost_usd: 0.25, models: ['m'] });
  assert.equal(seen[0].model, 'model-x');
  assert.match(seen[0].message, /Instance setup:\nSplit evenly\.[\s\S]*Statement:\nAnn paid/);
  assert.deepEqual(fs.readdirSync(curated).sort(), ['o0001.md', 'o0002.md']);
  let r = await s.read('What is Ann owed?');
  assert.deepEqual(r.memories, [{ seq: 1, text: 'balances Ann: net 5' }, { seq: 2, text: 'balances Bo: net -5' }]);
  assert.deepEqual(r.trace.rungs, { 'fits-budget': 3 });
  assert.equal(r.trace.foreign_results, 1);
  assert.equal(r.trace.objects, 2);
  // a changed object rewrites its record, a gone one removes it
  await s.write(2, 'Bo paid Ann back.');
  assert.deepEqual(fs.readdirSync(curated), ['o0001.md']);
  r = await s.read('What is Ann owed?');
  assert.deepEqual(r.memories, [{ seq: 1, text: 'balances Ann: net 0' }]);
  // a store that cannot be written loses the write: the retry folds from the old state, and
  // the store and its records stay as they were
  // (the fold rewrites Ann, which a read-only folder allows, and adds Cy, which it refuses:
  // Ann's rewritten record is put back)
  const blockedState = { balances: { Ann: { net: 7 }, Cy: { net: 1 } } };
  states.push(blockedState, blockedState, { balances: { Ann: { net: 9 } } });
  fs.chmodSync(curated, 0o555);
  const blocked = await s.write(3, 'Ann was paid 7.');
  fs.chmodSync(curated, 0o755);
  assert.match(blocked.error, /^ingest: /);
  assert.match(seen[3].message, /Current state:\n\{"balances":\{"Ann":\{"net":0\}\}\}/);
  assert.equal(seen[3].message, seen[2].message);
  assert.deepEqual((await s.read('Ann')).memories, [{ seq: 1, text: 'balances Ann: net 0' }]);
  await s.write(4, 'Ann was paid 9.');
  assert.deepEqual((await s.read('Ann')).memories, [{ seq: 1, text: 'balances Ann: net 9' }]);
  // a fold that fails twice loses the write, records it, and leaves the store as it was
  fail = true;
  const lost = await s.write(5, 'Cy joined.');
  assert.match(lost.error, /^ingest: /);
  assert.equal(lost.usage.cost_usd, 1);
  assert.equal(seen.length, 7);
  assert.deepEqual(fs.readdirSync(curated), ['o0001.md']);
  await s.close();
  assert.equal(fs.existsSync(s.dir), false);
  fs.rmSync(dir, { recursive: true, force: true });
});

test('the methodology declares every adapter and the sweep before any run', () => {
  const m = JSON.parse(fs.readFileSync(new URL('../../../.ai/repo/benchmarks/memory/methodology.json',
    import.meta.url), 'utf8'));
  assert.deepEqual(m.recall_budgets, RECALL_BUDGETS);
  assert.ok(m.versions[String(m.version)], 'the current version says what it is');
  const names = Object.keys(adapters({ transport: fakeTransport() }));
  for (const n of names) assert.ok(m.adapters[n], `${n} is not declared`);
  for (const b of RECALL_BUDGETS) assert.ok(names.includes(`majordomus-recall-${b}`) && names.includes(`bm25@${b}`));
});

test('a build is the commit of the tree the executable lives in, and its uncommitted change', async () => {
  const { buildOf } = await import('./report.mjs');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mb-id-'));
  const env = isolatedEnv();
  const sh = (args) => execFileSync('git', args, { cwd: dir, env, encoding: 'utf8' }).trim();
  fs.mkdirSync(path.join(dir, 'bin'));
  fs.mkdirSync(path.join(dir, 'lib'));
  fs.writeFileSync(path.join(dir, 'bin', 'majordomus'), '#!/bin/sh\n. "$(dirname "$0")/../lib/k.sh"\n');
  fs.writeFileSync(path.join(dir, 'lib', 'k.sh'), 'echo one\n');
  sh(['init', '-q']);
  sh(['add', '-A']);
  sh(['commit', '-q', '-m', 'one']);
  const head = sh(['rev-parse', 'HEAD']);
  const clean = executableIdentity(path.join(dir, 'bin', 'majordomus'));
  assert.equal(clean.majordomus_commit, head);
  assert.equal(clean.majordomus_dirty, null);
  assert.equal(clean.majordomus_build, head);
  assert.match(clean.majordomus_sha256, /^[0-9a-f]{64}$/);
  // the launcher's bytes are unchanged; the library it sources is not, and that is a new build
  fs.writeFileSync(path.join(dir, 'lib', 'k.sh'), 'echo two\n');
  const dirty = executableIdentity(path.join(dir, 'bin', 'majordomus'));
  assert.equal(dirty.majordomus_sha256, clean.majordomus_sha256);
  assert.match(dirty.majordomus_build, new RegExp(`^${head}\\+[0-9a-f]{12}$`));
  const run = (source) => ({ adapter: { name: 'm', kind: 'majordomus' }, source });
  assert.equal(buildOf(run(clean)), head.slice(0, 12));
  assert.equal(buildOf(run(dirty)), `${head.slice(0, 12)}+${dirty.majordomus_dirty}`);
  assert.equal(buildOf(run({ majordomus_sha256: 'c'.repeat(64) })), 'c'.repeat(12));
  assert.equal(buildOf(run({})), '');
  assert.equal(buildOf({ adapter: { name: 'm', kind: 'majordomus' } }), '');
  // outside a git tree the bytes are the build; a missing file has none
  const loose = path.join(os.tmpdir(), `mb-loose-${process.pid}`);
  fs.writeFileSync(loose, 'x');
  const l = executableIdentity(loose);
  assert.equal(l.majordomus_commit, null);
  assert.equal(l.majordomus_build, l.majordomus_sha256);
  fs.rmSync(loose);
  assert.deepEqual(executableIdentity(path.join(dir, 'nope')), { majordomus_sha256: null,
    majordomus_commit: null, majordomus_dirty: null, majordomus_build: null });
  fs.rmSync(dir, { recursive: true, force: true });
});

test('strings order by code unit, whatever the locale', () => {
  assert.deepEqual(['b', 'B', 'a', 'a'].sort(byCodeUnit), ['B', 'a', 'a', 'b']);
  assert.equal(byCodeUnit('x', 'x'), 0);
});

test('a recorded path never names the machine it ran on', () => {
  const root = path.join(path.sep, 'r', 'repo');
  const home = path.join(path.sep, 'h', 'me');
  assert.equal(portablePath(path.join(root, 'bin', 'majordomus'), root, home), 'bin/majordomus');
  assert.equal(portablePath(path.join(home, 'dev', 'x', 'bin', 'm'), root, home), '~/dev/x/bin/m');
  assert.equal(portablePath(home, root, home), '~');
  assert.equal(portablePath(path.join(home + 'x', 'm'), root, home), path.join(home + 'x', 'm'));
  assert.equal(portablePath('/usr/local/bin/m', root, ''), '/usr/local/bin/m');
  assert.equal(typeof portablePath('/usr/local/bin/m', root), 'string');
});

test('an error a record keeps names no home directory', () => {
  const home = path.join(path.sep, 'h', 'me');
  const msg = `Command failed: ${path.join(home, 'dev', 'bin', 'm')} search\n${home}x`;
  const want = `Command failed: ~${path.sep}${path.join('dev', 'bin', 'm')} search\n${home}x`;
  assert.equal(portableText(msg, home), want);
  assert.equal(portableText(null, home), null);
  assert.equal(portableText('x', ''), 'x');
  assert.equal(portableText('plain'), 'plain');
});

// ---------------------------------------------------------------- design and held-out halves

test('a declared held-out half is reported apart, and headlines Splitwise', async () => {
  const { partitionSummaries } = await import('./report.mjs');
  const partitions = { splitwise: { since_version: 3, parts: [
    { name: 'design', first: 'sw_001', last: 'sw_002' },
    { name: 'held_out', first: 'sw_003', last: 'sw_004', strength: 'weak', what: 'seen' }] } };
  // reads of scenarios s0..s3 renamed sw_001..sw_004: the design half right, the held-out half
  // right once in three, one held-out read errored
  const run = (id, version) => {
    const r = pairedRun('majordomus-recall-512', (k, s, i) => s < 2 || i === 0,
      { scenarios: 4, error: (k) => k === 's3#2' });
    r.reads.forEach((x) => { x.scenario = `sw_00${Number(x.scenario.slice(1)) + 1}`; });
    return { ...r, run_id: id, suite: 'splitwise', methodology_version: version,
      adapter: { name: 'majordomus-recall-512', kind: 'majordomus' } };
  };
  const parts = partitionSummaries([run('a', 3), run('b', 3)], partitions);
  assert.deepEqual(parts.map((p) => [p.name, p.scenarios, p.reads, p.errors]),
    [['design', 2, 12, 0], ['held_out', 2, 12, 2]]);
  assert.equal(parts[0].accuracy_all_reads.mean, 1);
  assert.equal(parts[1].accuracy_all_reads.mean, 2 / 6);
  assert.equal(parts[1].accuracy.mean, 2 / 5, 'the errored read is left out of accuracy');
  assert.deepEqual(parts[1].f1.per_run, [parts[1].f1.mean, parts[1].f1.mean]);
  // runs of an earlier version, and suites with no partition, have none
  assert.equal(partitionSummaries([run('c', 2)], partitions), null);
  assert.equal(partitionSummaries([{ ...run('d', 3), suite: 'end_to_end' }], partitions), null);
  assert.equal(partitionSummaries([run('e', 3)]), null);
  // a part no read falls in is left out, never reported as 0 %; no part left means none
  const designOnly = run('f', 3);
  designOnly.reads = designOnly.reads.filter((x) => x.scenario <= 'sw_002');
  assert.deepEqual(partitionSummaries([designOnly], partitions).map((p) => p.name), ['design']);
  designOnly.reads = [];
  assert.equal(partitionSummaries([designOnly], partitions), null);

  const methodology = { version: 3, taxonomy_baseline: 'full-history', partitions,
    dataset: { repository: 'r', url: 'u', commit: 'c' }, published: [] };
  const report = buildReport([run('a', 3), run('b', 3)], methodology);
  const md = renderMarkdown(report);
  assert.match(md, /### Design and held-out halves/);
  assert.deepEqual(report.run_methodology_versions, [3]);
  assert.match(md, /Methodology version 3; runs recorded under version 3; dataset/);
  const unstated = buildReport([run('a', 3), { ...run('u', 3), methodology_version: undefined }],
    methodology);
  assert.match(renderMarkdown(unstated), /runs recorded under version unstated, 3;/);
  assert.match(renderMarkdown(buildReport([], methodology)), /runs recorded under version none;/);
  assert.match(md, /\| `majordomus-recall-512` \| held-out \(weak\) \| 003\.\.004 \(2\) \| 2 \/ 12 \| 40\.00/);
  assert.match(md, /\| `majordomus-recall-512` \| design \| 001\.\.002 \(2\) \|/);
  assert.match(md, /only weakly held out/);
  assert.deepEqual([parts[0].strength, parts[0].what, parts[1].strength, parts[1].what],
    [null, null, 'weak', 'seen']);
  const sw = report.results[0];
  const h = splitwiseHeadline(sw);
  assert.equal(h.held_out, true);
  assert.equal(h.accuracy, 2 / 6);
  assert.equal(h.design, 1);
  assert.equal(h.all, sw.accuracy_all_reads.mean);
  assert.deepEqual([h.errors, h.reads, h.scenarios, h.runs], [2, 12, 2, 2]);
  const plain = splitwiseHeadline({ ...sw, partitions: undefined });
  assert.deepEqual([plain.held_out, plain.design, plain.all, plain.accuracy],
    [false, null, null, sw.accuracy_all_reads.mean]);

  // the page: the tile names the half and states both
  const e2e = { ...sw, suite: 'end_to_end', partitions: undefined, label: 'majordomus-recall-512' };
  const html = renderPage({ ...report, results: [e2e, sw] });
  assert.match(html, /Splitwise accuracy, weakly held-out half/);
  assert.match(html, /2 of 12 reads errored and count as wrong; 2 scenarios the design did not study \(their earlier failures were seen, so only weakly held out\); design half 100\.00.%, all /);
  // a strongly held-out half says nothing of the kind
  const strong = structuredClone(sw);
  strong.partitions[1].strength = null;
  const sh = renderPage({ ...report, results: [e2e, strong] });
  assert.match(sh, /Splitwise accuracy, held-out half/);
  assert.match(sh, /2 scenarios the design did not study; design half/);
  // the page's own words claim no half; the method document it quotes, with its source, is
  // the method's text and describes the report that declares halves
  const quoted = /<details class="doc-part[\s\S]*?<\/details>/g;
  assert.doesNotMatch(renderPage({ ...report, results: [e2e, { ...sw, partitions: undefined }] }).replace(quoted, ''),
    /held-out half/);
});

// ---------------------------------------------------------------- question forms

test('a question form is read from its text, first pattern wins, and the report breaks down by it', async () => {
  const { questionForm, QUESTION_FORMS } = await import('./forms.mjs');
  assert.deepEqual(QUESTION_FORMS.map(([f]) => f), ['count', 'aggregate', 'yes-no', 'lookup']);
  assert.equal(questionForm('How many outings did Bob join?'), 'count');
  assert.equal(questionForm('What is the number of members?'), 'count');
  assert.equal(questionForm('What is the balance of Carol?'), 'aggregate', 'aggregate before lookup');
  assert.equal(questionForm('How much did Dave spend?'), 'aggregate');
  assert.equal(questionForm('Does Erin owe anything?'), 'aggregate', 'aggregate before yes-no');
  assert.equal(questionForm('Is Frank in the group?'), 'yes-no');
  assert.equal(questionForm('Who paid for pizza?'), 'lookup');
  assert.equal(questionForm('List the members.'), 'other');
  // every alternative of every pattern, and each anchor where it is anchored
  for (const q of ['What are the totals?', 'What is the total?', 'What is the sum?', 'Who owes Ann?',
    'What is owed to Ann?', 'What is the net?', 'What is her standing?', 'What is the average?',
    'What was spent?', 'What are the balances?']) assert.equal(questionForm(q), 'aggregate', q);
  for (const q of ['Are they here?', 'Was it paid?', 'Were they here?', 'Do they know?', 'Did Ann pay?',
    'Has Ann paid?', 'Have they paid?', 'Had Ann paid?', 'Can Ann pay?', 'Could Ann pay?',
    'Will Ann pay?', 'Would Ann pay?', 'Should Ann pay?']) assert.equal(questionForm(q), 'yes-no', q);
  for (const q of ['Which day?', 'Whom did Ann meet?', 'Whose idea?', 'Where is Ann?', 'When was it?'])
    assert.equal(questionForm(q), 'lookup', q);
  assert.equal(questionForm("What is Bob's email?"), 'lookup', 'yes-no is anchored at the start');
  assert.equal(questionForm('Who knows how many came?'), 'lookup', 'how many is anchored at the start');
  assert.equal(questionForm('List what Bob paid.'), 'other', 'lookup is anchored at the start');
  assert.equal(questionForm(undefined), 'other');
  const run = pairedRun('a', (k, s) => s === 0, { scenarios: 2, perScenario: 2 });
  run.reads[0].query = 'Who paid?';
  run.reads[1].query = 'How many outings?';
  run.reads[2].query = 'Who paid?';
  run.reads[3].query = 'Name them.';
  // a partly right read: its F1 is not its exact score, and the form column reads accuracy
  run.reads[2].counts = { label_facts: 2, prediction_facts: 1, false_positives: 0, false_negatives: 1,
    precision: 1, recall: 0.5, f1: 2 / 3, exact: false };
  const report = buildReport([run], { version: 1, taxonomy_baseline: 'x',
    dataset: { repository: 'r', url: 'u', commit: 'c' }, published: [] });
  const bf = report.results[0].by_form;
  assert.deepEqual(Object.keys(bf).sort(), ['count', 'lookup', 'other']);
  assert.deepEqual([bf.lookup.reads, bf.lookup.accuracy_all_reads], [2, 0.5]);
  assert.notEqual(bf.lookup.micro.f1, bf.lookup.accuracy_all_reads, 'the fixture tells F1 from accuracy');
  const md = renderMarkdown(report);
  assert.match(md, /### By question form \(accuracy, errors wrong; read from the question text after the runs\)/);
  assert.match(md, /\| `a` \| 100\.00% \(1\) \| 50\.00% \(2\) \| 0\.00% \(1\) \|/);
  // the form columns are in code-unit order, whatever order the reads came in
  assert.match(md, /\| adapter \| count \| lookup \| other \|/);
  const noneAtAll = structuredClone(report);
  noneAtAll.results[0].by_form = {};
  assert.doesNotMatch(renderMarkdown(noneAtAll), /By question form/);
  const noForms = structuredClone(report);
  noForms.results[0].by_form = { lookup: bf.lookup };
  noForms.results.push({ ...noForms.results[0], label: 'b', by_form: undefined });
  assert.match(renderMarkdown(noForms), /\| `b` \| n\/a \|/);
});

test('runs of one result read the same scenarios, and every executable kind carries its build', async () => {
  const { buildOf } = await import('./report.mjs');
  const m = { version: 1, taxonomy_baseline: 'x', dataset: { repository: 'r', url: 'u', commit: 'c' }, published: [] };
  const full = pairedRun('a', () => true);
  const partial = { ...pairedRun('a', () => true, { scenarios: 1 }), run_id: 'a-partial' };
  // a replay of one scenario must not weigh as much as a full run in the per-run mean
  assert.throws(() => buildReport([full, partial], m), /the runs of a \(end_to_end\) read different scenarios; record a partial run with --out/);
  assert.equal(buildReport([full, { ...full, run_id: 'again' }], m).results[0].run_count, 2);
  // a methodology without a version labels nothing with one
  assert.equal(buildReport([full], { ...m, version: undefined }).results[0].label, 'a');
  // a label carries the version of any run that is not of the current one, newer ones too
  assert.equal(adapterLabel({ adapter: { name: 'x' }, methodology_version: 4 }, 3), 'x (v4)');
  assert.equal(adapterLabel({ adapter: { name: 'x' }, methodology_version: 2 }, 3), 'x (v2)');
  assert.equal(adapterLabel({ adapter: { name: 'x' }, methodology_version: 3 }, 3), 'x');
  const source = { majordomus_build: 'abcdef0123456789' };
  assert.equal(buildOf({ adapter: { name: 's', kind: 'majordomus-assisted' }, source }), 'abcdef012345');
  assert.equal(buildOf({ adapter: { name: 'r', kind: 'majordomus' }, source }), 'abcdef012345');
  assert.equal(buildOf({ adapter: { name: 'b', kind: 'baseline' }, source }), '');
  assert.equal(buildOf({ adapter: { name: 'b' }, source }), '');
});

test('the structured chart offers the budgets the structured store ran at, under the stated version', () => {
  const file = new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url);
  const report = JSON.parse(fs.readFileSync(file, 'utf8'));
  const v = report.methodology_version;
  const recall = report.results.filter((r) => r.methodology_version === v && /^majordomus-recall-\d+$/.test(r.adapter.name));
  const none = { ...report, results: report.results.filter((r) => !/^majordomus-structured-/.test(r.adapter.name)) };
  assert.deepEqual(structuredBudgets(none), []);
  assert.doesNotMatch(renderPage(none), /id="sbudget"/, 'no structured result: no select');
  const add = (r, version, tokens) => ({ ...r, methodology_version: version,
    adapter: { ...r.adapter, name: `majordomus-structured-${tokens}`, kind: 'majordomus-assisted' },
    budget: tokens == null ? null : { ...r.budget, tokens } });
  const some = { ...none, results: [...none.results, add(recall[0], v, 512), add(recall[0], v, 256),
    add(recall[0], v, 256), add(recall[0], v - 1, 1024), add(recall[0], v, null)] };
  assert.deepEqual(structuredBudgets(some), [256, 512], 'each budget once, in order, of the stated version only');
  const html = renderPage(some);
  assert.match(html, /<select id="sbudget"[^>]*><option value="256">256 tokens<\/option><option value="512">512 tokens<\/option><\/select>/);
  assert.match(html, /id="chart-structured" role="img"/);
});

// The page in two languages, explained: every word the page or its script shows exists in both,
// every chart and section has its explainer, the head is complete for search engines, and the
// table of every number holds what the report holds and nothing else.
test('every page word exists in English and Czech, and a missing one is refused', async () => {
  const { DICT, CLIENT_WORDS, t, plural, locale, LANGS } = await import('./i18n.mjs');
  assert.deepEqual(LANGS, ['en', 'cs']);
  assert.deepEqual(Object.keys(DICT.cs).sort(), Object.keys(DICT.en).sort());
  assert.deepEqual(Object.keys(CLIENT_WORDS.cs).sort(), Object.keys(CLIENT_WORDS.en).sort());
  for (const [k, v] of Object.entries(DICT.en)) {
    assert.equal(typeof DICT.cs[k], typeof v, `${k} has the same shape in both`);
  }
  for (const [k, v] of Object.entries(CLIENT_WORDS.en)) {
    if (typeof v !== 'string') continue;
    const holes = (s) => (s.match(/\{\w+\}/g) || []).sort();
    assert.deepEqual(holes(CLIENT_WORDS.cs[k]), holes(v), `${k} fills the same placeholders`);
  }
  assert.throws(() => t('en', 'no.such.key'), /no\.such\.key/);
  assert.equal(plural('cs', 1, ['běh', 'běhy', 'běhů']), 'běh');
  assert.equal(plural('cs', 3, ['běh', 'běhy', 'běhů']), 'běhy');
  assert.equal(plural('cs', 5, ['běh', 'běhy', 'běhů']), 'běhů');
  assert.equal(plural('en', 2, ['run', 'runs', 'runs']), 'runs');
  assert.equal((0.5).toLocaleString(locale('cs')), '0,5');
});

test('every chart and section is explained, and every explainer term is defined', async () => {
  const { EXPLAIN, TERMS, termId, explainer, glossary, halvesUnder } = await import('./explain.mjs');
  const file = new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url);
  const report = JSON.parse(fs.readFileSync(file, 'utf8'));
  for (const lang of ['en', 'cs']) {
    const html = renderPage(report, designOf(), lang);
    const frames = [...html.matchAll(/id="frame-([\w-]+)"/g)].map((m) => m[1]);
    assert.ok(frames.length >= 10, `${lang}: ${frames.length} chart frames`);
    for (const id of frames) assert.ok(EXPLAIN[id], `${lang}: chart ${id} has an explainer`);
    const shown = [...html.matchAll(/data-explain="([\w-]+)"/g)].map((m) => m[1]);
    for (const id of frames) assert.ok(shown.includes(id), `${lang}: chart ${id} shows its explainer`);
    // every term link lands on a glossary entry of the same page
    const ids = new Set([...html.matchAll(/ id="(g-[\w-]+)"/g)].map((m) => m[1]).filter((x) => !/^g-b-\d+$/.test(x)));
    for (const m of html.matchAll(/href="#(g-[\w-]+)"/g)) assert.ok(ids.has(m[1]), `${lang}: #${m[1]} resolves`);
    assert.equal(ids.size, Object.keys(TERMS).length);
    for (const s of ['summary', 'scores', 'differences', 'budget', 'breakdown', 'cost', 'failures', 'data', 'method', 'glossary']) {
      assert.ok(html.includes(`id="sec-${s}"`), `${lang}: section ${s}`);
      assert.ok(html.includes(`href="#sec-${s}"`), `${lang}: the nav links section ${s}`);
    }
  }
  for (const e of Object.values(EXPLAIN)) for (const term of e.terms) assert.ok(TERMS[term], term);
  assert.equal(termId('Latency p50 and p95'), 'g-latency-p50-and-p95');
  assert.throws(() => explainer('no-such-chart'), /no explainer/);
  assert.match(explainer('halves', 'en', 'derived text'), /derived text/);
  assert.match(glossary('cs'), /aria-controls="g-b-0"/);
  // the halves are stated from the report, in both languages, and not at all when none exist
  assert.match(halvesUnder(report, 'en'), /design studied scenarios 001 to 025 \(25\); 026 to 050 \(25\) are held out, only weakly/);
  assert.match(halvesUnder(report, 'cs'), /studoval scénáře 001 až 025 \(25\); 026 až 050 \(25\) jsou odložené, jen slabě/);
  const strong = { results: [{ suite: 'end_to_end', methodology_version: 9, partitions: [
    { name: 'design', first: 'a', last: 'b', scenarios: 2 }, { name: 'held_out', first: 'c', last: 'd', scenarios: 2 }] }] };
  assert.doesNotMatch(halvesUnder(strong, 'en'), /weakly/);
  assert.match(halvesUnder(strong, 'en'), /On end-to-end, the version 9 design studied scenarios a to b/);
  assert.equal(halvesUnder({ results: [{ partitions: [{ name: 'design' }] }] }), null);
  assert.equal(halvesUnder({ results: [] }), null);
});

test('each language has its own address, alternates, structured data and switch', async () => {
  const file = new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url);
  const report = JSON.parse(fs.readFileSync(file, 'utf8'));
  const en = renderPage(report, designOf(), 'en');
  const cs = renderPage(report, designOf(), 'cs');
  assert.match(en, /<html lang="en"/);
  assert.match(cs, /<html lang="cs"/);
  assert.match(en, /<link rel="canonical" href="https:\/\/majordomus\.dev\/benchmarks\/memory\/">/);
  assert.match(cs, /<link rel="canonical" href="https:\/\/majordomus\.dev\/cs\/benchmarks\/memory\/">/);
  for (const html of [en, cs]) {
    assert.match(html, /hreflang="en" href="https:\/\/majordomus\.dev\/benchmarks\/memory\/"/);
    assert.match(html, /hreflang="cs" href="https:\/\/majordomus\.dev\/cs\/benchmarks\/memory\/"/);
    assert.match(html, /hreflang="x-default"/);
    assert.match(html, /<meta name="description" content="[^"]{40,200}">/);
    assert.match(html, /<meta property="og:title"/);
    assert.match(html, /<meta name="twitter:card"/);
    assert.match(html, /<meta name="color-scheme" content="light dark">/);
    const ld = JSON.parse(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/.exec(html)[1]);
    assert.equal(ld['@type'], 'Dataset');
    assert.match(html, /data-theme-set="dark"/);
    assert.match(html, /id="versions"/);
    assert.match(html, /id="paired-table"/);
    assert.match(html, /id="data-table"/);
  }
  assert.match(en, /href="cs\/index\.html"[^>]*hreflang="cs"|hreflang="cs"[^>]*href="cs\/index\.html"/);
  assert.match(cs, /href="\.\.\/index\.html"[^>]*hreflang="en"|hreflang="en"[^>]*href="\.\.\/index\.html"/);
  assert.match(cs, /Jak to číst/);
  assert.doesNotMatch(cs, />How to read this</);
  // a Czech page shows its figures with a decimal comma
  assert.match(cs, /\d,\d{1,2}\s?%/);
  // the page carries its words for the script in its own language
  const data = (lang) => JSON.parse(pageData(report, lang));
  assert.equal(data('cs').lang, 'cs');
  assert.equal(data('cs').locale, 'cs-CZ');
  assert.notEqual(data('cs').words.show_fewer, data('en').words.show_fewer);
});

test('the table of every number holds one row per result, as the report holds it', async () => {
  const { cells, shown, dataTable } = await import('./datatable.mjs');
  const file = new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url);
  const report = JSON.parse(fs.readFileSync(file, 'utf8'));
  const html = dataTable(report, 'en');
  assert.equal((html.match(/<tr class="border-b/g) || []).length, report.results.length);
  const r = report.results.find((x) => x.f1 && x.cost);
  const c = cells(r);
  assert.equal(c.f1, r.f1.mean);
  assert.equal(c.accuracy, r.accuracy_all_reads.mean);
  assert.ok(html.includes(`data-f1="${c.f1}"`), 'the raw value is in the row, for sort and CSV');
  const bare = cells({ suite: 'splitwise', adapter: { name: 'x' }, run_count: 1 });
  assert.equal(bare.adapter, 'x');
  for (const k of ['version', 'reads', 'errors', 'f1', 'accuracy', 'strict', 'halluc', 'budget', 'fits', 'tokens', 'p50', 'p95', 'cost']) {
    assert.equal(bare[k], null, `${k} is null where the report holds none`);
  }
  assert.equal(shown('f1', null), '—');
  assert.equal(shown('f1', 0.9568), '95.7 %');
  assert.equal(shown('f1', 0.9568, 'cs'), '95,7 %');
  assert.equal(shown('cost', 0.0035), '$0.0035');
  assert.equal(shown('p50', 23135.4), '23,135');
  assert.equal(shown('version', 3), 'v3');
  assert.equal(shown('suite', 'end_to_end'), 'end-to-end');
  assert.equal(shown('runs', 3), '3');
  assert.equal(shown('adapter', 'bm25'), 'bm25');
  assert.match(dataTable(report, 'cs'), /Stáhnout CSV|CSV/);
});

test('the page carries compiled Tailwind, never a runtime, and refuses to go out without it', async () => {
  const { CSS_SLOT, compileCss, entryCss, inlineCss } = await import('./css.mjs');
  const { renderPage } = await import('./page.mjs');
  const report = JSON.parse(fs.readFileSync(path.join(path.dirname(new URL(import.meta.url).pathname),
    '..', '..', '..', '.ai', 'repo', 'benchmarks', 'memory', 'report.json'), 'utf8'));
  const html = renderPage(report);
  assert.ok(html.includes(CSS_SLOT), 'the page leaves one slot for its stylesheet');
  assert.doesNotMatch(html, /tailwindcss\/browser|cdn\.tailwindcss/, 'no Tailwind runtime');
  // the entry point: the framework, the Flowbite plugin, and the page as the only source
  assert.equal(entryCss('/m', '/t/page.html'), '@import "/m/tailwindcss/index.css" source(none);\n'
    + '@plugin "/m/flowbite/plugin.js";\n@source "/t/page.html";\n');
  // the stylesheet replaces the slot, and nothing in it can close the element
  const done = inlineCss(html, '.a{b:c}</style><script>x</script>');
  assert.ok(done.includes('<style data-tailwind>.a{b:c}<\\/style><script>x</script></style>'));
  assert.ok(!done.includes(CSS_SLOT));
  assert.ok(inlineCss(html, '.x{content:"$&"}').includes('.x{content:"$&"}'), 'no replacement pattern is expanded');
  assert.throws(() => inlineCss('<html></html>', '.a{}'), /no stylesheet slot/);
  assert.throws(() => inlineCss(html, '  \n'), /stylesheet is empty/);
  // no CLI: refused, with the remedy
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'mb-css-'));
  assert.throws(() => compileCss(html, { modules: path.join(tmp, 'none') }), /no Tailwind CLI at .*; run: npm ci/);
  // the CLI is handed the entry point and the page, and its scratch folder is removed after
  fs.mkdirSync(path.join(tmp, 'mods', '.bin'), { recursive: true });
  fs.writeFileSync(path.join(tmp, 'mods', '.bin', 'tailwindcss'), '');
  let seen = null;
  const css = compileCss('<p class="x">', { modules: path.join(tmp, 'mods'), tmp, run: (bin, args) => {
    seen = { bin, args, entry: fs.readFileSync(args[1], 'utf8'), page: fs.readFileSync(path.join(path.dirname(args[1]), 'page.html'), 'utf8') };
    fs.writeFileSync(args[3], '.x{y:z}');
  } });
  assert.equal(css, '.x{y:z}');
  assert.equal(seen.bin, path.join(tmp, 'mods', '.bin', 'tailwindcss'));
  assert.deepEqual([seen.args[0], seen.args[2], seen.args[4]], ['-i', '-o', '--minify']);
  assert.equal(seen.page, '<p class="x">');
  assert.match(seen.entry, /@source ".*page\.html";/);
  assert.deepEqual(fs.readdirSync(tmp).filter((f) => f.startsWith('memory-bench-css-')), [], 'scratch removed');
  assert.throws(() => compileCss('<p>', { modules: path.join(tmp, 'mods'), tmp, run: () => { throw new Error('cli failed'); } }), /cli failed/);
  assert.deepEqual(fs.readdirSync(tmp).filter((f) => f.startsWith('memory-bench-css-')), [], 'scratch removed after a failure');
  fs.rmSync(tmp, { recursive: true, force: true });
});

const tailwindModules = process.env.MEMORY_BENCH_NODE_MODULES
  || path.join(path.dirname(new URL(import.meta.url).pathname), '..', '..', '..', 'node_modules');
test('the compiled stylesheet styles every Tailwind class the page uses', {
  skip: fs.existsSync(path.join(tailwindModules, '.bin', 'tailwindcss')) ? false : 'node_modules holds no Tailwind CLI',
}, async () => {
  const { compileCss, inlineCss } = await import('./css.mjs');
  const { renderPage } = await import('./page.mjs');
  const report = JSON.parse(fs.readFileSync(path.join(path.dirname(new URL(import.meta.url).pathname),
    '..', '..', '..', '.ai', 'repo', 'benchmarks', 'memory', 'report.json'), 'utf8'));
  const html = renderPage(report);
  const css = compileCss(html, { modules: tailwindModules });
  assert.match(css, /^\/\*! tailwindcss v4\.1\.14/);
  // every class in the markup, the page's own hooks aside, has a rule in the compiled sheet
  // hooks the scripts select by, and classes the page's own stylesheet styles
  const own = new Set(['num', 'key', 'scroll', 'fig', 'chart', 'frame', 'suite', 'maximize', 'tall',
    'theme-set', 'lang-switch', 'explain', 'term', 'term-page', 'sort', 'arrow', 'mermaid', 'doc-part']);
  const pageCss = [...html.matchAll(/<style>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join('\n');
  for (const m of pageCss.matchAll(/\.([a-zA-Z][\w-]*)/g)) own.add(m[1]);
  const classes = new Set([...html.matchAll(/class="([^"$+]+)"/g)].flatMap((m) => m[1].split(/\s+/)).filter(Boolean));
  const escaped = (c) => c.replace(/[^a-zA-Z0-9_-]/g, (ch) => `\\${ch}`);
  assert.ok(classes.size > 50);
  assert.deepEqual([...classes].filter((c) => !own.has(c) && !css.includes(`.${escaped(c)}`)), []);
  assert.match(inlineCss(html, css), /<style data-tailwind>\/\*! tailwindcss/);
});

test('the landing explains the benchmark in both languages from the report alone', async () => {
  const { landing, landingFacts, headlineText, tiles, plural, WORDS, SAVING_THRESHOLD } = await import('./landing.mjs');
  const report = JSON.parse(fs.readFileSync(new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url), 'utf8'));
  const h = headline(report);
  const sections = [['sec-summary', 'Summary'], ['sec-differences', 'Differences'], ['sec-unknown', 'Other']];
  // English: the headline is headline()'s own, word for word
  const en = headlineText(h, 'en');
  assert.equal(en.title, h.title);
  assert.equal(en.finding, h.finding);
  // Czech: the same figures in Czech words and a decimal comma
  const cs = headlineText(h, 'cs');
  assert.match(cs.title, /^V rozpočtu 256 tokenů je Majordomus srovnatelný s celou historií \(\u2212\d+,\d\d p\. b\., v rámci šumu\) a o \d+,\d\d p\. b\. nad bm25@256 při stejném rozpočtu$/);
  assert.match(cs.finding, /párový 95.% interval \[[^\]]+\], pokrývá nulu: žádný změřený rozdíl\./);
  assert.match(cs.finding, /U 64.% otázek se celá historie vejde do 256 tokenů/);
  assert.match(cs.finding, /žádná podstatná úspora/);
  // the heading can say Majordomus is worse, and is never its score alone (the owner's rule):
  // each verdict against the full history and against the baseline, every missing part, both languages
  const variant = (patch) => ({ ...h, facts: { ...h.facts, ...patch } });
  const d = h.facts.versus.difference;
  for (const lang of ['en', 'cs']) {
    const w = WORDS[lang];
    const all = [h, variant({ verdict: 'loss' }), variant({ verdict: 'gain' }), variant({ versus: null }),
      variant({ ceiling: null }), variant({ budget: null }), variant({ base: null })];
    for (const x of all) {
      const { title } = headlineText(x, lang);
      assert.ok(!title.includes(w.pct(x.facts.f1)), `${lang}: the heading states the score alone: ${title}`);
      assert.doesNotMatch(title, /scores|dosahuje/);
    }
    assert.ok(headlineText(variant({ verdict: 'loss' }), lang).title.includes(w.ceilWords.loss(w.pp(d))));
    assert.ok(headlineText(variant({ verdict: 'gain' }), lang).title.includes(w.ceilWords.gain(w.pp(d))));
    assert.ok(headlineText(variant({ versus: null }), lang).title.includes(w.ceilWords.unpaired(w.pp(-h.facts.gap / 100))));
    assert.ok(headlineText(variant({ ceiling: null }), lang).title.includes(w.ceilWords.absent));
    assert.ok(!headlineText(variant({ ceiling: null }), lang).finding.includes(w.runs(h.facts.ceiling_runs) + '.'));
    assert.match(headlineText(variant({ budget: null }), lang).title, /^Majordomus (is|je) /);
    assert.ok(headlineText(variant({ older_version: 2, current_version: 3 }), lang).finding.includes(w.older(2, 3)));
    assert.deepEqual(headlineText({ ...h, facts: null }, lang), { title: w.noTitle, finding: w.noFinding });
    // the baseline at the same budget: above, below, level, or absent
    const b = h.facts.base;
    assert.ok(headlineText(h, lang).title.endsWith(w.baseWords.gain(w.ppAbs(b.difference), b.label)));
    assert.ok(headlineText(variant({ base: { ...b, verdict: 'loss' } }), lang).title.endsWith(w.baseWords.loss(w.ppAbs(b.difference), b.label)));
    assert.ok(headlineText(variant({ base: { ...b, verdict: 'none' } }), lang).title.endsWith(w.baseWords.none(w.pp(b.difference), b.label)));
    assert.ok(!headlineText(variant({ base: null }), lang).title.includes(b.label));
    // the token saving: under the threshold it is said to be none; above it, quoted; a cost is "more"
    const small = lang === 'en' ? 'no meaningful saving' : 'žádná podstatná úspora';
    assert.ok(headlineText(variant({ saving: SAVING_THRESHOLD - 0.01 }), lang).finding.includes(small));
    assert.ok(!headlineText(variant({ saving: SAVING_THRESHOLD + 0.2 }), lang).finding.includes(small));
    assert.match(headlineText(variant({ saving: -0.05 }), lang).finding, lang === 'en' ? /5\.0.% more/ : /o 5,0.% víc/);
    assert.ok(!headlineText(variant({ saving: null }), lang).finding.includes(small));
    // what selected nothing is named, and nothing is said when every adapter selected
    const bare0 = h.facts.unselected[0].replace(/@[0-9a-f]{12}$/, '');
    assert.ok(headlineText(h, lang).finding.includes(bare0));
    assert.doesNotMatch(headlineText(h, lang).finding, /@[0-9a-f]{12}/, 'the finding carries a build');
    assert.ok(!headlineText(variant({ unselected: [] }), lang).finding.includes(bare0));
    assert.ok(!headlineText(variant({ retrieval: null }), lang).finding.includes(w.ms(h.facts.retrieval)));
    assert.ok(!headlineText(variant({ fits: 0 }), lang).finding.includes(w.fits(w.pct(0, 0), 256)));
  }
  assert.equal(h.facts.base.label, 'bm25@256');
  assert.ok(h.facts.saving > 0 && h.facts.saving < SAVING_THRESHOLD, 'the recorded saving is under the threshold');
  assert.ok(h.facts.unselected.every((l) => !l.startsWith('majordomus-recall-256')));
  // the tiles state the same figures in each language, and "not measured" where nothing was
  const tEn = tiles(h, 'en');
  assert.ok(tEn.includes(`xmemory reported ${(h.xmemory.f1 * 100).toFixed(2)}\u00a0%, not reproduced here`));
  assert.ok(tiles(h, 'cs').includes('zde nereprodukováno'));
  const bare = { ...h, e2e: null, splitwise: null, cost: null, p95: null, p50: null };
  assert.equal((tiles(bare, 'en').match(/not measured/g) || []).length, 5);
  assert.equal((tiles(bare, 'cs').match(/neměřeno/g) || []).length, 5);
  // with no facts at all, the gap, the tokens and the retrieval are not measured either
  assert.equal((tiles({ ...bare, facts: null }, 'en').match(/not measured/g) || []).length, 8);
  assert.match(tiles({ ...h, facts: { ...h.facts, versus: null } }, 'en'), /no paired test against the full history/);
  assert.match(tiles({ ...h, facts: { ...h.facts, versus: null, ceiling: null } }, 'cs'), /žádný běh celé historie ke srovnání/);
  // the gap tile comes first and is the keyed one; the token tile says when there is no saving
  assert.ok(tEn.indexOf('Against the full history (F1)') < tEn.indexOf('End-to-end F1'));
  assert.match(tEn, /full history \d+, 2\.\d.% fewer: no meaningful saving at this history size/);
  assert.doesNotMatch(tiles({ ...h, facts: { ...h.facts, saving: 0.4 } }, 'en'), /no meaningful saving/);
  assert.match(tiles({ ...h, facts: { ...h.facts, saving: -0.1 } }, 'cs'), /o 10,0.% víc/);
  assert.match(tEn, /Retrieval p50[\s\S]*full history under 1 ms: nothing to search/);
  const oneRun = { ...h, e2e: { ...h.e2e, sd: null, budget: null }, splitwise: { ...h.splitwise, errors: 2, reads: 9, held_out: true, strength: 'weak', scenarios: 4, design: 0.5, all: 0.6 } };
  assert.match(tiles(oneRun, 'en'), /spread not measured over 3 run\(s\)/);
  assert.match(tiles(oneRun, 'en'), /2 of 9 reads errored and count as wrong; 4 scenarios the design did not study \(their earlier failures/);
  assert.match(tiles(oneRun, 'en'), /Splitwise accuracy, weakly held-out half/);
  assert.match(tiles(oneRun, 'cs'), /rozptyl neměřen přes 3 běhy/);
  assert.match(tiles({ ...oneRun, splitwise: { ...oneRun.splitwise, strength: 'strong' } }, 'cs'), /Přesnost na Splitwise, odložená polovina/);
  // Czech counts
  assert.deepEqual([1, 2, 4, 5, 0].map((n) => plural('cs', n, ['a', 'b', 'c'])), ['a', 'b', 'b', 'c', 'c']);
  assert.deepEqual([1, 2].map((n) => plural('en', n, ['a', 'b', 'c'])), ['a', 'b']);
  // the facts come from the headline's version: adapters by kind, runs, models, the paper
  const f = landingFacts(report);
  const lead = bestMajordomus(report, 'end_to_end');
  assert.equal(f.version, lead.methodology_version);
  assert.equal(f.synth, lead.llm.synthesis_model);
  assert.equal(f.arxiv, '2604.27906');
  assert.equal(f.reads, Math.round(lead.pooled.reads / lead.run_count));
  assert.ok(f.kinds.some((k) => k.kind === 'majordomus-assisted' && k.adapters.includes('majordomus-structured-256')));
  assert.equal(f.adapters, f.kinds.reduce((n, k) => n + k.adapters.length, 0));
  assert.equal(f.worse, measuredWorse(atVersion(report, lead.methodology_version)).length);
  const none = landingFacts({ ...report, results: [], published: [] });
  assert.deepEqual([none.reads, none.synth, none.arxiv, none.adapters, none.lead], [null, null, null, 0, null]);
  // the landing: crumbs, the hero with what it rests on, navigation over the given sections,
  // the controls handed in, questions only for sections it knows, links out, and the tour
  const html = landing(report, { lang: 'en', sections, h, controls: '<span id="ctl"></span>' });
  assert.ok(html.includes(`<h1>${en.title}</h1>`.replace(/&/g, '&amp;')));
  assert.match(html, /<li class="[^"]+">3 run\(s\) of the headline adapter<\/li><li class="[^"]+">full history: 1 run\(s\)<\/li><li class="[^"]+">64.% of questions fit 256 tokens whole<\/li>/);
  assert.ok(html.includes('<span id="ctl"></span>'));
  for (const [id] of sections) assert.ok(html.includes(`href="#${id}"`), id);
  assert.ok(html.includes('Is a difference real, or noise?'));
  assert.ok(!/<span class="block text-xs [^"]+">Other<\/span>/.test(html), 'no question for a section the landing does not know');
  assert.ok(html.includes('https://arxiv.org/abs/2604.27906'));
  assert.ok(html.includes(`${report.dataset.url}/tree/${report.dataset.commit}`));
  assert.ok(html.includes('x-data="benchTour('));
  assert.ok(html.includes('data-tour-start'));
  const htmlCs = landing(report, { lang: 'cs', sections, h });
  assert.match(htmlCs, /Za třicet vteřin/);
  assert.ok(htmlCs.includes('https://majordomus.dev/cs/'));
  assert.ok(htmlCs.includes("' z ' + steps.length"));
  // no sections: no questions block, no differences link; no facts: no badges
  const plain = landing({ ...report, published: [] }, { h: { ...h, facts: null } });
  assert.ok(!plain.includes('Questions this page answers'));
  assert.ok(!plain.includes('aria-label="What the headline figure rests on"'));
  assert.ok(!plain.includes('arxiv.org'));
  // an unknown language falls back to English
  assert.equal(headlineText(h, 'de').title, h.title);
  assert.ok(landing(report, { lang: 'de', sections, h }).includes('In thirty seconds'));
});

// The method document and its diagram: Markdown rendered with nothing raw left, code
// highlighted, Mermaid's source derived from the report; and a page per term, linked.
const recorded = () => JSON.parse(fs.readFileSync(path.join(path.dirname(new URL(import.meta.url).pathname),
  '..', '..', '..', '.ai', 'repo', 'benchmarks', 'memory', 'report.json'), 'utf8'));
test('the method document renders Markdown whole and refuses what it cannot render', async () => {
  const { markdown, sections, highlight, inline } = await import('./markdown.mjs');
  const doc = fs.readFileSync(path.join(path.dirname(new URL(import.meta.url).pathname), '..', '..', '..', 'docs', 'MEMORY-BENCHMARK.md'), 'utf8');
  const parts = sections(doc, { base: 'https://example.org/docs/' });
  assert.ok(parts.length >= 5);
  for (const [anchor, title, html] of parts) {
    assert.match(anchor, /^[\p{L}\p{N}-]+$/u);
    assert.ok(title.length > 0);
    const text = html.replace(/<[^>]+>/g, '');
    assert.doesNotMatch(text, /(^|\s)(#{2,} |```|\*\*\w|\[[^\]]+\]\()/, `raw Markdown left in ${anchor}`);
  }
  assert.match(markdown('## A\n\n| x | y |\n|:--|--:|\n| 1 | 2 |\n'), /<table[\s\S]*text-right/);
  assert.match(markdown('```mermaid\nflowchart LR\nA-->B\n```\n'), /<pre class="mermaid">/);
  assert.throws(() => markdown('```sh\nopen'), /unclosed|fence/i);
  assert.throws(() => markdown('<div>raw</div>'), /HTML/i);
  assert.match(highlight('node x.mjs --out "a b" # c', 'sh'), /hl-cmd[\s\S]*hl-flag[\s\S]*hl-str[\s\S]*hl-com/);
  assert.match(highlight('{"a": 1, "b": true}', 'json'), /hl-key[\s\S]*hl-num[\s\S]*hl-lit/);
  assert.match(inline('[x](y.md) `c` **b**', { base: 'https://e.org/d/' }), /href="https:\/\/e\.org\/d\/y\.md"[\s\S]*<code>c<\/code>[\s\S]*<strong>b<\/strong>/);
});

test('the method diagram is derived from the report and every node leads somewhere', async () => {
  const { methodDiagram } = await import('./diagram.mjs');
  const report = recorded();
  for (const lang of ['en', 'cs']) {
    const { src, links } = methodDiagram(report, lang);
    assert.match(src, /^flowchart LR/);
    assert.ok(src.includes(report.dataset.commit.slice(0, 7)), 'the dataset commit');
    assert.ok(src.includes(String(report.paired.iterations)) || src.includes(report.paired.iterations.toLocaleString(lang === 'cs' ? 'cs-CZ' : 'en-US')), 'the bootstrap iterations');
    const nodes = [...src.matchAll(/^\s+(\w+)[[({]/gm)].map((m) => m[1]);
    assert.ok(nodes.length >= 6);
    for (const n of nodes) assert.ok(links[n], `node ${n} leads nowhere`);
    // a label is one quoted string whose only markup is Mermaid's line break
    for (const [, label] of src.matchAll(/\["(.*)"\]$/gm)) assert.doesNotMatch(label.replace(/<br\/>/g, ''), /[<>"]/, 'labels are escaped for Mermaid');
  }
});

test('every term has its own page in every language, derived and linked', async () => {
  const report = recorded();
  const { termPages, anchorsOf, usesOf, relatedOf, formsJson, FORMS, termSlug } = await import('./terms.mjs');
  const { TERMS } = await import('./explain.mjs');
  const { renderPage, designOf, VERSIONS } = await import('./page.mjs');
  const page = renderPage(report);
  const anchors = anchorsOf(page);
  assert.throws(() => termPages(report, { design: designOf(), versions: VERSIONS }), /anchors/);
  const pages = termPages(report, { design: designOf(), versions: VERSIONS, anchors });
  const keys = Object.keys(TERMS);
  assert.equal(pages.length, 2 * (keys.length + 1));
  for (const k of keys) {
    assert.ok(FORMS[k], `${k} has the words prose names it by`);
    assert.ok(usesOf(k).length > 0, `${k} is used somewhere`);
    assert.ok(!relatedOf(k).includes(k));
  }
  for (const [rel, html] of pages) {
    const lang = rel.startsWith('cs/') ? 'cs' : 'en';
    assert.match(html, new RegExp(`<html lang="${lang}"`));
    assert.match(html, /<link rel="canonical" href="https:[^"]+\/terms\//);
    assert.match(html, /hreflang="cs"[\s\S]*hreflang="en"|hreflang="en"[\s\S]*hreflang="cs"/);
    for (const [, a] of html.matchAll(/href="\.\.\/index\.html#([\w-]+)"/g)) assert.ok(page.includes(`id="${a}"`), `${rel} links to #${a}`);
    for (const [, f] of html.matchAll(/href="([\w-]+\.html)"/g)) assert.ok(pages.some(([r]) => r.endsWith(`terms/${f}`)), `${rel} links to ${f}`);
  }
  const f1 = pages.find(([r]) => r === 'terms/micro-f1-and-accuracy.html')[1];
  assert.match(f1, /id="pr-p"[\s\S]*id="pr-r"/, 'the F1 page carries its model');
  assert.match(f1, /id="term-table"/);
  const paired = pages.find(([r]) => r === 'cs/terms/paired-difference.html')[1];
  assert.match(paired, /id="pair-pick"/);
  assert.match(paired, /"locale":"cs-CZ"/);
  // the linker's words: longest first, each leading to a term page
  const forms = formsJson('cs', 'terms/');
  for (let i = 1; i < forms.length; i += 1) assert.ok(forms[i - 1][0].length >= forms[i][0].length);
  for (const [, href] of forms) assert.ok(keys.some((k) => href === `terms/${termSlug(k)}.html`));
  assert.match(page, /id="term-forms"/);
  assert.match(page, /class="term-page[^"]*" href="terms\/[\w-]+\.html"/);
});

test('the site serves the page with every library from its own origin, at the pinned version', async () => {
  const { LIBRARIES, cdnOf, copyLibraries, selfHosted } = await import('./site.mjs');
  const { renderPage, VERSIONS } = await import('./page.mjs');
  const report = JSON.parse(fs.readFileSync(new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url), 'utf8'));
  const html = renderPage(report);
  // the page as rendered loads each library from the CDN at its pinned version
  for (const lib of LIBRARIES) assert.ok(html.includes(`"${cdnOf(lib)}"`), lib.name);
  assert.equal(cdnOf(LIBRARIES[0]), `https://cdn.jsdelivr.net/npm/echarts@${VERSIONS.echarts}/dist/echarts.min.js`);
  // served from the site: no other origin remains, each library at its own path
  const served = selfHosted(html);
  for (const lib of LIBRARIES) {
    assert.ok(served.includes(`src="${lib.served}"`), lib.served);
    assert.ok(!served.includes(cdnOf(lib)));
  }
  // nothing is loaded from another origin; the canonical and alternate addresses name the site
  for (const [tag] of served.matchAll(/<(?:script|link)\b[^>]*\b(?:src|href)="https?:\/\/[^"]*"[^>]*>/g)) {
    assert.match(tag, /^<link rel="(canonical|alternate)"[^>]*href="https:\/\/majordomus\.dev\//, tag);
  }
  // and a page whose remote link loads something is refused
  assert.throws(() => selfHosted(html.replace('</head>', '<link rel="preload" href="https://x.example/a.js">\n</head>')), /another origin/);
  // the artifact's web font is left out; the stack falls back to the site's system fonts
  assert.ok(html.includes('href="https://fonts.googleapis.com'));
  assert.ok(!served.includes('fonts.googleapis.com'));
  assert.ok(served.includes('ui-sans-serif,system-ui'));
  // a description from its headline where the page states none, and never a second one
  // one description: the page's own when its head writes one, else its headline's
  assert.equal(served.match(/<meta name="description"/g).length, 1);
  const bare = html.replace(/<meta name="description"[^>]*>\n?/, '');
  assert.match(selfHosted(bare), /<meta name="description" content="Within \d+ tokens, Majordomus is [^"]+">/);
  const described = bare.replace('</head>', '<meta name="description" content="x"></head>');
  assert.equal(selfHosted(described).split('<meta name="description"').length, 2);
  assert.ok(!selfHosted(bare.replace(/<h1[^>]*>[\s\S]*?<\/h1>/, '')).includes('<meta name="description"'));
  // and it carries the site's own icon, once
  assert.equal(served.split('<link rel="icon" type="image/svg+xml" href="/favicon.svg">').length, 2);
  assert.throws(() => selfHosted(html.replace('</head>', '')), /no <\/head> to carry the site icon/);
  // the site's sections, from its own navbar declaration, in order
  const { siteBar, siteGroups } = await import('./site.mjs');
  const nav = fs.readFileSync(new URL('../../../site/data/nav.toml', import.meta.url), 'utf8');
  const groups = siteGroups(nav);
  assert.ok(groups.length >= 3);
  assert.deepEqual(groups[0], { label: nav.match(/^\[\[groups\]\]\nlabel = "([^"]+)"/m)[1], href: nav.match(/^\[\[groups\]\]\nlabel = "[^"]+"\nhref = "([^"]+)"/m)[1] });
  assert.ok(groups.some((g) => g.href === '/challenge/'));
  assert.throws(() => siteGroups('# nothing'), /names no section/);
  assert.deepEqual(siteGroups('[[groups]]\nlabel = "A & B"\nhref = "/a/"\n[[groups]]\nhref = "/b/"\n'), [{ label: 'A & B', href: '/a/' }]);
  assert.ok(siteBar([{ label: 'A & B', href: '/a/' }]).includes('href="/a/">A &amp; B</a>'));
  // the mark takes the text's colour, so it shows on a dark page as on a light one
  const bar = siteBar(groups);
  assert.match(bar, /<svg[^>]*class="h-6 w-6" aria-hidden="true">/);
  assert.ok(bar.includes('currentColor') && !bar.includes('/favicon.svg') && !bar.includes('GENERATED FILE'));
  // the sections in the page's language, in the words the site itself translates them with
  const { localGroups } = await import('./site.mjs');
  assert.equal(localGroups(groups, 'en'), groups);
  assert.equal(localGroups(null, 'cs'), null);
  const czech = localGroups(groups, 'cs');
  assert.deepEqual(czech.map((g) => g.href), groups.map((g) => (g.href.startsWith('/') ? `/cs${g.href}` : g.href)));
  assert.ok(czech.every((g, k) => g.label !== groups[k].label), 'a section keeps its English name on the Czech page');
  assert.deepEqual(localGroups([{ label: 'No such section', href: 'https://x.example/' }], 'cs'), [{ label: 'No such section', href: 'https://x.example/' }]);
  // with the bar: above the page, its menu toggled by the site's own navbar script, loaded once
  const barred = selfHosted(html, groups);
  assert.ok(barred.indexOf('aria-label="majordomus.dev"') < barred.indexOf('<main'));
  assert.ok(barred.includes('data-collapse-toggle="navbar-main"') && barred.includes('id="navbar-main"'));
  assert.equal(barred.split('src="/js/nav.js"').length, 2);
  for (const g of groups) assert.ok(barred.includes(`href="${g.href}"`), g.href);
  assert.throws(() => selfHosted(html.replace(/<body[^>]*>/, ''), groups), /no <body> to carry the site bar/);
  // a page that does not load a library, or loads anything else from another origin, is refused
  assert.throws(() => selfHosted(html.replace(`"${cdnOf(LIBRARIES[1])}"`, '"/x.js"')), /does not load flowbite from/);
  assert.throws(() => selfHosted(html.replace('</head>', '<link rel="stylesheet" href="https://example.org/a.css"></head>')),
    /still loads https:\/\/example\.org\/a\.css from another origin/);
  // copied from node_modules at the pinned version; another version or none is refused
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'mb-site-'));
  const mods = path.join(tmp, 'node_modules');
  const install = (name, version) => {
    const lib = LIBRARIES.find((l) => l.name === name);
    fs.mkdirSync(path.join(mods, path.dirname(lib.file)), { recursive: true });
    fs.writeFileSync(path.join(mods, name, 'package.json'), JSON.stringify({ version }));
    fs.writeFileSync(path.join(mods, lib.file), `/* ${name} */`);
  };
  assert.throws(() => copyLibraries(mods, path.join(tmp, 'static')), /no echarts at .*; run: npm ci/);
  for (const lib of LIBRARIES) install(lib.name, VERSIONS[lib.name]);
  copyLibraries(mods, path.join(tmp, 'static'));
  for (const lib of LIBRARIES) {
    assert.equal(fs.readFileSync(path.join(tmp, 'static', lib.served), 'utf8'), `/* ${lib.name} */`);
  }
  install('alpinejs', '0.0.1');
  assert.throws(() => copyLibraries(mods, path.join(tmp, 'static')), /alpinejs 0\.0\.1 is installed and the page pins/);
  fs.rmSync(tmp, { recursive: true, force: true });
});

test('on the site the pages carry its share card, its search, its sitemap and its language prefixes', async () => {
  const { joinSitemap, selfHosted, siteChrome, siteGroups } = await import('./site.mjs');
  const { CARD, LOCALES, headMeta, languageSwitch } = await import('./explain.mjs');
  const { termPages, anchorsOf } = await import('./terms.mjs');
  const { renderPage, designOf, VERSIONS } = await import('./page.mjs');
  const report = recorded();
  // the share contract: the site's card at the size its PNG header states, the language's locale
  // and the other languages' as alternates, from site/i18n/languages.json
  const png = fs.readFileSync(new URL('../../../site/static/images/social-card.png', import.meta.url));
  assert.deepEqual([CARD.width, CARD.height], [png.readUInt32BE(16), png.readUInt32BE(20)]);
  const head = headMeta(report, { title: 'T', description: 'D', lang: 'cs', path: 'terms/budget.html' });
  assert.match(head, new RegExp(`property="og:locale" content="${LOCALES.cs}"`));
  assert.match(head, new RegExp(`property="og:locale:alternate" content="${LOCALES.en}"`));
  assert.match(head, /property="og:image" content="https:\/\/majordomus\.dev\/images\/social-card\.png"/);
  assert.match(head, new RegExp(`property="og:image:width" content="${CARD.width}"`));
  assert.match(head, /name="twitter:card" content="summary_large_image"/);
  assert.match(head, /name="twitter:image:alt" content="T"/);
  // a budget that held every history whole is marked as selecting nothing, in both languages
  const { shown } = await import('./datatable.mjs');
  assert.equal(shown('fits', 1, 'en'), '100.0\u00a0% (no selection)');
  assert.equal(shown('fits', 1, 'cs'), '100,0\u00a0% (bez výběru)');
  assert.equal(shown('fits', 0.642, 'en'), '64.2\u00a0%');
  // every control a reader can use says which behaviour it has (interaction-specs/memory-benchmark)
  const page = renderPage(report);
  const pages = [['index.html', page], ...termPages(report, { design: designOf(), versions: VERSIONS, anchors: anchorsOf(page) })];
  for (const [rel, html] of pages) {
    const markup = html.replace(/<script\b[^>]*>[\s\S]*?<\/script>/g, '');
    for (const [tag] of markup.matchAll(/<(?:button|select|input)\b[^>]*>/g)) assert.match(tag, /data-bench="[a-z-]+"/, `${rel}: ${tag.slice(0, 90)}`);
  }
  // the search and the sections as the built homepage of each language renders them
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'mb-chrome-'));
  assert.equal(siteChrome(tmp, 'en'), null, 'no site built there');
  const trigger = '<button type="button" data-site-search-open aria-controls="site-search">Hledat</button>';
  const dialog = '<dialog id="site-search" data-index="/docs/index.json"><input type="search"></dialog>';
  const script = '<script defer src="https://majordomus.dev/js/search.js"></script>';
  fs.mkdirSync(path.join(tmp, 'cs'));
  fs.writeFileSync(path.join(tmp, 'cs', 'index.html'), `<html><body><nav>${trigger}</nav>${dialog}${script}</body></html>`);
  const chrome = siteChrome(tmp, 'cs');
  assert.deepEqual(chrome, { trigger, dialog, script });
  fs.writeFileSync(path.join(tmp, 'index.html'), `<html><body>${trigger}${trigger}${dialog}${script}</body></html>`);
  assert.throws(() => siteChrome(tmp, 'en'), /carries 2 search trigger\(s\), not one/);
  const groups = siteGroups(fs.readFileSync(new URL('../../../site/data/nav.toml', import.meta.url), 'utf8'));
  const served = selfHosted(page, groups, { chrome });
  assert.ok(served.indexOf(trigger) < served.indexOf('</nav>') && served.indexOf(trigger) > served.indexOf('aria-label="majordomus.dev"'));
  assert.equal(served.split(dialog).length, 2);
  assert.ok(served.indexOf(script) < served.indexOf('src="/js/nav.js"'), 'the site\'s own script is not another origin');
  // the language switch takes the other language's address on the site
  const sw = selfHosted(`${page.replace('</body>', `${languageSwitch('en')}</body>`)}`, groups);
  assert.match(sw, /<a class="lang-switch[^"]*" href="\/cs\/benchmarks\/memory\/"/);
  // the sitemap: each English page and its copies, with hreflang alternates, once
  fs.writeFileSync(path.join(tmp, 'sitemap.xml'), '<?xml version="1.0"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n</urlset>');
  const routes = ['/benchmarks/memory/index.html', '/benchmarks/memory/terms/budget.html'];
  assert.equal(joinSitemap(tmp, routes, { base: 'https://majordomus.dev', languages: ['en', 'cs'] }), 4);
  const xml = fs.readFileSync(path.join(tmp, 'sitemap.xml'), 'utf8');
  assert.match(xml, /<loc>https:\/\/majordomus\.dev\/benchmarks\/memory\/<\/loc>/);
  assert.match(xml, /<loc>https:\/\/majordomus\.dev\/cs\/benchmarks\/memory\/terms\/budget\.html<\/loc><xhtml:link rel="alternate" hreflang="en" href="https:\/\/majordomus\.dev\/benchmarks\/memory\/terms\/budget\.html"\/>/);
  assert.match(xml, /hreflang="x-default" href="https:\/\/majordomus\.dev\/benchmarks\/memory\/"/);
  assert.equal(joinSitemap(tmp, routes, { base: 'https://majordomus.dev', languages: ['en', 'cs'] }), 0, 'twice adds nothing');
  fs.writeFileSync(path.join(tmp, 'sitemap.xml'), '<urlset>');
  assert.throws(() => joinSitemap(tmp, ['/x.html'], { base: 'https://majordomus.dev', languages: ['en'] }), /no <\/urlset>/);
  fs.rmSync(path.join(tmp, 'sitemap.xml'));
  assert.throws(() => joinSitemap(tmp, routes, { base: 'https://majordomus.dev', languages: ['en'] }), /the site was not built there/);
});
