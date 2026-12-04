// One page per term of the benchmark, in every language, generated from the report and the
// page's own dictionaries: the definition at three depths (the glossary's plain words, what
// lies under each section that uses the term, and the section's formal definition), the term's
// quantity across every result as a chart and a table, an interactive model where the term is
// a formula, every place on the benchmark page that uses it, and the terms it is used with.
// Nothing on a term page is written for that term alone except the surface forms that let the
// prose of every page link to it.
import { TERMS, EXPLAIN, FORMAL, termId, esc, ui, LANGS, SITE, pathOf, headMeta, themeToggle, depthSwitch, EXPLAIN_CLIENT, explainUi } from './explain.mjs';
import { t } from './i18n.mjs';
import { cells, shown } from './datatable.mjs';

// a term's file name: its glossary id without the prefix
export const termSlug = (key) => termId(key).replace(/^g-/, '');
export const TERM_DIR = 'terms';
export const termFile = (key) => `${TERM_DIR}/${termSlug(key)}.html`;

// The quantity a term names, as columns of the table of every number; a term with none shows
// the data its special view draws.
const MEASURES = {
  'Adapter': ['f1', 'accuracy'],
  'Scenario and read': ['reads', 'errors'],
  'Budget': ['budget', 'tokens'],
  'fits-budget': ['fits'],
  'Full history': ['f1', 'accuracy'],
  'Micro F1 and accuracy': ['f1', 'accuracy'],
  'Strict accuracy': ['strict', 'accuracy'],
  'Hallucination rate': ['halluc'],
  'Synthesis model and judge': ['tokens'],
  'Cost per correct answer': ['cost'],
  'Latency p50 and p95': ['p50', 'p95'],
  'Methodology version': ['runs', 'reads'],
};
// views beyond a column: precision against recall, the paired intervals, the failure classes,
// the rungs, the halves, the published tables
const SPECIAL = {
  'Micro F1 and accuracy': 'pr', 'Paired difference': 'paired', 'Failure class': 'taxonomy',
  'Rungs': 'rungs', 'Held-out half': 'halves', 'Published': 'published', 'Full history': 'pr',
};

// The words of prose that name a term, so that every page links them to the term's page.
export const FORMS = {
  'Adapter': { en: ['adapters', 'adapter'], cs: ['adaptérů', 'adaptéry', 'adaptéru', 'adaptér'] },
  'Scenario and read': { en: ['scenarios', 'scenario', 'reads'], cs: ['scénářů', 'scénáře', 'scénář', 'dotazů'] },
  'Budget': { en: ['token budget', 'budgets', 'budget'], cs: ['rozpočtů', 'rozpočtu', 'rozpočet', 'rozpočty'] },
  'fits-budget': { en: ['fits-budget', 'fit the budget whole', 'fits whole'], cs: ['vejde se celá', 'vejde-se'] },
  'Rungs': { en: ['rungs', 'rung'], cs: ['příčky', 'příček', 'příčka'] },
  'Full history': { en: ['full history', 'full-history'], cs: ['celá historie', 'celou historii', 'celé historie'] },
  'Micro F1 and accuracy': { en: ['micro F1', 'F1'], cs: ['micro F1', 'F1'] },
  'Strict accuracy': { en: ['strict accuracy'], cs: ['přísná přesnost', 'přísné přesnosti'] },
  'Hallucination rate': { en: ['hallucination rate', 'hallucinated'], cs: ['míra halucinací', 'halucinací'] },
  'Paired difference': { en: ['paired difference', 'paired comparison', 'paired interval', 'bootstrap'], cs: ['párový rozdíl', 'párové srovnání', 'párový interval', 'bootstrap'] },
  'Held-out half': { en: ['held-out', 'held out'], cs: ['odložené', 'odložená'] },
  'Published': { en: ['published', 'not reproduced'], cs: ['zveřejněn', 'publikovan', 'nezopakovan'] },
  'Synthesis model and judge': { en: ['synthesis model', 'synthesis', 'judge'], cs: ['syntézní model', 'syntéz', 'soudce'] },
  'Cost per correct answer': { en: ['cost per correct answer', 'cost'], cs: ['cena za správnou odpověď', 'cena'] },
  'Latency p50 and p95': { en: ['latency', 'p95', 'p50'], cs: ['latence', 'p95', 'p50'] },
  'Failure class': { en: ['failure classes', 'failure class'], cs: ['třídy selhání', 'třída selhání'] },
  'Methodology version': { en: ['methodology version', 'version'], cs: ['verze metodiky', 'verze'] },
};

// where each term is used: the sections and charts whose explainers name it
export function usesOf(key) {
  return Object.entries(EXPLAIN).filter(([, e]) => e.terms.includes(key)).map(([k]) => k);
}
export function relatedOf(key) {
  const seen = new Map();
  for (const k of usesOf(key)) for (const o of EXPLAIN[k].terms) if (o !== key) seen.set(o, (seen.get(o) || 0) + 1);
  return [...seen.entries()].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1)).map(([o]) => o);
}

