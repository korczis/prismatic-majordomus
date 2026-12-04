// The benchmark page in a real browser: every chart renders at a real width, every control does
// what it says (suite, metric, breakdown, comparisons, maximize and Escape, the failure filters
// and drawer, the glossary, the section navigation, the dark theme), nothing widens a 390 px
// screen, and the page raises no error.
//
//   node scripts/lib/memory-bench/page.e2e.mjs PAGE.html
//
// Prints NO-BROWSER and exits 0 when no browser starts (the caller decides what that means);
// exits 1 naming the first expectation that failed.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { launch } from '../browser.mjs';
import { renderPage } from './page.mjs';

// a file, or the address the page is served at (the deployment's check drives the public page)
const arg = process.argv[2] ?? '';
const served = /^https?:\/\//.test(arg);
const file = served ? arg : path.resolve(arg);
const address = (query = '') => (served ? arg : `file://${file}`) + query;
const fail = (why) => { process.stderr.write(`page.e2e: ${why}\n`); process.exit(1); };

const browser = await launch();
if (!browser) { process.stdout.write('NO-BROWSER\n'); process.exit(0); }
const errors = [];
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.goto(address());
  await page.waitForFunction(() => window.echarts && window.Alpine && window.Alpine.store('bench')
    && document.querySelector('#f-rows tr'), null, { timeout: 60000 });
  const story = await page.locator('#sec-summary article').count();
  if (story < 5) fail(`the summary holds ${story} paragraphs`);
  const charts = () => page.evaluate(() => [...document.querySelectorAll('.chart')].map((el) => {
    const c = window.echarts.getInstanceByDom(el);
    // a chart with nothing to draw says so in its note instead of drawing an empty frame
    const said = /^Not measured/.test(document.getElementById(el.id.replace(/^chart-/, '') + '-note')?.textContent ?? '');
    return { id: el.id, ok: Boolean(c) && el.clientWidth > 0 && (c.getOption().series.length > 0 || said) };
  }));
  // styled by its own compiled stylesheet: no Tailwind runtime, and a utility takes effect
  const styled = await page.evaluate(() => ({
    runtime: [...document.scripts].some((x) => /tailwindcss/.test(x.src)),
    compiled: Boolean(document.querySelector('style[data-tailwind]')),
    weight: getComputedStyle(document.querySelector('.font-semibold')).fontWeight,
  }));
  if (styled.runtime) fail('the page loads a Tailwind runtime');
  if (!styled.compiled || styled.weight !== '600') fail(`the compiled stylesheet does not style the page (font-semibold weighs ${styled.weight})`);
  // the landing's tour: opens on its button, walks the sections with its step in the address,
  // never in the hash, closes on Escape and gives focus back; an address with ?tour=N opens it
  const tourStep = () => page.evaluate(() => new URLSearchParams(location.search).get('tour'));
  await page.click('[data-tour-start]');
  await page.waitForSelector('[role=dialog][aria-labelledby=tour-title]', { state: 'visible', timeout: 5000 })
    .catch(() => fail('the tour does not open'));
  if (await tourStep() !== '1') fail(`the tour's first step is ${await tourStep()} in the address`);
  const first = await page.textContent('#tour-title');
  await page.click('[role=dialog] [x-ref=next]');
  if (await tourStep() !== '2' || await page.textContent('#tour-title') === first) fail('Next does not move the tour on');
  const marked = await page.evaluate(() => document.querySelectorAll('.toured').length);
  if (marked !== 1) fail(`the tour marks ${marked} sections`);
  await page.keyboard.press('Escape');
  await page.waitForSelector('[role=dialog][aria-labelledby=tour-title]', { state: 'hidden', timeout: 5000 })
    .catch(() => fail('Escape does not close the tour'));
  if (await tourStep() !== null) fail('the closed tour stays in the address');
  if (!await page.evaluate(() => document.activeElement && document.activeElement.hasAttribute('data-tour-start'))) fail('focus does not return to the tour button');
  if (await page.evaluate(() => document.querySelectorAll('.toured').length)) fail('the closed tour leaves a section marked');
  const deep = await browser.newPage({ viewport: { width: 390, height: 844 } });
  await deep.goto(address('?tour=3'));
  await deep.waitForSelector('[role=dialog][aria-labelledby=tour-title]', { state: 'visible', timeout: 10000 })
    .catch(() => fail('an address with ?tour=3 does not open the tour'));
  const deepTitle = await deep.textContent('#tour-title');
  const third = await deep.evaluate(() => document.querySelectorAll('nav[aria-label] ul a[href^="#"]')[2].textContent);
  if (deepTitle !== third) fail(`?tour=3 opens "${deepTitle}", not "${third}"`);
  const wide = await deep.evaluate(() => document.documentElement.scrollWidth);
  if (wide > 390) fail(`the landing is ${wide} px wide at 390`);
  await deep.close();
  const bad = (await charts()).filter((c) => !c.ok).map((c) => c.id);
  if (bad.length) fail(`chart(s) without an instance, a width or a series: ${bad.join(', ')}`);

  const before = await page.locator('#f-rows tr').count();
  await page.click('button[data-suite=splitwise]');
  await page.waitForFunction(() => location.hash === '#splitwise', null, { timeout: 5000 })
    .catch(() => fail('the suite is not in the address'));
  if (await page.getAttribute('button[data-suite=splitwise]', 'aria-pressed') !== 'true') {
    fail('the Splitwise switch is not pressed');
  }
  await page.waitForFunction(() => document.getElementById('metric').value === 'accuracy', null, { timeout: 5000 })
    .catch(() => fail('Splitwise does not open on accuracy'));
  // the score chart draws accuracy with errored reads counted wrong, as every figure states it
  await page.waitForTimeout(300);
  const drawn = await page.evaluate(() => {
    const D = JSON.parse(document.getElementById('bench-data').textContent);
    const c = window.echarts.getInstanceByDom(document.getElementById('chart-score'));
    const values = c.getOption().series.flatMap((x) => x.data.map((d) => (typeof d === 'object' && d !== null ? d.value : d)));
    const rows = D.results.filter((r) => r.suite === 'splitwise' && r.pooled.errors > 0);
    return rows.map((r) => ({ all: r.accuracy_all_reads.mean, scored: r.accuracy.mean,
      drawnAll: values.some((v) => Math.abs(v - r.accuracy_all_reads.mean) < 1e-9 || Math.abs(v - 100 * r.accuracy_all_reads.mean) < 1e-6),
      drawnScored: values.some((v) => Math.abs(v - r.accuracy.mean) < 1e-9 || Math.abs(v - 100 * r.accuracy.mean) < 1e-6) }))
      .filter((x) => x.all !== x.scored);
  });
  if (drawn.some((x) => x.drawnScored && !x.drawnAll)) fail('a Splitwise bar leaves its errored reads out of accuracy');
  await page.selectOption('#metric', 'hallucination_rate');
  await page.waitForFunction(() => /measured here only/.test(document.getElementById('score-note').textContent),
    null, { timeout: 5000 }).catch(() => fail('a metric xmemory did not publish still draws published bars'));
  await page.selectOption('#slice', 'by_domain');
  await page.waitForFunction(() => window.Alpine.store('bench').slice === 'by_domain', null, { timeout: 5000 })
    .catch(() => fail('the breakdown select does not reach the store'));

  // the comparisons: every comparison of the suite is at least as many as Majordomus against a baseline
  const count = () => page.evaluate(() => window.echarts.getInstanceByDom(document.getElementById('chart-forest'))
    .getOption().yAxis[0].data.length);
  await page.waitForTimeout(200);
  const rivals = await count();
  await page.selectOption('#forest', 'all');
  await page.waitForTimeout(300);
  const every = await count();
  if (!(every >= rivals && every > 0)) fail(`the comparisons filter drew ${rivals} then ${every}`);
  if (!/comparisons, \d+ measured/.test(await page.textContent('#forest-note'))) fail('the forest plot states no count');
  const fnote = await page.textContent('#forest-note');
  if (!/^In accuracy, the suite.s primary metric\. version \d+: \d+ comparisons/.test(fnote)) fail(`the forest note does not name its metric and version first: ${fnote}`);
  const marks = await page.evaluate(() => JSON.stringify(window.echarts.getInstanceByDom(document.getElementById('chart-budget')).getOption().series.map((x) => x.markLine)));
  if (/xmemory/.test(marks) && !/xmemory reported [^"]*, not reproduced/.test(marks)) fail('the budget chart quotes xmemory without saying it is not reproduced');

  // the budget curves: one line per budgeted adapter family, on the budgets the report holds
  const budgets = await page.evaluate(() => window.echarts.getInstanceByDom(document.getElementById('chart-budget'))
    .getOption().xAxis[0].data);
  if (!budgets.length) fail('the budget chart has no budget');

  // the glossary opens, and the navigation marks the section in view
  await page.click('#glossary-accordion button >> nth=0');
  await page.waitForFunction(() => !document.getElementById('g-b-0').classList.contains('hidden'), null, { timeout: 5000 })
    .catch(() => fail('the glossary does not open'));
  // a section link scrolls and keeps the suite in the address
  await page.click('nav a[href="#sec-method"]');
  if (await page.evaluate(() => location.hash) !== '#splitwise') fail('a section link replaced the suite in the address');
  await page.waitForFunction(() => document.querySelector('nav a[href="#sec-method"]').getAttribute('aria-current') === 'true',
    null, { timeout: 5000 }).catch(() => fail('the navigation does not mark the section in view'));
  await page.evaluate(() => window.scrollTo(0, 0));

  await page.click('#frame-score .maximize');
  const maxed = await page.evaluate(() => document.querySelector('#frame-score').classList.contains('max')
    && document.querySelector('main > .grid').inert);
  if (!maxed) fail('maximize did not take the viewport and make the rest inert');
  await page.keyboard.press('Escape');
  if (await page.evaluate(() => document.querySelector('#frame-score').classList.contains('max'))) {
    fail('Escape did not restore the maximized chart');
  }

  const classes = await page.locator('#f-class option').count();
  if (classes < 2) fail('the failure filter offers no class');
  await page.selectOption('#f-class', { index: 1 });
  await page.fill('#f-q', 'zzzz-no-such-read');
  if (await page.locator('#f-rows tr').count() !== 0) fail('the search does not filter the failures');
  await page.fill('#f-q', '');
  await page.locator('#f-rows tr').first().click();
  await page.waitForFunction(() => !document.getElementById('drawer').classList.contains('translate-x-full'));
  if (!/#/.test(await page.textContent('#drawer-title'))) fail('the drawer does not name the read');
  // the replay command names the adapter as run accepts it, one run, outside the counted runs
  const replay = await page.evaluate(() => [...document.querySelectorAll('#drawer-body div')]
    .find((d) => d.querySelector('dt').textContent === 'Replay')?.querySelector('dd').textContent ?? '');
  if (!/ --adapter [^\s@()]+ --only \S+ --runs 1 --out "\$TMPDIR\/memory-bench-replay"$/.test(replay)) fail(`the replay command is not runnable as is: ${replay}`);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForTimeout(400);
  const spill = await page.evaluate(() => { const b = document.getElementById('drawer-close'); return b.scrollWidth - b.clientWidth; });
  if (spill > 0) fail(`on a phone the drawer's Close leaves its button by ${spill} px`);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.click('#drawer-close');
  // the same from the keyboard alone: the row's button opens the drawer, Escape gives focus back to it
  await page.waitForFunction(() => document.getElementById('drawer').classList.contains('translate-x-full'));
  if (!await page.evaluate(() => document.activeElement === document.querySelector('#f-rows tr button[data-read]'))) fail('the closed drawer did not give focus back to its row');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => !document.getElementById('drawer').classList.contains('translate-x-full'), null, { timeout: 5000 })
    .catch(() => fail('Enter on a failure row does not open the drawer'));
  await page.click('#drawer-close');
  // what a reader sees: the heading stands off its sentence, and no control's words leave its box
  const look = await page.evaluate(() => {
    const h1 = document.querySelector('h1'), p = h1.nextElementSibling, v = document.getElementById('versions');
    return { gap: p.getBoundingClientRect().top - h1.getBoundingClientRect().bottom, arrow: parseFloat(getComputedStyle(v).paddingInlineEnd) };
  });
  if (look.gap < 8) fail(`the heading stands ${look.gap} px above its sentence`);
  if (look.arrow < 32) fail(`the version choice leaves ${look.arrow} px for its arrow`);
  if (await page.locator('tr[tabindex]').count()) fail('a table row takes focus itself; its button should');

  await page.evaluate(() => { document.documentElement.dataset.theme = 'dark'; });
  await page.click('button[data-suite=end_to_end]');
  await page.waitForFunction(() => location.hash === '#end-to-end', null, { timeout: 5000 })
    .catch(() => fail('returning to end-to-end did not reach the address'));
  await page.waitForTimeout(300);
  if (!await page.evaluate(() => document.documentElement.classList.contains(
    document.documentElement.dataset.themeClass))) {
    fail('data-theme=dark does not reach the page');
  }
  if (await page.locator('#f-rows tr').count() !== before) fail('returning to end-to-end lost rows');
  // explained: every term link lands on the page, and one opens its glossary entry
  const dangling = await page.evaluate(() => [...document.querySelectorAll('a.term')]
    .filter((a) => !document.getElementById(a.getAttribute('href').slice(1))).length);
  if (dangling) fail(`${dangling} term link(s) lead nowhere`);
  if (await page.locator('details.explain').count() < 10) fail('the charts are not explained');
  await page.locator('#frame-score details.explain summary').click();
  await page.locator('#frame-score details.explain a.term').first().click();
  await page.waitForFunction(() => document.querySelectorAll('#glossary-accordion button[aria-expanded="true"]').length > 0,
    null, { timeout: 5000 }).catch(() => fail('a term link does not open its glossary entry'));

  // the theme: dark and back to the system's choice, remembered across a reload
  await page.click('[data-theme-set="dark"]');
  if (!await page.evaluate(() => document.documentElement.classList.contains(document.documentElement.dataset.themeClass))) fail('the dark switch does not darken the page');
  if (await page.getAttribute('[data-theme-set="dark"]', 'aria-pressed') !== 'true') fail('the dark switch is not pressed');

  // the table of every number: sort, filter, the version scope, and a row leads to its failures
  await page.click('button[data-suite=end_to_end]');
  await page.waitForFunction(() => new URLSearchParams(location.search).get('suite') === 'end_to_end', null, { timeout: 5000 })
    .catch(() => fail('the suite is not in the address\'s query'));
  const visible = () => page.evaluate(() => [...document.querySelectorAll('#data-table tbody tr')].filter((r) => !r.hidden).map((r) => r.dataset));
  const scoped = await visible();
  if (!scoped.length || scoped.some((d) => d.version !== String(scoped[0].version))) fail('the data table mixes versions in the current scope');
  await page.click('#data-table .sort[data-key="f1"]');
  const f1s = (await visible()).map((d) => (d.f1 === '' ? -1 : Number(d.f1)));
  if (f1s.some((v, i) => i && v > f1s[i - 1])) fail('sorting by F1 does not order the rows from highest');
  if (await page.getAttribute('#data-table th:has(.sort[data-key="f1"])', 'aria-sort') !== 'descending') fail('the sorted column does not say so');
  await page.selectOption('#versions', 'all');
  await page.waitForFunction(() => new URLSearchParams(location.search).get('versions') === 'all', null, { timeout: 5000 })
    .catch(() => fail('the version scope is not in the address'));
  const all = await visible();
  if (all.length <= scoped.length) fail(`every version shows ${all.length} rows, the current one ${scoped.length}`);
  await page.fill('#d-q', 'bm25');
  const bm = await visible();
  if (!bm.length || bm.some((d) => !/bm25/.test(d.adapter))) fail('the filter does not keep only matching rows');
  if (!/^\d+ of \d+/.test(await page.textContent('#d-count'))) fail('the data table does not count what it shows');
  // the CSV holds exactly the rows shown, with raw values
  const [download] = await Promise.all([page.waitForEvent('download', { timeout: 5000 }), page.click('#d-csv')])
    .catch(() => fail('the CSV button downloads nothing'));
  const csv = fs.readFileSync(await download.path(), 'utf8').trim().split('\n');
  if (!csv[0].startsWith('suite,adapter,version,runs')) fail(`the CSV header reads ${csv[0]}`);
  if (csv.length - 1 !== bm.length) fail(`the CSV holds ${csv.length - 1} rows, the table shows ${bm.length}`);
  await page.fill('#d-q', '');
  const row = page.locator('#data-table tbody tr[data-suite="end_to_end"]:not([hidden])').first();
  const rowAdapter = await row.getAttribute('data-adapter');
  await row.click();
  await page.waitForFunction((a) => document.getElementById('f-adapter').value === a, rowAdapter, { timeout: 5000 })
    .catch(() => fail('a data row does not list its failed reads'));
  // and from the keyboard, through the button that names it
  const other = page.locator('#data-table tbody tr[data-suite="end_to_end"]:not([hidden])').nth(1);
  const otherAdapter = await other.getAttribute('data-adapter');
  await other.locator('button').focus();
  await page.keyboard.press('Enter');
  await page.waitForFunction((a) => document.getElementById('f-adapter').value === a, otherAdapter, { timeout: 5000 })
    .catch(() => fail('Enter on a data row does not list its failed reads'));
  // a row of an older version lists that version's failed reads, never another version's of the same name
  await page.selectOption('#versions', 'all');
  const twins = await page.evaluate(() => {
    const rows = [...document.querySelectorAll('#data-table tbody tr[data-suite="end_to_end"]')].map((r) => r.dataset.adapter);
    return rows.filter((a) => / \(v\d+\)$/.test(a) && rows.some((b) => b !== a && b.replace(/ \(v\d+\)$/, '') === a.replace(/ \(v\d+\)$/, '')));
  });
  if (!twins.length) fail('no adapter has results under two versions, so the version a row opens is not tested');
  for (const a of twins) {
    await page.locator(`#data-table tbody tr[data-suite="end_to_end"][data-adapter="${a}"] button`).first().click();
    await page.waitForFunction((x) => document.getElementById('f-adapter').value === x, a, { timeout: 5000 })
      .catch(async () => fail(`the row of ${a} lists the failed reads of ${await page.inputValue('#f-adapter')}`));
  }
  await page.selectOption('#versions', 'current');

  // the paired comparisons: fifteen until asked, then all, and filtered by a search
  const pshown = () => page.locator('#paired-table tbody tr:not([hidden])').count();
  const pfirst = await pshown();
  if (pfirst > 15 || pfirst === 0) fail(`the paired table opens on ${pfirst} rows`);
  if (await page.isVisible('#p-more')) {
    await page.click('#p-more');
    if (await pshown() <= pfirst) fail('show all does not show more comparisons');
    await page.click('#p-more');
  }
  await page.fill('#p-q', 'zzzz-no-such-adapter');
  if (await pshown() !== 0) fail('the comparison search does not filter');
  await page.fill('#p-q', '');
  await page.selectOption('#versions', 'current');
  await page.waitForTimeout(400);

  // a chart mark leads somewhere: a bar to its failed reads
  await page.evaluate(() => {
    const c = window.echarts.getInstanceByDom(document.getElementById('chart-tradeoff'));
    const s = c.getOption().series.find((x) => (x.data || []).some((d) => d && d.name));
    const d = s.data.find((x) => x && x.name);
    c.trigger('click', { componentType: 'series', seriesName: s.name, name: d.name, data: d, value: d.value });
    window.__clicked = d.name;
    return d.name;
  }).then((n) => { if (!n) fail('the cost chart names no point'); });
  await page.waitForFunction(() => document.getElementById('f-adapter').value === window.__clicked, null, { timeout: 5000 })
    .catch(() => fail('a cost chart point does not list its failed reads'));

  // the view is a link: the address restores the suite, the metric and the scope after a reload
  await page.selectOption('#metric', 'strict_accuracy');
  await page.waitForFunction(() => new URLSearchParams(location.search).get('metric') === 'strict_accuracy', null, { timeout: 5000 });
  // inside a Claude artifact the CSV goes through the viewer's downloads capability
  await page.addInitScript(() => { window.claude = { use: async (n) => (n === 'downloads' ? { save: async (r) => { window.__saved = r; return { status: 'saved' }; } } : null) }; });
  await page.reload();
  await page.waitForFunction(() => window.Alpine && window.Alpine.store('bench'), null, { timeout: 60000 });
  if (await page.inputValue('#metric') !== 'strict_accuracy') fail('a reload does not restore the metric from the address');
  await page.waitForTimeout(200);
  await page.click('#d-csv');
  await page.waitForFunction(() => window.__saved, null, { timeout: 5000 }).catch(() => fail('the CSV does not use the artifact\'s downloads'));
  const saved = await page.evaluate(() => window.__saved);
  if (saved.filename !== 'memory-benchmark.csv' || !saved.data.startsWith('suite,adapter')) fail('the artifact save carries the wrong file');
  if (await page.evaluate(() => document.documentElement.classList.contains(document.documentElement.dataset.themeClass)) !== true) fail('the theme is not remembered');
  await page.click('[data-theme-set="system"]');

  // the Czech page, reached by the page's own language switch wherever the pair is served
  // (cs/ beside a file, /cs/... on the site): its own words, a decimal comma, and a switch that
  // leads back to this page
  const start = page.url().split(/[?#]/)[0];
  const csHref = await page.evaluate(() => document.querySelector('a.lang-switch[hreflang="cs"]')?.href ?? null);
  if (!csHref) fail('the page has no switch to Czech');
  await page.goto(csHref);
  await page.waitForFunction(() => window.echarts && window.Alpine && document.querySelector('#f-rows tr'), null, { timeout: 60000 })
    .catch(() => fail(`the Czech page ${csHref} does not load`));
  if (await page.getAttribute('html', 'lang') !== 'cs') fail('the Czech page is not marked cs');
  if (!/,\d/.test(await page.textContent('#data-table tbody'))) fail('the Czech page does not use a decimal comma');
  const back = await page.evaluate(() => document.querySelector('a.lang-switch[hreflang="en"]')?.href ?? null);
  if (!back || back.split(/[?#]/)[0].replace(/index\.html$/, '') !== start.replace(/index\.html$/, '')) fail(`the Czech page links English as ${back}, not ${start}`);
  await page.goto(address());
  await page.waitForFunction(() => window.echarts && window.Alpine && document.querySelector('#f-rows tr'), null, { timeout: 60000 });
  await page.click('button[data-suite=splitwise]');
  await page.click('button[data-suite=end_to_end]');
  await page.waitForTimeout(300);

  // the method's flowchart is drawn, every node is a link, and a node leads to its section
  await page.waitForSelector('#method-diagram[data-drawn]', { timeout: 30000 }).catch(() => fail('the method diagram is not drawn'));
  const diagram = await page.evaluate(() => ({ drawn: document.getElementById('method-diagram').dataset.drawn,
    nodes: document.querySelectorAll('#method-diagram g.node').length,
    links: document.querySelectorAll('#method-diagram a > g.node').length }));
  if (diagram.drawn !== 'true' || diagram.nodes < 6 || diagram.links !== diagram.nodes) fail(`the method diagram: ${JSON.stringify(diagram)}`);
  await page.evaluate(() => [...document.querySelectorAll('#method-diagram a > g.node')].find((g) => /flowchart-P-/.test(g.id)).parentNode.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true })));
  await page.waitForFunction(() => Math.abs(document.getElementById('sec-differences').getBoundingClientRect().top) < 200, null, { timeout: 8000 })
    .catch(() => fail('the bootstrap node does not lead to the differences'));
  // the method document is rendered Markdown: no raw syntax, highlighted code
  const doc = await page.evaluate(() => ({ parts: document.querySelectorAll('details.doc-part').length,
    raw: [...document.querySelectorAll('details.doc-part')].some((d) => /(^|\s)(#{2,} |```|\*\*\w)/.test(d.textContent)),
    hl: document.querySelectorAll('pre.code .hl-cmd, pre.code .hl-flag').length }));
  if (doc.parts < 5 || doc.raw || doc.hl < 3) fail(`the method document: ${JSON.stringify(doc)}`);
  // a matrix cell leads to its row of the paired table
  const matrix = await page.evaluate(() => { const c = window.echarts.getInstanceByDom(document.getElementById('chart-matrix')); return c ? c.getOption().series[0].data.length : 0; });
  if (matrix < 1) fail('the matrix draws no pair');
  await page.evaluate(() => { const c = window.echarts.getInstanceByDom(document.getElementById('chart-matrix'));
    const d = c.getOption().series[0].data[0]; c.trigger('click', { componentType: 'series', seriesType: 'heatmap', data: d, value: d.value, dataIndex: 0 }); });
  await page.waitForTimeout(700);
  const picked = await page.evaluate(() => { const r = document.querySelector('#paired-table tr[data-picked]');
    const d = window.echarts.getInstanceByDom(document.getElementById('chart-matrix')).getOption().series[0].data[0];
    return r && !r.hidden && r.dataset.picked === d.pair.join(' \u2212 ') && r.getBoundingClientRect().top < innerHeight; });
  if (!picked) fail('a matrix cell does not lead to its row of the paired table');
  // the depth of the explanations: plain hides the technical part, scientific shows the formal
  // one and opens the explainers; the choice is in the address and survives a reload
  const levels = () => page.evaluate(() => {
    const vis = (sel) => [...document.querySelectorAll(sel)].filter((e) => e.offsetParent !== null || e.closest('details:not([open])')).filter((e) => getComputedStyle(e).display !== 'none').length;
    return { technical: vis('details.explain [data-level=technical]'), scientific: vis('details.explain [data-level=scientific]'),
      open: document.querySelectorAll('details.explain[open]').length, depth: document.documentElement.dataset.depth,
      q: new URLSearchParams(location.search).get('depth') };
  });
  await page.click('[data-depth-set=plain]');
  let lv = await levels();
  if (lv.depth !== 'plain' || lv.technical !== 0 || lv.scientific !== 0 || lv.q !== 'plain') fail(`plain depth: ${JSON.stringify(lv)}`);
  await page.click('[data-depth-set=scientific]');
  lv = await levels();
  if (lv.scientific < 10 || lv.technical < 10 || lv.open < 10 || lv.q !== 'scientific') fail(`scientific depth: ${JSON.stringify(lv)}`);
  await page.reload();
  await page.waitForFunction(() => window.echarts && window.Alpine && document.querySelector('#f-rows tr'), null, { timeout: 60000 });
  if ((await levels()).depth !== 'scientific') fail('the depth does not survive a reload');
  await page.click('[data-depth-set=technical]');

  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForTimeout(400);
  const width = await page.evaluate(() => document.documentElement.scrollWidth);
  if (width > 390) fail(`the page is ${width} px wide at 390 px`);
  if (errors.length) fail(`the page raised: ${errors.join(' | ')}`);
  // the question forms, on a copy of the report whose current-version rows carry the breakdown
  const report = JSON.parse(fs.readFileSync(new URL('../../../.ai/repo/benchmarks/memory/report.json', import.meta.url), 'utf8'));
  const breakdown = { lookup: { reads: 10, accuracy_all_reads: 0.9, micro: { f1: 0.9 } },
    count: { reads: 10, accuracy_all_reads: 0.4, micro: { f1: 0.5 } } };
  report.results.forEach((r) => { if (r.methodology_version === report.methodology_version) r.by_form = breakdown; });
  if (!report.results.some((r) => r.methodology_version === report.methodology_version)) {
    const r = report.results.find((x) => x.suite === 'end_to_end');
    r.methodology_version = report.methodology_version;
    r.by_form = breakdown;
  }
  // the structured store beside recall of the same build, on end-to-end only: one budget paired
  // with an interval (recall named first), one paired without an interval, one not paired
  // the recorded structured runs are set aside, so that the fixture alone decides what is drawn
  const recorded = (l) => /^majordomus-structured-/.test(String(l));
  report.results = report.results.filter((r) => !recorded(r.adapter.name));
  report.paired.comparisons = report.paired.comparisons.filter((c) => !recorded(c.a) && !recorded(c.b));
  const recalls = report.results.filter((r) => r.suite === 'end_to_end' && r.methodology_version === report.methodology_version
    && /^majordomus-recall-\d+$/.test(r.adapter.name) && r.build);
  const built = recalls.map((r) => {
    const name = r.adapter.name.replace('recall', 'structured');
    return { ...structuredClone(r), adapter: { ...r.adapter, name, kind: 'majordomus-assisted' }, label: `${name}@${r.build}`,
      by_form: { lookup: { reads: 10, accuracy_all_reads: 0.8, micro: { f1: 0.8 } }, count: { reads: 10, accuracy_all_reads: 0.7, micro: { f1: 0.7 } } } };
  }).sort((a, b) => a.budget.tokens - b.budget.tokens);
  if (built.length < 3) fail(`the report holds ${built.length} recall budgets of the current version, not three`);
  report.results.push(...built);
  const labelOf = (r) => r.label || r.adapter.name;
  const recallOf = (r) => recalls.find((x) => x.budget.tokens === r.budget.tokens);
  report.paired.comparisons.push(
    { suite: 'end_to_end', methodology_version: report.methodology_version, a: labelOf(recallOf(built[0])), b: labelOf(built[0]), scenarios: 3, reads: 30,
      f1: { difference: 0.05, ci: [0.01, 0.09], excludes_zero: true }, accuracy: { difference: 0.05, ci: [0.01, 0.09], excludes_zero: true } },
    { suite: 'end_to_end', methodology_version: report.methodology_version, a: labelOf(built[1]), b: labelOf(recallOf(built[1])), scenarios: 3, reads: 30,
      f1: { difference: 0.02, ci: null, excludes_zero: false }, accuracy: { difference: 0.02, ci: null, excludes_zero: false } });
  const fixture = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'page-e2e-')), 'forms.html');
  fs.writeFileSync(fixture, renderPage(report));
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto(`file://${fixture}`);
  await page.waitForFunction(() => window.echarts && window.Alpine && window.echarts.getInstanceByDom(document.getElementById('chart-forms')),
    null, { timeout: 60000 });
  await page.waitForTimeout(400);
  const forms = await page.evaluate(() => window.echarts.getInstanceByDom(document.getElementById('chart-forms'))
    .getOption().series.map((x) => x.name).join(','));
  if (forms !== 'lookup,count') fail(`the question-form chart draws ${forms || 'nothing'}`);
  if (await page.textContent('#forms-note') !== '') fail('the question-form chart says not measured over a breakdown');
  const structured = () => page.evaluate(() => {
    const o = window.echarts.getInstanceByDom(document.getElementById('chart-structured')).getOption();
    return { series: (o.series || []).map((x) => x.name), cats: o.yAxis && o.yAxis[0] ? o.yAxis[0].data : [], note: document.getElementById('structured-note').textContent };
  });
  const s1 = await structured();
  if (s1.series.length !== 2 || !/^majordomus-structured-\d+@/.test(s1.series[0]) || !/^majordomus-recall-\d+@/.test(s1.series[1])) fail(`the structured chart draws ${s1.series.join(', ') || 'nothing'}`);
  if (s1.cats.join(',') !== 'lookup,count,every read') fail(`the structured chart's forms are ${s1.cats.join(',')}`);
  if (!/^\d+ tokens, build \S+\. lookup: .* against .*; count: .*\. Paired, structured minus recall: −5\.00.pp \[−9\.00.pp, −1\.00.pp\]: the structured store measurably lower\.$/.test(s1.note)) fail(`the structured note reads: ${s1.note}`);
  const budgetsOffered = await page.locator('#sbudget option').count();
  if (budgetsOffered !== built.length) fail(`the budget select offers ${budgetsOffered} budgets`);
  await page.selectOption('#sbudget', String(built[1].budget.tokens));
  await page.waitForFunction(() => /no interval could be drawn/.test(document.getElementById('structured-note').textContent), null, { timeout: 5000 })
    .catch(() => fail('the budget select does not redraw the structured chart'));
  if (!/\+2\.00.pp, no interval/.test(await page.textContent('#structured-note'))) fail('the unordered pair is not turned to structured minus recall');
  await page.selectOption('#sbudget', String(built[2].budget.tokens));
  await page.waitForFunction(() => /No paired comparison of the two was recorded\.$/.test(document.getElementById('structured-note').textContent), null, { timeout: 5000 })
    .catch(() => fail('an unpaired budget is not said so'));
  await page.click('button[data-suite=splitwise]');
  await page.waitForFunction(() => /^Not measured: no structured-store result/.test(document.getElementById('structured-note').textContent), null, { timeout: 5000 })
    .catch(() => fail('a suite without the structured store does not say so'));
  fs.rmSync(path.dirname(fixture), { recursive: true, force: true });
  if (errors.length) fail(`the page raised: ${errors.join(' | ')}`);
  process.stdout.write(`page.e2e: ok (${before} failure rows, ${classes - 1} classes, ${story} paragraphs, ${every} comparisons, forms ${forms}, structured ${built.length} budgets)\n`);
} finally {
  await browser.close();
}
