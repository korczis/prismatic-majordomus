// The academy's concept graphs: a directed, layered Cytoscape drawing laid out by ELK (ADR 0257).
//
// The owner's preferred library for a bespoke oriented graph is Cytoscape, laid out by ELK's
// `layered` algorithm, which orients every edge one way and minimises crossings — a readable map
// of a system, not a force-directed cloud. This file draws one such graph for every
// `<figure data-academy-graph>` on a page, from the declarative node/edge data the figure carries
// inline as JSON. It is the counterpart of site/graph.js (which draws the derived product graph)
// for the hand-authored concept maps of the academy.
//
// Progressive enhancement, in the strict sense: the figure ships the whole graph as a rendered
// list of nodes and their edges (the <details> below the canvas), which is what a reader without
// JavaScript, a crawler and a screen reader get. This script only adds a canvas over the top. The
// three libraries it needs — Cytoscape (~420 kB), ELK (~1.6 MB) and the cytoscape-elk adapter —
// are the heaviest assets on the site, so none is in the base layout: they are fetched, in order,
// the first time a graph scrolls into view, once per page, and never on a page without one. If any
// fails to load, the list stays and nothing is lost.
//
// What a reader can do with the drawing:
//   - read it as a layered map: edges oriented in the flow direction, nodes in layers, no crossings
//   - point at or focus a node: it and its neighbours stay lit, the rest steps back
//   - a node that names a route is a link, to the same page the list links to
//   - zoom (the toolbar, + and -, Ctrl/Cmd with the wheel), fit (0, the Fit button), pan (drag)
//   - maximise to the whole viewport (the Expand button, the `f` key) and leave it (Escape)
//   - a stable address: `#<graph-id>` opens the page on the figure
// The colours are the page's own tokens, read back from the page and handed to Cytoscape as sRGB
// hex (its parser rejects the OKLCH the stylesheet declares); the drawing is redrawn when the
// theme toggles. No colour, size or duration is written as a literal here.
(function () {
  'use strict';

  var figures = Array.prototype.slice.call(document.querySelectorAll('figure[data-academy-graph]'));
  if (!figures.length || !window.Promise) { return; }

  // the vendored library URLs, carried on this script's own tag by partials/academy-graph.html
  // (the figure lives in raw Markdown where Zola's get_url cannot run, so the template, not the
  // figure, names the assets)
  var self = document.currentScript || document.querySelector('script[data-cytoscape-src][src*="academy-graph"]');
  var SRC = {
    base: (self && self.getAttribute('data-base')) || '',
    cytoscape: self && self.getAttribute('data-cytoscape-src'),
    elk: self && self.getAttribute('data-elk-src'),
    adapter: self && self.getAttribute('data-elk-adapter-src')
  };

  var root = document.documentElement;
  function isDark() { return root.classList.contains(root.dataset.themeClass || 'dark'); }
  function media(q) { return Boolean(window.matchMedia && window.matchMedia(q).matches); }
  var reduced = media('(prefers-reduced-motion: reduce)');

  // ---- colour: read a token back from the page as six-digit sRGB hex (as site/graph.js does) ----
  var probe = document.createElement('span');
  var pixel = document.createElement('canvas');
  pixel.width = pixel.height = 1;
  var paint = pixel.getContext && pixel.getContext('2d', { willReadFrequently: true });
  function hex(cssColour) {
    if (!paint || !cssColour) { return ''; }
    paint.clearRect(0, 0, 1, 1);
    paint.fillStyle = '#000';
    paint.fillStyle = cssColour;
    paint.fillRect(0, 0, 1, 1);
    var px = paint.getImageData(0, 0, 1, 1).data;
    return '#' + [px[0], px[1], px[2]].map(function (c) { return (c < 16 ? '0' : '') + c.toString(16); }).join('');
  }
  function declared(name) { return Boolean(getComputedStyle(root).getPropertyValue(name).trim()); }
  function resolve(expr) {
    probe.style.color = '';
    probe.style.color = expr;
    if (!probe.style.color) { return ''; }
    document.body.appendChild(probe);
    var out = hex(getComputedStyle(probe).color);
    document.body.removeChild(probe);
    return out;
  }
  function token(name, fallback) { return (declared(name) ? resolve('var(' + name + ')') : '') || fallback; }

  function palette() {
    return {
      node: token('--color-neutral-primary-soft', isDark() ? '#1f2937' : '#f3f4f6'),
      nodeBorder: token('--color-border-default', isDark() ? '#374151' : '#d1d5db'),
      text: token('--color-text-heading', isDark() ? '#f9fafb' : '#111827'),
      sub: token('--color-text-body-subtle', isDark() ? '#9ca3af' : '#6b7280'),
      edge: token('--color-text-body-subtle', isDark() ? '#9ca3af' : '#9ca3af'),
      brand: token('--color-fg-brand', isDark() ? '#60a5fa' : '#2563eb'),
      ground: token('--color-neutral-primary', isDark() ? '#111827' : '#ffffff')
    };
  }

  function styles() {
    var p = palette();
    return [
      { selector: 'node', style: {
        'background-color': p.node, 'border-color': p.nodeBorder, 'border-width': 1,
        'shape': 'round-rectangle', 'width': 'label', 'height': 'label',
        'padding': '12px', 'label': 'data(label)', 'color': p.text,
        'font-size': 13, 'font-weight': 600, 'text-wrap': 'wrap', 'text-max-width': 170,
        'text-valign': 'center', 'text-halign': 'center'
      } },
      { selector: 'node[kind = "group"]', style: {
        'background-opacity': isDark() ? 0.35 : 0.6, 'border-style': 'dashed',
        'font-size': 11, 'font-weight': 700, 'text-valign': 'top', 'color': p.sub,
        'text-transform': 'uppercase'
      } },
      { selector: 'node[route]', style: { 'color': p.brand, 'border-color': p.brand } },
      { selector: 'edge', style: {
        'width': 1.5, 'line-color': p.edge, 'target-arrow-color': p.edge,
        'target-arrow-shape': 'triangle', 'arrow-scale': 1,
        'curve-style': 'taxi', 'taxi-direction': 'horizontal', 'taxi-turn': '50%',
        'label': 'data(label)', 'font-size': 11, 'font-weight': 600, 'color': p.sub,
        // A label wraps to a narrow column so it fits in the gap between two layers: ELK sizes
        // the nodes but never the edge labels, so an unwrapped label is wider than the gap and
        // sits on the boxes it joins (the spec measures this: no label may cover a node).
        'text-wrap': 'wrap', 'text-max-width': 84,
        'text-background-color': p.ground, 'text-background-opacity': 0.9,
        'text-background-padding': 3, 'text-rotation': 'none'
      } },
      { selector: '.faded', style: { 'opacity': 0.25 } },
      { selector: '.lit', style: { 'line-color': p.brand, 'target-arrow-color': p.brand, 'width': 2.5, 'color': p.text } },
      { selector: 'node.lit', style: { 'border-color': p.brand, 'border-width': 2 } }
    ];
  }

  function loadScript(src) {
    return new Promise(function (resolve, reject) {
      var s = document.createElement('script');
      s.src = src; s.async = false;
      s.onload = function () { resolve(); };
      s.onerror = function () { reject(new Error('could not load ' + src)); };
      document.head.appendChild(s);
    });
  }

  var loading = null;
  function loadLibraries() {
    if (loading) { return loading; }
    // order matters: cytoscape-elk's factory reads window.ELK and registers on window.cytoscape
    loading = Promise.resolve()
      .then(function () { return window.cytoscape ? null : loadScript(SRC.cytoscape); })
      .then(function () { return window.ELK ? null : loadScript(SRC.elk); })
      .then(function () { return window.cytoscape('layout', 'elk') ? null : loadScript(SRC.adapter); });
    return loading;
  }

  function directionOf(d) {
    var up = String(d || 'RIGHT').toUpperCase();
    return up === 'DOWN' ? 'DOWN' : up === 'UP' ? 'UP' : up === 'LEFT' ? 'LEFT' : 'RIGHT';
  }

  function build(fig) {
    var dataEl = fig.querySelector('script.academy-graph-data');
    var canvas = fig.querySelector('[data-academy-graph-canvas]');
    if (!dataEl || !canvas) { return; }
    var data;
    try { data = JSON.parse(dataEl.textContent); } catch (e) { return; }
    if (!data || !data.nodes) { return; }
    var base = (SRC.base || fig.getAttribute('data-academy-graph-base') || '').replace(/\/$/, '');
    var dir = directionOf(data.direction);
    var horizontal = dir === 'RIGHT' || dir === 'LEFT';

    var elements = [];
    data.nodes.forEach(function (n) {
      var d = { id: n.id, label: n.label || n.id };
      if (n.parent) { d.parent = n.parent; }
      if (n.kind) { d.kind = n.kind; }
      if (n.route) { d.route = n.route; }
      elements.push({ data: d });
    });
    (data.edges || []).forEach(function (e, i) {
      elements.push({ data: { id: 'e' + i, source: e.source, target: e.target, label: e.label || '' } });
    });

    var cy = window.cytoscape({
      container: canvas,
      elements: elements,
      style: styles(),
      layout: { name: 'preset' },
      wheelSensitivity: 0.2,
      minZoom: 0.2,
      maxZoom: 3
    });
    // Exposed for the browser behaviour spec (scripts/lib/interaction-specs/academy-graph.mjs),
    // the same handle site/graph.js offers its own spec: the Cytoscape instance a test reads to
    // confirm the drawing came up and that zoom, fit and expand move the view the drawing holds.
    fig.mjAcademyGraph = cy;

    // The gap between layers is where an edge's label is drawn (taxi edges turn at its middle), so
    // it is wider than the label column the edge style wraps to. ELK reads spacing from the graph
    // that holds the nodes, so a group (a compound node) needs it too: without it the nodes inside a
    // group fall back to ELK's 20px default and the labels between them cover their boxes.
    var spacing = {
      'elk.layered.spacing.nodeNodeBetweenLayers': horizontal ? 112 : 72,
      'elk.layered.spacing.edgeNodeBetweenLayers': 28,
      'elk.spacing.edgeNode': 20,
      'elk.spacing.nodeNode': 34
    };

    function runLayout() {
      // Listen before running, so a layout that stops synchronously is still heard. Once ELK has
      // placed the nodes, size to the drawing and mark the figure laid out: the browser spec waits
      // for that mark before it measures the drawing, since until then every node sits at the origin.
      cy.one('layoutstop', function () {
        shrinkToGraph();
        fig.setAttribute('data-academy-graph-laid-out', '');
      });
      cy.layout({
        name: 'elk',
        nodeDimensionsIncludeLabels: true,
        nodeLayoutOptions: function (node) { return node.isParent() ? spacing : {}; },
        elk: Object.assign({
          algorithm: 'layered',
          'elk.direction': dir,
          'elk.layered.crossingMinimization.strategy': 'LAYER_SWEEP',
          'elk.layered.nodePlacement.strategy': 'NETWORK_SIMPLEX',
          'elk.hierarchyHandling': 'INCLUDE_CHILDREN',
          'elk.edgeRouting': 'ORTHOGONAL',
          'elk.padding': '[top=20,left=20,bottom=20,right=20]'
        }, spacing)
      }).run();
      // ELK lays out asynchronously; size to the drawing now as well, for the first paint.
      // shrinkToGraph is a hoisted declaration, so these forward references hold.
      shrinkToGraph();
    }

    runLayout();

    // point/focus a node: light it and its neighbourhood, fade the rest
    function lit(node) {
      var hood = node.closedNeighborhood();
      cy.elements().addClass('faded');
      hood.removeClass('faded').addClass('lit');
    }
    function clear() { cy.elements().removeClass('faded lit'); }
    cy.on('mouseover', 'node', function (ev) { lit(ev.target); });
    cy.on('mouseout', 'node', clear);
    cy.on('tap', 'node', function (ev) {
      var route = ev.target.data('route');
      if (route) { window.location.href = /^https?:/.test(route) ? route : base + route; }
    });

    // theme toggle: restyle in place, keep the view
    new MutationObserver(function () { cy.style(styles()); }).observe(root, { attributes: true, attributeFilter: ['class'] });

    // the toolbar the template shipped hidden, shown now that there is a drawing
    function on(sel, fn) { var el = fig.querySelector(sel); if (el) { el.hidden = false; el.addEventListener('click', fn); } return el; }
    on('[data-academy-graph-zoom="in"]', function () { cy.zoom({ level: cy.zoom() * 1.3, renderedPosition: { x: canvas.clientWidth / 2, y: canvas.clientHeight / 2 } }); });
    on('[data-academy-graph-zoom="out"]', function () { cy.zoom({ level: cy.zoom() / 1.3, renderedPosition: { x: canvas.clientWidth / 2, y: canvas.clientHeight / 2 } }); });
    on('[data-academy-graph-fit]', function () { cy.fit(cy.elements(), 24); });

    // maximise: the figure fills the viewport; Escape and the button leave it
    var MAX = ['fixed', 'inset-0', 'z-[60]', 'm-0', 'max-w-none', 'rounded-none', 'bg-neutral-primary', 'p-4', 'overflow-auto'];
    var expandBtn = fig.querySelector('[data-academy-graph-expand]');
    var maximized = false;
    var autosizing = false;
    function fitGraph() { cy.resize(); cy.fit(cy.elements(), 24); }
    // A role-inversion graph is wide and short; left at the card's full height it floats in a sea
    // of empty space. After the layered fit, shrink the canvas to the drawing's own height (with a
    // margin), bounded, so the figure reads as deliberate and the nodes fill it. Maximized, the
    // canvas fills the viewport, so the inline height is cleared. Guarded against the ResizeObserver
    // this very resize would otherwise retrigger.
    function shrinkToGraph() {
      if (maximized) { canvas.style.height = ''; fitGraph(); return; }
      fitGraph();
      var h = Math.max(176, Math.min(Math.ceil(cy.elements().renderedBoundingBox().h) + 44, 460));
      if (Math.abs(canvas.clientHeight - h) > 8) {
        autosizing = true;
        canvas.style.height = h + 'px';
        fitGraph();
        autosizing = false;
      }
    }
    function refit() { if (!autosizing) { shrinkToGraph(); } }
    function setMax(want) {
      maximized = want;
      if (want) { MAX.forEach(function (c) { fig.classList.add(c); }); }
      else { MAX.forEach(function (c) { fig.classList.remove(c); }); }
      if (expandBtn) { expandBtn.setAttribute('aria-pressed', String(want)); }
      window.setTimeout(refit, reduced ? 0 : 60);
    }
    if (expandBtn) { expandBtn.hidden = false; expandBtn.addEventListener('click', function () { setMax(!maximized); }); }
    document.addEventListener('keydown', function (ev) {
      if (ev.key === 'Escape' && maximized) { setMax(false); }
      if ((ev.key === 'f' || ev.key === 'F') && fig.matches(':hover') && !/input|textarea|select/i.test((ev.target && ev.target.tagName) || '')) { setMax(!maximized); }
    });

    if (window.ResizeObserver) { new ResizeObserver(refit).observe(canvas); }

    // hide the "could not load" note; the fallback <details> stays available but collapsed
    var note = fig.querySelector('[data-academy-graph-note]');
    if (note) { note.hidden = true; }

    // size the canvas to the drawing now that the layout has run
    shrinkToGraph();

    // deep link: #<id> lands on the figure
    if (fig.id && window.location.hash === '#' + fig.id) { fig.scrollIntoView({ block: 'start' }); }
  }

  function enhance(fig) {
    if (!SRC.cytoscape || !SRC.elk || !SRC.adapter) { return; }
    loadLibraries().then(function () {
      if (window.cytoscape && window.cytoscape('layout', 'elk')) { build(fig); }
    }).catch(function () { /* the list stays; nothing is lost */ });
  }

  if (!('IntersectionObserver' in window)) { figures.forEach(enhance); return; }
  var io = new IntersectionObserver(function (entries, obs) {
    entries.forEach(function (entry) {
      if (entry.isIntersecting) { obs.unobserve(entry.target); enhance(entry.target); }
    });
  }, { rootMargin: '200px' });
  figures.forEach(function (fig) { io.observe(fig); });
})();
