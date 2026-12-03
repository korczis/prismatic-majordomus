// One self-contained HTML page of the memory benchmark, derived from report.json alone: the
// headline, the figures and every chart are computed from the recorded runs, and the
// published results of other systems are drawn as published, never as measured here.
// Flowbite markup on Tailwind 4, ECharts through one door (ecInit), the versions the site
// pins in package.json. The page is what `scripts/memory-bench.mjs page` writes and what is
// published as the benchmark's artifact.

import fs from 'node:fs';
import { byCodeUnit } from './metrics.mjs';

// The design is declared once (share/design/tokens.yaml); the page carries its generated
// projection of the roles and the theme contract, never colours of its own.
const DESIGN = new URL('../../../share/design/', import.meta.url);

export function designOf(dir = DESIGN) {
  const surface = fs.readFileSync(new URL('surface.css', dir), 'utf8');
  const tokens = fs.readFileSync(new URL('tokens.yaml', dir), 'utf8');
  const theme = tokens.slice(tokens.search(/^theme:/m));
  const field = (k) => (theme.match(new RegExp(`^  ${k}: *(\\S+)`, 'm')) || [])[1] || null;
  return { surface, themeClass: field('class'), themeKey: field('storage-key') };
}

export const VERSIONS = { tailwind: '4.1.14', flowbite: '4.0.2', echarts: '6.0.0', alpinejs: '3.17.1' };

const PRIMARY = { end_to_end: 'f1', splitwise: 'accuracy' };

function esc(value) {
  return String(value ?? '').replace(/[&<>"']/g, (c) => ({
    '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
  })[c]);
}

const pct = (x, digits = 2) => (x == null ? 'not measured' : `${(x * 100).toFixed(digits)}\u00a0%`);

function bySuite(report, suite) {
  return report.results.filter((r) => r.suite === suite);
}

// A budgeted result whose every store fit its budget handed over the whole history: its score
// is the full-history ceiling reached by size, not a measurement of Majordomus retrieval.
export const wholeHistory = (r) => (r.budget?.fits_budget_share ?? 0) >= 0.99;

// The best Majordomus adapter of a suite by its primary metric, or null when none ran; never
// a result that handed over the whole history. Only the report's current methodology competes
// when it holds a Majordomus result in the suite: picking the best across versions after both
// are seen would be choosing after the fact, and would hide a regression. Otherwise the newest
// version that has one.
// A result's score on a metric: accuracy is over every read, an errored read counted wrong.
const scoreOf = (r, key) => (key === 'accuracy' ? r.accuracy_all_reads : r[key]);

export function bestMajordomus(report, suite) {
  const key = PRIMARY[suite];
  const all = bySuite(report, suite).filter((r) => r.adapter.kind === 'majordomus' && !wholeHistory(r));
  const current = all.filter((r) => r.methodology_version === report.methodology_version);
  const newest = Math.max(...all.map((r) => r.methodology_version ?? -Infinity));
  const rows = current.length ? current : all.filter((r) => (r.methodology_version ?? -Infinity) === newest);
  rows.sort((a, b) => scoreOf(b, key).mean - scoreOf(a, key).mean || byCodeUnit(a.adapter.name, b.adapter.name));
  return rows[0] ?? null;
}

function published(report, suite, system) {
  const table = report.published.find((p) => (suite === 'end_to_end'
    ? p.columns.includes('f1') : p.columns.includes('accuracy') && p.columns.length === 1));
  const row = table?.rows.find((r) => r.system === system);
  return row ? row[PRIMARY[suite]] / 100 : null;
}

// A Splitwise result as the first screen states it: where the methodology holds a half out of
// the design, that half is the figure, with the design half beside it; otherwise every read.
// Errored reads count as wrong either way.
export function splitwiseHeadline(sw) {
  const part = (name) => sw.partitions?.find((p) => p.name === name) ?? null;
  const held = part('held_out');
  const design = part('design');
  const base = held
    ? { accuracy: held.accuracy_all_reads.mean, errors: held.errors, reads: held.reads,
      scenarios: held.scenarios, strength: held.strength ?? null }
    : { accuracy: sw.accuracy_all_reads.mean, errors: sw.pooled.errors, reads: sw.pooled.reads,
      scenarios: null, strength: null };
  return { ...base, runs: sw.run_count, held_out: Boolean(held),
    design: design ? design.accuracy_all_reads.mean : null,
    all: held ? sw.accuracy_all_reads.mean : null };
}

// The figures the first screen states, every one read from the report.
export function headline(report) {
  const e2e = bestMajordomus(report, 'end_to_end');
  const adapter = e2e?.adapter.name ?? null;
  // the newest Splitwise measurement of the same adapter, held to the same rule
  const latest = (r) => [...r.runs].sort(byCodeUnit).at(-1);
  const v = e2e?.methodology_version;
  const sw = bySuite(report, 'splitwise').filter((r) => r.adapter.name === adapter && !wholeHistory(r)
    && r.methodology_version === v).sort((a, b) => byCodeUnit(latest(b), latest(a)))[0] ?? null;
  const ceiling = e2e ? ceilingOf(report, 'end_to_end', e2e) : null;
  const older = e2e && v !== report.methodology_version
    ? ` (measured under version ${v}; version ${report.methodology_version} has no Majordomus result eligible for the headline yet)` : '';
  const f1 = e2e?.f1.mean ?? null;
  const title = e2e
    ? `Majordomus scores ${pct(f1)} F1 on the xmemory end-to-end memory benchmark`
    : 'Majordomus has no recorded run on the xmemory end-to-end benchmark';
  const gap = e2e && ceiling ? (ceiling.f1.mean - f1) * 100 : null;
  let finding = 'Run the suite to measure it.';
  if (e2e && ceiling) {
    // a loss or a gain is named only when the paired test against the ceiling of the same
    // version and setup measures one, on the metric the gap is stated in
    const vs = versusCeiling(report, e2e, ceiling);
    const fits = e2e.budget?.fits_budget_share;
    const whole = fits != null && e2e.budget?.tokens ? ` ${pct(fits, 0)} of its reads fit the budget whole.` : '';
    const budgetSaid = e2e.budget?.tokens ? `, which hands over the whole history where the adapter hands at most ${e2e.budget.tokens} tokens,` : '';
    finding = `${adapter}, ${e2e.run_count} run(s)${older}. The full-history ceiling${budgetSaid} under the same synthesis and judge reaches ${pct(ceiling.f1.mean)}, ${Math.abs(gap).toFixed(2)} points ${gap >= 0 ? 'higher' : 'lower'}`
      + (vs.verdict === 'loss' ? ': a measured loss (the paired interval excludes zero), in what retrieval hands over.'
        : vs.verdict === 'gain' ? ': the adapter is measurably above it (the paired interval excludes zero).'
          : `, which is no measured difference (${vs.pair ? 'the paired interval covers zero' : 'no paired comparison'}).`)
      + whole;
  } else if (e2e) finding = `${adapter}, ${e2e.run_count} run(s)${older}.`;
  return {
    adapter,
    version: v ?? null,
    older: older || null,
    title,
    finding,
    e2e: e2e && { f1, sd: e2e.f1.stddev, runs: e2e.run_count, accuracy: e2e.accuracy.mean,
      budget: e2e.budget?.tokens ?? null, fits: e2e.budget?.fits_budget_share ?? null },
    splitwise: sw && splitwiseHeadline(sw),
    cost: e2e?.cost.per_correct_answer_usd ?? null,
    p95: e2e?.latency.read_end_to_end.p95_ms ?? null,
    p50: e2e?.latency.read_end_to_end.p50_ms ?? null,
    xmemory: { f1: published(report, 'end_to_end', 'xmemory'),
      accuracy: published(report, 'splitwise', 'xmemory') },
  };
}

function tile(label, value, note, key = false) {
  return `<div class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4${key ? ' key' : ''}">
<dt class="text-sm text-[var(--mj-muted)]">${esc(label)}</dt>
<dd class="mt-1 text-3xl font-bold tracking-tight num">${esc(value)}</dd>
<p class="mt-1 text-sm text-[var(--mj-muted)]">${esc(note)}</p></div>`;
}

function splitwiseNote(h) {
  const sw = h.splitwise;
  const errored = sw.errors ? `, ${sw.errors} of ${sw.reads} reads errored and count as wrong` : '';
  const halves = sw.held_out
    ? `; ${sw.scenarios} scenarios the design did not study${sw.strength === 'weak'
      ? ' (their earlier failures were seen, so only weakly held out)' : ''}; design half ${pct(sw.design)}, all ${pct(sw.all)}`
    : '';
  return `${sw.runs} run(s)${errored}${halves}; xmemory reported ${pct(h.xmemory.accuracy, 1)}, not reproduced here`;
}

function tiles(h) {
  const ms = (x) => (x == null ? 'not measured' : `${Math.round(x).toLocaleString('en-US')} ms`);
  return [
    tile('End-to-end F1', h.e2e ? `${(h.e2e.f1 * 100).toFixed(2)} %` : 'not measured',
      h.e2e ? `${h.e2e.sd == null ? 'spread not measured' : `± ${(h.e2e.sd * 100).toFixed(2)} pt`} over ${h.e2e.runs} run(s)${h.e2e.budget && h.e2e.fits != null ? `; ${pct(h.e2e.fits, 0)} of the questions fit ${h.e2e.budget} tokens whole` : ''}; xmemory reported ${pct(h.xmemory.f1)}, not reproduced here` : '', true),
    tile(h.splitwise?.held_out
      ? `Splitwise accuracy, ${h.splitwise.strength === 'weak' ? 'weakly ' : ''}held-out half`
      : 'Splitwise accuracy',
      h.splitwise ? pct(h.splitwise.accuracy) : 'not measured', h.splitwise ? splitwiseNote(h) : ''),
    tile('Cost per correct answer', h.cost == null ? 'not measured' : `$${h.cost.toFixed(4)}`,
      'synthesis and model-assisted writes; the judge excluded'),
    tile('Read latency p95', ms(h.p95), `p50 ${ms(h.p50)}, retrieval plus synthesis`),
  ].join('\n');
}

function publishedTables(report) {
  return report.published.map((p) => `<div class="scroll"><table class="w-full text-sm">
<caption class="text-left font-semibold pb-2">${esc(p.benchmark)} <span class="font-normal text-[var(--mj-muted)]">(${esc(p.source)}; reported by xmemory, not reproduced here)</span></caption>
<thead><tr class="border-b border-[var(--mj-line)]"><th class="py-2 pr-4 text-left">system</th>${p.columns.map((c) => `<th class="py-2 pl-4 text-right">${esc(c.replace(/_/g, ' '))}</th>`).join('')}</tr></thead>
<tbody>${p.rows.map((r) => `<tr class="border-b border-[var(--mj-line)]"><td class="py-2 pr-4">${esc(r.system)}</td>${p.columns.map((c) => `<td class="py-2 pl-4 text-right num">${esc(r[c].toFixed(2))} %</td>`).join('')}</tr>`).join('')}</tbody>
</table></div>`).join('\n');
}

const METRIC_WORDS = { f1: 'F1', accuracy: 'accuracy' };
const tokensOf = (report, label) => report.results.find((r) => labelOf(r) === label)?.budget?.tokens ?? null;
const budgetWords = (t) => (t == null ? 'no budget' : `${t} tokens`);
// two adapters that ran under different token budgets are not compared at equal cost
export function unequalBudgets(report, a, b) {
  const [ta, tb] = [tokensOf(report, a), tokensOf(report, b)];
  return ta === tb ? '' : ` (unequal budgets, ${budgetWords(ta)} and ${budgetWords(tb)})`;
}

const pp = (x) => `${x >= 0 ? '+' : '\u2212'}${Math.abs(100 * x).toFixed(2)}\u00a0pp`;

