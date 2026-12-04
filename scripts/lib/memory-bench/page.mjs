// One self-contained HTML page of the memory benchmark, derived from report.json alone: the
// headline, the figures and every chart are computed from the recorded runs, and the
// published results of other systems are drawn as published, never as measured here.
// Flowbite markup on Tailwind 4, ECharts through one door (ecInit), the versions the site
// pins in package.json. The page is what `scripts/memory-bench.mjs page` writes and what is
// published as the benchmark's artifact.

import fs from 'node:fs';
import { CSS_SLOT } from './css.mjs';
import { headlineText, landing } from './landing.mjs';
import { byCodeUnit } from './metrics.mjs';
import { t, plural, CLIENT_WORDS, locale } from './i18n.mjs';
import { explainer, glossary, headMeta, themeToggle, languageSwitch, pageFooter, EXPLAIN_CLIENT,
  explainUi, TERMS, halvesUnder, depthSwitch } from './explain.mjs';
import { sections as docSections, highlight } from './markdown.mjs';
import { methodDiagram, MERMAID_CLIENT } from './diagram.mjs';
import { formsJson, LINKER, TERM_DIR } from './terms.mjs';
import { dataTable, DATA_CLIENT } from './datatable.mjs';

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

export const VERSIONS = { tailwind: '4.1.14', flowbite: '4.0.2', echarts: '6.0.0', alpinejs: '3.17.1', mermaid: '11.12.0' };
// the method document the page renders: the one source of the method's words
export const METHOD_DOC = new URL('../../../docs/MEMORY-BENCHMARK.md', import.meta.url);
const DOC_BLOB = 'https://github.com/korczis/prismatic-majordomus/blob/master/docs/';

// The method section's flowchart and the document, section by section, each in a Flowbite
// accordion item whose heading links to the same text on GitHub.
function methodBlock(report, lang) {
  const T = (k, ...a) => t(lang, k, ...a);
  const { src, links } = methodDiagram(report, lang);
  const doc = docSections(fs.readFileSync(METHOD_DOC, 'utf8'), { base: DOC_BLOB });
  const items = doc.map(([anchor, title, html], i) => `<details class="doc-part border-b border-[var(--mj-line)] last:border-0" id="doc-${anchor}"${i === 0 ? ' open' : ''}>
<summary class="flex cursor-pointer items-center justify-between gap-3 py-3 font-semibold hover:text-[var(--mj-accent)]">${esc(title)}<a class="text-sm font-normal text-[var(--mj-muted)] underline" href="${DOC_BLOB}MEMORY-BENCHMARK.md#${anchor}" rel="noopener">${esc(T('doc.source'))}</a></summary>
<div class="doc pb-4">${html}</div>
</details>`).join('\n');
  return `<section class="frame rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4 shadow-xs lg:col-span-2" id="frame-diagram">
<h3 class="text-lg font-semibold">${esc(T('diagram.h'))}</h3>
${explainer('diagram', lang)}
<div class="scroll"><div id="method-diagram" class="mermaid min-w-[44rem] text-center" role="img" aria-label="${esc(T('diagram.aria'))}">${esc(src)}</div></div>
<script type="application/json" id="method-links">${JSON.stringify(links).replace(/</g, '\\u003c')}</script>
</section>
<section class="frame rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4 shadow-xs lg:col-span-2" id="frame-doc">
<h3 class="text-lg font-semibold">${esc(T('doc.h'))}</h3>
${explainer('doc', lang)}
${T('doc.lang') ? `<p class="pb-2 text-sm text-[var(--mj-muted)]">${esc(T('doc.lang'))}</p>` : ''}
<div lang="en">${items}</div>
</section>`;
}

const PRIMARY = { end_to_end: 'f1', splitwise: 'accuracy' };

export function esc(value) {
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
  const gap = e2e && ceiling ? (ceiling.f1.mean - f1) * 100 : null;
  // a loss or a gain is named only when the paired test against the ceiling of the same
  // version and setup measures one, on the metric the gap is stated in
  const vs = e2e && ceiling ? versusCeiling(report, e2e, ceiling) : null;
  // with no Majordomus result there is nothing to state; with one, headlineText words it below
  const title = 'Majordomus has no recorded run on the xmemory end-to-end benchmark';
  const finding = 'Run the suite to measure it.';
  // what the headline must be able to say against Majordomus: the baseline that retrieves under
  // the same budget and version (BM25 at 256 tokens for recall at 256), the synthesis input it
  // saves against the full history, the retrieval time it costs, and the sample all of it rests on
  const base = e2e?.budget?.tokens != null ? bySuite(report, 'end_to_end').find((r) => r.adapter.kind === 'baseline'
    && r.methodology_version === v && r.budget?.tokens === e2e.budget.tokens) ?? null : null;
  const vsBase = base ? pairedOf(atVersion(report, v), 'end_to_end', labelOf(e2e), labelOf(base), 'f1') : null;
  const synth = (r) => r?.tokens?.synthesis_input_per_read ?? null;
  const retrieval = (r) => r?.latency?.retrieval?.p50_ms ?? null;
  const saving = synth(e2e) != null && synth(ceiling) ? 1 - synth(e2e) / synth(ceiling) : null;
  const out = {
    adapter,
    version: v ?? null,
    older: older || null,
    title,
    finding,
    // what the finding states, for its wording in another language
    facts: e2e && { f1, runs: e2e.run_count, older_version: older ? v : null,
      current_version: report.methodology_version, ceiling: ceiling?.f1.mean ?? null,
      ceiling_runs: ceiling?.run_count ?? null, gap, verdict: vs?.verdict ?? null,
      paired: Boolean(vs?.pair), fits: e2e.budget?.fits_budget_share ?? null,
      budget: e2e.budget?.tokens ?? null,
      // the adapter minus the ceiling, with its interval, as the paired test measured it
      versus: vs?.pair ? { difference: vs.pair.difference, ci: vs.pair.ci } : null,
      confidence: report.paired?.confidence ?? null,
      base: base && { label: labelOf(base), f1: base.f1.mean,
        difference: vsBase?.ci ? vsBase.difference : null, ci: vsBase?.ci ?? null,
        verdict: vsBase?.ci ? (vsBase.excludes_zero ? (vsBase.difference > 0 ? 'gain' : 'loss') : 'none') : null },
      tokens: synth(e2e), ceiling_tokens: synth(ceiling), saving,
      retrieval: retrieval(e2e), retrieval_p95: e2e.latency?.retrieval?.p95_ms ?? null,
      ceiling_retrieval: retrieval(ceiling),
      scenarios: vs?.pair?.scenarios ?? vsBase?.scenarios ?? null,
      reads: e2e.pooled?.reads ? Math.round(e2e.pooled.reads / e2e.run_count) : null,
      // the Majordomus adapters whose budget held every history whole: they selected nothing
      unselected: bySuite(report, 'end_to_end').filter((r) => r.adapter.kind.startsWith('majordomus')
        && r.methodology_version === v && wholeHistory(r)).map(labelOf).sort(byCodeUnit) },
    e2e: e2e && { f1, sd: e2e.f1.stddev, runs: e2e.run_count, accuracy: e2e.accuracy.mean,
      budget: e2e.budget?.tokens ?? null, fits: e2e.budget?.fits_budget_share ?? null },
    splitwise: sw && splitwiseHeadline(sw),
    cost: e2e?.cost.per_correct_answer_usd ?? null,
    p95: e2e?.latency.read_end_to_end.p95_ms ?? null,
    p50: e2e?.latency.read_end_to_end.p50_ms ?? null,
    xmemory: { f1: published(report, 'end_to_end', 'xmemory'),
      accuracy: published(report, 'splitwise', 'xmemory') },
  };
  // the English title and finding are the landing's, from the same facts: one wording in each
  // language, so the page's <title>, its description and its heading cannot say different things
  if (out.facts) Object.assign(out, headlineText(out, 'en'));
  return out;
}