const WORDS = {
  en: {
    terms: 'Terms', back: 'The benchmark', plain: 'In plain words', technical: 'Where it is used, technically',
    scientific: 'Formally', data: 'In the data', table: 'Every result', uses: 'Where it appears',
    related: 'Used together with', suite: 'Suite', none: 'This term names no single quantity of a result; its view is above.',
    version: (v) => `methodology version ${v}`, all: 'All terms', open: 'Open', model: 'Try it',
    pr: 'Precision against recall', prNote: 'Each point is one result at the stated version, its pooled precision and recall; the curves are equal F1. Published systems are hollow and quoted, not reproduced. Drag the sliders to place your own point.',
    p: 'Precision', r: 'Recall', f1: 'F1 = 2PR / (P + R)', paired: 'Paired intervals', pairedNote: 'Pick a comparison: its difference and 95 % interval on a number line with zero.',
    taxonomy: 'Failed reads by class', rungs: 'Records by rung', halves: 'The halves', published: 'As xmemory published', measured: 'measured', noise: 'no measured difference',
    title: (n) => `${n}: definition, data and formula | Majordomus memory benchmark`, index: 'Every term of the benchmark',
    indexTitle: 'Terms of the memory benchmark | Majordomus', chart: (n) => `${n} across every result of the stated version`,
  },
  cs: {
    terms: 'Pojmy', back: 'Benchmark', plain: 'Populárně', technical: 'Kde se používá, technicky',
    scientific: 'Formálně', data: 'V datech', table: 'Každý výsledek', uses: 'Kde se objevuje',
    related: 'Používá se spolu s', suite: 'Sada', none: 'Tento pojem nepojmenovává jedinou veličinu výsledku; jeho pohled je výše.',
    version: (v) => `verze metodiky ${v}`, all: 'Všechny pojmy', open: 'Otevřít', model: 'Vyzkoušejte',
    pr: 'Přesnost proti úplnosti', prNote: 'Každý bod je jeden výsledek v uvedené verzi, jeho sečtená přesnost (precision) a úplnost (recall); křivky jsou stejné F1. Publikované systémy jsou duté a citované, ne zopakované. Posuvníky umístíte vlastní bod.',
    p: 'Přesnost (P)', r: 'Úplnost (R)', f1: 'F1 = 2PR / (P + R)', paired: 'Párové intervaly', pairedNote: 'Vyberte srovnání: jeho rozdíl a 95% interval na číselné ose s nulou.',
    taxonomy: 'Neúspěšné dotazy podle třídy', rungs: 'Záznamy podle příčky', halves: 'Poloviny', published: 'Jak zveřejnilo xmemory', measured: 'naměřeno', noise: 'rozdíl nenaměřen',
    title: (n) => `${n}: definice, data a vzorec | Paměťový benchmark Majordomu`, index: 'Všechny pojmy benchmarku',
    indexTitle: 'Pojmy paměťového benchmarku | Majordomus', chart: (n) => `${n} přes všechny výsledky uvedené verze`,
  },
};

const pickL = (lang, both) => both[lang] || both.en;
const nameOf = (key, lang) => pickL(lang, TERMS[key])[0];
const defOf = (key, lang) => pickL(lang, TERMS[key])[1];
// a section's or chart's title in the page's dictionary
const titleOf = (k, lang) => { for (const id of [`${k}.title`, `${k}.h`]) { try { return t(lang, id); } catch (e) { /* the next */ } } return k; };
// Where each explainer sits on the benchmark page: the nearest frame or section that holds it,
// read from the rendered page, so a term page never links to an anchor the page lacks.
export function anchorsOf(html) {
  const out = {};
  const ids = [...html.matchAll(/id="((?:frame|sec)-[\w-]+)"/g)].map((m) => [m.index, m[1]]);
  for (const m of html.matchAll(/data-explain="(\w+)"/g)) {
    const before = ids.filter(([i]) => i < m.index).pop();
    if (before && !out[m[1]]) out[m[1]] = before[1];
  }
  return out;
}
let ANCHORS = {};
const anchorOf = (k) => {
  if (!ANCHORS[k]) throw new Error(`terms: the benchmark page has no explainer ${k}`);
  return ANCHORS[k];
};

// what a term page draws, from the report: results of the stated version and the specials
export function termData(report, key) {
  const v = report.methodology_version;
  const results = report.results.map((r) => ({ ...cells(r), kind: r.adapter.kind,
    p: r.pooled?.micro?.precision ?? null, r: r.pooled?.micro?.recall ?? null,
    taxonomy: r.taxonomy || null, rungs: r.budget?.rungs || null,
    partitions: (r.partitions || []).map((x) => ({ name: x.name, first: x.first, last: x.last, scenarios: x.scenarios, accuracy: x.accuracy_all_reads?.mean ?? null })) }));
  return {
    key, version: v, measures: MEASURES[key] || [], special: SPECIAL[key] || null, results,
    paired: SPECIAL[key] === 'paired' ? (report.paired?.comparisons || []).filter((c) => c.methodology_version === v) : [],
    published: report.published,
  };
}

