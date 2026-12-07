// The report: every number in it is computed here from the recorded runs and the
// methodology, and nothing is carried over from a previous report. Published results of
// other systems come from the methodology, each with its source, and are labelled as
// reported by their authors, never as measured here.

import { questionForm } from './forms.mjs';
import { aggregate, aggregateBy, f1, latencySummary, mean, stddev, byCodeUnit } from './metrics.mjs';

const pct = (x) => (x === null || x === undefined ? 'n/a' : `${(100 * x).toFixed(2)}%`);
const ms = (x) => {
  if (x === null || x === undefined) return 'n/a';
  return x < 1 ? '<1 ms' : `${Math.round(x)} ms`;
};

// Where an adapter loses a fact the ceiling still had: in retrieval for a store that is
// searched, in ingestion for one that folds every write into a state and searches nothing.
export const LOSS_STAGE = { 'structured-store': 'ingestion' };
const usd = (x) => (x === null || x === undefined ? 'n/a' : `$${x.toFixed(4)}`);

// The measured build of a Majordomus adapter's runs (identity.mjs: the commit of the tree
// the executable lives in, with a digest of uncommitted changes, else the executable's
// sha256), shortened to twelve characters plus any dirty digest; '' for runs recorded before
// the runner took it and for baselines, whose answer does not depend on the executable. Every
// kind the executable answers for (majordomus, majordomus-assisted) carries its build.
export function buildOf(run) {
  if (!(run.adapter.kind ?? '').startsWith('majordomus') || !run.source) return '';
  const build = run.source.majordomus_build || run.source.majordomus_sha256;
  if (!build) return '';
  const [base, dirty] = build.split('+');
  return dirty ? `${base.slice(0, 12)}+${dirty}` : base.slice(0, 12);
}

// An adapter as a report names it: with its build when one was recorded.
// A run of another methodology version than the report's current one says which, so a baseline
// measured under two versions is two rows with two names, never one.
export function adapterLabel(run, current = null) {
  const build = buildOf(run);
  const name = build ? `${run.adapter.name}@${build}` : run.adapter.name;
  const version = run.methodology_version ?? null;
  return current !== null && version !== current ? `${name} (v${version ?? '?'})` : name;
}

export function groupKey(run) {
  // runs under another methodology, dataset commit or Majordomus build are reported apart,
  // never pooled
  return [run.suite, run.adapter.name, run.llm.synthesis_model, run.llm.judge_model,
    run.methodology_version, run.dataset && run.dataset.commit, buildOf(run)].join('|');
}

function readKey(r) {
  return `${r.scenario}#${r.index}`;
}

function sum(values) {
  return values.reduce((a, b) => a + (b || 0), 0);
}

export function classify(rs, baseline, lossStage = 'retrieval') {
  const errors = rs.filter((r) => r.error);
  if (errors.length > rs.length / 2) return 'unsupported_or_error';
  const scored = rs.filter((r) => r.counts);
  const strictButNotExact = scored.filter((r) => r.strict && !r.counts.exact).length;
  if (strictButNotExact > scored.length / 2) return 'judge_artifact';
  if (baseline && baseline.exactRate >= 0.5) {
    if (lossStage === 'ingestion') return 'ingestion_or_schema_mapping';
    return scored.every((r) => r.memories.length === 0) ? 'retrieval_empty' : 'retrieval_incomplete';
  }
  const cats = new Set(rs[0].categories || []);
  if (cats.has('negative_exclusion')) return 'negative_query';
  if (cats.has('aggregation')) return 'aggregation';
  if (cats.has('state')) return 'state_update';
  if (cats.has('relational')) return 'relation_traversal';
  return 'answer_synthesis';
}

function byRead(runs) {
  const m = new Map();
  for (const run of runs) {
    for (const r of run.reads) {
      if (!m.has(readKey(r))) m.set(readKey(r), []);
      m.get(readKey(r)).push(r);
    }
  }
  return m;
}

