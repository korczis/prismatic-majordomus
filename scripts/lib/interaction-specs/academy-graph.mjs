// The academy's layered concept graph (site/academy-graph.js, ADR 0257): once ELK has laid the
// drawing out, no edge label covers a node, zoom in and out move the zoom within its bounds, Fit
// brings every node back into view, and Expand maximises the figure to the whole viewport and
// restores it. ELK sizes the nodes but never the edge labels, so a gap between layers narrower than
// a label puts it on the boxes it joins; the label check measures that with Cytoscape's own
// bounding boxes, after the figure marks itself laid out (data-academy-graph-laid-out). The drawing is read
// through the figure's own mjAcademyGraph (the Cytoscape instance), the same way site/graph.js's
// spec reads mjGraph. The canvas itself is not a control the markup declares, so no spec claims it.
const KEYS = ['data-academy-graph-zoom', 'data-academy-graph-fit', 'data-academy-graph-expand'];

export default {
  id: 'academy-graph',
  title: 'zoom moves within bounds, Fit brings every node into view, Expand maximises the figure and Escape restores it',
  width: 1280,
  claims: (el) => KEYS.some((k) => k in el.attrs),
  async exercise({ controls, page, fail }) {
    // A figure may sit inside a closed disclosure; open every enclosing one, then tag the figures so
    // a control can be traced back to the figure it belongs to.
    const figures = await page.evaluate(() => [...document.querySelectorAll('figure[data-academy-graph]')].map((f, i) => {
      for (let d = f.closest('details'); d; d = d.parentElement && d.parentElement.closest('details')) d.open = true;
      f.setAttribute('data-mj-academy-figure', String(i)); return i;
    }));
    for (const f of figures) {
      await page.locator(`[data-mj-academy-figure="${f}"]`).scrollIntoViewIfNeeded();
      try { await page.waitForFunction((i) => !!document.querySelector(`[data-mj-academy-figure="${i}"]`).mjAcademyGraph, f, { timeout: 15000 }); }
      catch { fail(`academy graph ${f + 1} never drew (no Cytoscape instance on its figure after 15s)`); }
    }
    // Once laid out, no edge label may cover a node (a figure that never drew is reported above).
    for (const f of figures) {
      const drawn = await page.evaluate((i) => !!document.querySelector(`[data-mj-academy-figure="${i}"]`).mjAcademyGraph, f);
      if (!drawn) continue;
      const laid = await page.waitForFunction((i) => document.querySelector(`[data-mj-academy-figure="${i}"]`).hasAttribute('data-academy-graph-laid-out'), f, { timeout: 15000 }).then(() => true, () => false);
      if (!laid) { fail(`academy graph ${f + 1} never finished its layout (no data-academy-graph-laid-out after 15s)`); continue; }
      const covered = await page.evaluate((i) => {
        const cy = document.querySelector(`[data-mj-academy-figure="${i}"]`).mjAcademyGraph;
        const hit = (a, b) => a.x1 < b.x2 && a.x2 > b.x1 && a.y1 < b.y2 && a.y2 > b.y1;
        const boxes = cy.nodes().filter((n) => n.isChildless()).map((n) => ({ name: n.data('label'), b: n.boundingBox({ includeLabels: false, includeOverlays: false }) }));
        const out = [];
        cy.edges().forEach((e) => {
          if (!e.data('label')) return;
          const lb = e.boundingBox({ includeNodes: false, includeEdges: false, includeLabels: true, includeMainLabels: true, includeSourceLabels: false, includeTargetLabels: false, includeOverlays: false });
          boxes.forEach((n) => { if (hit(lb, n.b)) out.push(`"${e.data('label')}" covers "${n.name}"`); });
        });
        return out;
      }, f);
      if (covered.length) fail(`academy graph ${f + 1}: ${covered.length} edge label(s) cover a node: ${covered.join('; ')}`);
    }
    const still = (i) => page.waitForFunction((j) => { const cy = document.querySelector(`[data-mj-academy-figure="${j}"]`).mjAcademyGraph; return cy && !cy.animated(); }, i, { timeout: 5000 }).catch(() => {});
    const view = (i) => page.evaluate((j) => { const cy = document.querySelector(`[data-mj-academy-figure="${j}"]`).mjAcademyGraph; return { z: cy.zoom(), min: cy.minZoom(), max: cy.maxZoom() }; }, i);
    let n = 0;
    for (const c of controls) {
      const fig = await c.locator.evaluate((el) => el.closest('figure[data-academy-graph]').getAttribute('data-mj-academy-figure'));
      const ready = await page.evaluate((i) => !!document.querySelector(`[data-mj-academy-figure="${i}"]`).mjAcademyGraph, fig);
      if (!ready) { n++; continue; }                      // already reported once for the figure
      if ('data-academy-graph-zoom' in c.attrs) {
        const dir = c.attrs['data-academy-graph-zoom'];
        await still(fig);
        const before = await view(fig);
        await c.locator.scrollIntoViewIfNeeded(); await c.locator.click();
        await still(fig);
        const after = await view(fig);
        if (after.z < after.min - 1e-9 || after.z > after.max + 1e-9) fail(`zooming ${dir} leaves the zoom ${after.z} outside ${after.min}..${after.max}`);
        if (dir === 'in' && before.z < before.max && !(after.z > before.z)) fail(`zoom in did not raise the zoom (${before.z} -> ${after.z})`);
        if (dir === 'out' && before.z > before.min && !(after.z < before.z)) fail(`zoom out did not lower the zoom (${before.z} -> ${after.z})`);
      } else if ('data-academy-graph-fit' in c.attrs) {
        // zoom past the fitted view, then Fit: the zoom comes back down and every node is in view
        const zoomed = await page.evaluate((i) => {
          const cy = document.querySelector(`[data-mj-academy-figure="${i}"]`).mjAcademyGraph;
          cy.zoom({ level: Math.min(cy.maxZoom(), cy.zoom() * 2), renderedPosition: { x: cy.width() / 2, y: cy.height() / 2 } });
          return cy.zoom();
        }, fig);
        await c.locator.scrollIntoViewIfNeeded(); await c.locator.click();
        await still(fig);
        const fitted = await page.evaluate((i) => {
          const cy = document.querySelector(`[data-mj-academy-figure="${i}"]`).mjAcademyGraph;
          const e = cy.extent(), tol = 1;
          const out = cy.nodes(':visible').filter((node) => { const b = node.boundingBox(); return b.x1 < e.x1 - tol || b.x2 > e.x2 + tol || b.y1 < e.y1 - tol || b.y2 > e.y2 + tol; }).length;
          return { z: cy.zoom(), out };
        }, fig);
        if (fitted.z > zoomed + 1e-9) fail(`Fit after zooming in left the zoom higher (${zoomed} -> ${fitted.z})`);
        if (fitted.out) fail(`Fit leaves ${fitted.out} node(s) outside the view`);
      } else {
        // Expand: the figure maximises to the whole viewport (a known layout class is added and
        // aria-pressed becomes true), and Escape restores it.
        const maxed = () => c.locator.evaluate((el) => { const f = el.closest('figure[data-academy-graph]'); return { pressed: el.getAttribute('aria-pressed'), fixed: f.classList.contains('fixed') }; });
        const before = await maxed();
        if (before.fixed) fail('the figure is maximised before Expand is clicked');
        await c.locator.scrollIntoViewIfNeeded(); await c.locator.click();
        const on = await maxed();
        if (on.pressed !== 'true' || !on.fixed) fail(`Expand did not maximise the figure (aria-pressed=${on.pressed}, fixed=${on.fixed})`);
        await page.keyboard.press('Escape');
        const off = await maxed();
        if (off.pressed !== 'false' || off.fixed) fail(`Escape did not restore the figure (aria-pressed=${off.pressed}, fixed=${off.fixed})`);
      }
      n++;
    }
    return n;
  },
};