function publishedTables(report, lang = 'en') {
  return report.published.map((p) => `<div class="scroll"><table class="w-full text-sm">
<caption class="text-left font-semibold pb-2">${esc(p.benchmark)} <span class="font-normal text-[var(--mj-muted)]">(${esc(p.source)}; ${lang === 'cs' ? 'uvedlo xmemory, zde nezopakováno' : 'reported by xmemory, not reproduced here'})</span></caption>
<thead><tr class="border-b border-[var(--mj-line)]"><th class="py-2 pr-4 text-left">${lang === 'cs' ? 'systém' : 'system'}</th>${p.columns.map((c) => `<th class="py-2 pl-4 text-right">${esc(c.replace(/_/g, ' '))}</th>`).join('')}</tr></thead>
<tbody>${p.rows.map((r) => `<tr class="border-b border-[var(--mj-line)]"><td class="py-2 pr-4">${esc(r.system)}</td>${p.columns.map((c) => `<td class="py-2 pl-4 text-right num">${esc(lang === 'cs' ? r[c].toFixed(2).replace('.', ',') : r[c].toFixed(2))} %</td>`).join('')}</tr>`).join('')}</tbody>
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
function pairedTable(report, lang = 'en') {
  const p = report.paired;
  if (!p || !p.comparisons.length) return `<p class="text-sm">${esc(t(lang, 'paired.none'))}</p>`;
  const F = fmtOf(lang);
  const band = F.band;
  const reading = (c) => {
    const key = PRIMARY[c.suite];
    const m = c[key];
    const mw = lang === 'cs' ? { f1: 'F1', accuracy: 'přesnosti' }[key] : METRIC_WORDS[key];
    const said = !m?.ci ? c.interval : !m.excludes_zero ? t(lang, 'paired.no', mw)
      : t(lang, 'paired.higher', m.difference > 0 ? c.a : c.b, mw);
    const [ta, tb] = [tokensOf(report, c.a), tokensOf(report, c.b)];
    return said + (ta === tb ? '' : t(lang, 'paired.unequal', t(lang, 'tokens.n', ta), t(lang, 'tokens.n', tb)));
  };
  const rows = p.comparisons.map((c) => `<tr class="border-b border-[var(--mj-line)]" data-suite="${esc(c.suite)}" data-version="${esc(c.methodology_version ?? '')}"><td class="whitespace-nowrap py-2 pr-3">${esc(t(lang, `suite.${c.suite}`))}${c.methodology_version != null ? ` <span class="text-[var(--mj-muted)]">v${esc(c.methodology_version)}</span>` : ''}</td><td class="min-w-[18rem] py-2 pr-3 break-words"><code>${esc(c.a)}</code> − <code>${esc(c.b)}</code></td><td class="py-2 pr-3 text-right num">${c.scenarios} / ${c.reads}</td><td class="py-2 pr-3 text-right num">${esc(band(c.f1))}</td><td class="py-2 pr-3 text-right num">${esc(band(c.accuracy))}</td><td class="py-2">${esc(reading(c))}${c.interval && c.interval.startsWith('coarse') ? ` <span class="text-[var(--mj-muted)]">(${esc(c.interval)})</span>` : ''}</td></tr>`).join('');
  const th = t(lang, 'paired.th');
  return `<p class="pb-2 text-sm text-[var(--mj-muted)]">${esc(t(lang, 'paired.intro', p.iterations, p.seed, Math.round(100 * p.confidence)))}</p>
<div class="flex flex-wrap items-end gap-3 pb-2"><div class="grow"><label for="p-q" class="block text-sm text-[var(--mj-muted)]">${esc(t(lang, 'failures.search'))}</label><input id="p-q" data-bench="filter-search" type="search" class="w-full rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base" placeholder="${esc(t(lang, 'paired.placeholder'))}"></div><p id="p-count" class="text-sm text-[var(--mj-muted)]" aria-live="polite"></p></div>
<div class="scroll"><table id="paired-table" class="w-full min-w-[46rem] text-sm"><thead><tr class="border-b border-[var(--mj-line)] text-left"><th class="py-2 pr-3">${esc(th[0])}</th><th class="py-2 pr-3">${esc(th[1])}</th><th class="py-2 pr-3 text-right">${esc(th[2])}</th><th class="py-2 pr-3 text-right">${esc(th[3])}</th><th class="py-2 pr-3 text-right">${esc(th[4])}</th><th class="py-2">${esc(th[5])}</th></tr></thead><tbody>${rows}</tbody></table></div>
<button type="button" id="p-more" data-bench="show-more" class="mt-3 rounded-lg border border-[var(--mj-line)] px-3 py-2 text-sm font-medium hover:bg-[var(--mj-sunken)]" hidden></button>`;
}

function provenance(report, lang = 'en') {
  const llm = report.results[0]?.llm ?? {};
  const L = t(lang, 'prov');
  const rows = [
    [L.dataset, `${report.dataset.repository} @ ${report.dataset.commit}`],
    [L.licence, report.dataset.licence],
    [L.prompts, report.dataset.prompts],
    [L.runner, report.source_commits.join(', ')],
    [L.majordomus, report.majordomus_versions.join(', ')],
    [L.synthesis, llm.synthesis_model],
    [L.judge, llm.judge_model],
    [L.methodology, t(lang, 'prov.version', report.methodology_version)],
    [L.runs, lang === 'en' ? runsByVersion(report) : runsByVersion(report, lang)],
    [L.fake, String(report.excluded_fake_runs)],
  ];
  return rows.map(([k, v]) => `<tr class="border-b border-[var(--mj-line)]"><th class="py-2 pr-4 text-left font-medium align-top">${esc(k)}</th><td class="py-2"><code>${esc(v)}</code></td></tr>`).join('');
}

// The runs of the stated version, and those of earlier ones, which the page reports apart.
export function runsByVersion(report, lang = 'en') {
  const v = report.methodology_version;
  const count = (keep) => report.results.filter(keep).reduce((n, r) => n + r.run_count, 0);
  const here = count((r) => r.methodology_version === v);
  const other = count((r) => r.methodology_version !== v);
  return t(lang, 'prov.runs', here, v, other);
}

// The JSON the client reads, with nothing that could close the script element it sits in.
export function pageData(report, lang = 'en') {
  return JSON.stringify({
    lang,
    locale: locale(lang),
    words: CLIENT_WORDS[lang],
    drawer: t(lang, 'drawer'),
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

export const labelOf = (r) => r.label || r.adapter.name;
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
export const versionOf = (r) => r.methodology_version ?? null;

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

// The numbers of the story in a language: Czech writes a decimal comma and groups thousands
// with a space; English is what the page has always printed.
function fmtOf(lang) {
  if (lang === 'en') {
    return { pct, pp, band, ms, usd, n: (x) => String(x), d2: (x) => x.toFixed(2), none: 'not measured' };
  }
  const dec = (x, d) => x.toLocaleString('cs-CZ', { minimumFractionDigits: d, maximumFractionDigits: d });
  const cpct = (x, d = 2) => (x == null ? 'nenaměřeno' : `${dec(x * 100, d)} %`);
  const cpp = (x) => `${x >= 0 ? '+' : '−'}${dec(Math.abs(100 * x), 2)} p. b.`;
  return {
    pct: cpct,
    pp: cpp,
    band: (m) => (m.ci ? `${cpp(m.difference)} [${cpp(m.ci[0])}, ${cpp(m.ci[1])}]` : cpp(m.difference)),
    ms: (x) => (x == null ? 'nenaměřeno' : `${Math.round(x).toLocaleString('cs-CZ')} ms`),
    usd: (x) => (x == null ? 'nenaměřeno' : `$${dec(x, 4)}`),
    n: (x) => (typeof x === 'number' ? x.toLocaleString('cs-CZ') : String(x)),
    d2: (x) => dec(x, 2),
    none: 'nenaměřeno',
  };
}

// The sentences of the story, one function per sentence, in each language. The English ones
// are the page's words as they were; the Czech ones say the same, figure for figure.
const SAY = {
  en: {
    runs: (n) => `${n} run${n === 1 ? '' : 's'}`,
    perRun: (r) => readsPerRun(r),
    method: 'What is compared',
    methodText: (s, j) => `Every adapter receives the same writes and answers the same questions. One synthesis model (${s}) answers from what the adapter hands over, and one judge (${j}) scores each answer against the dataset's label. Only what is handed over differs, so a difference between two adapters is a difference in retrieval. "Full history" hands over every write: no retrieval, the ceiling any retrieval can reach under the same synthesis.`,
    notRecorded: 'not recorded',
    methodology: 'methodology', runsCounted: 'runs counted', dataset: 'dataset',
    olderVersion: (v, cur) => `measured under version ${v}; version ${cur} has no Majordomus result eligible for the headline yet`,
    version: (v) => `version ${v}`,
    datasetAt: (repo, sha) => `${repo} at ${sha}`,
    e2eNone: 'Majordomus has no recorded end-to-end run: not measured.',
    e2eScore: (l, p, r) => `Majordomus (${l}) scores ${p} micro F1 on the end-to-end suite, over ${SAY.en.runs(r.run_count)} of ${readsPerRun(r)}.`,
    e2eBudget: (b, p) => `It hands the model at most ${b} tokens per question; ${p} of the questions fit whole into that budget, because a scenario's history is small.`,
    verdict: { loss: 'a measured loss', gain: 'a measured gain for the adapter', none: 'no measured difference' },
    e2eCeiling: (b, p, d, more, word, paired) => `Handing over the whole history${b ? `, no budget against its ${b} tokens,` : ''} scores ${p}, ${d} points ${more ? 'more' : 'less'}: ${word}${paired ? `, paired ${paired}` : ', no paired comparison'}.`,
    e2eBm: (b, p) => `Plain BM25 held to the same ${b} tokens scores ${p}.`,
    e2ePair: (band, reading, interval) => `Paired over the reads both answered, Majordomus minus BM25 in micro F1 is ${band}: ${reading}${interval ? ` (${interval})` : ''}.`,
    reading: { none: 'no interval could be drawn', zero: 'no measured difference', gain: 'a measured gain', loss: 'a measured loss' },
    spread: (p, sd) => `${p} ± ${sd} pt`, noSpread: (p) => `${p}, spread not measured`,
    pairedDiff: 'paired difference', pairedOver: (band, s, r) => `${band} over ${s} scenarios / ${r} reads`,
    swNone: 'Majordomus has no recorded Splitwise run under the headline adapter: not measured.',
    swScope: (held, weak, n) => (held ? `${weak ? 'weakly ' : ''}held-out half (${n} scenarios)` : 'reads'),
    swScore: (p, scope, errors) => `On Splitwise, a ledger of shared expenses questioned on balances, counts and dates, the same adapter answers ${p} of the ${scope} correctly${errors ? `, ${errors} errored reads counted as wrong` : ''}.`,
    swDesign: (p) => `The design half, which the change was studied on, scores ${p}.`,
    swWhole: (n, b, p, some) => `A whole ledger costs about ${n} tokens, against a budget of ${b}; ${p} of the questions fit whole, so ${some ? 'the other answers' : 'every answer'} must come from part of the ledger.`,
    swCeilHalf: (p, all) => `With the whole ledger in hand, the same synthesis answers ${p} of the same half (${all} of every read).`,
    swCeil: (p, held) => `With the whole ledger in hand, the same synthesis answers ${p}${held ? ' of every read; its halves are not measured' : ''}.`,
    swXmemory: (p) => `xmemory published ${p} for its own system; that figure is quoted, not reproduced here.`,
    designHalf: 'design half', wholeTokens: 'whole ledger, tokens', xmemoryPub: 'xmemory (published)',
    forms: 'Which questions fail',
    formWords: { lookup: 'lookups', count: 'counts', aggregate: 'aggregates such as balances', 'yes-no': 'yes-or-no questions', other: 'other questions' },
    formOf: (p, n, w) => `${p} of ${n} ${w}`,
    formsText: (l, said) => `By the form of the question, ${l} answers ${said} on Splitwise. A lookup needs one recorded outing; a count or a balance needs every outing it covers, which is where a budget that holds only part of the ledger loses. The form is read from the question text after the runs; it describes the reads and chooses nothing.`,
    formLabel: (f, n) => `${f} (${n} reads)`,
    structured: 'Majordomus as a structured store',
    atBudget: (p, b, rc) => `${p} at ${b == null ? 'an unrecorded budget' : `${b} tokens`}${rc ? ` (recall: ${rc})` : ''}`,
    formVs: (w, p, rc) => `${w} ${p} (recall: ${rc})`,
    structuredText: (said, b, byForm, cost, cb) => `When a model folds each write into typed objects and Majordomus keeps every object as a record, the same budgeted recall answers ${said} of the Splitwise reads.${byForm ? ` By the form of the question at ${b} tokens: ${byForm}.` : ''} The fold's model calls are charged to the writes${cost ? `: ${cost} per correct answer at ${cb} tokens` : ''}.`,
    worse: 'Where Majordomus is measured worse',
    metricWords: { f1: 'F1', accuracy: 'accuracy' },
    suiteWords: (s) => s.replace(/_/g, ' '),
    elsewhere: (n) => ` Earlier or other methodology versions hold ${n} more such loss${n === 1 ? '' : 'es'}, reported apart in the table.`,
    lossWords: (mine, other, suite, metric, band, unequal) => `${mine} against ${other} on ${suite}, ${metric} ${band}${unequal}`,
    f1Note: (n, list) => ` Under micro F1 on every suite, ${n} do, adding ${list}.`,
    worseText: (v, n, list, f1Note, other) => `Under methodology version ${v} and each suite's primary metric (micro F1 end-to-end, accuracy on Splitwise), ${n} paired comparison${n === 1 ? ' finds' : 's find'} a Majordomus adapter below a retrieving baseline, with an interval that excludes zero. The largest: ${list}.${f1Note}${other} Every comparison, gains and losses alike, is in the table further down.`,
    noWorseText: (v, f1, other) => `Under methodology version ${v} and each suite's primary metric, no paired comparison finds a Majordomus adapter below a retrieving baseline with an interval that excludes zero.${f1 ? ` Under micro F1 on every suite, ${f1.n} do: ${f1.list}.` : ''}${other} Every comparison is in the table further down.`,
    worseLabel: (mine, other, suite, metric) => `${mine} − ${other} (${suite}, ${metric})`,
    failures: 'Why reads fail',
    failNone: (l) => `${l} fails no read in half its runs or more.`,
    failSome: (l, n, list) => `${l} fails ${n} read${n === 1 ? '' : 's'} in at least half its runs: ${list}.`,
    failEmpty: 'No Majordomus run: not measured.',
    failLabel: (l, s) => `${l} (${s})`, failListed: (n) => `${n} listed failures`,
    cost: 'What it costs',
    costText: (u) => `A correct end-to-end answer costs ${u} in synthesis and model-assisted writes, the judge excluded.`,
    latText: (p50, p95, r50) => `A read takes ${p50} at the median and ${p95} at the 95th percentile; retrieval alone is ${r50} at the median.`,
    tokText: (tok, ceil) => `It hands synthesis ${tok} input tokens per read, against ${ceil} for the whole history.`,
    costLabels: ['cost per correct answer', 'read p50 / p95', 'retrieval p50', 'synthesis input tokens per read'],
    unequal: (a, b) => ` (unequal budgets, ${a} and ${b})`, budgetWords,
  },
  cs: {
    runs: (n) => `${n} ${plural('cs', n, ['běh', 'běhy', 'běhů'])}`,
    method: 'Co se srovnává',
    methodText: (s, j) => `Každý adaptér dostane stejné zápisy a odpovídá na stejné otázky. Jeden syntézní model (${s}) odpovídá z toho, co adaptér předá, a jeden soudce (${j}) hodnotí každou odpověď proti správné odpovědi z datasetu. Liší se jen to, co se předá, takže rozdíl mezi dvěma adaptéry je rozdíl ve vyhledávání. „Celá historie“ předá všechny zápisy: žádné vyhledávání, strop, kterého může jakékoli vyhledávání dosáhnout při stejné syntéze.`,
    notRecorded: 'nezaznamenáno',
    methodology: 'metodika', runsCounted: 'započtené běhy', dataset: 'dataset',
    olderVersion: (v, cur) => `naměřeno pod verzí ${v}; verze ${cur} zatím nemá výsledek Majordomu způsobilý pro titulek`,
    version: (v) => `verze ${v}`,
    datasetAt: (repo, sha) => `${repo} @ ${sha}`,
    e2eNone: 'Majordomus nemá zaznamenaný běh end-to-end: nenaměřeno.',
    e2eScore: (l, p, r) => `Majordomus (${l}) dosahuje ${p} micro F1 na sadě end-to-end (${SAY.cs.runs(r.run_count)}, ${r.pooled.reads % r.run_count === 0 ? `po ${(r.pooled.reads / r.run_count).toLocaleString('cs-CZ')} dotazech` : `celkem ${r.pooled.reads.toLocaleString('cs-CZ')} dotazů`}).`,
    e2eBudget: (b, p) => `Modelu předá nejvýše ${b} tokenů na otázku; ${p} otázek se do tohoto rozpočtu vejde celých, protože historie scénáře je malá.`,
    verdict: { loss: 'naměřená ztráta', gain: 'naměřený zisk adaptéru', none: 'rozdíl nenaměřen' },
    e2eCeiling: (b, p, d, more, word, paired) => `Předání celé historie${b ? `, bez rozpočtu proti jeho ${b} tokenům,` : ''} dosahuje ${p}, o ${d} bodu ${more ? 'víc' : 'méně'}: ${word}${paired ? `, párově ${paired}` : ', bez párového srovnání'}.`,
    e2eBm: (b, p) => `Čisté BM25 se stejným rozpočtem ${b} tokenů dosahuje ${p}.`,
    e2ePair: (band, reading, interval) => `Párově přes dotazy, na které odpověděli oba, je Majordomus minus BM25 v micro F1 ${band}: ${reading}${interval ? ` (${interval})` : ''}.`,
    reading: { none: 'interval nešlo spočítat', zero: 'rozdíl nenaměřen', gain: 'naměřený zisk', loss: 'naměřená ztráta' },
    spread: (p, sd) => `${p} ± ${sd} b.`, noSpread: (p) => `${p}, rozptyl nenaměřen`,
    pairedDiff: 'párový rozdíl', pairedOver: (band, s, r) => `${band} přes ${s} scénářů / ${r} dotazů`,
    swNone: 'Majordomus nemá zaznamenaný běh Splitwise pro titulní adaptér: nenaměřeno.',
    swScope: (held, weak, n) => (held ? `${weak ? 'slabě ' : ''}odložené poloviny (${n} scénářů)` : 'dotazů'),
    swScore: (p, scope, errors) => `Na Splitwise, účetní knize sdílených výdajů s otázkami na zůstatky, počty a data, odpoví tentýž adaptér správně na ${p} ${scope}${errors ? `; ${errors} chybových dotazů se počítá jako špatně` : ''}.`,
    swDesign: (p) => `Návrhová polovina, na které se změna studovala, dosahuje ${p}.`,
    swWhole: (n, b, p, some) => `Celá účetní kniha má asi ${n} tokenů proti rozpočtu ${b}; ${p} otázek se vejde celých, takže ${some ? 'ostatní odpovědi musí vycházet' : 'každá odpověď musí vycházet'} z části knihy.`,
    swCeilHalf: (p, all) => `S celou knihou v ruce odpoví stejná syntéza správně na ${p} téže poloviny (${all} všech dotazů).`,
    swCeil: (p, held) => `S celou knihou v ruce odpoví stejná syntéza správně na ${p}${held ? ' všech dotazů; její poloviny nejsou naměřené' : ''}.`,
    swXmemory: (p) => `xmemory pro svůj systém publikovalo ${p}; to číslo je citované, zde nezopakované.`,
    designHalf: 'návrhová polovina', wholeTokens: 'celá kniha, tokeny', xmemoryPub: 'xmemory (publikováno)',
    forms: 'Které otázky selhávají',
    formWords: { lookup: 'vyhledání', count: 'počtů', aggregate: 'souhrnů (např. zůstatků)', 'yes-no': 'otázek ano/ne', other: 'jiných otázek' },
    formOf: (p, n, w) => `${p} z ${n} ${w}`,
    formsText: (l, said) => `Podle formy otázky ${l} na Splitwise odpovídá správně ${said}. Vyhledání potřebuje jeden zaznamenaný výdaj; počet nebo zůstatek potřebuje všechny výdaje, které pokrývá, a tam rozpočet, který drží jen část knihy, prohrává. Forma se čte z textu otázky až po bězích; popisuje dotazy a nic nevybírá.`,
    formLabel: (f, n) => `${({ lookup: 'vyhledání', count: 'počet', aggregate: 'souhrn', 'yes-no': 'ano/ne', other: 'jiné' })[f] ?? f} (${n} dotazů)`,
    structured: 'Majordomus jako strukturované úložiště',
    atBudget: (p, b, rc) => `${p} při ${b == null ? 'nezaznamenaném rozpočtu' : `${b} tokenech`}${rc ? ` (recall: ${rc})` : ''}`,
    formVs: (w, p, rc) => `${w} ${p} (recall: ${rc})`,
    structuredText: (said, b, byForm, cost, cb) => `Když model složí každý zápis do typovaných objektů a Majordomus uchová každý objekt jako záznam, odpoví stejný recall s rozpočtem správně na ${said} dotazů Splitwise.${byForm ? ` Podle formy otázky při ${b} tokenech: ${byForm}.` : ''} Volání modelu při skládání se účtují zápisům${cost ? `: ${cost} za správnou odpověď při ${cb} tokenech` : ''}.`,
    worse: 'Kde je Majordomus naměřeně horší',
    metricWords: { f1: 'F1', accuracy: 'přesnost' },
    suiteWords: (s) => s.replace(/_/g, ' '),
    elsewhere: (n) => ` Starší nebo jiné verze metodiky obsahují ${n} ${plural('cs', n, ['další takovou ztrátu', 'další takové ztráty', 'dalších takových ztrát'])}, uvedené zvlášť v tabulce.`,
    lossWords: (mine, other, suite, metric, band, unequal) => `${mine} proti ${other} na ${suite}, ${metric} ${band}${unequal}`,
    f1Note: (n, list) => ` Podle micro F1 na všech sadách jich je ${n}, navíc ${list}.`,
    worseText: (v, n, list, f1Note, other) => `Podle metodiky verze ${v} a hlavní metriky každé sady (micro F1 u end-to-end, přesnost u Splitwise) ${plural('cs', n, ['najde', 'najdou', 'najde'])} ${n} ${plural('cs', n, ['párové srovnání', 'párová srovnání', 'párových srovnání'])} adaptér Majordomu pod vyhledávající baseline, s intervalem, který vylučuje nulu. Největší: ${list}.${f1Note}${other} Všechna srovnání, zisky i ztráty, jsou v tabulce níže.`,
    noWorseText: (v, f1, other) => `Podle metodiky verze ${v} a hlavní metriky každé sady žádné párové srovnání nenajde adaptér Majordomu pod vyhledávající baseline s intervalem, který vylučuje nulu.${f1 ? ` Podle micro F1 na všech sadách jich je ${f1.n}: ${f1.list}.` : ''}${other} Všechna srovnání jsou v tabulce níže.`,
    worseLabel: (mine, other, suite, metric) => `${mine} − ${other} (${suite}, ${metric})`,
    failures: 'Proč dotazy selhávají',
    failNone: (l) => `${l} neselhává v žádném dotazu v polovině běhů ani víc.`,
    failSome: (l, n, list) => `${l} selhává v ${n} ${plural('cs', n, ['dotazu', 'dotazech', 'dotazech'])} aspoň v polovině běhů: ${list}.`,
    failEmpty: 'Žádný běh Majordomu: nenaměřeno.',
    failLabel: (l, s) => `${l} (${s})`, failListed: (n) => `${n} vypsaných selhání`,
    cost: 'Kolik to stojí',
    costText: (u) => `Správná odpověď end-to-end stojí ${u} za syntézu a zápisy s pomocí modelu, bez soudce.`,
    latText: (p50, p95, r50) => `Dotaz trvá ${p50} v mediánu a ${p95} v 95. percentilu; samotné vyhledání ${r50} v mediánu.`,
    tokText: (tok, ceil) => `Syntéze předá ${tok} vstupních tokenů na dotaz, proti ${ceil} u celé historie.`,
    costLabels: ['cena za správnou odpověď', 'dotaz p50 / p95', 'vyhledání p50', 'vstupní tokeny syntézy na dotaz'],
    unequal: (a, b) => ` (různé rozpočty, ${a} a ${b})`,
    budgetWords: (x) => (x == null ? 'bez rozpočtu' : `${x} tokenů`),
  },
};

