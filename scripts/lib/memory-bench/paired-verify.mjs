// `verify`: whether a paired job's directory is the evidence it claims to be. Every hash the
// plan and receipt record is computed again (code from the runner's commit, the dataset's
// scenarios, questions and prompts, the price table, the plan, every raw file and the receipt);
// the raw runs are bound to the frozen plan question by question; the derived pair views and
// pages are rendered again from the raw runs and compared byte for byte; the counts and the
// aggregates are recomputed from per-question records, micro-F1 from pooled numerators and
// denominators. A job that claims a registered job of the pre-registration is also bound to
// that job (budget, repeats, scenarios, players, metric), to the frozen holdout it pins and to
// the evaluation derived again from its raw runs (preregistration.mjs, evaluation.mjs). The
// result is one finding per line, or a summary when nothing is wrong.
// Recomputing recorded results is deterministic; calling a model again is not, and verify
// never calls one.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { END_TO_END_DOMAINS, loadSuite } from './dataset.mjs';
import { aggregate, readCounts, strictMatch } from './metrics.mjs';
import { loadPrompts } from './prompts.mjs';
import { RUN_SCHEMA, runIdOf } from './run.mjs';
import { UNKNOWN } from './budget.mjs';
import {
  PLAN_SCHEMA, codeDigest, failuresOf, pairFiles, pairProjection, planQuestions, plannedCalls,
  playerFile, questionOf, serialise, sha256, stableKey,
} from './paired-job.mjs';
import { HOLDOUT_SUITE, goldOf, loadHoldout } from './holdout.mjs';
import { loadPreregistration, planDeviations, preregistrationAt } from './preregistration.mjs';
import { EVALUATION_FILE, evaluate, evaluationFindings } from './evaluation.mjs';

const ROOT = fileURLToPath(new URL('../../../', import.meta.url));
const RUNS = '.ai/repo/benchmarks/memory/runs';
const EPSILON = 1e-9;
const short = (sha) => String(sha ?? '').slice(0, 12);
const keyOf = (q) => `${q.scenario}/${q.index}`;

// Account names that identify no person: a projection may say "root cause" or "runner".
const GENERIC_ACCOUNTS = new Set(['root', 'runner', 'user', 'ubuntu', 'admin', 'ci', 'build', 'node']);
const escapeRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