function exactRate(rs) {
  return rs.filter((r) => r.counts && r.counts.exact).length / rs.length;
}

export function summariseGroup(runs, baselineRuns) {
  const reads = runs.flatMap((r) => r.reads);
  const perRun = runs.map((r) => aggregate(r.reads));
  const f1s = perRun.map((a) => a.micro.f1);
  const accs = perRun.map((a) => a.accuracy);
  const accsAll = perRun.map((a) => a.accuracy_all_reads);
  const synthesis = reads.filter((r) => r.synthesis);
  const judged = reads.filter((r) => r.judge);
  const pooled = aggregate(reads);
  const synthesisCost = sum(synthesis.map((r) => r.synthesis.usage.cost_usd));
  const writes = runs.flatMap((r) => r.writes);
  const writeCost = sum(writes.map((w) => w.usage && w.usage.cost_usd));
  const writeErrors = writes.filter((w) => w.error).length;
  const writeLat = writes.map((w) => w.latency_ms);
  const retrievalLat = reads.map((r) => r.retrieval_latency_ms);
  const synthLat = synthesis.map((r) => r.synthesis.latency_ms);
  const readLat = synthesis.map((r) => (r.retrieval_latency_ms || 0) + r.synthesis.latency_ms);

  const baseline = baselineRuns ? byRead(baselineRuns) : null;
  const failures = [];
  const taxonomy = {};
  for (const [key, rs] of byRead(runs)) {
    if (exactRate(rs) >= 0.5 && !rs.some((r) => r.error)) continue;
    const b = baseline && baseline.get(key) ? { exactRate: exactRate(baseline.get(key)) } : null;
    const cls = classify(rs, b, LOSS_STAGE[runs[0].adapter.name]);
    taxonomy[cls] = (taxonomy[cls] || 0) + 1;
    const last = rs[rs.length - 1];
    failures.push({
      read: key,
      class: cls,
      hallucinated: rs.some((r) => r.counts && r.counts.false_positives > 0),
      categories: last.categories,
      query: last.query,
      label: last.label,
      prediction: last.prediction ?? null,
      memories: last.memories,
      exact_rate: exactRate(rs),
      error: last.error,
    });
  }
  return {
    suite: runs[0].suite,
    adapter: runs[0].adapter,
    llm: runs[0].llm,
    runs: runs.map((r) => r.run_id),
    run_count: runs.length,
    f1: { mean: mean(f1s), stddev: stddev(f1s), per_run: f1s },
    accuracy: { mean: mean(accs), stddev: stddev(accs), per_run: accs },
    accuracy_all_reads: { mean: mean(accsAll), stddev: stddev(accsAll), per_run: accsAll },
    pooled,
    by_domain: aggregateBy(reads, (r) => [r.domain]),
    by_category: aggregateBy(reads, (r) => r.categories || []),
    // descriptive, read from the question text after the runs (forms.mjs); nothing is chosen by it
    by_form: aggregateBy(reads, (r) => [questionForm(r.query)]),
    latency: {
      write: latencySummary(writeLat),
      retrieval: latencySummary(retrievalLat),
      synthesis: latencySummary(synthLat),
      read_end_to_end: latencySummary(readLat),
    },
    tokens: {
      synthesis_input_per_read: mean(synthesis.map((r) => r.synthesis.usage.input_tokens)),
      synthesis_output_per_read: mean(synthesis.map((r) => r.synthesis.usage.output_tokens)),
      memories_per_read: mean(reads.map((r) => r.memories.length)),
    },
    cost: {
      synthesis_usd: synthesisCost,
      write_usd: writeCost,
      judge_usd: sum(judged.map((r) => r.judge.usage.cost_usd)),
      per_correct_answer_usd: pooled.correct === 0 ? null : (synthesisCost + writeCost) / pooled.correct,
    },
    write_errors: writeErrors,
    budget: budgetSummary(reads),
    taxonomy,
    failures,
  };
}