// The paired differences the report computed, as a table per suite; the page computes none.
function pairedTable(report) {
  const p = report.paired;
  if (!p || !p.comparisons.length) return '<p class="text-sm">No paired comparison: no two adapters ran one cohort.</p>';
  const band = (m) => (m.ci ? `${pp(m.difference)} [${pp(m.ci[0])}, ${pp(m.ci[1])}]` : `${pp(m.difference)}`);
  const reading = (c) => {
    const key = PRIMARY[c.suite];
    const m = c[key];
    const said = !m?.ci ? c.interval : !m.excludes_zero ? `no measured difference in ${METRIC_WORDS[key]}`
      : `${m.difference > 0 ? c.a : c.b} higher in ${METRIC_WORDS[key]}`;
    return said + unequalBudgets(report, c.a, c.b);
  };
  const rows = p.comparisons.map((c) => `<tr class="border-b border-[var(--mj-line)]"><td class="py-2 pr-3">${esc(c.suite.replace(/_/g, '-'))}</td><td class="py-2 pr-3"><code>${esc(c.a)}</code> − <code>${esc(c.b)}</code></td><td class="py-2 pr-3 text-right num">${c.scenarios} / ${c.reads}</td><td class="py-2 pr-3 text-right num">${esc(band(c.f1))}</td><td class="py-2 pr-3 text-right num">${esc(band(c.accuracy))}</td><td class="py-2">${esc(reading(c))}${c.interval && c.interval.startsWith('coarse') ? ` <span class="text-[var(--mj-muted)]">(${esc(c.interval)})</span>` : ''}</td></tr>`).join('');
  return `<p class="pb-2 text-sm text-[var(--mj-muted)]">A minus B on the reads both answered (a read either side never answered is left out of both, and not counted); each read averaged over its runs, then a percentile bootstrap over scenarios (${esc(p.iterations)} resamples, seed ${esc(p.seed)}, ${Math.round(100 * p.confidence)}% interval). The reading uses the suite's primary metric (micro F1 end-to-end, accuracy on Splitwise); an interval that covers zero is no measured difference.</p>
<div class="scroll"><table class="w-full text-sm"><thead><tr class="border-b border-[var(--mj-line)] text-left"><th class="py-2 pr-3">suite</th><th class="py-2 pr-3">A − B</th><th class="py-2 pr-3 text-right">scenarios / reads</th><th class="py-2 pr-3 text-right">micro F1</th><th class="py-2 pr-3 text-right">accuracy</th><th class="py-2">reading</th></tr></thead><tbody>${rows}</tbody></table></div>`;
}

function provenance(report) {
  const llm = report.results[0]?.llm ?? {};
  const rows = [
    ['Dataset', `${report.dataset.repository} at ${report.dataset.commit}`],
    ['Licence', report.dataset.licence],
    ['Prompts', report.dataset.prompts],
    ['Runner commit', report.source_commits.join(', ')],
    ['Majordomus', report.majordomus_versions.join(', ')],
    ['Synthesis model', llm.synthesis_model],
    ['Judge model', llm.judge_model],
    ['Methodology', `version ${report.methodology_version}`],
    ['Runs counted', runsByVersion(report)],
    ['Fake runs excluded', String(report.excluded_fake_runs)],
  ];
  return rows.map(([k, v]) => `<tr class="border-b border-[var(--mj-line)]"><th class="py-2 pr-4 text-left font-medium align-top">${esc(k)}</th><td class="py-2"><code>${esc(v)}</code></td></tr>`).join('');
}

// The runs of the stated version, and those of earlier ones, which the page reports apart.
export function runsByVersion(report) {
  const v = report.methodology_version;
  const count = (keep) => report.results.filter(keep).reduce((n, r) => n + r.run_count, 0);
  const here = count((r) => r.methodology_version === v);
  const other = count((r) => r.methodology_version !== v);
  return `${here} under version ${v}${other ? `, ${other} under other versions, reported apart` : ''}`;
}

// The JSON the client reads, with nothing that could close the script element it sits in.
export function pageData(report) {
  return JSON.stringify({
    published: report.published,
    // a result is named with its build when one was recorded, so two builds never share a row
    results: report.results.map((r) => ({ ...r, adapter: { ...r.adapter, id: r.adapter.name, name: r.label || r.adapter.name } })),
    primary: PRIMARY,
    version: report.methodology_version,
    curves: { end_to_end: budgetCurves(report, 'end_to_end'), splitwise: budgetCurves(report, 'splitwise') },
    paired: report.paired?.comparisons ?? [],
  }).replace(/</g, '\\u003c');
}

// The commands that reproduce exactly the runs the report counts, derived from them.
export function reproduce(report) {
  const runs = [...new Map(report.results.map((r) => [`${r.suite} ${r.adapter.name}`,
    `scripts/memory-bench.mjs run --suite ${r.suite} --adapter ${r.adapter.name} --runs ${r.run_count}`]))
    .values()];
  return ['scripts/memory-bench.mjs fetch', ...runs, 'scripts/memory-bench.mjs report --check',
    'scripts/memory-bench.mjs page --out report.html'].join('\n');
}

// ---------------------------------------------------------------- the story in plain words
const FORM_ORDER = ['lookup', 'count', 'aggregate', 'yes-no', 'other'];
const FORM_WORDS = { lookup: 'lookups', count: 'counts', aggregate: 'aggregates such as balances',
  'yes-no': 'yes-or-no questions', other: 'other questions' };
// Every sentence below is assembled from report.json: a figure the report lacks is written
// "not measured", never estimated, and each paragraph carries the figures it rests on.

const labelOf = (r) => r.label || r.adapter.name;
// reads per run when every run read as many, else the pooled count said as such
const readsPerRun = (r) => (r.pooled.reads % r.run_count === 0
  ? `${r.pooled.reads / r.run_count} reads each` : `${r.pooled.reads} reads pooled`);
const runsOf = (r) => `${r.run_count} run${r.run_count === 1 ? '' : 's'}`;
const ms = (x) => (x == null ? 'not measured' : `${Math.round(x).toLocaleString('en-US')} ms`);
const usd = (x) => (x == null ? 'not measured' : `$${x.toFixed(4)}`);
const words = (k) => k.replace(/_/g, ' ');
const newestRun = (r) => [...r.runs].sort(byCodeUnit).at(-1);

// the full-history result of a suite: the one with the most runs, the newest among equals
// Two results share a setup when the same models synthesise and judge over the same dataset.
const SETUP = (r) => [r.llm?.synthesis_model, r.llm?.judge_model, r.dataset_commit].join('\u0000');
export const sameSetup = (a, b) => SETUP(a) === SETUP(b);

// The full history a result is measured against: of its own version and setup, when a result
// is given, so that "under the same synthesis and judge" is true.
function ceilingOf(report, suite, like = null) {
  return bySuite(report, suite).filter((r) => r.adapter.name === 'full-history'
    && (!like || (r.methodology_version === like.methodology_version && sameSetup(r, like))))
    .sort((a, b) => b.run_count - a.run_count || byCodeUnit(newestRun(b), newestRun(a)))[0] ?? null;
}

// Results recorded under different methodologies are never compared: the report holds them
// side by side, and a label alone does not tell them apart.
const versionOf = (r) => r.methodology_version ?? null;

// The report narrowed to one methodology version: its results, and the comparisons that say
// they were drawn under it (a comparison that states no version is kept).
export function atVersion(report, v) {
  return {
    ...report,
    results: report.results.filter((r) => versionOf(r) === v),
    paired: report.paired && { ...report.paired,
      comparisons: report.paired.comparisons.filter((c) => c.methodology_version == null || c.methodology_version === v) },
  };
}

// a paired comparison of two labels, oriented as a minus b on one metric
// A result against its ceiling, paired on F1 and oriented as the result minus the ceiling:
// 'loss' or 'gain' only when the interval excludes zero, otherwise 'none'.
export function versusCeiling(report, r, ceiling) {
  const m = pairedOf(atVersion(report, r.methodology_version), r.suite, labelOf(r), labelOf(ceiling), 'f1');
  const pair = m?.ci ? m : null;
  const verdict = pair && pair.excludes_zero ? (pair.difference < 0 ? 'loss' : 'gain') : 'none';
  return { pair, verdict };
}

export function pairedOf(report, suite, a, b, key) {
  const c = report.paired?.comparisons.find((x) => x.suite === suite
    && ((x.a === a && x.b === b) || (x.a === b && x.b === a)));
  if (!c) return null;
  const m = c[key];
  const flip = c.a !== a;
  return {
    difference: flip ? -m.difference : m.difference,
    ci: m.ci ? (flip ? [-m.ci[1], -m.ci[0]] : [...m.ci]) : null,
    excludes_zero: Boolean(m.excludes_zero),
    scenarios: c.scenarios,
    reads: c.reads,
    interval: c.interval ?? null,
  };
}

const reading = (m) => (!m.ci ? 'no interval could be drawn' : !m.excludes_zero ? 'no measured difference'
  : m.difference > 0 ? 'a measured gain' : 'a measured loss');
const band = (m) => (m.ci ? `${pp(m.difference)} [${pp(m.ci[0])}, ${pp(m.ci[1])}]` : pp(m.difference));

// The budgeted adapters of a suite as curves over the budget: each Majordomus recall build and
// the plain BM25 baseline, with the full-history ceiling and xmemory's published figure.
export function budgetCurves(report, suite) {
  const key = PRIMARY[suite];
  const rows = bySuite(report, suite).filter((r) => r.budget?.tokens);
  const versions = new Set(rows.map(versionOf));
  const family = (r) => (r.adapter.kind.startsWith('majordomus')
    ? `${r.adapter.name.replace(/-\d+$/, '')}${r.build ? `@${r.build}` : ''}`
    : r.adapter.name.replace(/@\d+$/, '')) + (versions.size > 1 ? ` (v${versionOf(r)})` : '');
  const series = new Map();
  for (const r of rows) {
    const f = family(r);
    if (!series.has(f)) series.set(f, { name: f, kind: r.adapter.kind, points: [] });
    series.get(f).points.push({ budget: r.budget.tokens, value: scoreOf(r, key).mean, sd: scoreOf(r, key).stddev,
      runs: r.run_count, fits: r.budget.fits_budget_share ?? null, used: r.budget.mean_used ?? null,
      label: labelOf(r) });
  }
  for (const v of series.values()) v.points.sort((a, b) => a.budget - b.budget);
  // the ceiling of the newest version the curves draw, never another version's full history
  const newest = rows.length ? Math.max(...rows.map((r) => versionOf(r) ?? -Infinity)) : null;
  const ceiling = ceilingOf(rows.length ? atVersion(report, newest) : report, suite);
  return {
    metric: key,
    budgets: [...new Set(rows.map((r) => r.budget.tokens))].sort((a, b) => a - b),
    series: [...series.values()].sort((a, b) => byCodeUnit(a.name, b.name)),
    ceiling: ceiling ? scoreOf(ceiling, key).mean : null,
    ceiling_label: versions.size > 1 && ceiling ? `full history (v${versionOf(ceiling)})` : 'full history',
    published: published(report, suite, 'xmemory'),
  };
}

// Every paired comparison in which a Majordomus adapter is measured below a baseline that
// retrieves (full history is the ceiling, not a rival; Majordomus against itself is a sweep):
// the benchmark has to be able to say so, and the page says it in words.
export function measuredWorse(report, metric = null) {
  const kind = new Map(report.results.map((r) => [labelOf(r), r.adapter.kind]));
  // the ceiling by its adapter, whatever version suffix its label carries
  const ceiling = new Set(report.results.filter((r) => r.adapter.name === 'full-history').map(labelOf));
  const out = [];
  for (const c of report.paired?.comparisons ?? []) {
    const key = metric ?? PRIMARY[c.suite];
    for (const [mine, other] of [[c.a, c.b], [c.b, c.a]]) {
      if (kind.get(mine) !== 'majordomus' || kind.get(other) !== 'baseline' || ceiling.has(other)) continue;
      const m = pairedOf(report, c.suite, mine, other, key);
      if (m.ci && m.excludes_zero && m.difference < 0) out.push({ suite: c.suite, mine, other, metric: key, ...m });
    }
  }
  return out.sort((a, b) => a.difference - b.difference || byCodeUnit(a.mine + a.other, b.mine + b.other));
}

