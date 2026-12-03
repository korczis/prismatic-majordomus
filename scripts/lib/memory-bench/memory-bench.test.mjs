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
  bestMajordomus, designOf, headline, pageData, renderPage, reproduce, splitwiseHeadline, wholeHistory,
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
  // the Splitwise tile is the newest result of the headline adapter that is not whole history
  const newest = (r) => [...r.runs].sort().at(-1);
  const chosenSw = (rep) => rep.results.filter((r) => r.suite === 'splitwise'
    && r.adapter.name === h.adapter && !wholeHistory(r))
    .sort((a, b) => (newest(a) < newest(b) ? 1 : -1))[0];
  const sw = chosenSw(report);
  assert.deepEqual(h.splitwise, splitwiseHeadline(sw));
  assert.equal(h.splitwise.held_out, Boolean(sw.partitions), 'a v3 result headlines its held-out half');
  const errored = structuredClone(report);
  const ew = chosenSw(errored);
  const errTarget = ew.partitions ? ew.partitions.find((p) => p.name === 'held_out') : ew.pooled;
  errTarget.errors = 3;
  assert.match(renderPage(errored), /3 of \d+ reads errored and count as wrong/);
  errTarget.errors = 0;
  assert.doesNotMatch(renderPage(errored), /reads errored/);
  // a result that handed over the whole history is never the headline, in either suite
  for (const suite of ['end_to_end', 'splitwise']) {
    for (const r of report.results.filter((x) => x.suite === suite && x.adapter.kind === 'majordomus')) {
      if (wholeHistory(r)) assert.notEqual(r, bestMajordomus(report, suite));
    }
  }
  assert.ok(report.results.some(wholeHistory), 'the recorded runs hold a whole-history result');
  assert.equal(wholeHistory(best), false);
  // the finding names a loss only when the paired interval against the ceiling excludes zero
  const pairOf = (rep, hh) => rep.paired.comparisons.find((c) => c.suite === 'end_to_end'
    && [c.a, c.b].includes(bestMajordomus(rep, 'end_to_end').label)
    && [c.a, c.b].some((l) => l.startsWith('full-history')));
  const shown = pairOf(report, h);
  assert.equal(shown.f1.excludes_zero, false, 'the recorded report covers zero');
  assert.match(h.finding, /points higher, which is no measured difference \(the paired interval covers zero\)\. 64.% of its reads fit the budget whole\./);
  const lossy = structuredClone(report);
  pairOf(lossy, h).accuracy.excludes_zero = true;
  assert.doesNotMatch(headline(lossy).finding, /a measured loss/, 'accuracy does not judge an F1 gap');
  pairOf(lossy, h).f1.excludes_zero = true;
  assert.match(headline(lossy).finding, /a measured loss \(paired interval excludes zero\), in what retrieval hands over\./);
  // the direction comes from the paired difference, whichever side the pair names first
  const lp = pairOf(lossy, h);
  [lp.a, lp.b] = [lp.b, lp.a];
  assert.match(headline(lossy).finding, /a measured gain over the ceiling/);
  [lp.a, lp.b] = [lp.b, lp.a];
  lp.f1.difference = -lp.f1.difference;
  assert.match(headline(lossy).finding, /a measured gain over the ceiling/);
  // an adapter above its ceiling is stated as lower, never as negative points higher
  const above = structuredClone(report);
  const ceil = above.results.find((r) => r.suite === 'end_to_end' && r.adapter.name === 'full-history'
    && r.methodology_version === bestMajordomus(above, 'end_to_end').methodology_version);
  ceil.f1.mean = bestMajordomus(above, 'end_to_end').f1.mean - 0.02;
  assert.match(headline(above).finding, /reaches [\d.]+.%, 2\.00 points lower, which/);
  const unpaired = structuredClone(report);
  unpaired.paired.comparisons = unpaired.paired.comparisons.filter((c) => c !== pairOf(unpaired, h));
  const bu = bestMajordomus(unpaired, 'end_to_end');
  bu.budget = { ...bu.budget, fits_budget_share: 0 };
  assert.doesNotMatch(headline(unpaired).finding, /of its reads fit the budget whole/, 'none fit: nothing to say');
  bu.budget = null;
  assert.match(headline(unpaired).finding, /no measured difference \(no paired comparison\)\.$/);
  const noPaired = structuredClone(report);
  delete noPaired.paired;
  assert.match(headline(noPaired).finding, /no paired comparison/);
  // no ceiling of the headline's own version: no ceiling sentence, never another version's
  const noCeiling = structuredClone(report);
  noCeiling.results = noCeiling.results.filter((r) => !(r.suite === 'end_to_end'
    && r.adapter.name === 'full-history' && r.methodology_version === bestMajordomus(noCeiling, 'end_to_end').methodology_version));
  assert.equal(headline(noCeiling).finding, 'Run the suite to measure it.');
  // nor a ceiling of another synthesis model, judge or dataset under the same version
  for (const change of [(r) => { r.llm = { ...r.llm, synthesis_model: 'other' }; },
    (r) => { r.llm = { ...r.llm, judge_model: 'other' }; }, (r) => { r.dataset_commit = 'other'; }]) {
    const other = structuredClone(report);
    other.results.filter((r) => r.suite === 'end_to_end' && r.adapter.name === 'full-history').forEach(change);
    assert.equal(headline(other).finding, 'Run the suite to measure it.');
  }
  // the page's methodology version comes first; an older version stands only when it is alone
  const older = structuredClone(report);
  const v3 = bestMajordomus(older, 'end_to_end');
  const v2best = older.results.filter((r) => r.suite === 'end_to_end' && r.adapter.kind === 'majordomus'
    && r.methodology_version !== older.methodology_version && !wholeHistory(r));
  assert.ok(v2best.length, 'the recorded runs hold an older version\'s result');
  v2best[0].f1.mean = 0.999;
  assert.equal(bestMajordomus(older, 'end_to_end'), v3, 'a higher older-version score is not the headline');
  older.results = older.results.filter((r) => !(r.suite === 'end_to_end' && r.methodology_version === older.methodology_version));
  assert.equal(bestMajordomus(older, 'end_to_end').methodology_version, v2best[0].methodology_version);
  // the Splitwise tile is of the headline's version, never another version's newest run
  const swOther = structuredClone(report);
  swOther.results.filter((r) => r.suite === 'splitwise').forEach((r) => { r.methodology_version = 99; });
  assert.equal(headline(swOther).splitwise, null);
  // the headline result itself (the same adapter may also have an older version's row)
  const eb = bestMajordomus(errored, 'end_to_end');
  eb.budget = { tokens: 1, mean_used: 1, fits_budget_share: 1, rungs: {} };
  assert.notEqual(headline(errored).adapter === h.adapter && headline(errored).e2e.f1 === h.e2e.f1, true);
  const swAll = errored.results.filter((r) => r.suite === 'splitwise');
  swAll.forEach((r) => { r.budget = { tokens: 1, mean_used: 1, fits_budget_share: 1, rungs: {} }; });
  assert.equal(headline(errored).splitwise, null);
  // the paired table reads each suite by its primary metric and names it, and marks a
  // comparison between budgets that differ
  const pairedHtml = renderPage(report);
  const row = (c) => {
    const html = pairedHtml;
    const cell = `>${esc(c.suite.replace(/_/g, '-'))}</td><td class="py-2 pr-3"><code>${esc(c.a)}</code> − <code>${esc(c.b)}</code>`;
    const i = html.indexOf(cell);
    assert.ok(i >= 0 && html.indexOf(cell, i + 1) < 0, `one row for ${c.suite} ${c.a} − ${c.b}`);
    return html.slice(i, html.indexOf('</tr>', i));
  };
  const esc = (v) => String(v).replace(/[&<>"']/g, (ch) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[ch]);
  const swSplit = report.paired.comparisons.find((c) => c.suite === 'splitwise' && c.f1.excludes_zero && !c.accuracy.excludes_zero);
  assert.ok(swSplit, 'the recorded report holds a Splitwise pair whose F1 and accuracy disagree');
  assert.match(row(swSplit), /no measured difference in accuracy/);
  const e2eSplit = report.paired.comparisons.find((c) => c.suite === 'end_to_end' && !c.f1.excludes_zero && c.accuracy.excludes_zero);
  if (e2eSplit) assert.match(row(e2eSplit), /no measured difference in F1/);
  const higher = report.paired.comparisons.find((c) => c.suite === 'splitwise' && c.accuracy.excludes_zero && c.accuracy.difference < 0);
  assert.match(row(higher), new RegExp(`<code>${esc(higher.b).replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}</code>`));
  assert.match(row(higher), / higher in accuracy/);
  const tokensOf = (suite, label) => report.results.find((r) => r.suite === suite && r.label === label)?.budget?.tokens ?? null;
  const uneven = report.paired.comparisons.find((c) => tokensOf(c.suite, c.a) && tokensOf(c.suite, c.b) && tokensOf(c.suite, c.a) !== tokensOf(c.suite, c.b));
  const even = report.paired.comparisons.find((c) => tokensOf(c.suite, c.a) && tokensOf(c.suite, c.a) === tokensOf(c.suite, c.b));
  assert.match(row(uneven), new RegExp(`unequal budgets, ${tokensOf(uneven.suite, uneven.a)} and ${tokensOf(uneven.suite, uneven.b)} tokens`));
  assert.doesNotMatch(row(even), /unequal budgets/);
  // xmemory's figures are named as reported, not reproduced; runs are counted by version
  const shownPage = renderPage(report);
  assert.match(shownPage, /xmemory reported [\d.]+.%, not reproduced here/);
  assert.doesNotMatch(shownPage, /xmemory published [\d]/);
  const byVersion = (pick) => report.results.filter(pick).reduce((n, r) => n + r.run_count, 0);
  const cur = byVersion((r) => r.methodology_version === report.methodology_version);
  const old = byVersion((r) => r.methodology_version !== report.methodology_version);
  assert.ok(old > 0, 'the recorded runs hold older versions');
  assert.ok(shownPage.includes(`<code>${cur} under version ${report.methodology_version}, ${old} under other versions, reported apart</code>`));
  const onlyCurrent = structuredClone(report);
  onlyCurrent.results = onlyCurrent.results.filter((r) => r.methodology_version === report.methodology_version);
  assert.ok(renderPage(onlyCurrent).includes(`<code>${cur} under version ${report.methodology_version}</code>`));
  const steps = reproduce(report).split('\n');
  assert.equal(steps[0], 'scripts/memory-bench.mjs fetch');
  for (const r of report.results) {
    assert.ok(steps.some((l) => l.includes(`--suite ${r.suite} --adapter ${r.adapter.name} `)), r.label);
  }
  const html = renderPage(report);
  assert.match(html, /^<!DOCTYPE html>/);
  assert.ok(html.includes('<td class="py-2 pr-3">end-to-end</td>'));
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
  assert.doesNotMatch(renderPage({ ...report, results: [e2e, { ...sw, partitions: undefined }] }),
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
  const own = new Set(['num', 'key', 'scroll', 'fig', 'chart', 'frame', 'suite', 'maximize']);
  const classes = new Set([...html.matchAll(/class="([^"$+]+)"/g)].flatMap((m) => m[1].split(/\s+/)).filter(Boolean));
  const escaped = (c) => c.replace(/[^a-zA-Z0-9_-]/g, (ch) => `\\${ch}`);
  assert.ok(classes.size > 50);
  assert.deepEqual([...classes].filter((c) => !own.has(c) && !css.includes(`.${escaped(c)}`)), []);
  assert.match(inlineCss(html, css), /<style data-tailwind>\/\*! tailwindcss/);
});