// How a budgeted adapter spent its budget: the tokens it was allowed, what it used on average,
// and, for knowledge recall, the share of reads it answered with the whole store because the
// whole store fit (rung fits-budget). Null for an adapter with no budget.
export function budgetSummary(reads) {
  const traced = reads.filter((r) => r.trace && r.trace.budget);
  if (!traced.length) return null;
  const rungs = {};
  for (const r of traced) {
    for (const [k, n] of Object.entries(r.trace.rungs || {})) rungs[k] = (rungs[k] || 0) + n;
  }
  const withFits = traced.filter((r) => typeof r.trace.budget.fits === 'boolean');
  return {
    tokens: traced[0].trace.budget.tokens,
    mean_used: mean(traced.map((r) => r.trace.budget.used)),
    fits_budget_share: withFits.length
      ? withFits.filter((r) => r.trace.budget.fits).length / withFits.length : null,
    rungs,
  };
}

// The parts of a suite the methodology reports apart (a design half and a held-out half), for
// runs of the version that declared them or later: each part's accuracy and F1 over the reads
// of its scenarios, by run. Null when the suite has no partition for the runs' version.
export function partitionSummaries(runs, partitions = {}) {
  const declared = partitions[runs[0].suite];
  if (!declared || !((runs[0].methodology_version ?? 0) >= declared.since_version)) return null;
  // a part no read of these runs falls in is left out, never reported as 0 %
  const parts = declared.parts.map((part) => {
    const inPart = (r) => byCodeUnit(r.scenario, part.first) >= 0 && byCodeUnit(r.scenario, part.last) <= 0;
    const perRun = runs.map((run) => aggregate(run.reads.filter(inPart)));
    const reads = runs.flatMap((run) => run.reads.filter(inPart));
    const stat = (xs) => ({ mean: mean(xs), stddev: stddev(xs), per_run: xs });
    return {
      name: part.name,
      first: part.first,
      last: part.last,
      what: part.what ?? null,
      strength: part.strength ?? null,
      scenarios: new Set(reads.map((r) => r.scenario)).size,
      reads: reads.length,
      errors: sum(perRun.map((a) => a.errors)),
      f1: stat(perRun.map((a) => a.micro.f1)),
      accuracy: stat(perRun.map((a) => a.accuracy)),
      accuracy_all_reads: stat(perRun.map((a) => a.accuracy_all_reads)),
    };
  }).filter((part) => part.reads > 0);
  return parts.length ? parts : null;
}

// The scenarios a run read, as one key: runs of one result must have read the same ones.
function scenarioSet(run) {
  return [...new Set(run.reads.map((r) => r.scenario))].sort(byCodeUnit).join(',');
}

export function buildReport(runs, methodology) {
  const real = runs.filter((r) => !r.fake);
  const groups = new Map();
  for (const run of real) {
    if (!groups.has(groupKey(run))) groups.set(groupKey(run), []);
    groups.get(groupKey(run)).push(run);
  }
  const results = [];
  for (const [, rs] of [...groups.entries()].sort(([a], [b]) => byCodeUnit(a, b))) {
    // a run of a few scenarios (run --only) would weigh as much as a full one in the per-run
    // mean: a result whose runs read different scenarios is refused, not averaged
    if (new Set(rs.map(scenarioSet)).size > 1) {
      throw new Error(`the runs of ${adapterLabel(rs[0])} (${rs[0].suite}) read different scenarios; `
        + 'record a partial run with --out outside the runs directory');
    }
    const base = methodology.taxonomy_baseline;
    // the baseline is the one of the same cohort, whatever build the adapter measured
    const baselineRuns = rs[0].adapter.name === base ? null : real.filter((r) =>
      r.adapter.name === base && comparableKey(r) === comparableKey(rs[0]));
    const summary = summariseGroup(rs, baselineRuns && baselineRuns.length ? baselineRuns : null);
    summary.label = adapterLabel(rs[0], methodology.version ?? null);
    summary.build = buildOf(rs[0]) || null;
    summary.methodology_version = rs[0].methodology_version ?? null;
    summary.dataset_commit = (rs[0].dataset && rs[0].dataset.commit) || null;
    const parts = partitionSummaries(rs, methodology.partitions);
    if (parts) summary.partitions = parts;
    results.push(summary);
  }
  return {
    schema: 'memory-bench-report/v1',
    methodology_version: methodology.version,
    run_methodology_versions: [...new Set(real.map((r) => r.methodology_version ?? null))]
      .sort((a, b) => (a ?? 0) - (b ?? 0)),
    dataset: methodology.dataset,
    source_commits: [...new Set(real.map((r) => r.source && r.source.commit).filter(Boolean))],
    majordomus_versions: [...new Set(real.map((r) => r.source && r.source.majordomus_version)
      .filter(Boolean))],
    excluded_fake_runs: runs.length - real.length,
    published: methodology.published,
    results,
    paired: pairedComparisons(real, methodology.paired, methodology.version ?? null),
  };
}