function failuresSentence(r, lang = 'en') {
  const S = SAY[lang];
  const entries = Object.entries(r.taxonomy || {}).sort((a, b) => b[1] - a[1] || byCodeUnit(a[0], b[0]));
  const n = entries.reduce((t, [, v]) => t + v, 0);
  if (!n) return S.failNone(labelOf(r));
  return S.failSome(labelOf(r), n, entries.map(([k, v]) => `${v} ${words(k)}`).join(', '));
}

// The findings as paragraphs, each { id, title, text, data: [[name, value], ...] }, all drawn
// from the methodology version of the headline result, so no paragraph mixes two versions.
export function story(full, lang = 'en') {
  const S = SAY[lang];
  if (!S) throw new Error(`no language ${lang}`);
  const F = fmtOf(lang);
  const unequal = (rep, a, b) => {
    const [ta, tb] = [tokensOf(rep, a), tokensOf(rep, b)];
    return ta === tb ? '' : S.unequal(S.budgetWords(ta), S.budgetWords(tb));
  };
  const readingOf = (m) => (!m.ci ? S.reading.none : !m.excludes_zero ? S.reading.zero
    : m.difference > 0 ? S.reading.gain : S.reading.loss);
  const lead = bestMajordomus(full, 'end_to_end');
  const report = lead ? atVersion(full, versionOf(lead)) : full;
  const out = [];
  const llm = report.results[0]?.llm ?? {};
  out.push({ id: 'method', title: S.method,
    text: S.methodText(llm.synthesis_model ?? S.notRecorded, llm.judge_model ?? S.notRecorded),
    data: [[S.methodology, lead && versionOf(lead) !== full.methodology_version
      ? S.olderVersion(versionOf(lead), full.methodology_version) : S.version(full.methodology_version)],
      [S.runsCounted, F.n(report.results.reduce((n, r) => n + r.run_count, 0))],
      [S.dataset, S.datasetAt(report.dataset.repository, String(report.dataset.commit).slice(0, 12))]] });

  const e = bestMajordomus(report, 'end_to_end');
  const ceil = e ? ceilingOf(report, 'end_to_end', e) : null;
  if (!e) {
    out.push({ id: 'end-to-end', title: 'End-to-end', text: S.e2eNone, data: [] });
  } else {
    const b = e.budget?.tokens ?? null;
    const bm = b ? bySuite(report, 'end_to_end').find((r) => r.adapter.name === `bm25@${b}`) ?? null : null;
    const pair = bm ? pairedOf(report, 'end_to_end', labelOf(e), labelOf(bm), 'f1') : null;
    const parts = [S.e2eScore(labelOf(e), F.pct(e.f1.mean), e)];
    if (b) parts.push(S.e2eBudget(b, F.pct(e.budget.fits_budget_share, 0)));
    if (ceil) {
      const vs = versusCeiling(report, e, ceil);
      const d = (ceil.f1.mean - e.f1.mean) * 100;
      parts.push(S.e2eCeiling(b, F.pct(ceil.f1.mean), F.d2(Math.abs(d)), d >= 0, S.verdict[vs.verdict],
        vs.pair ? `${F.pp(vs.pair.difference)} [${F.pp(vs.pair.ci[0])}, ${F.pp(vs.pair.ci[1])}]` : null));
    }
    if (bm) parts.push(S.e2eBm(b, F.pct(bm.f1.mean)));
    if (pair) parts.push(S.e2ePair(F.band(pair), readingOf(pair), pair.interval));
    out.push({ id: 'end-to-end', title: 'End-to-end', text: parts.join(' '),
      data: [[labelOf(e), e.f1.stddev == null ? S.noSpread(F.pct(e.f1.mean)) : S.spread(F.pct(e.f1.mean), F.d2(e.f1.stddev * 100))],
        ...(ceil ? [['full-history', F.pct(ceil.f1.mean)]] : []),
        ...(bm ? [[labelOf(bm), F.pct(bm.f1.mean)]] : []),
        ...(pair ? [[S.pairedDiff, S.pairedOver(F.band(pair), pair.scenarios, pair.reads)]] : [])] });
  }

  const h = headline(report);
  const swRow = e ? bySuite(report, 'splitwise').filter((r) => r.adapter.name === e.adapter.name && !wholeHistory(r))
    .sort((a, b) => byCodeUnit(newestRun(b), newestRun(a)))[0] ?? null : null;
  const swCeil = swRow ? ceilingOf(report, 'splitwise', swRow) : null;
  const whole = bySuite(report, 'splitwise').find((r) => r.adapter.kind === 'majordomus' && wholeHistory(r)) ?? null;
  if (!h.splitwise || !swRow) {
    out.push({ id: 'splitwise', title: 'Splitwise', text: S.swNone, data: [] });
  } else {
    const sw = h.splitwise;
    const parts = [S.swScore(F.pct(sw.accuracy), S.swScope(sw.held_out, sw.strength === 'weak', sw.scenarios), sw.errors)];
    if (sw.held_out) parts.push(S.swDesign(F.pct(sw.design)));
    if (whole && swRow.budget) parts.push(S.swWhole(Math.round(whole.budget.mean_used), swRow.budget.tokens, F.pct(swRow.budget.fits_budget_share, 0), Boolean(swRow.budget.fits_budget_share)));
    // the ceiling of the same half the figure is stated for, never of a different set of reads
    const ceilHalf = sw.held_out ? swCeil?.partitions?.find((x) => x.name === 'held_out') ?? null : null;
    if (ceilHalf) parts.push(S.swCeilHalf(F.pct(ceilHalf.accuracy_all_reads.mean), F.pct(swCeil.accuracy_all_reads.mean)));
    else if (swCeil) parts.push(S.swCeil(F.pct(swCeil.accuracy_all_reads.mean), sw.held_out));
    if (h.xmemory.accuracy != null) parts.push(S.swXmemory(F.pct(h.xmemory.accuracy, 1)));
    out.push({ id: 'splitwise', title: 'Splitwise', text: parts.join(' '),
      data: [[labelOf(swRow), F.pct(sw.accuracy)],
        ...(sw.held_out ? [[S.designHalf, F.pct(sw.design)]] : []),
        ...(whole ? [[S.wholeTokens, String(Math.round(whole.budget.mean_used))]] : []),
        ...(swCeil ? [['full-history', F.pct(swCeil.accuracy_all_reads.mean)]] : []),
        [S.xmemoryPub, F.pct(h.xmemory.accuracy, 1)]] });
  }

  // the Splitwise row by question form, when the report carries the breakdown
  const forms = swRow?.by_form ? FORM_ORDER.filter((f) => swRow.by_form[f]) : [];
  if (forms.length) {
    const said = forms.map((f) => S.formOf(F.pct(swRow.by_form[f].accuracy_all_reads), swRow.by_form[f].reads, S.formWords[f]));
    out.push({ id: 'forms', title: S.forms, text: S.formsText(labelOf(swRow), said.join(', ')),
      data: forms.map((f) => [S.formLabel(f, swRow.by_form[f].reads), F.pct(swRow.by_form[f].accuracy_all_reads)]) });
  }

  // Majordomus as a structured store beside recall at the same budget
  const structured = bySuite(report, 'splitwise').filter((r) => /^majordomus-structured-\d+$/.test(r.adapter.name))
    .sort((a, b) => a.budget?.tokens - b.budget?.tokens || byCodeUnit(labelOf(a), labelOf(b)));
  if (structured.length) {
    const recallAt = (r) => bySuite(report, 'splitwise')
      .filter((x) => x.adapter.name === `majordomus-recall-${r.budget?.tokens}` && (!r.build || x.build === r.build))
      .sort((a, b) => byCodeUnit(newestRun(b), newestRun(a)))[0] ?? null;
    const said = structured.map((r) => { const rc = recallAt(r); return S.atBudget(F.pct(r.accuracy_all_reads.mean), r.budget?.tokens ?? null, rc ? F.pct(rc.accuracy_all_reads.mean) : null); });
    // by question form, the largest budget that has both breakdowns, beside recall at it
    const formed = structured.filter((r) => r.by_form && recallAt(r)?.by_form).at(-1) ?? null;
    const fr = formed ? recallAt(formed) : null;
    const byForm = formed ? FORM_ORDER.filter((f) => formed.by_form[f] && fr.by_form[f])
      .map((f) => S.formVs(S.formWords[f], F.pct(formed.by_form[f].accuracy_all_reads), F.pct(fr.by_form[f].accuracy_all_reads))) : [];
    const cost = structured[0].cost?.per_correct_answer_usd;
    out.push({ id: 'structured', title: S.structured,
      text: S.structuredText(said.join('; '), formed?.budget.tokens, byForm.length ? byForm.join(', ') : null,
        cost != null ? F.usd(cost) : null, structured[0].budget?.tokens),
      data: structured.map((r) => [labelOf(r), F.pct(r.accuracy_all_reads.mean)]) });
  }

  const worse = measuredWorse(report);
  const v = versionOf(lead ?? {}) ?? full.methodology_version;
  const elsewhere = measuredWorse(full).filter((w) => !worse.some((x) => x.suite === w.suite && x.mine === w.mine && x.other === w.other)).length;
  const otherVersions = elsewhere ? S.elsewhere(elsewhere) : '';
  // the same losses under F1 everywhere, so a loss only F1 measures on Splitwise is not hidden
  const worseF1 = measuredWorse(report, 'f1');
  const lossWords = (w) => S.lossWords(w.mine, w.other, S.suiteWords(w.suite), S.metricWords[w.metric], F.band(w), unequal(report, w.mine, w.other));
  const f1Only = worseF1.filter((w) => !worse.some((x) => x.suite === w.suite && x.mine === w.mine && x.other === w.other));
  const f1Note = f1Only.length ? S.f1Note(worseF1.length, f1Only.slice(0, 3).map(lossWords).join('; ')) : '';
  out.push({ id: 'worse', title: S.worse,
    text: worse.length
      ? S.worseText(v, worse.length, worse.slice(0, 3).map(lossWords).join('; '), f1Note, otherVersions)
      : S.noWorseText(v, f1Only.length ? { n: worseF1.length, list: f1Only.slice(0, 3).map(lossWords).join('; ') } : null, otherVersions),
    data: [...worse, ...f1Only].slice(0, 8).map((w) => [S.worseLabel(w.mine, w.other, S.suiteWords(w.suite), S.metricWords[w.metric]), F.band(w)]) });

  const fail = [e, swRow].filter(Boolean);
  out.push({ id: 'failures', title: S.failures,
    text: fail.length ? fail.map((r) => failuresSentence(r, lang)).join(' ') : S.failEmpty,
    data: fail.map((r) => [S.failLabel(labelOf(r), words(r.suite)), S.failListed(r.failures.length)]) });

  if (e) {
    const tok = e.tokens?.synthesis_input_per_read ?? null;
    const ceilTok = ceil?.tokens?.synthesis_input_per_read ?? null;
    const parts = [S.costText(F.usd(e.cost.per_correct_answer_usd)),
      S.latText(F.ms(e.latency.read_end_to_end.p50_ms), F.ms(e.latency.read_end_to_end.p95_ms), F.ms(e.latency.retrieval?.p50_ms))];
    if (tok != null && ceilTok != null) parts.push(S.tokText(Math.round(tok), Math.round(ceilTok)));
    const L = S.costLabels;
    out.push({ id: 'cost', title: S.cost, text: parts.join(' '),
      data: [[L[0], F.usd(e.cost.per_correct_answer_usd)],
        [L[1], `${F.ms(e.latency.read_end_to_end.p50_ms)} / ${F.ms(e.latency.read_end_to_end.p95_ms)}`],
        [L[2], F.ms(e.latency.retrieval?.p50_ms)],
        ...(tok != null ? [[L[3], String(Math.round(tok))]] : [])] });
  }
  return out;
}

