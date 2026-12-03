// One self-contained HTML page of the memory benchmark, derived from report.json alone: the
// headline, the figures and every chart are computed from the recorded runs, and the
// published results of other systems are drawn as published, never as measured here.
// Flowbite markup on Tailwind 4, ECharts through one door (ecInit), the versions the site
// pins in package.json. The page is what `scripts/memory-bench.mjs page` writes and what is
// published as the benchmark's artifact.

import fs from 'node:fs';
import { CSS_SLOT } from './css.mjs';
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

export const VERSIONS = { tailwind: '4.1.14', flowbite: '4.0.2', echarts: '6.0.0' };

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
// a result that handed over the whole history.
export function bestMajordomus(report, suite) {
  const key = PRIMARY[suite];
  const all = bySuite(report, suite).filter((r) => r.adapter.kind === 'majordomus' && !wholeHistory(r));
  // the methodology the page states comes first; an older version's result, labelled with it,
  // stands only where the current version has none
  const current = all.filter((r) => r.methodology_version === report.methodology_version);
  const rows = current.length ? current : all;
  rows.sort((a, b) => b[key].mean - a[key].mean || byCodeUnit(a.adapter.name, b.adapter.name));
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
  const sw = bySuite(report, 'splitwise').filter((r) => r.adapter.name === adapter && !wholeHistory(r)
    && r.methodology_version === e2e.methodology_version)
    .sort((a, b) => byCodeUnit(latest(b), latest(a)))[0] ?? null;
  const ceilings = bySuite(report, 'end_to_end').filter((r) => r.adapter.name === 'full-history');
  // the ceiling of the same cohort only (version, synthesis, judge, dataset): no ceiling means
  // no ceiling sentence
  const ceiling = e2e && ceilings.find((r) => r.methodology_version === e2e.methodology_version
    && r.dataset_commit === e2e.dataset_commit && r.llm.synthesis_model === e2e.llm.synthesis_model
    && r.llm.judge_model === e2e.llm.judge_model);
  const f1 = e2e?.f1.mean ?? null;
  const title = e2e
    ? `Majordomus scores ${pct(f1)} F1 on the xmemory end-to-end memory benchmark`
    : 'Majordomus has no recorded run on the xmemory end-to-end benchmark';
  const gap = e2e && ceiling ? (ceiling.f1.mean - f1) * 100 : null;
  let finding = 'Run the suite to measure it.';
  if (e2e && ceiling) {
    const pair = (report.paired?.comparisons ?? []).find((c) => c.suite === 'end_to_end'
      && [c.a, c.b].includes(e2e.label) && [c.a, c.b].includes(ceiling.label));
    // the gap is stated in F1, so the paired F1 difference judges it, ceiling minus adapter
    const measured = pair?.f1?.excludes_zero === true;
    const d = pair && (pair.a === ceiling.label ? pair.f1.difference : -pair.f1.difference);
    let verdict = `, which is no measured difference (${pair ? 'the paired interval covers zero' : 'no paired comparison'}).`;
    if (measured) {
      verdict = d > 0 ? ': a measured loss (paired interval excludes zero), in what retrieval hands over.'
        : ': a measured gain over the ceiling (paired interval excludes zero).';
    }
    const fits = e2e.budget?.fits_budget_share;
    const whole = fits ? ` ${pct(fits, 0)} of its reads fit the budget whole.` : '';
    finding = `${adapter}, ${e2e.run_count} run(s). The full-history ceiling under the same synthesis and judge reaches ${pct(ceiling.f1.mean)}, ${Math.abs(gap).toFixed(2)} points ${gap >= 0 ? 'higher' : 'lower'}`
      + verdict + whole;
  }
  return {
    adapter,
    title,
    finding,
    e2e: e2e && { f1, sd: e2e.f1.stddev, runs: e2e.run_count, accuracy: e2e.accuracy.mean },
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
      h.e2e ? `± ${(h.e2e.sd * 100).toFixed(2)} pt over ${h.e2e.runs} runs; xmemory reported ${pct(h.xmemory.f1)}, not reproduced here` : '', true),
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

const pp = (x) => `${x >= 0 ? '+' : '\u2212'}${Math.abs(100 * x).toFixed(2)}\u00a0pp`;

// The paired differences the report computed, as a table per suite; the page computes none.
function pairedTable(report) {
  const p = report.paired;
  if (!p || !p.comparisons.length) return '<p class="text-sm">No paired comparison: no two adapters ran one cohort.</p>';
  const band = (m) => (m.ci ? `${pp(m.difference)} [${pp(m.ci[0])}, ${pp(m.ci[1])}]` : `${pp(m.difference)}`);
  // the reading is the suite's primary metric (F1 end-to-end, accuracy on Splitwise), and says so
  const reading = (c) => {
    const key = PRIMARY[c.suite];
    const m = c[key];
    const name = key === 'f1' ? 'F1' : 'accuracy';
    if (!m.ci) return c.interval;
    return !m.excludes_zero ? `no measured difference in ${name}` : `${m.difference > 0 ? c.a : c.b} higher in ${name}`;
  };
  // two adapters held to different budgets are no like-for-like comparison: the row says so
  const budgetOf = (suite, label) => report.results.find((r) => r.suite === suite && r.label === label)?.budget?.tokens ?? null;
  const unequal = (c) => {
    const [a, b] = [budgetOf(c.suite, c.a), budgetOf(c.suite, c.b)];
    return a !== null && b !== null && a !== b ? `unequal budgets, ${a} and ${b} tokens` : null;
  };
  const rows = p.comparisons.map((c) => `<tr class="border-b border-[var(--mj-line)]"><td class="py-2 pr-3">${esc(c.suite.replace(/_/g, '-'))}</td><td class="py-2 pr-3"><code>${esc(c.a)}</code> − <code>${esc(c.b)}</code></td><td class="py-2 pr-3 text-right num">${c.scenarios} / ${c.reads}</td><td class="py-2 pr-3 text-right num">${esc(band(c.f1))}</td><td class="py-2 pr-3 text-right num">${esc(band(c.accuracy))}</td><td class="py-2">${esc(reading(c))}${c.interval && c.interval.startsWith('coarse') ? ` <span class="text-[var(--mj-muted)]">(${esc(c.interval)})</span>` : ''}${unequal(c) ? ` <span class="text-[var(--mj-muted)]">(${esc(unequal(c))})</span>` : ''}</td></tr>`).join('');
  return `<p class="pb-2 text-sm text-[var(--mj-muted)]">A minus B on the reads both answered (a read either side never answered is left out of both, and not counted); each read averaged over its runs, then a percentile bootstrap over scenarios (${esc(p.iterations)} resamples, seed ${esc(p.seed)}, ${Math.round(100 * p.confidence)}% interval). An interval that covers zero is no measured difference.</p>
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
    // runs of the version the row beside it names; any other version's runs are counted apart
    ['Runs counted', (() => {
      const runs = (pick) => report.results.filter(pick).reduce((n, r) => n + r.run_count, 0);
      const current = runs((r) => r.methodology_version === report.methodology_version);
      const older = runs((r) => r.methodology_version !== report.methodology_version);
      return `${current} under version ${report.methodology_version}`
        + (older ? `, ${older} under other versions, reported apart` : '');
    })()],
    ['Fake runs excluded', String(report.excluded_fake_runs)],
  ];
  return rows.map(([k, v]) => `<tr class="border-b border-[var(--mj-line)]"><th class="py-2 pr-4 text-left font-medium align-top">${esc(k)}</th><td class="py-2"><code>${esc(v)}</code></td></tr>`).join('');
}

// The JSON the client reads, with nothing that could close the script element it sits in.
export function pageData(report) {
  return JSON.stringify({
    published: report.published,
    // a result is named with its build when one was recorded, so two builds never share a row
    // id keeps the adapter's own name, which is what run --adapter takes
    results: report.results.map((r) => ({ ...r, adapter: { ...r.adapter, id: r.adapter.name, name: r.label || r.adapter.name } })),
    primary: PRIMARY,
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

export function renderPage(report, design = designOf()) {
  const h = headline(report);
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
${CSS_SLOT}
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
<dl class="grid gap-4 grid-cols-[repeat(auto-fit,minmax(14em,1fr))]">
${tiles(h)}
</dl>

<section class="frame rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4" id="frame-score">
<div class="flex flex-wrap items-center gap-3 pb-3">
<h2 class="mr-auto text-xl font-semibold">Every adapter beside the published systems</h2>
<div class="inline-flex rounded-lg shadow-xs" role="group" aria-label="Suite">
<button type="button" data-suite="end_to_end" class="suite px-4 py-2 text-sm font-medium border border-[var(--mj-line)] rounded-s-lg">End-to-end</button>
<button type="button" data-suite="splitwise" class="suite px-4 py-2 text-sm font-medium border border-[var(--mj-line)] rounded-e-lg">Splitwise</button>
</div>
<label class="sr-only" for="metric">Metric</label>
<select id="metric" class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base">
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

<div class="grid gap-6 lg:grid-cols-2">
<section class="frame rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4">
<div class="flex flex-wrap items-center gap-3 pb-3">
<h2 class="mr-auto text-xl font-semibold">Where each adapter scores</h2>
<label class="sr-only" for="slice">Breakdown</label>
<select id="slice" class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base">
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

<section class="frame rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4">
<div class="flex flex-wrap items-center gap-3 pb-3">
<h2 class="mr-auto text-xl font-semibold">What a correct answer costs, and how long a read takes</h2>
<button type="button" class="maximize rounded-lg border border-[var(--mj-line)] px-3 py-2 text-sm" aria-label="Maximize the chart">Maximize</button>
</div>
<div class="fig"><div class="chart" id="chart-tradeoff" role="img" aria-label="Cost per correct answer against p95 read latency, dot size by score"></div></div>
</section>

<section class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4">
<div class="flex flex-wrap items-end gap-3 pb-3">
<h2 class="mr-auto text-xl font-semibold">Failed reads, replayable</h2>
<div><label for="f-adapter" class="block text-sm text-[var(--mj-muted)]">Adapter</label>
<select id="f-adapter" class="max-w-full rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base"></select></div>
<div><label for="f-class" class="block text-sm text-[var(--mj-muted)]">Class</label>
<select id="f-class" class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base"></select></div>
<div><label for="f-q" class="block text-sm text-[var(--mj-muted)]">Search</label>
<input id="f-q" type="search" class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base" placeholder="query, label, answer"></div>
</div>
<p class="pb-2 text-sm text-[var(--mj-muted)]" id="f-count"></p>
<div class="scroll"><table class="w-full text-sm">
<thead><tr class="border-b border-[var(--mj-line)] text-left"><th class="py-2 pr-3">read</th><th class="py-2 pr-3">class</th><th class="py-2 pr-3">question</th><th class="py-2 pr-3">label</th><th class="py-2 pr-3">answer</th><th class="py-2 text-right">exact</th></tr></thead>
<tbody id="f-rows"></tbody></table></div>
</section>

<section class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4">
<h2 class="pb-2 text-xl font-semibold">Which differences are measured, and which are noise</h2>
${pairedTable(report)}
</section>

<section class="grid gap-6 lg:grid-cols-2">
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
const theme = () => ({ ink: css('--mj-fg'), muted: css('--mj-muted'), grid: css('--mj-line'), bg: css('--mj-bg'),
  sunken: css('--mj-sunken'), pal: [1, 2, 3, 4, 5, 6, 7, 8].map((n) => css('--mj-series-' + n)) });
const METRIC = { f1: 'Compatible micro F1', accuracy: 'Accuracy (errored reads count as wrong)', strict_accuracy: 'Strict accuracy', hallucination_rate: 'Hallucination rate' };
const st = { suite: location.hash === '#splitwise' ? 'splitwise' : 'end_to_end', metric: null, slice: 'by_category', adapter: null, cls: '', q: '' };
st.metric = D.primary[st.suite];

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
const value = (r, m) => (m === 'f1' ? r.f1.mean : m === 'accuracy' ? r.accuracy_all_reads.mean : r.pooled[m]);
const spread = (r, m) => (m === 'f1' ? r.f1.stddev : m === 'accuracy' ? r.accuracy_all_reads.stddev : null);
// accuracy counts an errored read as wrong, in every chart as in every figure
const sliceValue = (s, m) => (m === 'f1' ? s.micro.f1 : m === 'accuracy' ? s.accuracy_all_reads : s[m]);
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
  const colour = (d) => (d.pub ? t.muted : d.kind === 'majordomus' ? t.pal[0] : t.pal[2]);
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
    ? 'Blue: Majordomus adapters. Green: baselines measured here. Grey, hatched: results xmemory published, not reproduced here. Click a measured bar to list its failed reads.'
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
      data: rs.map((r) => ({ value: [Math.max(1, r.latency.read_end_to_end.p95_ms), r.cost.per_correct_answer_usd], symbolSize: 10 + 30 * value(r, D.primary[st.suite]), itemStyle: { color: r.adapter.kind === 'majordomus' ? t.pal[0] : t.pal[2] } })),
      label: { show: true, position: 'right', color: t.ink, formatter: (p) => rs[p.dataIndex].adapter.name } }],
  });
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
  list.forEach((f) => { f.adapter_id = r.adapter.id; });
  $('#f-rows').onclick = (e) => { const tr = e.target.closest('tr'); if (tr) openDrawer(list[+tr.dataset.i]); };
  $('#f-rows').onkeydown = (e) => { const tr = e.target.closest('tr'); if (tr && e.key === 'Enter') openDrawer(list[+tr.dataset.i]); };
}

let drawer = null;
let opener = null;
function openDrawer(f) {
  opener = document.activeElement;
  $('#drawer-title').textContent = st.adapter + ' · ' + f.read;
  const items = [['Question', f.query], ['Label', f.label], ['Answer', f.prediction || 'empty'], ['Class', f.class.replace(/_/g, ' ')], ['Categories', (f.categories || []).join(', ')], ['Writes handed over', (f.memories || []).length ? f.memories.join(', ') : 'none'], ['Hallucinated', f.hallucinated ? 'yes' : 'no'], ['Exact in runs', Math.round(f.exact_rate * 100) + ' %'], ['Error', f.error || 'none'], ['Replay', 'scripts/memory-bench.mjs run --suite ' + st.suite + ' --adapter ' + f.adapter_id + ' --runs 1 --only ' + f.read.split('#')[0] + ' --out "$TMPDIR/memory-bench-replay"']];
  $('#drawer-body').innerHTML = items.map(([k, v]) => '<div><dt class="text-[var(--mj-muted)]">' + esc(k) + '</dt><dd class="font-medium"><code>' + esc(v) + '</code></dd></div>').join('');
  if (window.Drawer && !drawer) drawer = new window.Drawer($('#drawer'), { placement: 'right', backdrop: true, onHide: () => opener && opener.focus() });
  if (drawer) drawer.show(); else $('#drawer').classList.remove('translate-x-full');
  $('#drawer-close').focus();
}
$('#drawer-close').onclick = () => { if (drawer) drawer.hide(); else { $('#drawer').classList.add('translate-x-full'); if (opener) opener.focus(); } };

function syncControls() {
  document.querySelectorAll('.suite').forEach((b) => {
    const on = b.dataset.suite === st.suite;
    b.setAttribute('aria-pressed', on);
    b.className = 'suite px-4 py-2 text-sm font-medium border ' + (b.dataset.suite === 'end_to_end' ? 'rounded-s-lg ' : 'rounded-e-lg ') + (on ? 'bg-[var(--mj-accent-fill)] border-[var(--mj-accent-fill)] text-[var(--mj-on-accent)]' : 'border-[var(--mj-line)]');
  });
  $('#metric').value = st.metric;
  $('#slice').value = st.slice;
}
function renderAll() { syncControls(); renderScore(); renderSlice(); renderTaxonomy(); renderTradeoff(); renderFailures(); }

document.querySelectorAll('.suite').forEach((b) => b.addEventListener('click', () => {
  st.suite = b.dataset.suite; st.metric = D.primary[st.suite]; st.adapter = null; st.cls = '';
  history.replaceState(null, '', st.suite === 'splitwise' ? '#splitwise' : '#end-to-end');
  renderAll();
}));
$('#metric').addEventListener('change', (e) => { st.metric = e.target.value; renderScore(); renderSlice(); });
$('#slice').addEventListener('change', (e) => { st.slice = e.target.value; renderSlice(); });
$('#f-adapter').addEventListener('change', (e) => { st.adapter = e.target.value; st.cls = ''; renderFailures(); });
$('#f-class').addEventListener('change', (e) => { st.cls = e.target.value; renderFailures(); });
$('#f-q').addEventListener('input', (e) => { st.q = e.target.value; renderFailures(); });
addEventListener('hashchange', () => { const s = location.hash === '#splitwise' ? 'splitwise' : 'end_to_end'; if (s !== st.suite) { st.suite = s; st.metric = D.primary[s]; st.adapter = null; renderAll(); } });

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

new MutationObserver(() => { renderScore(); renderSlice(); renderTaxonomy(); renderTradeoff(); }).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
setTimeout(renderAll, 30);
setTimeout(() => Object.values(charts).forEach((c) => c.resize()), 300);
}
`;
