// browser-coverage.mjs: V8 coverage of every page a check opens through scripts/lib/browser.mjs,
// written where MJ_JS_COVERAGE_DIR says (I4888). scripts/js-coverage reads it back.
//
// A page is instrumented before it navigates, so its scripts are counted from their first byte;
// Chrome keeps a script's counts across the page's own navigations (resetOnNavigation: false),
// and a page's reading is taken when the page, its context or the browser is closed. Only the
// scripts the executable serves from share/ are kept (js-coverage.mjs's MOUNTS), each with the
// source the page ran, so a reading is checked against the tree before it is painted. A check
// that never closes its browser leaves no reading, which the gate reads as a script nobody ran.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileOf } from './js-coverage.mjs';

let written = 0;

/** Instrument every page a browser opens from now on; returns the browser. */
export function instrument(browser, dir) {
  mkdirSync(dir, { recursive: true });
  const pages = new Set();
  const keep = (entries) => {
    const result = entries.filter((e) => fileOf(e.url || ''))
      .map(({ url, source, functions }) => ({ url, source, functions }));
    if (!result.length) return;
    written += 1;
    const name = `browser-${process.pid}-${Date.now()}-${written}.json`;
    writeFileSync(join(dir, name), JSON.stringify({ result }));
  };
  const collect = async (page) => {
    if (!pages.delete(page)) return;
    // a page whose browser has already gone has nothing left to give
    try { keep(await page.coverage.stopJSCoverage()); } catch { /* gone with its browser */ }
  };
  const newContext = browser.newContext.bind(browser);
  browser.newContext = async (...args) => {
    const context = await newContext(...args);
    const newPage = context.newPage.bind(context);
    context.newPage = async (...a) => {
      const page = await newPage(...a);
      await page.coverage.startJSCoverage({ resetOnNavigation: false });
      pages.add(page);
      const close = page.close.bind(page);
      page.close = async (...c) => { await collect(page); return close(...c); };
      return page;
    };
    const close = context.close.bind(context);
    context.close = async (...c) => {
      for (const page of context.pages()) await collect(page);
      return close(...c);
    };
    return context;
  };
  const close = browser.close.bind(browser);
  browser.close = async (...c) => {
    for (const page of [...pages]) await collect(page);
    return close(...c);
  };
  return browser;
}
