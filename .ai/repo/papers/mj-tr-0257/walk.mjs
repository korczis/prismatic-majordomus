/* The page walk: every page at 1280 and 390 px, in English and Czech. Fails on a console error,
   a figure or model that did not mount, horizontal scroll, a wrong current-page mark, a link to a
   page or anchor that does not exist, a figure without caption or text description, a wrong lang
   attribute, or a language switch that loses the page. SHOTS=<dir> also writes screenshots. */
import { chromium } from 'playwright';
import { served, routesOf, go } from './serve.mjs';
const { url, close } = await served();
const browser = await chromium.launch();
const fail = [];
const SHOTS = process.env.SHOTS;
const SHOT_PAGES = (process.env.SHOT_PAGES || 'home,ch-home-lab,ch-traversal,t-nat,t-dns-rotation,ch-evaluation').split(',');
for (const [w, hgt] of [[1280, 900], [390, 844]]) {
  for (const lang of ['en', 'cs']) {
    const page = await browser.newPage({ viewport: { width: w, height: hgt } });
    const errs = [];
    page.on('pageerror', (e) => errs.push('pageerror ' + e.message));
    page.on('console', (m) => { if (m.type() === 'error') errs.push('console ' + m.text()); });
    await page.addInitScript((l) => { try { localStorage.setItem('mjtr-lang', l); } catch (e) { /* none */ } }, lang);
    await page.goto(url + '#home', { waitUntil: 'networkidle' });
    const routes = await routesOf(page);
    for (const r of routes) {
      await go(page, r);
      const s = await page.evaluate((r) => {
        const v = document.querySelector('#view');
        const ids = new Set([...document.querySelectorAll('[id]')].map((x) => x.id));
        const navs = new Set([...document.querySelectorAll('[data-nav]')].map((a) => a.dataset.nav));
        const broken = [...v.querySelectorAll('a[href^="#"]')].map((a) => a.getAttribute('href').slice(1)).filter((h) => {
          if (!h) return true; const [p, x] = h.split('--');
          if (!navs.has(p)) return true; return x && p === r && !ids.has(h);
        });
        return {
          h1: (v.querySelector('h1') || {}).textContent || '', lang: document.documentElement.lang,
          hscroll: document.documentElement.scrollWidth > innerWidth + 1,
          current: (document.querySelector('[aria-current=page][data-nav]') || {}).dataset?.nav,
          unmounted: [...v.querySelectorAll('.flow')].filter((f) => !f.querySelector('.react-flow__node')).length + [...v.querySelectorAll('.canvas, .echart')].filter((m) => !m.querySelector('canvas')).length,
          figs: [...v.querySelectorAll('figure.fig')].filter((f) => !f.querySelector('figcaption') || (!f.querySelector('.fig-alt') && !f.querySelector('[role=img][aria-label]'))).map((f) => f.id),
          broken: [...new Set(broken)]
        };
      }, r);
      const at = `${w} ${lang} ${r}`;
      if (!s.h1.trim()) fail.push(`${at}: no h1`);
      if (s.lang !== lang) fail.push(`${at}: html lang is ${s.lang}`);
      if (s.hscroll) fail.push(`${at}: horizontal scroll`);
      if (s.current !== r) fail.push(`${at}: navigation marks ${s.current}`);
      if (s.unmounted) fail.push(`${at}: ${s.unmounted} figure(s) did not mount`);
      if (s.figs.length) fail.push(`${at}: figure without caption or description ${s.figs.join(',')}`);
      if (s.broken.length) fail.push(`${at}: broken links ${s.broken.join(',')}`);
      if (SHOTS && lang === 'en' && SHOT_PAGES.includes(r)) { await page.waitForTimeout(600); await page.screenshot({ path: `${SHOTS}/${r}-${w}.png`, fullPage: false }); await page.screenshot({ path: `${SHOTS}/${r}-${w}-full.png`, fullPage: true }); }
      if (SHOTS && lang === 'cs' && r === 'ch-home-lab') { await page.waitForTimeout(600); await page.screenshot({ path: `${SHOTS}/${r}-${w}-cs.png`, fullPage: false }); }
    }
    /* the language switch keeps the page */
    await go(page, 'ch-problem');
    const before = await page.evaluate(() => document.querySelector('#view h1').textContent);
    await page.click(lang === 'en' ? '#langCs' : '#langEn'); await page.waitForTimeout(400);
    const after = await page.evaluate(() => ({ h: location.hash, t: document.querySelector('#view h1').textContent, l: document.documentElement.lang }));
    if (after.h !== '#ch-problem' || after.t === before || after.l === lang) fail.push(`${w} ${lang}: language switch lost the page or did not translate (${JSON.stringify(after)})`);
    console.log(`${w} ${lang}: ${routes.length} pages, ${errs.length} errors${errs.length ? ': ' + errs.slice(0, 4).join(' | ') : ''}`);
    errs.forEach((e) => fail.push(`${w} ${lang}: ${e}`));
    await page.close();
  }
}
await browser.close(); close();
const uniq = [...new Set(fail)];
console.log(uniq.length ? 'FAIL walk\n' + uniq.slice(0, 80).join('\n') + (uniq.length > 80 ? `\n... ${uniq.length - 80} more` : '') : 'PASS walk');
process.exit(uniq.length ? 1 : 0);
