// The paper's one dynamic figure: a driven, maximizable animation of the request path (ADR 0257).
//
// Figure 2 of the paper is a sequence diagram — correct, but static. This adds the thing a static
// drawing cannot show: the packet actually moving, and the difference between the two modes the
// design turns on. A request leaves the client, is authorised at the edge, and then reaches the
// origin either directly over the overlay or, when NAT blocks the direct path, forwarded through
// the DERP relay — and the relayed path is visibly longer, which is the whole point of the paper's
// ~61 ms vs ~95 ms latency figures. The reader drives it: play or pause, switch the mode, and
// maximise it to the whole viewport.
//
// Progressive enhancement: the figure ships a written description of both paths, which is what a
// reader without JavaScript gets. p5.js (~1 MB) is the heaviest script this page would load, so it
// is fetched only when the figure nears the viewport, once, and never on a page without one. If it
// fails to load, the description stays. prefers-reduced-motion draws one still frame and does not
// animate.
(function () {
  'use strict';

  var figures = Array.prototype.slice.call(document.querySelectorAll('figure[data-p5-figure]'));
  if (!figures.length || !window.Promise) { return; }

  // p5's vendored URL rides on this script's own tag (partials/p5.html): the figure lives in raw
  // Markdown where Zola's get_url cannot run.
  var self = document.currentScript || document.querySelector('script[data-p5-src]');
  var P5_SRC = self && self.getAttribute('data-p5-src');

  var root = document.documentElement;
  function isDark() { return root.classList.contains(root.dataset.themeClass || 'dark'); }
  function reducedMotion() { return Boolean(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches); }

  var probe = document.createElement('span');
  var pixel = document.createElement('canvas');
  pixel.width = pixel.height = 1;
  var paint = pixel.getContext && pixel.getContext('2d', { willReadFrequently: true });
  function hex(cssColour) {
    if (!paint || !cssColour) { return ''; }
    paint.clearRect(0, 0, 1, 1); paint.fillStyle = '#000'; paint.fillStyle = cssColour; paint.fillRect(0, 0, 1, 1);
    var px = paint.getImageData(0, 0, 1, 1).data;
    return '#' + [px[0], px[1], px[2]].map(function (c) { return (c < 16 ? '0' : '') + c.toString(16); }).join('');
  }
  function token(name, fallback) {
    if (!getComputedStyle(root).getPropertyValue(name).trim()) { return fallback; }
    probe.style.color = ''; probe.style.color = 'var(' + name + ')';
    if (!probe.style.color) { return fallback; }
    document.body.appendChild(probe);
    var out = hex(getComputedStyle(probe).color);
    document.body.removeChild(probe);
    return out || fallback;
  }

  function loadP5(src) {
    if (window.p5) { return Promise.resolve(); }
    return new Promise(function (resolve, reject) {
      var s = document.createElement('script');
      s.src = src; s.async = true;
      s.onload = function () { resolve(); };
      s.onerror = function () { reject(new Error('p5 did not load')); };
      document.head.appendChild(s);
    });
  }

  function sketchFor(fig) {
    var host = fig.querySelector('[data-p5-canvas]');
    if (!host) { return; }
    var state = { playing: !reducedMotion(), relay: false, t: 0 };

    var p = new window.p5(function (s) {
      var nodes;
      function colours() {
        return {
          ground: token('--color-neutral-primary-soft', isDark() ? '#1f2937' : '#f3f4f6'),
          box: token('--color-neutral-primary', isDark() ? '#111827' : '#ffffff'),
          border: token('--color-border-default', isDark() ? '#374151' : '#d1d5db'),
          text: token('--color-text-heading', isDark() ? '#f9fafb' : '#111827'),
          sub: token('--color-text-body-subtle', isDark() ? '#9ca3af' : '#6b7280'),
          brand: token('--color-fg-brand', isDark() ? '#60a5fa' : '#2563eb'),
          warn: isDark() ? '#fbbf24' : '#d97706'
        };
      }
      function layout(w, h) {
        var midY = h * 0.42;
        nodes = {
          client: { x: w * 0.08, y: midY, label: 'Client' },
          edge: { x: w * 0.36, y: midY, label: 'Edge (slug)' },
          origin: { x: w * 0.88, y: midY, label: 'Origin (homeserver)' },
          relay: { x: w * 0.62, y: h * 0.80, label: 'DERP relay' }
        };
      }
      s.setup = function () {
        var w = host.clientWidth || 600;
        var h = Math.max(240, Math.round(w * 0.42));
        var c = s.createCanvas(w, h);
        c.parent(host);
        layout(w, h);
        s.textFont('system-ui, sans-serif');
        if (!state.playing) { s.noLoop(); }
      };
      s.windowResized = function () {
        var w = host.clientWidth || 600;
        var h = Math.max(240, Math.round(w * 0.42));
        s.resizeCanvas(w, h);
        layout(w, h);
        if (!state.playing) { s.redraw(); }
      };
      function box(n, col) {
        s.push();
        s.rectMode(s.CENTER);
        s.stroke(col.border); s.strokeWeight(1); s.fill(col.box);
        s.rect(n.x, n.y, 118, 46, 8);
        s.noStroke(); s.fill(col.text); s.textAlign(s.CENTER, s.CENTER); s.textSize(13); s.textStyle(s.BOLD);
        s.text(n.label, n.x, n.y);
        s.pop();
      }
      function link(a, b, col, lit) {
        s.push();
        s.stroke(lit ? col.brand : col.border); s.strokeWeight(lit ? 3 : 1.5); s.noFill();
        s.line(a.x, a.y, b.x, b.y);
        s.pop();
      }
      function packet(a, b, u, col) {
        var x = s.lerp(a.x, b.x, u), y = s.lerp(a.y, b.y, u);
        s.push(); s.noStroke(); s.fill(col.brand); s.circle(x, y, 11); s.pop();
      }
      s.draw = function () {
        var col = colours();
        s.clear();
        s.background(col.ground);
        var directPath = [nodes.client, nodes.edge, nodes.origin];
        var relayPath = [nodes.client, nodes.edge, nodes.relay, nodes.origin];
        var path = state.relay ? relayPath : directPath;
        // links
        link(nodes.client, nodes.edge, col, true);
        if (state.relay) { link(nodes.edge, nodes.relay, col, true); link(nodes.relay, nodes.origin, col, true); link(nodes.edge, nodes.origin, col, false); }
        else { link(nodes.edge, nodes.origin, col, true); }
        // the authorise marker at the edge
        s.push(); s.noStroke(); s.fill(col.warn); s.textAlign(s.CENTER, s.BOTTOM); s.textSize(11);
        s.text('authorise', nodes.edge.x, nodes.edge.y - 30); s.pop();
        // packet position along the current path
        var segs = path.length - 1;
        var pos = state.t * segs;
        var seg = Math.min(Math.floor(pos), segs - 1);
        packet(path[seg], path[seg + 1], pos - seg, col);
        // nodes on top
        box(nodes.client, col); box(nodes.edge, col); box(nodes.origin, col);
        if (state.relay) { box(nodes.relay, col); }
        // caption of the current mode
        s.push(); s.noStroke(); s.fill(col.sub); s.textAlign(s.LEFT, s.TOP); s.textSize(11);
        s.text(state.relay ? 'Relayed path — NAT blocks direct; forwarded through DERP (longer, ≈95 ms)'
          : 'Direct path — the edge reaches the origin over the overlay (≈61 ms)', 8, 8);
        s.pop();
        if (state.playing) {
          state.t += (reducedMotion() ? 0 : 0.004);
          if (state.t >= 1) { state.t = 0; }
        }
      };
      s._api = {
        play: function () { state.playing = true; s.loop(); },
        pause: function () { state.playing = false; s.noLoop(); },
        setRelay: function (v) { state.relay = v; state.t = 0; s.redraw(); },
        redraw: function () { s.redraw(); }
      };
    });

    // controls the template shipped hidden
    function ctl(sel) { var el = fig.querySelector(sel); if (el) { el.hidden = false; } return el; }
    var playBtn = ctl('[data-p5-play]');
    var modeBtn = ctl('[data-p5-mode]');
    var expandBtn = ctl('[data-p5-expand]');
    if (playBtn) {
      playBtn.textContent = state.playing ? 'Pause' : 'Play';
      playBtn.addEventListener('click', function () {
        if (state.playing) { p._api.pause(); playBtn.textContent = 'Play'; }
        else { p._api.play(); playBtn.textContent = 'Pause'; }
      });
    }
    if (modeBtn) {
      modeBtn.addEventListener('click', function () {
        p._api.setRelay(!state.relay);
        modeBtn.textContent = state.relay ? 'Show direct path' : 'Show relayed path';
        modeBtn.setAttribute('aria-pressed', String(state.relay));
      });
    }
    var MAX = ['fixed', 'inset-0', 'z-[60]', 'm-0', 'max-w-none', 'rounded-none', 'bg-neutral-primary', 'p-4', 'overflow-auto'];
    var maximized = false;
    if (expandBtn) {
      expandBtn.addEventListener('click', function () {
        maximized = !maximized;
        if (maximized) { MAX.forEach(function (c) { fig.classList.add(c); }); } else { MAX.forEach(function (c) { fig.classList.remove(c); }); }
        expandBtn.setAttribute('aria-pressed', String(maximized));
        window.setTimeout(function () { p.windowResized(); }, 60);
      });
    }
    document.addEventListener('keydown', function (ev) {
      if (ev.key === 'Escape' && maximized && expandBtn) { expandBtn.click(); }
    });

    var note = fig.querySelector('[data-p5-note]');
    if (note) { note.hidden = true; }
    new MutationObserver(function () { p._api.redraw(); }).observe(root, { attributes: true, attributeFilter: ['class'] });
    // Exposed for the browser behaviour spec (scripts/lib/interaction-specs/p5-path.mjs): the
    // sketch's live state (playing, which path) and its driving API, so a test can confirm that
    // play and pause flip the animation and that the mode button switches direct and relayed.
    fig.mjP5 = { state: state, api: p._api };
  }

  function enhance(fig) {
    if (!P5_SRC) { return; }
    loadP5(P5_SRC).then(function () { if (window.p5) { sketchFor(fig); } }).catch(function () {});
  }

  if (!('IntersectionObserver' in window)) { figures.forEach(enhance); return; }
  var io = new IntersectionObserver(function (entries, obs) {
    entries.forEach(function (entry) { if (entry.isIntersecting) { obs.unobserve(entry.target); enhance(entry.target); } });
  }, { rootMargin: '200px' });
  figures.forEach(function (fig) { io.observe(fig); });
})();
