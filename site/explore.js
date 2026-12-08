// The Explorer (/explore/, I5078, ADR 0248): SQL over the datasets this site is built from, run by
// DuckDB-WASM in the reader's browser.
//
// The tables are files of the build (explore/tables/*.json and their manifest, written by
// scripts/lib/explore-tables.mjs from the data the pages were rendered from). DuckDB is a projection
// over them, never a store: it is fetched from this origin on the first query (the eh build that
// scripts/site-build vendors), each table is read the first time a query names it, and nothing
// outlives the page. No request leaves the origin: the extensions DuckDB would install or load by
// itself are switched off before the first query (autoinstall_known_extensions and
// autoload_known_extensions), so a query that needs one fails with DuckDB's own message instead of
// fetching it. Rule: project.the-explorer-is-same-origin.
//
// A result is drawn as a table (sortable headers, a filter, pages of PAGE rows) and as a bar chart
// (Apache ECharts, the build the site's charts use, fetched on first use). Every cell whose text is
// an identity of the `links` table, the site's link resolver, links to its page, and a bar of one
// opens it. The query and the view are kept in the address (?q=...&view=table|chart), so a reload or
// a shared link gives the same result back. The panel opens to the full window and Escape closes it,
// returning focus to the button that opened it.
//
// window.mjExplore is what a probe may ask: the state, and the value of a DuckDB setting.
(function () {
  'use strict';
  var root = document.querySelector('[data-explore]');
  if (!root) { return; }
  var PAGE = 50;
  var CHART_MAX = 60;
  var dir = function (v) { v = new URL(v, window.location.href).href; return v.charAt(v.length - 1) === '/' ? v : v + '/'; };
  var tablesUrl = dir(root.getAttribute('data-explore-tables'));
  var duckUrl = dir(root.getAttribute('data-explore-duckdb'));
  var baseUrl = dir(root.getAttribute('data-explore-base'));
  var echartsUrl = new URL(root.getAttribute('data-explore-echarts'), window.location.href).href;
  var $ = function (sel) { return root.querySelector(sel); };
  var panel = $('[data-explore-panel]');
  var sqlBox = $('[data-explore-sql]');
  var form = $('[data-explore-form]');
  var statusEl = $('[data-explore-status]');
  var errorEl = $('[data-explore-error]');
  var countEl = $('[data-explore-count]');
  var tableEl = $('[data-explore-table]');
  var chartEl = $('[data-explore-chart]');
  var rangeEl = $('[data-explore-range]');
  var filterEl = $('[data-explore-filter]');
  var maxBtn = $('[data-explore-action="maximise"]');
  var prevBtn = $('[data-explore-page="prev"]');
  var nextBtn = $('[data-explore-page="next"]');
  var presets = Array.prototype.slice.call(root.querySelectorAll('[data-explore-preset]'));
  var viewBtns = Array.prototype.slice.call(root.querySelectorAll('[data-explore-view]'));

  var state = {
    sql: '', view: 'table', columns: [], rows: [], shown: [], page: 0, sort: null,
    running: false, ready: false, error: null, loaded: [], maximised: false, chart: null, runs: 0
  };
  var manifest = null, links = null, duck = null, chartLib = null;

  function say(text) { statusEl.textContent = text; }
  function fail(text) {
    state.error = text;
    errorEl.textContent = text;
    errorEl.classList.remove('hidden');
  }
  function clearError() { state.error = null; errorEl.textContent = ''; errorEl.classList.add('hidden'); }

  function getManifest() {
    if (!manifest) {
      manifest = fetch(tablesUrl + 'manifest.json').then(function (r) {
        if (!r.ok) { throw new Error('the tables manifest answered ' + r.status); }
        return r.json();
      });
    }
    return manifest;
  }

  // The resolver: identity (lower case) -> route, from the build's `links` table.
  function getLinks() {
    if (!links) {
      links = fetch(tablesUrl + 'links.json').then(function (r) { return r.json(); }).then(function (rows) {
        var m = new Map();
        rows.forEach(function (row) { m.set(row.identity, row.route); });
        return m;
      });
    }
    return links;
  }

  function hrefOf(map, value) {
    if (typeof value !== 'string' || value.length > 200) { return null; }
    var route = map.get(value.trim().toLowerCase());
    return route ? baseUrl + route.replace(/^\//, '') : null;
  }

  // DuckDB, from this origin, once: the worker and the wasm are the vendored eh build.
  function getDuck() {
    if (duck) { return duck; }
    duck = (async function () {
      say('Loading DuckDB from this site…');
      var mod = await import(duckUrl + 'duckdb-browser.mjs');
      var worker = new Worker(duckUrl + 'duckdb-browser-eh.worker.js');
      var db = new mod.AsyncDuckDB(new mod.VoidLogger(), worker);
      await db.instantiate(duckUrl + 'duckdb-eh.wasm');
      await db.open({ query: { castBigIntToDouble: true, castTimestampToDate: true } });
      var conn = await db.connect();
      await conn.query('SET autoinstall_known_extensions = false');
      await conn.query('SET autoload_known_extensions = false');
      return { db: db, conn: conn };
    })();
    duck.catch(function () { duck = null; });
    return duck;
  }

  // Read every table the query names that is not read yet.
  async function load(sql) {
    var m = await getManifest();
    var d = await getDuck();
    var wanted = m.tables.filter(function (t) {
      return state.loaded.indexOf(t.name) < 0 && new RegExp('(^|[^A-Za-z0-9_])' + t.name + '([^A-Za-z0-9_]|$)', 'i').test(sql);
    });
    for (var i = 0; i < wanted.length; i++) {
      var t = wanted[i];
      say('Reading ' + t.name + ' (' + t.rows + ' rows)…');
      var r = await fetch(tablesUrl + t.file);
      if (!r.ok) { throw new Error('table ' + t.name + ' answered ' + r.status); }
      await d.db.registerFileText(t.file, await r.text());
      await d.conn.insertJSONFromPath(t.file, { name: t.name });
      state.loaded.push(t.name);
    }
    return d;
  }

  function cell(v) {
    if (v === null || v === undefined) { return null; }
    if (v instanceof Date) {
      var iso = v.toISOString();
      return iso.slice(11, 19) === '00:00:00' ? iso.slice(0, 10) : iso.slice(0, 10) + ' ' + iso.slice(11, 19) + 'Z';
    }
    if (typeof v === 'bigint') { return Number(v); }
    if (typeof v === 'object') { return JSON.stringify(v); }
    return v;
  }

  async function run(sql, opts) {
    opts = opts || {};
    sql = String(sql || '').trim();
    if (!sql || state.running) { return; }
    state.running = true; state.ready = false; clearError();
    state.sql = sql;
    if (sqlBox.value !== sql) { sqlBox.value = sql; }
    if (!opts.fromAddress) { remember(); }
    var t0 = performance.now();
    try {
      var d = await load(sql);
      say('Running…');
      var result = await d.conn.query(sql);
      var map = await getLinks();
      state.columns = result.schema.fields.map(function (f) { return f.name; });
      // a date or a timestamp arrives as milliseconds; it is shown, sorted and charted as its day
      var dated = result.schema.fields.map(function (f) { return /^(Date|Timestamp)/.test(String(f.type)); });
      state.rows = result.toArray().map(function (row) {
        var o = row.toJSON();
        return state.columns.map(function (c, i) {
          var v = o[c];
          if (dated[i] && v !== null && v !== undefined && !(v instanceof Date)) { v = new Date(Number(v)); }
          return cell(v);
        });
      });
      state.links = map;
      state.sort = null; state.page = 0; filterEl.value = '';
      refilter();
      say(state.rows.length + ' row(s) in ' + Math.round(performance.now() - t0) + ' ms, from ' +
        (state.loaded.length ? state.loaded.join(', ') : 'no table') + '.');
    } catch (e) {
      state.columns = []; state.rows = []; state.shown = [];
      draw();
      fail(String(e && e.message ? e.message : e).split('\n')[0]);
      say('The query did not run.');
    } finally {
      state.running = false; state.ready = true; state.runs++;
    }
  }

  function refilter() {
    var q = filterEl.value.trim().toLowerCase();
    state.shown = !q ? state.rows.slice() : state.rows.filter(function (r) {
      return r.some(function (v) { return v !== null && String(v).toLowerCase().indexOf(q) >= 0; });
    });
    if (state.sort) {
      var i = state.sort.column, dirn = state.sort.descending ? -1 : 1;
      state.shown.sort(function (a, b) {
        var x = a[i], y = b[i];
        if (x === y) { return 0; }
        if (x === null) { return 1; }
        if (y === null) { return -1; }
        // numbers by value, text by code unit: the same order in every reader's locale
        if (typeof x === 'number' && typeof y === 'number') { return (x - y) * dirn; }
        x = String(x); y = String(y);
        return (x < y ? -1 : x > y ? 1 : 0) * dirn;
      });
    }
    state.page = Math.min(state.page, Math.max(0, Math.ceil(state.shown.length / PAGE) - 1));
    draw();
  }

  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) { e.className = cls; }
    if (text !== undefined && text !== null) { e.textContent = text; }
    return e;
  }

  function draw() {
    var n = state.rows.length;
    countEl.setAttribute('data-rows', state.columns.length ? String(n) : '');
    countEl.textContent = state.columns.length ? n + ' row(s)' + (state.shown.length !== n ? ', ' + state.shown.length + ' shown' : '') : 'No result';
    drawTable();
    if (state.view === 'chart') { drawChart(); }
  }

  function drawTable() {
    tableEl.textContent = '';
    if (!state.columns.length) { rangeEl.textContent = ''; prevBtn.disabled = true; nextBtn.disabled = true; return; }
    var wrap = el('div', 'overflow-x-auto');
    wrap.setAttribute('tabindex', '0');
    wrap.setAttribute('role', 'region');
    wrap.setAttribute('aria-label', 'Query result');
    var table = el('table', 'w-full text-left text-sm text-body');
    var thead = el('thead', 'bg-neutral-secondary-soft text-xs uppercase text-body-subtle');
    var tr = el('tr');
    state.columns.forEach(function (c, i) {
      var th = el('th', 'px-4 py-3 whitespace-nowrap');
      th.setAttribute('scope', 'col');
      var sorted = state.sort && state.sort.column === i;
      th.setAttribute('aria-sort', sorted ? (state.sort.descending ? 'descending' : 'ascending') : 'none');
      var b = el('button', 'inline-flex items-center gap-1 font-semibold uppercase hover:text-heading focus:outline-none focus:ring-2 focus:ring-neutral-tertiary rounded-sm', c);
      b.type = 'button';
      b.setAttribute('data-explore-sort', String(i));
      b.appendChild(el('span', 'text-body-subtle', sorted ? (state.sort.descending ? '▼' : '▲') : '↕'));
      th.appendChild(b);
      tr.appendChild(th);
    });
    thead.appendChild(tr);
    table.appendChild(thead);
    var tbody = el('tbody');
    var start = state.page * PAGE, rows = state.shown.slice(start, start + PAGE);
    rows.forEach(function (r) {
      var row = el('tr', 'border-b border-default hover:bg-neutral-secondary-soft');
      r.forEach(function (v) {
        var td = el('td', 'px-4 py-2 align-top break-words');
        var href = hrefOf(state.links, v);
        if (href) {
          var a = el('a', 'font-medium text-fg-brand hover:underline', v);
          a.href = href;
          a.setAttribute('data-explore-link', '');
          td.appendChild(a);
        } else if (v === null) {
          td.appendChild(el('span', 'text-body-subtle', 'null'));
        } else {
          td.textContent = String(v);
          if (typeof v === 'number') { td.className += ' text-right font-mono'; }
        }
        row.appendChild(td);
      });
      tbody.appendChild(row);
    });
    table.appendChild(tbody);
    wrap.appendChild(table);
    tableEl.appendChild(wrap);
    var total = state.shown.length;
    rangeEl.textContent = total ? 'Showing ' + (start + 1) + '–' + Math.min(start + PAGE, total) + ' of ' + total : 'No row matches';
    prevBtn.disabled = state.page === 0;
    nextBtn.disabled = start + PAGE >= total;
  }

  // A colour is a design token the page declares, never a literal of this file: an
  // undeclared token leaves the chart's own default in place (scripts/ci/design-check).
  function token(name) {
    var v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
    return v || undefined;
  }

  function getECharts() {
    if (window.echarts && typeof window.echarts.init === 'function') { return Promise.resolve(window.echarts); }
    if (!chartLib) {
      chartLib = new Promise(function (resolve, reject) {
        var s = document.createElement('script');
        s.src = echartsUrl;
        s.onload = function () { window.echarts ? resolve(window.echarts) : reject(new Error('the ECharts build defined nothing')); };
        s.onerror = function () { reject(new Error('the ECharts build did not load')); };
        document.head.appendChild(s);
      });
    }
    return chartLib;
  }

  // The chart: one bar per row shown (the first CHART_MAX), named by the row's text columns and
  // measured by its first numeric column. A bar whose first column is an id opens its page.
  async function drawChart() {
    var numeric = -1;
    for (var i = 0; i < state.columns.length && numeric < 0; i++) {
      if (state.shown.length && state.shown.every(function (r) { return r[i] === null || typeof r[i] === 'number'; }) &&
          state.shown.some(function (r) { return typeof r[i] === 'number'; })) { numeric = i; }
    }
    if (numeric < 0) {
      if (state.chart) { state.chart.dispose(); state.chart = null; }
      chartEl.textContent = '';
      chartEl.appendChild(el('p', 'p-4 text-sm text-body', state.columns.length ? 'This result has no numeric column to draw; the table holds it.' : 'Run a query to draw it.'));
      chartEl.setAttribute('data-chart-state', 'none');
      return;
    }
    var rows = state.shown.slice(0, CHART_MAX);
    var names = rows.map(function (r) {
      return r.filter(function (v, k) { return k !== numeric && v !== null && typeof v !== 'number'; }).slice(0, 2).join(' · ') || String(rows.indexOf(r) + 1);
    });
    var lib;
    try { lib = await getECharts(); } catch (e) { fail(e.message); return; }
    if (state.view !== 'chart') { return; }
    if (state.chart && state.chart.getDom() !== chartEl) { state.chart.dispose(); state.chart = null; }
    if (!state.chart) { chartEl.textContent = ''; state.chart = lib.init(chartEl, null, { renderer: 'svg' }); }
    var fg = token('--mj-body');
    state.chart.setOption({
      animation: false,
      grid: { left: 8, right: 24, top: 16, bottom: 8, containLabel: true },
      tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' } },
      xAxis: { type: 'value', axisLabel: { color: fg } },
      yAxis: { type: 'category', inverse: true, data: names, axisLabel: { color: fg, width: 220, overflow: 'truncate' } },
      series: [{ type: 'bar', name: state.columns[numeric], data: rows.map(function (r) { return r[numeric]; }),
        itemStyle: { color: token('--mj-series-1'), borderRadius: [0, 3, 3, 0] } }]
    }, true);
    state.chart.off('click');
    state.chart.on('click', function (p) {
      var href = hrefOf(state.links, rows[p.dataIndex] && rows[p.dataIndex][0]);
      if (href) { window.location.href = href; }
    });
    state.chart.resize();
    chartEl.setAttribute('data-chart-state', 'drawn');
  }

  function setView(view, opts) {
    state.view = view === 'chart' ? 'chart' : 'table';
    viewBtns.forEach(function (b) { b.setAttribute('aria-pressed', String(b.getAttribute('data-explore-view') === state.view)); });
    tableEl.classList.toggle('hidden', state.view !== 'table');
    chartEl.classList.toggle('hidden', state.view !== 'chart');
    if (state.view === 'chart') { drawChart(); }
    if (!(opts && opts.quiet)) { remember(); }
  }

  // The address holds the query and the view, replaced rather than pushed, so Back leaves the page.
  function remember() {
    var u = new URL(window.location.href);
    if (state.sql) { u.searchParams.set('q', state.sql); } else { u.searchParams.delete('q'); }
    u.searchParams.set('view', state.view);
    try { window.history.replaceState(null, '', u.pathname + u.search + u.hash); } catch (e) { /* a sandboxed page */ }
  }

  function setMaximised(on) {
    state.maximised = on;
    // the panel is `relative` in place; a position is one utility, so the two never stand together
    panel.classList.toggle('relative', !on);
    panel.classList.toggle('fixed', on);
    panel.classList.toggle('inset-0', on);
    panel.classList.toggle('z-[60]', on);
    panel.classList.toggle('rounded-none', on);
    panel.classList.toggle('overflow-auto', on);
    panel.classList.toggle('overflow-hidden', !on);
    document.documentElement.classList.toggle('overflow-hidden', on);
    maxBtn.setAttribute('aria-expanded', String(on));
    $('[data-explore-maximise-label]').textContent = on ? 'Close full window' : 'Full window';
    if (!on) { maxBtn.focus(); }
    if (state.chart) { state.chart.resize(); }
  }

  function datasets() {
    getManifest().then(function (m) {
      var box = $('[data-explore-datasets]');
      box.textContent = '';
      m.tables.forEach(function (t) {
        var card = el('div', 'min-w-0 rounded-base border border-default bg-neutral-primary-soft p-4');
        var h = el('p', 'flex items-baseline justify-between gap-2');
        h.appendChild(el('code', 'font-mono text-sm font-semibold text-heading', t.name));
        h.appendChild(el('span', 'font-mono text-xs text-body-subtle', t.rows + ' rows'));
        card.appendChild(h);
        card.appendChild(el('p', 'mt-1 text-sm text-body', t.description));
        card.appendChild(el('p', 'mt-2 break-words font-mono text-xs text-body-subtle', t.columns.join(', ')));
        card.appendChild(el('p', 'mt-1 break-words text-xs text-body-subtle', t.source));
        box.appendChild(card);
      });
    }).catch(function (e) { fail(e.message); });
  }

  // wiring
  presets.forEach(function (b) {
    b.addEventListener('click', function () {
      presets.forEach(function (o) { o.setAttribute('aria-pressed', String(o === b)); });
      setView(b.getAttribute('data-view') || 'table', { quiet: true });
      run(b.getAttribute('data-sql'));
    });
  });
  form.addEventListener('submit', function (e) {
    e.preventDefault();
    presets.forEach(function (o) { o.setAttribute('aria-pressed', String(o.getAttribute('data-sql') === sqlBox.value.trim())); });
    run(sqlBox.value);
  });
  sqlBox.addEventListener('keydown', function (e) {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); form.requestSubmit ? form.requestSubmit() : run(sqlBox.value); }
  });
  viewBtns.forEach(function (b) { b.addEventListener('click', function () { setView(b.getAttribute('data-explore-view')); }); });
  filterEl.addEventListener('input', function () { state.page = 0; refilter(); });
  prevBtn.addEventListener('click', function () { if (state.page > 0) { state.page--; drawTable(); } });
  nextBtn.addEventListener('click', function () { if ((state.page + 1) * PAGE < state.shown.length) { state.page++; drawTable(); } });
  tableEl.addEventListener('click', function (e) {
    var b = e.target.closest('[data-explore-sort]');
    if (!b) { return; }
    var i = Number(b.getAttribute('data-explore-sort'));
    state.sort = state.sort && state.sort.column === i ? { column: i, descending: !state.sort.descending } : { column: i, descending: false };
    refilter();
    var again = tableEl.querySelector('[data-explore-sort="' + i + '"]');
    if (again) { again.focus(); }
  });
  maxBtn.addEventListener('click', function () { setMaximised(!state.maximised); });
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape' && state.maximised) { e.preventDefault(); setMaximised(false); }
  });
  window.addEventListener('resize', function () { if (state.chart) { state.chart.resize(); } });

  window.mjExplore = {
    state: function () {
      return { sql: state.sql, view: state.view, columns: state.columns.slice(), rows: state.rows.length,
        shown: state.shown.length, running: state.running, ready: state.ready, error: state.error,
        loaded: state.loaded.slice(), maximised: state.maximised, runs: state.runs,
        chart: chartEl.getAttribute('data-chart-state') || null };
    },
    // the value of one DuckDB setting, read through the page's own connection
    setting: async function (name) {
      var d = await getDuck();
      var r = await d.conn.query("SELECT current_setting('" + String(name).replace(/'/g, "''") + "') AS v");
      return String(r.toArray()[0].toJSON().v);
    }
  };

  datasets();
  var here = new URL(window.location.href);
  setView(here.searchParams.get('view') || 'table', { quiet: true });
  if (here.searchParams.get('q')) {
    var q = here.searchParams.get('q');
    presets.forEach(function (o) { o.setAttribute('aria-pressed', String(o.getAttribute('data-sql') === q)); });
    run(q, { fromAddress: true });
  }
})();
