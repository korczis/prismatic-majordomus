// The evaluation of one registered paired job, computed from its raw runs exactly as the
// pre-registration (.ai/repo/benchmarks/memory/preregistration.json) declares it: exact answers
// over every planned read with coverage, errors and the evaluated subset beside them; micro-F1
// pooled from the original numerators and denominators; p50 and p95 latency apart for write,
// retrieval, synthesis and grading; tokens; cost per correct answer, unknown when unknown; the
// retrieval-only track, unsupported where no gold or no mappable reference exists; and a
// scenario-clustered interval. The runner writes it as evaluation.json; verify derives it again
// and names what a reported evaluation got wrong.

import { aggregate, f1, latencySummary } from './metrics.mjs';
import { stableKey } from './paired-job.mjs';

export const EVALUATION_SCHEMA = 'memory-pair-evaluation/v1';
export const EVALUATION_FILE = 'evaluation.json';
export const UNSUPPORTED = 'unsupported';
const UNKNOWN = 'unknown';
const NOT_APPLICABLE = 'not_applicable';
const EPSILON = 1e-12;

// Two-sided 95 percent Student t quantiles, 1 to 30 degrees of freedom.
const T95 = [12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.16,
  2.145, 2.131, 2.12, 2.11, 2.101, 2.093, 2.086, 2.08, 2.074, 2.069, 2.064, 2.06, 2.056, 2.052, 2.048,
  2.045, 2.042];

export function t95(df) {
  if (!Number.isInteger(df) || df < 1) return null;
  return df <= T95.length ? T95[df - 1] : 1.96;
}

// A ratio estimator over clusters [{ y, n }] with its CR1 cluster-robust interval, clipped to
// [low, high]: the declared uncertainty of the pre-registration.
export function clusterInterval(clusters, [floor, ceiling]) {
  const G = clusters.length;
  const N = clusters.reduce((s, c) => s + c.n, 0);
  if (N === 0) return { estimate: null, se: null, df: null, t: null, low: null, high: null, clusters: G };
  const estimate = clusters.reduce((s, c) => s + c.y, 0) / N;
  if (G < 2) return { estimate, se: null, df: null, t: null, low: null, high: null, clusters: G };
  const ss = clusters.reduce((s, c) => s + (c.y - estimate * c.n) ** 2, 0);
  const se = Math.sqrt((G / (G - 1)) * ss) / N;
  const t = t95(G - 1);
  return { estimate, se, df: G - 1, t, low: Math.max(floor, estimate - t * se),
    high: Math.min(ceiling, estimate + t * se), clusters: G };
}

// The retrieval-only track of one player: where the cohort has gold source ids and the player
// declares references that map to writes, how many gold sources its returned references hold;
// anywhere else `unsupported` with the reason, never a score of 0.
export function retrievalOnly(reads, gold, { cohortHasGold, references }) {
  if (!cohortHasGold) return { status: UNSUPPORTED, reason: 'the cohort has no gold source ids' };
  if (references !== 'write_seq') {
    return { status: UNSUPPORTED, reason: `the player's references are ${references}: they name no write, so a score would be invented` };
  }
  const bad = reads.find((r) => (r.memories ?? []).some((m) => !Number.isInteger(m)));
  if (bad) return { status: UNSUPPORTED, reason: `read ${bad.scenario}/${bad.index} returned a reference that is not a write` };
  let considered = 0;
  let excluded = 0;
  let goldSources = 0;
  let returned = 0;
  let hits = 0;
  let full = 0;
  for (const r of reads) {
    const g = gold.get(`${r.scenario}/${r.index}`);
    if (!g || g.seqs.length === 0) {
      excluded += 1;
      continue;
    }
    const got = new Set(r.memories ?? []);
    const h = g.seqs.filter((s) => got.has(s)).length;
    considered += 1;
    goldSources += g.seqs.length;
    returned += got.size;
    hits += h;
    if (h === g.seqs.length) full += 1;
  }
  return {
    status: 'supported',
    reads: considered,
    excluded_without_gold: excluded,
    gold_sources: goldSources,
    returned_references: returned,
    hits,
    recall: goldSources === 0 ? null : hits / goldSources,
    precision: returned === 0 ? 0 : hits / returned,
    all_gold_rate: considered === 0 ? null : full / considered,
  };
}

// Pooled micro precision, recall and F1 with the numerators and denominators they come from.
export function pooledMicro(reads) {
  const n = { predicted_facts: 0, correct_predicted: 0, label_facts: 0, captured: 0 };
  for (const r of reads) {
    if (!r.counts) continue;
    n.predicted_facts += r.counts.prediction_facts;
    n.correct_predicted += r.counts.prediction_facts - r.counts.false_positives;
    n.label_facts += r.counts.label_facts;
    n.captured += r.counts.label_facts - r.counts.false_negatives;
  }
  return { ...n, ...microOf(n) };
}