function failuresSentence(r) {
  const entries = Object.entries(r.taxonomy || {}).sort((a, b) => b[1] - a[1] || byCodeUnit(a[0], b[0]));
  const n = entries.reduce((t, [, v]) => t + v, 0);
  if (!n) return `${labelOf(r)} fails no read in half its runs or more.`;
  const list = entries.map(([k, v]) => `${v} ${words(k)}`).join(', ');
  return `${labelOf(r)} fails ${n} read${n === 1 ? '' : 's'} in at least half its runs: ${list}.`;
}

// The findings as paragraphs, each { id, title, text, data: [[name, value], ...] }, all drawn
// from the methodology version of the headline result, so no paragraph mixes two versions.
export function story(full) {
  const lead = bestMajordomus(full, 'end_to_end');
  const report = lead ? atVersion(full, versionOf(lead)) : full;
  const out = [];
  const llm = report.results[0]?.llm ?? {};
  out.push({ id: 'method', title: 'What is compared',
    text: `Every adapter receives the same writes and answers the same questions. One synthesis model (${llm.synthesis_model ?? 'not recorded'}) answers from what the adapter hands over, and one judge (${llm.judge_model ?? 'not recorded'}) scores each answer against the dataset's label. Only what is handed over differs, so a difference between two adapters is a difference in retrieval. "Full history" hands over every write: no retrieval, the ceiling any retrieval can reach under the same synthesis.`,
    data: [['methodology', lead && versionOf(lead) !== full.methodology_version
      ? `measured under version ${versionOf(lead)}; version ${full.methodology_version} has no Majordomus result eligible for the headline yet`
      : `version ${full.methodology_version}`],
      ['runs counted', String(report.results.reduce((n, r) => n + r.run_count, 0))],
      ['dataset', `${report.dataset.repository} at ${String(report.dataset.commit).slice(0, 12)}`]] });

  const e = bestMajordomus(report, 'end_to_end');
  const ceil = e ? ceilingOf(report, 'end_to_end', e) : null;
  if (!e) {
    out.push({ id: 'end-to-end', title: 'End-to-end', text: 'Majordomus has no recorded end-to-end run: not measured.', data: [] });
  } else {
    const b = e.budget?.tokens ?? null;
    const bm = b ? bySuite(report, 'end_to_end').find((r) => r.adapter.name === `bm25@${b}`) ?? null : null;
    const pair = bm ? pairedOf(report, 'end_to_end', labelOf(e), labelOf(bm), 'f1') : null;
    const parts = [`Majordomus (${labelOf(e)}) scores ${pct(e.f1.mean)} micro F1 on the end-to-end suite, over ${runsOf(e)} of ${readsPerRun(e)}.`];
    if (b) parts.push(`It hands the model at most ${b} tokens per question; ${pct(e.budget.fits_budget_share, 0)} of the questions fit whole into that budget, because a scenario's history is small.`);
    if (ceil) {
      const vs = versusCeiling(report, e, ceil);
      const d = (ceil.f1.mean - e.f1.mean) * 100;
      const word = { loss: 'a measured loss', gain: 'a measured gain for the adapter', none: 'no measured difference' }[vs.verdict];
      parts.push(`Handing over the whole history${b ? `, no budget against its ${b} tokens,` : ''} scores ${pct(ceil.f1.mean)}, ${Math.abs(d).toFixed(2)} points ${d >= 0 ? 'more' : 'less'}: ${word}${vs.pair ? `, paired ${pp(vs.pair.difference)} [${pp(vs.pair.ci[0])}, ${pp(vs.pair.ci[1])}]` : ', no paired comparison'}.`);
    }
    if (bm) parts.push(`Plain BM25 held to the same ${b} tokens scores ${pct(bm.f1.mean)}.`);
    if (pair) parts.push(`Paired over the reads both answered, Majordomus minus BM25 in micro F1 is ${band(pair)}: ${reading(pair)}${pair.interval ? ` (${pair.interval})` : ''}.`);
    out.push({ id: 'end-to-end', title: 'End-to-end', text: parts.join(' '),
      data: [[labelOf(e), e.f1.stddev == null ? `${pct(e.f1.mean)}, spread not measured` : `${pct(e.f1.mean)} ± ${(e.f1.stddev * 100).toFixed(2)} pt`],
        ...(ceil ? [['full-history', pct(ceil.f1.mean)]] : []),
        ...(bm ? [[labelOf(bm), pct(bm.f1.mean)]] : []),
        ...(pair ? [['paired difference', `${band(pair)} over ${pair.scenarios} scenarios / ${pair.reads} reads`]] : [])] });
  }

  const h = headline(report);
  const swRow = e ? bySuite(report, 'splitwise').filter((r) => r.adapter.name === e.adapter.name && !wholeHistory(r))
    .sort((a, b) => byCodeUnit(newestRun(b), newestRun(a)))[0] ?? null : null;
  const swCeil = swRow ? ceilingOf(report, 'splitwise', swRow) : null;
  const whole = bySuite(report, 'splitwise').find((r) => r.adapter.kind === 'majordomus' && wholeHistory(r)) ?? null;
  if (!h.splitwise || !swRow) {
    out.push({ id: 'splitwise', title: 'Splitwise', text: 'Majordomus has no recorded Splitwise run under the headline adapter: not measured.', data: [] });
  } else {
    const sw = h.splitwise;
    const scope = sw.held_out ? `${sw.strength === 'weak' ? 'weakly ' : ''}held-out half (${sw.scenarios} scenarios)` : 'reads';
    const parts = [`On Splitwise, a ledger of shared expenses questioned on balances, counts and dates, the same adapter answers ${pct(sw.accuracy)} of the ${scope} correctly${sw.errors ? `, ${sw.errors} errored reads counted as wrong` : ''}.`];
    if (sw.held_out) parts.push(`The design half, which the change was studied on, scores ${pct(sw.design)}.`);
    if (whole && swRow.budget) parts.push(`A whole ledger costs about ${Math.round(whole.budget.mean_used)} tokens, against a budget of ${swRow.budget.tokens}; ${pct(swRow.budget.fits_budget_share, 0)} of the questions fit whole, so ${swRow.budget.fits_budget_share ? 'the other answers' : 'every answer'} must come from part of the ledger.`);
    // the ceiling of the same half the figure is stated for, never of a different set of reads
    const ceilHalf = sw.held_out ? swCeil?.partitions?.find((x) => x.name === 'held_out') ?? null : null;
    if (ceilHalf) parts.push(`With the whole ledger in hand, the same synthesis answers ${pct(ceilHalf.accuracy_all_reads.mean)} of the same half (${pct(swCeil.accuracy_all_reads.mean)} of every read).`);
    else if (swCeil) parts.push(`With the whole ledger in hand, the same synthesis answers ${pct(swCeil.accuracy_all_reads.mean)}${sw.held_out ? ' of every read; its halves are not measured' : ''}.`);
    if (h.xmemory.accuracy != null) parts.push(`xmemory published ${pct(h.xmemory.accuracy, 1)} for its own system; that figure is quoted, not reproduced here.`);
    out.push({ id: 'splitwise', title: 'Splitwise', text: parts.join(' '),
      data: [[labelOf(swRow), pct(sw.accuracy)],
        ...(sw.held_out ? [['design half', pct(sw.design)]] : []),
        ...(whole ? [['whole ledger, tokens', String(Math.round(whole.budget.mean_used))]] : []),
        ...(swCeil ? [['full-history', pct(swCeil.accuracy_all_reads.mean)]] : []),
        ['xmemory (published)', pct(h.xmemory.accuracy, 1)]] });
  }

  // the Splitwise row by question form, when the report carries the breakdown
  const forms = swRow?.by_form ? FORM_ORDER.filter((f) => swRow.by_form[f]) : [];
  if (forms.length) {
    const said = forms.map((f) => `${pct(swRow.by_form[f].accuracy_all_reads)} of ${swRow.by_form[f].reads} ${FORM_WORDS[f]}`);
    out.push({ id: 'forms', title: 'Which questions fail',
      text: `By the form of the question, ${labelOf(swRow)} answers ${said.join(', ')} on Splitwise. A lookup needs one recorded outing; a count or a balance needs every outing it covers, which is where a budget that holds only part of the ledger loses. The form is read from the question text after the runs; it describes the reads and chooses nothing.`,
      data: forms.map((f) => [`${f} (${swRow.by_form[f].reads} reads)`, pct(swRow.by_form[f].accuracy_all_reads)]) });
  }

  // Majordomus as a structured store beside recall at the same budget
  const structured = bySuite(report, 'splitwise').filter((r) => /^majordomus-structured-\d+$/.test(r.adapter.name))
    .sort((a, b) => a.budget?.tokens - b.budget?.tokens || byCodeUnit(labelOf(a), labelOf(b)));
  if (structured.length) {
    const recallAt = (r) => bySuite(report, 'splitwise')
      .filter((x) => x.adapter.name === `majordomus-recall-${r.budget?.tokens}` && (!r.build || x.build === r.build))
      .sort((a, b) => byCodeUnit(newestRun(b), newestRun(a)))[0] ?? null;
    const said = structured.map((r) => { const rc = recallAt(r); return `${pct(r.accuracy_all_reads.mean)} at ${r.budget?.tokens ? `${r.budget.tokens} tokens` : 'an unrecorded budget'}${rc ? ` (recall: ${pct(rc.accuracy_all_reads.mean)})` : ''}`; });
    // by question form, the largest budget that has both breakdowns, beside recall at it
    const formed = structured.filter((r) => r.by_form && recallAt(r)?.by_form).at(-1) ?? null;
    const fr = formed ? recallAt(formed) : null;
    const byForm = formed ? FORM_ORDER.filter((f) => formed.by_form[f] && fr.by_form[f])
      .map((f) => `${FORM_WORDS[f]} ${pct(formed.by_form[f].accuracy_all_reads)} (recall: ${pct(fr.by_form[f].accuracy_all_reads)})`) : [];
    out.push({ id: 'structured', title: 'Majordomus as a structured store',
      text: `When a model folds each write into typed objects and Majordomus keeps every object as a record, the same budgeted recall answers ${said.join('; ')} of the Splitwise reads.${byForm.length ? ` By the form of the question at ${formed.budget.tokens} tokens: ${byForm.join(', ')}.` : ''} The fold's model calls are charged to the writes${structured[0].cost?.per_correct_answer_usd != null ? `: ${usd(structured[0].cost.per_correct_answer_usd)} per correct answer at ${structured[0].budget?.tokens} tokens` : ''}.`,
      data: structured.map((r) => [labelOf(r), pct(r.accuracy_all_reads.mean)]) });
  }

  const worse = measuredWorse(report);
  const v = versionOf(lead ?? {}) ?? full.methodology_version;
  const elsewhere = measuredWorse(full).filter((w) => !worse.some((x) => x.suite === w.suite && x.mine === w.mine && x.other === w.other)).length;
  const otherVersions = elsewhere ? ` Earlier or other methodology versions hold ${elsewhere} more such loss${elsewhere === 1 ? '' : 'es'}, reported apart in the table.` : '';
  // the same losses under F1 everywhere, so a loss only F1 measures on Splitwise is not hidden
  const worseF1 = measuredWorse(report, 'f1');
  const lossWords = (w) => `${w.mine} against ${w.other} on ${words(w.suite)}, ${METRIC_WORDS[w.metric]} ${band(w)}${unequalBudgets(report, w.mine, w.other)}`;
  const f1Only = worseF1.filter((w) => !worse.some((x) => x.suite === w.suite && x.mine === w.mine && x.other === w.other));
  const f1Note = f1Only.length ? ` Under micro F1 on every suite, ${worseF1.length} do, adding ${f1Only.slice(0, 3).map(lossWords).join('; ')}.` : '';
  out.push({ id: 'worse', title: 'Where Majordomus is measured worse',
    text: worse.length
      ? `Under methodology version ${v} and each suite's primary metric (micro F1 end-to-end, accuracy on Splitwise), ${worse.length} paired comparison${worse.length === 1 ? ' finds' : 's find'} a Majordomus adapter below a retrieving baseline, with an interval that excludes zero. The largest: ${worse.slice(0, 3).map(lossWords).join('; ')}.${f1Note}${otherVersions} Every comparison, gains and losses alike, is in the table further down.`
      : `Under methodology version ${v} and each suite's primary metric, no paired comparison finds a Majordomus adapter below a retrieving baseline with an interval that excludes zero.${f1Only.length ? ` Under micro F1 on every suite, ${worseF1.length} do: ${f1Only.slice(0, 3).map(lossWords).join('; ')}.` : ''}${otherVersions} Every comparison is in the table further down.`,
    data: [...worse, ...f1Only].slice(0, 8).map((w) => [`${w.mine} − ${w.other} (${words(w.suite)}, ${METRIC_WORDS[w.metric]})`, band(w)]) });

  const fail = [e, swRow].filter(Boolean);
  out.push({ id: 'failures', title: 'Why reads fail',
    text: fail.length ? fail.map(failuresSentence).join(' ') : 'No Majordomus run: not measured.',
    data: fail.map((r) => [`${labelOf(r)} (${words(r.suite)})`, `${r.failures.length} listed failures`]) });

  if (e) {
    const tok = e.tokens?.synthesis_input_per_read ?? null;
    const ceilTok = ceil?.tokens?.synthesis_input_per_read ?? null;
    const parts = [`A correct end-to-end answer costs ${usd(e.cost.per_correct_answer_usd)} in synthesis and model-assisted writes, the judge excluded.`,
      `A read takes ${ms(e.latency.read_end_to_end.p50_ms)} at the median and ${ms(e.latency.read_end_to_end.p95_ms)} at the 95th percentile; retrieval alone is ${ms(e.latency.retrieval?.p50_ms)} at the median.`];
    if (tok != null && ceilTok != null) parts.push(`It hands synthesis ${Math.round(tok)} input tokens per read, against ${Math.round(ceilTok)} for the whole history.`);
    out.push({ id: 'cost', title: 'What it costs', text: parts.join(' '),
      data: [['cost per correct answer', usd(e.cost.per_correct_answer_usd)],
        ['read p50 / p95', `${ms(e.latency.read_end_to_end.p50_ms)} / ${ms(e.latency.read_end_to_end.p95_ms)}`],
        ['retrieval p50', ms(e.latency.retrieval?.p50_ms)],
        ...(tok != null ? [['synthesis input tokens per read', String(Math.round(tok))]] : [])] });
  }
  return out;
}

