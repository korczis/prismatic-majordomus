// Every term page in a real browser, in every language: it raises no error, draws every chart
// it carries at a real width, its model answers its sliders, its links lead to pages that exist
// (the benchmark page, its sections, other terms, the same term in the other language), nothing
// widens a 390 px screen, and the benchmark page links its prose to the term pages.
//
//   node scripts/lib/memory-bench/terms.e2e.mjs DIR|URL
//
// DIR is where `memory-bench page --out DIR/index.html` wrote; URL is where a site serves the
// same set (https://majordomus.dev/benchmarks/memory/). Prints NO-BROWSER and exits 0
// when no browser starts; exits 1 naming the first expectation that failed.
import fs from 'node:fs';
import path from 'node:path';
import { launch } from '../browser.mjs';
import { TERMS } from './explain.mjs';
import { termSlug, TERM_DIR } from './terms.mjs';
import { LANGS } from './i18n.mjs';

const arg = process.argv[2] ?? '';
const remote = /^https?:\/\//.test(arg);
const dir = remote ? arg.replace(/\/?$/, '/') : path.resolve(arg);
const join = (...xs) => (remote ? new URL(xs.slice(1).join('/'), xs[0]).href : path.join(...xs));
const address = (f) => (remote ? f : `file://${f}`);
const texts = new Map();
async function read(f) {
  if (!texts.has(f)) {
    if (remote) { const r = await fetch(f); texts.set(f, r.ok ? await r.text() : null); }
    else texts.set(f, fs.existsSync(f) ? fs.readFileSync(f, 'utf8') : null);
  }
  return texts.get(f);
}
const fail = (why) => { process.stderr.write(`terms.e2e: ${why}\n`); process.exit(1); };
const browser = await launch();
if (!browser) { process.stdout.write('NO-BROWSER\n'); process.exit(0); }
// a link holds when its page exists and, with a fragment, carries that id; a link out of the
// benchmark's own pages (the site's bar) is the site's link check's to judge
const exists = async (from, href) => {
  const [p, hash] = href.split('#');
  if (p.startsWith('/') && !remote) return true;
  if (remote && !new URL(p || from, from).href.startsWith(dir)) return true;
  const target = remote ? new URL(p || from, from).href.split('#')[0] : path.resolve(path.dirname(from), p || path.basename(from));
  const text = await read(target);
  if (text == null) return false;
  return !hash || text.includes(`id="${hash}"`);
};
let pages = 0, charts = 0, links = 0;
try {
  for (const lang of LANGS) {
    // another language: beside the English pages in a file pair, under /<lang>/ on a site
    const base = lang === 'en' ? dir
      : remote ? new URL(`/${lang}${new URL(dir).pathname}`, dir).href : join(dir, `${lang}/`);
    const files = ['index.html', ...Object.keys(TERMS).map((k) => `${termSlug(k)}.html`)];
    for (const f of files) {
      const file = join(base, TERM_DIR, f);
      if ((await read(file)) == null) fail(`${lang} ${f} was not written`);
      for (const width of [1280, 390]) {
        const errors = [];
        const page = await browser.newPage({ viewport: { width, height: 900 } });
        page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
        page.on('pageerror', (e) => errors.push(String(e)));
        await page.goto(address(file));
        await page.waitForTimeout(700);
        const got = await page.evaluate(() => ({
          lang: document.documentElement.lang,
          charts: [...document.querySelectorAll('.chart')].map((el) => ({ id: el.id, w: el.clientWidth,
            ok: Boolean(window.echarts && window.echarts.getInstanceByDom(el)) })),
          wide: document.documentElement.scrollWidth - innerWidth,
          hrefs: [...document.querySelectorAll('main a[href], nav a[href]')].map((a) => a.getAttribute('href')),
          h1: document.querySelector('h1')?.textContent.trim(),
        }));
        if (errors.length) fail(`${lang} ${f} at ${width}: ${errors[0]}`);
        if (got.lang !== lang) fail(`${lang} ${f} says lang ${got.lang}`);
        if (!got.h1) fail(`${lang} ${f} has no heading`);
        if (got.wide > 1) fail(`${lang} ${f} is ${got.wide} px wider than a ${width} px screen`);
        for (const c of got.charts) if (!c.ok || c.w === 0) fail(`${lang} ${f} at ${width}: ${c.id} not drawn`);
        charts += got.charts.length;
        if (width === 1280) {
          for (const h of got.hrefs) {
            if (/^https?:/.test(h)) continue;
            if (!(await exists(file, h))) fail(`${lang} ${f} links to ${h}, which does not exist`);
            links += 1;
          }
          if (f === 'micro-f1-and-accuracy.html') {
            await page.fill('#pr-p', '0.5');
            await page.fill('#pr-r', '1');
            const f1 = await page.textContent('#pr-f1');
            if (!/66[.,]7/.test(f1)) fail(`${lang}: P 0.5 and R 1 should read F1 66.7 %, read ${f1}`);
          }
          if (f === 'paired-difference.html') {
            const n = await page.locator('#pair-pick option').count();
            if (n < 1) fail(`${lang}: the paired page offers no comparison`);
            const before = await page.textContent('#pair-read');
            if (n > 1) {
              await page.selectOption('#pair-pick', '1');
              if ((await page.textContent('#pair-read')) === before) fail(`${lang}: picking a comparison changes nothing`);
            }
          }
          if (f === 'budget.html') {
            await page.click('.suite-pick[data-suite="splitwise"]');
            const shown = await page.locator('#term-table tbody tr:not([hidden])').evaluateAll((rs) => rs.map((r) => r.dataset.suite));
            if (!shown.length || shown.some((s) => s !== 'splitwise')) fail(`${lang}: the suite switch does not filter the table`);
          }
        }
        await page.close();
      }
      pages += 1;
    }
    // the benchmark page links its prose to the term pages
    const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
    await page.goto(address(join(base, 'index.html')));
    await page.waitForTimeout(1500);
    const auto = await page.locator('a.term-auto').evaluateAll((as) => as.map((a) => a.getAttribute('href')));
    if (auto.length < 20) fail(`${lang}: the benchmark page links only ${auto.length} term mentions`);
    for (const h of new Set(auto)) if (!(await exists(join(base, 'index.html'), h))) fail(`${lang}: a term link leads to ${h}, which does not exist`);
    const glossary = await page.locator('a.term-page').count();
    if (glossary !== Object.keys(TERMS).length) fail(`${lang}: the glossary links ${glossary} term pages`);
    await page.close();
  }
} finally {
  await browser.close();
}
process.stdout.write(`terms.e2e: ok (${pages} pages, ${charts} charts drawn, ${links} links resolved)\n`);
