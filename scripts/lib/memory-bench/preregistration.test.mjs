// Contract tests of the pre-registered evaluation and the frozen holdout
// (docs/MEMORY-PAIRED-REPLAY.md, "Pre-registration and holdout"): the record declares what the
// holdout and the committed runs measure; `verify` binds a registered job to its job, its
// holdout and the evaluation derived from its raw runs; verify and the runner refuse a plan that
// deviates from the pre-registration, an altered holdout, a retrieval-only score for an opaque
// adapter and micro-F1 averaged from percentages. Synthetic jobs only, written to a temporary
// directory and never registered as benchmark runs; no network, no model, no key.
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { readCounts, strictMatch } from './metrics.mjs';
import { runIdOf } from './run.mjs';
import { planBudget } from './budget.mjs';
import { loadSuite } from './dataset.mjs';
import { privateDataFindings } from './paired-verify.mjs';
import {
  CAP_RULE, EXTERNAL_PLAYER, codeDigest, failuresOf, freezePlan, jobWriter, planQuestions,
  plannedCalls, playerFile, receiptOf, savePair, sha256, stampRun,
} from './paired-job.mjs';
import { goldOf, kindDistribution, loadHoldout, parseHoldout, volumeOf } from './holdout.mjs';
import {
  loadPreregistration, plannedModelCalls, registeredJob, registeredJobs, registrationOf,
} from './preregistration.mjs';
import { EVALUATION_FILE, averagedF1s, evaluate, pooledMicro, retrievalOnly } from './evaluation.mjs';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const RUNNER = path.join(root, 'scripts/memory-external-run.mjs');
const RUNS = path.join(root, '.ai/repo/benchmarks/memory/runs');
const m = JSON.parse(fs.readFileSync(path.join(root, '.ai/repo/benchmarks/memory/methodology.json'), 'utf8'));
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'paired-prereg-test-'));
test.after(() => fs.rmSync(tmp, { recursive: true, force: true }));

const { record: PREREG, sha256: PREREG_SHA } = loadPreregistration(root);
const HOLDOUT = loadHoldout(root, PREREG);
const HOLDOUT_COHORT = PREREG.cohorts.find((c) => c.id === 'holdout');
const JOB = registeredJob(PREREG, PREREG.primary_comparison.job);
const PLAYERS = JOB.players.map((name) => ({ name, kind: PREREG.players[name].kind }));
const NATIVE = PLAYERS[0].name;

