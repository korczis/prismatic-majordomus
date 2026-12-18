// An interactive graph: once the drawing is up, an edge-kind filter hides exactly the edges of its kind and
// brings them back; a name in the text list selects its node in the drawing and describes it; reset clears
// the selection; the search keeps what it finds lit and dims the rest; zoom in and out move the zoom within its
// bounds; Fit brings every node back into view; the switch moves every node to the next arrangement ELK made and
// back; maximize fills the viewport and Escape restores it. The drawing is read through the figure's
// renderer-neutral handle (mjGraph, also window.__graphs[id]; Cytoscape.js over ELK's build-time layout since I5292,
// site/graph.js), never through the library's own objects. The drawing itself (the canvas, focusable once mounted)
// is not a control the markup declares, so no spec claims it; what it does with a real finger, mouse and wheel is
// checked once per page by gestures() below, in pages of their own at 390 and 1440 px.
import { readFileSync } from 'node:fs';
const GRAPH = ['data-graph-node', 'data-graph-filter', 'data-graph-reset', 'data-graph-search', 'data-graph-zoom', 'data-graph-fit', 'data-graph-max', 'data-graph-dir'];

// The page again, fresh, at `width`, its first figure drawn: the opening scale, a finger, a mouse and the wheel.
// A plain wheel and one finger scroll the page and move nothing in the drawing, and a finger that scrolled the page
// lifts as no tap (a finger on a card used to hold the page still: Cytoscape kept the move); Ctrl with the wheel and
// two fingers zoom; a mouse drag pans and selects nothing; a click selects a card and a second click opens its page.
async function gestures(page, width, fail) {
  const p = await page.context().newPage();
  const errors = [];
  p.on('pageerror', (e) => errors.push(e.message));
  // Chromium's note when Cytoscape's touchend asks to cancel a touch the browser already took as a scroll: the
  // request is refused, which is the point (the page scrolls); every other error counts
  p.on('console', (m) => { if (m.type() === 'error' && !/^Ignored attempt to cancel a touch\w* event with cancelable=false/.test(m.text())) errors.push(m.text()); });
  const at = `${width} px`;
  try {
    await p.setViewportSize({ width, height: width < 600 ? 844 : 900 });
    await p.goto(page.url().split('?')[0], { waitUntil: 'load' });
    const fig = p.locator('figure[data-graph]').first();
    await p.evaluate(() => { const f = document.querySelector('figure[data-graph]'); for (let d = f.closest('details'); d; d = d.parentElement && d.parentElement.closest('details')) d.open = true; });
    await fig.scrollIntoViewIfNeeded();
    try { await p.waitForFunction(() => !!document.querySelector('figure[data-graph]').mjGraph, null, { timeout: 15000 }); }
    catch { fail(`${at}: the graph never drew`); return; }
    const open = await p.evaluate(() => { const h = document.querySelector('figure[data-graph]').mjGraph; return { opened: h.opened, zoom: h.zoom(), readable: h.readable, library: h.library }; });
    if (open.library !== 'cytoscape') fail(`${at}: the handle names the library ${open.library}`);
    if (!(open.opened >= open.readable - 1e-9 && open.zoom >= open.readable - 1e-9)) {
      fail(`${at}: the graph opens at scale ${open.zoom.toFixed(2)}, below its reading scale ${open.readable}`);
    }
    // the opening view fills its frame: at least 12 whole cards at a desktop width and 5 at a
    // phone's (or every card, when there are fewer), and no more than 25 % of the frame is empty:
    // of a 12 by 12 grid over the drawing, at most 36 cells hold no ink of a card or an edge (read
    // from the drawing's own canvas layers), never one card centred in an empty frame
    await p.waitForTimeout(300);
    const fill = await p.evaluate(() => {
      const h = document.querySelector('figure[data-graph]').mjGraph;
      const c = document.querySelector('figure[data-graph] [data-graph-canvas]');
      const r = c.getBoundingClientRect();
      const boxes = h.nodes().map((n) => h.box(n.id));
      const shown = boxes.filter((b) => b.x1 >= -1 && b.y1 >= -1 && b.x2 <= r.width + 1 && b.y2 <= r.height + 1);
      const layers = [...c.querySelectorAll('canvas')].filter((k) => k.width && k.height)
        .map((k) => ({ w: k.width, h: k.height, d: k.getContext('2d').getImageData(0, 0, k.width, k.height).data }));
      let empty = 0;
      for (let gx = 0; gx < 12; gx += 1) {
        for (let gy = 0; gy < 12; gy += 1) {
          let ink = false;
          for (const l of layers) {
            const x0 = Math.floor(gx * l.w / 12), x1 = Math.floor((gx + 1) * l.w / 12);
            const y0 = Math.floor(gy * l.h / 12), y1 = Math.floor((gy + 1) * l.h / 12);
            for (let y = y0; y < y1 && !ink; y += 1) for (let x = x0; x < x1; x += 1) if (l.d[(y * l.w + x) * 4 + 3] > 8) { ink = true; break; }
            if (ink) break;
          }
          if (!ink) empty += 1;
        }
      }
      return { shown: shown.length, total: boxes.length, empty: empty / 144, layers: layers.length, direction: h.direction,
        left: Math.min(...boxes.map((b) => b.x1)), top: Math.min(...boxes.map((b) => b.y1)), held: h.held, anchored: h.anchored,
        // an edge between two cards out of view is quiet; one with a card in view is not
        near: h.edges().filter((e) => !e.hidden).map((e) => {
          const a = h.box(e.source), b = h.box(e.target);
          const seen = (q) => q.x2 > 0 && q.x1 < r.width && q.y2 > 0 && q.y1 < r.height;
          return { want: seen(a) || seen(b), near: e.near };
        }) };
    });
    // The opening view (the owner's decision of 2026-12-18): a layered drawing opens at the start
    // of its flow when that window holds the fill below, and then no card of its first band is
    // cut off (left to right: the leftmost card's x is at least 0; top to bottom: the topmost
    // card's y); where the start is sparse it opens on the fullest window instead.
    if (fill.anchored && fill.direction === 'right' && fill.left < -1) fail(`${at}: the graph opens at the start of its flow with its first column off the frame (leftmost card at x ${Math.round(fill.left)})`);
    if (fill.anchored && fill.direction === 'down' && fill.top < -1) fail(`${at}: the graph opens at the start of its flow with its first row off the frame (topmost card at y ${Math.round(fill.top)})`);
    if (fill.direction !== 'right' && fill.direction !== 'down') fail(`${at}: the graph opens on the ${fill.direction} arrangement, not a layered one`);
    // Every opening fills its frame: at least 12 whole cards at a desktop width and 5 at a phone's
    // (or every card), and no more than 25 % of the frame empty
    const least = Math.min(width < 600 ? 5 : 12, fill.total);
    if (fill.shown < least) fail(`${at}: the graph opens showing ${fill.shown} whole card(s), fewer than ${least}`);
    if (!fill.layers) fail(`${at}: the drawing has no canvas to read`);
    else if (fill.shown < fill.total && fill.empty > 0.25) fail(`${at}: ${Math.round(fill.empty * 100)} % of the frame the graph opens on is empty, over 25 %`);
    const wrong = fill.near.filter((e) => e.want !== e.near).length;
    if (wrong) fail(`${at}: ${wrong} edge(s) drawn at the wrong contrast for whether a card of theirs is in view`);
    const axeFindings = width < 600 ? [] : await p.evaluate(readFileSync(new URL('../../../node_modules/axe-core/axe.min.js', import.meta.url), 'utf8'))
      .then(() => p.evaluate(async () => {
        // eslint-disable-next-line no-undef
        const r = await axe.run(document.querySelector('figure[data-graph]'), { resultTypes: ['violations'], runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] } });
        return r.violations.map((v) => `${v.id} on ${v.nodes.slice(0, 2).map((n) => n.target.join(' ')).join(', ')}`);
      }));
    // the canvas in the middle of the viewport, and a card inside it, away from its edges
    await p.evaluate(() => { const c = document.querySelector('figure[data-graph] [data-graph-canvas]'); window.scrollBy(0, c.getBoundingClientRect().top - 80); });
    const target = await p.evaluate(() => {
      const fig = document.querySelector('figure[data-graph]');
      const r = fig.querySelector('[data-graph-canvas]').getBoundingClientRect();
      const h = fig.mjGraph;
      const inside = (q) => q.x > r.left + 60 && q.x < r.right - 60 && q.y > r.top + 40 && q.y < Math.min(r.bottom, innerHeight) - 40;
      // a card whose page is the site's own: a link that leaves the site is not followed here
      const own = (id) => { const a = fig.querySelector(`[data-graph-node="${CSS.escape(id)}"]`); return !a || a.tagName !== 'A' || new URL(a.href).origin === location.origin; };
      const n = h.nodes().find((x) => inside(h.point(x.id)) && own(x.id)) || h.nodes().find((x) => inside(h.point(x.id)));
      return n ? { id: n.id, ...h.point(n.id), canvas: { x: r.left + 20, y: r.top + 20 } } : null;
    });
    if (!target) { fail(`${at}: no card of the opened graph stands inside its frame`); return; }
    const state = () => p.evaluate(() => {
      const h = document.querySelector('figure[data-graph]').mjGraph;
      return { y: window.scrollY, zoom: h.zoom(), pan: h.pan(), selected: h.nodes().filter((x) => x.selected).map((x) => x.id), url: location.href };
    });
    // a plain wheel scrolls the page; Ctrl with the wheel zooms
    let before = await state();
    await p.mouse.move(target.x, target.y);
    await p.mouse.wheel(0, 120);
    await p.waitForTimeout(250);
    let after = await state();
    if (!(after.y > before.y)) fail(`${at}: a plain wheel over the drawing did not scroll the page`);
    if (after.zoom !== before.zoom) fail(`${at}: a plain wheel over the drawing zoomed it`);
    await p.evaluate((y) => window.scrollTo(0, y), before.y);
    await p.waitForTimeout(100);
    before = await state();
    await p.keyboard.down('Control');
    await p.mouse.wheel(0, -200);
    await p.keyboard.up('Control');
    await p.waitForTimeout(150);
    after = await state();
    if (!(after.zoom > before.zoom)) fail(`${at}: Ctrl with the wheel did not zoom in (${before.zoom} -> ${after.zoom})`);
    // a mouse drag pans and selects nothing; a click selects a card; a second click opens its page
    const q = await p.evaluate((id) => document.querySelector('figure[data-graph]').mjGraph.point(id), target.id);
    before = await state();
    await p.mouse.move(q.x, q.y);
    await p.mouse.down();
    await p.mouse.move(q.x + 60, q.y + 30, { steps: 6 });
    await p.mouse.up();
    await p.waitForTimeout(150);
    after = await state();
    if (Math.abs(after.pan.x - before.pan.x - 60) > 3 || Math.abs(after.pan.y - before.pan.y - 30) > 3) {
      fail(`${at}: a drag of 60, 30 moved the drawing by ${Math.round(after.pan.x - before.pan.x)}, ${Math.round(after.pan.y - before.pan.y)}`);
    }
    if (after.selected.length) fail(`${at}: a drag selected ${after.selected.join(', ')}`);
    const r2 = await p.evaluate((id) => document.querySelector('figure[data-graph]').mjGraph.point(id), target.id);
    await p.mouse.click(r2.x, r2.y);
    await p.waitForTimeout(150);
    after = await state();
    if (after.selected.join() !== target.id) fail(`${at}: a click on ${target.id} selected ${after.selected.join(', ') || 'nothing'}`);
    // the page at rest with the drawing in view again: a fling of the finger may still be scrolling it
    const still = async () => { let y = -1; for (let k = 0; k < 20; k += 1) { const now = await p.evaluate(() => window.scrollY); if (now === y) return; y = now; await p.waitForTimeout(100); } };
    // Escape lets the selection go, so a tap at the end of the finger below would show
    await p.focus('figure[data-graph] [data-graph-canvas]');
    await p.keyboard.press('Escape');
    // a real finger, through the browser's own input pipeline
    const cdp = await p.context().newCDPSession(p);
    await cdp.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
    const touch = (type, points) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: points.map(([x, y], id) => ({ x, y, id })) });
    const point = await p.evaluate((id) => document.querySelector('figure[data-graph]').mjGraph.point(id), target.id);
    before = await state();
    await touch('touchStart', [[point.x, point.y]]);
    for (let k = 1; k <= 10; k += 1) await touch('touchMove', [[point.x, point.y - 14 * k]]);
    await touch('touchEnd', []);
    await p.waitForTimeout(400);
    after = await state();
    if (!(after.y > before.y)) fail(`${at}: one finger on a card did not scroll the page`);
    if (after.selected.length) fail(`${at}: a finger that scrolled the page selected ${after.selected.join(', ')} as it lifted`);
    if (after.zoom !== before.zoom || after.pan.x !== before.pan.x || after.pan.y !== before.pan.y) fail(`${at}: one finger moved the drawing`);
    // two fingers spread apart zoom in
    const c = await p.evaluate(() => { const r = document.querySelector('figure[data-graph] [data-graph-canvas]').getBoundingClientRect(); return { x: r.left + r.width / 2, y: Math.max(r.top, 0) + Math.min(r.height, innerHeight - Math.max(r.top, 0)) / 2 }; });
    before = await state();
    await touch('touchStart', [[c.x - 20, c.y], [c.x + 20, c.y]]);
    for (let k = 1; k <= 8; k += 1) await touch('touchMove', [[c.x - 20 - 8 * k, c.y], [c.x + 20 + 8 * k, c.y]]);
    await touch('touchEnd', []);
    await p.waitForTimeout(200);
    after = await state();
    if (!(after.zoom > before.zoom)) fail(`${at}: two fingers spread apart did not zoom in (${before.zoom} -> ${after.zoom})`);
    await cdp.send('Emulation.setTouchEmulationEnabled', { enabled: false });
    // the mouse again: with touch emulated, Chromium turns the clicks below into taps
    await cdp.send('Emulation.setTouchEmulationEnabled', { enabled: false });
    await still();
    await p.evaluate(() => { const c = document.querySelector('figure[data-graph] [data-graph-canvas]'); window.scrollBy(0, c.getBoundingClientRect().top - 80); });
    await still();
    const route = await p.evaluate((id) => { const a = document.querySelector(`figure[data-graph] [data-graph-node="${CSS.escape(id)}"]`); return a && a.tagName === 'A' ? a.href : ''; }, target.id);
    if (route && new URL(route).origin === new URL(p.url()).origin) {
      // two fingers zoomed about their middle and may have carried the card out of the frame: selecting it
      // (as its name in the list does) brings it back into view, and Escape lets it go again
      await p.evaluate((id) => document.querySelector('figure[data-graph]').mjGraph.select(id), target.id);
      await p.waitForFunction(() => !document.querySelector('figure[data-graph]').mjGraph.animated(), null, { timeout: 3000 }).catch(() => {});
      await p.waitForTimeout(300);
      await p.focus('figure[data-graph] [data-graph-canvas]');
      await p.keyboard.press('Escape');
      // A finger swiped last; now the mouse, on a touch laptop: a mouse press is a new gesture, so the
      // finger's swipe never swallows its click. The first click selects, the second opens the page.
      await p.waitForTimeout(150);
      const r4 = await p.evaluate((id) => document.querySelector('figure[data-graph]').mjGraph.point(id), target.id);
      await p.mouse.click(r4.x, r4.y);
      await p.waitForTimeout(200);
      const held = await state();
      if (held.selected.join() !== target.id) fail(`${at}: after a finger's swipe, a mouse click on ${target.id} selected ${held.selected.join(', ') || 'nothing'}`);
      await Promise.all([p.waitForURL((u) => u.href !== after.url, { timeout: 5000 }).catch(() => {}), p.mouse.click(r4.x, r4.y)]);
      if (p.url().split('#')[0] !== route.split('#')[0]) fail(`${at}: a second click on ${target.id} opened ${p.url()}, not ${route}`);
    }
    // the figure meets WCAG 2.2 AA as axe-core reads it, its legend and controls included (a legend
    // inside an image role would be nested-interactive): at the desktop width, before any navigation
    if (axeFindings.length) fail(`${at}: axe-core: ${axeFindings.join(' | ')}`);
    if (errors.length) fail(`${at}: the page logged ${errors.slice(0, 2).join(' | ')}`);
  } finally {
    await p.close();
  }
}