// a page's frame: head, the shared head metadata at this page's own address, theme and depth
function frame(report, { lang, title, description, path, body, data, design, cdn = 'https://cdn.jsdelivr.net/npm', versions, cssSlot }) {
  const u = ui(lang);
  const head = headMeta(report, { title, description, lang, themeKey: design.themeKey, path });
  return `<!DOCTYPE html>
<html lang="${lang}" data-theme-class="${esc(design.themeClass)}" data-theme-key="${esc(design.themeKey)}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(title)}</title>
${head}
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Manrope:wght@400;500;600;700;800&display=swap">
<script>
{const root=document.documentElement;const mq=matchMedia('(prefers-color-scheme: dark)');
const cls=root.dataset.themeClass;
const sync=()=>{const t=root.dataset.theme;root.classList.toggle(cls,t?t==='dark':mq.matches)};
sync();mq.addEventListener('change',sync);
new MutationObserver(sync).observe(root,{attributes:true,attributeFilter:['data-theme']});}
</script>
${cssSlot}
<style>${design.surface}</style>
<style>
*{box-sizing:border-box;min-width:0}
body{margin:0;background:var(--mj-bg);color:var(--mj-fg);font:16px/1.6 Manrope,ui-sans-serif,system-ui,sans-serif;overflow-x:clip}
h1{font-size:clamp(26px,6vw,42px);line-height:1.1;letter-spacing:-.02em;text-wrap:balance;margin:0}
h2,h3{text-wrap:balance}
.num{font-variant-numeric:tabular-nums;white-space:nowrap}
.scroll{overflow-x:auto}
code{overflow-wrap:anywhere;font-size:.85em;background:var(--mj-sunken);border-radius:.25rem;padding:.05rem .25rem}
.fig{position:relative;min-height:300px}.fig>.chart{position:absolute;inset:0}
.fig.short{min-height:160px}
html[data-depth=plain] [data-level=technical],html[data-depth=plain] [data-level=scientific],html[data-depth=technical] [data-level=scientific]{display:none}
[data-level=scientific] p{font-family:ui-serif,Georgia,serif}
a.term-auto{text-decoration:underline dotted;text-underline-offset:3px}
@media(min-width:768px){.fig{min-height:380px}}
@media(prefers-reduced-motion:reduce){*{transition:none!important;scroll-behavior:auto!important}}
</style>
</head>
<body id="top">
<main class="mx-auto max-w-[1100px] space-y-8 px-4 py-6 sm:px-6 sm:py-10">
<nav class="flex flex-wrap items-center gap-2 text-sm" aria-label="${esc(u.depth)}">
${body.crumbs}
<span class="grow"></span>${depthSwitch(lang)}${themeToggle(lang)}${body.lang}
</nav>
${body.main}
</main>
<script type="application/json" id="explain-ui">${explainUi(lang)}</script>
<script type="application/json" id="term-data">${JSON.stringify(data).replace(/</g, '\\u003c')}</script>
<script src="${cdn}/echarts@${versions.echarts}/dist/echarts.min.js"></script>
<script>${EXPLAIN_CLIENT}</script>
<script>${TERM_CLIENT}</script>
<script>${LINKER}</script>
</body>
</html>
`;
}

const card = 'rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4 shadow-xs sm:p-5';

// the switch to the same term in the other language: terms/x.html <-> cs/terms/x.html
function termLang(lang, file) {
  const other = lang === 'en' ? 'cs' : 'en';
  const href = lang === 'en' ? `../cs/${TERM_DIR}/${file}` : `../../${TERM_DIR}/${file}`;
  const site = `${pathOf(other)}${TERM_DIR}/${file}`;
  return `<a class="lang-switch rounded-lg border border-[var(--mj-line)] px-3 py-1.5 text-sm font-medium hover:bg-[var(--mj-sunken)]" href="${href}" hreflang="${other}" lang="${other}" data-site-href="${site}">${esc(ui(lang).other)}</a>`;
}

function table(report, key, lang) {
  const w = WORDS[lang] || WORDS.en;
  const cols = ['suite', 'adapter', 'version', ...(MEASURES[key] || [])];
  const names = t(lang, 'data.cols');
  const rows = report.results.map(cells)
    .sort((a, b) => (a.suite < b.suite ? -1 : a.suite > b.suite ? 1 : 0) || (b.version ?? 0) - (a.version ?? 0) || ((b[cols[3]] ?? -1) - (a[cols[3]] ?? -1)));
  return `<div class="scroll rounded-lg border border-[var(--mj-line)]"><table class="w-full text-sm" id="term-table">
<caption class="sr-only">${esc(w.table)}</caption>
<thead class="bg-[var(--mj-sunken)] text-left"><tr>${cols.map((c) => `<th scope="col" class="whitespace-nowrap px-3 py-2${c === 'suite' || c === 'adapter' ? '' : ' text-right'}">${esc(names[c])}</th>`).join('')}</tr></thead>
<tbody>${rows.map((c) => `<tr class="border-t border-[var(--mj-line)]" data-suite="${esc(c.suite)}" data-version="${esc(c.version ?? '')}">${cols.map((k) => `<td class="whitespace-nowrap px-3 py-2${k === 'suite' || k === 'adapter' ? '' : ' text-right num'}">${k === 'adapter' ? `<code>${esc(c[k])}</code>` : esc(shown(k, c[k], lang))}</td>`).join('')}</tr>`).join('\n')}</tbody></table></div>`;
}