function microOf(n) {
  const precision = n.predicted_facts === 0 ? 0 : n.correct_predicted / n.predicted_facts;
  const recall = n.label_facts === 0 ? 1 : n.captured / n.label_facts;
  return { precision, recall, f1: f1(precision, recall) };
}

// The F1 values somebody gets by averaging percentages instead of pooling counts: the mean of
// per-read F1, the F1 of mean per-read precision and recall, and the mean of per-run micro-F1.
export function averagedF1s(runs) {
  const scored = runs.flatMap((r) => r.reads).filter((r) => r.counts);
  if (!scored.length) return [];
  const mean = (xs) => xs.reduce((a, b) => a + b, 0) / xs.length;
  return [
    ['the mean of per-read F1', mean(scored.map((r) => r.counts.f1))],
    ['the F1 of mean per-read precision and recall', f1(mean(scored.map((r) => r.counts.precision)), mean(scored.map((r) => r.counts.recall)))],
    ['the mean of per-repeat micro-F1', mean(runs.map((r) => pooledMicro(r.reads).f1))],
  ];
}

// The sum of one usage field over model calls, or unknown when any call did not report it.
function total(usages, pick) {
  let sum = 0;
  for (const u of usages) {
    const v = pick(u);
    if (typeof v !== 'number' || !Number.isFinite(v)) return UNKNOWN;
    sum += v;
  }
  return sum;
}

// A recorded cost of 0 is what the CLI writes when it reports none: unknown, never free.
const costOf = (usages) => total(usages, (u) => (u?.cost_usd > 0 ? u.cost_usd : null));

function stage(error) {
  const m = /^(retrieval|synthesis|judge):/.exec(String(error ?? ''));
  return m ? m[1] : 'other';
}

function playerEvaluation(player, runs, ctx) {
  const reads = runs.flatMap((r) => r.reads);
  const writes = runs.flatMap((r) => r.writes ?? []);
  const planned = ctx.plan.questions.length * ctx.plan.repeats;
  const a = aggregate(reads);
  const byStage = { retrieval: 0, synthesis: 0, judge: 0, other: 0 };
  for (const r of reads) if (r.error) byStage[stage(r.error)] += 1;
  const byKind = {};
  for (const r of reads) {
    for (const k of r.categories ?? []) {
      byKind[k] ??= { exact: 0, of: 0 };
      byKind[k].of += 1;
      if (!r.error && r.counts?.exact) byKind[k].exact += 1;
    }
  }
  const byScenario = {};
  for (const s of ctx.plan.scenarios) {
    const n = ctx.plan.questions.filter((q) => q.scenario === s.id).length * ctx.plan.repeats;
    byScenario[s.id] = { exact: reads.filter((r) => r.scenario === s.id && !r.error && r.counts?.exact).length, planned: n };
  }
  const systemUsage = [...reads.map((r) => r.synthesis?.usage).filter(Boolean), ...writes.map((w) => w.usage).filter(Boolean)];
  const gradingUsage = reads.map((r) => r.judge?.usage).filter(Boolean);
  const system = costOf(systemUsage);
  const tokens = (usages) => ({ calls: usages.length, input: total(usages, (u) => u.input_tokens),
    output: total(usages, (u) => u.output_tokens) });
  let perCorrect = NOT_APPLICABLE;
  if (system === UNKNOWN) perCorrect = UNKNOWN;
  else if (a.correct > 0) perCorrect = system / a.correct;
  const declared = ctx.record.players[player.name] ?? {};
  return {
    name: player.name,
    kind: player.kind,
    primary: { metric: ctx.record.metrics.primary.id, exact: a.correct, planned, value: planned === 0 ? 0 : a.correct / planned },
    coverage: { scored: a.scored, planned, value: planned === 0 ? 0 : a.scored / planned },
    error_rate: { errors: a.errors, missing: planned - reads.length, planned,
      value: planned === 0 ? 0 : (planned - a.scored) / planned, by_stage: byStage,
      failed_writes: writes.filter((w) => w.error).length },
    evaluated_subset: { scored: a.scored, exact: a.correct, accuracy: a.scored === 0 ? null : a.correct / a.scored },
    micro: pooledMicro(reads),
    latency_ms: {
      write: latencySummary(writes.map((w) => w.latency_ms)),
      retrieval: latencySummary(reads.map((r) => r.retrieval_latency_ms)),
      synthesis: latencySummary(reads.map((r) => r.synthesis?.latency_ms)),
      grading: latencySummary(reads.map((r) => r.judge?.latency_ms)),
    },
    tokens: { system: tokens(systemUsage), grading: tokens(gradingUsage) },
    cost_usd: { system, grading: costOf(gradingUsage), per_correct: perCorrect, licence_fee: 'not_included' },
    by_kind: byKind,
    by_scenario: byScenario,
    interval: clusterInterval(Object.values(byScenario).map((c) => ({ y: c.exact, n: c.planned })), [0, 1]),
    retrieval_only: retrievalOnly(reads, ctx.gold, { cohortHasGold: ctx.cohort.gold_source_ids === true,
      references: declared.references ?? 'undeclared' }),
  };
}

