// The report: every number in it is computed here from the recorded runs and the
// methodology, and nothing is carried over from a previous report. Published results of
// other systems come from the methodology, each with its source, and are labelled as
// reported by their authors, never as measured here.

import { aggregate, aggregateBy, latencySummary, mean, stddev } from './metrics.mjs';

const pct = (x) => (x === null || x === undefined ? 'n/a' : `${(100 * x).toFixed(2)}%`);
const ms = (x) => {
  if (x === null || x === undefined) return 'n/a';
  return x < 1 ? '<1 ms' : `${Math.round(x)} ms`;
};

// Where an adapter loses a fact the ceiling still had: in retrieval for a store that is
// searched, in ingestion for one that folds every write into a state and searches nothing.
export const LOSS_STAGE = { 'structured-store': 'ingestion' };
const usd = (x) => (x === null || x === undefined ? 'n/a' : `$${x.toFixed(4)}`);

export function groupKey(run) {
  // runs under another methodology or dataset commit are reported apart, never pooled
  return [run.suite, run.adapter.name, run.llm.synthesis_model, run.llm.judge_model,
    run.methodology_version, run.dataset && run.dataset.commit].join('|');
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
    pooled,
    by_domain: aggregateBy(reads, (r) => [r.domain]),
    by_category: aggregateBy(reads, (r) => r.categories || []),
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
    taxonomy,
    failures,
  };
}

export function buildReport(runs, methodology) {
  const real = runs.filter((r) => !r.fake);
  const groups = new Map();
  for (const run of real) {
    if (!groups.has(groupKey(run))) groups.set(groupKey(run), []);
    groups.get(groupKey(run)).push(run);
  }
  const results = [];
  for (const [, rs] of [...groups.entries()].sort(([a], [b]) => a.localeCompare(b))) {
    const base = methodology.taxonomy_baseline;
    const baselineRuns = rs[0].adapter.name === base ? null : real.filter((r) =>
      r.suite === rs[0].suite && r.adapter.name === base
      && groupKey({ ...r, adapter: rs[0].adapter }) === groupKey(rs[0]));
    const summary = summariseGroup(rs, baselineRuns && baselineRuns.length ? baselineRuns : null);
    summary.methodology_version = rs[0].methodology_version ?? null;
    summary.dataset_commit = (rs[0].dataset && rs[0].dataset.commit) || null;
    results.push(summary);
  }
  return {
    schema: 'memory-bench-report/v1',
    methodology_version: methodology.version,
    dataset: methodology.dataset,
    source_commits: [...new Set(real.map((r) => r.source && r.source.commit).filter(Boolean))],
    majordomus_versions: [...new Set(real.map((r) => r.source && r.source.majordomus_version)
      .filter(Boolean))],
    excluded_fake_runs: runs.length - real.length,
    published: methodology.published,
    results,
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
  out.push(`Methodology version ${report.methodology_version}; dataset `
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
        'strict accuracy', 'hallucination', 'p50 / p95 read', 'cost / correct'],
      rs.map((r) => [
        `\`${r.adapter.name}\``, r.run_count,
        `${pct(r.f1.mean)}${sd(r.f1.stddev)}`,
        pct(r.pooled.micro.precision), pct(r.pooled.micro.recall),
        `${pct(r.accuracy.mean)}${sd(r.accuracy.stddev)}`,
        pct(r.pooled.strict_accuracy), pct(r.pooled.hallucination_rate),
        `${ms(r.latency.read_end_to_end.p50_ms)} / ${ms(r.latency.read_end_to_end.p95_ms)}`,
        usd(r.cost.per_correct_answer_usd),
      ]),
    ));
    out.push('');
    out.push(`Synthesis \`${rs[0].llm.synthesis_model}\`, judge \`${rs[0].llm.judge_model}\`. `
      + 'Precision, recall, strict accuracy and hallucination are pooled over every run; '
      + 'accuracy is the share of reads the judge scored exactly right (precision and recall 1).');
    out.push('');
    if (suite === 'end_to_end') {
      const domains = [...new Set(rs.flatMap((r) => Object.keys(r.by_domain)))];
      out.push('### By domain (micro P / R / F1, pooled)');
      out.push('');
      out.push(table(['adapter', ...domains], rs.map((r) => [`\`${r.adapter.name}\``,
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
      out.push(table(['adapter', ...cats], rs.map((r) => [`\`${r.adapter.name}\``,
        ...cats.map((c) => (r.by_category[c] ? pct(r.by_category[c].micro.f1) : 'n/a'))])));
      out.push('');
    }
    out.push('### Latency and cost');
    out.push('');
    out.push(table(
      ['adapter', 'write p50 / p95', 'retrieval p50 / p95', 'synthesis p50 / p95',
        'memories / read', 'synthesis tokens in / out per read', 'synthesis cost', 'write cost',
        'lost writes', 'judge cost'],
      rs.map((r) => [
        `\`${r.adapter.name}\``,
        `${ms(r.latency.write.p50_ms)} / ${ms(r.latency.write.p95_ms)}`,
        `${ms(r.latency.retrieval.p50_ms)} / ${ms(r.latency.retrieval.p95_ms)}`,
        `${ms(r.latency.synthesis.p50_ms)} / ${ms(r.latency.synthesis.p95_ms)}`,
        r.tokens.memories_per_read === null ? 'n/a' : r.tokens.memories_per_read.toFixed(1),
        `${Math.round(r.tokens.synthesis_input_per_read || 0)} / ${Math.round(r.tokens.synthesis_output_per_read || 0)}`,
        usd(r.cost.synthesis_usd), usd(r.cost.write_usd), r.write_errors, usd(r.cost.judge_usd),
      ]),
    ));
    out.push('');
    out.push('### Failure taxonomy (reads failed in at least half the runs)');
    out.push('');
    const classes = [...new Set(rs.flatMap((r) => Object.keys(r.taxonomy)))].sort();
    out.push(table(['adapter', ...classes], rs.map((r) => [`\`${r.adapter.name}\``,
      ...classes.map((c) => r.taxonomy[c] || 0)])));
    out.push('');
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