function storyHtml(report) {
  return story(report).map((p) => `<article class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-5" id="story-${esc(p.id)}">
<h3 class="text-lg font-semibold">${esc(p.title)}</h3>
<p class="mt-2 max-w-prose text-[var(--mj-body)]">${esc(p.text)}</p>
${p.data.length ? `<dl class="mt-3 grid gap-y-1 text-sm">${p.data.map(([k, v]) => `<div class="flex justify-between gap-3 border-b border-[var(--mj-line)] py-1"><dt class="text-[var(--mj-muted)] [overflow-wrap:break-word]">${esc(k)}</dt><dd class="text-right font-medium tabular-nums">${esc(v)}</dd></div>`).join('')}</dl>` : ''}
</article>`).join('\n');
}

// What each term on the page means. Definitions, not figures: every figure is in the data.
export const GLOSSARY = [
  ['Budget', 'The most tokens of memory an adapter may hand the model for one question. Majordomus recall and the budgeted BM25 baseline are held to the same budget and charged the same way: the bytes of what is handed over, divided by four.'],
  ['fits-budget', 'A question whose whole history fits the budget. Recall then hands over everything, which scores like the full history: such a question measures the synthesis model, not retrieval, and a result where all questions fit never headlines this page.'],
  ['Rungs', 'Why recall picked a record: fits-budget (everything fit), bm25 (it scored for the question’s words, most score per token first), expansion (it shares rare words with those) and fill (budget was left, newest first).'],
  ['Full history', 'Every write handed to the model, no retrieval: the ceiling any retrieval can reach under the same synthesis and judge.'],
  ['Micro F1 and accuracy', 'End-to-end answers are lists of facts, scored by precision and recall pooled over the reads (micro F1). A Splitwise answer is one value, right or wrong (accuracy). An errored read counts as wrong.'],
  ['Paired difference', 'A minus B on the reads both answered, each read averaged over its runs, with a percentile bootstrap over scenarios. An interval that covers zero is no measured difference.'],
  ['Held-out half', 'Scenarios the change was not designed on. "Weakly held out" means their earlier failures had been seen, though not studied.'],
  ['Published', 'A figure xmemory reported for a system, quoted from its paper and drawn hatched: not reproduced here.'],
];

function glossaryHtml() {
  return `<div id="glossary-accordion" data-accordion="collapse">${GLOSSARY.map(([k, v], i) => `<h3 id="g-h-${i}"><button type="button" class="flex w-full items-center justify-between gap-3 border-b border-[var(--mj-line)] py-3 text-left font-medium" data-accordion-target="#g-b-${i}" aria-expanded="false" aria-controls="g-b-${i}"><span>${esc(k)}</span><span aria-hidden="true">+</span></button></h3>
<div id="g-b-${i}" class="hidden" aria-labelledby="g-h-${i}"><p class="py-3 text-sm text-[var(--mj-body)]">${esc(v)}</p></div>`).join('\n')}</div>`;
}

// One chart in its frame: title, what it shows in a sentence, its controls, maximize.
function chartFrame({ id, title, aria, intro, controls = '', tall = false }) {
  return `<section class="frame rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4" id="frame-${id}">
<div class="flex flex-wrap items-center gap-3 pb-1">
<h3 class="mr-auto text-lg font-semibold">${esc(title)}</h3>
${controls}<button type="button" class="maximize rounded-lg border border-[var(--mj-line)] px-3 py-2 text-sm" aria-label="Maximize the chart">Maximize</button>
</div>
<p class="pb-3 text-sm text-[var(--mj-muted)]">${esc(intro)}</p>
<div class="fig${tall ? ' tall' : ''}"><div class="chart" id="chart-${id}" role="img" aria-label="${esc(aria)}"></div></div>
<p class="pt-2 text-sm text-[var(--mj-muted)]" id="${id}-note"></p>
</section>`;
}

const SECTIONS = [['sec-summary', 'Summary'], ['sec-scores', 'Scores'], ['sec-budget', 'Budget'],
  ['sec-breakdown', 'Breakdown'], ['sec-differences', 'Differences'], ['sec-cost', 'Cost'],
  ['sec-failures', 'Failures'], ['sec-method', 'Method']];

// The budgets at which the structured store ran under the stated version, on any suite: the
// options of the chart that sets it beside recall of the same build.
export function structuredBudgets(report) {
  return [...new Set(report.results.filter((r) => r.methodology_version === report.methodology_version
    && /^majordomus-structured-\d+$/.test(r.adapter.name) && r.budget?.tokens).map((r) => r.budget.tokens))]
    .sort((a, b) => a - b);
}

