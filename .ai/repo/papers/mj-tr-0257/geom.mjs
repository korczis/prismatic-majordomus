import { chromium } from 'playwright';
const b = await chromium.launch(); const p = await b.newPage({ viewport: { width: 1280, height: 900 } });
const errs = []; p.on('pageerror', (e) => errs.push(e.message));
await p.goto((process.env.PAPER_URL || 'http://127.0.0.1:18977/index.html') + '#home', { waitUntil: 'networkidle' });
const routes = await p.evaluate(() => [...document.querySelectorAll('[data-nav]')].map((a) => a.dataset.nav));
const bad = [];
for (const r of routes) {
  await p.evaluate((r) => { location.hash = r; }, r);
  await p.waitForFunction(() => !document.querySelector('.flow') || [...document.querySelectorAll('.flow')].every((f) => f.querySelector('.react-flow__node')), null, { timeout: 15000 }).catch(() => bad.push(r + ': flow not mounted'));
  await p.waitForTimeout(250);
  const g = await p.evaluate(() => [...document.querySelectorAll('.flow')].map((f) => {
    const fr = f.getBoundingClientRect();
    const ns = [...f.querySelectorAll('.react-flow__node')].map((n) => n.getBoundingClientRect());
    const ls = [...f.querySelectorAll('.react-flow__edge-textwrapper')].map((n) => n.getBoundingClientRect());
    const hit = (a, b) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1;
    let nn = 0, ln = 0, ll = 0;
    ns.forEach((a, i) => ns.forEach((b, j) => { if (i < j && hit(a, b)) nn++; }));
    ls.forEach((a) => ns.forEach((b) => { if (hit(a, b)) ln++; }));
    ls.forEach((a, i) => ls.forEach((b, j) => { if (i < j && hit(a, b)) ll++; }));
    const clipped = ns.filter((n) => n.left < fr.left - 1 || n.right > fr.right + 1 || n.top < fr.top - 1 || n.bottom > fr.bottom + 1).length;
    const z = +(getComputedStyle(f.querySelector('.react-flow__viewport')).transform.match(/matrix\(([^,]+)/) || [0, 1])[1];
    return { n: ns.length, nn, ln, ll, clipped, z: Math.round(z * 100) / 100 };
  }));
  g.forEach((x, k) => { if (x.nn || x.ln || x.ll || x.clipped || (x.z < 0.7 && x.n < 40)) bad.push(`${r}#${k} ${JSON.stringify(x)}`); });
}
console.log('errors', errs.length, errs.slice(0, 3).join(' | '));
console.log(bad.length ? bad.join('\n') : 'GEOMETRY CLEAN'); await b.close();
