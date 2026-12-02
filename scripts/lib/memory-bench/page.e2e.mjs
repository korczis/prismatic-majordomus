// The benchmark page in a real browser: every chart renders at a real width, every control does
// what it says (suite, metric, breakdown, maximize and Escape, the failure filters and drawer,
// the dark theme), nothing widens a 390 px screen, and the page raises no error.
//
//   node scripts/lib/memory-bench/page.e2e.mjs PAGE.html
//
// Prints NO-BROWSER and exits 0 when no browser starts (the caller decides what that means);
// exits 1 naming the first expectation that failed.
import path from 'node:path';
import { launch } from '../browser.mjs';

const file = path.resolve(process.argv[2] ?? '');
const fail = (why) => { process.stderr.write(`page.e2e: ${why}\n`); process.exit(1); };

const browser = await launch();
if (!browser) { process.stdout.write('NO-BROWSER\n'); process.exit(0); }
const errors = [];
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.goto(`file://${file}`);
  await page.waitForFunction(() => window.echarts && document.querySelector('#f-rows tr'),
    null, { timeout: 60000 });
  const charts = () => page.evaluate(() => [...document.querySelectorAll('.chart')].map((el) => {
    const c = window.echarts.getInstanceByDom(el);
    return { id: el.id, ok: Boolean(c) && el.clientWidth > 0 && c.getOption().series.length > 0 };
  }));
  const bad = (await charts()).filter((c) => !c.ok).map((c) => c.id);
  if (bad.length) fail(`chart(s) without an instance, a width or a series: ${bad.join(', ')}`);

  const before = await page.locator('#f-rows tr').count();
  await page.click('button[data-suite=splitwise]');
  if (await page.evaluate(() => location.hash) !== '#splitwise') fail('the suite is not in the address');
  if (await page.inputValue('#metric') !== 'accuracy') fail('Splitwise does not open on accuracy');
  await page.selectOption('#metric', 'hallucination_rate');
  if (!/measured here only/.test(await page.textContent('#score-note'))) {
    fail('a metric xmemory did not publish still draws published bars');
  }
  await page.selectOption('#slice', 'by_domain');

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
  await page.click('#drawer-close');

  await page.evaluate(() => { document.documentElement.dataset.theme = 'dark'; });
  await page.click('button[data-suite=end_to_end]');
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
  process.stdout.write(`page.e2e: ok (${before} failure rows, ${classes - 1} classes)\n`);
} finally {
  await browser.close();
}
