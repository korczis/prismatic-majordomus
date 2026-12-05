// The Explorer (/explore/, site/explore.js, I5078, ADR 0248): DuckDB-WASM over the build's own tables, in a real
// browser. Each control is held to what it says:
//   - every preset runs, and "Every issue" shows exactly as many rows as the build's plan.json holds issues;
//   - the SQL field and Run answer a join across two datasets; the join preset's ids (issue, milestone, graph
//     node) are links, and every one of them answers 200;
//   - the view buttons switch between the table and a drawn chart, and the query and the view survive a reload
//     from the address alone;
//   - the filter narrows the rows shown to those that carry its text;
//   - Full window covers the viewport, Escape closes it and focus returns to the button;
// and, over all of it, no request leaves the origin (every one is aborted by the probe and recorded here):
// DuckDB runs with autoinstall_known_extensions and autoload_known_extensions off, so a query that needs an
// extension fails without asking extensions.duckdb.org for it. Rule: project.the-explorer-is-same-origin.
// The state is read through window.mjExplore, which the page publishes for exactly this.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const CLAIMED = ['data-explore-preset', 'data-explore-sql', 'data-explore-action', 'data-explore-view', 'data-explore-filter'];

export default {
  id: 'explore',
  title: 'the Explorer runs every preset and a join in DuckDB from this origin only, links every id, keeps its query in the address, and its full window closes with Escape',
  width: 1280,
  // it reloads the page and leaves a result behind: after the specs that read the page as it loads
  order: 1,
  claims: (el) => CLAIMED.some((k) => k in el.attrs),
  async exercise({ controls, page, origin, fail }) {
    const foreign = [];
    const watch = (r) => { try { const u = new URL(r.url()); if (/^https?:$/.test(u.protocol) && u.origin !== origin) foreign.push(u.href); } catch { /* not a URL */ } };
    const context = page.context();
    context.on('request', watch);
    try {
      return await drive({ controls, page, fail });
    } finally {
      context.off('request', watch);
      for (const u of [...new Set(foreign)]) fail(`the Explorer requested ${u}, which is not the site's own origin`);
    }
  },
};

