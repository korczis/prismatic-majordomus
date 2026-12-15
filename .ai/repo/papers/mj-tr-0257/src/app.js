/* MJ-TR-0257: the reader. Everything on screen is derived from core.js and content/*.js. */
{
  const h = React.createElement;
  const RF = window.ReactFlow;
  const REDUCE = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const esc = (s) => String(s).replace(/[&<>"']/g, (m) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[m]));
  const KIND = { actor: TOKEN('--sky'), edge: TOKEN('--lime'), home: TOKEN('--teal'), infra: TOKEN('--violet'), store: TOKEN('--slate'), relay: TOKEN('--amber'), hazard: TOKEN('--rose'), chapter: TOKEN('--lavender'), term: TOKEN('--sky') };
  const EDGE = { duplex: TOKEN('--lime'), req: TOKEN('--sky'), ctl: TOKEN('--violet'), fallback: TOKEN('--amber'), deny: TOKEN('--rose'), link: TOKEN('--wire') };
  const GROUP_KIND = { network: 'actor', home: 'home', system: 'infra', edge: 'edge', security: 'hazard', resilience: 'relay' };
  const ICONS = {
    user: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm-7 8a7 7 0 0 1 14 0', gate: 'M4 20V8l8-4 8 4v12M9 20v-6h6v6',
    ship: 'M3 15l9 5 9-5M5 14V8l7-4 7 4v6M12 4v16', server: 'M4 5h16v5H4zM4 14h16v5H4zM8 7.5h.01M8 16.5h.01',
    wall: 'M3 6h18M3 12h18M3 18h18M8 6v6M16 6v6M12 12v6', radar: 'M12 12l6-6M12 3a9 9 0 1 0 9 9M12 7a5 5 0 1 0 5 5',
    relay: 'M4 12h4l2-5 4 10 2-5h4', chip: 'M7 7h10v10H7zM10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4',
    lock: 'M6 11h12v9H6zM8 11V8a4 4 0 0 1 8 0v3', mesh: 'M5 6a2 2 0 1 0 0 .1M19 6a2 2 0 1 0 0 .1M12 18a2 2 0 1 0 0 .1M6.5 7.5l4.5 9M17.5 7.5l-4.5 9M7 6h10',
    plug: 'M9 3v5M15 3v5M7 8h10v4a5 5 0 0 1-10 0zM12 17v4', key: 'M15 7a4 4 0 1 1-3.9 5H3v3h3v-3h3',
    shield: 'M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z', route: 'M5 19a2 2 0 1 0 0-.1M19 5a2 2 0 1 0 0-.1M7 18h6a3 3 0 0 0 0-6h-2a3 3 0 0 1 0-6h6',
    pulse: 'M3 12h4l2-6 4 12 2-6h6', book: 'M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3zM5 17a3 3 0 0 1 3-3h11',
    door: 'M6 21V4h12v17M3 21h18M14 12h.01', cloud: 'M7 18a5 5 0 1 1 1-9.9A6 6 0 0 1 19 10a4 4 0 0 1 0 8z',
    hub: 'M12 12a3 3 0 1 0 0-.1M12 3v6M12 15v6M3 12h6M15 12h6', crown: 'M3 8l4 4 5-7 5 7 4-4-2 11H5z',
    api: 'M8 7l-5 5 5 5M16 7l5 5-5 5M14 4l-4 16', glyph: 'M4 18L12 4l8 14zM8 13h8',
    gear: 'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M5 19l2-2M17 7l2-2',
    cpu: 'M6 6h12v12H6zM9 9h6v6H9z', hat: 'M4 17h16M6 17l2-9h8l2 9M9 8a3 3 0 0 1 6 0',
    alert: 'M12 3l10 18H2zM12 10v4M12 17h.01', clock: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 3',
    bolt: 'M13 2L4 14h7l-1 8 9-12h-7z', file: 'M6 3h8l4 4v14H6zM14 3v4h4', check: 'M4 12l5 5L20 6',
    link: 'M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1',
    max: 'M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5', chev: 'M6 9l6 6 6-6', arrow: 'M5 12h14M13 6l6 6-6 6'
  };
  const icon = (n, cls = 'w-5 h-5') => `<svg class="${cls}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${ICONS[n] || ICONS.hub}"/></svg>`;

  /* ---------- language: typeset strings were produced at build time ---------- */
  let lang = 'en';
  try { lang = localStorage.getItem('mjtr-lang') === 'cs' ? 'cs' : 'en'; } catch (e) { /* storage may be refused */ }
  const T = (v) => {
    if (v == null) return '';
    if (typeof v !== 'object' || typeof v.en !== 'string') return String(v);
    return lang === 'cs' ? (CS_T[v.en] || EN_T[v.en] || v.en) : (EN_T[v.en] || v.en);
  };
  const plain = (s) => String(s).replace(/<[^>]+>/g, '');
  window.PAPER = { T: (v) => T(v), lang: () => lang, icon, KIND, EDGE };

  /* ---------- derived structure ---------- */
  CHAPTERS.sort((x, y) => x.ord - y.ord).forEach((c, i) => { c.n = i + 1; });
  const chapterBy = Object.fromEntries(CHAPTERS.map((c) => [c.slug, c]));
  const groupOrder = Object.keys(GROUPS);
  const termSlugs = Object.keys(TERMS).sort((x, y) => groupOrder.indexOf(TERMS[x].group) - groupOrder.indexOf(TERMS[y].group));
  const strOf = (v) => JSON.stringify(v);
  const mentions = (v) => [...strOf(v).matchAll(/#t-([a-z0-9-]+)/g)].map((m) => m[1]);
  const chMentions = (v) => [...strOf(v).matchAll(/#ch-([a-z0-9-]+)/g)].map((m) => m[1]);
  const BACK = Object.fromEntries(termSlugs.map((s) => [s, { terms: new Set(), chapters: new Set() }]));
  const flowGos = (id) => (FLOWS[id] ? FLOWS[id].nodes.map((n) => n.go).filter(Boolean) : []);
  termSlugs.forEach((s) => {
    const t = TERMS[s];
    const out = new Set([...(t.r || []), ...mentions([t.perex, t.key, t.secs]), ...flowGos(t.fig)]);
    t.out = [...out].filter((x) => TERMS[x] && x !== s);
    t.out.forEach((x) => BACK[x].terms.add(s));
  });
  CHAPTERS.forEach((c) => {
    const found = new Set([...(c.rel || []), ...mentions([c.lead, c.key, c.blocks])]);
    c.blocks.forEach((b) => { if (b.flow) flowGos(b.flow).forEach((x) => found.add(x)); (b.cards || []).forEach((k) => k.go && found.add(k.go)); });
    if (c.blocks.some((b) => b.plan)) PLAN.forEach((p) => found.add(p[2]));
    c.terms = [...found].filter((x) => TERMS[x]);
    c.terms.forEach((x) => BACK[x].chapters.add(c.slug));
  });
  termSlugs.forEach((s) => chMentions([TERMS[s].secs]).forEach((c) => { if (chapterBy[c]) BACK[s].chapters.add(c); }));
  const termTags = (s) => TERMS[s].tags || [];
  /* a chapter carries the tags most of its terms share, at most eight, most shared first */
  CHAPTERS.forEach((c) => {
    const n = {}; c.terms.flatMap(termTags).forEach((g) => { n[g] = (n[g] || 0) + 1; });
    c.tags = Object.keys(n).sort((x, y) => n[y] - n[x] || x.localeCompare(y)).slice(0, 8);
  });
  const TAGS = {};
  termSlugs.forEach((s) => termTags(s).forEach((g) => { (TAGS[g] = TAGS[g] || []).push(s); }));
  const tagNames = Object.keys(TAGS).sort();
  const SRC = {};
  const cite = (list, page) => (list || []).forEach((x) => { (SRC[x] = SRC[x] || new Set()).add(page); });
  termSlugs.forEach((s) => cite(TERMS[s].src, 't-' + s));
  CHAPTERS.forEach((c) => cite(c.src, 'ch-' + c.slug));

  const routes = { home: 1, map: 1, tags: 1, refs: 1, about: 1 };
  tagNames.forEach((g) => { routes['tag-' + g] = 1; });
  CHAPTERS.forEach((c) => { routes['ch-' + c.slug] = 1; });
  termSlugs.forEach((s) => { routes['t-' + s] = 1; });
  const termOrder = termSlugs;
  const pageName = (r) => {
    if (r === 'home') return T(UI.home); if (r === 'map') return T(UI.map); if (r === 'tags') return T(UI.tags);
    if (r === 'refs') return T(UI.refs); if (r === 'about') return T(UI.about);
    if (r.startsWith('tag-')) return '#' + r.slice(4);
    if (r.startsWith('ch-')) { const c = chapterBy[r.slice(3)]; return c.n + '. ' + plain(T(c.t)); }
    return plain(T(TERMS[r.slice(2)].t));
  };

  /* ---------- React Flow: one node type, one edge type, laid out by ELK ---------- */
  const SciNode = ({ data }) => h('div', {
      className: `sci${data.narrow ? ' sci-n' : ''}${data.pulse && !REDUCE ? ' pulse' : ''}${data.href ? ' linkable' : ''}`,
      style: { '--k': KIND[data.kind] || KIND.actor }, title: data.s ? data.t + ': ' + data.s : data.t },
    h(RF.Handle, { type: 'target', position: data.dir === 'RIGHT' ? RF.Position.Left : RF.Position.Top }),
    h('span', { className: 'sci-ico', dangerouslySetInnerHTML: { __html: icon(data.icon, 'w-4 h-4') } }),
    h('span', { className: 'sci-txt' }, h('span', { className: 'sci-t' }, data.t), data.s ? h('span', { className: 'sci-s' }, data.s) : null),
    h(RF.Handle, { type: 'source', position: data.dir === 'RIGHT' ? RF.Position.Right : RF.Position.Bottom }));
  const routePath = (pts) => {
    if (!pts || pts.length < 2) return '';
    const r = 8; let d = `M ${pts[0].x} ${pts[0].y}`;
    for (let i = 1; i < pts.length - 1; i++) {
      const p = pts[i - 1], c = pts[i], n = pts[i + 1];
      const d1 = Math.hypot(c.x - p.x, c.y - p.y) || 1, d2 = Math.hypot(n.x - c.x, n.y - c.y) || 1, k = Math.min(r, d1 / 2, d2 / 2);
      d += ` L ${c.x - (c.x - p.x) / d1 * k} ${c.y - (c.y - p.y) / d1 * k} Q ${c.x} ${c.y} ${c.x + (n.x - c.x) / d2 * k} ${c.y + (n.y - c.y) / d2 * k}`;
    }
    const z = pts[pts.length - 1]; return d + ` L ${z.x} ${z.y}`;
  };
  const RouteEdge = (p) => {
    const k = p.data.kind || 'req', c = EDGE[k] || EDGE.req;
    const path = routePath(p.data.pts);
    const dash = k === 'ctl' ? '3 5' : k === 'fallback' ? '7 5' : k === 'deny' ? '5 4' : k === 'link' ? '2 4' : undefined;
    const dur = (2.4 + (p.data.i % 4) * 0.3) + 's';
    const moving = !REDUCE && (k === 'duplex' || k === 'req');
    return h(React.Fragment, null,
      h(RF.BaseEdge, { id: p.id, path, markerEnd: p.markerEnd, markerStart: p.markerStart,
        style: { stroke: c, strokeWidth: k === 'link' ? 1.2 : 1.8, opacity: 0.95, strokeDasharray: dash },
        label: p.data.l, labelX: p.data.lx, labelY: p.data.ly, labelShowBg: true, labelBgPadding: [6, 3], labelBgBorderRadius: 6,
        labelStyle: { fill: TOKEN('--fig-ink'), fontSize: 12, fontFamily: 'Inter, sans-serif', fontWeight: 500 },
        labelBgStyle: { fill: TOKEN('--fig-bg'), stroke: c, strokeOpacity: 0.55 } }),
      moving ? h('circle', { r: 3.6, fill: c, className: 'packet', style: { color: c } }, h('animateMotion', { dur, repeatCount: 'indefinite', path })) : null,
      moving && k === 'duplex' ? h('circle', { r: 3.2, fill: TOKEN('--teal'), className: 'packet', style: { color: TOKEN('--teal') } },
        h('animateMotion', { dur, begin: (parseFloat(dur) / 2) + 's', repeatCount: 'indefinite', path, keyPoints: '1;0', keyTimes: '0;1', calcMode: 'linear' })) : null);
  };
  const NODE_TYPES = { sci: SciNode };
  const EDGE_TYPES = { route: RouteEdge };
  const measureLabel = (() => { const cx = document.createElement('canvas').getContext('2d'); return (t) => { cx.font = '500 12px Inter, sans-serif'; return Math.ceil(cx.measureText(t).width) + 16; }; })();
  const elk = window.ELK ? new ELK() : null;
  window.__geom = [];
  const roots = [];

  async function mountFlow(el, g) {
    const narrow = el.clientWidth < 520;
    const NW = g.nw || (narrow ? 136 : 204), NH = narrow ? 66 : 64;
    const dir = g.dir || 'DOWN';
    const lab = (e) => (e.l ? plain(T(e.l)) : '');
    const opts = {
      'elk.algorithm': 'layered', 'elk.direction': dir, 'elk.edgeRouting': 'ORTHOGONAL',
      'elk.layered.crossingMinimization.strategy': 'LAYER_SWEEP', 'elk.layered.nodePlacement.strategy': 'NETWORK_SIMPLEX',
      'elk.layered.considerModelOrder.strategy': 'NODES_AND_EDGES', 'elk.layered.cycleBreaking.strategy': 'MODEL_ORDER',
      'elk.spacing.nodeNode': narrow ? '18' : '40', 'elk.layered.spacing.nodeNodeBetweenLayers': narrow ? '54' : '62',
      'elk.spacing.edgeNode': '20', 'elk.spacing.edgeEdge': '14', 'elk.layered.spacing.edgeNodeBetweenLayers': '20',
      'elk.spacing.edgeLabel': '4', 'elk.edgeLabels.inline': 'false', 'elk.layered.edgeLabels.sideSelection': 'SMART_DOWN',
      'elk.layered.mergeEdges': 'false', 'elk.padding': '[top=14,left=14,bottom=14,right=14]'
    };
    const graph = { id: 'root', layoutOptions: Object.assign(opts, g.elk || {}),
      children: g.nodes.map((n) => ({ id: n.id, width: NW, height: NH })),
      edges: g.edges.map((e, i) => ({ id: 'e' + i, sources: [e.s], targets: [e.t],
        labels: lab(e) ? [{ text: lab(e), width: measureLabel(lab(e)), height: 20 }] : [] })) };
    const res = await elk.layout(graph);
    if (!el.isConnected) return;
    const pos = Object.fromEntries(res.children.map((c) => [c.id, c]));
    const route = Object.fromEntries(res.edges.map((e) => {
      const s = (e.sections || [])[0]; const pts = s ? [s.startPoint, ...(s.bendPoints || []), s.endPoint] : [];
      const lb = (e.labels || [])[0];
      return [e.id, { pts, lab: lb ? { x: lb.x, y: lb.y, w: lb.width, h: lb.height } : null, lx: lb ? lb.x + lb.width / 2 : undefined, ly: lb ? lb.y + lb.height / 2 : undefined }];
    }));
    const href = (n) => n.chGo ? '#ch-' + n.chGo : n.go && TERMS[n.go] ? '#t-' + n.go : '';
    const nodes = g.nodes.map((n) => ({ id: n.id, type: 'sci', position: { x: pos[n.id].x, y: pos[n.id].y }, style: { width: NW, height: NH },
      data: { narrow, t: plain(T2(nodeTitle(n))), s: n.s ? plain(T(n.s)) : '', icon: n.icon, kind: n.kind || 'actor', pulse: n.pulse, href: href(n), dir }, ariaLabel: plain(T2(nodeTitle(n))) }));
    const edges = g.edges.map((e, i) => {
      const k = e.kind || 'req', c = EDGE[k] || EDGE.req;
      const m = { type: RF.MarkerType.ArrowClosed, color: c, width: 14, height: 14 };
      return { id: 'e' + i, source: e.s, target: e.t, type: 'route', markerEnd: k === 'link' ? undefined : m, markerStart: k === 'duplex' ? m : undefined,
        data: Object.assign({ kind: k, l: lab(e) || undefined, i }, route['e' + i]) };
    });
    const W = el.clientWidth - 8, fmin = Math.min(g.fitMin || 0.75, narrow ? 0.55 : 1), maxH = g.maxH || 1100;
    /* fit the width, never below the figure's floor; then fit the height cap, whatever it costs */
    const z = Math.min(Math.max(fmin, Math.min(1, W / res.width)), (maxH - 36) / res.height);
    el.style.height = Math.round(Math.max(200, res.height * z + 36)) + 'px';
    window.__geom.push({ id: el.id, page: current, w: res.width, h: res.height, z, cw: W, exempt: g.exempt || '',
      nodes: res.children.map((c) => ({ id: c.id, x: c.x, y: c.y, w: c.width, h: c.height })),
      edges: g.edges.map((e, i) => ({ s: e.s, t: e.t, pts: route['e' + i].pts, lab: route['e' + i].lab })) });
    const root = ReactDOM.createRoot(el);
    root.render(h(RF.default, {
      defaultNodes: nodes, defaultEdges: edges, nodeTypes: NODE_TYPES, edgeTypes: EDGE_TYPES,
      /* the whole ELK drawing, labels and padding included, centred at the zoom computed above */
      defaultViewport: { x: Math.max(0, (el.clientWidth - res.width * z) / 2), y: 8, zoom: z }, minZoom: 0.25, maxZoom: 2.2,
      zoomOnScroll: false, panOnScroll: false, preventScrolling: false, zoomOnPinch: true, zoomOnDoubleClick: false,
      nodesDraggable: false, nodesConnectable: false, elementsSelectable: false, proOptions: { hideAttribution: false },
      onNodeClick: (ev, n) => { if (n.data.href) location.hash = n.data.href.slice(1); }
    }, h(RF.Background, { variant: RF.BackgroundVariant.Dots, gap: 22, size: 1, color: TOKEN('--fig-line') }),
       h(RF.Controls, { showInteractive: false, position: 'bottom-right' })));
    roots.push(root);
  }

  /* ---------- derived graphs ---------- */
  function neighbourhood(slug) {
    const t = TERMS[slug];
    const out = t.out.slice(0, 7);
    const inn = [...BACK[slug].terms].filter((x) => !out.includes(x)).slice(0, 4);
    const chs = [...BACK[slug].chapters].slice(0, 4);
    const nodes = [{ id: slug, kind: GROUP_KIND[t.group], icon: t.icon, t: t.t, s: t.s, pulse: true }];
    const edges = [];
    out.forEach((x) => { nodes.push({ id: x, kind: GROUP_KIND[TERMS[x].group], icon: TERMS[x].icon, t: TERMS[x].t, go: x }); edges.push({ s: slug, t: x, kind: 'req' }); });
    inn.forEach((x) => { nodes.push({ id: 'i:' + x, kind: GROUP_KIND[TERMS[x].group], icon: TERMS[x].icon, t: TERMS[x].t, go: x }); edges.push({ s: 'i:' + x, t: slug, kind: 'link' }); });
    chs.forEach((x) => { const c = chapterBy[x]; nodes.push({ id: 'c:' + x, kind: 'chapter', icon: 'book', t: c.t, tl: c, chGo: x }); edges.push({ s: 'c:' + x, t: slug, kind: 'link' }); });
    return { nodes, edges, dir: 'RIGHT', fitMin: 0.55, exempt: 'neighbourhood', nw: 176 };
  }
  function paperMap() {
    const nodes = CHAPTERS.map((c) => ({ id: 'c:' + c.slug, kind: 'chapter', icon: 'book', t: c.t, tl: c, chGo: c.slug }));
    termSlugs.forEach((s) => nodes.push({ id: s, kind: GROUP_KIND[TERMS[s].group], icon: TERMS[s].icon, t: TERMS[s].t, go: s }));
    const seen = new Set(), edges = [];
    const add = (s, t) => { const k = [s, t].sort().join('|'); if (s !== t && !seen.has(k)) { seen.add(k); edges.push({ s, t, kind: 'link' }); } };
    CHAPTERS.forEach((c) => (c.rel || []).forEach((s) => TERMS[s] && add('c:' + c.slug, s)));
    termSlugs.forEach((s) => (TERMS[s].r || []).forEach((x) => TERMS[x] && add(s, x)));
    return { nodes, edges, dir: 'RIGHT', fitMin: 0.3, maxH: 1600, exempt: 'map', nw: 176, elk: { 'elk.layered.wrapping.strategy': 'MULTI_EDGE', 'elk.aspectRatio': '1.3' } };
  }
  /* a chapter's label is built from its title so the language switch translates it */
  const nodeTitle = (n) => (n.tl ? { en: n.tl.n + '. ' + n.tl.t.en, _c: n.tl } : n.t);
  const T2 = (v) => (v && v._c ? v._c.n + '. ' + plain(T(v._c.t)) : T(v));

  /* ---------- page pieces ---------- */
  let current = 'home', figSeq = 0, secSeq = 0, toc = [];
  const pendingFlows = [], pendingModels = [];
  /* a figure without its own title takes the caption's lead clause, when it has a short one */
  const figTitle = (title, cap) => { if (title) return title; const c = plain(cap || ''); const m = c.match(/^([^:.;]{6,64})[:.;]/); return m ? m[1] : (c.length <= 64 ? c : ''); };
  function figure(title, inner, cap, alt, links) {
    const id = `${current}--f${++figSeq}`;
    return `<figure class="fig" id="${id}" aria-labelledby="${id}-t">
      <div class="fig-bar"><span class="fig-title" id="${id}-t">${T(UI.fig)} ${figSeq}${figTitle(title, cap) ? ': ' + figTitle(title, cap) : ''}</span>
        <span class="fig-btns"><button type="button" class="fig-btn" data-link="${id}" aria-label="${esc(T(UI.copyLink))}">${icon('link', 'w-4 h-4')}</button>
        <button type="button" class="fig-btn" data-max="${id}" aria-pressed="false" aria-label="${esc(T(UI.maximize))}">${icon('max', 'w-4 h-4')}</button></span></div>
      <div class="fig-body">${inner}</div>
      ${cap ? `<figcaption class="fig-cap${plain(cap) === figTitle(title, cap) ? ' sr-only' : ''}">${cap}</figcaption>` : ''}
      ${alt ? `<details class="fig-alt"><summary>${T(UI.describe)}</summary><p>${alt}</p></details>` : ''}
      ${links ? `<div class="fig-links">${links}</div>` : ''}
    </figure>`;
  }
  function flowFigure(g, title, cap) {
    const id = 'flow-' + current + '-' + (figSeq + 1);
    pendingFlows.push([id, g]);
    const links = [...new Map(g.nodes.filter((n) => n.go || n.chGo).map((n) => [n.chGo ? 'ch-' + n.chGo : 't-' + n.go, n])).entries()]
      .filter(([r]) => routes[r]).map(([r, n]) => `<a href="#${r}">${plain(T2(nodeTitle(n)))}</a>`).join(' · ');
    const alt = g.alt ? T(g.alt) : '';
    return figure(title, `<div class="flow" id="${id}" role="img" aria-label="${esc(plain(cap || title))}"></div>`, cap, alt, links);
  }
  function modelFigure(name) {
    const M = MODELS[name]; if (!M) return '';
    const id = 'model-' + name;
    pendingModels.push([name, id]);
    return figure(T(MUI[name].title), M.html(id, T, MUI[name]), T(MUI[name].cap), T(MUI[name].alt), '');
  }
  const chip = (s) => TERMS[s] ? `<a class="badge" href="#t-${s}">${plain(T(TERMS[s].t))}</a>` : chapterBy[s] ? `<a class="badge" href="#ch-${s}">${chapterBy[s].n}. ${plain(T(chapterBy[s].t))}</a>` : '';
  const tagChip = (g) => `<a class="badge" href="#tag-${g}">#${g}</a>`;
  const card = (href, ic, title, desc) => `<a class="card" href="${href}"><span class="card-ico">${icon(ic)}</span><span><span class="card-t">${title}</span><span class="card-d">${desc}</span></span></a>`;
  const sec = (title, body) => { const id = `${current}--s${++secSeq}`; toc.push([id, plain(title)]); return `<h2 id="${id}" class="sec">${title}</h2>${body || ''}`; };
  const crumbs = (items) => `<nav class="crumbs" aria-label="${esc(T(UI.breadcrumb))}"><ol>${items.map((x, i) => `<li>${i ? icon('chev', 'w-3.5 h-3.5 -rotate-90') : ''}${x[1] ? `<a href="#${x[1]}">${x[0]}</a>` : `<span aria-current="page">${x[0]}</span>`}</li>`).join('')}</ol></nav>`;
  const words = (v) => plain(strOf(v)).split(/\s+/).length;
  const minutes = (v) => Math.max(1, Math.round(words(v) / 220));
  function header(cr, eyebrow, title, perex, meta) {
    return crumbs(cr) + `<header><p class="eyebrow">${eyebrow}</p><h1 class="h1" tabindex="-1">${title}</h1>${perex ? `<p class="perex">${perex}</p>` : ''}${meta ? `<p class="meta">${meta}</p>` : ''}</header>`;
  }
  const keybox = (key) => key && key.length ? `<section class="keybox" aria-labelledby="${current}-kp"><h2 id="${current}-kp">${T(UI.keyPoints)}</h2><ul>${key.map((k) => `<li>${T(k)}</li>`).join('')}</ul></section>` : '';
  const tocInline = () => `<details class="toc-inline"><summary>${T(UI.onPage)}</summary><nav class="toc" aria-label="${esc(T(UI.onPage))}">${toc.map(([id, t]) => `<a href="#${id}">${esc(t)}</a>`).join('')}</nav></details>`;
  const sources = (src) => src && src.length ? `<section class="srcs" aria-labelledby="${current}-src"><h2 id="${current}-src">${T(UI.sources)}</h2><ol>${src.map((s) => `<li><code>${esc(s)}</code></li>`).join('')}</ol></section>` : '';
  const wired = (wire) => {
    if (!wire || !wire.length) return '';
    return `<section class="wire" aria-labelledby="${current}-w"><h2 id="${current}-w">${T(UI.wired)}</h2><ul>${wire.map((w) => {
      const v = typeof w.v === 'object' ? T(w.v) : `<code>${esc(w.v)}</code>`;
      return `<li><span class="kind">${T(UI.kinds[w.k] || UI.kinds.doc)}</span><span>${v}${w.note ? ' ' + T(w.note) : ''}</span></li>`;
    }).join('')}</ul></section>`;
  };
  const pn = (prev, next) => `<nav class="pn" aria-label="${esc(T(UI.prev) + ' / ' + T(UI.next))}">${prev ? `<a href="#${prev[0]}"><span>${T(UI.prev)}</span>${prev[1]}</a>` : ''}${next ? `<a class="r" href="#${next[0]}"><span>${T(UI.next)}</span>${next[1]}</a>` : ''}</nav>`;
  const meta = (v, src) => `<span>${minutes(v)}\u00A0${T(UI.minutes)}</span>${src ? `<span>${src.length}\u00A0${T(UI.sourcesN)}</span>` : ''}<span>${T(UI.updated)} ${lang === 'cs' ? BUILT.at.replace(/^(\d{4})-(\d{2})-(\d{2})$/, (m, y, mo, d) => `${+d}.\u00A0${+mo}.\u00A0${y}`) : BUILT.at}</span>`;

  function renderBlock(b, c) {
    if (b.h) return sec(T(b.h));
    if (b.p) { const s = T(b.p); return `<div class="prose">${s.startsWith('<') ? s : '<p>' + s + '</p>'}</div>`; }
    if (b.callout) return `<div class="note">${T(b.callout)}</div>`;
    if (b.cards) return `<div class="cards">${b.cards.map((k) => card(TERMS[k.go] ? '#t-' + k.go : '#ch-' + k.go, TERMS[k.go] ? TERMS[k.go].icon : 'book', T(k.t), T(k.d))).join('')}</div>`;
    if (b.steps) return `<ol class="steps">${b.steps.map((s, i) => `<li><span class="step-n">${i + 1}</span><span>${T(s)}</span></li>`).join('')}</ol>`;
    if (b.flow) return FLOWS[b.flow] ? flowFigure(FLOWS[b.flow], '', T(b.cap)) : '';
    if (b.model) return modelFigure(b.model);
    if (b.code) return `<div class="code"><button type="button" class="copy" data-copy>Copy</button><pre><code>${esc(b.code)}</code></pre></div>`;
    if (b.table) {
      const rows = b.table.rows === 'EVAL' ? EVAL : b.table.rows === 'ACCEPT' ? ACCEPT : b.table.rows;
      const head = b.table.head.map(T);
      return `<div class="tbl-wrap"><table class="tbl stack"><thead><tr>${head.map((x) => `<th scope="col">${x}</th>`).join('')}</tr></thead><tbody>${rows.map((r) => `<tr>${r.map((x, i) => { const v = T(x); return `<td data-l="${esc(plain(head[i] || ''))}"${/^[\d.,\s%–-]+( ?ms| ?s| ?MB)?$/.test(plain(v)) ? ' class="num"' : ''}>${v}</td>`; }).join('')}</tr>`).join('')}</tbody></table></div>`;
    }
    if (b.plan) return `<div class="cards">${PLAN.map((p) => card('#t-' + p[2], 'check', p[0], T(p[1]))).join('')}</div>`;
    if (b.terms) return `<div class="cards">${b.terms.map((s) => card('#t-' + s, TERMS[s].icon, T(TERMS[s].t), T(TERMS[s].s))).join('')}</div>`;
    return '';
  }

  /* ---------- pages ---------- */
  function pageHome() {
    const nFig = Object.keys(FLOWS).length + Object.keys(MODELS).length;
    const kpi = [[CHAPTERS.length, T(UI.chapters)], [termSlugs.length, T(UI.terms)], [nFig, T(UI.figures)], [Object.keys(SRC).length, T(UI.sourcesN)]];
    const parts = Object.keys(PARTS).filter((p) => CHAPTERS.some((c) => c.part === p));
    return `<article>
      <section class="hero"><p class="eyebrow">${T(UI.report)} · MJ-TR-0257</p>
        <h1 class="h1" tabindex="-1">${T(UI.title)}</h1><p class="perex">${T(UI.sub)}</p>
        <div class="flex flex-wrap items-center gap-3 mt-4"><a class="btn-lime" href="#ch-problem">${T(UI.read)} ${icon('arrow', 'w-4 h-4 ml-2')}</a><a class="btn-ghost" href="#map">${T(UI.explore)}</a><span class="status">${T(UI.status)}</span></div></section>
      ${flowFigure(FLOWS.hero, T(UI.short), T(UI.heroCap))}
      <div class="kpis">${kpi.map((k) => `<div class="kpi"><span class="kpi-n">${k[0]}</span><span class="kpi-l">${k[1]}</span></div>`).join('')}</div>
      <section class="abstract" aria-labelledby="abs"><h2 id="abs">${T(UI.abstract)}</h2><p>${T(UI.abstractBody)}</p></section>
      <h2 class="h2x">${T(UI.chapters)}</h2>
      ${parts.map((p) => `<h3 class="h3x">${T(PARTS[p])}</h3><div class="cards">${CHAPTERS.filter((c) => c.part === p).map((c) => `<a class="card" href="#ch-${c.slug}"><span class="card-n">${c.n}</span><span><span class="card-t">${T(c.t)}</span><span class="card-d">${T(c.lead)}</span></span></a>`).join('')}</div>`).join('')}
      <h2 class="h2x">${T(UI.glossary)}</h2>
      ${groupOrder.filter((g) => termSlugs.some((s) => TERMS[s].group === g)).map((g) => `<h3 class="h3x">${T(GROUPS[g])}</h3><div class="cards">${termSlugs.filter((s) => TERMS[s].group === g).map((s) => card('#t-' + s, TERMS[s].icon, T(TERMS[s].t), T(TERMS[s].s))).join('')}</div>`).join('')}
    </article>`;
  }
  function pageChapter(c) {
    const i = c.n - 1, prev = CHAPTERS[i - 1], next = CHAPTERS[i + 1];
    const body = c.blocks.map((b) => renderBlock(b, c)).join('');
    const head = header([[T(UI.home), 'home'], [T(UI.chapters), 'map'], [c.n + '. ' + T(c.t)]], `${T(UI.chapter)} ${c.n} · ${T(PARTS[c.part] || c.e)}`, T(c.t), T(c.lead), meta([c.lead, c.key, c.blocks], c.src));
    return `<article>${head}${c.tags.length ? `<div class="badges">${c.tags.map(tagChip).join('')}</div>` : ''}${keybox(c.key)}%%TOC%%${body}
      ${sources(c.src)}
      <section class="rel" aria-labelledby="${current}-rel"><h2 id="${current}-rel">${T(UI.related)}</h2><div class="badges">${c.terms.map(chip).join('')}</div></section>
      ${pn(prev ? ['ch-' + prev.slug, prev.n + '. ' + T(prev.t)] : ['home', T(UI.home)], next ? ['ch-' + next.slug, next.n + '. ' + T(next.t)] : ['map', T(UI.map)])}</article>`;
  }
  function pageTerm(s) {
    const t = TERMS[s];
    const i = termOrder.indexOf(s), prev = termOrder[i - 1], next = termOrder[i + 1];
    const chs = [...BACK[s].chapters].sort((x, y) => chapterBy[x].n - chapterBy[y].n);
    const body = (t.secs || []).map((x) => sec(T(x.h), `<div class="prose">${T(x.b)}</div>`)).join('');
    const fig = t.fig && FLOWS[t.fig] ? flowFigure(FLOWS[t.fig], '', T(t.figCap || FLOWS[t.fig].cap || t.s)) : '';
    const model = t.model ? modelFigure(t.model) : '';
    const firstSec = body.indexOf('</div>') + 6;
    const head = header([[T(UI.home), 'home'], [T(GROUPS[t.group]), 'tag-' + (termTags(s)[0] || '')], [plain(T(t.t))]], `${T(UI.glossary)} · ${T(GROUPS[t.group])}`, T(t.t), T(t.perex || t.s), meta([t.perex, t.key, t.secs], t.src));
    const neigh = flowFigure(neighbourhood(s), `${T(UI.neighbourhood)}`, T(UI.neighbourhoodCap));
    return `<article>${head.replace(`href="#tag-"`, 'href="#tags"')}${termTags(s).length ? `<div class="badges">${termTags(s).map(tagChip).join('')}</div>` : ''}${keybox(t.key)}%%TOC%%
      ${body.slice(0, firstSec)}${fig}${body.slice(firstSec)}${model}
      ${wired(t.wire)}${sources(t.src)}
      ${sec(T(UI.neighbourhood), neigh)}
      ${chs.length ? `<section class="rel" aria-labelledby="${current}-bl"><h2 id="${current}-bl">${T(UI.backlinks)}</h2><div class="badges">${chs.map(chip).join('')}${[...BACK[s].terms].map(chip).join('')}</div></section>` : ''}
      <section class="rel" aria-labelledby="${current}-rel"><h2 id="${current}-rel">${T(UI.related)}</h2><div class="badges">${t.out.map(chip).join('')}</div></section>
      ${pn(prev ? ['t-' + prev, plain(T(TERMS[prev].t))] : null, next ? ['t-' + next, plain(T(TERMS[next].t))] : null)}</article>`;
  }
  function pageMap() {
    return `<article>${header([[T(UI.home), 'home'], [T(UI.map)]], 'MJ-TR-0257', T(UI.map), T(UI.mapLead))}${flowFigure(paperMap(), T(UI.map), T(UI.mapCap))}</article>`;
  }
  function pageTags() {
    return `<article>${header([[T(UI.home), 'home'], [T(UI.tags)]], 'MJ-TR-0257', T(UI.tags), T(UI.tagsLead))}<div class="cards">${tagNames.map((g) => card('#tag-' + g, 'hub', '#' + g, TAGS[g].map((s) => plain(T(TERMS[s].t))).join(', '))).join('')}</div></article>`;
  }
  function pageTag(g) {
    const ss = TAGS[g], set = new Set(ss);
    const seen = new Set();
    const edges = [];
    ss.forEach((s) => (TERMS[s].r || []).filter((x) => set.has(x)).forEach((x) => { const k = [s, x].sort().join('|'); if (!seen.has(k)) { seen.add(k); edges.push({ s, t: x, kind: 'link' }); } }));
    const graph = { nodes: ss.map((s) => ({ id: s, kind: GROUP_KIND[TERMS[s].group], icon: TERMS[s].icon, t: TERMS[s].t, s: TERMS[s].s, go: s })), edges, exempt: 'tag', fitMin: 0.55 };
    const chs = CHAPTERS.filter((c) => c.tags.includes(g));
    return `<article>${header([[T(UI.home), 'home'], [T(UI.tags), 'tags'], ['#' + g]], T(UI.tag), '#' + g, `${T(UI.tagged)} #${g}: ${ss.length}`)}
      ${ss.length > 1 ? flowFigure(graph, '#' + g, T(UI.mapCap)) : ''}
      <div class="cards">${ss.map((s) => card('#t-' + s, TERMS[s].icon, T(TERMS[s].t), T(TERMS[s].perex || TERMS[s].s))).join('')}</div>
      ${chs.length ? `<section class="rel"><h2>${T(UI.chapters)}</h2><div class="badges">${chs.map((c) => chip(c.slug)).join('')}</div></section>` : ''}</article>`;
  }
  function pageRefs() {
    const keys = Object.keys(SRC).sort((x, y) => x.localeCompare(y));
    return `<article>${header([[T(UI.home), 'home'], [T(UI.refs)]], 'MJ-TR-0257', T(UI.refs), T(UI.refsLead))}
      <div class="tbl-wrap"><table class="tbl stack"><thead><tr><th scope="col">${T(UI.sources)}</th><th scope="col">${T(UI.citedBy)}</th></tr></thead><tbody>
      ${keys.map((k) => `<tr><td data-l="${esc(T(UI.sources))}"><code>${esc(k)}</code></td><td data-l="${esc(T(UI.citedBy))}">${[...SRC[k]].map((p) => `<a href="#${p}">${esc(pageName(p))}</a>`).join(', ')}</td></tr>`).join('')}
      </tbody></table></div></article>`;
  }
  function pageAbout() {
    return `<article>${header([[T(UI.home), 'home'], [T(UI.about)]], 'MJ-TR-0257', T(UI.about), T(ABOUT.lead))}${keybox(ABOUT.key)}%%TOC%%
      ${ABOUT.secs.map((x) => sec(T(x.h), `<div class="prose">${T(x.b)}</div>`)).join('')}</article>`;
  }

  /* ---------- models ---------- */
  const disposers = [];
  function mountModels() {
    pendingModels.splice(0).forEach(([name, id]) => {
      const el = document.getElementById(id); if (!el) return;
      try { const d = MODELS[name].mount(el, T, MUI[name], { REDUCE, MEASURED }); if (d) disposers.push(d); }
      catch (e) { console.error('model ' + name + ' failed: ' + e.message); }
    });
  }

  /* ---------- navigation ---------- */
  const open = new Set(JSON.parse((() => { try { return localStorage.getItem('mjtr-open') || '[]'; } catch (e) { return '[]'; } })()));
  function buildNav() {
    const link = (href, label, ic, n) => `<li><a class="nav-a" href="#${href}" data-nav="${href}">${n ? `<span class="nav-n">${n}</span>` : icon(ic, 'w-4 h-4')}<span>${label}</span></a></li>`;
    const group = (id, title, items) => `<button type="button" class="nav-h" data-group="${id}" aria-expanded="${open.has(id) || id === 'chapters'}" aria-controls="ng-${id}"><span>${title}</span>${icon('chev', 'w-4 h-4')}</button><ul id="ng-${id}" class="space-y-0.5"${open.has(id) || id === 'chapters' ? '' : ' hidden'}>${items}</ul>`;
    $('#navList').innerHTML =
      `<ul class="space-y-0.5">${link('home', T(UI.home), 'crown')}${link('map', T(UI.map), 'mesh')}${link('tags', T(UI.tags), 'hub')}${link('refs', T(UI.refs), 'book')}${link('about', T(UI.about), 'gear')}</ul>` +
      group('chapters', T(UI.chapters), CHAPTERS.map((c) => link('ch-' + c.slug, plain(T(c.t)), null, c.n)).join('')) +
      groupOrder.filter((g) => termSlugs.some((s) => TERMS[s].group === g)).map((g) => group(g, T(GROUPS[g]), termSlugs.filter((s) => TERMS[s].group === g).map((s) => link('t-' + s, plain(T(TERMS[s].t)), TERMS[s].icon)).join(''))).join('') +
      group('tagsg', T(UI.tags), tagNames.map((g) => link('tag-' + g, '#' + g, 'hub')).join(''));
    $('#navSearch').placeholder = T(UI.search); $('#navSearchLabel').textContent = T(UI.search);
    $('#skipLink').textContent = T(UI.skip); $('#navToggleLabel').textContent = T(UI.openNav);
    $('#brandShort').textContent = T(UI.short);
    $('#langGroup').setAttribute('aria-label', T(UI.language)); $('#sidebar').setAttribute('aria-label', T(UI.pagesNav));
    $('#foot').innerHTML = `<p>${T(UI.source)}: <code>.ai/repo/papers/mj-tr-0257-fronting-a-home-origin.md</code> · ADR 0257 · I5176. ${T(UI.updated)} ${BUILT.at}${BUILT.commit ? ' · <code>' + esc(BUILT.commit.slice(0, 12)) + '</code>' : ''}.</p><p>${T(UI.securityBody)}</p>`;
  }
  function markNav(r) {
    $$('[data-nav]').forEach((a) => { if (a.dataset.nav === r) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current'); });
    const cur = $('[data-nav="' + r + '"]');
    if (cur) { const ul = cur.closest('ul[id^=ng-]'); if (ul && ul.hidden) { ul.hidden = false; const b = $(`[aria-controls="${ul.id}"]`); if (b) b.setAttribute('aria-expanded', 'true'); } cur.scrollIntoView({ block: 'nearest' }); }
  }
  function teardown() {
    while (roots.length) { try { roots.pop().unmount(); } catch (e) { /* already gone */ } }
    while (disposers.length) { try { disposers.pop()(); } catch (e) { /* already gone */ } }
    pendingFlows.length = 0; pendingModels.length = 0; figSeq = 0; secSeq = 0; toc = []; window.__geom = [];
    const bd = $('.backdrop'); if (bd) bd.remove(); document.body.classList.remove('noscroll');
  }
  const parse = () => { const raw = decodeURIComponent(location.hash.slice(1)); const [p, anchor] = raw.split('--'); return { page: routes[p] ? p : 'home', anchor: anchor && routes[p] ? raw : '' }; };
  function render() {
    const { page: r, anchor } = parse();
    if (r === current && $('#view article') && anchor) { goAnchor(anchor); return; }
    teardown(); current = r;
    let html = r === 'home' ? pageHome() : r === 'map' ? pageMap() : r === 'tags' ? pageTags() : r === 'refs' ? pageRefs() : r === 'about' ? pageAbout()
      : r.startsWith('tag-') ? pageTag(r.slice(4)) : r.startsWith('ch-') ? pageChapter(chapterBy[r.slice(3)]) : pageTerm(r.slice(2));
    html = html.replace('%%TOC%%', toc.length > 1 ? tocInline() : '');
    const rail = toc.length > 1 ? `<aside class="toc-rail" aria-label="${esc(T(UI.onPage))}"><nav class="toc"><p class="toc-t">${T(UI.onPage)}</p>${toc.map(([id, t]) => `<a href="#${id}">${esc(t)}</a>`).join('')}</nav></aside>` : '';
    $('#view').innerHTML = html + rail;
    document.title = (r === 'home' ? plain(T(UI.title)) : pageName(r)) + ' · MJ-TR-0257';
    const md = $('meta[name="description"]');
    if (md) md.content = plain(r.startsWith('t-') ? T(TERMS[r.slice(2)].perex || TERMS[r.slice(2)].s) : r.startsWith('ch-') ? T(chapterBy[r.slice(3)].lead) : T(UI.sub));
    document.documentElement.lang = lang;
    markNav(r);
    document.body.dataset.ready = '';
    const me = r;
    setTimeout(() => {
      const jobs = pendingFlows.splice(0).map(([id, g]) => { const el = document.getElementById(id); return el ? mountFlow(el, g).catch((e) => console.error('flow ' + id + ': ' + e.message)) : null; });
      mountModels();
      if (anchor) goAnchor(anchor);
      /* the checks wait for this mark: every figure of this page is laid out and every model mounted */
      Promise.all(jobs).then(() => requestAnimationFrame(() => { if (current === me) document.body.dataset.ready = me; }));
    }, 20);
    if (!anchor) { window.scrollTo(0, 0); const h1 = $('#view .h1'); if (h1) h1.focus({ preventScroll: true }); }
    try { const d = window.FlowbiteInstances && FlowbiteInstances.getInstance('Drawer', 'sidebar'); if (d && innerWidth < 1024) d.hide(); } catch (e) { /* no drawer */ }
    watchToc();
  }
  function goAnchor(id) {
    const el = document.getElementById(id); if (!el) return;
    el.scrollIntoView({ block: 'start' });
    if (/--f\d+$/.test(id) && el.classList.contains('fig')) setTimeout(() => setMax(el, true), 400);
    const f = el.matches('h2') ? el : el.querySelector('.fig-title'); if (f) { f.setAttribute('tabindex', '-1'); f.focus({ preventScroll: true }); }
  }
  let tocObs = null;
  function watchToc() {
    if (tocObs) tocObs.disconnect();
    const links = $$('.toc-rail a'); if (!links.length || !window.IntersectionObserver) return;
    tocObs = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting) links.forEach((a) => a.setAttribute('aria-current', String(a.getAttribute('href') === '#' + e.target.id))); }), { rootMargin: '-80px 0px -70% 0px' });
    $$('#view h2.sec').forEach((x) => tocObs.observe(x));
  }
  function setMax(f, on) {
    f.classList.toggle('max', on); document.body.classList.toggle('noscroll', on);
    const b = f.querySelector('[data-max]'); if (b) { b.setAttribute('aria-pressed', String(on)); b.setAttribute('aria-label', T(on ? UI.restore : UI.maximize)); }
    let bd = $('.backdrop'); if (on && !bd) { bd = document.createElement('div'); bd.className = 'backdrop'; bd.addEventListener('click', () => setMax(f, false)); document.body.appendChild(bd); } else if (!on && bd) bd.remove();
    if (on && b) b.focus();
    setTimeout(() => dispatchEvent(new Event('resize')), 60);
  }

  /* ---------- wiring ---------- */
  document.addEventListener('click', (e) => {
    const cp = e.target.closest('[data-copy]');
    if (cp) { const txt = cp.parentElement.querySelector('code').textContent; navigator.clipboard.writeText(txt).then(() => { cp.textContent = 'Copied'; }, () => { cp.textContent = 'Select and copy'; }); }
    const mx = e.target.closest('[data-max]');
    if (mx) { const f = document.getElementById(mx.dataset.max); setMax(f, !f.classList.contains('max')); }
    const lk = e.target.closest('[data-link]');
    if (lk) { const id = lk.dataset.link; history.replaceState(null, '', '#' + id); const u = location.href; navigator.clipboard.writeText(u).then(() => { lk.setAttribute('aria-label', T(UI.copied)); lk.title = T(UI.copied); }, () => { lk.title = u; }); }
    const gb = e.target.closest('[data-group]');
    if (gb) { const ul = document.getElementById('ng-' + gb.dataset.group); const on = ul.hidden; ul.hidden = !on; gb.setAttribute('aria-expanded', String(on)); if (on) open.add(gb.dataset.group); else open.delete(gb.dataset.group); try { localStorage.setItem('mjtr-open', JSON.stringify([...open])); } catch (er) { /* refused */ } }
  });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') $$('.fig.max').forEach((f) => setMax(f, false)); });
  window.addEventListener('beforeprint', () => $$('details').forEach((d) => { d.open = true; }));
  $('#navSearch').addEventListener('input', (e) => {
    const q = e.target.value.toLowerCase().trim();
    $$('#navList li').forEach((li) => { li.hidden = q && !li.textContent.toLowerCase().includes(q); });
    $$('#navList ul[id^=ng-]').forEach((ul) => { if (q) ul.hidden = false; });
  });
  const setLang = (x) => { lang = x; try { localStorage.setItem('mjtr-lang', x); } catch (e) { /* refused */ }
    $('#langEn').setAttribute('aria-pressed', String(x === 'en')); $('#langCs').setAttribute('aria-pressed', String(x === 'cs'));
    const y = scrollY; buildNav(); current = ''; render(); window.scrollTo(0, y); };
  $('#langEn').addEventListener('click', () => setLang('en'));
  $('#langCs').addEventListener('click', () => setLang('cs'));
  addEventListener('hashchange', render);
  $('#langEn').setAttribute('aria-pressed', String(lang === 'en')); $('#langCs').setAttribute('aria-pressed', String(lang === 'cs'));
  document.documentElement.lang = lang;
  buildNav();
  current = '';
  render();
}
