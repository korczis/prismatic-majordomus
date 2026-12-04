// Every number of the report in one table: one row per recorded result, one column per
// measure. The rows are written into the page, so a reader without scripts and a search engine
// read them; the browser half sorts, filters and downloads what is shown. No figure is computed
// here that the report does not hold.

import { t, locale } from './i18n.mjs';
import { esc } from './explain.mjs';

const COLUMNS = ['suite', 'adapter', 'version', 'runs', 'reads', 'errors', 'f1', 'accuracy',
  'strict', 'halluc', 'budget', 'fits', 'tokens', 'p50', 'p95', 'cost'];
const NUMERIC = new Set(COLUMNS.slice(2));

// The raw value of each column of a result, null where the report holds none.
export function cells(r) {
  return {
    suite: r.suite,
    adapter: r.label || r.adapter.name,
    version: r.methodology_version ?? null,
    runs: r.run_count,
    reads: r.pooled?.reads ?? null,
    errors: r.pooled?.errors ?? null,
    f1: r.f1?.mean ?? null,
    accuracy: r.accuracy_all_reads?.mean ?? null,
    strict: r.pooled?.strict_accuracy ?? null,
    halluc: r.pooled?.hallucination_rate ?? null,
    budget: r.budget?.tokens ?? null,
    fits: r.budget?.fits_budget_share ?? null,
    tokens: r.tokens?.synthesis_input_per_read ?? null,
    p50: r.latency?.read_end_to_end?.p50_ms ?? null,
    p95: r.latency?.read_end_to_end?.p95_ms ?? null,
    cost: r.cost?.per_correct_answer_usd ?? null,
  };
}

// How a cell reads in the page's language; '—' where the report holds no value.
export function shown(key, v, lang = 'en') {
  if (v == null) return '\u2014';
  const n = (x, d = 0) => x.toLocaleString(locale(lang), { minimumFractionDigits: d, maximumFractionDigits: d });
  switch (key) {
    case 'suite': return v.replace(/_/g, '-');
    case 'f1': case 'accuracy': case 'strict': case 'halluc': return `${n(v * 100, 1)}\u00a0%`;
    // a budget that held every history whole selected nothing: said in the cell, not left to a reader
    case 'fits': return `${n(v * 100, 1)}\u00a0%${v >= 0.99 ? ` (${t(lang, 'data.unselected')})` : ''}`;
    case 'cost': return `$${n(v, 4)}`;
    case 'tokens': case 'p50': case 'p95': return n(Math.round(v));
    case 'version': return `v${v}`;
    default: return typeof v === 'number' ? n(v) : String(v);
  }
}

export function dataTable(report, lang = 'en') {
  const cols = t(lang, 'data.cols');
  const rows = report.results.map(cells)
    .sort((a, b) => (a.suite < b.suite ? -1 : a.suite > b.suite ? 1 : 0) || (b.f1 ?? -1) - (a.f1 ?? -1));
  const head = COLUMNS.map((k) => `<th scope="col" class="whitespace-nowrap px-3 py-2${NUMERIC.has(k) ? ' text-right' : ''}" aria-sort="none"><button type="button" data-bench="sort" class="sort inline-flex items-center gap-1 font-semibold hover:text-[var(--mj-accent)]" data-key="${k}" aria-label="${esc(`${t(lang, 'data.sort')} ${cols[k]}`)}">${esc(cols[k])}<span aria-hidden="true" class="arrow text-[var(--mj-muted)]">\u2195</span></button></th>`).join('');
  const body = rows.map((c) => `<tr class="border-b border-[var(--mj-line)] hover:bg-[var(--mj-sunken)] cursor-pointer" data-suite="${esc(c.suite)}" data-adapter="${esc(c.adapter)}" ${COLUMNS.map((k) => `data-${k}="${esc(c[k] ?? '')}"`).join(' ')}>${COLUMNS.map((k) => `<td class="whitespace-nowrap px-3 py-2${NUMERIC.has(k) ? ' text-right num' : ''}">${k === 'adapter' ? `<button type="button" data-bench="result-row" class="text-left underline decoration-dotted underline-offset-2 hover:text-[var(--mj-accent)]" aria-label="${esc(`${t(lang, 'data.row')} ${c[k]}`)}"><code>${esc(c[k])}</code></button>` : esc(shown(k, c[k], lang))}</td>`).join('')}</tr>`).join('\n');
  return `<div class="flex flex-wrap items-end gap-3 pb-3">
<div><label for="d-suite" class="block text-sm text-[var(--mj-muted)]">${esc(t(lang, 'data.suite'))}</label>
<select id="d-suite" data-bench="filter-select" class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base"><option value="">${esc(t(lang, 'data.both'))}</option><option value="end_to_end">${esc(t(lang, 'suite.end_to_end'))}</option><option value="splitwise">${esc(t(lang, 'suite.splitwise'))}</option></select></div>
<div class="grow"><label for="d-q" class="block text-sm text-[var(--mj-muted)]">${esc(t(lang, 'data.filter'))}</label>
<input id="d-q" data-bench="filter-search" type="search" class="w-full rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] p-2 text-base" placeholder="${esc(t(lang, 'data.placeholder'))}"></div>
<button type="button" id="d-csv" data-bench="csv" class="rounded-lg bg-[var(--mj-accent-fill)] px-3 py-2 text-sm font-medium text-[var(--mj-on-accent)] hover:bg-[var(--mj-accent-strong)]">${esc(t(lang, 'data.csv'))}</button>
<a id="d-json" class="rounded-lg border border-[var(--mj-line)] px-3 py-2 text-sm font-medium hover:bg-[var(--mj-sunken)]" href="https://github.com/korczis/prismatic-majordomus/blob/master/.ai/repo/benchmarks/memory/report.json?raw=1" rel="noopener">${esc(t(lang, 'data.json'))}</a>
</div>
<p class="pb-2 text-sm text-[var(--mj-muted)]" id="d-count" data-all="${rows.length}">${esc(t(lang, 'data.shown', rows.length, rows.length))}</p>
<div class="scroll max-h-[70vh] overflow-y-auto rounded-lg border border-[var(--mj-line)]"><table id="data-table" class="w-full text-sm">
<thead class="sticky top-0 bg-[var(--mj-raised)] text-left shadow-xs"><tr>${head}</tr></thead>
<tbody>${body}</tbody></table></div>
<script type="application/json" id="data-words">${JSON.stringify({ shown: [t(lang, 'data.shown', '{n}', '{all}')] }).replace(/</g, '\\u003c')}</script>`;
}