export default {
  id: 'graph',
  title: 'a filter hides its edge kind; a name selects its node; reset clears it; search, zoom, fit and maximize move the view',
  width: 1280,
  claims: (el) => GRAPH.some((k) => k in el.attrs),
  async exercise({ controls, page, fail }) {
    // A figure may sit inside a closed disclosure (the homepage keeps its graph one click away). A reader opens
    // it before using the drawing, so the spec does too.
    const figures = await page.evaluate(() => [...document.querySelectorAll('figure[data-graph]')].map((f, i) => {
      for (let d = f.closest('details'); d; d = d.parentElement && d.parentElement.closest('details')) d.open = true;
      f.setAttribute('data-mj-figure', String(i)); return i;
    }));
    for (const f of figures) {
      await page.locator(`[data-mj-figure="${f}"]`).scrollIntoViewIfNeeded();
      try { await page.waitForFunction((i) => !!document.querySelector(`[data-mj-figure="${i}"]`).mjGraph, f, { timeout: 15000 }); }
      catch { fail(`graph ${f + 1} never drew (no drawing handle on its figure after 15s)`); }
    }
    if (figures.length) for (const width of [390, 1440]) await gestures(page, width, fail);
    const G = (i) => `[data-mj-figure="${i}"]`;
    // a fit, a zoom or a search may still be easing the view: read it once it has come to rest
    const still = (fig) => page.waitForFunction((s) => !document.querySelector(s).mjGraph.animated(), G(fig), { timeout: 5000 }).catch(() => {});
    let n = 0;
    for (const c of controls) {
      const fig = await c.locator.evaluate((el) => el.closest('figure[data-graph]').getAttribute('data-mj-figure'));
      const ready = await page.evaluate((s) => !!document.querySelector(s).mjGraph, G(fig));
      if (!ready) { n++; continue; }                      // already reported once for the figure
      if ('data-graph-filter' in c.attrs) {
        const kind = c.attrs['data-graph-filter'];
        const hidden = () => page.evaluate(({ s, k }) => {
          const edges = document.querySelector(s).mjGraph.edges().filter((e) => e.kind === k);
          return { total: edges.length, hidden: edges.filter((e) => e.hidden).length };
        }, { s: G(fig), k: kind });
        await c.locator.scrollIntoViewIfNeeded(); await c.locator.uncheck();
        const off = await hidden();
        if (off.total === 0) fail(`the filter ${kind} names an edge kind the drawing has none of`);
        else if (off.hidden !== off.total) fail(`unchecking ${kind} hides ${off.hidden} of its ${off.total} edges`);
        await c.locator.check();
        if ((await hidden()).hidden !== 0) fail(`checking ${kind} again leaves edges hidden`);
      } else if ('data-graph-reset' in c.attrs) {
        const detail = () => page.evaluate((s) => document.querySelector(`${s} [data-graph-detail]`).textContent.trim(), G(fig));
        const empty = await detail();
        await page.evaluate((s) => { const g = document.querySelector(s).mjGraph; g.select(g.nodes()[0].id); }, G(fig));
        if (await detail() === empty) fail('selecting a node did not describe it, so reset has nothing to clear');
        await c.locator.scrollIntoViewIfNeeded(); await c.locator.click();
        if (await detail() !== empty) fail('reset did not clear the description of the selected node');
        if (await page.evaluate((s) => document.querySelector(s).mjGraph.nodes().some((x) => x.selected || x.dimmed), G(fig))) {
          fail('reset left a node selected or dimmed');
        }
      } else if ('data-graph-search' in c.attrs) {
        // the first node's label finds at least that node; whatever does not match steps back; clearing restores
        const probe = await page.evaluate((s) => document.querySelector(s).mjGraph.nodes()[0].label, G(fig));
        await c.locator.scrollIntoViewIfNeeded(); await c.locator.fill(probe);
        try {
          await page.waitForFunction((s) => document.querySelector(`${s} [data-graph-count]`).textContent.trim() !== '', G(fig), { timeout: 5000 });
        } catch { fail('typing in the search never reported a count of matches'); }
        const found = await page.evaluate(({ s, q }) => {
          const nodes = document.querySelector(s).mjGraph.nodes();
          const needle = q.trim().toLowerCase();
          const matches = (x) => [x.label, x.kind, x.summary].some((v) => v != null && String(v).toLowerCase().includes(needle));
          const wrong = nodes.filter((x) => x.dimmed === matches(x)).length;
          return { first: !nodes[0].dimmed, wrong, count: document.querySelector(`${s} [data-graph-count]`).textContent.trim() };
        }, { s: G(fig), q: probe });
        if (!found.first) fail(`searching for "${probe}" dims the node it names`);
        if (found.wrong) fail(`searching for "${probe}" dims ${found.wrong} node(s) the wrong way (a match dimmed, or a non-match left lit)`);
        if (!/^\d+ of \d+$/.test(found.count)) fail(`searching for "${probe}" reports "${found.count}", not "N of M"`);
        await c.locator.fill('');
        try {
          await page.waitForFunction((s) => document.querySelector(s).mjGraph.nodes().every((x) => !x.match && !x.dimmed), G(fig), { timeout: 5000 });
        } catch { fail('clearing the search leaves nodes lit or dimmed'); }
      } else if ('data-graph-zoom' in c.attrs || 'data-graph-fit' in c.attrs) {
        const view = () => page.evaluate((s) => { const g = document.querySelector(s).mjGraph; return { z: g.zoom(), min: g.minZoom(), max: g.maxZoom() }; }, G(fig));
        await still(fig);
        if ('data-graph-zoom' in c.attrs) {
          const dir = c.attrs['data-graph-zoom'];
          const before = await view();
          await c.locator.scrollIntoViewIfNeeded(); await c.locator.click();
          await still(fig);
          const after = await view();
          if (after.z < after.min - 1e-9 || after.z > after.max + 1e-9) fail(`zooming ${dir} leaves the zoom ${after.z} outside ${after.min}..${after.max}`);
          if (dir === 'in' && before.z < before.max && !(after.z > before.z)) fail(`zoom in did not raise the zoom (${before.z} -> ${after.z})`);
          if (dir === 'out' && before.z > before.min && !(after.z < before.z)) fail(`zoom out did not lower the zoom (${before.z} -> ${after.z})`);
        } else {
          // zoom in past the fitted view, then Fit: the zoom comes back down and every node is in view
          const zoomed = await page.evaluate((s) => { const g = document.querySelector(s).mjGraph; g.zoomTo(Math.min(g.maxZoom(), g.zoom() * 2)); return g.zoom(); }, G(fig));
          await c.locator.scrollIntoViewIfNeeded(); await c.locator.click();
          await still(fig);
          const fitted = await page.evaluate((s) => { const g = document.querySelector(s).mjGraph; return { z: g.zoom(), out: g.outside() }; }, G(fig));
          if (fitted.z > zoomed + 1e-9) fail(`Fit after zooming in left the zoom higher (${zoomed} -> ${fitted.z})`);
          if (fitted.out) fail(`Fit leaves ${fitted.out} node(s) outside the view`);
        }
      } else if ('data-graph-dir' in c.attrs) {
        // every arrangement in turn: each moves the nodes, opens at a reading scale, and the walk comes back
        const read = () => page.evaluate((s) => {
          const h = document.querySelector(s).mjGraph;
          return { dir: h.direction, ways: h.arrangements, at: JSON.stringify(h.nodes().map((n) => h.position(n.id))), zoom: h.zoom(), readable: h.readable };
        }, G(fig));
        const first = await read();
        if (first.ways.length < 2) fail(`the switch is shown with ${first.ways.length} arrangement(s) to walk`);
        let prev = first;
        for (let k = 1; k <= first.ways.length; k += 1) {
          await c.locator.scrollIntoViewIfNeeded(); await c.locator.click();
          const now = await read();
          const want = first.ways[(first.ways.indexOf(first.dir) + k) % first.ways.length];
          if (now.dir !== want) fail(`switch ${k}: drawn ${now.dir}, not ${want}`);
          if (k < first.ways.length && now.at === prev.at) fail(`switch ${k}: the ${now.dir} arrangement left every node where it stood`);
          if (now.zoom < now.readable - 1e-9) fail(`switch ${k}: the ${now.dir} arrangement opens at ${now.zoom.toFixed(2)}, below ${now.readable}`);
          prev = now;
        }
        if (prev.at !== first.at) fail('the switch did not come back to the first arrangement');
      } else if ('data-graph-max' in c.attrs) {
        // the frame fills the viewport and says so; the address carries it; Escape restores both
        const state = () => page.evaluate((s) => {
          const frame = document.querySelector(`${s} [data-graph-frame]`);
          const r = frame.getBoundingClientRect();
          return {
            on: frame.hasAttribute('data-graph-maximized'),
            pressed: document.querySelector(`${s} [data-graph-max]`).getAttribute('aria-pressed'),
            fills: Math.abs(r.width - window.innerWidth) <= 1 && Math.abs(r.height - window.innerHeight) <= 1,
            linked: new URLSearchParams(window.location.search).has('max'),
          };
        }, G(fig));
        await c.locator.scrollIntoViewIfNeeded(); await c.locator.click();
        const on = await state();
        if (!on.on || on.pressed !== 'true') fail('maximize did not mark the frame maximized and the button pressed');
        if (!on.fills) fail('the maximized frame does not fill the viewport');
        if (!on.linked) fail('the maximized frame is not in the address (?max=)');
        await page.keyboard.press('Escape');
        const off = await state();
        if (off.on || off.pressed !== 'false' || off.linked) fail('Escape did not restore the maximized frame and its address');
      } else {
        const id = c.attrs['data-graph-node'];
        const result = await page.evaluate(({ s, id, n }) => {
          const fig = document.querySelector(s);
          const node = fig.mjGraph.nodes().find((x) => x.id === id);
          if (!node) return { missing: true };
          const el = document.querySelector(`[data-mj-control="${n}"]`);
          const d = el.closest('details'); if (d) d.open = true;
          const ev = new MouseEvent('click', { bubbles: true, cancelable: true });
          const notPrevented = el.dispatchEvent(ev);
          const after = fig.mjGraph.nodes().find((x) => x.id === id);
          const text = fig.querySelector('[data-graph-detail]').textContent;
          return { missing: false, selected: after.selected, described: text.includes(node.label), navigates: notPrevented && el.tagName === 'A' };
        }, { s: G(fig), id, n: c.n });
        if (result.missing) fail(`the list names node ${id}, which the drawing does not have`);
        else {
          if (!result.selected) fail(`clicking ${id} in the list did not select its node`);
          if (!result.described) fail(`clicking ${id} in the list did not describe its node`);
          if (result.navigates) fail(`clicking ${id} in the list navigates away instead of selecting its node`);
        }
      }
      n++;
    }
    return n;
  },
};