export function renderTermPage(report, key, { design, lang = 'en', versions, cssSlot = '' }) {
  const w = WORDS[lang] || WORDS.en;
  const u = ui(lang);
  const name = nameOf(key, lang);
  const file = `${termSlug(key)}.html`;
  const uses = usesOf(key);
  const related = relatedOf(key);
  const back = lang === 'en' ? '../index.html' : '../index.html';
  const part = (level, label, html) => `<section class="${card}" data-level="${level}"><h2 class="mb-2 text-lg font-semibold">${esc(label)}</h2>${html}</section>`;
  const technical = uses.map((k) => {
    const e = pickL(lang, EXPLAIN[k]);
    return `<li class="py-2"><a class="font-semibold underline underline-offset-2 hover:text-[var(--mj-accent)]" href="${back}#${anchorOf(k)}">${esc(titleOf(k, lang))}</a><p class="mt-1 text-[var(--mj-body)]">${esc(e[0])}</p><p class="mt-1 text-sm text-[var(--mj-muted)]">${esc(e[2])}</p></li>`;
  }).join('');
  const formal = uses.filter((k) => FORMAL[k]).map((k) => `<li class="py-2"><span class="text-sm font-semibold text-[var(--mj-muted)]">${esc(titleOf(k, lang))}</span><p class="mt-1">${esc(pickL(lang, FORMAL[k]))}</p></li>`);
  const unique = [...new Set(formal)];
  const special = SPECIAL[key];
  const measures = MEASURES[key] || [];
  const views = [];
  if (special === 'pr') views.push(`<div class="space-y-3"><h3 class="font-semibold">${esc(w.pr)}</h3><p class="text-sm text-[var(--mj-muted)]">${esc(w.prNote)}</p>
<div class="grid gap-4 md:grid-cols-[1fr_16rem]"><div class="fig"><div class="chart" id="chart-pr" role="img" aria-label="${esc(w.pr)}"></div></div>
<div class="space-y-3 rounded-lg bg-[var(--mj-sunken)] p-3" id="pr-model"><p class="font-semibold">${esc(w.model)}</p>
<label class="block text-sm">${esc(w.p)} <output id="pr-p-out" class="num float-right"></output><input id="pr-p" data-bench="term-slider" type="range" min="0" max="1" step="0.01" value="0.9" class="w-full"></label>
<label class="block text-sm">${esc(w.r)} <output id="pr-r-out" class="num float-right"></output><input id="pr-r" data-bench="term-slider" type="range" min="0" max="1" step="0.01" value="0.8" class="w-full"></label>
<p class="text-sm text-[var(--mj-muted)]">${esc(w.f1)}</p><p class="text-3xl font-bold num" id="pr-f1"></p></div></div></div>`);
  if (special === 'paired') views.push(`<div class="space-y-3"><h3 class="font-semibold">${esc(w.paired)}</h3><p class="text-sm text-[var(--mj-muted)]">${esc(w.pairedNote)}</p>
<select id="pair-pick" data-bench="term-pair" class="w-full rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base"></select>
<p id="pair-read" class="text-lg font-semibold tabular-nums" aria-live="polite"></p><div class="fig short"><div class="chart" id="chart-pair" role="img" aria-label="${esc(w.paired)}"></div></div></div>`);
  if (special === 'taxonomy') views.push(`<div class="space-y-3"><h3 class="font-semibold">${esc(w.taxonomy)}</h3><div class="fig"><div class="chart" id="chart-taxonomy" role="img" aria-label="${esc(w.taxonomy)}"></div></div></div>`);
  if (special === 'rungs') views.push(`<div class="space-y-3"><h3 class="font-semibold">${esc(w.rungs)}</h3><div class="fig"><div class="chart" id="chart-rungs" role="img" aria-label="${esc(w.rungs)}"></div></div></div>`);
  if (special === 'halves') views.push(`<div class="space-y-3"><h3 class="font-semibold">${esc(w.halves)}</h3><div class="fig"><div class="chart" id="chart-halves" role="img" aria-label="${esc(w.halves)}"></div></div></div>`);
  if (special === 'published') views.push(`<div class="space-y-3"><h3 class="font-semibold">${esc(w.published)}</h3>${report.published.map((p) => `<div class="scroll"><table class="w-full text-sm"><caption class="pb-2 text-left font-semibold">${esc(p.benchmark)} <span class="font-normal text-[var(--mj-muted)]">(${esc(p.source)})</span></caption><thead><tr class="text-left"><th class="px-3 py-2">${esc(u.dataset === 'Dataset' ? 'System' : 'Systém')}</th>${p.columns.map((c) => `<th class="px-3 py-2 text-right">${esc(c)}</th>`).join('')}</tr></thead><tbody>${p.rows.map((r) => `<tr class="border-t border-[var(--mj-line)]"><td class="px-3 py-2">${esc(r.system)}</td>${p.columns.map((c) => `<td class="px-3 py-2 text-right num">${esc(r[c])}</td>`).join('')}</tr>`).join('')}</tbody></table></div>`).join('')}</div>`);
  if (measures.length) views.push(`<div class="space-y-3"><div class="flex flex-wrap items-center justify-between gap-2"><h3 class="font-semibold">${esc(w.chart(name))}</h3>
<div class="inline-flex rounded-lg border border-[var(--mj-line)] text-sm" role="group" aria-label="${esc(w.suite)}"><button type="button" data-bench="term-suite" class="suite-pick rounded-s-lg px-3 py-1.5" data-suite="end_to_end" aria-pressed="true">${esc(t(lang, 'suite.end_to_end'))}</button><button type="button" data-bench="term-suite" class="suite-pick rounded-e-lg px-3 py-1.5" data-suite="splitwise" aria-pressed="false">${esc(t(lang, 'suite.splitwise'))}</button></div></div>
<div class="fig" id="measure-fig"><div class="chart" id="chart-measure" role="img" aria-label="${esc(w.chart(name))}"></div></div>
<h3 class="pt-2 font-semibold">${esc(w.table)}</h3>${table(report, key, lang)}</div>`);
  if (!views.length) views.push(`<p class="text-[var(--mj-muted)]">${esc(w.none)}</p>`);
  const crumbs = `<a class="underline underline-offset-2" href="${back}">${esc(w.back)}</a><span aria-hidden="true">/</span><a class="underline underline-offset-2" href="index.html">${esc(w.terms)}</a><span aria-hidden="true">/</span><span class="font-semibold">${esc(name)}</span>`;
  const main = `<header class="space-y-3"><p class="text-sm uppercase tracking-wide text-[var(--mj-muted)]">${esc(w.terms)} · ${esc(w.version(report.methodology_version))}</p><h1>${esc(name)}</h1>
<p class="max-w-3xl text-lg text-[var(--mj-body)]">${esc(defOf(key, lang))}</p></header>
<div class="grid gap-6">
${part('plain', w.plain, `<p class="text-[var(--mj-body)]">${esc(defOf(key, lang))}</p>`)}
<section class="${card} space-y-6"><h2 class="text-lg font-semibold">${esc(w.data)}</h2>${views.join('\n')}</section>
${technical ? part('technical', w.technical, `<ul class="divide-y divide-[var(--mj-line)]">${technical}</ul>`) : ''}
${unique.length ? part('scientific', w.scientific, `<ul class="divide-y divide-[var(--mj-line)]">${unique.join('')}</ul>`) : ''}
<section class="${card}"><h2 class="mb-2 text-lg font-semibold">${esc(w.uses)}</h2><ul class="flex flex-wrap gap-2">${uses.map((k) => `<li><a class="inline-block rounded-full border border-[var(--mj-line)] px-3 py-1 text-sm hover:bg-[var(--mj-sunken)]" href="${back}#${anchorOf(k)}">${esc(titleOf(k, lang))}</a></li>`).join('')}</ul></section>
<section class="${card}"><h2 class="mb-2 text-lg font-semibold">${esc(w.related)}</h2><ul class="flex flex-wrap gap-2">${related.map((o) => `<li><a class="term inline-block rounded-full bg-[var(--mj-accent-soft)] px-3 py-1 text-sm font-medium hover:underline" href="${termSlug(o)}.html">${esc(nameOf(o, lang))}</a></li>`).join('')}</ul></section>
</div>`;
  const description = `${name}: ${defOf(key, lang)}`.slice(0, 200);
  return frame(report, { lang, title: w.title(name), description, path: `${TERM_DIR}/${file}`, design, versions, cssSlot,
    body: { crumbs, lang: termLang(lang, file), main },
    data: { ...termData(report, key), lang, locale: lang === 'cs' ? 'cs-CZ' : 'en-US', words: w.measured ? { measured: w.measured, noise: w.noise } : {}, names: t(lang, 'data.cols'), forms: formsJson(lang) } });
}

