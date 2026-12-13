/* The geometry check of every figure, at 1280 and 390 px, from the layout ELK computed
   (window.__geom) and from the drawn frame. It enforces the house style in STYLE.md:
   no box over a box, no label over a box or a label, no edge crossing an edge or passing through
   a box, at most nine boxes and three side by side, and no figure drawn below 0.75 zoom at 1280 px.
   The map, tag graphs and neighbourhood graphs are derived, may be larger and are exempt from the
   size, crossing and zoom rules, never from overlaps. */
import { chromium } from 'playwright';
import { served, routesOf, go } from './serve.mjs';
const { url, close } = await served();
const browser = await chromium.launch();
const bad = [];
const hit = (a, b, m = 1) => a.x < b.x + b.w - m && b.x < a.x + a.w - m && a.y < b.y + b.h - m && b.y < a.y + a.h - m;
const segs = (pts) => pts.slice(1).map((p, i) => [pts[i], p]);
function cross(s, t) { /* a proper crossing of two orthogonal segments, away from their ends */
  const H = (q) => Math.abs(q[0].y - q[1].y) < 0.5, V = (q) => Math.abs(q[0].x - q[1].x) < 0.5;
  const [h, v] = H(s) && V(t) ? [s, t] : H(t) && V(s) ? [t, s] : [null, null];
  if (!h) return false;
  const [x1, x2] = [Math.min(h[0].x, h[1].x), Math.max(h[0].x, h[1].x)], [y1, y2] = [Math.min(v[0].y, v[1].y), Math.max(v[0].y, v[1].y)];
  return v[0].x > x1 + 2 && v[0].x < x2 - 2 && h[0].y > y1 + 2 && h[0].y < y2 - 2;
}
function through(sg, n) { /* a segment passing through a box's interior */
  const r = { x: n.x + 3, y: n.y + 3, w: n.w - 6, h: n.h - 6 };
  const [a, b] = sg; const bx = { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x) || 0.5, h: Math.abs(a.y - b.y) || 0.5 };
  return hit(bx, r, 0);
}
for (const [w, hgt] of [[1280, 900], [390, 844]]) {
  const page = await browser.newPage({ viewport: { width: w, height: hgt } });
  page.on('pageerror', (e) => bad.push(`${w}: pageerror ${e.message}`));
  await page.goto(url + '#home', { waitUntil: 'networkidle' });
  const routes = await routesOf(page);
  let figs = 0;
  for (const r of routes) {
    await go(page, r);
    await page.waitForTimeout(150);
    const G = await page.evaluate(() => (window.__geom || []).map((g) => {
      const el = document.getElementById(g.id); const fr = el ? el.getBoundingClientRect() : null;
      const box = (b) => ({ x: b.left, y: b.top, w: b.width, h: b.height });
      const ns = el ? [...el.querySelectorAll('.react-flow__node')].map((n) => box(n.getBoundingClientRect())) : [];
      const ls = el ? [...el.querySelectorAll('.react-flow__edge-textwrapper')].map((n) => box(n.getBoundingClientRect())) : [];
      const cut = el ? [...el.querySelectorAll('.sci-t, .sci-s')].filter((t) => t.scrollWidth > t.clientWidth + 1 || t.scrollHeight > t.clientHeight + 1).map((t) => t.textContent) : [];
      return Object.assign({}, g, { frame: fr && box(fr), drawn: ns, labels: ls, cut });
    }));
    for (const g of G) {
      figs++;
      const at = `${w} ${r} ${g.id}`;
      const ex = !!g.exempt;
      g.nodes.forEach((a, i) => g.nodes.forEach((b, j) => { if (i < j && hit(a, b)) bad.push(`${at}: box ${a.id} overlaps ${b.id}`); }));
      const labs = g.edges.map((e) => e.lab).filter(Boolean);
      labs.forEach((l) => g.nodes.forEach((n) => { if (hit(l, n)) bad.push(`${at}: a label overlaps box ${n.id}`); }));
      labs.forEach((a, i) => labs.forEach((b, j) => { if (i < j && hit(a, b)) bad.push(`${at}: two labels overlap`); }));
      if (!ex) {
        if (g.nodes.length > 9) bad.push(`${at}: ${g.nodes.length} boxes, the house style allows nine`);
        const rows = {}; g.nodes.forEach((n) => { const k = Math.round(n.y / 10); rows[k] = (rows[k] || 0) + 1; });
        const widest = Math.max(...Object.values(rows));
        if (widest > 3) bad.push(`${at}: ${widest} boxes side by side, the house style allows three`);
        const ss = g.edges.map((e) => segs(e.pts || []));
        for (let i = 0; i < ss.length; i++) for (let j = i + 1; j < ss.length; j++) {
          if (ss[i].some((a) => ss[j].some((b) => cross(a, b)))) bad.push(`${at}: edge ${g.edges[i].s}-${g.edges[i].t} crosses ${g.edges[j].s}-${g.edges[j].t}`);
        }
        g.edges.forEach((e, i) => g.nodes.forEach((n) => { if (n.id !== e.s && n.id !== e.t && ss[i].some((sg) => through(sg, n))) bad.push(`${at}: edge ${e.s}-${e.t} passes through box ${n.id}`); }));
        if (w === 1280 && g.z < 0.75) bad.push(`${at}: drawn at ${g.z.toFixed(2)} zoom, below 0.75`);
        const out = (n) => n.x < g.frame.x - 1 || n.x + n.w > g.frame.x + g.frame.w + 1;
        if (g.frame && g.drawn.some(out)) bad.push(`${at}: a box is clipped by the frame`);
        if (g.frame && g.labels.some(out)) bad.push(`${at}: an edge label is clipped by the frame`);
        if (g.cut.length) bad.push(`${at}: text cut off in a box: ${g.cut.slice(0, 3).join(' | ')}`);
      }
      if (g.frame && g.drawn.some((n) => n.y < g.frame.y - 1 || n.y + n.h > g.frame.y + g.frame.h + 1)) bad.push(`${at}: a box is cut off at the top or bottom`);
    }
  }
  console.log(`${w}: ${routes.length} pages, ${figs} figures`);
  await page.close();
}
await browser.close(); close();
const uniq = [...new Set(bad)];
console.log(uniq.length ? 'FAIL geometry\n' + uniq.slice(0, 80).join('\n') + (uniq.length > 80 ? `\n... ${uniq.length - 80} more` : '') : 'PASS geometry');
process.exit(uniq.length ? 1 : 0);