// The newest committed run of the current methodology at the pinned dataset, for its prompts
// and the end_to_end inventory: the holdout's prompts are the xmemory Appendix A and B.
const reference = (() => {
  const dir = path.join(RUNS, 'end_to_end');
  for (const file of fs.readdirSync(dir).sort().reverse()) {
    const run = JSON.parse(fs.readFileSync(path.join(dir, file), 'utf8'));
    if (run.methodology_version === m.version && run.dataset?.commit === m.dataset.commit && !run.fake
      && run.scenarios.length === 4) return run;
  }
  throw Error('no committed end_to_end run of the current methodology over all four scenarios');
})();
const PLAN_TIME = Date.parse('2026-12-05T12:00:00.000Z');
const HEAD = execFileSync('git', ['-C', root, 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
const CODE = codeDigest(root, 'HEAD');
const LAUNCHER = path.join(tmp, 'vendor-launcher');
const CONFIG = path.join(tmp, 'launcher.json');
const NATIVE_BIN = path.join(tmp, 'native-majordomus');
fs.writeFileSync(LAUNCHER, '#!/bin/sh\n', { mode: 0o755 });
fs.writeFileSync(NATIVE_BIN, '#!/bin/sh\necho majordomus fixture\n', { mode: 0o755 });
fs.writeFileSync(CONFIG, JSON.stringify({ command: LAUNCHER, args: ['{dir}'] }));

// A deterministic, varied outcome per read, so that exact counts, fact counts and retrieval
// differ between players, kinds and scenarios, and pooled micro-F1 differs from averaged F1.
function outcome(player, s, index, kind) {
  const n = s * 7 + index * 3 + (player === NATIVE ? 0 : 1);
  return { exact: n % 3 !== 0, labelFacts: kind === 'persistent_context' ? 2 : 1, extra: 1 + (n % 4) };
}

function syntheticRead(player, scenario, s, action, index, afterWrite, bytes) {
  const opaque = PREREG.players[player.name].references === 'opaque';
  const gold = action.gold_seqs;
  const { exact, labelFacts, extra } = outcome(player.name, s, index, action.kind);
  const picked = [...new Set([...gold.filter((g, i) => exact || i > 0), Math.max(1, afterWrite - 1)])]
    .filter((x) => x <= afterWrite).sort((a, b) => a - b);
  const memories = opaque ? [null, null] : picked;
  const prediction = exact ? action.label : `Not the answer, ${player.name} ${index}`;
  const fp = exact ? [] : Array.from({ length: extra }, (_, i) => `wrong ${i}`);
  const fn = exact ? [] : Array.from({ length: Math.max(1, labelFacts - 1) }, (_, i) => `missing ${i}`);
  const verdict = { reasoning: 'synthetic', label_facts_count: labelFacts,
    prediction_facts_count: exact ? labelFacts : extra + 1, precision: 0, recall: 0,
    false_positives: fp, false_negatives: fn };
  const read = {
    scenario: scenario.id, domain: scenario.domain, index, after_write: afterWrite, query: action.query,
    categories: action.categories, label: action.label, memories,
    retrieval_latency_ms: 5 + index + s,
    trace: { native: opaque ? { format: 'opaque-mcp-text-blocks' } : { returned: memories.length },
      cap: { rule: CAP_RULE, bytes, used: Math.min(bytes, 120 * memories.length), returned: memories.length,
        kept: memories.length, context_sha256: sha256(`${player.name}${scenario.id}${index}`) } },
    error: null,
    prediction,
    synthesis: { usage: { input_tokens: 600 + index, output_tokens: 6, cost_usd: 0.002, models: [m.models.synthesis] },
      latency_ms: 1000 + 10 * index + s, attempts: 1 },
    judge: { verdict, usage: { input_tokens: 900, output_tokens: 120, cost_usd: 0.004, models: [m.models.judge] },
      latency_ms: 2000 + index, attempts: 1 },
  };
  read.counts = readCounts(verdict);
  read.strict = strictMatch(read.label, read.prediction);
  return read;
}

function syntheticRun(player, repeat, slot, scenarios, bytes, job) {
  const startedAt = new Date(PLAN_TIME + (job * 10 + repeat * 2 + slot) * 60000).toISOString();
  const reads = [];
  const writes = [];
  scenarios.forEach((scenario, s) => {
    let seq = 0;
    let index = 0;
    for (const action of scenario.actions) {
      if (action.op === 'write') {
        seq += 1;
        writes.push({ scenario: scenario.id, seq, latency_ms: (player.name === NATIVE ? 3 : 20) + seq });
        continue;
      }
      index += 1;
      reads.push(syntheticRead(player, scenario, s, action, index, seq, bytes));
    }
  });
  // one failed synthesis on the external side: it stays in every denominator
  if (player.name === EXTERNAL_PLAYER && repeat === 1) {
    const failed = reads[3];
    failed.error = 'synthesis: timed out';
    for (const k of ['prediction', 'synthesis', 'judge', 'counts', 'strict']) delete failed[k];
  }
  return {
    schema: 'memory-bench-run/v1',
    run_id: runIdOf('holdout', player.name, startedAt, reads.length),
    started_at: startedAt,
    finished_at: new Date(Date.parse(startedAt) + 30000).toISOString(),
    suite: 'holdout',
    scenarios: scenarios.map((x) => ({ id: x.id, file: x.file, sha256: x.sha256 })),
    adapter: { name: player.name, kind: player.kind, description: 'synthetic fixture' },
    llm: { transport: 'claude-cli', synthesis_model: m.models.synthesis, judge_model: m.models.judge },
    prompts: reference.prompts,
    fake: false,
    writes,
    reads,
  };
}

function ledgerOf(runs, plan) {
  let attempts = 0;
  let usd = 0;
  for (const run of runs) {
    for (const r of run.reads) {
      for (const step of [r.synthesis, r.judge]) {
        if (!step) continue;
        attempts += step.attempts ?? 1;
        usd += step.usage.cost_usd;
      }
    }
  }
  return { attempts, max_transport_calls: plan.budget.max_transport_calls, max_usd: plan.budget.max_usd,
    reported_usd: usd, charged_usd: usd, unknown_cost_attempts: 0, refused: 0 };
}

let jobs = 0;
// A registered holdout job written the way the runner writes one. `params` edits what the
// plan is frozen from (so everything derived from it stays consistent and only the check under
// test can object), `evaluation` edits the evaluation before it is saved.
function job({ params: editParams = () => {}, evaluation: editEvaluation = () => {}, holdout = HOLDOUT } = {}) {
  const n = ++jobs;
  const dir = path.join(tmp, `job-${n}`);
  fs.mkdirSync(dir);
  const p = {
    op: 'pair', suite: 'holdout', scope: 'ALL', repeats: JOB.repeats, bytes: JOB.bytes, nativeAdapter: NATIVE,
    methodology: m, prompts: reference.prompts, runner: HEAD, dirty: false,
    external: { name: 'fixture-server', version: '0' }, launcherSha: sha256(fs.readFileSync(LAUNCHER)),
    configSha: sha256(fs.readFileSync(CONFIG)),
    native: { sha256: sha256(fs.readFileSync(NATIVE_BIN)), version: 'majordomus fixture' },
    players: PLAYERS, scenarios: holdout.scenarios, code: CODE,
    preregistration: registrationOf({ record: PREREG, sha256: PREREG_SHA, job: JOB, holdout }),
    created: new Date(PLAN_TIME + n * 1000).toISOString(),
  };
  editParams(p);
  p.questions = planQuestions(p.scenarios);
  const calls = plannedCalls({ questions: p.questions, repeats: p.repeats, players: p.players, models: m.models });
  p.plannedCalls = Object.values(calls).reduce((a, b) => a + b, 0);
  p.budget = planBudget({ maxCalls: 4096, maxUsd: 50,
    prices: { [m.models.synthesis]: 0.004, [m.models.judge]: 0.009 }, basis: 'fixture', calls });
  const plan = freezePlan(p);
  const save = jobWriter(dir);
  const planSha = save('plan.json', plan);
  const records = [];
  let failures = 0;
  const runsByPlayer = new Map(PLAYERS.map((x) => [x.name, []]));
  for (let i = 1; i <= plan.repeats; i += 1) {
    const runs = PLAYERS.map((x, slot) => stampRun(syntheticRun(x, i, slot, p.scenarios, plan.bytes, n),
      { methodology: m, planSha, repeat: i, bytes: plan.bytes, holdout }));
    runs.forEach((run, slot) => {
      const file = playerFile(i, PLAYERS[slot].name);
      records.push({ file, sha256: save(file, run) });
      failures += failuresOf(run);
      runsByPlayer.get(PLAYERS[slot].name).push(run);
    });
    savePair(save, i, runs);
  }
  // the runner writes an evaluation for a registered job only
  if (plan.preregistration) {
    const evaluation = evaluate({ plan, planSha, record: PREREG, runsByPlayer, gold: goldOf(holdout.scenarios) });
    editEvaluation(evaluation, runsByPlayer);
    save(EVALUATION_FILE, evaluation);
  }
  const flat = [...runsByPlayer.values()].flat();
  const callCount = flat.reduce((s, run) => s + run.reads.filter((r) => r.synthesis).length
    + run.reads.filter((r) => r.judge).length, 0);
  save('receipt.json', receiptOf({ planSha, records, calls: callCount, failures, budget: ledgerOf(flat, plan) }));
  return { dir, runsByPlayer, plan };
}

function verify(...args) {
  const r = spawnSync(process.execPath, [RUNNER, 'verify', ...args], { encoding: 'utf8' });
  return { code: r.status, out: `${r.stdout}${r.stderr}` };
}

function refused(result, pattern) {
  assert.equal(result.code, 4, `expected a refusal (exit 4), got ${result.code}:\n${result.out}`);
  assert.match(result.out, pattern);
}

test('the pre-registration declares what the holdout and the committed runs measure', () => {
  assert.equal(PREREG.methodology_version, m.version);
  assert.equal(HOLDOUT.sha256, HOLDOUT_COHORT.sha256);
  assert.equal(HOLDOUT.sha256, sha256(fs.readFileSync(path.join(root, HOLDOUT_COHORT.source))));
  assert.deepEqual(kindDistribution(HOLDOUT), HOLDOUT_COHORT.kinds);
  assert.deepEqual(volumeOf(HOLDOUT.scenarios), HOLDOUT_COHORT.volume);
  assert.deepEqual(HOLDOUT.scenarios.map((s) => s.id), HOLDOUT_COHORT.scenarios);
  const domains = {};
  for (const s of HOLDOUT.scenarios) (domains[s.domain] ??= []).push(s.id);
  assert.deepEqual(domains, HOLDOUT_COHORT.domains);
  // six kinds, each question with its question, gold answer, gold source ids and kind
  assert.deepEqual(HOLDOUT.record.kinds, ['fact_change', 'negation', 'second_order_association', 'abstention',
    'temporal_order', 'persistent_context']);
  for (const s of HOLDOUT.record.scenarios) {
    for (const a of s.actions.filter((x) => x.op === 'read')) {
      assert.deepEqual(Object.keys(a).sort(), ['answer', 'kind', 'op', 'question', 'source_ids']);
    }
  }
  assert.deepEqual(privateDataFindings(fs.readFileSync(path.join(root, HOLDOUT_COHORT.source), 'utf8'),
    { home: '/home/nobody-here', user: 'nobody-here' }), []);
  // every cap binds on every holdout scenario's full history; end_to_end binds at 1024, not 2048
  for (const v of Object.values(HOLDOUT_COHORT.volume.per_scenario)) {
    assert.ok(v.bullet_bytes > Math.max(...HOLDOUT_COHORT.budgets_bytes));
  }
  const e2e = PREREG.cohorts.find((c) => c.id === 'end_to_end');
  for (const v of Object.values(e2e.volume.per_scenario)) assert.ok(v.bullet_bytes > 1024 && v.bullet_bytes < 2048);
  assert.deepEqual(e2e.budgets_bytes, [1024]);
  // end_to_end's reads per scenario are those the committed runs recorded
  const reads = {};
  for (const r of reference.reads) reads[r.scenario] = (reads[r.scenario] ?? 0) + 1;
  for (const [id, v] of Object.entries(e2e.volume.per_scenario)) assert.equal(v.reads, reads[id], id);
  assert.equal(e2e.volume.reads, reference.reads.length);
  // the planned calls are derived from the jobs and the cohorts' questions, not typed
  const { rule, ...declared } = PREREG.planned_model_calls;
  assert.ok(rule);
  assert.deepEqual(plannedModelCalls(PREREG, { holdout: HOLDOUT_COHORT.volume.reads, end_to_end: e2e.volume.reads }), declared);
  // the primary job, its players and every candidate plan exist in the methodology
  assert.equal(JOB.op, 'pair');
  assert.equal(JOB.cohort, 'holdout');
  assert.equal(JOB.primary, true);
  assert.deepEqual(JOB.players, PREREG.primary_comparison.players);
  for (const j of registeredJobs(PREREG)) for (const name of j.players) assert.ok(PREREG.players[name], name);
  for (const name of Object.values(PREREG.candidate_plans)) assert.ok(m.adapters[name], name);
  assert.ok(m.adapters['bm25'] && m.adapters['full-history']);
  assert.equal(PREREG.players[EXTERNAL_PLAYER].references, 'opaque');
});

test('the declared end_to_end volume is what the pinned dataset holds', (t) => {
  const dataset = process.env.MEMORY_BENCH_DATASET;
  if (!dataset) {
    t.skip('MEMORY_BENCH_DATASET names no pinned clone; case 4939 sets it when the dataset is reachable');
    return;
  }
  const e2e = PREREG.cohorts.find((c) => c.id === 'end_to_end');
  assert.deepEqual(volumeOf(loadSuite(dataset, 'end_to_end')), e2e.volume);
});

test('verify accepts a registered holdout job and derives its evaluation', () => {
  const { dir, plan } = job();
  const r = verify(dir);
  assert.equal(r.code, 0, r.out);
  const summary = JSON.parse(r.out).jobs[0];
  assert.equal(summary.registered_job, JOB.id);
  const evaluation = JSON.parse(fs.readFileSync(path.join(dir, EVALUATION_FILE), 'utf8'));
  assert.equal(evaluation.preregistration.job, JOB.id);
  assert.equal(evaluation.planned_reads, plan.questions.length * plan.repeats);
  const [native, ncm] = evaluation.players;
  assert.equal(native.primary.planned, 72);
  assert.equal(ncm.error_rate.by_stage.synthesis, 1);
  assert.equal(ncm.primary.value, ncm.primary.exact / 72);
  assert.equal(ncm.retrieval_only.status, 'unsupported');
  assert.equal(native.retrieval_only.status, 'supported');
  assert.equal(native.retrieval_only.excluded_without_gold, 12);
  assert.equal(evaluation.clusters.count, 6);
  assert.equal(evaluation.clusters.few, true);
  assert.match(evaluation.clusters.limitation, /Fewer than 10 scenario clusters/);
  assert.equal(evaluation.paired_difference.df, 5);
  assert.equal(native.cost_usd.licence_fee, 'not_included');
  assert.deepEqual(Object.keys(native.latency_ms), ['write', 'retrieval', 'synthesis', 'grading']);
});

test('a plan that deviates from the pre-registration is refused: budget, repeats, scenarios, metric', () => {
  refused(verify(job({ params: (p) => { p.bytes = 2048; } }).dir),
    /deviates from the pre-registration: budget: .*2048.*registers 1024/);
  refused(verify(job({ params: (p) => { p.repeats = 1; } }).dir),
    /deviates from the pre-registration: repeats: .*runs 1, the pre-registration 2/);
  refused(verify(job({ params: (p) => {
    p.scope = 'household_01';
    p.scenarios = HOLDOUT.scenarios.filter((s) => s.id === 'household_01');
  } }).dir), /deviates from the pre-registration: scenarios: .*1 scenario\(s\).*registers holdout\/ALL, 6/);
  refused(verify(job({ params: (p) => { p.preregistration.primary_metric = 'accuracy'; } }).dir),
    /deviates from the pre-registration: metric: .*scored by accuracy.*exact_of_planned/);
  refused(verify(job({ params: (p) => { p.preregistration.job = 'holdout.equal_synthesis_budget.4096'; } }).dir),
    /job holdout\.equal_synthesis_budget\.4096 is not registered/);
});

test('the runner refuses a registered launch that deviates, before anything is read or written', () => {
  const out = path.join(tmp, 'never-created');
  const args = [RUNNER, 'pair', path.join(tmp, 'absent.json'), path.join(tmp, 'absent-dataset'), 'holdout', out, 'ALL'];
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, MEMORY_BENCH_ALLOW_MODEL_CALLS: '1',
    MEMORY_BENCH_REGISTERED_JOB: JOB.id, MEMORY_BENCH_LIMIT_BYTES: String(JOB.bytes), MEMORY_BENCH_REPEATS: String(JOB.repeats) };
  const run = (extra, a = args) => spawnSync(process.execPath, a, { encoding: 'utf8', env: { ...env, ...extra } });
  for (const [extra, pattern, a] of [
    [{ MEMORY_BENCH_LIMIT_BYTES: '2048' }, /deviates from the pre-registration .*budget: .*2048.*registers 1024/],
    [{ MEMORY_BENCH_REPEATS: '1' }, /deviates from the pre-registration .*repeats: this launch runs 1/],
    [{}, /deviates from the pre-registration .*scenarios: this launch runs holdout\/household_01/,
      [...args.slice(0, -1), 'household_01']],
    [{ MEMORY_BENCH_REGISTERED_JOB: 'holdout.native' }, /job holdout\.native is a native job/],
    [{ MEMORY_BENCH_REGISTERED_JOB: 'holdout.nope' }, /job holdout\.nope is not registered/],
  ]) {
    const r = run(extra, a);
    assert.equal(r.status, 2, r.stderr);
    assert.match(r.stderr, pattern);
  }
  // a conforming registered launch passes every registration check and stops at the launcher
  const ok = run({});
  assert.equal(ok.status, 2);
  assert.match(ok.stderr, /missing provider/);
  assert.equal(fs.existsSync(out), false);
});

test('an altered holdout is refused, in the file, the plan and the kind distribution', () => {
  // a plan registered against another holdout, or another kind distribution
  refused(verify(job({ params: (p) => { p.preregistration.holdout_sha256 = sha256('another holdout'); } }).dir),
    /deviates from the pre-registration: holdout: the plan registered holdout .*, the pre-registration pins b12e0097c8c5/);
  refused(verify(job({ params: (p) => { p.preregistration.kinds = { ...p.preregistration.kinds, abstention: 5, negation: 7 }; } }).dir),
    /deviates from the pre-registration: kind distribution/);
  // a job run on an edited copy of the holdout: its questions are not the frozen ones
  const file = path.join(root, HOLDOUT_COHORT.source);
  const edited = fs.readFileSync(file, 'utf8').replace('Which member of the household does not speak Portuguese?',
    'Which member of the household does not speak Dutch?');
  const other = parseHoldout(Buffer.from(edited), HOLDOUT_COHORT.source);
  refused(verify(job({ holdout: other }).dir),
    /holdout: the plan registered holdout [0-9a-f]+, the pre-registration pins[\s\S]*plan question household_01\/1 is not the holdout's/);
  // the loader refuses the edited file itself, and a re-pinned file whose kinds were changed
  const copy = path.join(tmp, 'checkout');
  fs.mkdirSync(path.join(copy, path.dirname(HOLDOUT_COHORT.source)), { recursive: true });
  fs.writeFileSync(path.join(copy, HOLDOUT_COHORT.source), edited);
  assert.throws(() => loadHoldout(copy, PREREG), /hashes to [0-9a-f]{64}, the pre-registration pins b12e0097c8c5/);
  const rekinded = fs.readFileSync(file, 'utf8').replace('{"op":"read","kind":"negation"', '{"op":"read","kind":"fact_change"');
  fs.writeFileSync(path.join(copy, HOLDOUT_COHORT.source), rekinded);
  const repinned = structuredClone(PREREG);
  repinned.cohorts.find((c) => c.id === 'holdout').sha256 = sha256(rekinded);
  assert.throws(() => loadHoldout(copy, repinned), /kind distribution .*"fact_change":7.*is not the pre-registered/);
  // and a holdout whose gold source is a later write is refused by its shape
  const future = fs.readFileSync(file, 'utf8').replace('"source_ids":["w2","w4","w5"]', '"source_ids":["w2","w4","w20"]');
  assert.throws(() => parseHoldout(Buffer.from(future), 'x.json'), /source w20 is not a write made before the question/);
});

test('a retrieval-only score of 0 for an opaque adapter is refused: it must read unsupported', () => {
  const zero = { status: 'supported', reads: 24, excluded_without_gold: 12, gold_sources: 52, returned_references: 0,
    hits: 0, recall: 0, precision: 0, all_gold_rate: 0 };
  refused(verify(job({ evaluation: (e) => { e.players[1].retrieval_only = zero; } }).dir),
    /retrieval-only: biocortex-ncm reports recall 0, precision 0, all_gold_rate 0, but the player's references are opaque.*it must read unsupported/);
  // the track itself: unsupported without gold or without mappable references, a score otherwise
  const gold = goldOf(HOLDOUT.scenarios);
  const reads = [{ scenario: 'household_01', index: 3, memories: [17, 4] }, { scenario: 'household_01', index: 5, memories: [] }];
  assert.equal(retrievalOnly(reads, gold, { cohortHasGold: true, references: 'opaque' }).status, 'unsupported');
  assert.equal(retrievalOnly(reads, gold, { cohortHasGold: false, references: 'write_seq' }).status, 'unsupported');
  assert.match(retrievalOnly([{ scenario: 'household_01', index: 3, memories: [null] }], gold,
    { cohortHasGold: true, references: 'write_seq' }).reason, /not a write/);
  assert.deepEqual(retrievalOnly(reads, gold, { cohortHasGold: true, references: 'write_seq' }), {
    status: 'supported', reads: 1, excluded_without_gold: 1, gold_sources: 1, returned_references: 2, hits: 1,
    recall: 1, precision: 0.5, all_gold_rate: 1 });
});

test('micro-F1 computed from averaged percentages is refused', () => {
  const { runsByPlayer } = job();
  const runs = runsByPlayer.get(NATIVE);
  const pooled = pooledMicro(runs.flatMap((r) => r.reads)).f1;
  const [[label, averaged]] = averagedF1s(runs);
  assert.equal(label, 'the mean of per-read F1');
  assert.notEqual(averaged, pooled, 'the fixture must make the averaged and the pooled F1 differ');
  refused(verify(job({ evaluation: (e, byPlayer) => {
    e.players[0].micro.f1 = averagedF1s(byPlayer.get(NATIVE))[0][1];
  } }).dir), /micro-F1: majordomus-recall-256 reports [0-9.]+; pooled from the original numerators and denominators it is [0-9.]+ \(it is the mean of per-read F1, averaged percentages\)/);
  refused(verify(job({ evaluation: (e) => { e.players[0].micro.captured += 1; } }).dir),
    /evaluation\.json does not derive from its raw runs and the pre-registration \(first difference at players/);
});

test('an exploratory job claims no registered job and is never the registered evaluation', () => {
  const { dir, plan } = job({ params: (p) => { p.preregistration = null; } });
  assert.equal(fs.existsSync(path.join(dir, EVALUATION_FILE)), false);
  assert.throws(() => evaluate({ plan, planSha: 'x', record: PREREG, runsByPlayer: new Map() }), /exploratory/);
  const r = verify(dir);
  assert.equal(r.code, 0, r.out);
  const out = JSON.parse(r.out);
  assert.equal(out.jobs[0].registered_job, null);
  assert.match(out.notes.join('\n'), /exploratory/);
});