export function renderTermIndex(report, { design, lang = 'en', versions, cssSlot = '' }) {
  const w = WORDS[lang] || WORDS.en;
  // letters without their marks, then code units: the same order on every machine, whatever its locale
  const plain = new Map(Object.keys(TERMS).map((k) => [k, nameOf(k, lang).normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()]));
  const keys = [...plain.keys()].sort((a, b) => (plain.get(a) < plain.get(b) ? -1 : plain.get(a) > plain.get(b) ? 1 : 0));
  const main = `<header class="space-y-3"><h1>${esc(w.index)}</h1><p class="text-[var(--mj-muted)]">${esc(w.version(report.methodology_version))}</p></header>
<ul class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">${keys.map((k) => `<li class="${card}"><a class="text-lg font-semibold underline-offset-2 hover:underline" href="${termSlug(k)}.html">${esc(nameOf(k, lang))}</a><p class="mt-2 text-sm text-[var(--mj-body)]">${esc(defOf(k, lang))}</p><p class="mt-2 text-xs text-[var(--mj-muted)]">${usesOf(k).map((x) => esc(titleOf(x, lang))).join(' · ')}</p></li>`).join('')}</ul>`;
  const crumbs = `<a class="underline underline-offset-2" href="../index.html">${esc(w.back)}</a><span aria-hidden="true">/</span><span class="font-semibold">${esc(w.terms)}</span>`;
  return frame(report, { lang, title: w.indexTitle, description: w.index, path: `${TERM_DIR}/index.html`, design, versions, cssSlot,
    body: { crumbs, lang: termLang(lang, 'index.html'), main }, data: { key: null, results: [], forms: formsJson(lang) } });
}

