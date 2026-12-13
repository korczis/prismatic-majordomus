/* A static server for the built page, so the checks need nothing else running.
   PAPER_URL, when set, points the checks at an already served page instead. */
import { createServer } from 'node:http';
import { readFileSync, existsSync } from 'node:fs';
import { ROOT } from './load.mjs';
export const OUT = process.env.PAPER_OUT || ROOT + 'tmp/papers/mj-tr-0257/';
export async function served() {
  if (process.env.PAPER_URL) return { url: process.env.PAPER_URL, close: () => {} };
  if (!existsSync(OUT + 'index.html')) throw new Error('no build at ' + OUT + 'index.html: run npm run build');
  const srv = createServer((q, r) => { r.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }); r.end(readFileSync(OUT + 'index.html')); });
  await new Promise((ok) => srv.listen(0, '127.0.0.1', ok));
  return { url: `http://127.0.0.1:${srv.address().port}/index.html`, close: () => srv.close() };
}
/* every route the page offers, read from its own navigation */
export async function routesOf(page) {
  const all = await page.evaluate(() => [...new Set([...document.querySelectorAll('[data-nav]')].map((a) => a.dataset.nav))]);
  /* PAPER_ROUTES=a,b narrows a run to those pages (the rule's proof uses it); never in the gate */
  const only = (process.env.PAPER_ROUTES || '').split(',').filter(Boolean);
  return only.length ? all.filter((r) => only.includes(r)) : all;
}
export async function go(page, r) {
  await page.evaluate((r) => { location.hash = r; }, r);
  await page.waitForFunction((r) => document.body.dataset.ready === r && [...document.querySelectorAll('#view .flow')].every((f) => f.querySelector('.react-flow__node')), r, { timeout: r === 'map' ? 60000 : 15000 })
    .catch(() => console.log('  ' + r + ': did not finish drawing within 15 s'));
  await page.waitForTimeout(120);
}