function storyHtml(report, lang = 'en') {
  return story(report, lang).map((p) => `<article class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-5" id="story-${esc(p.id)}">
<h3 class="text-lg font-semibold">${esc(p.title)}</h3>
<p class="mt-2 max-w-prose text-[var(--mj-body)]">${esc(p.text)}</p>
${p.data.length ? `<dl class="mt-3 grid gap-y-1 text-sm">${p.data.map(([k, v]) => `<div class="flex justify-between gap-3 border-b border-[var(--mj-line)] py-1"><dt class="text-[var(--mj-muted)] [overflow-wrap:break-word]">${esc(k)}</dt><dd class="text-right font-medium tabular-nums">${esc(v)}</dd></div>`).join('')}</dl>` : ''}
</article>`).join('\n');
}

// What each term on the page means, in English: the glossary itself is explain.mjs's TERMS,
// one definition per language. Definitions, not figures: every figure is in the data.
export const GLOSSARY = Object.values(TERMS).map((x) => x.en);

// One chart in its frame: title, what it shows in a sentence, its controls, maximize.
function chartFrame({ id, lang = 'en', controls = '', tall = false, under = null }) {
  return `<section class="frame rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4 shadow-xs" id="frame-${id}">
<div class="flex flex-wrap items-center gap-3 pb-1">
<h3 class="mr-auto text-lg font-semibold">${esc(t(lang, `${id}.title`))}</h3>
${controls}${maximizeButton(lang)}
</div>
<p class="pb-2 text-sm text-[var(--mj-muted)]">${esc(t(lang, `${id}.intro`))}</p>
${explainer(id, lang, under)}
<div class="fig${tall ? ' tall' : ''}"><div class="chart" id="chart-${id}" role="img" aria-label="${esc(t(lang, `${id}.aria`))}"></div></div>
<p class="pt-2 text-sm text-[var(--mj-muted)]" id="${id}-note"></p>
</section>`;
}

const maximizeButton = (lang) => `<button type="button" data-bench="maximize" class="maximize rounded-lg border border-[var(--mj-line)] px-3 py-2 text-sm hover:bg-[var(--mj-sunken)]" aria-label="${esc(t(lang, 'maximize.aria'))}" data-max="${esc(t(lang, 'maximize'))}" data-restore="${esc(t(lang, 'restore'))}">${esc(t(lang, 'maximize'))}</button>`;

// The sections in reading order: what was found, the scores, whether a difference is real,
// then why (budget, breakdown), at what price, the reads behind it, every number, the method.
const SECTIONS = ['summary', 'scores', 'differences', 'budget', 'breakdown', 'cost', 'failures',
  'data', 'method', 'glossary'];