function pairedDifference(players, ctx) {
  if (players.length !== 2) return null;
  const [a, b] = players;
  const clusters = Object.keys(a.by_scenario).map((id) => ({
    y: a.by_scenario[id].exact - b.by_scenario[id].exact, n: a.by_scenario[id].planned }));
  const interval = clusterInterval(clusters, [-1, 1]);
  let reading = 'no detectable difference';
  if (interval.low !== null && interval.low > 0) reading = `${a.name} ahead`;
  else if (interval.high !== null && interval.high < 0) reading = `${b.name} ahead`;
  const few = clusters.length < ctx.record.uncertainty.min_clusters;
  return { of: `${a.name} minus ${b.name}`, metric: ctx.record.metrics.primary.id, ...interval, reading,
    indicative_only: few && reading !== 'no detectable difference' };
}

// The evaluation of one registered job. `runsByPlayer` maps each player of the plan to its raw
// runs in repeat order; `gold` is goldOf(holdout scenarios) or an empty map.
export function evaluate({ plan, planSha, record, runsByPlayer, gold = new Map() }) {
  const reg = plan.preregistration;
  if (!reg) throw new Error('an exploratory job claims no registered job and has no registered evaluation');
  const cohort = record.cohorts.find((c) => c.id === reg.cohort);
  if (!cohort) throw new Error(`the pre-registration has no cohort ${reg.cohort}`);
  const ctx = { plan, record, cohort, gold };
  const players = plan.players.map((p) => playerEvaluation(p, runsByPlayer.get(p.name) ?? [], ctx));
  const G = plan.scenarios.length;
  const few = G < record.uncertainty.min_clusters;
  return {
    schema: EVALUATION_SCHEMA,
    preregistration: { version: reg.version, sha256: reg.sha256, job: reg.job },
    plan_sha256: planSha,
    cohort: reg.cohort,
    track: reg.track,
    unit: plan.unit,
    bytes: plan.bytes,
    repeats: plan.repeats,
    planned_questions: plan.questions.length,
    planned_reads: plan.questions.length * plan.repeats,
    clusters: { unit: record.uncertainty.unit, count: G, few, limitation: few ? record.uncertainty.few_clusters_limitation : null },
    players,
    paired_difference: pairedDifference(players, ctx),
  };
}

// What a reported evaluation got wrong against the one derived again from the raw runs: one
// line per finding, named for the two errors a report most easily makes (a retrieval-only score
// where the track is unsupported, and micro-F1 averaged from percentages), then any other field.
export function evaluationFindings(reported, derived, runsByPlayer) {
  const out = [];
  for (const d of derived.players) {
    const r = reported?.players?.find((p) => p?.name === d.name);
    if (!r) {
      out.push(`evaluation.json has no player ${d.name}`);
      continue;
    }
    if (d.retrieval_only.status === UNSUPPORTED && stableKey(r.retrieval_only) !== stableKey(d.retrieval_only)) {
      const score = ['recall', 'precision', 'all_gold_rate'].filter((k) => typeof r.retrieval_only?.[k] === 'number')
        .map((k) => `${k} ${r.retrieval_only[k]}`).join(', ') || JSON.stringify(r.retrieval_only);
      out.push(`retrieval-only: ${d.name} reports ${score}, but ${d.retrieval_only.reason}; it must read ${UNSUPPORTED}`);
    }
    const m = r.micro ?? {};
    if (typeof m.f1 === 'number' && Math.abs(m.f1 - d.micro.f1) > EPSILON) {
      const averaged = averagedF1s(runsByPlayer.get(d.name) ?? []).find(([, v]) => Math.abs(v - m.f1) <= EPSILON);
      const own = microOf(m);
      const why = averaged ? `it is ${averaged[0]}, averaged percentages`
        : Math.abs(own.f1 - m.f1) > EPSILON ? 'it does not derive from its own numerators and denominators'
          : 'its numerators and denominators are not the pooled per-read counts';
      out.push(`micro-F1: ${d.name} reports ${m.f1}; pooled from the original numerators and denominators it is ${d.micro.f1} (${why})`);
    }
  }
  if (!out.length && stableKey(reported) !== stableKey(derived)) {
    const at = firstDifference(reported, derived);
    out.push(`evaluation.json does not derive from its raw runs and the pre-registration (first difference at ${at})`);
  }
  return out;
}

function firstDifference(a, b, at = '') {
  if (stableKey(a) === stableKey(b)) return null;
  if (a && b && typeof a === 'object' && typeof b === 'object') {
    for (const k of [...new Set([...Object.keys(a), ...Object.keys(b)])].sort()) {
      const d = firstDifference(a[k], b[k], at ? `${at}.${k}` : k);
      if (d) return d;
    }
  }
  return at || '(root)';
}