function table(head, rows) {
  return [
    `| ${head.join(' | ')} |`,
    `|${head.map(() => '---').join('|')}|`,
    ...rows.map((r) => `| ${r.join(' | ')} |`),
  ].join('\n');
}

export function renderMarkdown(report) {
  const out = [];
  const sd = (x) => (x === null ? '' : ` ± ${(100 * x).toFixed(2)}`);
  out.push('<!-- Generated by scripts/memory-bench.mjs report from the recorded runs. '
    + 'Do not edit: run the report again. -->');
  out.push('# Memory benchmark report');
  out.push('');
  const under = (report.run_methodology_versions || []).map((v) => v ?? 'unstated').join(', ');
  out.push(`Methodology version ${report.methodology_version}; runs recorded under version `
    + `${under || 'none'}; dataset `
    + `[${report.dataset.repository}](${report.dataset.url}) at \`${report.dataset.commit}\`; `
    + `measured with ${report.majordomus_versions.join(', ') || 'n/a'}; runner at `
    + `${report.source_commits.map((c) => `\`${c.slice(0, 12)}\``).join(', ') || 'n/a'}. `
    + 'A ± figure is the sample standard deviation across runs, in percentage points.');
  out.push('');
  for (const suite of ['end_to_end', 'splitwise']) {
    const rs = report.results.filter((r) => r.suite === suite);
    if (!rs.length) continue;
    out.push(`## ${suite === 'end_to_end' ? 'End-to-end memory' : 'Splitwise ledger'} (measured here)`);
    out.push('');
    out.push(table(
      ['adapter', 'runs', 'micro F1 (mean ± sd)', 'precision', 'recall', 'accuracy',
        'errored reads', 'accuracy, errors wrong', 'strict accuracy', 'hallucination', 'p50 / p95 read', 'cost / correct'],
      rs.map((r) => [
        `\`${r.label}\``, r.run_count,
        `${pct(r.f1.mean)}${sd(r.f1.stddev)}`,
        pct(r.pooled.micro.precision), pct(r.pooled.micro.recall),
        `${pct(r.accuracy.mean)}${sd(r.accuracy.stddev)}`,
        `${r.pooled.errors} / ${r.pooled.reads}`,
        `${pct(r.accuracy_all_reads.mean)}${sd(r.accuracy_all_reads.stddev)}`,
        pct(r.pooled.strict_accuracy), pct(r.pooled.hallucination_rate),
        `${ms(r.latency.read_end_to_end.p50_ms)} / ${ms(r.latency.read_end_to_end.p95_ms)}`,
        usd(r.cost.per_correct_answer_usd),
      ]),
    ));
    out.push('');
    out.push(`Synthesis \`${rs[0].llm.synthesis_model}\`, judge \`${rs[0].llm.judge_model}\`. `
      + 'Precision, recall, strict accuracy and hallucination are pooled over every run; '
      + 'accuracy is the share of scored reads the judge scored exactly right (precision and '
      + 'recall 1). A read whose retrieval, synthesis or judge failed is not scored: every '
      + 'figure but the last accuracy leaves it out, and "accuracy, errors wrong" counts it as a '
      + 'wrong answer, which is what a user of the system would have got.');
    out.push('');
    const parted = rs.filter((r) => r.partitions);
    if (parted.length) {
      out.push('### Design and held-out halves');
      out.push('');
      out.push('The scenarios the methodology reports apart: the half a change was designed on and '
        + 'the half it was not. Pooled over runs; the held-out half is the result that says how the '
        + 'change generalises. A part marked weak was seen before the change was designed (its '
        + 'failed reads were read, not analysed), so it is only weakly held out.');
      out.push('');
      out.push(table(['adapter', 'part', 'scenarios', 'errored reads', 'accuracy',
        'accuracy, errors wrong', 'micro F1'],
      parted.flatMap((r) => r.partitions.map((p) => [`\`${r.label}\``,
        `${p.name.replace(/_/g, '-')}${p.strength ? ` (${p.strength})` : ''}`,
        `${p.first.replace(/^.*_/, '')}..${p.last.replace(/^.*_/, '')} (${p.scenarios})`,
        `${p.errors} / ${p.reads}`,
        `${pct(p.accuracy.mean)}${sd(p.accuracy.stddev)}`,
        `${pct(p.accuracy_all_reads.mean)}${sd(p.accuracy_all_reads.stddev)}`,
        `${pct(p.f1.mean)}${sd(p.f1.stddev)}`]))));
      out.push('');
    }
    if (suite === 'end_to_end') {
      const domains = [...new Set(rs.flatMap((r) => Object.keys(r.by_domain)))];
      out.push('### By domain (micro P / R / F1, pooled)');
      out.push('');
      out.push(table(['adapter', ...domains], rs.map((r) => [`\`${r.label}\``,
        ...domains.map((d) => {
          const a = r.by_domain[d];
          return a ? `${pct(a.micro.precision)} / ${pct(a.micro.recall)} / ${pct(a.micro.f1)}` : 'n/a';
        })])));
      out.push('');
    }
    const cats = [...new Set(rs.flatMap((r) => Object.keys(r.by_category)))];
    if (cats.length) {
      out.push('### By category (micro F1, pooled)');
      out.push('');
      out.push(table(['adapter', ...cats], rs.map((r) => [`\`${r.label}\``,
        ...cats.map((c) => (r.by_category[c] ? pct(r.by_category[c].micro.f1) : 'n/a'))])));
      out.push('');
    }
    const forms = [...new Set(rs.flatMap((r) => Object.keys(r.by_form || {})))].sort(byCodeUnit);
    if (forms.length) {
      out.push('### By question form (accuracy, errors wrong; read from the question text after the runs)');
      out.push('');
      out.push(table(['adapter', ...forms], rs.map((r) => [`\`${r.label}\``,
        ...forms.map((f) => (r.by_form?.[f]
          ? `${pct(r.by_form[f].accuracy_all_reads)} (${r.by_form[f].reads})` : 'n/a'))])));
      out.push('');
    }
    out.push('### Latency and cost');
    out.push('');
    out.push(table(
      ['adapter', 'write p50 / p95', 'retrieval p50 / p95', 'synthesis p50 / p95',
        'memories / read', 'synthesis tokens in / out per read', 'synthesis cost', 'write cost',
        'lost writes', 'judge cost'],
      rs.map((r) => [
        `\`${r.label}\``,
        `${ms(r.latency.write.p50_ms)} / ${ms(r.latency.write.p95_ms)}`,
        `${ms(r.latency.retrieval.p50_ms)} / ${ms(r.latency.retrieval.p95_ms)}`,
        `${ms(r.latency.synthesis.p50_ms)} / ${ms(r.latency.synthesis.p95_ms)}`,
        r.tokens.memories_per_read === null ? 'n/a' : r.tokens.memories_per_read.toFixed(1),
        `${Math.round(r.tokens.synthesis_input_per_read || 0)} / ${Math.round(r.tokens.synthesis_output_per_read || 0)}`,
        usd(r.cost.synthesis_usd), usd(r.cost.write_usd), r.write_errors, usd(r.cost.judge_usd),
      ]),
    ));
    out.push('');
    const budgeted = rs.filter((r) => r.budget);
    if (budgeted.length) {
      out.push('### Token budget');
      out.push('');
      out.push('What each budgeted adapter was allowed and used per read (bytes / 4), and the share '
        + 'of reads knowledge recall answered with the whole store because it fit (`fits-budget`: '
        + 'there, recall is full history).');
      out.push('');
      out.push(table(['adapter', 'budget', 'mean used', 'fits-budget reads', 'records by rung'],
        budgeted.map((r) => [`\`${r.label}\``, r.budget.tokens, Math.round(r.budget.mean_used),
          r.budget.fits_budget_share === null ? 'n/a' : pct(r.budget.fits_budget_share),
          Object.entries(r.budget.rungs).sort(([a], [b]) => byCodeUnit(a, b))
            .map(([k, n]) => `${k} ${n}`).join(', ') || 'n/a'])));
      out.push('');
    }
    out.push('### Failure taxonomy (reads failed in at least half the runs)');
    out.push('');
    const classes = [...new Set(rs.flatMap((r) => Object.keys(r.taxonomy)))].sort();
    out.push(table(['adapter', ...classes], rs.map((r) => [`\`${r.label}\``,
      ...classes.map((c) => r.taxonomy[c] || 0)])));
    out.push('');
    if (report.paired) out.push(...renderPaired(report.paired, suite));
  }
  out.push('## Published results (reported by xmemory, not reproduced here)');
  out.push('');
  for (const p of report.published) {
    out.push(`${p.benchmark} — source: ${p.source}`);
    out.push('');
    out.push(table(['system', ...p.columns], p.rows.map((row) => [row.system,
      ...p.columns.map((c) => (row[c] === undefined ? 'n/a' : `${row[c]}%`))])));
    out.push('');
  }
  return `${out.join('\n')}\n`;
}

