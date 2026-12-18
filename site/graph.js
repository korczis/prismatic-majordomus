// The site's network view (I5292): every graph figure drawn by Cytoscape.js in homenet's "The
// network, live" look, at the positions ELK computed when the site was built (the owner's orders
// of 2026-12-18, mesh r-86a1d12574a4; the approach is grand-finale's gf-graph.js, its ADR 0012).
//
// Progressive enhancement, in the strict sense: the page ships the whole graph as a rendered
// list of nodes and their edges, which is what a reader without JavaScript, a crawler and a
// screen reader get. This script only adds a second view of the same data. If the drawing cannot
// be made, the list stays, a note says so, and nothing is lost. Where a page links to the list
// instead of carrying it (partials/graph.html's graph_src), the link is what stays.
//
// Cytoscape is 400 kB, so it is not in the base layout: it is fetched the first time a graph
// scrolls into view, once per page, never on a page without one; so are the positions, ELK's
// graphs/layout/<id>.json (share/design/js/graph/layout.mjs), applied as a preset with ELK's own
// bend points, never through cytoscape-elk. The browser runs no layout engine.
//
// What the reader sees and can do, all of it from the keyboard as well:
//   - cards: the icon of a node's kind, its name, its kind and a status dot; a card is a link,
//     the first click selects it (the panel beside the drawing describes it), the next opens it;
//   - edges in a colour and a line per kind; pointing at a node lights it and its edges and
//     steps the rest back, and so does selecting it;
//   - the drawing opens at a reading scale (READABLE or more), centred on the most connected
//     node; Fit takes in the whole graph, however small that makes it;
//   - placed by its links where the page asks for a network (/map/, /evidence/), otherwise left
//     to right where the frame reads it at full size and top to bottom where that is narrower;
//     a switch walks every arrangement ELK made;
//   - the page keeps a plain wheel and one finger; Ctrl or Cmd with the wheel, two fingers, a
//     drag, the buttons and the keys zoom and pan; maximized, every gesture is the graph's, and
//     Escape restores it;
//   - find a node; point at or focus an edge kind's chip to see that kind alone, hide it with its
//     box; Reset.
// Every colour is a token of the page read back as sRGB (the tokens are OKLCH, which Cytoscape's
// parser rejects), and the theme toggle restyles the drawing in place.
(function () {
  var containers = document.querySelectorAll('[data-graph]');
  if (!containers.length) { return; }

  var root = document.documentElement;
  function media(q) { return Boolean(window.matchMedia && window.matchMedia(q).matches); }
  var reduced = media('(prefers-reduced-motion: reduce)');
  // past this many nodes a transition per element costs more than it shows, and a pan draws
  // a picture of the graph rather than every edge
  var LARGE = 400;
  // The scale a card reads at: the drawing never opens below it. A frame this wide or wider
  // draws the layered graph left to right, a narrower one top to bottom.
  var READABLE = 0.75;
  var WIDE = 768;
  // a finger that moved further than this was scrolling the page, not tapping a card
  var SLOP = 8;
  var SERIES = 8;
  var loading = null;

  function loadCytoscape(src) {
    if (window.cytoscape) { return Promise.resolve(window.cytoscape); }
    if (loading) { return loading; }
    loading = new Promise(function (resolve, reject) {
      var s = document.createElement('script');
      s.src = src;
      s.onload = function () { resolve(window.cytoscape); };
      s.onerror = function () { loading = null; reject(new Error('cytoscape did not load')); };
      document.head.appendChild(s);
    });
    return loading;
  }

  function isDark() { return root.classList.contains(root.dataset.themeClass); }

  // A colour as six-digit sRGB hex, whatever notation the stylesheet declared it in: the browser
  // resolves it and one painted pixel is read back (the oklch fix site/charts.js and gf-graph.js
  // share), so the library is handed a colour it can parse and no colour is written here.
  var probe = document.createElement('span');
  var pixel = document.createElement('canvas');
  pixel.width = pixel.height = 1;
  var paint = pixel.getContext('2d', { willReadFrequently: true });
  function hex(cssColour) {
    if (!paint || !cssColour) { return ''; }
    paint.save();
    paint.clearRect(0, 0, 1, 1);
    paint.fillStyle = cssColour;
    paint.fillRect(0, 0, 1, 1);
    var px = paint.getImageData(0, 0, 1, 1).data;
    paint.restore();
    return '#' + [px[0], px[1], px[2]].map(function (c) { return (c < 16 ? '0' : '') + c.toString(16); }).join('');
  }
  function declared(name) { return Boolean(getComputedStyle(root).getPropertyValue(name).trim()); }
  function resolve(expr) {
    probe.style.color = '';
    probe.style.color = expr;
    if (!probe.style.color) { return ''; }
    document.body.appendChild(probe);
    var resolved = getComputedStyle(probe).color;
    probe.remove();
    return hex(resolved);
  }
  function token(name) { return declared(name) ? resolve('var(' + name + ')') : ''; }
  // `pct` of a colour over a ground token, opaque, resolved by the browser
  function mix(colour, pct, ground) {
    if (!declared(ground)) { return colour; }
    return resolve('color-mix(in oklch, ' + colour + ' ' + pct + '%, var(' + ground + '))') || colour;
  }
  function font(name) {
    return getComputedStyle(root).getPropertyValue(name).trim() || getComputedStyle(document.body).fontFamily;
  }
  function length(name) {
    var raw = getComputedStyle(root).getPropertyValue(name).trim();
    var n = parseFloat(raw);
    if (!isFinite(n)) { return NaN; }
    return /rem$/.test(raw) ? n * parseFloat(getComputedStyle(root).fontSize) : n;
  }
  function motion() {
    if (reduced) { return 0; }
    var raw = getComputedStyle(root).getPropertyValue('--mj-motion-fast').trim();
    var n = parseFloat(raw);
    if (!isFinite(n)) { return 0; }
    return /ms$/.test(raw) ? n : n * 1000;
  }

  // The palette read from the page: the series for kinds, the roles for the frame, the accent
  // for interaction. The fallback is the page's own text colour, never a table.
  function palette() {
    var fallback = hex(getComputedStyle(document.body).color);
    function v(name) { return token(name) || fallback; }
    var p = {
      text: v('--mj-fg'), muted: v('--mj-muted'), line: v('--mj-line'), surface: v('--mj-raised'),
      ground: v('--mj-bg'), accent: v('--mj-accent'), series: [], soft: {}, rim: {}, states: {}
    };
    for (var i = 1; i <= SERIES; i += 1) { p.series.push(token('--mj-series-' + i) || p.muted); }
    // a card's ground: its kind at 10 % over the raised surface; its rim at 55 % over the line
    p.card = function (colour) {
      if (!p.soft[colour]) { p.soft[colour] = mix(colour, 10, '--mj-raised'); }
      return p.soft[colour];
    };
    // an edge at rest: its kind's colour faded into the ground, opaque, so a trunk where ELK merged
    // many edges stays as quiet as one edge (opacity would stack)
    p.faint = {};
    p.quiet = function (colour, pct) {
      var k = colour + pct;
      if (!p.faint[k]) { p.faint[k] = mix(colour, pct, '--mj-bg'); }
      return p.faint[k];
    };
    p.border = function (colour) {
      if (!p.rim[colour]) { p.rim[colour] = mix(colour, 55, '--mj-line'); }
      return p.rim[colour];
    };
    return p;
  }

  function badgeClass(status) { return 'mj-badge--' + String(status).toLowerCase().replace(/[^a-z0-9-]+/g, '-'); }
  // A status is the colour the design files that word under, read from the badge the page would
  // draw for it; a word filed under no status has the muted dot.
  function statusInk(p, host, status) {
    var key = badgeClass(status);
    if (Object.prototype.hasOwnProperty.call(p.states, key)) { return p.states[key]; }
    var badge = document.createElement('span');
    badge.className = 'mj-badge ' + key;
    badge.hidden = true;
    host.appendChild(badge);
    var ink = hex(getComputedStyle(badge).color);
    badge.remove();
    p.states[key] = ink && ink !== p.text ? ink : p.muted;
    return p.states[key];
  }

  // The icon of a node, from the name of its kind: the first rule a kind's name meets wins.
  var ICONS = [
    [/claim|guarantee/, 'M12 3l2.4 1.8 3 .1.9 2.9 2.4 1.8-.9 2.9.9 2.9-2.4 1.8-.9 2.9-3 .1L12 21l-2.4-1.8-3-.1-.9-2.9-2.4-1.8.9-2.9-.9-2.9 2.4-1.8.9-2.9 3-.1L12 3Zm-3 9 2 2 4-4'],
    [/test|proof/, 'M9 3h6M10 3v6l-5 9a2 2 0 0 0 1.7 3h10.6a2 2 0 0 0 1.7-3l-5-9V3M7.5 14h9'],
    [/rule|principle|validator|policy/, 'M12 4v16M6 20h12M5 8h14M5 8l-2.5 6a3 3 0 0 0 5 0L5 8Zm14 0-2.5 6a3 3 0 0 0 5 0L19 8Z'],
    [/command|entry|enforcer/, 'M4 5h16v14H4V5Zm3 4 3 3-3 3m5 0h5'],
    [/module|implementation/, 'M12 3 20 7.5v9L12 21l-8-4.5v-9L12 3Zm0 9v9m0-9L4 7.5m8 4.5 8-4.5'],
    [/artifact|source|file|kind/, 'M7 3h7l5 5v13H7V3Zm7 0v5h5'],
    [/milestone/, 'M5 21V4m0 0h11l-2 4 2 4H5'],
    [/feature/, 'M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8L12 3Z'],
    [/surface/, 'M3 5h18v14H3V5Zm0 4h18'],
    [/capability/, 'M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6Zm0-6v3m0 12v3M3 12h3m12 0h3M5.6 5.6l2.1 2.1m8.6 8.6 2.1 2.1M5.6 18.4l2.1-2.1m8.6-8.6 2.1-2.1'],
    [/moment/, 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18Zm0 4v5l3 2']
  ];
  var DOT = 'M12 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10Z';
  function iconOf(kind) {
    var k = String(kind || '').toLowerCase();
    for (var i = 0; i < ICONS.length; i += 1) { if (ICONS[i][0].test(k)) { return ICONS[i][1]; } }
    return DOT;
  }
  function svg(body) { return 'data:image/svg+xml;utf8,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">' + body + '</svg>'); }
  function iconImage(kind, colour) {
    return svg('<path d="' + iconOf(kind) + '" fill="none" stroke="' + colour + '" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>');
  }
  function dotImage(colour, ring) { return svg('<circle cx="12" cy="12" r="9" fill="' + colour + '" stroke="' + ring + '" stroke-width="4"/>'); }
  // the thin bar of the kind's colour down a card's left side
  function accentImage(colour) {
    return 'data:image/svg+xml;utf8,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 3 24" preserveAspectRatio="none"><rect width="3" height="24" fill="' + colour + '"/></svg>');
  }
  // the noun under a card's name: a line of muted text the label (one weight) cannot carry
  function nounImage(text, w, colour, family, size) {
    return 'data:image/svg+xml;utf8,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="' + w + '" height="14" viewBox="0 0 ' + w + ' 14">' +
      '<text x="0" y="11" fill="' + colour + '" font-family="' + esc(family) + '" font-size="' + size + '">' + esc(text) + '</text></svg>');
  }
  // a name too long for its card is cut; the panel, the list and the title carry it whole
  function cut(s, n) { s = String(s); return s.length > n ? s.slice(0, n - 1) + '\u2026' : s; }

  // Cytoscape's segment weights and distances for ELK's bend points, relative to the line
  // between the edge's two ends (gf-graph.js's segments()).
  function segments(s, t, points) {
    var dx = t[0] - s[0], dy = t[1] - s[1];
    var len2 = dx * dx + dy * dy || 1, len = Math.sqrt(len2);
    var weights = [], distances = [];
    points.forEach(function (q) {
      weights.push(((q[0] - s[0]) * dx + (q[1] - s[1]) * dy) / len2);
      distances.push(((q[1] - s[1]) * dx - (q[0] - s[0]) * dy) / len);
    });
    return { weights: weights, distances: distances };
  }
  // where a node's centre stands, and where an edge leaves and meets its nodes, in one arrangement
  function centre(at, id) { var b = at.nodes[id]; return [b.x + b.w / 2, b.y + b.h / 2]; }
  function geometry(at, e) {
    var pts = at.edges[e.id];
    var s = pts[0], t = pts[pts.length - 1], a = centre(at, e.source), b = centre(at, e.target);
    var bends = pts.slice(1, -1), seg = segments(s, t, bends);
    return {
      bent: bends.length > 0, weights: seg.weights, distances: seg.distances,
      se: (s[0] - a[0]) + 'px ' + (s[1] - a[1]) + 'px', te: (t[0] - b[0]) + 'px ' + (t[1] - b[1]) + 'px'
    };
  }

  function stylesheet(p, view, large) {
    var sans = font('--font-sans'), mono = font('--font-mono');
    var corner = length('--radius-md');
    var label = length('--text-label') || 11;
    function stroke(w) { return function () { return w * view.k; }; }
    var t = large ? 0 : motion();
    function eased(style) {
      style['transition-property'] = 'opacity, border-color, border-width, underlay-opacity, line-color, width';
      style['transition-duration'] = t;
      return style;
    }
    function ink(n) { return p.series[n.data('slot') - 1]; }
    // a card: a neutral surface, the kind's colour only in its left bar and its icon, the name in
    // bold, the noun under it and a status dot where the data has one (homenet's "The network, live")
    var meta = length('--text-meta') || 10;
    function images(n) {
      var list = [accentImage(ink(n)), iconImage(n.data('kind'), ink(n)), nounImage(n.data('noun'), n.data('w') - 76, p.muted, sans, meta)];
      if (n.data('status')) { list.push(dotImage(n.data('dot'), p.surface)); }
      return list;
    }
    function each(n, list) { return n.data('status') ? list : list.slice(0, 3); }
    function kindInk(e) { return p.series[e.data('slot') - 1]; }
    function quiet(e) { return p.quiet(kindInk(e), e.data('kind') === 'uses' || e.data('kind') === 'depends_on' ? 16 : 26); }
    return [
      { selector: 'node', style: eased({
        'shape': 'round-rectangle', 'corner-radius': isFinite(corner) ? corner : 'auto',
        'width': 'data(w)', 'height': 'data(h)',
        'background-color': p.surface,
        'border-width': stroke(1), 'border-color': p.line,
        'label': 'data(text)', 'color': p.text, 'font-family': sans, 'font-size': label + 1, 'font-weight': 700,
        // one line: a name is cut to what the card holds (cut()), never wrapped over its noun
        'text-wrap': 'none', 'text-max-width': function (n) { return (n.data('w') - 76) + 'px'; },
        // the name stands left aligned above the noun, after the icon: a label set to the right of
        // the card starts at its right side, and is pulled back to 48 px from its left
        'text-halign': 'right', 'text-valign': 'center', 'text-justification': 'left',
        'text-margin-x': function (n) { return 48 - n.data('w'); }, 'text-margin-y': -7,
        'min-zoomed-font-size': 6,
        'background-image': images, 'background-clip': 'none', 'background-image-containment': 'over',
        'background-fit': 'none',
        'background-width': function (n) { return each(n, ['3px', 20, n.data('w') - 76, 10]); },
        'background-height': function (n) { return each(n, [n.data('h') + 'px', 20, 14, 10]); },
        'background-position-x': function (n) { return each(n, ['0px', '12px', '48px', (n.data('w') - 18) + 'px']); },
        'background-position-y': function (n) { return each(n, ['0px', '50%', (n.data('h') / 2 + 1) + 'px', '50%']); },
        'underlay-color': p.accent, 'underlay-opacity': 0, 'underlay-padding': stroke(5),
        'underlay-shape': 'round-rectangle'
      }) },
      // at rest an edge is a quiet line of its kind's colour, under the cards; a card's own edges
      // light up at full colour when it is pointed at, focused or selected
      { selector: 'edge', style: eased({
        'width': stroke(1), 'line-color': quiet, 'target-arrow-color': quiet,
        'target-arrow-shape': 'triangle', 'arrow-scale': 0.7,
        'curve-style': 'straight', 'source-endpoint': 'data(se)', 'target-endpoint': 'data(te)',
        'font-family': mono, 'font-size': meta, 'color': p.text,
        'text-background-color': p.ground, 'text-background-opacity': 0.9, 'text-background-padding': 2,
        'text-background-shape': 'roundrectangle', 'min-zoomed-font-size': 6, 'z-index': 0
      }) },
      { selector: 'edge[?bent]', style: {
        'curve-style': 'segments', 'edge-distances': 'endpoints',
        'segment-weights': 'data(weights)', 'segment-distances': 'data(distances)', 'segment-radius': 6
      } },
      // a relation keeps the encoding that is not its colour: a dash, a dot
      { selector: 'edge[kind = "uses"], edge[kind = "depends_on"]', style: { 'line-style': 'dashed', 'line-dash-pattern': [6, 4] } },
      { selector: 'edge[kind = "satisfied"], edge[kind = "merged"]', style: { 'line-style': 'dotted' } },
      { selector: 'edge[?off]', style: { 'display': 'none' } },
      { selector: 'node[?match]', style: { 'border-color': p.accent, 'border-width': stroke(2) } },
      { selector: 'node[?dimmed], node[?faded]', style: { 'opacity': 0.3, 'text-opacity': 0.4 } },
      { selector: 'edge[?dimmed], edge[?faded]', style: { 'opacity': 0.35 } },
      { selector: 'node[?pointed]', style: { 'underlay-opacity': 0.12, 'border-color': p.accent } },
      // an edge with a card in view is drawn at its kind's full colour; one between two cards out
      // of view stays quiet, so lines running off the frame do not outweigh what is in it
      { selector: 'edge[?near]', style: { 'line-color': kindInk, 'target-arrow-color': kindInk } },
      { selector: 'edge[?hot], edge[?focus]', style: {
        'opacity': 1, 'width': stroke(2), 'line-color': kindInk, 'target-arrow-color': kindInk,
        // the kind, on a lit edge only, along its line: an edge sits under every card, and so
        // does its label, which no card is ever drawn under
        'label': 'data(kind)', 'text-rotation': 'autorotate', 'z-index': 2
      } },
      { selector: 'node[?sel]', style: {
        'opacity': 1, 'text-opacity': 1, 'border-width': stroke(2), 'border-color': p.accent, 'underlay-opacity': 0.18
      } }
    ];
  }

  function json(url) {
    if (!url || !window.fetch) { return Promise.reject(new Error('nothing to fetch')); }
    return fetch(url).then(function (r) {
      if (!r.ok) { throw new Error(url + ' answered ' + r.status); }
      return r.json();
    });
  }
  // The data is the page's own <script type="application/json"> when it carries one, and the
  // published JSON named by data-graph-src when it does not.
  function graphData(el) {
    var payload = document.getElementById(el.getAttribute('data-graph'));
    if (payload) {
      try { return Promise.resolve(JSON.parse(payload.textContent)); } catch (e) { return Promise.reject(e); }
    }
    return json(el.getAttribute('data-graph-src'));
  }

  function mount(el, cytoscape, data, layout) {
    var canvas = el.querySelector('[data-graph-canvas]');
    if (!canvas || !data || !data.nodes || !data.nodes.length || !layout || !layout.right) {
      throw new Error('the graph has nothing to draw');
    }
    var id = (el.getAttribute('data-graph') || 'graph').replace(/-data$/, '');
    var base = (el.getAttribute('data-graph-base') || '').replace(/\/$/, '');
    var detail = el.querySelector('[data-graph-detail]');
    var empty = detail ? detail.innerHTML : '';
    var frame = el.querySelector('[data-graph-frame]') || el;
    var hint = el.querySelector('[data-graph-hint]');
    var dirButton = el.querySelector('[data-graph-dir]');
    var maxButton = el.querySelector('[data-graph-max]');

    // the nodes the layout placed, the edges between them once each, a series slot per kind of
    // node (the page's order of kinds first) and per kind of edge (the order the page lists them)
    var nodes = data.nodes.filter(function (n) { return layout.right.nodes[n.id]; });
    var have = {};
    nodes.forEach(function (n) { have[n.id] = true; });
    var seen = {}, edges = [];
    (data.edges || []).forEach(function (e) {
      var key = e.source + '|' + e.target + '|' + e.kind;
      if (!have[e.source] || !have[e.target] || seen[key] || !layout.right.edges[key]) { return; }
      seen[key] = true;
      edges.push({ id: key, source: e.source, target: e.target, kind: e.kind });
    });
    function order(list) { var out = []; list.forEach(function (k) { if (out.indexOf(k) === -1) { out.push(k); } }); return out; }
    var nodeKinds = order((layout.order || []).concat(nodes.map(function (n) { return n.kind; })));
    var edgeKinds = order(Object.keys(data.edge_kinds || {}).concat(edges.map(function (e) { return e.kind; })));
    function slot(list, kind) { return (list.indexOf(kind) % SERIES) + 1; }

    var p = palette();
    var theme = isDark();
    var view = { k: 1 };
    var large = nodes.length > LARGE;
    var forced = '';
    // the arrangements ELK made for this figure, in the order the switch walks them
    var NAMES = { network: 'Network', right: 'Left to right', down: 'Top to bottom' };
    // the layered drawing first (homenet's "Tree"), the network second
    var ways = ['right', 'down', 'network'].filter(function (k) { return layout[k]; });
    // The frame-sized window, at scale z, of one arrangement that holds the most whole cards, the
    // earliest in the flow (top, then left) among equals: every card's padded top-left corner is
    // a candidate corner. Model coordinates are the arrangement's own.
    function window_(arr, z) {
      var cw = canvas.clientWidth || 320, ch = canvas.clientHeight || 320;
      var pad = 16 / z, w = cw / z, h = ch / z;
      var boxes = nodes.map(function (n) { var b = arr.nodes[n.id]; return { x1: b.x, y1: b.y, x2: b.x + b.w, y2: b.y + b.h }; });
      var best = null;
      boxes.forEach(function (c) {
        var x = c.x1 - pad, y = c.y1 - pad, held = [];
        boxes.forEach(function (b) { if (b.x1 >= x && b.y1 >= y && b.x2 <= x + w && b.y2 <= y + h) { held.push(b); } });
        if (!best || held.length > best.held.length || (held.length === best.held.length && (y < best.y - 1 || (Math.abs(y - best.y) <= 1 && x < best.x)))) {
          best = { x: x, y: y, held: held };
        }
      });
      return best || { x: 0, y: 0, held: [] };
    }
    // The opening window of a layered drawing starts where its flow starts: at the left side of
    // left to right, the top of top to bottom, so the first band is on screen and no edge arrives
    // from outside the frame. Across the flow it takes the offset that holds the most cards.
    function anchored(arr, z, along) {
      var cw = canvas.clientWidth || 320, ch = canvas.clientHeight || 320;
      var pad = 16 / z, w = cw / z, h = ch / z;
      var boxes = nodes.map(function (n) { var b = arr.nodes[n.id]; return { x1: b.x, y1: b.y, x2: b.x + b.w, y2: b.y + b.h }; });
      var flow = along === 'x' ? 'x1' : 'y1', cross = along === 'x' ? 'y1' : 'x1';
      var start = Math.min.apply(null, boxes.map(function (b) { return b[flow]; }));
      var best = null;
      boxes.forEach(function (c) {
        var x = along === 'x' ? start - pad : c.x1 - pad, y = along === 'x' ? c.y1 - pad : start - pad, held = [];
        boxes.forEach(function (b) { if (b.x1 >= x && b.y1 >= y && b.x2 <= x + w && b.y2 <= y + h) { held.push(b); } });
        if (!best || held.length > best.held.length || (held.length === best.held.length && c[cross] < best.at)) {
          best = { x: x, y: y, held: held, at: c[cross], along: along };
        }
      });
      return best || window_(arr, z);
    }
    // The layered drawing that opens fuller: of left to right and top to bottom, the one whose
    // fullest frame-sized window at READABLE holds more whole cards; on a tie, left to right on a
    // wide frame and top to bottom on a narrow one.
    // How many whole cards an opening holds at least: 12 on a wide frame, 5 on a narrow one, or
    // every card when there are fewer
    function enough() { return Math.min((canvas.clientWidth || 320) >= WIDE ? 12 : 5, nodes.length); }
    // The opening window of an arrangement (the owner's decision of 2026-12-18): a layered drawing
    // opens at the start of its flow when that window holds enough() cards; where the start is
    // sparse (a first band of a few cards spread to meet their edges), it opens on the fullest
    // window anywhere instead, and a network always does. `anchored` says which it was.
    function opening(arr, way, z) {
      if (way !== 'network') {
        var a = anchored(arr, z, way === 'right' ? 'x' : 'y');
        if (a.held.length >= enough()) { return a; }
      }
      var f = window_(arr, z);
      f.along = '';
      return f;
    }
    function choose() {
      if (forced) { return forced; }
      var wide = (canvas.clientWidth || 320) >= WIDE;
      if (!layout.down) { return 'right'; }
      var r = opening(layout.right, 'right', READABLE).held.length, d = opening(layout.down, 'down', READABLE).held.length;
      return r > d || (r === d && wide) ? 'right' : 'down';
    }
    var dir = choose();
    var at = layout[dir];

    var elements = nodes.map(function (n) {
      var b = at.nodes[n.id];
      return {
        group: 'nodes', position: { x: b.x + b.w / 2, y: b.y + b.h / 2 },
        data: {
          id: n.id, label: n.label, kind: n.kind, status: n.status || '', summary: n.summary, note: n.note,
          route: n.route, external: n.external, w: b.w, h: b.h, slot: slot(nodeKinds, n.kind),
          text: cut(n.label, 20), noun: cut(n.kind + (n.status ? ' \u00b7 ' + n.status : ''), 30),
          dot: n.status ? statusInk(p, el, n.status) : ''
        }
      };
    }).concat(edges.map(function (e) {
      var g = geometry(at, e);
      return { group: 'edges', data: { id: e.id, source: e.source, target: e.target, kind: e.kind, slot: slot(edgeKinds, e.kind),
        bent: g.bent, weights: g.weights, distances: g.distances, se: g.se, te: g.te } };
    }));

    var cy = cytoscape({
      container: canvas, elements: elements, style: stylesheet(p, view, large), layout: { name: 'preset' },
      // the selection is the viewer's own (a node's sel flag), set only by a tap that was a tap:
      // Cytoscape's would select under a finger that was scrolling the page
      minZoom: 0.05, maxZoom: 3, autoungrabify: true, autounselectify: true, boxSelectionEnabled: false,
      // the page keeps the wheel and one finger; the gestures below are the graph's
      userZoomingEnabled: false, userPanningEnabled: false,
      hideEdgesOnViewport: large, textureOnViewport: large
    });
    // kept out of any framework's reactivity: a proxied instance is never the one events carry
    cy.__v_skip = true;

    // ------------------------------------------------------------ the view
    var home = true;      // at the opening view until the reader moves it
    var opened = 0, filled = 0, start = false;
    var FLOOR = 0.15;
    function floor() {
      var bb = cy.elements().boundingBox(), pad = 16;
      var need = Math.min((cy.width() - 2 * pad) / bb.w, (cy.height() - 2 * pad) / bb.h);
      cy.minZoom(isFinite(need) && need > 0 ? Math.min(FLOOR, need * 0.95) : FLOOR);
    }
    function to(target, animated) {
      var t = animated ? motion() * 2 : 0;
      cy.stop(true, true);
      if (t) { cy.animate(target, { duration: t, easing: 'ease-out-cubic' }); } else { cy.viewport(target); }
    }
    function framing(eles, padding, closest) {
      var bb = eles.boundingBox();
      var z = Math.min((cy.width() - 2 * padding) / bb.w, (cy.height() - 2 * padding) / bb.h);
      z = Math.max(cy.minZoom(), Math.min(closest, cy.maxZoom(), isFinite(z) ? z : closest));
      return { zoom: z, pan: { x: (cy.width() - z * (bb.x1 + bb.x2)) / 2, y: (cy.height() - z * (bb.y1 + bb.y2)) / 2 } };
    }
    function centreOn(node, z) {
      var q = node.position();
      return { zoom: z, pan: { x: cy.width() / 2 - q.x * z, y: cy.height() / 2 - q.y * z } };
    }
    // Where a graph too big to read whole opens: the frame-sized window, at scale z, that holds
    // the most whole cards, the earliest in the flow (top, then left) among equals, framed on
    // the cards it holds. Every card's top-left corner, padded, is a candidate corner.
    function fullest(z) {
      var best = opening(at, dir, z);
      if (!best || !best.held.length) { return framing(cy.elements(), 16, READABLE); }
      var x1 = Infinity, y1 = Infinity, x2 = -Infinity, y2 = -Infinity;
      best.held.forEach(function (b) { x1 = Math.min(x1, b.x1); y1 = Math.min(y1, b.y1); x2 = Math.max(x2, b.x2); y2 = Math.max(y2, b.y2); });
      // Within the room the held cards leave, the window slides to where the least of it is empty:
      // a 12 by 12 grid over it, a cell inked by a card or by an edge's route
      var w = cy.width() / z, h = cy.height() / z, pad = 16 / z;
      var lines = [];
      Object.keys(at.edges).forEach(function (k) {
        if (cy.getElementById(k).data('off')) { return; }
        var pts = at.edges[k];
        for (var i = 1; i < pts.length; i += 1) { lines.push([pts[i - 1], pts[i]]); }
      });
      var boxes = nodes.map(function (n) { var b = at.nodes[n.id]; return [b.x, b.y, b.x + b.w, b.y + b.h]; });
      function empty(wx, wy) {
        var cw = w / 12, ch = h / 12, ink = {};
        function mark(ax, ay, bx, by) {
          var i0 = Math.max(0, Math.floor((Math.min(ax, bx) - wx) / cw)), i1 = Math.min(11, Math.floor((Math.max(ax, bx) - wx) / cw));
          var j0 = Math.max(0, Math.floor((Math.min(ay, by) - wy) / ch)), j1 = Math.min(11, Math.floor((Math.max(ay, by) - wy) / ch));
          for (var i = i0; i <= i1; i += 1) { for (var j = j0; j <= j1; j += 1) { ink[i * 12 + j] = true; } }
        }
        boxes.forEach(function (b) { if (b[2] > wx && b[0] < wx + w && b[3] > wy && b[1] < wy + h) { mark(b[0], b[1], b[2], b[3]); } });
        // a route is orthogonal: a segment's box is the segment
        lines.forEach(function (l) {
          var a = l[0], b = l[1];
          if (Math.max(a[0], b[0]) > wx && Math.min(a[0], b[0]) < wx + w && Math.max(a[1], b[1]) > wy && Math.min(a[1], b[1]) < wy + h) { mark(a[0], a[1], b[0], b[1]); }
        });
        return 144 - Object.keys(ink).length;
      }
      var sx0 = x2 + pad - w, sx1 = x1 - pad, sy0 = y2 + pad - h, sy1 = y1 - pad;
      // an anchored window keeps its start along the flow and slides only across it
      if (best.along === 'x') { sx0 = sx1 = best.x; } else if (best.along === 'y') { sy0 = sy1 = best.y; }
      var place = { x: best.along === 'x' ? best.x : (x1 + x2 - w) / 2, y: best.along === 'y' ? best.y : (y1 + y2 - h) / 2 };
      var least = empty(place.x, place.y);
      for (var a = 0; a <= 8; a += 1) {
        for (var b = 0; b <= 8; b += 1) {
          var wx = sx0 + (sx1 - sx0) * a / 8, wy = sy0 + (sy1 - sy0) * b / 8;
          var e = empty(wx, wy);
          if (e < least) { least = e; place = { x: wx, y: wy }; }
        }
      }
      return { zoom: z, pan: { x: -place.x * z, y: -place.y * z } };
    }
    // The opening view: the whole graph when it reads at READABLE or closer, and otherwise
    // READABLE itself on the fullest window of cards. Fit is one click away.
    function open(animated) {
      floor();
      var whole = framing(cy.elements(), 16, 1);
      var target = whole.zoom >= READABLE ? whole : fullest(READABLE);
      // how many whole cards the opening window was chosen to hold, for the interaction spec
      var o = whole.zoom >= READABLE ? null : opening(at, dir, READABLE);
      filled = o ? o.held.length : nodes.length;
      start = Boolean(o && o.along);
      to(target, animated);
      opened = target.zoom;
      home = true;
      el.setAttribute('data-graph-dir', dir);
      el.setAttribute('data-graph-scale', opened.toFixed(2));
    }
    function fit(animated) {
      floor();
      to(framing(cy.elements(), 16, 1.5), animated);
      home = false;
    }
    function zoomAt(factor, point) {
      cy.stop(true, true);
      var level = Math.max(cy.minZoom(), Math.min(cy.maxZoom(), cy.zoom() * factor));
      cy.zoom({ level: level, renderedPosition: point || { x: cy.width() / 2, y: cy.height() / 2 } });
      home = false;
    }
    function pan(dx, dy) { cy.panBy({ x: dx, y: dy }); home = false; }

    // strokes keep their weight however far out the reader stands
    var restyle = 0;
    function scale() {
      restyle = 0;
      var k = Math.max(1, 0.6 / cy.zoom());
      if (Math.abs(k - view.k) < view.k / 10) { return; }
      view.k = k;
      cy.style().update();
    }
    cy.on('zoom', function () { clearTimeout(restyle); restyle = setTimeout(scale, 120); });
    // which edges have a card in view, again once the view settles
    var nearing = 0;
    function near() {
      nearing = 0;
      var ext = cy.extent();
      function inView(n) {
        var b = n.boundingBox({ includeLabels: false });
        return b.x2 > ext.x1 && b.x1 < ext.x2 && b.y2 > ext.y1 && b.y1 < ext.y2;
      }
      var seen = {};
      cy.nodes().forEach(function (n) { seen[n.id()] = inView(n); });
      cy.batch(function () {
        cy.edges().forEach(function (e) {
          var on = Boolean(seen[e.data('source')] || seen[e.data('target')]);
          if (Boolean(e.data('near')) !== on) { e.data('near', on); }
        });
      });
    }
    cy.on('viewport', function () { clearTimeout(nearing); nearing = setTimeout(near, 150); });

    // the other orientation, or the one the frame's width chooses: every node moves to ELK's
    // place for it, every edge takes ELK's route, the selection and the state stay
    function arrange(next) {
      dir = next;
      at = layout[dir];
      cy.batch(function () {
        cy.nodes().forEach(function (n) { var b = at.nodes[n.id()]; n.position({ x: b.x + b.w / 2, y: b.y + b.h / 2 }); });
        cy.edges().forEach(function (e) { e.data(geometry(at, e.data())); });
      });
      if (dirButton) {
        var next = ways[(ways.indexOf(dir) + 1) % ways.length];
        dirButton.textContent = NAMES[dir];
        dirButton.setAttribute('aria-label', 'Drawn as: ' + NAMES[dir] + '. Draw it ' + NAMES[next].toLowerCase());
        dirButton.title = 'Draw it ' + NAMES[next].toLowerCase();
      }
    }
    if (dirButton && ways.length < 2) { dirButton.remove(); dirButton = null; }
    if (dirButton) {
      dirButton.addEventListener('click', function () {
        forced = ways[(ways.indexOf(dir) + 1) % ways.length];
        arrange(forced);
        open(false);
      });
    }
    arrange(dir);
    open(false);
    near();
    scale();
    if (window.ResizeObserver) {
      new ResizeObserver(function () {
        cy.resize();
        var next = choose();
        if (next !== dir) { arrange(next); open(false); return; }
        floor();
        if (home) { open(false); }
      }).observe(canvas);
    }

    function href(d) { return d.external ? d.route : base + d.route; }
    function marks(d) {
      return '<span class="mj-tag">' + esc(d.kind) + '</span>' +
        (d.status ? '<span class="mj-badge ' + badgeClass(d.status) + '"><span class="mj-badge-dot"></span>' + esc(d.status) + '</span>' : '');
    }
    function describe(node) {
      if (!detail) { return; }
      var d = node.data();
      var parts = ['<p class="font-mono text-sm font-medium text-heading break-words">' + esc(d.label) + '</p>'];
      parts.push('<p class="mt-2 flex flex-wrap items-center gap-1.5">' + marks(d) + '</p>');
      if (d.summary) { parts.push('<p class="mt-3 text-sm text-body">' + esc(d.summary) + '</p>'); }
      if (d.note) { parts.push('<p class="mt-2 text-sm text-body">' + esc(d.note) + '</p>'); }
      var out = node.outgoers('edge'), inc = node.incomers('edge');
      if (out.length || inc.length) {
        parts.push('<ul class="mt-3 space-y-1 border-t border-default pt-3 text-xs text-body-subtle">');
        out.forEach(function (e) { parts.push('<li><span class="font-mono text-heading">' + esc(e.data('kind')) + '</span> → ' + esc(e.target().data('label')) + '</li>'); });
        inc.forEach(function (e) { parts.push('<li>' + esc(e.source().data('label')) + ' <span class="font-mono text-heading">' + esc(e.data('kind')) + '</span> → this</li>'); });
        parts.push('</ul>');
      }
      if (d.route) { parts.push('<a class="mt-3 inline-block text-sm font-medium text-fg-brand underline" href="' + esc(href(d)) + '">Open the page for this</a>'); }
      detail.innerHTML = parts.join('');
    }

    // A state flag is set false, never removed: Cytoscape's removeData() does not restyle.
    var held = null;
    function clearFocus() {
      held = null;
      cy.nodes().data('sel', false);
      cy.elements().data({ dimmed: false, focus: false });
      if (detail) { detail.innerHTML = empty; }
    }
    function focus(node) {
      var keep = node.closedNeighborhood();
      held = node.id();
      cy.batch(function () {
        cy.elements().data({ focus: false, match: false, dimmed: true, hot: false, faded: false, sel: false });
        node.data('sel', true);
        keep.data('dimmed', false);
        node.connectedEdges().data('focus', true);
      });
      // a selection ends a search: the query and its count go with the matches it lit
      clearTimeout(timer);
      if (search) { search.value = ''; }
      if (count) { count.textContent = ''; }
      describe(node);
    }
    // a selection the reader can see and read: brought in when out of view or too far out
    function bring(node) {
      var e = cy.extent(), b = node.boundingBox();
      var inside = b.x1 >= e.x1 && b.x2 <= e.x2 && b.y1 >= e.y1 && b.y2 <= e.y2;
      if (inside && cy.zoom() >= READABLE) { return; }
      to(centreOn(node, Math.max(cy.zoom(), READABLE)), true);
      home = false;
    }
    function pick(node) { focus(node); bring(node); }

    // ------------------------------------------------------------ the pointer
    cy.on('mouseover', 'node', function (evt) {
      if (!canvas.matches(':hover')) { return; }
      var node = evt.target;
      canvas.style.cursor = 'pointer';
      cy.batch(function () {
        node.data('pointed', true);
        if (!held) {
          cy.elements().data('faded', true);
          node.closedNeighborhood().data('faded', false);
          node.connectedEdges().data('hot', true);
        }
      });
    });
    function unpoint() {
      canvas.style.cursor = '';
      cy.batch(function () { cy.elements().data({ pointed: false, hot: false, faded: false }); });
    }
    cy.on('mouseout', 'node', unpoint);
    canvas.addEventListener('mouseleave', unpoint);

    // A card is a link: the first click selects it, a click on the selected card opens its page.
    // A tap at the end of a finger that scrolled the page, or a drag that panned, is no tap.
    var moved = false;
    cy.on('tap', 'node', function (evt) {
      if (moved) { return; }
      var node = evt.target;
      if (held === node.id() && node.data('route')) { window.location.href = href(node.data()); return; }
      focus(node);
      if (document.activeElement !== canvas) { canvas.focus({ preventScroll: true }); }
    });
    cy.on('tap', function (evt) { if (evt.target === cy && !moved) { clearSearch(); clearFocus(); } });

    // ------------------------------------------------------------ filters and the legend
    el.querySelectorAll('[data-graph-filter]').forEach(function (input) {
      input.addEventListener('change', function () {
        var off = [];
        el.querySelectorAll('[data-graph-filter]').forEach(function (i) { if (!i.checked) { off.push(i.getAttribute('data-graph-filter')); } });
        cy.batch(function () { cy.edges().forEach(function (e) { e.data('off', off.indexOf(e.data('kind')) !== -1); }); });
      });
    });
    el.querySelectorAll('.mj-graph-kind').forEach(function (chip) {
      var input = chip.querySelector('[data-graph-filter]');
      if (!input) { return; }
      var kind = input.getAttribute('data-graph-filter');
      function preview() {
        if (!input.checked || held) { return; }
        cy.batch(function () { cy.edges().forEach(function (e) { e.data('faded', e.data('kind') !== kind); }); });
      }
      function restore() { cy.batch(function () { cy.edges().data('faded', false); }); }
      chip.addEventListener('pointerenter', preview);
      chip.addEventListener('pointerleave', restore);
      chip.addEventListener('focusin', preview);
      chip.addEventListener('focusout', restore);
    });

    // ------------------------------------------------------------ find a node
    var search = el.querySelector('[data-graph-search]');
    var count = el.querySelector('[data-graph-count]');
    var timer = 0;
    function clearSearch() {
      clearTimeout(timer);
      if (search) { search.value = ''; }
      if (count) { count.textContent = ''; }
      if (held) { focus(cy.getElementById(held)); return; }
      cy.batch(function () { cy.elements().data({ dimmed: false, match: false }); });
    }
    function find(move) {
      var q = search ? search.value.trim().toLowerCase() : '';
      if (!q) { clearSearch(); return cy.collection(); }
      var hits = cy.nodes().filter(function (n) {
        var d = n.data();
        return [d.label, d.kind, d.summary].some(function (s) { return s != null && String(s).toLowerCase().indexOf(q) !== -1; });
      });
      held = null;
      cy.batch(function () {
        cy.elements().data({ focus: false, match: false, dimmed: true, sel: false });
        hits.data({ dimmed: false, match: true });
      });
      if (detail) { detail.innerHTML = empty; }
      if (count) { count.textContent = hits.length ? hits.length + ' of ' + cy.nodes().length : 'Nothing matches'; }
      if (hits.length && move !== false) { to(framing(hits, 32, 1), true); home = false; }
      return hits;
    }
    if (search) {
      search.addEventListener('input', function () { clearTimeout(timer); timer = setTimeout(find, 120); });
      search.addEventListener('keydown', function (ev) {
        if (ev.key === 'Escape') { ev.preventDefault(); clearSearch(); }
        else if (ev.key === 'Enter') {
          ev.preventDefault();
          clearTimeout(timer);
          var hits = find(false);
          if (hits.length) { pick(hits[0]); canvas.focus({ preventScroll: true }); }
        }
      });
    }

    // ------------------------------------------------------------ zoom, fit, reset
    el.querySelectorAll('[data-graph-zoom]').forEach(function (b) {
      b.addEventListener('click', function () { zoomAt(b.getAttribute('data-graph-zoom') === 'out' ? 0.8 : 1.25); });
    });
    var fitButton = el.querySelector('[data-graph-fit]');
    if (fitButton) { fitButton.addEventListener('click', function () { fit(true); }); }
    var reset = el.querySelector('[data-graph-reset]');
    if (reset) {
      reset.addEventListener('click', function () {
        clearTimeout(timer);
        if (search) { search.value = ''; }
        if (count) { count.textContent = ''; }
        cy.elements().data('match', false);
        clearFocus();
        open(true);
      });
    }
    // the list and the drawing are one graph: a name in the list selects its node
    el.querySelectorAll('[data-graph-node]').forEach(function (a) {
      a.addEventListener('click', function (ev) {
        var n = cy.getElementById(a.getAttribute('data-graph-node'));
        if (!n || !n.length) { return; }
        ev.preventDefault();
        pick(n);
        canvas.scrollIntoView({ block: 'nearest', behavior: reduced ? 'auto' : 'smooth' });
      });
    });

    // ------------------------------------------------------------ maximize
    // The frame fills the viewport, every gesture becomes the graph's, and Escape (or the button
    // again) restores it. ?max=<id> in the address opens the page maximized.
    var max = false;
    function maximize(on) {
      max = on;
      frame.style.cssText = on ? 'position:fixed;inset:0;z-index:60;overflow:auto;border-radius:0;background:var(--mj-bg)' : '';
      if (on) { frame.setAttribute('data-graph-maximized', ''); } else { frame.removeAttribute('data-graph-maximized'); }
      document.body.classList.toggle('overflow-hidden', on);
      canvas.style.height = '';
      if (on) { canvas.style.height = Math.max(240, window.innerHeight - canvas.getBoundingClientRect().top) + 'px'; }
      canvas.style.touchAction = on ? 'none' : '';
      cy.userPanningEnabled(on);
      if (maxButton) { maxButton.setAttribute('aria-pressed', String(on)); }
      var url = new URL(window.location.href);
      if (on) { url.searchParams.set('max', id); } else if (url.searchParams.get('max') === id) { url.searchParams.delete('max'); }
      window.history.replaceState(window.history.state, '', url);
      cy.resize();
      if (home) { open(false); } else { floor(); }
    }
    if (maxButton) { maxButton.addEventListener('click', function () { maximize(!max); }); }
    document.addEventListener('keydown', function (ev) { if (ev.key === 'Escape' && max) { ev.preventDefault(); maximize(false); } });

    // ------------------------------------------------------------ gestures, the map convention
    // A plain wheel scrolls the page and says how to zoom; Ctrl or Cmd with the wheel, and a
    // trackpad pinch (a wheel with ctrlKey), zoom at the pointer. Maximized, the wheel zooms.
    var hintTimer = 0;
    el.addEventListener('wheel', function (ev) {
      if (!canvas.contains(ev.target)) { return; }
      ev.stopPropagation();
      if (!(ev.ctrlKey || ev.metaKey || max)) {
        if (hint) {
          hint.hidden = false;
          clearTimeout(hintTimer);
          hintTimer = setTimeout(function () { hint.hidden = true; }, 1400);
        }
        return;
      }
      ev.preventDefault();
      var r = canvas.getBoundingClientRect();
      zoomAt(Math.exp(-ev.deltaY / 300), { x: ev.clientX - r.left, y: ev.clientY - r.top });
    }, { capture: true, passive: false });
    // Two fingers pinch and pan. One finger is the page's (touch-pan-y) unless maximized: its
    // move is kept from Cytoscape, which would otherwise hold the page still under a card, and a
    // finger that moved past SLOP lifts as no tap.
    var pinch = null, start = null;
    function touch(ev) {
      var t = ev.touches;
      if (ev.type === 'touchstart') { moved = false; start = t.length === 1 ? { x: t[0].clientX, y: t[0].clientY } : null; }
      if (t.length === 1 && ev.type === 'touchmove') {
        if (start && Math.hypot(t[0].clientX - start.x, t[0].clientY - start.y) > SLOP) { moved = true; }
        if (!max) { ev.stopPropagation(); }
        return;
      }
      if (t.length !== 2) { pinch = null; return; }
      ev.preventDefault();
      moved = true;
      var r = canvas.getBoundingClientRect();
      var mid = { x: (t[0].clientX + t[1].clientX) / 2 - r.left, y: (t[0].clientY + t[1].clientY) / 2 - r.top };
      var dist = Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY);
      if (ev.type === 'touchmove' && pinch) {
        pan(mid.x - pinch.mid.x, mid.y - pinch.mid.y);
        zoomAt(dist / pinch.dist, mid);
      }
      pinch = { mid: mid, dist: dist };
    }
    ['touchstart', 'touchmove', 'touchend'].forEach(function (type) { canvas.addEventListener(type, touch, { passive: false }); });
    // a mouse or pen drag pans, and a drag that moved past SLOP is no click; a touch is touch()'s
    var from = null, origin = null;
    function drag(ev) {
      if (ev.pointerType === 'touch') { return; }
      // a mouse or pen press is a new gesture: a finger that swiped before it (a touch laptop)
      // never swallows its click
      if (ev.type === 'pointerdown') {
        from = ev.button === 0 ? { x: ev.clientX, y: ev.clientY } : null;
        origin = from;
        moved = false;
        return;
      }
      if (ev.type === 'pointermove' && from) {
        if (ev.buttons !== 1) { from = null; return; }
        if (Math.hypot(ev.clientX - origin.x, ev.clientY - origin.y) > SLOP) { moved = true; }
        if (moved || max) {
          pan(ev.clientX - from.x, ev.clientY - from.y);
          from = { x: ev.clientX, y: ev.clientY };
        }
        return;
      }
      from = null;
    }
    ['pointerdown', 'pointermove', 'pointerup', 'pointercancel'].forEach(function (type) { canvas.addEventListener(type, drag); });

    // ------------------------------------------------------------ the keyboard
    // One map with site/diagrams.js: an arrow moves the selection to the nearest node that way,
    // Shift with an arrow pans, + and - zoom, 0 fits, Home and End go to the ends, Enter opens,
    // Escape clears.
    var DIRECTION = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    function nearest(o, d) {
      var q0 = o.position(), best = null, score = Infinity;
      cy.nodes().forEach(function (n) {
        if (n.same(o)) { return; }
        var q = n.position(), dx = q.x - q0.x, dy = q.y - q0.y, dist = Math.sqrt(dx * dx + dy * dy);
        if (!dist) { return; }
        var cos = (dx * d[0] + dy * d[1]) / dist;
        if (cos < 0.5) { return; }
        var s = dist * (2 - cos);
        if (s < score) { score = s; best = n; }
      });
      return best;
    }
    canvas.addEventListener('keydown', function (ev) {
      if (ev.altKey || ev.ctrlKey || ev.metaKey) { return; }
      var all = cy.nodes();
      var sel = held ? cy.getElementById(held) : null;
      var d = DIRECTION[ev.key];
      if (d && ev.shiftKey) { pan(-d[0] * 48, -d[1] * 48); }
      else if (d) {
        var next = sel ? nearest(sel, d) : all[0];
        if (next) { pick(next); }
      } else if (ev.key === 'Home' || ev.key === 'End') { pick(ev.key === 'Home' ? all[0] : all[all.length - 1]); }
      else if (ev.key === '+' || ev.key === '=') { zoomAt(1.25); }
      else if (ev.key === '-' || ev.key === '_') { zoomAt(0.8); }
      else if (ev.key === '0') { fit(true); }
      else if (ev.key === 'Enter') {
        if (sel && sel.data('route')) { window.location.href = href(sel.data()); }
        else if (!sel) { pick(all[0]); }
      } else if (ev.key === 'Escape') {
        if (max) { return; }
        clearSearch(); clearFocus();
      } else { return; }
      ev.preventDefault();
    });

    new MutationObserver(function () {
      if (isDark() === theme) { return; }
      theme = isDark();
      p = palette();
      cy.batch(function () { cy.nodes().forEach(function (n) { if (n.data('status')) { n.data('dot', statusInk(p, el, n.data('status'))); } }); });
      cy.style(stylesheet(p, view, large));
    }).observe(root, { attributes: true, attributeFilter: ['class'] });

    // the drawing is a control now: reachable, named after its caption, and its keys described
    var caption = el.querySelector('figcaption');
    var keys = el.querySelector('[data-graph-keys]');
    canvas.removeAttribute('aria-hidden');
    canvas.setAttribute('tabindex', '0');
    canvas.setAttribute('role', 'application');
    canvas.setAttribute('aria-roledescription', 'graph');
    if (caption) { canvas.setAttribute('aria-label', caption.textContent.trim()); }
    if (keys && keys.id) { canvas.setAttribute('aria-describedby', keys.id); }
    el.querySelectorAll('[data-graph-tool]').forEach(function (t) { t.hidden = false; });

    // The renderer-neutral handle the interaction spec reads (scripts/lib/interaction-specs/
    // graph.mjs): what the drawing shows, never the library's own objects.
    var handle = {
      library: 'cytoscape',
      layout: 'elk-layered',
      readable: READABLE,
      get direction() { return dir; },
      arrangements: ways.slice(),
      get opened() { return opened; },
      get held() { return filled; },
      // whether the drawing opened at the start of its flow
      get anchored() { return start; },
      nodes: function () {
        return cy.nodes().map(function (n) {
          return { id: n.id(), label: n.data('label'), kind: n.data('kind'), summary: n.data('summary') == null ? null : n.data('summary'),
            selected: Boolean(n.data('sel')), match: Boolean(n.data('match')), dimmed: Boolean(n.data('dimmed')), faded: Boolean(n.data('faded')) };
        });
      },
      edges: function () {
        return cy.edges().map(function (e) {
          return { id: e.id(), source: e.data('source'), target: e.data('target'), kind: e.data('kind'),
            hidden: Boolean(e.data('off')), focus: Boolean(e.data('focus')), hot: Boolean(e.data('hot')), faded: Boolean(e.data('faded')), near: Boolean(e.data('near')) };
        });
      },
      position: function (nid) { var q = cy.getElementById(nid).position(); return { x: q.x, y: q.y }; },
      // a card's box on the canvas, in px from its top-left corner
      box: function (nid) {
        var b = cy.getElementById(nid).renderedBoundingBox({ includeLabels: false, includeOverlays: false, includeUnderlays: false });
        return { x1: b.x1, y1: b.y1, x2: b.x2, y2: b.y2 };
      },
      // where a node stands on the screen, for a real pointer or finger
      point: function (nid) {
        var q = cy.getElementById(nid).renderedPosition(), r = canvas.getBoundingClientRect();
        return { x: r.left + q.x, y: r.top + q.y };
      },
      select: function (nid) { var n = cy.getElementById(nid); if (n.length) { pick(n); } },
      zoom: function () { return cy.zoom(); },
      pan: function () { var q = cy.pan(); return { x: q.x, y: q.y }; },
      minZoom: function () { return cy.minZoom(); },
      maxZoom: function () { return cy.maxZoom(); },
      zoomTo: function (z) { zoomAt(z / cy.zoom()); },
      animated: function () { return cy.animated(); },
      outside: function () {
        var w = cy.width(), h = cy.height(), tol = 1;
        return cy.nodes().filter(function (n) {
          var b = n.renderedBoundingBox();
          return b.x1 < -tol || b.y1 < -tol || b.x2 > w + tol || b.y2 > h + tol;
        }).length;
      },
      maximize: maximize
    };
    window.__graphs = window.__graphs || {};
    window.__graphs[id] = handle;
    el.mjGraph = handle;
    canvas.setAttribute('data-graph-ready', '1');
    if (new URLSearchParams(window.location.search).get('max') === id) { maximize(true); }
    return handle;
  }

  function esc(s) {
    return String(s).replace(/[&<>"']/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c];
    });
  }

  var src = document.body.getAttribute('data-cytoscape-src');
  if (!src) { return; }

  function begin(el) {
    Promise.all([loadCytoscape(src), graphData(el), json(el.getAttribute('data-graph-layout'))]).then(function (r) {
      mount(el, r[0], r[1], r[2]);
    }).catch(function (err) {
      // said in the console for whoever looks, and on the page for the reader
      if (window.console) { console.warn('graph: the drawing could not be made:', err); }
      var note = el.querySelector('[data-graph-note]');
      if (note) { note.hidden = false; }
    });
  }

  if (!('IntersectionObserver' in window)) {
    containers.forEach(begin);
    return;
  }
  var io = new IntersectionObserver(function (entries) {
    entries.forEach(function (e) {
      if (!e.isIntersecting) { return; }
      io.unobserve(e.target);
      begin(e.target);
    });
  }, { rootMargin: '200px' });
  containers.forEach(function (el) { io.observe(el); });
})();
