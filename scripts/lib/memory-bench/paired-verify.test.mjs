// Negative contract tests for the paired job (docs/MEMORY-PAIRED-REPLAY.md): `verify` refuses
// every way the evidence can be forged or broken, the budget refuses a launch nobody authorised
// or paid for, and nothing private reaches a projection. Synthetic jobs only: built from a
// committed run's records, written to a temporary directory, never registered as benchmark runs;
// no network, no model, no key.
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { html } from '../../memory-pair.mjs';
import { aggregate } from './metrics.mjs';
import { runIdOf } from './run.mjs';
import { planBudget, pricesFromRuns, UNKNOWN } from './budget.mjs';
import {
  CAP_RULE, EXTERNAL_PLAYER, codeDigest, failuresOf, freezePlan, jobWriter, playerFile,
  plannedCalls, questionOf, receiptOf, savePair, sha256, stampRun,
} from './paired-job.mjs';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const RUNNER = path.join(root, 'scripts/memory-external-run.mjs');
const RUNS = path.join(root, '.ai/repo/benchmarks/memory/runs');
const m = JSON.parse(fs.readFileSync(path.join(root, '.ai/repo/benchmarks/memory/methodology.json'), 'utf8'));
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'paired-verify-test-'));
test.after(() => fs.rmSync(tmp, { recursive: true, force: true }));

// The newest committed native run of the current methodology at the pinned dataset: real
// scenario hashes, prompts, questions, answers and judge verdicts for one scenario.
const reference = (() => {
  const dir = path.join(RUNS, 'end_to_end');
  for (const file of fs.readdirSync(dir).sort().reverse()) {
    const run = JSON.parse(fs.readFileSync(path.join(dir, file), 'utf8'));
    if (run.methodology_version === m.version && run.dataset?.commit === m.dataset.commit
      && run.adapter.name === 'majordomus-recall-512' && !run.fake) return run;
  }
  throw Error('no committed majordomus-recall-512 run of the current methodology');
})();
const SCENARIO = 'corporate';
const PLAYERS = [{ name: 'majordomus-recall-512', kind: reference.adapter.kind },
  { name: EXTERNAL_PLAYER, kind: 'external-mcp' }];