export function renderPage(report, design = designOf()) {
  const h = headline(report);
  const sb = structuredBudgets(report);
  const cdn = 'https://cdn.jsdelivr.net/npm';
  return `<!DOCTYPE html>
<html lang="en" data-theme-class="${esc(design.themeClass)}" data-theme-key="${esc(design.themeKey)}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Majordomus Memory Benchmark</title>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Manrope:wght@400;500;600;700;800&display=swap">
<script>
{const root=document.documentElement;const mq=matchMedia('(prefers-color-scheme: dark)');
const cls=root.dataset.themeClass;
const sync=()=>{const t=root.dataset.theme;root.classList.toggle(cls,t?t==='dark':mq.matches)};
sync();mq.addEventListener('change',sync);
new MutationObserver(sync).observe(root,{attributes:true,attributeFilter:['data-theme']});}
</script>
<script src="${cdn}/@tailwindcss/browser@${VERSIONS.tailwind}/dist/index.global.js"></script>
<style>${design.surface}</style>
<style>
/* VOICE work: a graphics-desk report of one measurement, finding first
   IDEA an audit report: the figure, the evidence behind it, the method
   PICTURE the score board: every measured adapter beside the published systems
   COLOUR the declared roles: surface, ink, one accent slab behind the key figure, series 1 for Majordomus
   TYPE Manrope throughout
   LAYOUT title and four figures, the board full width, then breakdowns, failures, method */
*{box-sizing:border-box;min-width:0}
body{margin:0;background:var(--mj-bg);color:var(--mj-fg);font:16px/1.55 Manrope,ui-sans-serif,system-ui,sans-serif;overflow-x:clip}
h1{font-size:clamp(28px,4vw,44px);line-height:1.08;letter-spacing:-.02em;text-wrap:balance;margin:0}
.num{font-variant-numeric:tabular-nums;white-space:nowrap}
.key{background:var(--mj-accent-soft);border-color:var(--mj-accent-line);color:var(--mj-fg)}
.key dt,.key p{color:var(--mj-body)}
.scroll,pre{overflow-x:auto}
code{overflow-wrap:anywhere}
.fig{position:relative;min-height:380px}
.fig.tall{min-height:520px}
html{scroll-padding-top:72px}
.fig>.chart{position:absolute;inset:0}
.frame.max{position:fixed;inset:0;z-index:60;border-radius:0;display:flex;flex-direction:column}
.frame.max .fig{flex:1}
@media(max-width:600px){table{font-size:13px}.fig{min-height:320px}}
@media(prefers-reduced-motion:reduce){*{transition:none!important}}
</style>
</head>
<body>
<main class="mx-auto max-w-[1240px] px-4 sm:px-6 py-8 space-y-8">
<header class="space-y-3">
<p class="text-sm text-[var(--mj-muted)]">Memory benchmark on <a class="underline" href="${esc(report.dataset.url)}">${esc(report.dataset.repository)}</a>, methodology ${esc(report.methodology_version)}</p>
<h1>${esc(h.title)}</h1>
<p class="max-w-3xl text-[var(--mj-body)]">${esc(h.finding)}</p>
</header>
<nav x-data class="sticky top-0 z-40 -mx-4 border-b border-[var(--mj-line)] bg-[var(--mj-bg)] px-4 py-2 sm:-mx-6 sm:px-6" aria-label="Sections and suite">
<div class="flex flex-wrap items-center gap-2">
<ul class="mr-auto flex flex-wrap gap-1 text-sm">${SECTIONS.map(([id, name]) => `<li><a href="#${id}" @click.prevent="document.getElementById('${id}').scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })" class="block rounded-lg px-3 py-1.5 hover:bg-[var(--mj-sunken)]" :class="$store.bench.section === '${id}' ? 'bg-[var(--mj-sunken)] font-semibold' : ''" :aria-current="$store.bench.section === '${id}' ? 'true' : null">${esc(name)}</a></li>`).join('')}</ul>
<div class="inline-flex rounded-lg shadow-xs" role="group" aria-label="Suite">
<button type="button" data-suite="end_to_end" @click="$store.bench.setSuite('end_to_end')" :aria-pressed="$store.bench.suite === 'end_to_end'" :class="$store.bench.suite === 'end_to_end' ? 'bg-[var(--mj-accent-fill)] border-[var(--mj-accent-fill)] text-[var(--mj-on-accent)]' : 'border-[var(--mj-line)]'" class="suite rounded-s-lg border px-4 py-2 text-sm font-medium">End-to-end</button>
<button type="button" data-suite="splitwise" @click="$store.bench.setSuite('splitwise')" :aria-pressed="$store.bench.suite === 'splitwise'" :class="$store.bench.suite === 'splitwise' ? 'bg-[var(--mj-accent-fill)] border-[var(--mj-accent-fill)] text-[var(--mj-on-accent)]' : 'border-[var(--mj-line)]'" class="suite rounded-e-lg border px-4 py-2 text-sm font-medium">Splitwise</button>
</div>
</div>
</nav>
<dl class="grid gap-4 grid-cols-[repeat(auto-fit,minmax(14em,1fr))]">
${tiles(h)}
</dl>

<section id="sec-summary" class="space-y-4">
<h2 class="text-2xl font-semibold">The findings in plain words</h2>
<p class="max-w-prose text-[var(--mj-muted)]">Each paragraph is written from the recorded runs, and the figures under it are the ones it states. A figure no run measured reads "not measured".</p>
<div class="grid gap-4 lg:grid-cols-2">
${storyHtml(report)}
</div>
</section>

<div id="sec-scores" class="space-y-2">
<h2 class="text-2xl font-semibold">Scores</h2>
<p class="max-w-prose text-[var(--mj-muted)]">The suite switch at the top applies to every chart below. Blue is Majordomus, violet Majordomus with model-assisted writes (the structured store), green a baseline measured here, grey and hatched a figure xmemory published.</p>
</div>
<section class="frame rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4" id="frame-score" x-data>
<div class="flex flex-wrap items-center gap-3 pb-3">
<h2 class="mr-auto text-xl font-semibold">Every adapter beside the published systems</h2>
<label class="sr-only" for="metric">Metric</label>
<select id="metric" x-model="$store.bench.metric" class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base">
<option value="f1">Compatible micro F1</option>
<option value="accuracy">Accuracy</option>
<option value="strict_accuracy">Strict accuracy</option>
<option value="hallucination_rate">Hallucination rate</option>
</select>
<button type="button" class="maximize rounded-lg border border-[var(--mj-line)] px-3 py-2 text-sm" aria-label="Maximize the chart">Maximize</button>
</div>
<div class="fig"><div class="chart" id="chart-score" role="img" aria-label="Score of every adapter, with the systems xmemory published"></div></div>
<p class="pt-2 text-sm text-[var(--mj-muted)]" id="score-note"></p>
</section>

<div id="sec-budget" class="space-y-2">
<h2 class="text-2xl font-semibold">What the budget buys</h2>
<p class="max-w-prose text-[var(--mj-muted)]">Recall is held to a token budget. Where a scenario's whole history fits, recall hands over all of it and scores like the full history; where it does not, the score is retrieval's.</p>
</div>
<div class="grid gap-6 lg:grid-cols-2">
${chartFrame({ id: 'budget', title: 'Score by budget', aria: 'Score of Majordomus recall and plain BM25 at each token budget, with the full-history ceiling and the published figure', intro: 'Each line is one adapter at budgets of 256, 512 and 1024 tokens. An open marker is a budget where every question fit whole. The dashed line is the full history, the dotted one the figure xmemory published.' })}
${chartFrame({ id: 'rungs', title: 'Why recall picked each record', aria: 'Share of the records Majordomus recall handed over, by the rung that picked them, for each budgeted adapter', intro: 'The records each budgeted Majordomus adapter handed over, by the rung that picked them: fits-budget, bm25, expansion or fill.' })}
${chartFrame({ id: 'halves', title: 'Design and held-out halves', aria: 'Score of every adapter on the design scenarios, the held-out scenarios and every read', intro: 'Where the methodology holds scenarios out of the design, each adapter is drawn on both halves; where it does not, on every read.' })}
${chartFrame({ id: 'forms', title: 'Score by question form', aria: 'Score of every adapter of the current methodology on lookups, counts, aggregates and other question forms', intro: 'The same reads split by the form of the question: a lookup of one recorded fact, a count, an aggregate such as a balance, a yes-or-no question. The form is read from the question text by fixed patterns after the runs; it is a description, not a category of the dataset, and nothing is chosen by it.' })}
${chartFrame({ id: 'structured', title: 'Structured store against recall, by question form', aria: 'Score of the Majordomus structured store and of Majordomus recall of the same build and budget, on each question form and on every read', intro: 'The structured store folds each write into typed records; recall reads the writes as they came. Both run on the same build and hand the model the same budget, so each pair of bars differs only in what was stored. Every form is drawn, losses included.', controls: sb.length ? `<label class="sr-only" for="sbudget">Budget</label><select id="sbudget" x-data x-model.number="$store.bench.sbudget" class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base">${sb.map((b) => `<option value="${b}">${b} tokens</option>`).join('')}</select>` : '' })}
${chartFrame({ id: 'tokens', title: 'What the model read per question', aria: 'Synthesis input tokens per read for every adapter, with its score', intro: 'Input tokens the synthesis model read per question: what the adapter handed over, plus the question and the prompt.' })}
</div>

<div id="sec-breakdown" class="space-y-2">
<h2 class="text-2xl font-semibold">Where the score comes from</h2>
<p class="max-w-prose text-[var(--mj-muted)]">The score split by question category or domain, and the failed reads by why they failed. Click a bar of failures to list them.</p>
</div>
<div class="grid gap-6 lg:grid-cols-2">
<section class="frame rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4" x-data>
<div class="flex flex-wrap items-center gap-3 pb-3">
<h2 class="mr-auto text-xl font-semibold">Where each adapter scores</h2>
<label class="sr-only" for="slice">Breakdown</label>
<select id="slice" x-model="$store.bench.slice" class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base">
<option value="by_category">By question category</option>
<option value="by_domain">By domain</option>
</select>
<button type="button" class="maximize rounded-lg border border-[var(--mj-line)] px-3 py-2 text-sm" aria-label="Maximize the chart">Maximize</button>
</div>
<div class="fig"><div class="chart" id="chart-slice" role="img" aria-label="Metric by category or domain for every adapter"></div></div>
</section>
<section class="frame rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4">
<div class="flex flex-wrap items-center gap-3 pb-3">
<h2 class="mr-auto text-xl font-semibold">Why reads fail</h2>
<button type="button" class="maximize rounded-lg border border-[var(--mj-line)] px-3 py-2 text-sm" aria-label="Maximize the chart">Maximize</button>
</div>
<div class="fig"><div class="chart" id="chart-taxonomy" role="img" aria-label="Failed reads of every adapter by failure class"></div></div>
</section>
</div>

<section id="sec-cost" class="frame rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4">
<div class="flex flex-wrap items-center gap-3 pb-3">
<h2 class="mr-auto text-xl font-semibold">What a correct answer costs, and how long a read takes</h2>
<button type="button" class="maximize rounded-lg border border-[var(--mj-line)] px-3 py-2 text-sm" aria-label="Maximize the chart">Maximize</button>
</div>
<div class="fig"><div class="chart" id="chart-tradeoff" role="img" aria-label="Cost per correct answer against p95 read latency, dot size by score"></div></div>
</section>

<section id="sec-failures" class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4">
<div class="flex flex-wrap items-end gap-3 pb-3">
<h2 class="mr-auto text-xl font-semibold">Failed reads, replayable</h2>
<div class="min-w-0 max-w-full"><label for="f-adapter" class="block text-sm text-[var(--mj-muted)]">Adapter</label>
<select id="f-adapter" class="max-w-full rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base"></select></div>
<div class="min-w-0 max-w-full"><label for="f-class" class="block text-sm text-[var(--mj-muted)]">Class</label>
<select id="f-class" class="max-w-full rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base"></select></div>
<div><label for="f-q" class="block text-sm text-[var(--mj-muted)]">Search</label>
<input id="f-q" type="search" class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base" placeholder="query, label, answer"></div>
</div>
<p class="pb-2 text-sm text-[var(--mj-muted)]" id="f-count"></p>
<div class="scroll"><table class="w-full text-sm">
<thead><tr class="border-b border-[var(--mj-line)] text-left"><th class="py-2 pr-3">read</th><th class="py-2 pr-3">class</th><th class="py-2 pr-3">question</th><th class="py-2 pr-3">label</th><th class="py-2 pr-3">answer</th><th class="py-2 text-right">exact</th></tr></thead>
<tbody id="f-rows"></tbody></table></div>
</section>

<div id="sec-differences" class="space-y-2">
<h2 class="text-2xl font-semibold">Which differences are measured, and which are noise</h2>
<p class="max-w-prose text-[var(--mj-muted)]">Two adapters differ only where the interval of their paired difference excludes zero. The chart draws every comparison of the suite; the table states them.</p>
</div>
${chartFrame({ id: 'forest', title: 'Paired differences with their intervals', aria: 'Every paired difference of the suite, A minus B, with its interval and the zero line', intro: 'A minus B on the reads both answered, with its interval. Blue: A measured higher; red: A measured lower; grey: the interval crosses zero, no measured difference. Against a baseline, A is always the Majordomus side.', tall: true, controls: '<label class="sr-only" for="forest">Comparisons</label><select id="forest" x-data x-model="$store.bench.forest" class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base"><option value="rivals">Majordomus against a baseline</option><option value="all">Every comparison</option></select>' })}
<section class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4">
<h3 class="pb-2 text-lg font-semibold">Every paired comparison</h3>
${pairedTable(report)}
</section>

<section id="sec-method" class="grid gap-6 lg:grid-cols-2">
<div class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4 space-y-4">
<h2 class="text-xl font-semibold">Published by xmemory, not reproduced here</h2>
${publishedTables(report)}
</div>
<div class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4 space-y-4">
<h2 class="text-xl font-semibold">How this was measured</h2>
<div class="scroll"><table class="w-full text-sm"><tbody>${provenance(report)}</tbody></table></div>
<div class="flex items-center justify-between"><h3 class="font-semibold">Reproduce</h3>
<button type="button" id="copy" class="rounded-lg bg-[var(--mj-accent-fill)] px-3 py-2 text-sm font-medium text-[var(--mj-on-accent)] hover:bg-[var(--mj-accent-strong)]">Copy</button></div>
<pre class="rounded-lg bg-[var(--mj-sunken)] p-3 text-sm"><code id="repro">${esc(reproduce(report))}</code></pre>
<p class="text-sm text-[var(--mj-muted)]">The judge model behind xmemory's bundles is not published; the judge here is ${esc(report.results[0]?.llm.judge_model ?? 'not recorded')}. Extraction is not run: Majordomus has no capability that extracts a document into a schema.</p>
</div>
</section>

<section class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4" id="glossary">
<h2 class="pb-2 text-xl font-semibold">What the words on this page mean</h2>
${glossaryHtml()}
</section>
</main>

<div id="drawer" class="fixed top-0 right-0 z-70 h-screen w-full max-w-xl overflow-y-auto bg-[var(--mj-raised)] p-5 shadow-lg transition-transform translate-x-full" tabindex="-1" aria-labelledby="drawer-title" role="dialog">
<div class="flex items-start justify-between gap-3"><h2 id="drawer-title" class="text-lg font-semibold"></h2>
<button type="button" id="drawer-close" class="rounded-lg px-3 py-2 text-sm border border-[var(--mj-line)]" aria-label="Close">Close</button></div>
<dl id="drawer-body" class="mt-4 space-y-3 text-sm"></dl>
</div>

<script type="application/json" id="bench-data">${pageData(report)}</script>
<script src="${cdn}/echarts@${VERSIONS.echarts}/dist/echarts.min.js"></script>
<script src="${cdn}/flowbite@${VERSIONS.flowbite}/dist/flowbite.min.js"></script>
<script>${CLIENT}</script>
<script defer src="${cdn}/alpinejs@${VERSIONS.alpinejs}/dist/cdn.min.js"></script>
</body>
</html>
`;
}

// The browser half. A plain string, so that it holds no template interpolation.
const CLIENT = String.raw`
{
const D = JSON.parse(document.getElementById('bench-data').textContent);
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'})[c]);
const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
// a custom property holds light-dark(...) unresolved; a probe's computed colour resolves it
const probe = document.createElement('i');
probe.hidden = true;
document.body.appendChild(probe);
const css = (v) => { probe.style.color = 'var(' + v + ')'; return getComputedStyle(probe).color; };
const kindColour = (t, kind) => (kind === 'majordomus' ? t.pal[0] : kind === 'majordomus-assisted' ? t.pal[3] : t.pal[2]);
const theme = () => ({ ink: css('--mj-fg'), muted: css('--mj-muted'), grid: css('--mj-line'), bg: css('--mj-bg'),
  sunken: css('--mj-sunken'), pal: [1, 2, 3, 4, 5, 6, 7, 8].map((n) => css('--mj-series-' + n)) });
const METRIC = { f1: 'Compatible micro F1', accuracy: 'Accuracy', strict_accuracy: 'Strict accuracy', hallucination_rate: 'Hallucination rate' };
// the view's state: suite, metric, breakdown and comparisons live in an Alpine store that the
// controls bind to; the failure filters are this script's own
const st = { suite: location.hash === '#splitwise' ? 'splitwise' : 'end_to_end', metric: null, slice: 'by_category', forest: 'rivals', sbudget: null, adapter: null, cls: '', q: '' };
st.metric = D.primary[st.suite];
const kindOf = new Map(D.results.map((r) => [r.adapter.name, r.adapter.kind]));

// one door: the only echarts.init on the page
const charts = {};
function ecInit(id) {
  const el = document.getElementById(id);
  if (!el || el.clientWidth === 0) return null;
  if (!charts[id]) {
    const c = echarts.init(el, null, { renderer: 'canvas' });
    const set = c.setOption.bind(c);
    c.setOption = (opt) => set(Object.assign({
      animationDuration: reduced ? 0 : 850, animationEasing: 'cubicOut',
      animationDurationUpdate: reduced ? 0 : 380,
      animationDelay: (i) => (reduced ? 0 : Math.min(i * 14, 420)),
      aria: { enabled: true, label: { description: el.getAttribute('aria-label') } },
      textStyle: { fontFamily: 'Manrope, ui-sans-serif, system-ui, sans-serif', fontSize: 13 },
    }, opt), true);
    const ro = new ResizeObserver(() => c.resize());
    ro.observe(el);
    charts[id] = c;
  }
  return charts[id];
}

const rows = () => D.results.filter((r) => r.suite === st.suite);
// accuracy over every read, an errored read counted wrong, as the glossary defines it
const value = (r, m) => (m === 'f1' ? r.f1.mean : m === 'accuracy' ? r.accuracy_all_reads.mean : r.pooled[m]);
const spread = (r, m) => (m === 'f1' ? r.f1.stddev : m === 'accuracy' ? r.accuracy.stddev : null);
const sliceValue = (s, m) => (m === 'f1' ? s.micro.f1 : s[m]);
const fmt = (x) => (x * 100).toFixed(2) + '\u00a0%';
function publishedRows() {
  if (st.metric !== D.primary[st.suite]) return [];
  const t = D.published.find((p) => (st.suite === 'end_to_end' ? p.columns.includes('f1') : p.columns.length === 1 && p.columns[0] === 'accuracy'));
  return t ? t.rows.map((r) => ({ name: r.system + ' (published)', v: r[st.metric] / 100 })) : [];
}

function renderScore() {
  const c = ecInit('chart-score'); if (!c) return;
  const t = theme();
  const measured = rows().map((r) => ({ name: r.adapter.name, v: value(r, st.metric), sd: spread(r, st.metric), kind: r.adapter.kind, runs: r.run_count }));
  const all = measured.map((m) => Object.assign({ pub: false }, m)).concat(publishedRows().map((p) => Object.assign({ pub: true }, p)));
  all.sort((a, b) => a.v - b.v);
  const colour = (d) => (d.pub ? t.muted : kindColour(t, d.kind));
  c.setOption({
    grid: { left: 8, right: 120, top: 8, bottom: 28, containLabel: true },
    xAxis: { type: 'value', min: 0, max: 1, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', data: all.map((d) => d.name), axisLabel: { color: t.ink }, axisLine: { lineStyle: { color: t.grid } } },
    tooltip: { trigger: 'item', formatter: (p) => { const d = all[p.dataIndex]; return esc(d.name) + '<br>' + fmt(d.v) + (d.sd != null ? ' ± ' + (d.sd * 100).toFixed(2) + ' pt over ' + d.runs + ' runs' : d.pub ? '<br>reported by xmemory, not reproduced' : ''); } },
    series: [{ type: 'bar', barMaxWidth: 22,
      data: all.map((d) => ({ value: d.v, itemStyle: { color: colour(d), decal: d.pub ? { symbol: 'rect', dashArrayX: [1, 0], dashArrayY: [2, 4], rotation: -0.7, color: t.bg } : null } })),
      label: { show: true, position: 'right', color: t.ink, formatter: (p) => { const d = all[p.dataIndex]; return fmt(d.v) + (d.sd != null && d.runs > 1 ? ' ± ' + (d.sd * 100).toFixed(2) : ''); } } }],
  });
  c.off('click');
  c.on('click', (p) => { const d = all[p.dataIndex]; if (!d.pub) { st.adapter = d.name; renderFailures(); $('#f-rows').scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'center' }); } });
  $('#score-note').textContent = st.metric === D.primary[st.suite]
    ? 'Blue: Majordomus adapters. Violet: Majordomus with model-assisted writes. Green: baselines measured here. Grey, hatched: results xmemory published, not reproduced here. Click a measured bar to list its failed reads.'
    : METRIC[st.metric] + ' is measured here only; xmemory published no comparable figure, so no published bar is drawn.';
}

function renderSlice() {
  const c = ecInit('chart-slice'); if (!c) return;
  const t = theme();
  const rs = rows();
  const keys = [...new Set(rs.flatMap((r) => Object.keys(r[st.slice] || {})))].sort();
  const data = [];
  rs.forEach((r, y) => keys.forEach((k, x) => { const s = r[st.slice][k]; if (s) data.push([x, y, sliceValue(s, st.metric), s.reads]); }));
  const bad = st.metric === 'hallucination_rate';
  c.setOption({
    grid: { left: 8, right: 8, top: 8, bottom: 64, containLabel: true },
    xAxis: { type: 'category', data: keys.map((k) => k.replace(/_/g, ' ')), axisLabel: { color: t.ink, interval: 0, rotate: keys.length > 4 ? 30 : 0 }, splitArea: { show: false } },
    yAxis: { type: 'category', data: rs.map((r) => r.adapter.name), axisLabel: { color: t.ink } },
    visualMap: { min: 0, max: 1, show: false, inRange: { color: [t.sunken, bad ? t.pal[7] : t.pal[0]] } },
    tooltip: { formatter: (p) => esc(rs[p.value[1]].adapter.name) + '<br>' + esc(keys[p.value[0]]) + ': ' + fmt(p.value[2]) + ' over ' + p.value[3] + ' reads' },
    series: [{ type: 'heatmap', data, label: { show: true, formatter: (p) => Math.round(p.value[2] * 100), color: t.ink, textBorderColor: t.bg, textBorderWidth: 3 } }],
  });
}

function renderTaxonomy() {
  const c = ecInit('chart-taxonomy'); if (!c) return;
  const t = theme();
  const rs = rows();
  const classes = [...new Set(rs.flatMap((r) => Object.keys(r.taxonomy)))].sort();
  c.setOption({
    grid: { left: 8, right: 16, top: 40, bottom: 8, containLabel: true },
    legend: { top: 0, type: 'scroll', textStyle: { color: t.ink } },
    color: t.pal,
    xAxis: { type: 'value', axisLabel: { color: t.muted }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', data: rs.map((r) => r.adapter.name), axisLabel: { color: t.ink } },
    tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' } },
    series: classes.map((k) => ({ name: k.replace(/_/g, ' '), type: 'bar', stack: 'all', data: rs.map((r) => r.taxonomy[k] || 0) })),
  });
  c.off('click');
  c.on('click', (p) => { st.adapter = rs[p.dataIndex].adapter.name; st.cls = classes[p.seriesIndex]; renderFailures(); });
}

function renderTradeoff() {
  const c = ecInit('chart-tradeoff'); if (!c) return;
  const t = theme();
  const rs = rows().filter((r) => r.cost.per_correct_answer_usd != null);
  c.setOption({
    grid: { left: 16, right: 140, top: 16, bottom: 40, containLabel: true },
    xAxis: { type: 'log', name: 'read latency p95 (ms, log)', nameLocation: 'middle', nameGap: 28, nameTextStyle: { color: t.muted }, axisLabel: { color: t.muted }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'value', name: 'USD per correct answer', nameTextStyle: { color: t.muted }, axisLabel: { color: t.muted, formatter: (v) => '$' + v.toFixed(3) }, splitLine: { lineStyle: { color: t.grid } } },
    tooltip: { formatter: (p) => { const r = rs[p.dataIndex]; return esc(r.adapter.name) + '<br>' + METRIC[D.primary[st.suite]] + ' ' + fmt(value(r, D.primary[st.suite])) + '<br>p95 ' + Math.round(r.latency.read_end_to_end.p95_ms) + ' ms<br>$' + r.cost.per_correct_answer_usd.toFixed(4) + ' per correct answer'; } },
    series: [{ type: 'scatter',
      data: rs.map((r) => ({ value: [Math.max(1, r.latency.read_end_to_end.p95_ms), r.cost.per_correct_answer_usd], symbolSize: 10 + 30 * value(r, D.primary[st.suite]), itemStyle: { color: kindColour(t, r.adapter.kind) } })),
      label: { show: true, position: 'right', color: t.ink, formatter: (p) => rs[p.dataIndex].adapter.name } }],
  });
}

const isWhole = (p) => p.fits != null && p.fits >= 0.99;
function renderBudget() {
  const c = ecInit('chart-budget'); if (!c) return;
  const t = theme();
  const cv = D.curves[st.suite];
  const order = cv.series.map((s) => s.kind.startsWith('majordomus'));
  let mi = 0, bi = 0;
  const colours = order.map((m) => (m ? t.pal[[0, 6, 4, 7][mi++ % 4]] : t.pal[[2, 3, 5][bi++ % 3]]));
  const marks = [];
  if (cv.ceiling != null) marks.push({ yAxis: cv.ceiling, name: cv.ceiling_label, lineStyle: { type: 'dashed', color: t.ink }, label: { formatter: cv.ceiling_label + ' ' + fmt(cv.ceiling), color: t.ink, position: 'insideEndTop' } });
  if (cv.published != null) marks.push({ yAxis: cv.published, name: 'xmemory (published)', lineStyle: { type: 'dotted', color: t.muted }, label: { formatter: 'xmemory reported ' + fmt(cv.published) + ', not reproduced', color: t.muted, position: 'insideStartTop' } });
  const series = cv.series.map((s, i) => ({ name: s.name, type: 'line', symbolSize: 10,
    lineStyle: { width: order[i] ? 3 : 2, type: order[i] ? 'solid' : 'dashed', color: colours[i] },
    itemStyle: { color: colours[i] },
    data: s.points.map((p) => ({ value: [String(p.budget), p.value], symbol: isWhole(p) ? 'emptyCircle' : 'circle', p })),
    markLine: i === 0 ? { symbol: 'none', silent: true, data: marks } : undefined }));
  if (!series.length) series.push({ name: 'no budgeted run', type: 'line', data: [], markLine: { symbol: 'none', silent: true, data: marks } });
  c.setOption({
    grid: { left: 8, right: 24, top: 48, bottom: 36, containLabel: true },
    legend: { top: 0, type: 'scroll', textStyle: { color: t.ink } },
    xAxis: { type: 'category', data: cv.budgets.map(String), name: 'budget (tokens)', nameLocation: 'middle', nameGap: 26, nameTextStyle: { color: t.muted }, axisLabel: { color: t.ink }, axisLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'value', min: 0, max: 1, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } },
    tooltip: { trigger: 'item', formatter: (q) => { const p = q.data.p; return esc(p.label) + '<br>' + METRIC[cv.metric] + ' ' + fmt(p.value) + ' over ' + p.runs + ' run(s)' + (p.fits != null ? '<br>' + Math.round(p.fits * 100) + ' % of the questions fit whole' + (isWhole(p) ? ': the whole history, so this point measures synthesis' : '') : '') + (p.used != null ? '<br>' + Math.round(p.used) + ' tokens handed over on average' : ''); } },
    series,
  });
  $('#budget-note').textContent = cv.series.length ? '' : 'Not measured: no budgeted adapter ran on this suite.';
}

const RUNGS = ['fits-budget', 'bm25', 'expansion', 'fill'];
function renderRungs() {
  const c = ecInit('chart-rungs'); if (!c) return;
  const t = theme();
  const rs = rows().filter((r) => r.adapter.kind.startsWith('majordomus') && r.budget && Object.keys(r.budget.rungs || {}).length)
    .sort((a, b) => a.budget.tokens - b.budget.tokens || (a.adapter.name < b.adapter.name ? -1 : 1));
  const total = (r) => RUNGS.reduce((n, k) => n + (r.budget.rungs[k] || 0), 0);
  c.setOption({
    grid: { left: 8, right: 16, top: 40, bottom: 28, containLabel: true },
    legend: { top: 0, textStyle: { color: t.ink } },
    xAxis: { type: 'value', min: 0, max: 1, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', data: rs.map((r) => r.adapter.name), axisLabel: { color: t.ink } },
    tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' }, valueFormatter: (v) => fmt(v) },
    series: RUNGS.map((k, i) => ({ name: k, type: 'bar', stack: 'rungs', itemStyle: { color: t.pal[[1, 0, 4, 3][i]] }, data: rs.map((r) => (total(r) ? (r.budget.rungs[k] || 0) / total(r) : 0)) })),
  });
  $('#rungs-note').textContent = rs.length ? rs.map((r) => r.adapter.name + ': ' + total(r) + ' records over ' + r.pooled.reads + ' reads').join('; ') : 'Not measured: no budgeted Majordomus adapter ran on this suite.';
}

function renderHalves() {
  const c = ecInit('chart-halves'); if (!c) return;
  const t = theme();
  const key = D.primary[st.suite];
  const rs = rows().slice().sort((a, b) => value(a, key) - value(b, key));
  const part = (r, n) => { const p = (r.partitions || []).find((x) => x.name === n); return p ? (key === 'f1' ? p.f1 && p.f1.mean : p.accuracy_all_reads.mean) : null; };
  const split = rs.some((r) => (r.partitions || []).length);
  const defs = split ? [['design', 'design', t.pal[6]], ['held_out', 'held out', t.pal[0]]] : [];
  const series = defs.map(([n, name, colour]) => ({ name, type: 'bar', barMaxWidth: 14, itemStyle: { color: colour }, data: rs.map((r) => part(r, n)) }));
  series.push({ name: 'every read', type: 'bar', barMaxWidth: 14, itemStyle: { color: t.pal[2] }, data: rs.map((r) => value(r, key)) });
  c.setOption({
    grid: { left: 8, right: 16, top: 40, bottom: 28, containLabel: true },
    legend: { top: 0, textStyle: { color: t.ink } },
    xAxis: { type: 'value', min: 0, max: 1, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', data: rs.map((r) => r.adapter.name), axisLabel: { color: t.ink } },
    tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' }, valueFormatter: (v) => (v == null ? 'not measured' : fmt(v)) },
    series,
  });
  $('#halves-note').textContent = split ? '' : 'No half is held out on this suite under the recorded methodology: every read is one bar.';
}

const FORMS = ['lookup', 'count', 'aggregate', 'yes-no', 'other'];
function renderForms() {
  const c = ecInit('chart-forms'); if (!c) return;
  const t = theme();
  const key = D.primary[st.suite];
  const score = (a) => (key === 'f1' ? a.micro.f1 : a.accuracy_all_reads);
  const rs = rows().filter((r) => r.by_form && Object.keys(r.by_form).length && r.methodology_version === D.version)
    .sort((a, b) => value(a, key) - value(b, key));
  const forms = FORMS.filter((f) => rs.some((r) => r.by_form[f]));
  c.setOption({
    grid: { left: 8, right: 16, top: 40, bottom: 28, containLabel: true },
    legend: { top: 0, textStyle: { color: t.ink } },
    xAxis: { type: 'value', min: 0, max: 1, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', data: rs.map((r) => r.adapter.name), axisLabel: { color: t.ink } },
    tooltip: { trigger: 'item', formatter: (p) => p.seriesName + ' · ' + p.name + ': ' + (p.value == null ? 'not measured' : fmt(p.value)) + (p.data && p.data.reads ? ' over ' + p.data.reads + ' reads' : '') },
    series: forms.map((f, i) => ({ name: f, type: 'bar', barMaxWidth: 12, itemStyle: { color: t.pal[[0, 1, 7, 2, 6][FORMS.indexOf(f)]] },
      data: rs.map((r) => (r.by_form[f] ? { value: score(r.by_form[f]), reads: r.by_form[f].reads } : { value: null })) })),
  });
  $('#forms-note').textContent = rs.length ? '' : 'Not measured: no result of methodology version ' + D.version + ' on this suite carries a question-form breakdown.';
}

// each structured-store result of the stated version beside recall of the same build and budget
function structuredPairs() {
  const rs = rows().filter((r) => r.methodology_version === D.version && r.budget && r.budget.tokens);
  return rs.filter((r) => /^majordomus-structured-\d+$/.test(r.adapter.id))
    .map((s) => ({ s, r: rs.find((x) => x.adapter.id === 'majordomus-recall-' + s.budget.tokens && x.build === s.build) || null }))
    .filter((p) => p.r).sort((a, b) => a.s.budget.tokens - b.s.budget.tokens);
}
function renderStructured() {
  const c = ecInit('chart-structured'); if (!c) return;
  const t = theme();
  const key = D.primary[st.suite];
  const pairs = structuredPairs();
  const pair = pairs.find((p) => p.s.budget.tokens === st.sbudget) || pairs[0] || null;
  if (!pair) {
    c.clear();
    $('#structured-note').textContent = 'Not measured: no structured-store result of methodology version ' + D.version + ' on this suite has recall of the same build and budget beside it.';
    return;
  }
  const score = (a) => (key === 'f1' ? a.micro.f1 : a.accuracy_all_reads);
  const forms = FORMS.filter((f) => pair.s.by_form && pair.r.by_form && pair.s.by_form[f] && pair.r.by_form[f]);
  const cats = forms.concat(['every read']);
  const at = (r) => forms.map((f) => ({ value: score(r.by_form[f]), reads: r.by_form[f].reads })).concat([{ value: value(r, key), reads: r.pooled.reads }]);
  const bar = (r, name, colour) => ({ name, type: 'bar', barMaxWidth: 18, itemStyle: { color: colour },
    label: { show: true, position: 'right', color: t.ink, formatter: (p) => (p.value == null ? '' : Math.round(p.value * 100) + ' %') }, data: at(r) });
  c.setOption({
    grid: { left: 8, right: 48, top: 40, bottom: 28, containLabel: true },
    legend: { top: 0, textStyle: { color: t.ink } },
    xAxis: { type: 'value', min: 0, max: 1, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', inverse: true, data: cats, axisLabel: { color: t.ink } },
    tooltip: { trigger: 'item', formatter: (p) => esc(p.seriesName) + ' · ' + esc(p.name) + ': ' + fmt(p.value) + ' over ' + p.data.reads + ' reads' },
    series: [bar(pair.s, pair.s.adapter.name, kindColour(t, pair.s.adapter.kind)), bar(pair.r, pair.r.adapter.name, kindColour(t, pair.r.adapter.kind))],
  }, true);
  const m = D.paired.find((x) => x.suite === st.suite && [x.a, x.b].includes(pair.s.adapter.name) && [x.a, x.b].includes(pair.r.adapter.name));
  const d = m && m[key];
  const sign = d && m.a === pair.s.adapter.name ? 1 : -1;
  const pp = (v) => (v >= 0 ? '+' : '\u2212') + Math.abs(v * 100).toFixed(2) + ' pp';
  const paired = !d ? 'No paired comparison of the two was recorded.'
    : !d.ci ? 'Paired, structured minus recall: ' + pp(sign * d.difference) + ', no interval could be drawn.'
    : 'Paired, structured minus recall: ' + pp(sign * d.difference) + ' [' + pp(sign * (sign > 0 ? d.ci[0] : d.ci[1])) + ', ' + pp(sign * (sign > 0 ? d.ci[1] : d.ci[0])) + ']: ' + (d.excludes_zero ? (sign * d.difference > 0 ? 'the structured store measurably higher.' : 'the structured store measurably lower.') : 'no measured difference.');
  $('#structured-note').textContent = pair.s.budget.tokens + ' tokens, build ' + (pair.s.build || 'not recorded') + '. ' + forms.map((f) => f + ': ' + fmt(score(pair.s.by_form[f])) + ' against ' + fmt(score(pair.r.by_form[f]))).join('; ') + (forms.length ? '. ' : '') + paired;
}

function renderTokens() {
  const c = ecInit('chart-tokens'); if (!c) return;
  const t = theme();
  const key = D.primary[st.suite];
  const rs = rows().filter((r) => r.tokens && r.tokens.synthesis_input_per_read != null)
    .sort((a, b) => a.tokens.synthesis_input_per_read - b.tokens.synthesis_input_per_read);
  c.setOption({
    grid: { left: 8, right: 120, top: 8, bottom: 28, containLabel: true },
    xAxis: { type: 'value', axisLabel: { color: t.muted }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', data: rs.map((r) => r.adapter.name), axisLabel: { color: t.ink } },
    tooltip: { trigger: 'item', formatter: (q) => { const r = rs[q.dataIndex]; return esc(r.adapter.name) + '<br>' + Math.round(r.tokens.synthesis_input_per_read) + ' input tokens per read, ' + r.tokens.memories_per_read.toFixed(1) + ' memories<br>' + METRIC[key] + ' ' + fmt(value(r, key)); } },
    series: [{ type: 'bar', barMaxWidth: 18, data: rs.map((r) => ({ value: r.tokens.synthesis_input_per_read, itemStyle: { color: kindColour(t, r.adapter.kind) } })),
      label: { show: true, position: 'right', color: t.ink, formatter: (q) => Math.round(q.value) + ' · ' + fmt(value(rs[q.dataIndex], key)) } }],
  });
}

function renderForest() {
  const c = ecInit('chart-forest'); if (!c) return;
  const t = theme();
  const key = D.primary[st.suite];
  // native and model-assisted Majordomus are one side; a comparison between them is not against a baseline
  const maj = (n) => String(kindOf.get(n) ?? kindOf.get(n.replace(/ \(v[\d?]+\)$/, '')) ?? '').startsWith('majordomus');
  const tokensOf = (l) => { const r = D.results.find((x) => x.adapter.name === l); return r && r.budget ? r.budget.tokens : null; };
  const unequal = (a, b) => (tokensOf(a) === tokensOf(b) ? '' : 'unequal budgets, ' + [tokensOf(a), tokensOf(b)].map((n) => (n == null ? 'no budget' : n + ' tokens')).join(' and '));
  const metric = key === 'f1' ? 'micro F1' : 'accuracy';
  const cs = D.paired.filter((x) => x.suite === st.suite && x[key] && (st.forest === 'all' || maj(x.a) !== maj(x.b)))
    .map((x) => { const tag = (l) => (/ \(v[\d?]+\)$/.test(l) ? l : l + ' (v' + x.methodology_version + ')'); return x.methodology_version != null && x.methodology_version !== D.version ? Object.assign({}, x, { a: tag(x.a), b: tag(x.b) }) : x; })
    .map((x) => Object.assign(maj(x.b) && !maj(x.a) ? { a: x.b, b: x.a, m: { difference: -x[key].difference, ci: x[key].ci && [-x[key].ci[1], -x[key].ci[0]], excludes_zero: x[key].excludes_zero }, n: x.reads } : { a: x.a, b: x.b, m: x[key], n: x.reads }, { v: x.methodology_version == null ? D.version : x.methodology_version, u: unequal(x.a, x.b) }))
    .sort((p, q) => p.m.difference - q.m.difference);
  const fig = document.getElementById('chart-forest').parentElement;
  fig.style.minHeight = Math.max(520, cs.length * 24 + 80) + 'px';
  const colour = (p) => (!(p.m.ci && p.m.excludes_zero) ? t.muted : p.m.difference > 0 ? t.pal[0] : t.pal[7]);
  const lim = Math.max(0.05, ...cs.map((p) => Math.max(Math.abs((p.m.ci || [p.m.difference])[0]), Math.abs((p.m.ci || [0, p.m.difference])[1] ?? p.m.difference))));
  c.resize();
  c.setOption({
    grid: { left: 8, right: 24, top: 8, bottom: 32, containLabel: true },
    xAxis: { type: 'value', min: -lim, max: lim, axisLabel: { color: t.muted, formatter: (v) => (v > 0 ? '+' : '') + Math.round(v * 100) + ' pp' }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', data: cs.map((p) => p.a + ' − ' + p.b), axisLabel: { color: t.ink, fontSize: 11 } },
    tooltip: { trigger: 'item', formatter: (q) => { const p = cs[q.dataIndex]; const pp = (v) => (v >= 0 ? '+' : '−') + Math.abs(v * 100).toFixed(2) + ' pp'; return esc(p.a) + ' − ' + esc(p.b) + '<br>' + pp(p.m.difference) + (p.m.ci ? ' [' + pp(p.m.ci[0]) + ', ' + pp(p.m.ci[1]) + ']' : '') + ' over ' + p.n + ' reads<br>' + (p.m.ci && p.m.excludes_zero ? 'a measured difference in ' + metric : 'no measured difference in ' + metric) + (p.u ? '<br>' + p.u : ''); } },
    series: [
      { type: 'custom', silent: true, data: cs.map((p, i) => [i, p.m.ci ? p.m.ci[0] : p.m.difference, p.m.ci ? p.m.ci[1] : p.m.difference]),
        renderItem: (params, api) => { const y = api.coord([0, api.value(0)])[1]; const x0 = api.coord([api.value(1), 0])[0]; const x1 = api.coord([api.value(2), 0])[0]; const s = { stroke: colour(cs[params.dataIndex]), lineWidth: 2 };
          return { type: 'group', children: [{ type: 'line', shape: { x1: x0, y1: y, x2: x1, y2: y }, style: s }, { type: 'line', shape: { x1: x0, y1: y - 5, x2: x0, y2: y + 5 }, style: s }, { type: 'line', shape: { x1: x1, y1: y - 5, x2: x1, y2: y + 5 }, style: s }] }; } },
      { type: 'scatter', symbolSize: 9, data: cs.map((p, i) => ({ value: [p.m.difference, i], itemStyle: { color: colour(p) } })),
        markLine: { symbol: 'none', silent: true, lineStyle: { color: t.ink }, label: { show: false }, data: [{ xAxis: 0 }] } },
    ],
  });
  // counted per methodology version, the stated one first, never pooled across versions
  const versions = [...new Set(cs.map((p) => p.v))].sort((x, y) => (x === D.version ? -1 : y === D.version ? 1 : y - x));
  const tally = (ver) => { const vs = cs.filter((p) => p.v === ver); const m = vs.filter((p) => p.m.ci && p.m.excludes_zero); return 'version ' + ver + ': ' + vs.length + ' comparisons, ' + m.length + ' measured, ' + m.filter((p) => p.m.difference > 0).length + ' with A higher and ' + m.filter((p) => p.m.difference < 0).length + ' with A lower'; };
  $('#forest-note').textContent = cs.length ? 'In ' + metric + ', the suite\'s primary metric. ' + versions.map(tally).join('; ') + '. ' + cs.filter((p) => p.u).length + ' compare unequal budgets.' : 'No paired comparison on this suite.';
}

function renderFailures() {
  const rs = rows();
  if (!st.adapter || !rs.some((r) => r.adapter.name === st.adapter)) {
    const m = rs.filter((r) => r.adapter.kind === 'majordomus').sort((a, b) => value(b, D.primary[st.suite]) - value(a, D.primary[st.suite]))[0];
    st.adapter = (m || rs[0] || { adapter: { name: '' } }).adapter.name;
  }
  const r = rs.find((x) => x.adapter.name === st.adapter);
  $('#f-adapter').innerHTML = rs.map((x) => '<option' + (x.adapter.name === st.adapter ? ' selected' : '') + '>' + esc(x.adapter.name) + '</option>').join('');
  const classes = r ? Object.keys(r.taxonomy).sort() : [];
  if (!classes.includes(st.cls)) st.cls = '';
  $('#f-class').innerHTML = '<option value="">every class</option>' + classes.map((k) => '<option value="' + esc(k) + '"' + (k === st.cls ? ' selected' : '') + '>' + esc(k.replace(/_/g, ' ')) + ' (' + r.taxonomy[k] + ')</option>').join('');
  const q = st.q.toLowerCase();
  const list = (r ? r.failures : []).filter((f) => (!st.cls || f.class === st.cls) && (!q || [f.query, f.label, f.prediction].join(' ').toLowerCase().includes(q)));
  $('#f-count').textContent = list.length + ' of ' + (r ? r.failures.length : 0) + ' failed reads (failed in at least half the runs) for ' + st.adapter;
  $('#f-rows').innerHTML = list.slice(0, 300).map((f, i) => '<tr class="border-b border-[var(--mj-line)] cursor-pointer hover:bg-[var(--mj-sunken)]" data-i="' + i + '" tabindex="0"><td class="py-2 pr-3 num">' + esc(f.read) + '</td><td class="py-2 pr-3">' + esc(f.class.replace(/_/g, ' ')) + '</td><td class="py-2 pr-3">' + esc(f.query) + '</td><td class="py-2 pr-3">' + esc(f.label) + '</td><td class="py-2 pr-3">' + (f.prediction ? esc(f.prediction) : '<em>empty</em>') + '</td><td class="py-2 text-right num">' + Math.round(f.exact_rate * 100) + ' %</td></tr>').join('');
  $('#f-rows').onclick = (e) => { const tr = e.target.closest('tr'); if (tr) openDrawer(list[+tr.dataset.i]); };
  $('#f-rows').onkeydown = (e) => { const tr = e.target.closest('tr'); if (tr && e.key === 'Enter') openDrawer(list[+tr.dataset.i]); };
}

let drawer = null;
let opener = null;
function openDrawer(f) {
  opener = document.activeElement;
  $('#drawer-title').textContent = st.adapter + ' · ' + f.read;
  const items = [['Question', f.query], ['Label', f.label], ['Answer', f.prediction || 'empty'], ['Class', f.class.replace(/_/g, ' ')], ['Categories', (f.categories || []).join(', ')], ['Writes handed over', (f.memories || []).length ? f.memories.join(', ') : 'none'], ['Hallucinated', f.hallucinated ? 'yes' : 'no'], ['Exact in runs', Math.round(f.exact_rate * 100) + ' %'], ['Error', f.error || 'none'], ['Replay', 'scripts/memory-bench.mjs run --suite ' + st.suite + ' --adapter ' + ((rows().find((r) => r.adapter.name === st.adapter) || { adapter: {} }).adapter.id || st.adapter) + ' --only ' + f.read.split('#')[0] + ' --runs 1 --out "$TMPDIR/memory-bench-replay"']];
  $('#drawer-body').innerHTML = items.map(([k, v]) => '<div><dt class="text-[var(--mj-muted)]">' + esc(k) + '</dt><dd class="font-medium"><code>' + esc(v) + '</code></dd></div>').join('');
  if (window.Drawer && !drawer) drawer = new window.Drawer($('#drawer'), { placement: 'right', backdrop: true, onHide: () => opener && opener.focus() });
  if (drawer) drawer.show(); else $('#drawer').classList.remove('translate-x-full');
  $('#drawer-close').focus();
}
$('#drawer-close').onclick = () => { if (drawer) drawer.hide(); else { $('#drawer').classList.add('translate-x-full'); if (opener) opener.focus(); } };

const CHARTS = [renderScore, renderSlice, renderTaxonomy, renderTradeoff, renderBudget, renderRungs, renderHalves, renderForms, renderStructured, renderTokens, renderForest];
function renderCharts() { CHARTS.forEach((f) => f()); }
function renderAll() { renderCharts(); renderFailures(); }
let pending = null;
const schedule = () => { clearTimeout(pending); pending = setTimeout(renderAll, 30); };

// the store the controls bind to; every change of it redraws, and the suite is in the address
document.addEventListener('alpine:init', () => {
  window.Alpine.store('bench', {
    suite: st.suite, metric: st.metric, slice: st.slice, forest: st.forest, sbudget: st.sbudget, section: 'sec-summary',
    setSuite(s) { this.suite = s; this.metric = D.primary[s]; },
  });
  const B = window.Alpine.store('bench');
  window.Alpine.effect(() => {
    const suite = B.suite, metric = B.metric, slice = B.slice, forest = B.forest, sbudget = B.sbudget;
    if (suite !== st.suite) {
      st.adapter = null; st.cls = '';
      history.replaceState(null, '', suite === 'splitwise' ? '#splitwise' : '#end-to-end');
    }
    Object.assign(st, { suite, metric, slice, forest, sbudget });
    schedule();
  });
});
// without the store (its script did not load) the page still draws, in its opening state
addEventListener('load', () => { if (!window.Alpine) schedule(); });
$('#f-adapter').addEventListener('change', (e) => { st.adapter = e.target.value; st.cls = ''; renderFailures(); });
$('#f-class').addEventListener('change', (e) => { st.cls = e.target.value; renderFailures(); });
$('#f-q').addEventListener('input', (e) => { st.q = e.target.value; renderFailures(); });
addEventListener('hashchange', () => {
  const s = location.hash === '#splitwise' ? 'splitwise' : location.hash === '#end-to-end' ? 'end_to_end' : null;
  if (s && s !== st.suite && window.Alpine) window.Alpine.store('bench').setSuite(s);
});
// the section in view is the one the navigation marks
const spy = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting && window.Alpine) window.Alpine.store('bench').section = e.target.id; }), { rootMargin: '-80px 0px -70% 0px' });
document.querySelectorAll('[id^="sec-"]').forEach((el) => spy.observe(el));

let maxed = null;
function setMax(frame, on) {
  frame.classList.toggle('max', on);
  frame.querySelector('.maximize').textContent = on ? 'Restore' : 'Maximize';
  document.querySelectorAll('main > *').forEach((el) => { if (!el.contains(frame)) el.inert = on; });
  maxed = on ? frame : null;
  const ch = frame.querySelector('.chart');
  if (ch && charts[ch.id]) setTimeout(() => charts[ch.id].resize(), 30);
  frame.querySelector('.maximize').focus();
}
document.querySelectorAll('.maximize').forEach((b) => b.addEventListener('click', () => { const f = b.closest('.frame'); setMax(f, !f.classList.contains('max')); }));
addEventListener('keydown', (e) => { if (e.key === 'Escape' && maxed) setMax(maxed, false); });

$('#copy').addEventListener('click', async () => {
  try { await navigator.clipboard.writeText($('#repro').textContent); $('#copy').textContent = 'Copied'; }
  catch (err) { $('#copy').textContent = 'Select and copy'; }
  setTimeout(() => { $('#copy').textContent = 'Copy'; }, 1600);
});

new MutationObserver(renderCharts).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
setTimeout(() => Object.values(charts).forEach((c) => c.resize()), 300);
}
`;