async function drive({ controls, page, fail }) {
  const started = await page.waitForFunction(() => !!window.mjExplore, null, { timeout: 15000, polling: 100 }).then(() => true, () => false);
  if (!started) { fail('the Explorer never started (no window.mjExplore after 15 s)'); return controls.length; }
  const state = () => page.evaluate(() => window.mjExplore.state());
  // a run is over when the run counter moved past what it was and nothing is running
  const settle = async (before, what) => {
    const ok = await page.waitForFunction((n) => { const s = window.mjExplore.state(); return s.runs > n && !s.running; }, before, { timeout: 120000, polling: 100 }).then(() => true, () => false);
    if (!ok) fail(`${what} did not finish within 120 s`);
    return state();
  };
  const runs = async () => (await state()).runs;
  const of = (attr, value) => controls.find((c) => c.attrs[attr] === value);
  const touched = new Set();
  const root = process.env.MJ_PROBE_ROOT || process.cwd();
  const plan = JSON.parse(readFileSync(join(root, 'site', 'data', 'generated', 'plan.json'), 'utf8'));

  // every preset
  const presets = controls.filter((c) => 'data-explore-preset' in c.attrs);
  if (!presets.some((c) => c.attrs['data-explore-preset'] === 'issues')) fail('no "issues" preset to hold to plan.json');
  for (const c of presets) {
    const id = c.attrs['data-explore-preset'];
    const n = await runs();
    await c.locator.click();
    touched.add(c);
    const s = await settle(n, `preset ${id}`);
    if (s.error) { fail(`preset ${id} failed: ${s.error.slice(0, 200)}`); continue; }
    if (!(s.rows > 0)) fail(`preset ${id} returned no row`);
    if ((await c.locator.getAttribute('aria-pressed')) !== 'true') fail(`preset ${id} does not say it is the one shown`);
    if (id === 'issues') {
      const want = (plan.issues || []).length;
      if (s.rows !== want) fail(`preset issues shows ${s.rows} row(s); the build's plan.json holds ${want} issue(s)`);
      const shown = await page.locator('[data-explore-count]').getAttribute('data-rows');
      if (shown !== String(want)) fail(`the row count the page shows is ${shown}, plan.json holds ${want}`);
    }
    if (id === 'issue-nodes') {
      // the join of two datasets: every id it returns is a link, and every link answers 200
      const cells = await page.evaluate(() => {
        const head = [...document.querySelectorAll('[data-explore-table] thead th')].map((th) => th.textContent.replace(/[▲▼↕]/g, '').trim());
        return [...document.querySelectorAll('[data-explore-table] tbody tr')].map((tr) => Object.fromEntries([...tr.children].map((td, i) => {
          const a = td.querySelector('a[data-explore-link]');
          return [head[i], { text: td.textContent, href: a ? a.href : null }];
        })));
      });
      if (!cells.length) fail('the join preset drew no row');
      const hrefs = new Set();
      for (const row of cells) {
        for (const col of ['id', 'milestone', 'node']) {
          if (!row[col]) { fail(`the join result has no column ${col}`); continue; }
          if (!row[col].href) fail(`id ${row[col].text} in column ${col} of the join is not a link`);
          else hrefs.add(row[col].href);
        }
      }
      const statuses = await page.evaluate((list) => Promise.all(list.map((h) => fetch(h).then((r) => [h, r.status], () => [h, 0]))), [...hrefs]);
      for (const [h, st] of statuses) if (st !== 200) fail(`the join links ${h}, which answers ${st}`);
    }
  }

  // the SQL field and Run: a join across two datasets, typed
  const sql = controls.find((c) => 'data-explore-sql' in c.attrs);
  const run = of('data-explore-action', 'run');
  const typed = "SELECT i.milestone, m.title AS milestone_title, count(*) AS done FROM issues i JOIN milestones m ON m.id = i.milestone WHERE i.status = 'DONE' GROUP BY ALL ORDER BY done DESC, i.milestone LIMIT 7";
  if (sql && run) {
    await sql.locator.fill(typed);
    touched.add(sql);
    const n = await runs();
    await run.locator.click();
    touched.add(run);
    const s = await settle(n, 'the typed join');
    if (s.error) fail(`the typed join failed: ${s.error.slice(0, 200)}`);
    else if (s.rows !== 7) fail(`the typed join returned ${s.rows} row(s), not 7`);
    if (!s.loaded.includes('milestones')) fail('the typed join did not read the milestones table it names');
  } else fail('the Explorer has no SQL field or no Run button');

  // the settings that keep DuckDB at home, and a query that would need an extension
  for (const name of ['autoinstall_known_extensions', 'autoload_known_extensions']) {
    const v = await page.evaluate((n) => window.mjExplore.setting(n), name);
    if (v !== 'false') fail(`DuckDB runs with ${name} = ${v}`);
  }
  if (sql && run) {
    await sql.locator.fill("SELECT * FROM read_json('explore/tables/issues.json')");
    const n = await runs();
    await run.locator.click();
    const s = await settle(n, 'a query that needs the json extension');
    if (!s.error) fail('a query that needs the json extension ran; DuckDB must not have fetched it');
    await sql.locator.fill(typed);
    const m = await runs();
    await run.locator.click();
    await settle(m, 'the typed join, again');
  }

  // the view, kept in the address with the query
  const chart = of('data-explore-view', 'chart');
  const table = of('data-explore-view', 'table');
  if (chart && table) {
    await chart.locator.click();
    touched.add(chart);
    const drawn = await page.waitForFunction(() => window.mjExplore.state().chart === 'drawn', null, { timeout: 30000, polling: 100 }).then(() => true, () => false);
    if (!drawn) fail('Chart drew no chart of the typed join');
    if (!(await page.locator('[data-explore-chart] svg').count())) fail('Chart left no drawing in the panel');
    const url = new URL(page.url());
    if (url.searchParams.get('q') !== typed) fail(`the address holds q=${url.searchParams.get('q')}, not the query that ran`);
    if (url.searchParams.get('view') !== 'chart') fail(`the address holds view=${url.searchParams.get('view')}, not chart`);
    await page.goto(url.href, { waitUntil: 'load' });
    await page.waitForFunction(() => window.mjExplore && window.mjExplore.state().runs > 0 && !window.mjExplore.state().running, null, { timeout: 120000, polling: 100 }).catch(() => {});
    const back = await state();
    if (back.sql !== typed) fail(`the reloaded page holds the query "${back.sql.slice(0, 80)}", not the one in its address`);
    if (back.view !== 'chart') fail(`the reloaded page shows the ${back.view}, not the chart its address names`);
    if (back.rows !== 7) fail(`the reloaded page shows ${back.rows} row(s), not the 7 it showed`);
    // the controls are the reloaded page's now
    const fresh = (attr, value) => page.locator(`[${attr}="${value}"]`);
    await fresh('data-explore-view', 'table').click();
    touched.add(table);
    if ((await state()).view !== 'table') fail('Table did not bring the table back');
    if (await page.locator('[data-explore-table]').isHidden()) fail('Table left the table hidden');
    if (new URL(page.url()).searchParams.get('view') !== 'table') fail('Table did not put view=table in the address');
  } else fail('the Explorer has no Table and Chart buttons');

  // the filter: on the reloaded page, the rows shown all carry its text
  const filter = controls.find((c) => 'data-explore-filter' in c.attrs);
  if (filter) {
    const box = page.locator('[data-explore-filter]');
    const before = await state();
    const term = await page.locator('[data-explore-table] tbody tr td').first().textContent();
    await box.fill(term.trim());
    touched.add(filter);
    const after = await state();
    if (!(after.shown >= 1 && after.shown <= before.shown)) fail(`the filter "${term}" left ${after.shown} of ${before.shown} row(s)`);
    const off = await page.evaluate((t) => [...document.querySelectorAll('[data-explore-table] tbody tr')].filter((tr) => !tr.textContent.toLowerCase().includes(t.toLowerCase())).length, term.trim());
    if (off) fail(`${off} row(s) shown do not carry the filter's text`);
    await box.fill('');
    if ((await state()).shown !== before.shown) fail('clearing the filter did not bring every row back');
  } else fail('the Explorer has no filter');

  // full window, closed by Escape, focus returned
  const max = of('data-explore-action', 'maximise');
  if (max) {
    const button = page.locator('[data-explore-action="maximise"]');
    await button.click();
    touched.add(max);
    const box = await page.locator('[data-explore-panel]').boundingBox();
    const vp = await page.evaluate(() => ({ w: window.innerWidth, h: window.innerHeight }));
    if (!box || Math.abs(box.x) > 1 || Math.abs(box.y) > 1 || Math.abs(box.width - vp.w) > 20 || Math.abs(box.height - vp.h) > 1) {
      fail(`Full window put the panel at ${box ? `${Math.round(box.x)},${Math.round(box.y)} ${Math.round(box.width)}x${Math.round(box.height)}` : 'nowhere'}, not over the ${vp.w}x${vp.h} viewport`);
    }
    if ((await button.getAttribute('aria-expanded')) !== 'true') fail('Full window does not say it is open');
    await page.locator('[data-explore-sql]').focus();
    await page.keyboard.press('Escape');
    if ((await state()).maximised) fail('Escape did not close the full window');
    if (!(await button.evaluate((b) => document.activeElement === b))) fail('closing the full window did not return focus to its button');
    if ((await button.getAttribute('aria-expanded')) !== 'false') fail('the closed full window still says it is open');
  } else fail('the Explorer has no Full window button');

  for (const c of controls) if (!touched.has(c)) fail(`the control ${JSON.stringify(c.attrs).slice(0, 120)} was not driven`);
  return controls.length;
}