// What in a text would tell a reader whose machine produced it: a home directory, a Windows
// profile, this machine's temporary directories, the home directory or the account name.
// Returns the kinds found, never the matched text.
export function privateDataFindings(text, { home = os.homedir(), user = os.userInfo().username } = {}) {
  const rules = [
    ['a home directory path', /(?:^|[^A-Za-z0-9_.~-])\/(?:Users|home)\/[^\s/'"<>&]+/],
    ['a Windows profile path', /[A-Za-z]:\\Users\\/i],
    ['a temporary directory of this machine', /\/(?:private\/)?var\/folders\/|\/private\/tmp\//],
  ];
  if (home && home.length > 1) rules.push(['the home directory', new RegExp(escapeRe(home))]);
  if (user && user.length >= 3 && !GENERIC_ACCOUNTS.has(user.toLowerCase())) {
    rules.push(['the account name', new RegExp(`(?:^|[^A-Za-z0-9_])${escapeRe(user)}(?:$|[^A-Za-z0-9_])`, 'i')]);
  }
  return rules.filter(([, re]) => re.test(text)).map(([what]) => what);
}

function git(cwd, ...args) {
  return execFileSync('git', ['-C', cwd, ...args], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
}

// The canonical inventory of the plan's dataset commit: recomputed from a clean clone at that
// commit when one is given, otherwise read from the committed runs that recorded it.
function inventory(plan, ctx) {
  if (plan.suite === HOLDOUT_SUITE) return holdoutInventory(plan, ctx);
  const needed = plan.scope === 'ALL'
    ? (plan.suite === 'end_to_end' ? END_TO_END_DOMAINS : plan.scenarios.map((s) => s.id))
    : [plan.scope];
  if (ctx.dataset) {
    let head = null;
    let dirty = null;
    try {
      head = git(ctx.dataset, 'rev-parse', 'HEAD');
      dirty = git(ctx.dataset, 'status', '--porcelain');
    } catch {
      return { error: 'dataset: the given directory is not a git clone' };
    }
    if (head !== plan.dataset || dirty) {
      return { error: `dataset: the given clone is not clean at the plan's commit ${short(plan.dataset)}` };
    }
    const all = loadSuite(ctx.dataset, plan.suite);
    const readme = fs.readFileSync(path.join(ctx.dataset, 'end_to_end', 'README.md'), 'utf8');
    return finish('recomputed from the dataset clone', loadPrompts(readme).sha256, all,
      planQuestions(all), plan.scope === 'ALL' ? all.map((s) => s.id) : needed);
  }
  const dir = path.join(ctx.root, RUNS, plan.suite);
  const files = fs.existsSync(dir) ? fs.readdirSync(dir).filter((f) => f.endsWith('.json')).sort().reverse() : [];
  const scenarios = [];
  const questions = [];
  let prompts = null;
  for (const file of files) {
    if (needed.every((id) => scenarios.some((s) => s.id === id))) break;
    const run = JSON.parse(fs.readFileSync(path.join(dir, file), 'utf8'));
    if (run.fake || run.suite !== plan.suite || run.dataset?.commit !== plan.dataset) continue;
    prompts ??= run.prompts;
    for (const s of run.scenarios) {
      if (scenarios.some((x) => x.id === s.id)) continue;
      scenarios.push(s);
      questions.push(...run.reads.filter((r) => r.scenario === s.id).map(questionOf));
    }
  }
  const absent = needed.filter((id) => !scenarios.some((s) => s.id === id));
  if (absent.length) {
    return { error: `dataset: no committed run records ${absent.join(', ')} at ${short(plan.dataset)}; `
      + 'pass --dataset DIR to recompute the inventory from a clone' };
  }
  return finish(`compared with the committed runs that recorded ${short(plan.dataset)}`, prompts,
    scenarios, questions, needed);
}

// The holdout's inventory comes from the frozen file the pre-registration pins; its prompts
// are the xmemory Appendix A and B, from the clone when one is given, else from the committed
// runs that recorded the plan's dataset commit.
function holdoutInventory(plan, ctx) {
  if (ctx.holdoutError) return { error: ctx.holdoutError };
  const h = ctx.holdout;
  const ids = h.scenarios.map((s) => s.id);
  let prompts = null;
  if (ctx.dataset) {
    try {
      if (git(ctx.dataset, 'rev-parse', 'HEAD') !== plan.dataset || git(ctx.dataset, 'status', '--porcelain')) {
        return { error: `dataset: the given clone is not clean at the plan's commit ${short(plan.dataset)}` };
      }
    } catch {
      return { error: 'dataset: the given directory is not a git clone' };
    }
    prompts = loadPrompts(fs.readFileSync(path.join(ctx.dataset, 'end_to_end', 'README.md'), 'utf8')).sha256;
  } else {
    for (const suite of ['end_to_end', 'splitwise']) {
      const dir = path.join(ctx.root, RUNS, suite);
      const files = fs.existsSync(dir) ? fs.readdirSync(dir).filter((f) => f.endsWith('.json')).sort().reverse() : [];
      for (const file of files) {
        const run = JSON.parse(fs.readFileSync(path.join(dir, file), 'utf8'));
        if (!run.fake && run.dataset?.commit === plan.dataset) {
          prompts = run.prompts;
          break;
        }
      }
      if (prompts) break;
    }
    if (!prompts) return { error: `dataset: no committed run records the prompts of ${short(plan.dataset)}; pass --dataset DIR` };
  }
  return { ...finish(`questions from the frozen holdout ${short(h.sha256)}`, prompts, h.scenarios,
    planQuestions(h.scenarios), plan.scope === 'ALL' ? ids : [plan.scope]), of: 'the holdout' };
}

function finish(source, prompts, scenarios, questions, wanted) {
  return {
    source,
    prompts,
    wanted,
    scenarios: new Map(scenarios.map((s) => [s.id, s.sha256])),
    questions: questions.filter((q) => wanted.includes(q.scenario)),
  };
}

function checkCode(plan, ctx, say) {
  if (plan.dirty) {
    say(`code: the plan was frozen from a checkout with local changes, so its code cannot be recomputed from runner ${short(plan.runner)}`);
    return;
  }
  let again;
  try {
    again = codeDigest(ctx.root, plan.runner);
  } catch {
    say(`code: runner commit ${short(plan.runner)} is not in this repository; its code cannot be recomputed`);
    return;
  }
  if (again.sha256 !== plan.code?.sha256) {
    const files = new Set([...Object.keys(again.files), ...Object.keys(plan.code?.files ?? {})]);
    const differ = [...files].filter((f) => again.files[f] !== plan.code?.files?.[f]);
    say(`code: the plan's code digest is not what runner ${short(plan.runner)} holds (${differ.slice(0, 4).join(', ') || 'digest'})`);
  }
}

function checkMethodology(plan, ctx, say) {
  const m = ctx.methodology;
  if (plan.methodology !== m.version) {
    say(`methodology: the plan is v${plan.methodology}, this checkout's methodology is v${m.version}; versions are never pooled`);
    return;
  }
  if (plan.dataset !== m.dataset.commit) say(`dataset: the plan pins ${short(plan.dataset)}, methodology v${m.version} pins ${short(m.dataset.commit)}`);
  if (stableKey(plan.models) !== stableKey(m.models)) say(`models: the plan's models are not methodology v${m.version}'s`);
}

// A registered job is bound to the record it registered under, wherever that record still is
// (this checkout, else the runner's commit), and to the job it names; a holdout job replays the
// frozen holdout the record pins. Returns the record, or null for an exploratory job or for a
// record that cannot be found.
function checkRegistration(plan, ctx, say, notes) {
  const reg = plan.preregistration ?? null;
  let found = null;
  if (!reg) {
    notes.push('exploratory: the plan claims no registered job of the pre-registration, so its result is never the registered evaluation');
  } else {
    found = preregistrationAt(ctx.root, plan.runner, reg.sha256);
    if (!found) {
      say(`pre-registration: neither this checkout nor runner ${short(plan.runner)} holds the record ${short(reg.sha256)} the plan registered under`);
    } else {
      if (found.edited) {
        say(`pre-registration v${found.record.version} was edited after this job registered under it; a registered version never changes, a change is a new version`);
      }
      for (const d of planDeviations(plan, found)) say(`deviates from the pre-registration: ${d}`);
      notes.push(`registered job ${reg.job} of pre-registration v${reg.version}, read from ${found.where}`);
    }
  }
  if (plan.suite === HOLDOUT_SUITE) {
    try {
      ctx.holdout = loadHoldout(ctx.root, found?.record ?? loadPreregistration(ctx.root).record);
    } catch (e) {
      ctx.holdoutError = e.message;
    }
  }
  return found;
}

// The evaluation a registered job wrote, against the one derived again from its raw runs.
function checkEvaluation(bytes, { plan, planSha, registered, runsByPlayer, ctx }, say) {
  let reported;
  try {
    reported = JSON.parse(bytes);
  } catch {
    say(`${EVALUATION_FILE} is not JSON`);
    return;
  }
  let derived;
  try {
    derived = evaluate({ plan, planSha, record: registered.record, runsByPlayer,
      gold: ctx.holdout ? goldOf(ctx.holdout.scenarios) : new Map() });
  } catch (e) {
    say(`${EVALUATION_FILE} cannot be derived again: ${e.message}`);
    return;
  }
  const found = evaluationFindings(reported, derived, runsByPlayer);
  for (const f of found) say(f);
  if (!found.length && bytes.toString('utf8') !== serialise(derived)) say(`${EVALUATION_FILE} is not the bytes its derivation writes`);
}

function checkInventory(plan, ctx, say, notes) {
  const inv = inventory(plan, ctx);
  if (inv.error) {
    say(inv.error);
    return;
  }
  const of = inv.of ?? 'the dataset';
  notes.push(`dataset ${short(plan.dataset)}: scenarios, questions and prompts ${inv.source}`);
  if (stableKey(plan.prompts) !== stableKey(inv.prompts)) say(`plan prompts differ from the dataset's at ${short(plan.dataset)}`);
  const ids = plan.scenarios.map((s) => s.id);
  if (stableKey(ids) !== stableKey(inv.wanted)) say(`plan scenarios ${ids.join(', ')} are not the scope ${plan.scope} of ${plan.suite}`);
  for (const s of plan.scenarios) {
    if (inv.scenarios.has(s.id) && inv.scenarios.get(s.id) !== s.sha256) say(`scenario ${s.id}: the plan's sha256 is not ${of}'s`);
  }
  const planned = new Map(plan.questions.map((q) => [keyOf(q), q]));
  const expected = new Set();
  for (const q of inv.questions) {
    expected.add(keyOf(q));
    const p = planned.get(keyOf(q));
    if (!p) say(`plan omits question ${keyOf(q)}`);
    else if (stableKey(p) !== stableKey(q)) say(`plan question ${keyOf(q)} is not ${of}'s`);
  }
  for (const k of planned.keys()) if (!expected.has(k)) say(`plan adds question ${k}, which ${of} does not hold`);
}

function checkPlanBudget(plan, say) {
  const b = plan.budget;
  if (b.max_transport_calls !== plan.max_transport_calls) say('budget: the plan records two different call caps');
  if (b.prices_sha256 !== sha256(stableKey(b.price_usd_per_call))) say('budget: the price table does not hash to its prices_sha256');
  if (b.max_usd !== null && !(typeof b.max_usd === 'number' && b.max_usd > 0)) say(`budget: invalid dollar cap ${b.max_usd}`);
  const calls = plannedCalls(plan);
  const total = Object.values(calls).reduce((a, n) => a + n, 0);
  if (plan.planned_model_calls !== total) say(`budget: the plan says ${plan.planned_model_calls} model calls, its inventory needs ${total}`);
  if (total > b.max_transport_calls) say(`budget: the plan needs ${total} calls, over its cap of ${b.max_transport_calls}`);
  let estimate = 0;
  for (const [model, n] of Object.entries(calls)) {
    const price = b.price_usd_per_call?.[model] ?? UNKNOWN;
    if (price === 0) say(`budget: ${model} is priced at 0; a price nobody recorded is unknown, never 0`);
    if (b.max_usd !== null && price === UNKNOWN) say(`budget: ${model} has an unknown price under a dollar cap`);
    estimate = price === UNKNOWN || estimate === UNKNOWN ? UNKNOWN : estimate + n * price;
  }
  if (stableKey(estimate) !== stableKey(b.estimated_upper_usd)) say('budget: the estimate is not what the price table and the inventory give');
}

function checkBinaries(plan, ctx, say, notes) {
  const fileSha = (file) => sha256(fs.readFileSync(fs.realpathSync(file)));
  if (plan.op === 'pair') {
    if (!ctx.native) notes.push(`native executable not given (--native PATH): its recorded sha256 ${short(plan.native?.sha256)} was not recomputed`);
    else if (fileSha(ctx.native) !== plan.native?.sha256) say('native: the given executable is not the one the plan recorded');
  }
  if (!ctx.config) {
    notes.push(`launcher configuration not given (--config FILE): config ${short(plan.config_sha256)} and launcher ${short(plan.external_launcher_sha256)} were not recomputed`);
    return;
  }
  const bytes = fs.readFileSync(ctx.config);
  if (sha256(bytes) !== plan.config_sha256) say('config: the given configuration is not the one the plan recorded');
  let command = null;
  try {
    command = JSON.parse(bytes).command;
  } catch {
    // reported by the digest above
  }
  if (!command || !fs.existsSync(command) || fileSha(command) !== plan.external_launcher_sha256) {
    say('config: its launcher is not the one the plan recorded');
  }
}

// One raw run against the slot the plan gives it.
function checkRun(run, slot, plan, planSha, say, holdoutSha) {
  const f = slot.file;
  if (plan.suite === HOLDOUT_SUITE && run.dataset?.holdout?.sha256 !== holdoutSha) {
    say(`${f} replayed holdout ${short(run.dataset?.holdout?.sha256)}, the plan's is ${short(holdoutSha)}`);
  }
  if (run.schema !== RUN_SCHEMA) say(`${f} is not a ${RUN_SCHEMA} record`);
  if (run.fake !== false || run.llm?.transport === 'fake') say(`fake run ${f} (${run.adapter?.name}): a run made without a model is never evidence`);
  if (run.adapter?.name !== slot.player.name || run.adapter?.kind !== slot.player.kind) {
    say(`swapped players: ${f} holds a run of ${run.adapter?.name} (${run.adapter?.kind}), the plan puts ${slot.player.name} (${slot.player.kind}) there`);
  }
  const c = run.comparison ?? {};
  if (c.plan_sha256 !== planSha) say(`${f} is bound to another plan`);
  if (c.repeat !== slot.repeat) say(`${f} says repeat ${c.repeat}, its place says repeat ${slot.repeat}`);
  if (c.publishable !== false) say(`${f} is not marked publishable false`);
  const units = Object.keys(c).filter((k) => k.startsWith('context_') && k !== 'context_bytes');
  if (units.length || c.context_bytes !== plan.bytes) {
    say(`mixed units: ${f} measures its context as ${['context_bytes', ...units].map((k) => `${k}=${c[k]}`).join(', ')}, the plan in ${plan.unit} = ${plan.bytes}`);
  }
  if (run.methodology_version !== plan.methodology) say(`mixed methodology: ${f} is v${run.methodology_version}, the plan v${plan.methodology}`);
  if (run.dataset?.commit !== plan.dataset) say(`mixed dataset: ${f} replayed ${short(run.dataset?.commit)}, the plan pins ${short(plan.dataset)}`);
  if (run.suite !== plan.suite) say(`mixed suite: ${f} is ${run.suite}, the plan ${plan.suite}`);
  if (stableKey(run.prompts) !== stableKey(plan.prompts)) say(`swapped prompt: ${f} used prompts other than the plan's`);
  if (run.llm?.synthesis_model !== plan.models.synthesis || run.llm?.judge_model !== plan.models.judge) say(`${f} used models other than the plan's`);
  const scen = (list) => stableKey((list ?? []).map((s) => [s.id, s.sha256]));
  if (scen(run.scenarios) !== scen(plan.scenarios)) say(`${f} replayed scenarios other than the plan's`);
  if (typeof run.started_at !== 'string' || !Array.isArray(run.reads)
    || run.run_id !== runIdOf(run.suite, run.adapter?.name, run.started_at, run.reads.length)) {
    say(`run id ${run.run_id} does not derive from its record in ${f}`);
  }
  if (!(Date.parse(run.started_at) >= Date.parse(plan.created))) say(`${f} started before the plan was frozen`);
  if (!(Date.parse(run.finished_at) >= Date.parse(run.started_at))) say(`${f} finished before it started`);
  const planned = new Map(plan.questions.map((q) => [keyOf(q), q]));
  const seen = new Set();
  for (const r of run.reads ?? []) {
    const id = keyOf(r);
    if (seen.has(id)) {
      say(`duplicate read ${id} in ${f}`);
      continue;
    }
    seen.add(id);
    const q = planned.get(id);
    if (!q) {
      say(`unplanned read ${id} in ${f}`);
      continue;
    }
    if (sha256(r.query ?? '') !== q.query_sha256) say(`different question ${id} in ${f}`);
    if (sha256(r.label ?? '') !== q.label_sha256) say(`different reference ${id} in ${f}`);
    if (r.after_write !== q.after_write) {
      say(`future-data leak: ${id} was answered after ${r.after_write} writes, the chronology puts it after ${q.after_write} in ${f}`);
    }
    const late = (r.memories ?? []).filter((s) => s !== null && !(Number.isInteger(s) && s <= q.after_write));
    if (late.length) {
      say(`future-data leak: ${id} recalled write ${late.join(', ')}, recorded after its question (after write ${q.after_write}) in ${f}`);
    }
    if (!r.error) {
      if (!r.counts || typeof r.prediction !== 'string' || !r.judge?.verdict) say(`unscored read ${id} in ${f}: no error and no score`);
      else {
        if (stableKey(readCounts(r.judge.verdict)) !== stableKey(r.counts)) say(`counts of ${id} do not derive from its verdict in ${f}`);
        if (r.strict !== strictMatch(r.label, r.prediction)) say(`strict match of ${id} does not derive from its answer in ${f}`);
      }
    }
    if (plan.rule && !String(r.error ?? '').startsWith('retrieval:')) {
      const cap = r.trace?.cap;
      if (!cap) say(`${id} in ${f} carries no shared cap`);
      else if (cap.rule !== plan.rule || cap.bytes !== plan.bytes || Object.keys(cap).some((k) => /token/.test(k))
        || !(cap.used <= cap.bytes)) {
        say(`mixed units: ${id} in ${f} was capped by ${cap.rule} at ${cap.bytes ?? cap.tokens}, the plan caps by ${plan.rule} at ${plan.bytes} ${plan.unit}`);
      }
    }
  }
  for (const id of planned.keys()) if (!seen.has(id)) say(`removed: planned question ${id} has no result in ${f}`);
}

function checkSpend(receipt, plan, runs, say) {
  const l = receipt.budget;
  if (!l) {
    say('receipt records no budget ledger');
    return;
  }
  const b = plan.budget;
  if (l.max_transport_calls !== b.max_transport_calls || l.max_usd !== b.max_usd) say("budget: the receipt's caps are not the plan's");
  if (!(l.attempts <= b.max_transport_calls)) say(`budget: ${l.attempts} attempts passed the cap of ${b.max_transport_calls}`);
  if (b.max_usd !== null && !(typeof l.charged_usd === 'number' && l.charged_usd <= b.max_usd + EPSILON)) {
    say(`budget: $${l.charged_usd} charged passed the dollar cap of $${b.max_usd}`);
  }
  let calls = 0;
  let attempts = 0;
  let usd = 0;
  for (const run of runs) {
    for (const r of run.reads) {
      for (const step of [r.synthesis, r.judge]) {
        if (!step) continue;
        calls += 1;
        attempts += step.attempts ?? 1;
        if (typeof step.usage?.cost_usd === 'number') usd += step.usage.cost_usd;
      }
    }
  }
  if (!(attempts <= l.attempts)) say(`budget: the raw runs record ${attempts} attempts, the ledger ${l.attempts}`);
  if (!(calls <= receipt.calls)) say(`receipt says ${receipt.calls} calls, the raw runs record ${calls}`);
  if (!(usd <= l.reported_usd + EPSILON)) say(`budget: the raw runs report $${usd}, the ledger $${l.reported_usd}`);
}

// Micro precision, recall and F1 from the pooled counts of every planned read of one player.
function playerSummary(player, runs, plan) {
  const reads = runs.flatMap((r) => r.reads);
  const a = aggregate(reads);
  const pooled = { predicted_facts: 0, correct_predicted: 0, label_facts: 0, captured: 0 };
  for (const r of reads) {
    if (!r.counts) continue;
    pooled.predicted_facts += r.counts.prediction_facts;
    pooled.correct_predicted += r.counts.prediction_facts - r.counts.false_positives;
    pooled.label_facts += r.counts.label_facts;
    pooled.captured += r.counts.label_facts - r.counts.false_negatives;
  }
  const planned = plan.questions.length * plan.repeats;
  return {
    name: player.name,
    kind: player.kind,
    planned,
    answered: reads.length,
    exact: a.correct,
    errors: a.errors,
    exact_of_planned: planned === 0 ? 0 : a.correct / planned,
    micro: { precision: a.micro.precision, recall: a.micro.recall, f1: a.micro.f1, ...pooled },
  };
}

function verifyJob(dir, shared) {
  const ctx = { ...shared, holdout: null, holdoutError: null };
  const findings = [];
  const notes = [];
  const say = (s) => findings.push(s);
  const job = { dir, findings, notes, runIds: [], plan: null, planSha: null, summary: null };
  const read = (name) => {
    try {
      return fs.readFileSync(path.join(dir, name));
    } catch {
      return null;
    }
  };
  const planBytes = read('plan.json');
  if (!planBytes) {
    say('incomplete: no plan.json');
    return job;
  }
  let plan;
  try {
    plan = JSON.parse(planBytes);
  } catch {
    say('plan.json is not JSON');
    return job;
  }
  if (plan.schema !== PLAN_SCHEMA || !['pair', 'run'].includes(plan.op)) {
    say(`plan.json is not a ${PLAN_SCHEMA} plan of pair or run`);
    return job;
  }
  for (const key of ['players', 'scenarios', 'questions', 'code', 'budget', 'unit']) {
    if (!(key in plan)) say(`plan records no ${key}: it predates verify and cannot be verified`);
  }
  if (findings.length) return job;
  job.plan = plan;
  const planSha = sha256(planBytes);
  job.planSha = planSha;
  checkCode(plan, ctx, say);
  checkMethodology(plan, ctx, say);
  const registered = checkRegistration(plan, ctx, say, notes);
  checkInventory(plan, ctx, say, notes);
  checkPlanBudget(plan, say);
  checkBinaries(plan, ctx, say, notes);

  const slots = [];
  for (let repeat = 1; repeat <= plan.repeats; repeat += 1) {
    for (const player of plan.players) slots.push({ file: playerFile(repeat, player.name), repeat, player });
  }
  const derived = plan.op === 'pair' ? slots.filter((s) => s.player === plan.players[0]).flatMap((s) => pairFiles(s.repeat)) : [];
  if (plan.preregistration) derived.push(EVALUATION_FILE);
  const present = new Set(fs.readdirSync(dir));
  const known = new Set(['plan.json', 'receipt.json', ...slots.map((s) => s.file), ...derived]);
  for (const f of [...present].sort()) if (!known.has(f)) say(`unexpected file ${f}`);
  for (const player of plan.players) {
    const missing = slots.filter((s) => s.player === player && !present.has(s.file));
    if (missing.length === plan.repeats) say(`missing provider ${player.name}: no raw run in any repeat`);
    else for (const s of missing) say(`missing repeat ${s.repeat} of ${player.name}`);
  }
  for (const f of derived) if (!present.has(f)) say(`incomplete: no ${f}`);

  const receiptBytes = read('receipt.json');
  let receipt = null;
  if (!receiptBytes) say('incomplete: no receipt.json (the job did not finish)');
  else {
    try {
      receipt = JSON.parse(receiptBytes);
    } catch {
      say('receipt.json is not JSON');
    }
  }
  if (receipt) {
    const digest = sha256(receiptBytes);
    if (ctx.expectReceipt && digest !== ctx.expectReceipt) say(`receipt digest ${digest} is not the expected ${ctx.expectReceipt}`);
    if (receipt.plan_sha256 !== planSha) say('receipt is bound to another plan: its plan_sha256 is not the sha256 of plan.json');
    if (receipt.public_ranking !== false) say('receipt does not say public_ranking false');
    const recorded = new Map((receipt.records ?? []).map((r) => [r.file, r.sha256]));
    for (const s of slots) {
      if (!present.has(s.file)) continue;
      if (!recorded.has(s.file)) say(`receipt omits ${s.file}`);
      else if (recorded.get(s.file) !== sha256(read(s.file))) say(`${s.file}: sha256 differs from the receipt`);
    }
    for (const f of recorded.keys()) if (!slots.some((s) => s.file === f)) say(`receipt records ${f}, which the plan does not`);
  }

  const runs = new Map();
  for (const s of slots) {
    if (!present.has(s.file)) continue;
    let run;
    try {
      run = JSON.parse(read(s.file));
    } catch {
      say(`${s.file} is not JSON`);
      continue;
    }
    runs.set(s.file, run);
    checkRun(run, s, plan, planSha, say, plan.preregistration?.holdout_sha256 ?? ctx.holdout?.sha256);
  }
  const ids = new Map();
  for (const [file, run] of runs) {
    if (ids.has(run.run_id)) say(`duplicate run id ${run.run_id} in ${ids.get(run.run_id)} and ${file}`);
    else ids.set(run.run_id, file);
  }
  job.runIds = [...ids.keys()];

  if (plan.op === 'pair') {
    for (let repeat = 1; repeat <= plan.repeats; repeat += 1) {
      const pairRuns = plan.players.map((p) => runs.get(playerFile(repeat, p.name)));
      if (pairRuns.some((r) => !r)) continue;
      let projection;
      try {
        projection = pairProjection(pairRuns);
      } catch (e) {
        say(`repeat ${repeat} cannot be paired: ${e.message}`);
        continue;
      }
      const [jsonFile, htmlFile] = pairFiles(repeat);
      if (present.has(jsonFile) && read(jsonFile).toString('utf8') !== serialise(projection.view)) say(`${jsonFile} does not derive from its raw runs`);
      if (present.has(htmlFile) && read(htmlFile).toString('utf8') !== projection.page) say(`${htmlFile} does not derive from its raw runs`);
    }
  }
  if (registered && present.has(EVALUATION_FILE) && slots.every((s) => runs.has(s.file))) {
    const runsByPlayer = new Map(plan.players.map((p) => [p.name,
      slots.filter((s) => s.player === p).map((s) => runs.get(s.file))]));
    checkEvaluation(read(EVALUATION_FILE), { plan, planSha, registered, runsByPlayer, ctx }, say);
  }
  for (const f of [...derived, 'receipt.json']) {
    if (!present.has(f)) continue;
    for (const what of privateDataFindings(read(f).toString('utf8'), ctx)) say(`${f} holds private data (${what})`);
  }
  if (receipt) {
    const failures = [...runs.values()].reduce((n, run) => n + failuresOf(run), 0);
    if (receipt.failures !== failures) say(`receipt says ${receipt.failures} failures, the raw runs hold ${failures}`);
    checkSpend(receipt, plan, [...runs.values()], say);
  }
  job.summary = {
    dir,
    receipt_sha256: receiptBytes ? sha256(receiptBytes) : null,
    plan_sha256: planSha,
    op: plan.op,
    suite: plan.suite,
    scope: plan.scope,
    repeats: plan.repeats,
    unit: plan.unit,
    bytes: plan.bytes,
    methodology: plan.methodology,
    registered_job: plan.preregistration?.job ?? null,
    planned_questions: plan.questions.length,
    players: plan.players.map((p) => playerSummary(p,
      slots.filter((s) => s.player === p && runs.has(s.file)).map((s) => runs.get(s.file)), plan)),
  };
  return job;
}

// Verifies each job directory, then what binds them together: no run id or plan appears in two
// jobs, and jobs given together share one methodology, dataset, suite and context unit.
export function verifyJobs(dirs, options = {}) {
  const root = options.root ?? ROOT;
  const ctx = {
    root,
    methodology: JSON.parse(fs.readFileSync(path.join(root, '.ai/repo/benchmarks/memory/methodology.json'), 'utf8')),
    home: os.homedir(),
    user: os.userInfo().username,
    ...options,
  };
  const jobs = dirs.map((dir) => verifyJob(dir, ctx));
  const findings = jobs.flatMap((j) => j.findings.map((f) => `${j.dir}: ${f}`));
  const owner = new Map();
  for (const j of jobs) {
    for (const id of j.runIds) {
      if (owner.has(id) && owner.get(id) !== j.dir) findings.push(`reused run id ${id} in ${owner.get(id)} and ${j.dir}`);
      else owner.set(id, j.dir);
    }
  }
  const planned = jobs.filter((j) => j.plan);
  const plans = new Map();
  for (const j of planned) {
    if (plans.has(j.planSha)) findings.push(`duplicated job: ${plans.get(j.planSha)} and ${j.dir} hold the same plan`);
    else plans.set(j.planSha, j.dir);
  }
  const across = (label, pick) => {
    const values = [...new Set(planned.map((j) => JSON.stringify(pick(j.plan))))];
    if (values.length > 1) findings.push(`mixed ${label} across the jobs: ${values.join(', ')}`);
  };
  across('methodology versions', (p) => p.methodology);
  across('datasets', (p) => p.dataset);
  across('suites', (p) => p.suite);
  across('units', (p) => [p.unit, p.rule, p.bytes]);
  across('pre-registration versions', (p) => (p.preregistration ? p.preregistration.version : 'exploratory'));
  return {
    findings,
    notes: [...new Set(jobs.flatMap((j) => j.notes))],
    jobs: jobs.map((j) => j.summary),
  };
}