// The budgets at which the structured store ran under the stated version, on any suite: the
// options of the chart that sets it beside recall of the same build.
export function structuredBudgets(report) {
  return [...new Set(report.results.filter((r) => r.methodology_version === report.methodology_version
    && /^majordomus-structured-\d+$/.test(r.adapter.name) && r.budget?.tokens).map((r) => r.budget.tokens))]
    .sort((a, b) => a - b);
}

// The title and description a search result shows, in the page's language.
function seoOf(h, lang) {
  if (lang === 'en') return { title: `${h.title} | Majordomus memory benchmark`, description: `${h.title}. ${h.finding}` };
  const f1 = h.e2e ? `${(h.e2e.f1 * 100).toFixed(2).replace('.', ',')} %` : null;
  const title = f1 ? `Majordomus dosahuje ${f1} F1 v paměťovém benchmarku xmemory end-to-end`
    : 'Majordomus zatím nemá zaznamenaný běh paměťového benchmarku xmemory';
  return { title: `${title} | Paměťový benchmark Majordomu`,
    description: `${title}. Každé číslo je odvozené ze zaznamenaných běhů na veřejných datech xmemory, s párovými intervaly, rozpadem selhání, cenou, latencí a postupem, jak měření zopakovat.` };
}

// A section's head: its title, one sentence of what it is for, and the explainer under it.
const sectionHead = (lang, key, explain = null, level = 'h2') => `<div class="space-y-2">
<${level} class="text-2xl font-semibold tracking-tight">${esc(t(lang, `${key}.h`))}</${level}>
<p class="max-w-prose text-[var(--mj-muted)]">${esc(t(lang, `${key}.p`))}</p>
${explain ? explainer(explain, lang) : ''}
</div>`;

const card = 'rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4 shadow-xs';
const select = 'rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base focus:border-[var(--mj-accent)] focus:ring-[var(--mj-accent)]';