export const DATA_CLIENT = String.raw`
{
const table = document.getElementById('data-table');
if (table) {
  const body = table.tBodies[0];
  const W = JSON.parse(document.getElementById('data-words').textContent);
  const count = document.getElementById('d-count');
  const state = { key: null, dir: 1, suite: '', q: '', versions: 'current', version: null };
  const NUM = new Set(['version', 'runs', 'reads', 'errors', 'f1', 'accuracy', 'strict', 'halluc', 'budget', 'fits', 'tokens', 'p50', 'p95', 'cost']);
  const val = (tr, k) => { const v = tr.dataset[k]; return NUM.has(k) ? (v === '' ? null : Number(v)) : v; };
  function apply() {
    const rows = [...body.rows];
    if (state.key) {
      rows.sort((a, b) => { const x = val(a, state.key), y = val(b, state.key);
        if (x == null && y == null) return 0; if (x == null) return 1; if (y == null) return -1;
        return (x < y ? -1 : x > y ? 1 : 0) * state.dir; });
      rows.forEach((r) => body.appendChild(r));
    }
    const q = state.q.toLowerCase();
    let n = 0;
    rows.forEach((r) => { const on = (!state.suite || r.dataset.suite === state.suite) && (state.versions === 'all' || state.version == null || r.dataset.version === String(state.version)) && (!q || r.textContent.toLowerCase().includes(q)); r.hidden = !on; if (on) n++; });
    count.textContent = W.shown[0].replace('{n}', n).replace('{all}', rows.length);
    table.querySelectorAll('th').forEach((th) => { const k = th.querySelector('.sort').dataset.key;
      th.setAttribute('aria-sort', k === state.key ? (state.dir > 0 ? 'ascending' : 'descending') : 'none');
      th.querySelector('.arrow').textContent = k === state.key ? (state.dir > 0 ? '\u2191' : '\u2193') : '\u2195'; });
  }
  table.querySelectorAll('.sort').forEach((b) => b.addEventListener('click', () => {
    const k = b.dataset.key;
    state.dir = state.key === k ? -state.dir : (NUM.has(k) ? -1 : 1);
    state.key = k;
    apply();
  }));
  // the page's version scope reaches this table too
  document.addEventListener('bench:scope', (e) => { state.versions = e.detail.versions; state.version = e.detail.version; apply(); });
  document.getElementById('d-suite').addEventListener('change', (e) => { state.suite = e.target.value; apply(); });
  document.getElementById('d-q').addEventListener('input', (e) => { state.q = e.target.value; apply(); });
  // inside a Claude artifact the viewer saves files through its downloads capability; on the
  // site, through an ordinary download link
  let saver = null;
  if (window.claude && typeof window.claude.use === 'function') {
    window.claude.use('downloads').then((d) => { saver = d; }, () => {});
  }
  // the shown rows as CSV, raw values, so a spreadsheet reads numbers and not their display
  document.getElementById('d-csv').addEventListener('click', () => {
    const keys = [...table.querySelectorAll('.sort')].map((b) => b.dataset.key);
    const q = (s) => (/[",\n]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s);
    const lines = [keys.join(',')].concat([...body.rows].filter((r) => !r.hidden).map((r) => keys.map((k) => q(r.dataset[k] || '')).join(',')));
    if (saver) { saver.save({ filename: 'memory-benchmark.csv', data: lines.join('\n') + '\n' }).catch(() => {}); return; }
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([lines.join('\n') + '\n'], { type: 'text/csv' }));
    a.download = 'memory-benchmark.csv';
    document.body.appendChild(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  });
  // a row lists that result's failed reads, when the failures section can show its suite; a mouse may
  // press anywhere in it, the keyboard reaches the button in its adapter cell, whose click arrives here
  let turns = 0;             // only the row pressed last may still act
  const open = (tr) => {
    const suite = tr.dataset.suite;
    const go = () => window.benchToFailures && window.benchToFailures([tr.dataset.adapter]);
    const btn = document.querySelector('[data-suite="' + suite + '"].suite');
    if (btn && btn.getAttribute('aria-pressed') !== 'true') btn.click();
    // the section is ready when its suite is chosen and it offers this very result: a fixed delay
    // ran before a busy page had redrawn it, and then listed nothing or another version
    const ready = () => (!btn || btn.getAttribute('aria-pressed') === 'true')
      && [...document.getElementById('f-adapter').options].some((o) => o.value === tr.dataset.adapter);
    const until = Date.now() + 3000;
    const turn = ++turns;
    const tick = () => { if (turn !== turns) return; if (ready() || Date.now() > until) go(); else setTimeout(tick, 30); };
    tick();
  };
  body.addEventListener('click', (e) => { const tr = e.target.closest('tr'); if (tr) open(tr); });
}
}
`;