// Paired comparison of two adapters measured on the same reads, under the same models,
// methodology and dataset commit. The reads of one scenario share its memory state, so the
// interval is a percentile bootstrap over whole scenarios, never over reads; each read is
// first averaged over its adapter's runs, so repeated runs stay repetitions of one read and
// are never counted as independent reads. A difference is A minus B; an interval that covers
// zero is reported as no measured difference.
export const PAIRED_DEFAULTS = { iterations: 10000, seed: 20261202, confidence: 0.95 };

export function comparableKey(run) {
  return [run.suite, run.llm.synthesis_model, run.llm.judge_model, run.methodology_version,
    run.dataset && run.dataset.commit].join('|');
}

// mulberry32: a small seeded generator, so that a report is reproduced bit for bit
export function seededRandom(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const TOTALS = ['predFacts', 'predCorrect', 'labelFacts', 'labelCaptured', 'exact', 'scored'];

function emptyTotals() {
  return Object.fromEntries(TOTALS.map((k) => [k, 0]));
}

function addTotals(into, from) {
  for (const k of TOTALS) into[k] += from[k];
  return into;
}

// The counts of every read, averaged over the runs that read it. An errored run of a read
// contributes nothing to its counts and lowers its share of scored reads, as aggregate does.
export function readTotals(runs) {
  const m = new Map();
  for (const run of runs) {
    for (const r of run.reads) {
      const k = readKey(r);
      if (!m.has(k)) m.set(k, { scenario: r.scenario, runs: 0, errors: 0, sums: emptyTotals() });
      const e = m.get(k);
      e.runs += 1;
      if (!r.counts) {
        e.errors += 1;
        continue;
      }
      const c = r.counts;
      e.sums.predFacts += c.prediction_facts;
      e.sums.predCorrect += c.prediction_facts - c.false_positives;
      e.sums.labelFacts += c.label_facts;
      e.sums.labelCaptured += c.label_facts - c.false_negatives;
      e.sums.exact += c.exact ? 1 : 0;
      e.sums.scored += 1;
    }
  }
  for (const e of m.values()) {
    e.totals = Object.fromEntries(TOTALS.map((k) => [k, e.sums[k] / e.runs]));
  }
  return m;
}

// micro F1 and accuracy from pooled totals, by the conventions of metrics.aggregate
export function scoreTotals(t) {
  const precision = t.predFacts === 0 ? 0 : t.predCorrect / t.predFacts;
  const recall = t.labelFacts === 0 ? 1 : t.labelCaptured / t.labelFacts;
  return { f1: f1(precision, recall), accuracy: t.scored === 0 ? 0 : t.exact / t.scored };
}

function percentile(sorted, q) {
  return sorted[Math.min(sorted.length - 1, Math.max(0, Math.round(q * (sorted.length - 1))))];
}

export function pairedDifference(runsA, runsB, options = {}) {
  const { iterations, seed, confidence } = { ...PAIRED_DEFAULTS, ...options };
  const a = readTotals(runsA);
  const b = readTotals(runsB);
  // a read is compared only when both sides answered it in at least one run: a read one side
  // never answered would otherwise drop out of that side alone and compare different questions
  const common = [...a.keys()].filter((k) => b.has(k));
  const answered = (k) => a.get(k).sums.scored > 0 && b.get(k).sums.scored > 0;
  const paired = common.filter(answered).sort(byCodeUnit);
  const unanswered = common.length - paired.length;
  const unpaired = new Set([...a.keys(), ...b.keys()]).size - common.length;
  const byScenario = new Map();
  for (const k of paired) {
    const s = a.get(k).scenario;
    if (!byScenario.has(s)) byScenario.set(s, { a: emptyTotals(), b: emptyTotals() });
    addTotals(byScenario.get(s).a, a.get(k).totals);
    addTotals(byScenario.get(s).b, b.get(k).totals);
  }
  const scenarios = [...byScenario.keys()].sort(byCodeUnit)
    .map((s) => byScenario.get(s));
  const diff = (picked) => {
    const ta = emptyTotals();
    const tb = emptyTotals();
    for (const s of picked) {
      addTotals(ta, s.a);
      addTotals(tb, s.b);
    }
    const sa = scoreTotals(ta);
    const sb = scoreTotals(tb);
    return { a: sa, b: sb, f1: sa.f1 - sb.f1, accuracy: sa.accuracy - sb.accuracy };
  };
  const point = diff(scenarios);
  const result = {
    scenarios: scenarios.length,
    reads: paired.length,
    unpaired_reads: unpaired,
    unanswered_reads: unanswered,
    runs: { a: runsA.length, b: runsB.length },
    errors: {
      a: paired.reduce((n, k) => n + a.get(k).errors, 0),
      b: paired.reduce((n, k) => n + b.get(k).errors, 0),
    },
    f1: { a: point.a.f1, b: point.b.f1, difference: point.f1, ci: null },
    accuracy: { a: point.a.accuracy, b: point.b.accuracy, difference: point.accuracy, ci: null },
    interval: null,
  };
  if (scenarios.length < 2) {
    result.interval = 'not computed: fewer than two paired scenarios';
    return result;
  }
  const next = seededRandom(seed);
  const f1s = [];
  const accs = [];
  for (let i = 0; i < iterations; i += 1) {
    const picked = scenarios.map(() => scenarios[Math.floor(next() * scenarios.length)]);
    const d = diff(picked);
    f1s.push(d.f1);
    accs.push(d.accuracy);
  }
  f1s.sort((x, y) => x - y);
  accs.sort((x, y) => x - y);
  const tail = (1 - confidence) / 2;
  const ci = (sorted) => [percentile(sorted, tail), percentile(sorted, 1 - tail)];
  result.f1.ci = ci(f1s);
  result.accuracy.ci = ci(accs);
  const excludesZero = ([lo, hi]) => lo > 0 || hi < 0;
  result.f1.excludes_zero = excludesZero(result.f1.ci);
  result.accuracy.excludes_zero = excludesZero(result.accuracy.ci);
  result.interval = scenarios.length < 10
    ? `coarse: only ${scenarios.length} scenarios to resample` : 'percentile bootstrap';
  return result;
}

// Every pair of adapters that ran the same suite under the same models, methodology and
// dataset commit, in name order; nothing is compared across those boundaries.
export function pairedComparisons(runs, options = {}, current = null) {
  const params = { ...PAIRED_DEFAULTS, ...options };
  const cohorts = new Map();
  for (const run of runs.filter((r) => !r.fake)) {
    const key = comparableKey(run);
    if (!cohorts.has(key)) cohorts.set(key, new Map());
    const byAdapter = cohorts.get(key);
    const label = adapterLabel(run, current);
    if (!byAdapter.has(label)) byAdapter.set(label, []);
    byAdapter.get(label).push(run);
  }
  const comparisons = [];
  for (const key of [...cohorts.keys()].sort(byCodeUnit)) {
    const byAdapter = cohorts.get(key);
    const names = [...byAdapter.keys()].sort(byCodeUnit);
    for (let i = 0; i < names.length; i += 1) {
      for (let j = i + 1; j < names.length; j += 1) {
        const [first] = byAdapter.get(names[i]);
        comparisons.push({
          suite: first.suite,
          methodology_version: first.methodology_version ?? null,
          a: names[i],
          b: names[j],
          ...pairedDifference(byAdapter.get(names[i]), byAdapter.get(names[j]), params),
        });
      }
    }
  }
  return {
    method: 'paired percentile bootstrap over scenarios; each read averaged over its runs first',
    iterations: params.iterations,
    seed: params.seed,
    confidence: params.confidence,
    comparisons,
  };
}

const pp = (x) => `${x >= 0 ? '+' : ''}${(100 * x).toFixed(2)} pp`;

export function renderPaired(paired, suite) {
  const rows = paired.comparisons.filter((c) => c.suite === suite);
  if (!rows.length) return [];
  const band = (m) => (m.ci ? `${pp(m.difference)} [${pp(m.ci[0])}, ${pp(m.ci[1])}]`
    : `${pp(m.difference)} (no interval)`);
  const verdict = (c) => {
    if (!c.f1.ci) return c.interval;
    if (!c.f1.excludes_zero) return 'no measured F1 difference';
    return `${c.f1.difference > 0 ? c.a : c.b} higher F1`;
  };
  return [
    `### Paired differences (${Math.round(100 * paired.confidence)}% interval)`,
    '',
    `A minus B on the reads both adapters answered: a read either side never answered (every `
      + 'run of it errored) is left out of both, and the reads column counts only the compared '
      + 'ones. Each read is averaged over its runs first; '
      + `the interval is a percentile bootstrap over scenarios `
      + `(${paired.iterations} resamples, seed ${paired.seed}), because the reads of one `
      + 'scenario share its state. An interval that covers zero is no measured difference.',
    '',
    table(['A', 'B', 'scenarios / reads', 'runs A / B', 'micro F1 A − B', 'accuracy A − B',
      'reading'], rows.map((c) => [`\`${c.a}\``, `\`${c.b}\``, `${c.scenarios} / ${c.reads}`,
      `${c.runs.a} / ${c.runs.b}`, band(c.f1), band(c.accuracy),
      c.interval && c.interval.startsWith('coarse') ? `${verdict(c)}; ${c.interval}` : verdict(c)])),
    '',
  ];
}