// the surface forms of every term with the page each leads to, longest first, for the client
// linker; `prefix` is where the term pages sit relative to the page that links
export function formsJson(lang, prefix = '') {
  return Object.entries(FORMS).flatMap(([k, f]) => pickL(lang, f).map((s) => [s, `${prefix}${termSlug(k)}.html`]))
    .sort((a, b) => b[0].length - a[0].length);
}

// Every page a report yields beside the benchmark page: per language, the term index and one
// page per term, as [relative path, html].
export function termPages(report, opts) {
  if (!opts.anchors) throw new Error('terms: termPages needs the anchors of the rendered benchmark page');
  ANCHORS = opts.anchors;
  return LANGS.flatMap((lang) => {
    const base = lang === 'en' ? '' : `${lang}/`;
    return [[`${base}${TERM_DIR}/index.html`, renderTermIndex(report, { ...opts, lang })]]
      .concat(Object.keys(TERMS).map((k) => [`${base}${termFile(k)}`, renderTermPage(report, k, { ...opts, lang })]));
  });
}

// The client of a term page: the quantity per suite, precision against recall with equal-F1
// curves and a live point, the paired interval of a chosen comparison, classes, rungs, halves;
// and the prose of the page linked to the other terms.
export const TERM_CLIENT = String.raw`
{
const D = JSON.parse(document.getElementById('term-data').textContent);
const css = (v) => getComputedStyle(document.documentElement).getPropertyValue(v).trim();
const th = () => ({ ink: css('--mj-fg'), muted: css('--mj-muted'), grid: css('--mj-line'), bg: css('--mj-bg'), accent: css('--mj-accent'),
  pal: document.documentElement.classList.contains(document.documentElement.dataset.themeClass)
    ? ['#3987e5', '#d95926', '#199e70', '#c98500', '#d55181', '#008300', '#9085e9', '#e66767']
    : ['#2a78d6', '#eb6834', '#1baf7a', '#eda100', '#e87ba4', '#008300', '#6250d6', '#e34948'] });
const loc = (x, d) => Number(x).toLocaleString(D.locale, { minimumFractionDigits: d, maximumFractionDigits: d });
const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
const charts = {};
function init(id) {
  const el = document.getElementById(id);
  if (!el || !window.echarts || el.clientWidth === 0) return null;
  if (!charts[id]) { charts[id] = window.echarts.init(el, null, { renderer: 'canvas' }); new ResizeObserver(() => charts[id].resize()).observe(el); }
  return charts[id];
}
const base = () => ({ animationDuration: reduced ? 0 : 700, textStyle: { fontFamily: 'Manrope, ui-sans-serif, system-ui, sans-serif' } });
const PCT = new Set(['f1', 'accuracy', 'strict', 'halluc', 'fits']);
const fmt = (k, v) => (v == null ? '\u2014' : PCT.has(k) ? loc(v * 100, 1) + ' %' : k === 'cost' ? '$' + loc(v, 4) : loc(v, 0));
let suite = 'end_to_end';
function measure() {
  if (!D.measures || !D.measures.length) return;
  const c = init('chart-measure'); if (!c) return;
  const t = th();
  const rs = D.results.filter((r) => r.suite === suite && r.version === D.version && D.measures.some((m) => r[m] != null))
    .sort((a, b) => (a[D.measures[0]] ?? -1) - (b[D.measures[0]] ?? -1));
  const fig = document.getElementById('measure-fig');
  fig.style.minHeight = Math.max(280, rs.length * (D.measures.length > 1 ? 34 : 26) + 90) + 'px';
  c.resize();
  const w = c.getDom().clientWidth;
  c.setOption(Object.assign(base(), {
    grid: { left: 8, right: 64, top: 28, bottom: 8, containLabel: true },
    legend: { show: D.measures.length > 1, top: 0, textStyle: { color: t.ink } },
    tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' }, valueFormatter: undefined,
      formatter: (ps) => ps[0].name + ps.map((p) => '<br>' + p.marker + p.seriesName + ': ' + fmt(D.measures[p.seriesIndex], p.value)).join('') },
    xAxis: { type: 'value', axisLabel: { color: t.muted, hideOverlap: true, formatter: (v) => fmt(D.measures[0], v) }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', data: rs.map((r) => r.adapter), axisLabel: { color: t.ink, width: Math.round(w * 0.38), overflow: 'truncate' } },
    series: D.measures.map((m, i) => ({ name: D.names[m], type: 'bar', barMaxWidth: 18, data: rs.map((r) => r[m]),
      itemStyle: { color: t.pal[i === 0 ? 0 : 2], borderRadius: [0, 3, 3, 0] },
      label: { show: true, position: 'right', color: t.ink, fontSize: 11, formatter: (p) => fmt(m, p.value) } })),
  }), true);
}
function pr() {
  const c = init('chart-pr'); if (!c) return;
  const t = th();
  const pts = D.results.filter((r) => r.version === D.version && r.p != null && r.suite === 'end_to_end');
  const pub = (D.published || []).flatMap((p) => (p.columns.includes('precision') ? p.rows.map((r) => ({ name: r.system, p: r.precision / 100, r: r.recall / 100 })) : []));
  const iso = [0.5, 0.6, 0.7, 0.8, 0.9, 0.95].map((f) => ({ name: 'F1 ' + loc(f, 2), type: 'line', silent: true, showSymbol: false, lineStyle: { color: t.grid, type: 'dashed', width: 1 },
    label: { show: false }, endLabel: { show: true, color: t.muted, fontSize: 10, formatter: 'F1 ' + loc(f, 2) },
    data: Array.from({ length: 60 }, (_, i) => { const p = f / 2 + (1 - f / 2) * i / 59; const r = (f * p) / (2 * p - f); return r >= 0 && r <= 1 ? [p, r] : null; }).filter(Boolean) }));
  const P = +document.getElementById('pr-p').value, R = +document.getElementById('pr-r').value;
  const f1 = P + R === 0 ? 0 : 2 * P * R / (P + R);
  document.getElementById('pr-p-out').textContent = loc(P, 2);
  document.getElementById('pr-r-out').textContent = loc(R, 2);
  document.getElementById('pr-f1').textContent = loc(f1 * 100, 1) + ' %';
  c.setOption(Object.assign(base(), {
    grid: { left: 8, right: 56, top: 16, bottom: 40, containLabel: true },
    tooltip: { trigger: 'item', formatter: (q) => q.data && q.data.name ? q.data.name + '<br>P ' + loc(q.data.value[0] * 100, 1) + ' %, R ' + loc(q.data.value[1] * 100, 1) + ' %, F1 ' + loc(2 * q.data.value[0] * q.data.value[1] / (q.data.value[0] + q.data.value[1]) * 100, 1) + ' %' : '' },
    xAxis: { type: 'value', name: 'P', min: 0.4, max: 1, nameLocation: 'middle', nameGap: 26, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'value', name: 'R', min: 0.4, max: 1, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } },
    series: iso.concat([
      { type: 'scatter', symbolSize: 11, data: pts.map((r) => ({ name: r.adapter, value: [r.p, r.r], itemStyle: { color: String(r.kind).startsWith('majordomus') ? t.pal[0] : t.pal[2] } })) },
      { type: 'scatter', symbolSize: 11, symbol: 'emptyCircle', data: pub.map((r) => ({ name: r.name + ' (published)', value: [r.p, r.r], itemStyle: { color: t.muted } })) },
      { type: 'scatter', symbol: 'diamond', symbolSize: 16, data: [{ name: 'P, R', value: [P, R], itemStyle: { color: t.pal[1] } }] },
    ]),
  }), true);
}
function pair() {
  const sel = document.getElementById('pair-pick'); if (!sel) return;
  if (!sel.options.length) {
    D.paired.forEach((x, i) => { const o = document.createElement('option'); o.value = i; o.textContent = x.suite.replace(/_/g, '-') + ': ' + x.a + ' \u2212 ' + x.b; sel.appendChild(o); });
    sel.addEventListener('change', pair);
  }
  const x = D.paired[+sel.value || 0]; if (!x) return;
  const m = x.suite === 'splitwise' ? x.accuracy : x.f1;
  const pp = (v) => (v >= 0 ? '+' : '\u2212') + loc(Math.abs(v * 100), 2) + ' pp';
  document.getElementById('pair-read').textContent = pp(m.difference) + (m.ci ? ' [' + pp(m.ci[0]) + ', ' + pp(m.ci[1]) + '] \u2014 ' + (m.excludes_zero ? D.words.measured : D.words.noise) : '');
  const c = init('chart-pair'); if (!c) return;
  const t = th();
  const lo = m.ci ? m.ci[0] : m.difference, hi = m.ci ? m.ci[1] : m.difference;
  const lim = Math.max(0.02, Math.abs(lo), Math.abs(hi)) * 1.2;
  const col = !(m.ci && m.excludes_zero) ? t.muted : m.difference > 0 ? t.pal[0] : t.pal[7];
  c.setOption(Object.assign(base(), {
    grid: { left: 16, right: 16, top: 20, bottom: 30 },
    xAxis: { type: 'value', min: -lim, max: lim, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' pp' }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'value', show: false, min: -1, max: 1 },
    series: [{ type: 'line', data: [[lo, 0], [hi, 0]], lineStyle: { color: col, width: 4 }, symbol: 'rect', symbolSize: [3, 16], itemStyle: { color: col },
      markLine: { symbol: 'none', silent: true, lineStyle: { color: t.ink }, label: { formatter: '0' }, data: [{ xAxis: 0 }] } },
      { type: 'scatter', data: [[m.difference, 0]], symbolSize: 14, itemStyle: { color: col } }],
  }), true);
}
function bars(id, rows, keys) {
  const c = init(id); if (!c) return;
  const t = th();
  c.setOption(Object.assign(base(), {
    grid: { left: 8, right: 16, top: 36, bottom: 8, containLabel: true }, legend: { top: 0, type: 'scroll', textStyle: { color: t.ink } },
    tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' } },
    xAxis: { type: 'value', axisLabel: { color: t.muted }, splitLine: { lineStyle: { color: t.grid } } },
    yAxis: { type: 'category', data: rows.map((r) => r.adapter), axisLabel: { color: t.ink, width: Math.round(c.getDom().clientWidth * 0.38), overflow: 'truncate' } },
    series: keys.map((k, i) => ({ name: k, type: 'bar', stack: 'all', data: rows.map((r) => r.v[k] || 0), itemStyle: { color: t.pal[i % 8] } })),
  }), true);
}
function specials() {
  const cur = D.results.filter((r) => r.version === D.version && r.suite === suite);
  if (D.special === 'taxonomy') { const rs = cur.filter((r) => r.taxonomy && Object.keys(r.taxonomy).length).map((r) => ({ adapter: r.adapter, v: r.taxonomy })); bars('chart-taxonomy', rs, [...new Set(rs.flatMap((r) => Object.keys(r.v)))].sort()); }
  if (D.special === 'rungs') { const rs = D.results.filter((r) => r.rungs && Object.keys(r.rungs).length && r.version === D.version).map((r) => ({ adapter: r.adapter + ' (' + r.suite.replace(/_/g, '-') + ')', v: r.rungs })); bars('chart-rungs', rs, [...new Set(rs.flatMap((r) => Object.keys(r.v)))]); }
  if (D.special === 'halves') { const rs = D.results.filter((r) => r.partitions && r.partitions.length).map((r) => ({ adapter: r.adapter, v: Object.fromEntries(r.partitions.map((p) => [p.name + ' ' + p.first.replace(/^.*?(\d+)$/, '$1') + '\u2013' + p.last.replace(/^.*?(\d+)$/, '$1'), p.accuracy])) })); const c = init('chart-halves'); if (c) { const t = th(); const keys = [...new Set(rs.flatMap((r) => Object.keys(r.v)))]; c.setOption(Object.assign(base(), { grid: { left: 8, right: 16, top: 36, bottom: 8, containLabel: true }, legend: { top: 0, textStyle: { color: t.ink } }, tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' } }, xAxis: { type: 'value', min: 0, max: 1, axisLabel: { color: t.muted, formatter: (v) => Math.round(v * 100) + ' %' }, splitLine: { lineStyle: { color: t.grid } } }, yAxis: { type: 'category', data: rs.map((r) => r.adapter), axisLabel: { color: t.ink } }, series: keys.map((k, i) => ({ name: k, type: 'bar', data: rs.map((r) => r.v[k]), itemStyle: { color: t.pal[i] } })) }), true); } }
}
function draw() { measure(); if (D.special === 'pr') pr(); if (D.special === 'paired') pair(); specials(); }
document.querySelectorAll('.suite-pick').forEach((b) => b.addEventListener('click', () => {
  suite = b.dataset.suite;
  document.querySelectorAll('.suite-pick').forEach((x) => x.setAttribute('aria-pressed', String(x === b)));
  document.querySelectorAll('#term-table tbody tr').forEach((tr) => { tr.hidden = tr.dataset.suite !== suite; });
  draw();
}));
document.querySelectorAll('#term-table tbody tr').forEach((tr) => { tr.hidden = tr.dataset.suite !== suite; });
['pr-p', 'pr-r'].forEach((id) => { const el = document.getElementById(id); if (el) el.addEventListener('input', pr); });
setTimeout(draw, 30); setTimeout(() => { Object.values(charts).forEach((c) => c.resize()); draw(); }, 300);
new MutationObserver(() => draw()).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
}
`;

