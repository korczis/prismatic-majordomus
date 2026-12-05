// The pre-registered evaluation of the paired memory benchmark
// (.ai/repo/benchmarks/memory/preregistration.json): what will be run and how it will be
// scored, declared before any registered job runs. This module reads the record, derives the
// registered jobs from it, writes the block a registered plan freezes, and lists every way a
// plan deviates from its job (budget, repeats, scenarios, players, metric, holdout). The runner
// refuses a deviating launch before anything runs; verify refuses a deviating job.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { CAP_RULE, CAP_UNIT, EXTERNAL_PLAYER, sha256, stableKey } from './paired-job.mjs';
import { HOLDOUT_SUITE, holdoutCohort, kindDistribution } from './holdout.mjs';

export const PREREG_FILE = '.ai/repo/benchmarks/memory/preregistration.json';
export const PREREG_SCHEMA = 'memory-pair-preregistration/v1';
export const EQUAL_TRACK = 'equal_synthesis_budget';
export const NATIVE_TRACK = 'native';

const short = (sha) => String(sha ?? '').slice(0, 12);
const REQUIRED = ['version', 'versions', 'methodology_version', 'unit', 'cohorts', 'repeats', 'candidate_plans',
  'tracks', 'players', 'metrics', 'uncertainty', 'primary_comparison', 'decision_rule'];

// The record's bytes -> { record, sha256 }, or an error naming what is missing.
export function parsePreregistration(bytes) {
  let record;
  try {
    record = JSON.parse(bytes);
  } catch (e) {
    throw new Error(`pre-registration: not JSON (${e.message})`);
  }
  if (record?.schema !== PREREG_SCHEMA) throw new Error(`pre-registration: schema is not ${PREREG_SCHEMA}`);
  const missing = REQUIRED.filter((k) => !(k in record));
  if (missing.length) throw new Error(`pre-registration: no ${missing.join(', ')}`);
  if (!record.versions[String(record.version)]) throw new Error(`pre-registration: version ${record.version} is not declared in versions`);
  if (record.unit.context !== CAP_UNIT || record.unit.rule !== CAP_RULE) {
    throw new Error(`pre-registration: unit ${record.unit.context}/${record.unit.rule} is not the cap's ${CAP_UNIT}/${CAP_RULE}`);
  }
  return { record, sha256: sha256(bytes) };
}

export function loadPreregistration(root) {
  return parsePreregistration(fs.readFileSync(path.join(root, PREREG_FILE)));
}

// The record a plan registered under, wherever it still is: this checkout's when it hashes to
// the plan's sha256, else the runner commit's. `edited` says this checkout holds the same
// version with other bytes, which a registered version never allows.
export function preregistrationAt(root, runner, wanted) {
  let here = null;
  try {
    here = loadPreregistration(root);
  } catch {
    // reported below as not found when the runner's copy does not match either
  }
  if (here?.sha256 === wanted) return { ...here, where: 'this checkout', edited: false };
  let then = null;
  try {
    then = parsePreregistration(execFileSync('git', ['-C', root, 'show', `${runner}:${PREREG_FILE}`],
      { stdio: ['ignore', 'pipe', 'ignore'], maxBuffer: 16 * 1024 * 1024 }));
  } catch {
    return null;
  }
  if (then.sha256 !== wanted) return null;
  return { ...then, where: `runner ${short(runner)}`, edited: here?.record.version === then.record.version };
}

function job(fields) {
  return { scope: 'ALL', primary: false, ...fields };
}

// Every registered job, derived from the record: per cohort and budget one pair job of the
// equal-budget track and one job per equal-track baseline, and one native-track job per cohort.
export function registeredJobs(record) {
  const jobs = [];
  for (const cohort of record.cohorts) {
    const base = { cohort: cohort.id, suite: cohort.suite, repeats: record.repeats, scenarios: cohort.scenarios };
    for (const bytes of cohort.budgets_bytes) {
      const id = `${cohort.id}.${EQUAL_TRACK}.${bytes}`;
      jobs.push(job({ ...base, id, track: EQUAL_TRACK, op: 'pair', bytes,
        players: [record.candidate_plans[String(bytes)], EXTERNAL_PLAYER] }));
      for (const baseline of record.tracks[EQUAL_TRACK].baselines) {
        jobs.push(job({ ...base, id: `${id}.${baseline}`, track: EQUAL_TRACK, op: 'baseline', bytes, players: [baseline] }));
      }
    }
    jobs.push(job({ ...base, id: `${cohort.id}.${NATIVE_TRACK}`, track: NATIVE_TRACK, op: 'native',
      bytes: record.tracks[NATIVE_TRACK].measure_bytes, players: record.tracks[NATIVE_TRACK].players }));
  }
  for (const j of jobs) j.primary = j.id === record.primary_comparison.job;
  return jobs;
}

export function registeredJob(record, id) {
  return registeredJobs(record).find((j) => j.id === id) ?? null;
}