const PLAN_TIME = Date.parse('2026-12-05T10:00:00.000Z');
// the runner's commit and the code digest the verifier recomputes from its objects
const HEAD = execFileSync('git', ['-C', root, 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
const CODE = codeDigest(root, 'HEAD');
// stand-ins for the binaries and the launcher configuration a plan pins
const NATIVE = path.join(tmp, 'native-majordomus');
const LAUNCHER = path.join(tmp, 'vendor-launcher');
const CONFIG = path.join(tmp, 'launcher.json');
fs.writeFileSync(NATIVE, '#!/bin/sh\necho majordomus fixture\n', { mode: 0o755 });
fs.writeFileSync(LAUNCHER, '#!/bin/sh\n', { mode: 0o755 });
fs.writeFileSync(CONFIG, JSON.stringify({ command: LAUNCHER, args: ['{dir}'] }));

function syntheticRun(player, repeat, slot) {
  const external = player.kind === 'external-mcp';
  const startedAt = new Date(PLAN_TIME + (jobs * 10 + repeat * 2 + slot) * 60000).toISOString();
  const reads = structuredClone(reference.reads.filter((r) => r.scenario === SCENARIO)).map((r) => ({
    ...r,
    memories: external ? r.memories.map(() => null) : r.memories,
    trace: { native: external ? { format: 'opaque-mcp-text-blocks' } : r.trace,
      cap: { rule: CAP_RULE, bytes: 2048, used: 64, returned: r.memories.length,
        kept: r.memories.length, context_sha256: sha256(`${player.name}${r.index}`) } },
  }));
  return {
    schema: 'memory-bench-run/v1',
    run_id: runIdOf('end_to_end', player.name, startedAt, reads.length),
    started_at: startedAt,
    finished_at: new Date(Date.parse(startedAt) + 30000).toISOString(),
    suite: 'end_to_end',
    scenarios: reference.scenarios.filter((s) => s.id === SCENARIO),
    adapter: { name: player.name, kind: player.kind, description: 'synthetic fixture' },
    llm: { transport: 'claude-cli', synthesis_model: m.models.synthesis, judge_model: m.models.judge },
    prompts: reference.prompts,
    fake: false,
    writes: structuredClone(reference.writes.filter((w) => w.scenario === SCENARIO)),
    reads,
  };
}

// A run's id derived again after an edit, as somebody covering their tracks would.
const rederive = (run) => {
  run.run_id = runIdOf(run.suite, run.adapter.name, run.started_at, run.reads.length);
};

// What the runner's budget would have recorded for these runs.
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
// A job written the way the runner writes one, with optional edits of the plan before it is
// frozen and of the runs before they are saved.
function job({ repeats = 1, plan: editPlan = () => {}, runs: editRuns = () => {} } = {}) {
  const dir = path.join(tmp, `job-${++jobs}`);
  fs.mkdirSync(dir);
  const reads = reference.reads.filter((r) => r.scenario === SCENARIO);
  const questions = reads.map(questionOf);
  const draft = { questions, repeats, players: PLAYERS, models: m.models };
  const plan = freezePlan({
    op: 'pair', suite: 'end_to_end', scope: SCENARIO, repeats, bytes: 2048,
    nativeAdapter: PLAYERS[0].name, plannedCalls: questions.length * 2 * repeats * 2,
    budget: planBudget({ maxCalls: 512, maxUsd: 25,
      prices: { [m.models.synthesis]: 0.04, [m.models.judge]: 0.09 }, basis: 'fixture',
      calls: plannedCalls(draft) }),
    methodology: m, prompts: reference.prompts,
    runner: HEAD,
    dirty: false, external: { name: 'fixture-server', version: '0' },
    launcherSha: sha256(fs.readFileSync(LAUNCHER)), configSha: sha256(fs.readFileSync(CONFIG)),
    native: { sha256: sha256(fs.readFileSync(NATIVE)), version: 'majordomus fixture' },
    players: PLAYERS, scenarios: reference.scenarios.filter((s) => s.id === SCENARIO),
    questions, code: CODE, created: new Date(PLAN_TIME + jobs * 1000).toISOString(),
  });
  editPlan(plan);
  const save = jobWriter(dir);
  const planSha = save('plan.json', plan);
  const all = [];
  for (let i = 1; i <= repeats; i += 1) {
    all.push(PLAYERS.map((p, slot) => stampRun(syntheticRun(p, i, slot),
      { methodology: m, planSha, repeat: i, bytes: plan.bytes })));
  }
  editRuns(all, plan);
  const records = [];
  let failures = 0;
  all.forEach((runs, i) => {
    for (const [slot, run] of runs.entries()) {
      if (!run) continue;
      const file = playerFile(i + 1, PLAYERS[slot].name);
      records.push({ file, sha256: save(file, run) });
      failures += failuresOf(run);
    }
    try {
      savePair(save, i + 1, runs);
    } catch {
      // the runner would have stopped here; the verifier must notice the hole
    }
  });
  const flat = all.flat().filter(Boolean);
  const calls = flat.reduce((n, run) => n + run.reads.filter((r) => r.synthesis).length
    + run.reads.filter((r) => r.judge).length, 0);
  save('receipt.json', receiptOf({ planSha, records, calls, failures, budget: ledgerOf(flat, plan) }));
  return dir;
}

function verify(...args) {
  const r = spawnSync(process.execPath, [RUNNER, 'verify', ...args], { encoding: 'utf8' });
  return { code: r.status, out: `${r.stdout}${r.stderr}` };
}

function refused(result, pattern) {
  assert.equal(result.code, 4, `expected a refusal (exit 4), got ${result.code}:\n${result.out}`);
  assert.match(result.out, pattern);
}

function rewrite(dir, file, edit) {
  const p = path.join(dir, file);
  const bytes = edit(fs.readFileSync(p, 'utf8'));
  fs.writeFileSync(p, bytes);
  return sha256(bytes);
}

// Updates the receipt so that only the check under test can catch the edit.
function reseal(dir, file, sha) {
  rewrite(dir, 'receipt.json', (s) => {
    const receipt = JSON.parse(s);
    receipt.records.find((r) => r.file === file).sha256 = sha;
    return `${JSON.stringify(receipt, null, 2)}\n`;
  });
}

const both = (runs, edit) => runs[0].forEach(edit);

test('verify accepts an untouched job and pools micro-F1 from counts, not percentages', () => {
  const dir = job();
  const r = verify(dir);
  assert.equal(r.code, 0, r.out);
  const report = JSON.parse(r.out);
  const receipt = fs.readFileSync(path.join(dir, 'receipt.json'));
  assert.equal(report.jobs[0].receipt_sha256, sha256(receipt));
  const reads = reference.reads.filter((x) => x.scenario === SCENARIO);
  const pooled = aggregate(reads);
  const native = report.jobs[0].players[0];
  assert.equal(native.planned, reads.length);
  assert.equal(native.exact, pooled.correct);
  assert.equal(native.micro.f1, pooled.micro.f1);
  if (pooled.macro_f1 !== pooled.micro.f1) assert.notEqual(native.micro.f1, pooled.macro_f1);
  assert.equal(verify(dir, '--expect-receipt', sha256(receipt)).code, 0);
});

test('verify recomputes the binaries and the launcher configuration when they are given', () => {
  const dir = job();
  const r = verify(dir, '--native', NATIVE, '--config', CONFIG);
  assert.equal(r.code, 0, r.out);
  assert.doesNotMatch(JSON.parse(r.out).notes.join('\n'), /not given/);
  refused(verify(dir, '--native', LAUNCHER), /native: the given executable is not the one the plan recorded/);
  const other = path.join(tmp, 'other-launcher.json');
  fs.writeFileSync(other, JSON.stringify({ command: NATIVE, args: ['{dir}'] }));
  refused(verify(dir, '--config', other), /config: the given configuration is not the one the plan recorded[\s\S]*config: its launcher is not/);
  refused(verify(dir, '--dataset', tmp), /dataset: the given directory is not a git clone/);
});

test('verify recomputes the inventory from a clean clone of the pinned dataset', (t) => {
  const dataset = process.env.MEMORY_BENCH_DATASET;
  if (!dataset) {
    t.skip('MEMORY_BENCH_DATASET names no pinned clone; case 4939 sets it when the dataset is reachable');
    return;
  }
  const full = verify(job(), '--dataset', dataset);
  assert.equal(full.code, 0, full.out);
  assert.match(JSON.parse(full.out).notes.join('\n'), /recomputed from the dataset clone/);
});

test('a fake run is refused', () => {
  refused(verify(job({ runs: (runs) => { runs[0][1].fake = true; runs[0][1].llm.transport = 'fake'; } })),
    /fake run.*biocortex-ncm/);
});

test('a missing provider is refused, in the job and in the launcher configuration', async () => {
  refused(verify(job({ runs: (runs) => { runs[0][1] = null; } })), /missing provider biocortex-ncm/);
  const { providerConfig } = await import('./external-mcp.mjs');
  const launcher = path.join(tmp, 'launcher.sh');
  fs.writeFileSync(launcher, '#!/bin/sh\n', { mode: 0o755 });
  const good = { command: launcher, command_sha256: sha256(fs.readFileSync(launcher)), args: ['--profile', '{dir}'],
    isolated_profile_verified: true, expected: { name: 'x', version: '1' },
    mapping: { writeTool: 'w', writeField: 'f', readTool: 'r', readField: 'q' } };
  assert.equal(providerConfig(Buffer.from(JSON.stringify(good))).bin, fs.realpathSync(launcher));
  for (const bad of [{ command: undefined }, { command: path.join(tmp, 'absent') }, { mapping: undefined },
    { mapping: { writeTool: 'w' } }, { expected: undefined }, { expected: { name: 'x' } }]) {
    assert.throws(() => providerConfig(Buffer.from(JSON.stringify({ ...good, ...bad }))), /missing provider/);
  }
});

test('mixed units, datasets or methodology versions are refused', () => {
  refused(verify(job({ runs: (runs) => both(runs, (run) => {
    run.comparison.context_tokens = 512;
    run.reads[0].trace.cap = { ...run.reads[0].trace.cap, rule: 'tokens-prefix/v1', tokens: 512 };
  }) })), /mixed units/);
  refused(verify(job({ runs: (runs) => both(runs, (run) => { run.dataset.commit = 'f'.repeat(40); }) })),
    /mixed dataset/);
  refused(verify(job({ runs: (runs) => both(runs, (run) => { run.methodology_version = 2; }) })),
    /mixed methodology/);
  refused(verify(job(), job({ plan: (plan) => { plan.methodology = 2; } })),
    /mixed methodology versions across the jobs/);
});

test('different questions or references are refused', () => {
  refused(verify(job({ runs: (runs) => both(runs, (run) => { run.reads[2].query = 'Another question?'; }) })),
    /different question corporate\/3/);
  refused(verify(job({ runs: (runs) => both(runs, (run) => { run.reads[2].label = 'Another answer'; }) })),
    /different reference corporate\/3/);
  refused(verify(job({ plan: (plan) => { plan.questions.pop(); } })), /plan omits question corporate\/26/);
});

test('a swapped prompt is refused', () => {
  refused(verify(job({ runs: (runs) => both(runs, (run) => { run.prompts = { ...run.prompts, judge: sha256('x') }; }) })),
    /swapped prompt/);
  refused(verify(job({ plan: (plan) => { plan.prompts = { ...plan.prompts, synthesis_system: sha256('x') }; } })),
    /plan prompts differ from the dataset/);
});

test('incomplete counts are refused', () => {
  const unfinished = job();
  fs.rmSync(path.join(unfinished, 'receipt.json'));
  refused(verify(unfinished), /incomplete: no receipt\.json/);
  refused(verify(job({ repeats: 2, runs: (runs) => { runs[1][1] = null; } })), /missing repeat 2 of biocortex-ncm/);
  refused(verify(job({ runs: (runs) => { const read = runs[0][0].reads[1]; read.counts = { ...read.counts, exact: !read.counts.exact }; } })),
    /counts of corporate\/2 do not derive from its verdict/);
  refused(verify(job({ runs: (runs) => { delete runs[0][1].reads[3].counts; } })), /unscored read corporate\/4/);
});

test('future-data leakage is refused', () => {
  refused(verify(job({ runs: (runs) => { const read = runs[0][0].reads[1]; read.memories = [...read.memories, read.after_write + 3]; } })),
    /future-data leak: corporate\/2 .*write 5/);
  refused(verify(job({ runs: (runs) => both(runs, (run) => { run.reads[1].after_write += 1; }) })),
    /future-data leak: corporate\/2 was answered after 3 writes/);
  refused(verify(job({ runs: (runs) => { const run = runs[0][1]; run.started_at = new Date(PLAN_TIME - 60000).toISOString(); rederive(run); } })),
    /started before the plan was frozen/);
});

test('a removed failure is refused', () => {
  refused(verify(job({ runs: (runs) => {
    const failed = runs[0][1].reads[4];
    failed.error = 'synthesis: timed out';
    delete failed.counts;
    both(runs, (run) => { run.reads.splice(4, 1); rederive(run); });
  } })), /planned question corporate\/5 has no result/);
});

test('an altered raw file or receipt is refused', () => {
  const raw = job();
  rewrite(raw, playerFile(1, EXTERNAL_PLAYER), (s) => s.replace('"prediction": "', '"prediction": "edited '));
  refused(verify(raw), /1-biocortex-ncm\.json: sha256 differs from the receipt/);
  const count = job();
  rewrite(count, 'receipt.json', (s) => s.replace(/"failures": \d+/, '"failures": 7'));
  refused(verify(count), /receipt says 7 failures, the raw runs hold 0/);
  const digest = job();
  refused(verify(digest, '--expect-receipt', sha256('another')), /receipt digest .* is not the expected/);
  const view = job();
  rewrite(view, 'pair-1.json', (s) => s.replace(/"total": \d+/, '"total": 99'));
  refused(verify(view), /pair-1\.json does not derive from its raw runs/);
});

test('swapped players are refused', () => {
  const dir = job();
  const [a, b] = PLAYERS.map((p) => playerFile(1, p.name));
  const [ba, bb] = [a, b].map((f) => fs.readFileSync(path.join(dir, f), 'utf8'));
  reseal(dir, a, rewrite(dir, a, () => bb));
  reseal(dir, b, rewrite(dir, b, () => ba));
  refused(verify(dir), /swapped players: 1-majordomus-recall-512\.json holds a run of biocortex-ncm/);
});

test('reused or duplicated run ids are refused', () => {
  const first = job();
  const second = job();
  const file = playerFile(1, PLAYERS[0].name);
  const copied = fs.readFileSync(path.join(first, file), 'utf8');
  reseal(second, file, rewrite(second, file, () => copied));
  refused(verify(first, second), /reused run id .* in .*job-\d+ and .*job-\d+/);
  refused(verify(job({ runs: (runs) => { runs[0][1].run_id = runs[0][0].run_id; } })),
    /duplicate run id|run id .* does not derive/);
});

test('an answer is escaped in the local HTML, and an injected page is refused', () => {
  const payload = '<script>alert(1)</script>"\'><img src=x onerror=alert(2)>';
  const dir = job({ runs: (runs) => both(runs, (run) => {
    run.reads[0].prediction = payload;
    run.reads[0].query = payload;
    run.reads[0].label = payload;
  }) });
  const page = fs.readFileSync(path.join(dir, 'pair-1.html'), 'utf8');
  assert.doesNotMatch(page, /<script|<img|onerror=alert\(2\)>/);
  assert.match(page, /&lt;script&gt;alert\(1\)&lt;\/script&gt;&quot;&#39;&gt;&lt;img/);
  const view = { runs: [{ adapter: payload, id: payload }, { adapter: 'b', id: 'b' }], total: 1, exact: [0, 0],
    errors: [1, 0], comparison: { context_bytes: payload },
    rows: [{ scenario: payload, index: 1, question: payload, reference: payload,
      sides: [{ error: payload, answer: null }, { answer: payload, exact: false }] }] };
  assert.doesNotMatch(html(view), /<script|<img/);
  const clean = job();
  rewrite(clean, 'pair-1.html', (s) => s.replace('</main>', '<script>fetch("//x")</script></main>'));
  refused(verify(clean), /pair-1\.html does not derive from its raw runs/);
});

test('private data in a publishable projection is refused', async () => {
  refused(verify(job({ runs: (runs) => both(runs, (run) => {
    // a home directory written out of pieces, so the repository's own machine-path gate
    // (scripts/ci/no-machine-paths) does not mistake the fixture for a leak of its author's
    run.reads[0].prediction = `It is in ${['', 'Users', 'alice', 'private', 'notes.txt'].join('/')}`;
  }) })), /pair-1\.json holds private data \(a home directory path\)/);
  const { privateDataFindings } = await import('./paired-verify.mjs');
  const opts = { home: '/home/someone', user: 'someone' };
  assert.deepEqual(privateDataFindings('Software Engineer, ~/notes and /tmp/x', opts), []);
  for (const leak of ['/home/someone/x', 'C:\\Users\\bob\\x', '/var/folders/ab/T/memory-ncm-1', 'asked someone today']) {
    assert.ok(privateDataFindings(leak, opts).length, leak);
  }
});

test('an unauthorized launch is refused before anything is read or written', () => {
  const out = path.join(tmp, 'never-created');
  const args = [RUNNER, 'pair', path.join(tmp, 'absent.json'), path.join(tmp, 'absent-dataset'), 'end_to_end', out, SCENARIO];
  const env = { PATH: process.env.PATH, HOME: process.env.HOME };
  let r = spawnSync(process.execPath, args, { encoding: 'utf8', env });
  assert.equal(r.status, 2, r.stderr);
  assert.match(r.stderr, /MEMORY_BENCH_ALLOW_MODEL_CALLS=1/);
  for (const [name, value] of [['MEMORY_BENCH_MAX_USD', 'abc'], ['MEMORY_BENCH_MAX_USD', '0'], ['MEMORY_BENCH_MAX_CALLS', '0']]) {
    r = spawnSync(process.execPath, args, { encoding: 'utf8', env: { ...env, MEMORY_BENCH_ALLOW_MODEL_CALLS: '1', [name]: value } });
    assert.equal(r.status, 2, r.stderr);
    assert.match(r.stderr, new RegExp(`invalid ${name}`));
  }
  assert.equal(fs.existsSync(out), false);
});

test('retries, dollars and unknown prices count against the budget before each call', async () => {
  const { authorize, callBudget } = await import('./budget.mjs');
  const { claudeTransport } = await import('./llm.mjs');
  const prices = { s: 0.5, j: UNKNOWN };
  assert.throws(() => authorize({ calls: { s: 100, j: 100 }, maxCalls: 128, maxUsd: null, prices }), /plan needs 200/);
  assert.throws(() => authorize({ calls: { s: 1, j: 1 }, maxCalls: 128, maxUsd: 5, prices }), /unknown price for j/);
  assert.equal(authorize({ calls: { s: 1, j: 1 }, maxCalls: 128, maxUsd: null, prices }).estimated_upper_usd, UNKNOWN);
  assert.equal(authorize({ calls: { s: 2 }, maxCalls: 128, maxUsd: 5, prices }).estimated_upper_usd, 1);
  // a stand-in for the claude CLI that fails until its third attempt and counts every start
  const counter = path.join(tmp, 'starts');
  const bin = path.join(tmp, 'fake-claude.mjs');
  fs.writeFileSync(bin, [
    `#!${process.execPath}`,
    "import fs from 'node:fs';",
    `const counter = ${JSON.stringify(counter)};`,
    "const n = (fs.existsSync(counter) ? Number(fs.readFileSync(counter, 'utf8')) : 0) + 1;",
    'fs.writeFileSync(counter, String(n));',
    'process.stdin.resume();',
    "process.stdin.on('end', () => {",
    '  if (n % 3) process.exit(1);',
    "  const cost = process.env.NO_COST ? {} : { total_cost_usd: 0.2 };",
    "  process.stdout.write(JSON.stringify({ result: 'ok', usage: { input_tokens: 1, output_tokens: 1 }, ...cost }));",
    '});',
    '',
  ].join('\n'), { mode: 0o755 });
  const starts = () => Number(fs.readFileSync(counter, 'utf8'));
  // retries count: three attempts for one call, and a cap of two stops the third before it starts
  let budget = callBudget({ maxCalls: 2, maxUsd: null, prices });
  fs.writeFileSync(counter, '0');
  await assert.rejects(claudeTransport({ bin, budget, retryDelayMs: 0 }).call({ model: 's', message: 'q' }), /call cap/);
  assert.equal(starts(), 2);
  budget = callBudget({ maxCalls: 9, maxUsd: null, prices });
  fs.writeFileSync(counter, '0');
  const reply = await claudeTransport({ bin, budget, retryDelayMs: 0 }).call({ model: 's', message: 'q' });
  assert.equal(reply.attempts, 3);
  assert.equal(budget.ledger().attempts, 3);
  // dollars: two failed attempts are charged at the table price, the third at its reported cost
  assert.equal(budget.ledger().charged_usd, 0.5 * 2 + 0.2);
  budget = callBudget({ maxCalls: 9, maxUsd: 1, prices });
  fs.writeFileSync(counter, '0');
  await assert.rejects(claudeTransport({ bin, budget, retryDelayMs: 0 }).call({ model: 's', message: 'q' }), /dollar cap/);
  assert.equal(starts(), 2);
  // an unknown price never starts a call under a dollar cap
  fs.writeFileSync(counter, '0');
  await assert.rejects(claudeTransport({ bin, budget: callBudget({ maxCalls: 9, maxUsd: 100, prices }), retryDelayMs: 0 })
    .call({ model: 'j', message: 'q' }), /unknown price for j/);
  assert.equal(starts(), 0);
  // a cost the CLI does not report is recorded as unknown, never as 0
  budget = callBudget({ maxCalls: 9, maxUsd: null, prices });
  fs.writeFileSync(counter, '2');
  process.env.NO_COST = '1';
  try {
    await claudeTransport({ bin, budget, retryDelayMs: 0 }).call({ model: 'j', message: 'q' });
  } finally {
    delete process.env.NO_COST;
  }
  assert.equal(budget.ledger().charged_usd, UNKNOWN);
  assert.equal(budget.ledger().unknown_cost_attempts, 1);
});

test('the frozen plan records both caps and a price table derived from recorded runs', () => {
  const runs = path.join(tmp, 'price-runs', 'end_to_end');
  fs.mkdirSync(runs, { recursive: true });
  const usage = (cost, model) => ({ usage: { cost_usd: cost, models: [model] } });
  const record = (version, reads) => ({ methodology_version: version, fake: false, writes: [], reads });
  fs.writeFileSync(path.join(runs, 'a.json'), JSON.stringify(record(3, [{ synthesis: usage(0.01, 's'), judge: usage(0, 'z') },
    { synthesis: usage(0.03, 's'), judge: usage(0, 'z') }])));
  fs.writeFileSync(path.join(runs, 'b.json'), JSON.stringify(record(2, [{ synthesis: usage(9, 's') }])));
  const { prices, basis } = pricesFromRuns(path.dirname(runs), 3, ['s', 'z', 'never']);
  assert.deepEqual(prices, { s: 0.03, z: UNKNOWN, never: UNKNOWN });
  assert.match(basis, /1 committed run/);
  const budget = planBudget({ maxCalls: 104, maxUsd: 2, prices, basis, calls: { s: 52, z: 52 } });
  assert.equal(budget.max_transport_calls, 104);
  assert.equal(budget.max_usd, 2);
  assert.equal(budget.estimated_upper_usd, UNKNOWN);
  assert.equal(budget.price_usd_per_call.z, UNKNOWN);
  assert.match(budget.prices_sha256, /^[0-9a-f]{64}$/);
  const plan = freezePlan({ op: 'pair', suite: 'end_to_end', scope: SCENARIO, repeats: 1, bytes: 2048,
    nativeAdapter: PLAYERS[0].name, plannedCalls: 104, budget, methodology: m, prompts: {}, runner: 'r', dirty: false,
    external: null, launcherSha: null, configSha: null, native: null, players: PLAYERS, scenarios: [],
    questions: [], code: null, created: 'now' });
  assert.equal(plan.max_transport_calls, 104);
  assert.equal(plan.budget.max_usd, 2);
  assert.ok(Object.keys(plan).indexOf('budget') < Object.keys(plan).indexOf('created'));
});