export function renderPage(report, design = designOf(), lang = 'en', file = 'index.html') {
  const h = headline(report);
  const sb = structuredBudgets(report);
  const seo = seoOf(h, lang);
  const cdn = 'https://cdn.jsdelivr.net/npm';
  const T = (k, ...a) => t(lang, k, ...a);
  const option = (k, v) => `<option value="${v}">${esc(T(`${k}.${v}`))}</option>`;
  return `<!DOCTYPE html>
<html lang="${lang}" data-theme-class="${esc(design.themeClass)}" data-theme-key="${esc(design.themeKey)}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(seo.title)}</title>
${headMeta(report, { title: seo.title, description: seo.description, lang, themeKey: design.themeKey })}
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
   LAYOUT title and four figures, then the findings, the scores and whether they differ, why, at
   what price, the reads behind them, every number, the method and the words */
*{box-sizing:border-box;min-width:0}
body{margin:0;background:var(--mj-bg);color:var(--mj-fg);font:16px/1.55 Manrope,ui-sans-serif,system-ui,sans-serif;overflow-x:clip}
h1{font-size:clamp(28px,4vw,44px);line-height:1.08;letter-spacing:-.02em;text-wrap:balance}
h2,h3{text-wrap:balance}
.num{font-variant-numeric:tabular-nums;white-space:nowrap}
.key{background:var(--mj-accent-soft);border-color:var(--mj-accent-line);color:var(--mj-fg)}
.key dt,.key p{color:var(--mj-body)}
.scroll,pre{overflow-x:auto}
code{overflow-wrap:anywhere}.scroll table code{overflow-wrap:break-word}
.fig{position:relative;min-height:380px}
.fig.tall{min-height:520px}
html{scroll-padding-top:72px;scroll-behavior:smooth}
.fig>.chart{position:absolute;inset:0}
.frame.max{position:fixed;inset:0;z-index:60;border-radius:0;display:flex;flex-direction:column;overflow:auto}
.frame.max .fig{flex:1}
.explain[open]>summary{margin-bottom:.25rem}
.explain>summary::marker{color:var(--mj-accent)}
.permalink{text-decoration:none}
:target{scroll-margin-top:72px}
html[data-depth=plain] [data-level=technical],html[data-depth=plain] [data-level=scientific],html[data-depth=technical] [data-level=scientific]{display:none}
[data-level=scientific] dd{font-family:ui-serif,Georgia,serif;font-size:.95em}
.doc p,.doc ul,.doc ol,.doc pre,.doc .scroll,.doc blockquote{margin:.6rem 0}
.doc ul{list-style:disc;padding-left:1.25rem}.doc ol{list-style:decimal;padding-left:1.25rem}
.doc li{margin:.2rem 0}.doc h4,.doc h5{font-weight:600;margin:1rem 0 .4rem}
.doc table{width:100%;font-size:.875rem;border-collapse:collapse}.doc th,.doc td{border-bottom:1px solid var(--mj-line);padding:.35rem .5rem;vertical-align:top}
.doc blockquote{border-left:3px solid var(--mj-line);padding-left:.75rem;color:var(--mj-body)}
.doc code,.explain code{font-size:.85em;background:var(--mj-sunken);border-radius:.25rem;padding:.05rem .25rem}
pre.code{background:var(--mj-sunken);border-radius:.5rem;padding:.75rem;font-size:.8125rem;line-height:1.5}
pre.code code{background:none;padding:0;white-space:pre}
a.term-auto{text-decoration:underline dotted;text-underline-offset:3px}
.hl-cmd{color:var(--mj-accent);font-weight:600}.hl-flag{color:#b45309}.hl-str,.hl-str{color:#047857}
.hl-com{color:var(--mj-muted);font-style:italic}.hl-var,.hl-key{color:#7c3aed}.hl-num,.hl-lit{color:#be123c}
.dark .hl-flag{color:#fbbf24}.dark .hl-str{color:#34d399}.dark .hl-var,.dark .hl-key{color:#c4b5fd}.dark .hl-num,.dark .hl-lit{color:#fb7185}
#method-diagram svg{max-width:100%;height:auto;margin:0 auto}
#method-diagram g.node:focus-visible{outline:2px solid var(--mj-accent);outline-offset:2px}
@media(max-width:600px){table{font-size:13px}.fig{min-height:320px}}
@media(prefers-reduced-motion:reduce){*{transition:none!important;scroll-behavior:auto!important}}
@media print{nav,.maximize,.permalink,#drawer,.explain>summary{display:none}.explain{display:block}.explain>dl{display:grid}}
</style>
</head>
<body id="top">
<a href="#sec-summary" class="sr-only focus:not-sr-only focus:absolute focus:left-2 focus:top-2 focus:z-80 focus:rounded-lg focus:bg-[var(--mj-raised)] focus:p-2">${lang === 'cs' ? 'Přeskočit na obsah' : 'Skip to the content'}</a>
<main class="mx-auto max-w-screen-xl px-4 sm:px-6 py-8 space-y-10">
${landing(report, { lang, sections: SECTIONS.map((k) => [`sec-${k}`, T(`nav.${k}`)]), h, controls: `<label class="sr-only" for="versions">${esc(T('versions.label'))}</label>
<select id="versions" data-bench="versions" x-model="$store.bench.versions" class="${select} py-1.5 pe-10 text-sm">
<option value="current">${esc(T('versions.current', report.methodology_version))}</option>
<option value="all">${esc(T('versions.all'))}</option>
</select>
${depthSwitch(lang)}${themeToggle(lang)}${languageSwitch(lang, file)}` })}

<section id="sec-summary" class="space-y-4">
${sectionHead(lang, 'summary', 'summary')}
<div class="grid gap-4 lg:grid-cols-2">
${storyHtml(report, lang)}
</div>
</section>

<section id="sec-scores" class="space-y-4">
${sectionHead(lang, 'scores')}
<section class="frame ${card}" id="frame-score" x-data>
<div class="flex flex-wrap items-center gap-3 pb-1">
<h3 class="mr-auto text-lg font-semibold">${esc(T('score.title'))}</h3>
<label class="sr-only" for="metric">${esc(T('metric.label'))}</label>
<select id="metric" data-bench="metric" x-model="$store.bench.metric" class="${select}">
${['f1', 'accuracy', 'strict_accuracy', 'hallucination_rate'].map((m) => option('metric', m)).join('\n')}
</select>
${maximizeButton(lang)}
</div>
${explainer('score', lang)}
<div class="fig"><div class="chart" id="chart-score" role="img" aria-label="${esc(T('score.aria'))}"></div></div>
<p class="pt-2 text-sm text-[var(--mj-muted)]" id="score-note"></p>
</section>
</section>

<section id="sec-differences" class="space-y-4">
${sectionHead(lang, 'differences')}
${chartFrame({ id: 'forest', lang, tall: true, controls: `<label class="sr-only" for="forest">${esc(T('forest.label'))}</label><select id="forest" data-bench="forest" x-data x-model="$store.bench.forest" class="${select}">${option('forest', 'rivals')}${option('forest', 'all')}</select>` })}
${chartFrame({ id: 'matrix', lang })}
<section class="${card}">
<h3 class="pb-1 text-lg font-semibold">${esc(T('paired.h'))}</h3>
${explainer('paired', lang)}
${pairedTable(report, lang)}
</section>
</section>

<section id="sec-budget" class="space-y-4">
${sectionHead(lang, 'budget')}
<div class="grid gap-6 lg:grid-cols-2">
${chartFrame({ id: 'budget', lang })}
${chartFrame({ id: 'rungs', lang })}
${chartFrame({ id: 'halves', lang, under: halvesUnder(report, lang) })}
${chartFrame({ id: 'forms', lang })}
${chartFrame({ id: 'structured', lang, controls: sb.length ? `<label class="sr-only" for="sbudget">${esc(T('structured.budget'))}</label><select id="sbudget" data-bench="sbudget" x-data x-model.number="$store.bench.sbudget" class="${select}">${sb.map((b) => `<option value="${b}">${esc(T('tokens.n', b))}</option>`).join('')}</select>` : '' })}
${chartFrame({ id: 'tokens', lang })}
</div>
</section>

<section id="sec-breakdown" class="space-y-4">
${sectionHead(lang, 'breakdown')}
<div class="grid gap-6 lg:grid-cols-2">
<section class="frame ${card}" id="frame-slice" x-data>
<div class="flex flex-wrap items-center gap-3 pb-1">
<h3 class="mr-auto text-lg font-semibold">${esc(T('slice.title'))}</h3>
<label class="sr-only" for="slice">${esc(T('slice.label'))}</label>
<select id="slice" data-bench="slice" x-model="$store.bench.slice" class="${select}">${option('slice', 'by_category')}${option('slice', 'by_domain')}</select>
${maximizeButton(lang)}
</div>
${explainer('slice', lang)}
<div class="fig"><div class="chart" id="chart-slice" role="img" aria-label="${esc(T('slice.aria'))}"></div></div>
</section>
<section class="frame ${card}" id="frame-taxonomy">
<div class="flex flex-wrap items-center gap-3 pb-1">
<h3 class="mr-auto text-lg font-semibold">${esc(T('taxonomy.title'))}</h3>
${maximizeButton(lang)}
</div>
${explainer('taxonomy', lang)}
<div class="fig"><div class="chart" id="chart-taxonomy" role="img" aria-label="${esc(T('taxonomy.aria'))}"></div></div>
</section>
</div>
</section>

<section id="sec-cost" class="frame ${card}">
<div class="flex flex-wrap items-center gap-3 pb-1">
<h2 class="mr-auto text-xl font-semibold">${esc(T('cost.h'))}</h2>
${maximizeButton(lang)}
</div>
${explainer('tradeoff', lang)}
<div class="fig"><div class="chart" id="chart-tradeoff" role="img" aria-label="${esc(T('cost.aria'))}"></div></div>
</section>

<section id="sec-failures" class="${card}">
<div class="flex flex-wrap items-end gap-3 pb-1">
<h2 class="mr-auto text-xl font-semibold">${esc(T('failures.h'))}</h2>
<div class="min-w-0 max-w-full"><label for="f-adapter" class="block text-sm text-[var(--mj-muted)]">${esc(T('failures.adapter'))}</label>
<select id="f-adapter" data-bench="filter-select" class="max-w-full ${select}"></select></div>
<div class="min-w-0 max-w-full"><label for="f-class" class="block text-sm text-[var(--mj-muted)]">${esc(T('failures.class'))}</label>
<select id="f-class" data-bench="filter-select" class="max-w-full ${select}"></select></div>
<div><label for="f-q" class="block text-sm text-[var(--mj-muted)]">${esc(T('failures.search'))}</label>
<input id="f-q" data-bench="filter-search" type="search" class="${select}" placeholder="${esc(T('failures.placeholder'))}"></div>
</div>
${explainer('failures', lang)}
<p class="pb-2 text-sm text-[var(--mj-muted)]" id="f-count" aria-live="polite"></p>
<div class="scroll"><table class="w-full text-sm">
<thead><tr class="border-b border-[var(--mj-line)] text-left">${T('failures.th').map((x, i) => `<th class="py-2${i === 5 ? ' text-right' : ' pr-3'}">${esc(x)}</th>`).join('')}</tr></thead>
<tbody id="f-rows"></tbody></table></div>
</section>

<section id="sec-data" class="${card}">
<h2 class="text-xl font-semibold">${esc(T('data.h'))}</h2>
<p class="max-w-prose pb-1 text-[var(--mj-muted)]">${esc(T('data.p'))}</p>
${explainer('data', lang)}
${dataTable(report, lang)}
</section>

<section id="sec-method" class="grid gap-6 lg:grid-cols-2">
${methodBlock(report, lang)}
<div class="${card} space-y-4">
<h2 class="text-xl font-semibold">${esc(T('published.h'))}</h2>
${explainer('published', lang)}
${publishedTables(report, lang)}
</div>
<div class="${card} space-y-4">
<h2 class="text-xl font-semibold">${esc(T('method.h'))}</h2>
${explainer('method', lang)}
<div class="scroll"><table class="w-full text-sm"><tbody>${provenance(report, lang)}</tbody></table></div>
<div class="flex items-center justify-between"><h3 class="font-semibold">${esc(T('reproduce.h'))}</h3>
<button type="button" id="copy" data-bench="copy" data-copied="${esc(T('copied'))}" data-fail="${esc(T('copy.fail'))}" class="rounded-lg bg-[var(--mj-accent-fill)] px-3 py-2 text-sm font-medium text-[var(--mj-on-accent)] hover:bg-[var(--mj-accent-strong)]">${esc(T('copy'))}</button></div>
<div class="overflow-x-auto" tabindex="0"><pre class="code rounded-lg bg-[var(--mj-sunken)] p-3 text-sm" data-lang="shell" tabindex="0"><code id="repro">${highlight(reproduce(report), 'shell')}</code></pre></div>
<p class="text-sm text-[var(--mj-muted)]">${esc(T('method.judge', report.results[0]?.llm.judge_model ?? T('not.recorded')))}</p>
</div>
</section>

<section class="${card}" id="sec-glossary">
<h2 class="pb-2 text-xl font-semibold">${esc(T('glossary.h'))}</h2>
${glossary(lang)}
</section>
${pageFooter(report, lang, file)}
</main>

<div id="drawer" class="fixed top-0 right-0 z-70 h-screen w-full max-w-xl overflow-y-auto bg-[var(--mj-raised)] p-5 shadow-lg transition-transform translate-x-full" tabindex="-1" aria-labelledby="drawer-title" role="dialog">
<div class="flex items-start justify-between gap-3"><h2 id="drawer-title" class="text-lg font-semibold"></h2>
<button type="button" id="drawer-close" data-bench="drawer-close" class="shrink-0 whitespace-nowrap rounded-lg px-3 py-2 text-sm border border-[var(--mj-line)]" aria-label="${esc(T('drawer.close'))}">${esc(T('drawer.close'))}</button></div>
<dl id="drawer-body" class="mt-4 space-y-3 text-sm"></dl>
</div>

<script type="application/json" id="bench-data">${pageData(report, lang)}</script>
<script type="application/json" id="explain-ui">${explainUi(lang)}</script>
<script src="${cdn}/echarts@${VERSIONS.echarts}/dist/echarts.min.js"></script>
<script src="${cdn}/flowbite@${VERSIONS.flowbite}/dist/flowbite.min.js"></script>
<script src="${cdn}/mermaid@${VERSIONS.mermaid}/dist/mermaid.min.js"></script>
<script>${EXPLAIN_CLIENT}</script>
<script>${CLIENT}</script>
<script>${DATA_CLIENT}</script>
<script>${MERMAID_CLIENT}</script>
<script type="application/json" id="term-forms">${JSON.stringify(formsJson(lang, `${TERM_DIR}/`)).replace(/</g, '\\u003c')}</script>
<script>${LINKER}</script>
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
const W = D.words;
const METRIC = W.metric;
// a sentence of the page's words with its figures put in
const say = (s, v) => String(s).replace(/\{(\w+)\}/g, (m, k) => (v && k in v ? v[k] : m));
const loc = (x, d) => x.toLocaleString(D.locale, { minimumFractionDigits: d, maximumFractionDigits: d });
// the view's state: suite, metric, breakdown and comparisons live in an Alpine store that the
// controls bind to; the failure filters are this script's own
const Q = new URLSearchParams(location.search);
const pickQ = (k, ok, d) => (ok.includes(Q.get(k)) ? Q.get(k) : d);
const st = { suite: pickQ('suite', ['end_to_end', 'splitwise'], location.hash === '#splitwise' ? 'splitwise' : 'end_to_end'), metric: null, slice: pickQ('slice', ['by_category', 'by_domain'], 'by_category'), forest: pickQ('forest', ['rivals', 'all'], 'rivals'), versions: pickQ('versions', ['current', 'all'], 'current'), sbudget: null, adapter: null, cls: '', q: '' };
st.metric = pickQ('metric', ['f1', 'accuracy', 'strict_accuracy', 'hallucination_rate'], D.primary[st.suite]);
// the version a result or comparison was recorded under is in scope, or every version is
const inScope = (v) => st.versions === 'all' || (v == null ? D.version : v) === D.version;
const kindOf = new Map(D.results.map((r) => [r.adapter.name, r.adapter.kind]));

// one door: the only echarts.init on the page
const charts = {};
function ecInit(id) {
  const el = document.getElementById(id);
  if (!el || el.clientWidth === 0) return null;
  if (!charts[id]) {
    const c = echarts.init(el, null, { renderer: 'canvas' });
    const raw = c.setOption.bind(c);
    // category labels never take more than about two fifths of the box, and value labels thin
    // out on a narrow screen, so a phone still sees the marks and not only their names
    const fit = (opt) => {
      const w = el.clientWidth;
      const each = (ax, f) => (Array.isArray(ax) ? ax.map(f) : ax ? f(ax) : ax);
      const cat = (ax) => (ax.type === 'category' ? { ...ax, axisLabel: { ...ax.axisLabel, width: Math.min((ax.axisLabel && ax.axisLabel.width) || 300, Math.round(w * 0.38)), overflow: 'truncate', ellipsis: '\u2026' } } : ax);
      const val = (ax) => (ax.type !== 'category' && w < 640 ? { ...ax, splitNumber: 3, axisLabel: { ...ax.axisLabel, hideOverlap: true } } : ax);
      return { ...opt, xAxis: each(each(opt.xAxis, cat), val), yAxis: each(each(opt.yAxis, cat), val) };
    };
    let last = null, lastW = el.clientWidth;
    const set = (opt) => { last = opt; raw(fit(opt), true); };
    c.setOption = (opt) => set(Object.assign({
      animationDuration: reduced ? 0 : 850, animationEasing: 'cubicOut',
      animationDurationUpdate: reduced ? 0 : 380,
      animationDelay: (i) => (reduced ? 0 : Math.min(i * 14, 420)),
      aria: { enabled: true, label: { description: el.getAttribute('aria-label') } },
      textStyle: { fontFamily: 'Manrope, ui-sans-serif, system-ui, sans-serif', fontSize: 13 },
    }, opt));
    const ro = new ResizeObserver(() => {
      c.resize();
      if (last && Math.abs(el.clientWidth - lastW) > 40) { lastW = el.clientWidth; set(last); }
    });
    ro.observe(el);
    charts[id] = c;
    document.dispatchEvent(new CustomEvent('bench:chart', { detail: { id, chart: c } }));
  }
  return charts[id];
}

const rows = () => D.results.filter((r) => r.suite === st.suite && inScope(r.methodology_version));
// accuracy over every read, an errored read counted wrong, as the glossary defines it
const value = (r, m) => (m === 'f1' ? r.f1.mean : m === 'accuracy' ? r.accuracy_all_reads.mean : r.pooled[m]);
const spread = (r, m) => (m === 'f1' ? r.f1.stddev : m === 'accuracy' ? r.accuracy_all_reads.stddev : null);
// accuracy counts an errored read as wrong, in every chart as in every figure
const sliceValue = (s, m) => (m === 'f1' ? s.micro.f1 : m === 'accuracy' ? s.accuracy_all_reads : s[m]);
const fmt = (x) => loc(x * 100, 2) + '\u00a0%';
function publishedRows() {
  if (st.metric !== D.primary[st.suite]) return [];
  const t = D.published.find((p) => (st.suite === 'end_to_end' ? p.columns.includes('f1') : p.columns.length === 1 && p.columns[0] === 'accuracy'));
  return t ? t.rows.map((r) => ({ name: r.system + ' (' + W.published + ')', v: r[st.metric] / 100 })) : [];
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
    yAxis: { type: 'category', data: all.map((d) => d.name), axisLabel: { color: t.ink, width: 300, overflow: 'truncate' }, axisLine: { lineStyle: { color: t.grid } } },
    tooltip: { trigger: 'item', formatter: (p) => { const d = all[p.dataIndex]; return esc(d.name) + '<br>' + fmt(d.v) + (d.sd != null ? ' ± ' + loc(d.sd * 100, 2) + ' pt ' + say(W.over_runs, { n: d.runs }) : d.pub ? '<br>' + W.reported : ''); } },
    series: [{ type: 'bar', barMaxWidth: 22,
      data: all.map((d) => ({ value: d.v, itemStyle: { color: colour(d), decal: d.pub ? { symbol: 'rect', dashArrayX: [1, 0], dashArrayY: [2, 4], rotation: -0.7, color: t.bg } : null } })),
      label: { show: true, position: 'right', color: t.ink, formatter: (p) => { const d = all[p.dataIndex]; return fmt(d.v) + (d.sd != null && d.runs > 1 ? ' ± ' + loc(d.sd * 100, 2) : ''); } } }],
  });
  c.off('click');
  c.on('click', (p) => { const d = all[p.dataIndex]; if (!d.pub) { st.adapter = d.name; renderFailures(); $('#f-rows').scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'center' }); } });
  $('#score-note').textContent = st.metric === D.primary[st.suite]
    ? W.score_note
    : say(W.score_only, { m: METRIC[st.metric] });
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
    tooltip: { formatter: (p) => esc(rs[p.value[1]].adapter.name) + '<br>' + esc(keys[p.value[0]]) + ': ' + fmt(p.value[2]) + ' ' + say(W.over_reads, { n: p.value[3] }) },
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
    xAxis: { type: 'log', name: W.p95_axis, nameLocation: 'middle', nameGap: 28, nameTextStyle: { color: t.muted }, axisLabel: { color: t.muted }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'value', name: W.usd_axis, nameTextStyle: { color: t.muted }, axisLabel: { color: t.muted, formatter: (v) => '$' + v.toFixed(3) }, splitLine: { lineStyle: { color: t.grid } } },
    tooltip: { formatter: (p) => { const r = rs[p.dataIndex]; return esc(r.adapter.name) + '<br>' + METRIC[D.primary[st.suite]] + ' ' + fmt(value(r, D.primary[st.suite])) + '<br>p95 ' + Math.round(r.latency.read_end_to_end.p95_ms).toLocaleString(D.locale) + ' ms<br>$' + loc(r.cost.per_correct_answer_usd, 4) + ' ' + W.per_correct; } },
    series: [{ type: 'scatter',
      data: rs.map((r) => ({ name: r.adapter.name, value: [Math.max(1, r.latency.read_end_to_end.p95_ms), r.cost.per_correct_answer_usd], symbolSize: 10 + 30 * value(r, D.primary[st.suite]), itemStyle: { color: kindColour(t, r.adapter.kind) } })),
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
  if (cv.published != null) marks.push({ yAxis: cv.published, name: W.xmemory_pub, lineStyle: { type: 'dotted', color: t.muted }, label: { formatter: say(W.xmemory_reported, { v: fmt(cv.published) }), color: t.muted, position: 'insideStartTop' } });
  const series = cv.series.map((s, i) => ({ name: s.name, type: 'line', symbolSize: 10,
    lineStyle: { width: order[i] ? 3 : 2, type: order[i] ? 'solid' : 'dashed', color: colours[i] },
    itemStyle: { color: colours[i] },
    data: s.points.map((p) => ({ value: [String(p.budget), p.value], symbol: isWhole(p) ? 'emptyCircle' : 'circle', p })),
    markLine: i === 0 ? { symbol: 'none', silent: true, data: marks } : undefined }));
  if (!series.length) series.push({ name: W.no_budgeted, type: 'line', data: [], markLine: { symbol: 'none', silent: true, data: marks } });
  c.setOption({
    grid: { left: 8, right: 24, top: 48, bottom: 36, containLabel: true },
    legend: { top: 0, type: 'scroll', textStyle: { color: t.ink } },
    xAxis: { type: 'category', data: cv.budgets.map(String), name: W.budget_axis, nameLocation: 'middle', nameGap: 26, nameTextStyle: { color: t.muted }, axisLabel: { color: t.ink }, axisLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'value', min: 0, max: 1, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } },
    tooltip: { trigger: 'item', formatter: (q) => { const p = q.data.p; return esc(p.label) + '<br>' + METRIC[cv.metric] + ' ' + fmt(p.value) + ' ' + say(W.over_runs_any, { n: p.runs }) + (p.fits != null ? '<br>' + say(W.fit_whole, { p: Math.round(p.fits * 100) }) + (isWhole(p) ? W.whole_synth : '') : '') + (p.used != null ? '<br>' + say(W.handed, { n: Math.round(p.used) }) : ''); } },
    series,
  });
  $('#budget-note').textContent = cv.series.length ? '' : W.budget_none;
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
  $('#rungs-note').textContent = rs.length ? rs.map((r) => say(W.rungs_note, { a: r.adapter.name, n: total(r), r: r.pooled.reads })).join('; ') : W.rungs_none;
}

function renderHalves() {
  const c = ecInit('chart-halves'); if (!c) return;
  const t = theme();
  const key = D.primary[st.suite];
  const rs = rows().slice().sort((a, b) => value(a, key) - value(b, key));
  const part = (r, n) => { const p = (r.partitions || []).find((x) => x.name === n); return p ? (key === 'f1' ? p.f1 && p.f1.mean : p.accuracy_all_reads.mean) : null; };
  const split = rs.some((r) => (r.partitions || []).length);
  const defs = split ? [['design', W.design, t.pal[6]], ['held_out', W.held_out, t.pal[0]]] : [];
  const series = defs.map(([n, name, colour]) => ({ name, type: 'bar', barMaxWidth: 14, itemStyle: { color: colour }, data: rs.map((r) => part(r, n)) }));
  series.push({ name: W.every_read, type: 'bar', barMaxWidth: 14, itemStyle: { color: t.pal[2] }, data: rs.map((r) => value(r, key)) });
  c.setOption({
    grid: { left: 8, right: 16, top: 40, bottom: 28, containLabel: true },
    legend: { top: 0, textStyle: { color: t.ink } },
    xAxis: { type: 'value', min: 0, max: 1, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', data: rs.map((r) => r.adapter.name), axisLabel: { color: t.ink } },
    tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' }, valueFormatter: (v) => (v == null ? W.not_measured : fmt(v)) },
    series,
  });
  $('#halves-note').textContent = split ? '' : W.halves_none;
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
    tooltip: { trigger: 'item', formatter: (p) => esc(p.seriesName) + ' · ' + esc(p.name) + ': ' + (p.value == null ? W.not_measured : fmt(p.value)) + (p.data && p.data.reads ? ' ' + say(W.over_reads, { n: p.data.reads }) : '') },
    series: forms.map((f, i) => ({ name: W.form[f] || f, type: 'bar', barMaxWidth: 12, itemStyle: { color: t.pal[[0, 1, 7, 2, 6][FORMS.indexOf(f)]] },
      data: rs.map((r) => (r.by_form[f] ? { value: score(r.by_form[f]), reads: r.by_form[f].reads } : { value: null })) })),
  });
  $('#forms-note').textContent = rs.length ? '' : say(W.forms_none, { v: D.version });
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
    $('#structured-note').textContent = say(W.structured_none, { v: D.version });
    return;
  }
  const score = (a) => (key === 'f1' ? a.micro.f1 : a.accuracy_all_reads);
  const forms = FORMS.filter((f) => pair.s.by_form && pair.r.by_form && pair.s.by_form[f] && pair.r.by_form[f]);
  const cats = forms.map((f) => W.form[f] || f).concat([W.every_read]);
  const at = (r) => forms.map((f) => ({ value: score(r.by_form[f]), reads: r.by_form[f].reads })).concat([{ value: value(r, key), reads: r.pooled.reads }]);
  const bar = (r, name, colour) => ({ name, type: 'bar', barMaxWidth: 18, itemStyle: { color: colour },
    label: { show: true, position: 'right', color: t.ink, formatter: (p) => (p.value == null ? '' : Math.round(p.value * 100) + ' %') }, data: at(r) });
  c.setOption({
    grid: { left: 8, right: 48, top: 40, bottom: 28, containLabel: true },
    legend: { top: 0, textStyle: { color: t.ink } },
    xAxis: { type: 'value', min: 0, max: 1, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', inverse: true, data: cats, axisLabel: { color: t.ink } },
    tooltip: { trigger: 'item', formatter: (p) => esc(p.seriesName) + ' · ' + esc(p.name) + ': ' + fmt(p.value) + ' ' + say(W.over_reads, { n: p.data.reads }) },
    series: [bar(pair.s, pair.s.adapter.name, kindColour(t, pair.s.adapter.kind)), bar(pair.r, pair.r.adapter.name, kindColour(t, pair.r.adapter.kind))],
  }, true);
  const m = D.paired.find((x) => x.suite === st.suite && [x.a, x.b].includes(pair.s.adapter.name) && [x.a, x.b].includes(pair.r.adapter.name));
  const d = m && m[key];
  const sign = d && m.a === pair.s.adapter.name ? 1 : -1;
  const pp = (v) => (v >= 0 ? '+' : '\u2212') + loc(Math.abs(v * 100), 2) + ' pp';
  const paired = !d ? W.no_pair
    : !d.ci ? W.structured_minus + pp(sign * d.difference) + W.no_interval
    : W.structured_minus + pp(sign * d.difference) + ' [' + pp(sign * (sign > 0 ? d.ci[0] : d.ci[1])) + ', ' + pp(sign * (sign > 0 ? d.ci[1] : d.ci[0])) + ']: ' + (d.excludes_zero ? (sign * d.difference > 0 ? W.s_higher : W.s_lower) : W.no_diff);
  $('#structured-note').textContent = say(W.tokens_build, { t: pair.s.budget.tokens, b: pair.s.build || W.not_recorded }) + forms.map((f) => (W.form[f] || f) + ': ' + fmt(score(pair.s.by_form[f])) + ' ' + W.against + ' ' + fmt(score(pair.r.by_form[f]))).join('; ') + (forms.length ? '. ' : '') + paired;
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
    tooltip: { trigger: 'item', formatter: (q) => { const r = rs[q.dataIndex]; return esc(r.adapter.name) + '<br>' + say(W.input_tokens, { n: Math.round(r.tokens.synthesis_input_per_read).toLocaleString(D.locale), m: loc(r.tokens.memories_per_read, 1) }) + '<br>' + METRIC[key] + ' ' + fmt(value(r, key)); } },
    series: [{ type: 'bar', barMaxWidth: 18, data: rs.map((r) => ({ name: r.adapter.name, value: r.tokens.synthesis_input_per_read, itemStyle: { color: kindColour(t, r.adapter.kind) } })),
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
  const unequal = (a, b) => { if (tokensOf(a) === tokensOf(b)) return ''; const w = [tokensOf(a), tokensOf(b)].map((n) => (n == null ? W.no_budget : say(W.tokens_word, { n }))); return say(W.unequal, { a: w[0], b: w[1] }); };
  const metric = key === 'f1' ? W.micro_f1 : W.accuracy;
  const cs = D.paired.filter((x) => x.suite === st.suite && x[key] && inScope(x.methodology_version) && (st.forest === 'all' || maj(x.a) !== maj(x.b)))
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
    tooltip: { trigger: 'item', formatter: (q) => { const p = cs[q.dataIndex]; const pp = (v) => (v >= 0 ? '+' : '−') + loc(Math.abs(v * 100), 2) + ' pp'; return esc(p.a) + ' − ' + esc(p.b) + '<br>' + pp(p.m.difference) + (p.m.ci ? ' [' + pp(p.m.ci[0]) + ', ' + pp(p.m.ci[1]) + ']' : '') + ' ' + say(W.over_reads, { n: p.n }) + '<br>' + say(p.m.ci && p.m.excludes_zero ? W.forest_measured : W.forest_none_m, { m: metric }) + (p.u ? '<br>' + p.u : ''); } },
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
  const tally = (ver) => { const vs = cs.filter((p) => p.v === ver); const m = vs.filter((p) => p.m.ci && p.m.excludes_zero); return say(W.forest_tally, { v: ver, n: vs.length, k: m.length, hi: m.filter((p) => p.m.difference > 0).length, lo: m.filter((p) => p.m.difference < 0).length }); };
  $('#forest-note').textContent = cs.length ? say(W.forest_note, { m: metric, tally: versions.map(tally).join('; '), u: cs.filter((p) => p.u).length }) : W.forest_empty;
}

// every Majordomus adapter against every baseline, at the stated version: a cell per pair,
// coloured by the sign and by whether the interval excludes zero
function renderMatrix() {
  const c = ecInit('chart-matrix'); if (!c) return;
  const t = theme();
  const key = D.primary[st.suite];
  const maj = (n) => String(kindOf.get(n) ?? '').startsWith('majordomus');
  const tokensOf = (l) => { const r = D.results.find((x) => x.adapter.name === l); return r && r.budget ? r.budget.tokens : null; };
  const ps = D.paired.filter((x) => x.suite === st.suite && x[key] && x.methodology_version === D.version && maj(x.a) !== maj(x.b))
    .map((x) => (maj(x.a) ? { a: x.a, b: x.b, m: x[key] } : { a: x.b, b: x.a, m: { difference: -x[key].difference, ci: x[key].ci && [-x[key].ci[1], -x[key].ci[0]], excludes_zero: x[key].excludes_zero } }));
  const order = (side) => [...new Set(ps.map((p) => p[side]))].sort((x, y) => {
    const v = (n) => { const r = rows().find((q) => q.adapter.name === n); return r ? value(r, key) : 0; };
    return v(y) - v(x);
  });
  const ys = order('a').reverse(), xs = order('b');
  const fig = document.getElementById('chart-matrix').parentElement;
  fig.style.minHeight = Math.max(320, ys.length * 56 + 120) + 'px';
  const metric = key === 'f1' ? W.micro_f1 : W.accuracy;
  if (!ps.length) { c.clear(); $('#matrix-note').textContent = say(W.matrix_empty, { v: D.version }); return; }
  const lim = Math.max(0.01, ...ps.map((p) => Math.abs(p.m.difference)));
  const hex = (h, a) => { const n = parseInt(h.slice(1), 16); return 'rgba(' + (n >> 16 & 255) + ',' + (n >> 8 & 255) + ',' + (n & 255) + ',' + a + ')'; };
  const pp = (v) => (v >= 0 ? '+' : '\u2212') + loc(Math.abs(v * 100), 1);
  const data = ps.map((p) => {
    const measured = Boolean(p.m.ci && p.m.excludes_zero);
    const a = measured ? 0.35 + 0.6 * Math.min(1, Math.abs(p.m.difference) / lim) : 0.12;
    const colour = measured ? hex(p.m.difference > 0 ? t.pal[0] : t.pal[7], a) : hex(t.pal[0], 0.0).replace(/,0\)$/, ',0)');
    return { value: [xs.indexOf(p.b), ys.indexOf(p.a), p.m.difference * 100], pair: [p.a, p.b], m: p.m, unequal: tokensOf(p.a) !== tokensOf(p.b),
      itemStyle: { color: measured ? colour : t.bg, borderColor: t.grid, borderWidth: 1 }, label: { color: measured && a > 0.6 ? '#fff' : t.ink } };
  });
  c.resize();
  c.setOption({
    grid: { left: 8, right: 8, top: 8, bottom: 8, containLabel: true },
    xAxis: { type: 'category', position: 'top', data: xs, axisLabel: { color: t.ink, interval: 0, rotate: xs.length > 4 ? 30 : 0 }, splitArea: { show: false } },
    yAxis: { type: 'category', data: ys, axisLabel: { color: t.ink } },
    tooltip: { trigger: 'item', formatter: (q) => { const d = q.data; const m = d.m; return esc(d.pair[0]) + ' \u2212 ' + esc(d.pair[1]) + '<br>' + pp(m.difference) + ' pp' + (m.ci ? ' [' + pp(m.ci[0]) + ', ' + pp(m.ci[1]) + ']' : '') + '<br>' + (m.ci && m.excludes_zero ? W.measured_word : W.noise_word) + (d.unequal ? '<br>\u25c6 ' + W.unequal_word : ''); } },
    series: [{ type: 'heatmap', data, label: { show: true, fontSize: 12, lineHeight: 15, formatter: (q) => { const m = q.data.m; return pp(m.difference) + (q.data.unequal ? ' \u25c6' : '') + (m.ci ? '\n[' + pp(m.ci[0]) + ', ' + pp(m.ci[1]) + ']' : ''); } },
      emphasis: { itemStyle: { borderColor: t.ink, borderWidth: 2 } } }],
  });
  const measured = ps.filter((p) => p.m.ci && p.m.excludes_zero);
  const best = measured.filter((p) => p.m.difference > 0).sort((p, q) => q.m.difference - p.m.difference)[0];
  $('#matrix-note').textContent = say(W.matrix_note, { v: D.version, m: metric, n: ps.length, k: measured.length,
    hi: measured.filter((p) => p.m.difference > 0).length, lo: measured.filter((p) => p.m.difference < 0).length,
    best: best ? best.a + ' \u2212 ' + best.b + ' ' + pp(best.m.difference) + ' pp' : W.none });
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
  $('#f-class').innerHTML = '<option value="">' + esc(W.every_class) + '</option>' + classes.map((k) => '<option value="' + esc(k) + '"' + (k === st.cls ? ' selected' : '') + '>' + esc(k.replace(/_/g, ' ')) + ' (' + r.taxonomy[k] + ')</option>').join('');
  const q = st.q.toLowerCase();
  const list = (r ? r.failures : []).filter((f) => (!st.cls || f.class === st.cls) && (!q || [f.query, f.label, f.prediction].join(' ').toLowerCase().includes(q)));
  $('#f-count').textContent = say(W.failed_count, { n: list.length, all: r ? r.failures.length : 0, a: st.adapter });
  $('#f-rows').innerHTML = list.slice(0, 300).map((f, i) => '<tr class="border-b border-[var(--mj-line)] cursor-pointer hover:bg-[var(--mj-sunken)]" data-i="' + i + '"><td class="py-2 pr-3 num"><button type="button" data-read class="underline decoration-dotted underline-offset-2 hover:text-[var(--mj-accent)]" aria-haspopup="dialog" aria-controls="drawer">' + esc(f.read) + '</button></td><td class="py-2 pr-3">' + esc(f.class.replace(/_/g, ' ')) + '</td><td class="py-2 pr-3">' + esc(f.query) + '</td><td class="py-2 pr-3">' + esc(f.label) + '</td><td class="py-2 pr-3">' + (f.prediction ? esc(f.prediction) : '<em>' + esc(W.empty) + '</em>') + '</td><td class="py-2 text-right num">' + Math.round(f.exact_rate * 100) + ' %</td></tr>').join('');
  // a mouse may press anywhere in the row; the keyboard reaches the button in its first cell. The
  // drawer gives focus back to that button either way
  $('#f-rows').onclick = (e) => { const tr = e.target.closest('tr'); if (tr) { tr.querySelector('button[data-read]').focus(); openDrawer(list[+tr.dataset.i]); } };
}

let drawer = null;
let opener = null;
function openDrawer(f) {
  opener = document.activeElement;
  $('#drawer-title').textContent = st.adapter + ' · ' + f.read;
  const L = D.drawer;
  const items = [[L[0], f.query], [L[1], f.label], [L[2], f.prediction || W.empty], [L[3], f.class.replace(/_/g, ' ')], [L[4], (f.categories || []).join(', ')], [L[5], (f.memories || []).length ? f.memories.join(', ') : W.none], [L[6], f.hallucinated ? W.yes : W.no], [L[7], Math.round(f.exact_rate * 100) + ' %'], [L[8], f.error || W.none], [L[9], 'scripts/memory-bench.mjs run --suite ' + st.suite + ' --adapter ' + ((rows().find((r) => r.adapter.name === st.adapter) || { adapter: {} }).adapter.id || st.adapter) + ' --only ' + f.read.split('#')[0] + ' --runs 1 --out "$TMPDIR/memory-bench-replay"']];
  $('#drawer-body').innerHTML = items.map(([k, v]) => '<div><dt class="text-[var(--mj-muted)]">' + esc(k) + '</dt><dd class="font-medium"><code>' + esc(v) + '</code></dd></div>').join('');
  if (window.Drawer && !drawer) drawer = new window.Drawer($('#drawer'), { placement: 'right', backdrop: true, onHide: () => opener && opener.focus() });
  if (drawer) drawer.show(); else $('#drawer').classList.remove('translate-x-full');
  $('#drawer-close').focus();
}
$('#drawer-close').onclick = () => { if (drawer) drawer.hide(); else { $('#drawer').classList.add('translate-x-full'); if (opener) opener.focus(); } };

const CHARTS = [renderMatrix, renderScore, renderSlice, renderTaxonomy, renderTradeoff, renderBudget, renderRungs, renderHalves, renderForms, renderStructured, renderTokens, renderForest];
function renderCharts() { CHARTS.forEach((f) => f()); }
function renderPaired() {
  const table = document.getElementById('paired-table');
  if (!table) return;
  const q = ($('#p-q') && $('#p-q').value || '').toLowerCase();
  const all = [...table.tBodies[0].rows];
  const match = all.filter((tr) => tr.dataset.suite === st.suite && inScope(tr.dataset.version === '' ? null : +tr.dataset.version) && (!q || tr.textContent.toLowerCase().includes(q)));
  const open = table.dataset.open === 'true';
  all.forEach((tr) => { tr.hidden = true; });
  match.forEach((tr, i) => { tr.hidden = !open && i >= 15; });
  $('#p-count').textContent = say(W.paired_count, { n: open ? match.length : Math.min(15, match.length), all: match.length });
  const more = $('#p-more');
  more.hidden = match.length <= 15;
  more.textContent = open ? W.show_fewer : say(W.show_all, { n: match.length });
}
function renderAll() { renderCharts(); renderFailures(); renderPaired(); }
let pending = null;
const schedule = () => { clearTimeout(pending); pending = setTimeout(renderAll, 30); };

// the store the controls bind to; every change of it redraws, and the suite is in the address
document.addEventListener('alpine:init', () => {
  window.Alpine.store('bench', {
    suite: st.suite, metric: st.metric, slice: st.slice, forest: st.forest, versions: st.versions, sbudget: st.sbudget, section: 'sec-summary',
    setSuite(s) { this.suite = s; this.metric = D.primary[s]; },
  });
  const B = window.Alpine.store('bench');
  window.Alpine.effect(() => {
    const suite = B.suite, metric = B.metric, slice = B.slice, forest = B.forest, sbudget = B.sbudget, versions = B.versions;
    const hash = suite !== st.suite ? (suite === 'splitwise' ? '#splitwise' : '#end-to-end') : location.hash;
    if (suite !== st.suite) { st.adapter = null; st.cls = ''; }
    Object.assign(st, { suite, metric, slice, forest, sbudget, versions });
    // the view is a link: everything a reader set is in the address's query, beside what other
    // parts of the page keep there (the tour's step, the depth of the explanations)
    const q = new URLSearchParams(location.search);
    for (const [k, v] of Object.entries({ suite, metric, versions, slice, forest })) q.set(k, v);
    history.replaceState(null, '', '?' + q + hash);
    document.dispatchEvent(new CustomEvent('bench:scope', { detail: { suite, versions, version: D.version } }));
    schedule();
  });
});
// without the store (its script did not load) the page still draws, in its opening state
addEventListener('load', () => { if (!window.Alpine) schedule(); });
$('#f-adapter').addEventListener('change', (e) => { st.adapter = e.target.value; st.cls = ''; renderFailures(); });
$('#f-class').addEventListener('change', (e) => { st.cls = e.target.value; renderFailures(); });
$('#f-q').addEventListener('input', (e) => { st.q = e.target.value; renderFailures(); });
if ($('#p-q')) $('#p-q').addEventListener('input', renderPaired);
if ($('#p-more')) $('#p-more').addEventListener('click', () => { const tb = $('#paired-table'); tb.dataset.open = String(tb.dataset.open !== 'true'); renderPaired(); });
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
  const mb = frame.querySelector('.maximize'); mb.textContent = on ? mb.dataset.restore : mb.dataset.max; mb.setAttribute('aria-pressed', String(on));
  document.querySelectorAll('main > *').forEach((el) => { if (!el.contains(frame)) el.inert = on; });
  maxed = on ? frame : null;
  const ch = frame.querySelector('.chart');
  if (ch && charts[ch.id]) setTimeout(() => charts[ch.id].resize(), 30);
  frame.querySelector('.maximize').focus();
}
document.querySelectorAll('.maximize').forEach((b) => b.addEventListener('click', () => { const f = b.closest('.frame'); setMax(f, !f.classList.contains('max')); }));
addEventListener('keydown', (e) => { if (e.key === 'Escape' && maxed) setMax(maxed, false); });

$('#copy').addEventListener('click', async () => {
  const b = $('#copy'); const label = b.dataset.label || (b.dataset.label = b.textContent);
  try { await navigator.clipboard.writeText($('#repro').textContent); b.textContent = b.dataset.copied; }
  catch (err) { b.textContent = b.dataset.fail; }
  setTimeout(() => { b.textContent = label; }, 1600);
});

new MutationObserver(renderCharts).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
setTimeout(() => Object.values(charts).forEach((c) => c.resize()), 300);
}
`;
