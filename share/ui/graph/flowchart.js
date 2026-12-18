// A flowchart drawn by Cytoscape.js at the positions ELK computed when the site was built (I5325).
// It is the drawing only: scripts/lib/flowchart-layout.mjs wrote the positions, and the diagram
// viewer (site/diagrams.js) owns the frame, the toolbar, the keys, the address and the selection
// and tells this file what to show. Beside viewer.js and not in it, so a page with a network and
// no flowchart never fetches it.
//
//   var drawn = mjFlowchart.mount(stage, host, cytoscape, data, { way, ink, font, links, status });
//
// `host` takes the canvas. `stage` is the element the viewer moves and scales; it gets one
// transparent box per card, standing exactly on it: a real link where the build linked the node,
// with the card's name and where its edges lead as text. So a card is reached by keyboard, read
// aloud, opened in a new tab and found by the viewer's own handlers, which a canvas alone gives
// none of.
//
// Every colour is handed in, read by the viewer from the page's tokens: `ink`, and `status(word)`,
// the colour the design files a status word under or '' when it files none. A card whose class is
// such a word has its border in that colour and the word in its name, so no status is colour alone.
(function () {
  'use strict';

  var SHAPES = {
    diamond: 'diamond', circle: 'ellipse', 'double-circle': 'ellipse', hexagon: 'hexagon', cylinder: 'barrel',
    'lean-right': 'rhomboid', 'lean-left': 'rhomboid', trapezoid: 'trapezoid', rect: 'rectangle', subroutine: 'rectangle'
  };
  var HEADS = { arrow: 'triangle', cross: 'tee', circle: 'circle', none: 'none' };
  var DASH = { dotted: 'dashed', hidden: 'solid', solid: 'solid', thick: 'solid' };

  function centre(b) { return { x: b.x + b.w / 2, y: b.y + b.h / 2 }; }

  // Cytoscape's segment weights and distances for ELK's bend points, relative to the line between
  // the edge's two ends, and those ends relative to the cards' centres.
  function geometry(points, from, to) {
    var s = points[0], t = points[points.length - 1], a = centre(from), b = centre(to);
    var dx = t[0] - s[0], dy = t[1] - s[1], len2 = dx * dx + dy * dy || 1, len = Math.sqrt(len2);
    var bends = points.slice(1, -1);
    return {
      bent: bends.length > 0,
      weights: bends.map(function (q) { return ((q[0] - s[0]) * dx + (q[1] - s[1]) * dy) / len2; }),
      distances: bends.map(function (q) { return ((q[1] - s[1]) * dx - (q[0] - s[0]) * dy) / len; }),
      se: (s[0] - a.x) + 'px ' + (s[1] - a.y) + 'px', te: (t[0] - b.x) + 'px ' + (t[1] - b.y) + 'px'
    };
  }

  function stylesheet(ink, font, type) {
    function text(role, colour) { return { 'color': colour, 'font-family': font, 'font-size': type[role].size, 'font-weight': type[role].weight }; }
    return [
      // groups lie under the edges, edges under their labels, labels under the cards: left to itself
      // Cytoscape draws every node above every edge, and a group would hide what it holds
      { selector: 'node, edge', style: { 'z-index-compare': 'manual' } },
      { selector: 'node', style: Object.assign(text('card', ink.text), {
        'shape': 'data(shape)', 'width': 'data(w)', 'height': 'data(h)', 'label': 'data(text)',
        'text-wrap': 'wrap', 'text-max-width': '9999px', 'text-halign': 'center', 'text-valign': 'center', 'line-height': 1.35,
        'background-color': ink.card, 'border-width': 1, 'border-color': ink.line, 'z-index': 3
      }) },
      { selector: 'node[shape = "round-rectangle"]', style: { 'corner-radius': 'data(radius)' } },
      { selector: 'node[shape = "diamond"]', style: { 'border-color': ink.accent, 'border-width': 1.5 } },
      { selector: 'node[double]', style: { 'border-style': 'double', 'border-width': 4 } },
      { selector: 'node[status]', style: { 'border-color': 'data(status)', 'border-width': 2 } },
      { selector: 'node.group', style: Object.assign(text('group', ink.muted), {
        'background-color': ink.group, 'border-style': 'dashed', 'text-valign': 'top', 'text-margin-y': 24, 'z-index': 0
      }) },
      { selector: 'node.label', style: Object.assign(text('label', ink.text), { 'background-color': ink.ground, 'border-width': 0, 'z-index': 2 }) },
      { selector: 'edge', style: {
        'width': 1.5, 'line-color': ink.edge, 'curve-style': 'straight', 'line-style': 'data(dash)',
        'source-endpoint': 'data(se)', 'target-endpoint': 'data(te)', 'arrow-scale': 0.9, 'z-index': 1,
        'source-arrow-shape': 'data(tail)', 'target-arrow-shape': 'data(head)', 'source-arrow-color': ink.edge, 'target-arrow-color': ink.edge
      } },
      { selector: 'edge[?bent]', style: {
        'curve-style': 'segments', 'edge-distances': 'endpoints', 'segment-weights': 'data(weights)', 'segment-distances': 'data(distances)', 'segment-radius': 5
      } },
      { selector: 'edge[line = "thick"]', style: { 'width': 3 } },
      { selector: 'edge[line = "hidden"]', style: { 'opacity': 0 } },
      { selector: '.far', style: { 'opacity': 0.25 } },
      { selector: 'edge.near', style: { 'line-color': ink.accent, 'source-arrow-color': ink.accent, 'target-arrow-color': ink.accent, 'width': 2.5 } },
      { selector: 'node.chosen', style: { 'border-color': ink.accent, 'border-width': 3 } }
    ];
  }

  function mount(stage, host, cytoscape, data, o) {
    var at = data[o.way];
    var isGroup = function (id) { return Boolean(at.groups[id]); };
    var key = function (id) { return (isGroup(id) ? 'group:' : 'card:') + id; };
    var box = function (id) { return at.nodes[id] || at.groups[id]; };
    var name = function (id) { return isGroup(id) ? data.groups[id] || id : data.cards[id].name; };
    var elements = [];
    var states = {};
    Object.keys(data.cards).forEach(function (id) {
      (data.cards[id].classes || []).forEach(function (word) { var colour = o.status(word); if (colour) { states[id] = { word: word, colour: colour }; } });
    });
    Object.keys(at.groups).forEach(function (id) {
      var b = at.groups[id];
      elements.push({ group: 'nodes', classes: 'group', position: centre(b), data: { id: 'group:' + id, w: b.w, h: b.h, text: data.groups[id], shape: 'round-rectangle', radius: 8 } });
    });
    Object.keys(at.nodes).forEach(function (id) {
      var b = at.nodes[id], shape = data.cards[id].shape;
      var d = { id: 'card:' + id, w: b.w, h: b.h, text: b.text.join('\n'), shape: SHAPES[shape] || 'round-rectangle', radius: shape === 'stadium' ? b.h / 2 : 8 };
      // a plain box is the kit's card; only the sources' other shapes say something
      if (shape === 'rect') { d.shape = 'round-rectangle'; }
      if (shape === 'subroutine' || shape === 'double-circle') { d.double = true; }
      if (states[id]) { d.status = states[id].colour; }
      elements.push({ group: 'nodes', position: centre(b), data: d });
    });
    Object.keys(at.labels).forEach(function (id) {
      var b = at.labels[id];
      elements.push({ group: 'nodes', classes: 'label', position: centre(b), data: { id: 'label:' + id, w: b.w, h: b.h, text: b.text.join('\n'), shape: 'rectangle', edge: id } });
    });
    data.edges.forEach(function (e) {
      elements.push({ group: 'edges', data: Object.assign({
        id: 'edge:' + e.id, source: key(e.source), target: key(e.target), line: e.line, dash: DASH[e.line], tail: HEADS[e.start], head: HEADS[e.end]
      }, geometry(at.edges[e.id], box(e.source), box(e.target))) });
    });

    var cy = cytoscape({
      container: host, elements: elements, style: stylesheet(o.ink, o.font, data.type), layout: { name: 'preset' },
      // every gesture is the viewer's: it moves the stage and this drawing together
      userZoomingEnabled: false, userPanningEnabled: false, autoungrabify: true, autounselectify: true, boxSelectionEnabled: false,
      minZoom: 0.01, maxZoom: 16
    });

    var boxes = {};
    Object.keys(at.nodes).forEach(function (id) {
      var b = at.nodes[id], link = o.links[id], el = document.createElement(link ? 'a' : 'span');
      var state = states[id] ? ', ' + states[id].word : '';
      if (link) { el.href = link.href; }
      if (link || state) { el.title = (link ? link.text + ' (' + link.kind + ')' : data.cards[id].name) + state; }
      el.className = 'mj-diagram-card';
      el.setAttribute('data-node', id);
      el.style.cssText = 'left:' + b.x + 'px;top:' + b.y + 'px;width:' + b.w + 'px;height:' + b.h + 'px';
      var out = data.edges.filter(function (e) { return e.source === id && e.line !== 'hidden'; });
      var said = document.createElement('span');
      said.textContent = data.cards[id].name + state + (out.length ? ', leads to ' + out.map(function (e) { return name(e.target) + (e.label ? ' (' + e.label + ')' : ''); }).join(', ') : '');
      el.appendChild(said);
      stage.appendChild(el);
      boxes[id] = el;
    });

    return {
      width: at.width, height: at.height, way: o.way, nodes: boxes,
      edges: data.edges.map(function (e) { return { ends: [e.source, e.target] }; }),
      view: function (x, y, scale) {
        if (host.clientWidth !== cy.width() || host.clientHeight !== cy.height()) { cy.resize(); }
        cy.viewport({ zoom: scale, pan: { x: x, y: y } });
      },
      // one card, its edges and the cards at their other ends stay; the rest steps back
      trace: function (id) {
        cy.batch(function () {
          cy.elements().removeClass('far near');
          var n = id ? cy.getElementById('card:' + id) : cy.collection();
          if (!n.length) { return; }
          var edges = n.connectedEdges();
          var keep = n.union(edges).union(edges.connectedNodes());
          edges.forEach(function (e) { keep = keep.union(cy.getElementById('label:' + e.id().slice(5))); });
          cy.elements().not(keep).not('.group').addClass('far');
          edges.addClass('near');
        });
      },
      choose: function (id) { cy.nodes('.chosen').removeClass('chosen'); if (id) { cy.getElementById('card:' + id).addClass('chosen'); } },
      svg: function () { return svg(data, at, o.ink, o.font, states); },
      // what a probe reads: the drawing as Cytoscape holds it, never the library's own objects
      drawn: function () {
        return {
          library: 'cytoscape', zoom: cy.zoom(), pan: { x: cy.pan().x, y: cy.pan().y },
          cards: cy.nodes('[id ^= "card:"]').map(function (n) { var q = n.renderedPosition(), w = n.renderedWidth(), h = n.renderedHeight(); return { id: n.id().slice(5), x: q.x - w / 2, y: q.y - h / 2, w: w, h: h, border: n.data('status') || '' }; }),
          groups: cy.nodes('.group').map(function (n) { return n.id().slice(6); }),
          edges: cy.edges().length, far: cy.elements('.far').length, near: cy.edges('.near').length
        };
      },
      destroy: function () { cy.destroy(); Object.keys(boxes).forEach(function (id) { boxes[id].remove(); }); }
    };
  }

  // ---------------------------------------------------------------- the drawing as a file

  function esc(s) { return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;'); }

  // The same arrangement as an SVG document of its own, for the toolbar's download.
  function svg(data, at, ink, font, states) {
    var out = [];
    function words(lines, b, role, colour, top) {
      var size = data.type[role].size, step = size * 1.35, y = top == null ? b.y + b.h / 2 - (lines.length - 1) * step / 2 : top;
      lines.forEach(function (l, i) {
        out.push('<text x="' + (b.x + b.w / 2) + '" y="' + (y + i * step) + '" text-anchor="middle" dominant-baseline="central" fill="' + colour +
          '" font-size="' + size + '" font-weight="' + data.type[role].weight + '">' + esc(l) + '</text>');
      });
    }
    function rect(b, r, fill, stroke, more) {
      out.push('<rect x="' + b.x + '" y="' + b.y + '" width="' + b.w + '" height="' + b.h + '" rx="' + r + '" fill="' + fill + '" stroke="' + stroke + '"' + (more || '') + '/>');
    }
    Object.keys(at.groups).forEach(function (id) { var b = at.groups[id]; rect(b, 8, ink.group, ink.line, ' stroke-dasharray="4 3"'); words([data.groups[id]], b, 'group', ink.muted, b.y + 16); });
    data.edges.forEach(function (e) {
      if (e.line === 'hidden') { return; }
      out.push('<polyline points="' + at.edges[e.id].map(function (p) { return p.join(','); }).join(' ') + '" fill="none" stroke="' + ink.edge + '" stroke-width="' + (e.line === 'thick' ? 3 : 1.5) + '"' +
        (e.line === 'dotted' ? ' stroke-dasharray="5 4"' : '') + (e.start === 'none' ? '' : ' marker-start="url(#' + e.start + ')"') + (e.end === 'none' ? '' : ' marker-end="url(#' + e.end + ')"') + '/>');
    });
    Object.keys(at.labels).forEach(function (id) { var b = at.labels[id]; rect(b, 0, ink.ground, 'none'); words(b.text, b, 'label', ink.text); });
    Object.keys(at.nodes).forEach(function (id) {
      var b = at.nodes[id], shape = data.cards[id].shape, cx = b.x + b.w / 2, cy = b.y + b.h / 2;
      if (shape === 'diamond') { out.push('<polygon points="' + [[cx, b.y], [b.x + b.w, cy], [cx, b.y + b.h], [b.x, cy]].join(' ') + '" fill="' + ink.card + '" stroke="' + ink.accent + '" stroke-width="1.5"/>'); }
      else if (/circle$/.test(shape)) { out.push('<ellipse cx="' + cx + '" cy="' + cy + '" rx="' + b.w / 2 + '" ry="' + b.h / 2 + '" fill="' + ink.card + '" stroke="' + ink.line + '"/>'); }
      else { rect(b, shape === 'stadium' ? b.h / 2 : 8, ink.card, states[id] ? states[id].colour : ink.line, states[id] ? ' stroke-width="2"' : ''); }
      words(b.text, b, 'card', ink.text);
    });
    function marker(id, body) { return '<marker id="' + id + '" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" markerUnits="userSpaceOnUse" orient="auto-start-reverse">' + body + '</marker>'; }
    return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="-16 -16 ' + (at.width + 32) + ' ' + (at.height + 32) + '" width="' + (at.width + 32) + '" height="' + (at.height + 32) +
      '" font-family="' + esc(font) + '"><defs>' + marker('arrow', '<path d="M0 0L10 5L0 10z" fill="' + ink.edge + '"/>') + marker('circle', '<circle cx="5" cy="5" r="4" fill="' + ink.edge + '"/>') +
      marker('cross', '<path d="M1 1L9 9M9 1L1 9" stroke="' + ink.edge + '" stroke-width="2"/>') + '</defs><rect x="-16" y="-16" width="100%" height="100%" fill="' + ink.ground + '"/>' + out.join('') + '</svg>';
  }

  window.mjFlowchart = { mount: mount };
})();