// Links the first mention of every term in each paragraph of prose to the term's page; code,
// links, buttons, headings and form controls are left alone. Used by every page that carries a
// <script id="term-forms"> or term-data with forms.
export const LINKER = String.raw`
{
const src = document.getElementById('term-forms') || document.getElementById('term-data');
const forms = src ? (JSON.parse(src.textContent).forms || JSON.parse(src.textContent)) : [];
if (Array.isArray(forms) && forms.length) {
  const self = location.pathname.split('/').pop();
  const esc = (s) => s.replace(/[.*+?^$\{\}()|[\]\\]/g, '\\$&');
  const re = new RegExp('(^|[^\\p{L}\\p{N}-])(' + forms.map((f) => esc(f[0])).join('|') + ')(?=$|[^\\p{L}\\p{N}-])', 'iu');
  const href = new Map(forms.map((f) => [f[0].toLowerCase(), f[1]]));
  const SKIP = 'a,code,pre,button,summary,h1,h2,h3,h4,select,option,label,script,style,svg,.chart,nav,thead,[data-nolink]';
  document.querySelectorAll('main p, main dd, main li').forEach((el) => {
    if (el.closest(SKIP)) return;
    const used = new Set();
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT, { acceptNode: (n) => (n.parentElement.closest(SKIP) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT) });
    const nodes = []; while (walker.nextNode()) nodes.push(walker.currentNode);
    for (const n of nodes) {
      let node = n;
      for (let guard = 0; guard < 6; guard++) {
        const m = re.exec(node.data);
        if (!m) break;
        const word = m[2], to = href.get(word.toLowerCase());
        const at = m.index + m[1].length;
        if (!to || used.has(to) || to === self) { const rest = node.splitText(at + word.length); node = rest; continue; }
        used.add(to);
        const rest = node.splitText(at);
        const after = rest.splitText(word.length);
        const a = document.createElement('a');
        a.className = 'term-auto'; a.href = to; a.textContent = rest.data;
        rest.replaceWith(a);
        node = after;
      }
    }
  });
}
}
`;