// The model calls each cohort's registered jobs plan, from the number of questions of each
// cohort: a synthesis and a judge call per read, player and repeat.
export function plannedModelCalls(record, questionsByCohort) {
  const calls = { total: 0 };
  for (const j of registeredJobs(record)) {
    const n = questionsByCohort[j.cohort] * j.repeats * j.players.length * 2;
    calls[j.cohort] = (calls[j.cohort] ?? 0) + n;
    calls.total += n;
  }
  return calls;
}

// The block a registered plan freezes: which record, which job, which metric, which holdout.
export function registrationOf({ record, sha256: recordSha, job: j, holdout = null }) {
  return {
    version: record.version,
    sha256: recordSha,
    job: j.id,
    cohort: j.cohort,
    track: j.track,
    primary_metric: record.metrics.primary.id,
    holdout_sha256: j.suite === HOLDOUT_SUITE ? holdout?.sha256 ?? null : null,
    kinds: j.suite === HOLDOUT_SUITE && holdout ? kindDistribution(holdout) : null,
  };
}

// A launch (or a frozen plan, `who`) against its registered job: one line per deviation.
export function launchDeviations(j, { op, suite, scope, bytes, repeats }, who = 'this launch') {
  const out = [];
  if (j.op !== op) out.push(`job ${j.id} is a ${j.op} job; ${who} is ${op}`);
  if (j.suite !== suite || j.scope !== scope) out.push(`scenarios: ${who} runs ${suite}/${scope}, job ${j.id} registers ${j.suite}/${j.scope}`);
  if (j.bytes !== bytes) out.push(`budget: ${who} caps context at ${bytes} ${CAP_UNIT}, job ${j.id} registers ${j.bytes}`);
  if (j.repeats !== repeats) out.push(`repeats: ${who} runs ${repeats}, the pre-registration ${j.repeats}`);
  return out;
}

// Every way a frozen plan deviates from the job it says it is: one line per deviation.
export function planDeviations(plan, { record, sha256: recordSha }) {
  const reg = plan.preregistration;
  const out = [];
  if (reg.version !== record.version) return [`the plan names pre-registration v${reg.version}, the record is v${record.version}`];
  if (reg.sha256 !== recordSha) out.push(`the plan names pre-registration ${short(reg.sha256)}, the record hashes to ${short(recordSha)}`);
  const j = registeredJob(record, reg.job);
  if (!j) return [...out, `job ${reg.job} is not registered`];
  if (reg.cohort !== j.cohort || reg.track !== j.track) out.push(`job ${j.id} is cohort ${j.cohort}, track ${j.track}; the plan says ${reg.cohort}, ${reg.track}`);
  out.push(...launchDeviations(j, plan, 'the plan').filter((d) => !d.startsWith('scenarios:')));
  const names = (plan.players ?? []).map((p) => p.name);
  if (stableKey(names) !== stableKey(j.players)) out.push(`players: the plan's ${names.join(', ')}, job ${j.id} registers ${j.players.join(', ')}`);
  if (j.op === 'pair' && plan.native_candidate_adapter !== j.players[0]) {
    out.push(`candidate plan: the plan selects with ${plan.native_candidate_adapter}, job ${j.id} with ${j.players[0]}`);
  }
  if (plan.unit !== CAP_UNIT || plan.rule !== CAP_RULE) out.push(`unit: the plan caps by ${plan.rule} in ${plan.unit}, the pre-registration by ${CAP_RULE} in ${CAP_UNIT}`);
  const ids = (plan.scenarios ?? []).map((s) => s.id);
  if (plan.suite !== j.suite || plan.scope !== j.scope || stableKey(ids) !== stableKey(j.scenarios)) {
    out.push(`scenarios: the plan runs ${plan.suite}/${plan.scope}, ${ids.length} scenario(s) (${ids.join(', ')}); `
      + `job ${j.id} registers ${j.suite}/${j.scope}, ${j.scenarios.length} (${j.scenarios.join(', ')})`);
  }
  if (reg.primary_metric !== record.metrics.primary.id) {
    out.push(`metric: the plan is scored by ${reg.primary_metric}, the pre-registered primary metric is ${record.metrics.primary.id}`);
  }
  if (plan.methodology !== record.methodology_version) out.push(`methodology: the plan is v${plan.methodology}, the pre-registration v${record.methodology_version}`);
  if (j.suite === HOLDOUT_SUITE) {
    const cohort = holdoutCohort(record);
    if (reg.holdout_sha256 !== cohort.sha256) out.push(`holdout: the plan registered holdout ${short(reg.holdout_sha256)}, the pre-registration pins ${short(cohort.sha256)}`);
    if (stableKey(reg.kinds) !== stableKey(cohort.kinds)) {
      out.push(`kind distribution: the plan's ${JSON.stringify(reg.kinds)} is not the pre-registered ${JSON.stringify(cohort.kinds)}`);
    }
  }
  return out;
}
