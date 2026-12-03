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
  await page.click('#drawer-close');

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
