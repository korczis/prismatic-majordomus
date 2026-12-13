import { chromium } from 'playwright';
const URL = (process.env.PAPER_URL || 'http://127.0.0.1:18977/index.html') + '';
const browser = await chromium.launch();
const fail = [];
for (const [w, hgt] of [[1280, 900], [390, 844]]) {
  const page = await browser.newPage({ viewport: { width: w, height: hgt } });
  const errs = [];
  page.on('pageerror', (e) => errs.push('pageerror ' + e.message));
  page.on('console', (m) => { if (m.type() === 'error') errs.push('console ' + m.text()); });
  await page.goto(URL + '#home', { waitUntil: 'networkidle' });
  const routes = await page.evaluate(() => [...document.querySelectorAll('[data-nav]')].map((a) => a.dataset.nav));
  for (const r of routes) {
    await page.evaluate((r) => { location.hash = r; }, r);
    await page.waitForFunction((r) => document.title && (!document.querySelector('.flow') || document.querySelectorAll('.react-flow__node').length > 0), r, { timeout: 8000 }).catch(() => fail.push(`${w} ${r}: flow did not mount`));
    const s = await page.evaluate(() => ({
      h1: document.querySelector('#view .h1')?.textContent || '',
      flows: document.querySelectorAll('.flow').length, nodes: document.querySelectorAll('.react-flow__node').length,
      hscroll: document.documentElement.scrollWidth > innerWidth + 1,
      current: document.querySelector('[aria-current=page]')?.dataset.nav,
      nat: !!document.querySelector('#natCanvas canvas') || !document.querySelector('#natCanvas'),
      lat: !!document.querySelector('#latChart canvas') || !document.querySelector('#latChart'),
      broken: [...document.querySelectorAll('#view a[href^="#"]')].map((a) => a.getAttribute('href').slice(1)).filter((h) => h && !document.querySelector(`[data-nav="${h}"]`))
    }));
    await page.waitForTimeout(150);
    const s2 = await page.evaluate(() => ({ nat: !!document.querySelector('#natCanvas canvas') || !document.querySelector('#natCanvas'), lat: !!document.querySelector('#latChart canvas') || !document.querySelector('#latChart') }));
    if (!s.h1) fail.push(`${w} ${r}: no h1`);
    if (s.hscroll) fail.push(`${w} ${r}: horizontal scroll`);
    if (s.current !== r) fail.push(`${w} ${r}: nav current is ${s.current}`);
    if (!s2.nat || !s2.lat) fail.push(`${w} ${r}: model did not mount nat=${s2.nat} lat=${s2.lat}`);
    if (s.broken.length) fail.push(`${w} ${r}: broken links ${s.broken.join(',')}`);
  }
  for (const r of ['home', 'ch-traversal', 'ch-evaluation', 't-edge', 'map']) {
    await page.evaluate((r) => { location.hash = r; }, r); await page.waitForTimeout(1200);
    await page.screenshot({ path: `${process.argv[2]}/shot-${w}-${r}.png`, fullPage: false });
  }
  await page.evaluate(() => { location.hash = 'ch-problem'; }); await page.waitForTimeout(300);
  await page.click('#langCs'); await page.waitForTimeout(500);
  const cs = await page.evaluate(() => document.querySelector('#view .h1').textContent);
  if (!/Problém/.test(cs)) fail.push(`${w}: Czech switch shows ${cs}`);
  await page.click('#langEn');
  console.log(w, 'routes', routes.length, 'errors', errs.length, errs.slice(0, 5).join(' | '));
  await page.close();
}
await browser.close();
console.log(fail.length ? 'FAIL\n' + fail.join('\n') : 'PASS');
process.exit(fail.length ? 1 : 0);
