/* MJ-TR-0257 — the reader. Everything on screen is derived from data.js. */
{
  const h = React.createElement;
  const RF = window.ReactFlow;
  const REDUCE = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const $ = (s, r = document) => r.querySelector(s);
  const TONE = { lime: '#bef264', cyan: '#5eead4', violet: '#a78bfa', rose: '#fb7185', amber: '#fbbf24', muted: '#64748b', base: '#7dd3fc' };
  const ICONS = {
    user: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm-7 8a7 7 0 0 1 14 0',
    gate: 'M4 20V8l8-4 8 4v12M9 20v-6h6v6',
    ship: 'M3 15l9 5 9-5M5 14V8l7-4 7 4v6M12 4v16',
    server: 'M4 5h16v5H4zM4 14h16v5H4zM8 7.5h.01M8 16.5h.01',
    wall: 'M3 6h18M3 12h18M3 18h18M8 6v6M16 6v6M12 12v6',
    radar: 'M12 12l6-6M12 3a9 9 0 1 0 9 9M12 7a5 5 0 1 0 5 5',
    relay: 'M4 12h4l2-5 4 10 2-5h4',
    chip: 'M7 7h10v10H7zM10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4',
    lock: 'M6 11h12v9H6zM8 11V8a4 4 0 0 1 8 0v3',
    mesh: 'M5 6a2 2 0 1 0 0 .1M19 6a2 2 0 1 0 0 .1M12 18a2 2 0 1 0 0 .1M6.5 7.5l4.5 9M17.5 7.5l-4.5 9M7 6h10',
    plug: 'M9 3v5M15 3v5M7 8h10v4a5 5 0 0 1-10 0zM12 17v4',
    key: 'M15 7a4 4 0 1 1-3.9 5H3v3h3v-3h3',
    shield: 'M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z',
    route: 'M5 19a2 2 0 1 0 0-.1M19 5a2 2 0 1 0 0-.1M7 18h6a3 3 0 0 0 0-6h-2a3 3 0 0 1 0-6h6',
    pulse: 'M3 12h4l2-6 4 12 2-6h6',
    book: 'M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3zM5 17a3 3 0 0 1 3-3h11',
    door: 'M6 21V4h12v17M3 21h18M14 12h.01',
    cloud: 'M7 18a5 5 0 1 1 1-9.9A6 6 0 0 1 19 10a4 4 0 0 1 0 8z',
    hub: 'M12 12a3 3 0 1 0 0-.1M12 3v6M12 15v6M3 12h6M15 12h6',
    crown: 'M3 8l4 4 5-7 5 7 4-4-2 11H5z',
    api: 'M8 7l-5 5 5 5M16 7l5 5-5 5M14 4l-4 16',
    glyph: 'M4 18L12 4l8 14zM8 13h8',
    gear: 'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M5 19l2-2M17 7l2-2',
    cpu: 'M6 6h12v12H6zM9 9h6v6H9z',
    hat: 'M4 17h16M6 17l2-9h8l2 9M9 8a3 3 0 0 1 6 0',
    alert: 'M12 3l10 18H2zM12 10v4M12 17h.01',
    clock: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 3',
    bolt: 'M13 2L4 14h7l-1 8 9-12h-7z',
    file: 'M6 3h8l4 4v14H6zM14 3v4h4',
    check: 'M4 12l5 5L20 6'
  };
  const icon = (n, cls = 'w-5 h-5') => `<svg class="${cls}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${ICONS[n] || ICONS.hub}"/></svg>`;

  let lang = 'en';
  const tr = (en) => (lang === 'cs' && typeof CS !== 'undefined' && CS[en]) || en;
  try { lang = localStorage.getItem('mjtr-lang') === 'cs' ? 'cs' : 'en'; } catch (e) { /* storage may be refused */ }
  const T = (v) => (v && typeof v === 'object' && 'en' in v ? v[lang] : v);

  /* ---------- derived structure ---------- */
  const termSlugs = Object.keys(TERMS);
  const chapterBy = Object.fromEntries(CHAPTERS.map((c, i) => [c.slug, Object.assign(c, { n: i + 1 })]));
  /* backlinks are inferred: who mentions a term in its relations, its prose or its figures */
  const BACK = Object.fromEntries(termSlugs.map((s) => [s, { terms: new Set(), chapters: new Set() }]));
  const mentions = (html) => [...String(html).matchAll(/#t-([a-z0-9-]+)/g)].map((m) => m[1]);
  termSlugs.forEach((s) => {
    const t = TERMS[s];
    new Set([...t.r, ...mentions(t.b.en)]).forEach((x) => { if (BACK[x] && x !== s) BACK[x].terms.add(s); });
  });
  CHAPTERS.forEach((c) => {
    const found = new Set(c.rel);
    c.blocks.forEach((b) => {
      mentions(JSON.stringify(b)).forEach((x) => found.add(x));
      if (b.flow) FLOWS[b.flow].nodes.forEach((n) => n.go && found.add(n.go));
      (b.cards || []).forEach((k) => k.go && found.add(k.go));
      (b.terms || []).forEach((x) => found.add(x));
    });
    c.terms = [...found].filter((x) => TERMS[x]);
    c.terms.forEach((x) => BACK[x].chapters.add(c.slug));
  });

  /* tags: each term's own, each chapter's inferred from its terms */
  const D = (s) => (typeof DEEP !== 'undefined' && DEEP[s]) || null;
  const termTags = (s) => (D(s) && D(s).tags) || [];
  CHAPTERS.forEach((c) => { c.tags = [...new Set(c.terms.flatMap(termTags))].sort(); });
  const TAGS = {};
  termSlugs.forEach((s) => termTags(s).forEach((g) => { (TAGS[g] = TAGS[g] || []).push(s); }));
  const tagNames = Object.keys(TAGS).sort();

  const routes = { home: true, map: true, tags: true };
  tagNames.forEach((g) => { routes['tag-' + g] = true; });
  CHAPTERS.forEach((c) => { routes['ch-' + c.slug] = true; });
  termSlugs.forEach((s) => { routes['t-' + s] = true; });

  /* ---------- React Flow: one node type, one edge type ---------- */
  const SciNode = ({ data }) => h('div', {
      className: `sci tone-${data.tone}${data.pulse && !REDUCE ? ' pulse' : ''}${data.go || data.chGo ? ' linkable' : ''}`,
      title: data.s ? data.t + ' — ' + data.s : data.t },
    h(RF.Handle, { type: 'target', position: RF.Position.Top }),
    h('span', { className: 'sci-ico', dangerouslySetInnerHTML: { __html: icon(data.icon, 'w-4 h-4') } }),
    h('span', { className: 'sci-txt' }, h('span', { className: 'sci-t' }, data.t), data.s ? h('span', { className: 'sci-s' }, data.s) : null),
    h(RF.Handle, { type: 'source', position: RF.Position.Bottom }));
  /* edges are drawn exactly along the route ELK computed: no crossing it did not choose, no overlap */
  const routePath = (pts) => {
    if (!pts || pts.length < 2) return '';
    const r = 8; let d = `M ${pts[0].x} ${pts[0].y}`;
    for (let i = 1; i < pts.length - 1; i++) {
      const p = pts[i - 1], c = pts[i], n = pts[i + 1];
      const d1 = Math.hypot(c.x - p.x, c.y - p.y), d2 = Math.hypot(n.x - c.x, n.y - c.y), k = Math.min(r, d1 / 2, d2 / 2);
      const a1 = { x: c.x - (c.x - p.x) / d1 * k, y: c.y - (c.y - p.y) / d1 * k }, a2 = { x: c.x + (n.x - c.x) / d2 * k, y: c.y + (n.y - c.y) / d2 * k };
      d += ` L ${a1.x} ${a1.y} Q ${c.x} ${c.y} ${a2.x} ${a2.y}`;
    }
    const z = pts[pts.length - 1]; return d + ` L ${z.x} ${z.y}`;
  };
  const RouteEdge = (p) => {
    const c = TONE[p.data.tone] || TONE.muted;
    const path = routePath(p.data.pts);
    return h(React.Fragment, null,
      h(RF.BaseEdge, { id: p.id, path, markerEnd: p.markerEnd,
        style: { stroke: c, strokeWidth: 1.7, opacity: 0.92, strokeDasharray: p.data.dashed ? '6 5' : undefined },
        label: p.data.l, labelX: p.data.lx, labelY: p.data.ly, labelShowBg: true, labelBgPadding: [6, 3], labelBgBorderRadius: 6,
        labelStyle: { fill: '#dbe6fb', fontSize: 12, fontFamily: 'Inter, sans-serif', fontWeight: 500 },
        labelBgStyle: { fill: '#0b1324', stroke: c, strokeOpacity: 0.5 } }),
      p.data.pulse && !REDUCE ? h('circle', { r: 3.6, fill: c, className: 'packet' },
        h('animateMotion', { dur: (2.2 + (p.data.i % 4) * 0.35) + 's', repeatCount: 'indefinite', path })) : null);
  };
  const NODE_TYPES = { sci: SciNode };
  const EDGE_TYPES = { route: RouteEdge };
  const NW = 204, NH = 58;
  const measure = (() => { const cx = document.createElement('canvas').getContext('2d'); return (t) => { cx.font = '500 12px Inter, sans-serif'; return Math.ceil(cx.measureText(t).width) + 14; }; })();
  const ELK_OPTS = {
    'elk.algorithm': 'layered', 'elk.direction': 'DOWN', 'elk.edgeRouting': 'ORTHOGONAL',
    'elk.layered.crossingMinimization.strategy': 'LAYER_SWEEP', 'elk.layered.nodePlacement.strategy': 'NETWORK_SIMPLEX',
    'elk.layered.considerModelOrder.strategy': 'NODES_AND_EDGES',
    'elk.spacing.nodeNode': '44', 'elk.layered.spacing.nodeNodeBetweenLayers': '64', 'elk.spacing.edgeNode': '22',
    'elk.spacing.edgeEdge': '14', 'elk.layered.spacing.edgeNodeBetweenLayers': '22', 'elk.spacing.edgeLabel': '6',
    'elk.edgeLabels.placement': 'CENTER', 'elk.layered.edgeLabels.sideSelection': 'SMART_DOWN',
    'elk.padding': '[top=16,left=16,bottom=16,right=16]'
  };
  const elk = window.ELK ? new ELK() : null;

  const roots = [];
  async function mountFlow(el, g) {
    const lab = (e) => (e.l ? T(e.l) : '');
    const graph = { id: 'root', layoutOptions: Object.assign({}, ELK_OPTS, g.dir ? { 'elk.direction': g.dir } : {}, g.elk || {}),
      children: g.nodes.map((n) => ({ id: n.id, width: NW, height: NH })),
      edges: g.edges.map((e, i) => ({ id: 'e' + i, sources: [e.s], targets: [e.t],
        labels: lab(e) ? [{ text: lab(e), width: measure(lab(e)), height: 20 }] : [] })) };
    const res = await elk.layout(graph);
    if (!el.isConnected) return;
    const pos = Object.fromEntries(res.children.map((c) => [c.id, c]));
    const route = Object.fromEntries(res.edges.map((e) => {
      const s = (e.sections || [])[0]; const pts = s ? [s.startPoint, ...(s.bendPoints || []), s.endPoint] : [];
      const lb = (e.labels || [])[0];
      return [e.id, { pts, lx: lb ? lb.x + lb.width / 2 : undefined, ly: lb ? lb.y + lb.height / 2 : undefined }];
    }));
    const nodes = g.nodes.map((n) => ({ id: n.id, type: 'sci', position: { x: pos[n.id].x, y: pos[n.id].y }, style: { width: NW },
      data: { t: T(n.t), s: n.s ? T(n.s) : '', icon: n.icon, tone: n.tone || 'base', pulse: n.pulse, go: n.go, chGo: n.chGo }, ariaLabel: T(n.t) }));
    const edges = g.edges.map((e, i) => ({ id: 'e' + i, source: e.s, target: e.t, type: 'route',
      data: Object.assign({ tone: e.tone || 'muted', pulse: e.pulse, dashed: e.dashed, l: lab(e) || undefined, i }, route['e' + i]),
      markerEnd: { type: RF.MarkerType.ArrowClosed, color: TONE[e.tone || 'muted'], width: 15, height: 15 } }));
    /* size the frame to the laid-out figure: readable type first, pan when the screen is narrower */
    const W = el.clientWidth - 16, fmin = g.fitMin || 0.7;
    const z = Math.max(fmin, Math.min(1, W / res.width));
    el.style.height = Math.round(Math.min(g.maxH || 900, Math.max(220, res.height * z + 24))) + 'px';
    const root = ReactDOM.createRoot(el);
    root.render(h(RF.default, {
      defaultNodes: nodes, defaultEdges: edges, nodeTypes: NODE_TYPES, edgeTypes: EDGE_TYPES,
      fitView: true, fitViewOptions: { padding: 0.04, minZoom: fmin, maxZoom: 1 }, minZoom: 0.3, maxZoom: 2.2,
      zoomOnScroll: false, panOnScroll: false, preventScrolling: false, zoomOnPinch: true, zoomOnDoubleClick: false,
      nodesDraggable: false, nodesConnectable: false, elementsSelectable: true,
      onNodeClick: (ev, n) => { if (n.data.chGo) location.hash = 'ch-' + n.data.chGo; else if (n.data.go) location.hash = 't-' + n.data.go; }
    }, h(RF.Background, { variant: RF.BackgroundVariant.Dots, gap: 22, size: 1, color: '#22324f' }),
       h(RF.Controls, { showInteractive: false, position: 'bottom-right' })));
    roots.push(root);
  }

  /* ---------- graphs inferred from the tables ---------- */
  function neighbourhood(slug) {
    const out = TERMS[slug].r.filter((x) => TERMS[x]);
    const inn = [...BACK[slug].terms].filter((x) => !out.includes(x)).slice(0, 6);
    const chs = [...BACK[slug].chapters];
    const nodes = [{ id: slug, x: 2.1, y: 0, t: TERMS[slug].t, s: TERMS[slug].s, icon: TERMS[slug].icon, tone: 'lime', pulse: true }];
    const edges = [];
    const col = (list, x, mk) => list.forEach((id, i) => { const n = mk(id); n.x = x; n.y = (i - (list.length - 1) / 2) * 1.05; nodes.push(n); });
    col(out, 4.2, (id) => ({ id, t: TERMS[id].t, icon: TERMS[id].icon, go: id, tone: 'cyan' }));
    col([...inn.map((x) => 'i:' + x), ...chs.map((x) => 'c:' + x)], 0, (id) => {
      const [k, x] = id.split(':');
      return k === 'c' ? { id, t: L(chapterBy[x].n + ' · ' + chapterBy[x].t.en, chapterBy[x].n + ' · ' + chapterBy[x].t.cs), icon: 'book', tone: 'violet', ch: x }
                       : { id, t: TERMS[x].t, icon: TERMS[x].icon, go: x };
    });
    out.forEach((id) => edges.push({ s: slug, t: id, tone: 'cyan', pulse: true }));
    inn.forEach((x) => edges.push({ s: 'i:' + x, t: slug, tone: 'muted' }));
    chs.forEach((x) => edges.push({ s: 'c:' + x, t: slug, tone: 'violet', dashed: true }));
    const rows = Math.max(out.length, inn.length + chs.length, 1);
    return { h: 400, nodes, edges, dir: 'RIGHT', maxH: 1600 };
  }
  function paperMap() {
    const groups = Object.keys(GROUPS);
    const nodes = CHAPTERS.map((c, i) => ({ id: 'c:' + c.slug, x: i * 1.15, y: 0, t: L(c.n + ' · ' + c.t.en, c.n + ' · ' + c.t.cs), icon: 'book', tone: 'violet', ch: c.slug }));
    const placed = {};
    groups.forEach((g, gi) => termSlugs.filter((s) => TERMS[s].group === g).forEach((s, k) => {
      nodes.push({ id: s, x: k * 1.25 + (gi % 2) * 0.55, y: 1.9 + gi * 1.15, t: TERMS[s].t, icon: TERMS[s].icon, go: s, tone: { network: 'cyan', edge: 'lime', home: 'cyan', security: 'rose', system: 'violet' }[g] });
      placed[s] = true;
    }));
    const edges = [];
    CHAPTERS.forEach((c) => c.rel.forEach((s) => placed[s] && edges.push({ s: 'c:' + c.slug, t: s, tone: 'violet' })));
    termSlugs.forEach((s) => TERMS[s].r.forEach((x) => placed[x] && edges.push({ s, t: x, tone: 'muted', pulse: s === 'edge' || s === 'origin' })));
    const es = undirected(edges); edges.length = 0; edges.push(...es);
    return { h: 720, nodes, edges, dir: 'RIGHT', fitMin: 0.3, maxH: 1700, elk: { 'elk.layered.wrapping.strategy': 'MULTI_EDGE', 'elk.aspectRatio': '1.4' } };
  }
  /* chapter nodes navigate to chapters, not terms */
  const flowFor = (g) => ({ h: g.h, dir: g.dir, elk: g.elk, fitMin: g.fitMin, maxH: g.maxH, nodes: g.nodes.map((n) => (n.ch ? Object.assign({}, n, { go: null, chGo: n.ch }) : n)), edges: g.edges });

  /* ---------- page pieces ---------- */
  const frame = (id, title, inner, cap, links) => `
    <figure id="${id}" class="fig my-8">
      <div class="fig-bar"><span class="fig-title">${title}</span>
        <button type="button" class="fig-max" data-max="${id}" aria-label="${T(UI.maximize)}">${icon('route', 'w-4 h-4 hidden')}<span>⤢</span></button></div>
      <div class="fig-body">${inner}</div>
      ${cap ? `<figcaption class="fig-cap">${cap}</figcaption>` : ''}
      ${links ? `<div class="fig-links"><span>${T(UI.inFigure)}:</span> ${links}</div>` : ''}
    </figure>`;
  let flowSeq = 0; const pendingFlows = [];
  function flowBlock(g, title, cap) {
    const id = 'flow-' + (++flowSeq);
    const fg = flowFor(g);
    pendingFlows.push([id, fg]);
    const links = fg.nodes.filter((n) => n.go || n.chGo).map((n) => `<a href="#${n.chGo ? 'ch-' + n.chGo : 't-' + n.go}">${T(n.t)}</a>`).join(' · ');
    return frame(id + '-f', title, `<div class="flow" id="${id}" style="height:${g.h}px" role="img" aria-label="${title}. ${T(UI.hint)}"></div><p class="fig-hint">${T(UI.hint)}</p>`, cap, links);
  }
  const chip = (s) => TERMS[s] ? `<a class="chip" href="#t-${s}">${icon(TERMS[s].icon, 'w-3.5 h-3.5')}${T(TERMS[s].t)}</a>`
                               : `<a class="chip" href="#ch-${s}">${T(chapterBy[s].t)}</a>`;
  const tagChip = (g) => `<a class="tag" href="#tag-${g}">#${g}</a>`;
  /* a relation stated both ways is one edge, drawn once */
  const undirected = (es) => { const seen = new Set(); return es.filter((e) => { const k = [e.s, e.t].sort().join('|'); if (seen.has(k)) return false; seen.add(k); return true; }); };
  function pageTags() {
    return header('MJ-TR-0257', tr('Tags'), tr('Every tag is derived from the terms that carry it; chapters inherit the tags of their terms.')) +
      `<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">${tagNames.map((g) => card('#tag-' + g, 'hub', '#' + g, TAGS[g].map((s) => T(TERMS[s].t)).join(', '))).join('')}</div>`;
  }
  function pageTag(g) {
    const ss = TAGS[g], set = new Set(ss);
    const graph = { h: 300, nodes: ss.map((s) => ({ id: s, t: TERMS[s].t, s: TERMS[s].s, icon: TERMS[s].icon, go: s, tone: 'cyan' })),
      edges: undirected(ss.flatMap((s) => TERMS[s].r.filter((x) => set.has(x)).map((x) => ({ s, t: x, tone: 'muted', pulse: true })))) };
    const chs = CHAPTERS.filter((c) => c.tags.includes(g));
    return header(tr('Tag'), '#' + g, (tr('Terms tagged ')) + g + ' · ' + ss.length) +
      flowBlock(graph, '#' + g, tr('How the terms of this tag relate, derived from their relations.')) +
      `<div class="grid gap-3 sm:grid-cols-2">${ss.map((s) => card('#t-' + s, TERMS[s].icon, T(TERMS[s].t), D(s) ? T(D(s).perex) : T(TERMS[s].s))).join('')}</div>` +
      (chs.length ? `<section class="mt-8"><p class="eyebrow">${tr('Chapters')}</p><div class="flex flex-wrap gap-2 mt-2">${chs.map((c) => chip(c.slug)).join('')}</div></section>` : '');
  }
  const card = (href, ic, title, desc) => `<a class="card" href="${href}"><span class="card-ico">${icon(ic)}</span><span><span class="card-t">${title}</span><span class="card-d">${desc}</span></span></a>`;

  function renderBlock(b, c) {
    if (b.p) return `<div class="prose-x"><p>${T(b.p)}</p></div>`;
    if (b.callout) return `<div class="callout">${T(b.callout)}</div>`;
    if (b.cards) return `<div class="grid gap-3 sm:grid-cols-2 my-6">${b.cards.map((k) => card('#t-' + k.go, TERMS[k.go].icon, T(k.t), T(k.d))).join('')}</div>`;
    if (b.steps) return `<ol class="steps">${b.steps.map((s, i) => `<li><span class="step-n">${i + 1}</span><span>${T(s)}</span></li>`).join('')}</ol>`;
    if (b.flow) return flowBlock(FLOWS[b.flow], `${tr('Figure')} ${c.n}`, T(b.cap));
    if (b.code) return `<div class="code"><button type="button" class="copy" data-copy>Copy</button><pre><code>${b.code.replace(/[&<>]/g, (m) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' }[m]))}</code></pre></div>`;
    if (b.table === 'eval') return `<div class="scroll my-6"><table class="tbl stack"><thead><tr><th>${tr('Property')}</th><th>Test</th><th>${tr('Pass condition')}</th></tr></thead><tbody>${EVAL.map((r) => `<tr><td><strong>${T(r[0])}</strong></td><td>${T(r[1])}</td><td class="ok">${T(r[2])}</td></tr>`).join('')}</tbody></table></div>`;
    if (b.matrix) { const rows = b.matrix.rows === 'ACCEPT' ? ACCEPT : b.matrix.rows; return `<div class="scroll my-6"><table class="tbl stack"><thead><tr>${b.matrix.head.map((x) => `<th>${T(x)}</th>`).join('')}</tr></thead><tbody>${rows.map((r) => `<tr>${r.map((c, i) => `<td${i ? ' class="ok"' : ''}>${T(c)}</td>`).join('')}</tr>`).join('')}</tbody></table></div>`; }
    if (b.plan) return `<h2 class="h2">${T(UI.plan)}</h2><div class="grid gap-3 sm:grid-cols-2 my-4">${PLAN.map((p) => card('#t-' + p.go, 'check', p.id, T(p.t))).join('')}</div>`;
    if (b.terms) return `<div class="grid gap-3 sm:grid-cols-2 my-6">${b.terms.map((s) => card('#t-' + s, TERMS[s].icon, T(TERMS[s].t), T(TERMS[s].s))).join('')}</div>`;
    if (b.model === 'nat') return frame('m-nat', tr('Model · NAT traversal'), `
      <div id="natCanvas" class="canvas" style="height:300px" role="img" aria-label="${tr('Animated model: a request goes from the client through the edge and the tunnel to proton behind its NAT; an anonymous request is refused at the edge.')}"></div>
      <div class="ctrls"><button type="button" class="btn-lime" id="natSend">${tr('Send a request')}</button>
        <span class="seg" role="group" aria-label="auth"><button type="button" id="natAuthOn" aria-pressed="true">${tr('with token')}</button><button type="button" id="natAuthOff" aria-pressed="false">${tr('anonymous')}</button></span>
        <span class="seg" role="group" aria-label="path"><button type="button" id="natDirect" aria-pressed="true">${tr('direct')}</button><button type="button" id="natDerp" aria-pressed="false">DERP</button></span>
        <output id="natStatus" class="readout" aria-live="polite">idle</output></div>`, tr('The home box accepts no inbound connection; the tunnel is dialed from the inside out.'));
    if (b.model === 'hats') return frame('m-hats', tr('Model · five hats'), `
      <div class="grid gap-4 md:grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)] items-stretch">
        <div class="grid grid-cols-5 md:grid-cols-1 gap-2" role="tablist" aria-label="hats">${Object.keys(HATS).map((k, i) => `<button type="button" role="tab" class="hat" data-hat="${k}" aria-selected="${i === 0}">${T(HATS[k].t)}</button>`).join('')}</div>
        <div class="hat-panel" role="tabpanel" aria-live="polite"><div class="hat-name" id="hatName"></div><p id="hatDesc"></p><a id="hatGo" class="chip mt-3" href="#">→</a></div></div>`,
      tr('Every function is the same reverse proxy, configured differently.'));
    if (b.model === 'lat') return frame('m-lat', tr('Model · latency simulator'), `
      <div class="flex justify-end"><output id="latP95" class="readout" aria-live="polite">—</output></div>
      <div id="latChart" class="echart" style="height:300px" role="img" aria-label="${tr('Stacked bar of the five legs of a request; one measured term, the rest projected.')}"></div>
      <div class="ctrls grid sm:grid-cols-2 gap-3">
        <label class="rng"><span>${tr('edge → origin RTT')}</span><input id="latRtt" type="range" min="2" max="160" value="61"><output id="latRttV">61</output></label>
        <label class="rng"><span>${tr('origin service')}</span><input id="latSvc" type="range" min="1" max="120" value="6"><output id="latSvcV">6</output></label>
        <span class="seg" role="group" aria-label="path"><button type="button" id="latDirect" aria-pressed="true">${tr('direct')}</button><button type="button" id="latDerp" aria-pressed="false">DERP</button></span>
        <span class="seg" role="group" aria-label="region"><button type="button" data-region="61" aria-pressed="true">${tr('same region')}</button><button type="button" data-region="95" aria-pressed="false">${tr('far')}</button><button type="button" data-region="150" aria-pressed="false">${tr('transatlantic')}</button></span>
      </div>`, tr('An illustrative scenario, not a measurement: in green the observed 61 ms RTT, the rest assumptions. I5182 records real distributions.'));
    return '';
  }

  const header = (eyebrow, title, lead) => `<header class="mb-6"><p class="eyebrow">${eyebrow}</p><h1 class="h1" tabindex="-1">${title}</h1>${lead ? `<p class="lead">${lead}</p>` : ''}</header>`;

  function pageHome() {
    return `
      <section class="hero">
        <p class="eyebrow">Majordomus Technical Report · MJ-TR-0257</p>
        <h1 class="h1 hero-t" tabindex="-1">${T(UI.title)}</h1>
        <p class="lead max-w-3xl">${T(UI.sub)}</p>
        <div class="flex flex-wrap gap-3 mt-5"><a class="btn-lime" href="#ch-problem">${T(UI.read)} →</a><a class="btn-ghost" href="#map">${T(UI.explore)}</a><span class="status">${T(UI.status)}</span></div>
      </section>
      ${flowBlock(FLOWS.hero, tr('The whole system, in motion'), tr('A request from the client through the edge, the userspace tailnet and the home NAT to proton and the fleet; DERP is the fallback.'))}
      <div class="grid grid-cols-2 lg:grid-cols-4 gap-3 my-8">${UI.kpi.map((k, i) => `<div class="kpi"><span class="kpi-n ${i === 1 ? 'text-lime' : ''}">${k[0]}</span><span class="kpi-l">${T(k[1])}</span></div>`).join('')}</div>
      <section class="abstract"><p class="eyebrow">${T(UI.abstract)}</p><p>${T(UI.abstractBody)}</p></section>
      <h2 class="h2">${T(UI.chapters)}</h2>
      <div class="grid gap-3 md:grid-cols-2">${CHAPTERS.map((c) => `<a class="card" href="#ch-${c.slug}"><span class="card-n">${c.n}</span><span><span class="card-t">${T(c.t)}</span><span class="card-d">${T(c.lead)}</span></span></a>`).join('')}</div>
      <h2 class="h2">${T(UI.glossary)}</h2>
      ${Object.keys(GROUPS).map((g) => `<h3 class="h3">${T(GROUPS[g])}</h3><div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">${termSlugs.filter((s) => TERMS[s].group === g).map((s) => card('#t-' + s, TERMS[s].icon, T(TERMS[s].t), D(s) ? T(D(s).perex) : T(TERMS[s].s))).join('')}</div>`).join('')}`;
  }
  function pageChapter(c) {
    const i = c.n - 1, prev = CHAPTERS[i - 1], next = CHAPTERS[i + 1];
    return header(`${tr('Chapter')} ${c.n} · ${T(c.e)}`, T(c.t), T(c.lead)) +
      (c.tags.length ? `<div class="flex flex-wrap gap-2 -mt-2 mb-6">${c.tags.map(tagChip).join('')}</div>` : '') +
      c.blocks.map((b) => renderBlock(b, c)).join('') +
      `<section class="mt-10"><p class="eyebrow">${T(UI.related)}</p><div class="flex flex-wrap gap-2 mt-2">${c.terms.map(chip).join('')}</div></section>` +
      `<nav class="pn" aria-label="${T(UI.chapters)}">${prev ? `<a href="#ch-${prev.slug}"><span>${T(UI.prev)}</span>${T(prev.t)}</a>` : '<span></span>'}${next ? `<a class="r" href="#ch-${next.slug}"><span>${T(UI.next)}</span>${T(next.t)}</a>` : `<a class="r" href="#map"><span>${T(UI.next)}</span>${T(UI.map)}</a>`}</nav>`;
  }
  function pageTerm(s) {
    const t = TERMS[s];
    const chs = [...BACK[s].chapters];
    const dp = D(s);
    const sec = (title, body) => body ? `<section class="paper-sec"><h2 class="h2s">${title}</h2><div class="prose-x">${T(body)}</div></section>` : '';
    return header(`${T(UI.glossary)} · ${T(GROUPS[t.group])}`, T(t.t), dp ? T(dp.perex) : T(t.s)) +
      (termTags(s).length ? `<div class="flex flex-wrap gap-2 -mt-2 mb-6">${termTags(s).map(tagChip).join('')}</div>` : '') +
      `<section class="paper-sec"><h2 class="h2s">${tr('What it is')}</h2><div class="prose-x">${T(t.b)}</div></section>` +
      (dp ? sec(tr('How it works'), dp.how) + sec(tr('In this design'), dp.here) +
            sec(tr('Pitfalls'), dp.pitfalls) + sec(tr('Evidence'), dp.evidence) : '') +
      flowBlock(neighbourhood(s), `${T(UI.neighbourhood)} · ${T(t.t)}`, tr('Right: what it relies on. Left: what refers to it — inferred from the paper itself.')) +
      (chs.length ? `<section class="mt-8"><p class="eyebrow">${T(UI.backlinks)}</p><div class="flex flex-wrap gap-2 mt-2">${chs.map(chip).join('')}</div></section>` : '') +
      `<section class="mt-6"><p class="eyebrow">${T(UI.related)}</p><div class="flex flex-wrap gap-2 mt-2">${t.r.map(chip).join('')}</div></section>`;
  }
  function pageMap() {
    return header('MJ-TR-0257', T(UI.map), tr('Every chapter and every piece of technology as one connected graph. Click a box.')) +
      flowBlock(paperMap(), T(UI.map), tr('Violet are chapters; terms are coloured by group. Every link is derived from the content.'));
  }

  /* ---------- models ---------- */
  const disposers = [];
  const css = (n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim();
  function mountNat() {
    const host = $('#natCanvas'); if (!host || !window.p5) return;
    let authed = true, path = 'direct', pkt = null;
    const say = (s, c) => { const o = $('#natStatus'); if (o) { o.textContent = s; o.style.color = c; } };
    const inst = new p5((p) => {
      let W, H;
      const size = () => { const r = host.getBoundingClientRect(); W = r.width; H = r.height; };
      p.setup = () => { size(); p.createCanvas(W, H).parent(host); p.frameRate(REDUCE ? 15 : 45); p.textFont('Inter'); };
      p.windowResized = () => { size(); p.resizeCanvas(W, H); };
      const node = (x, y, w, hh, label, sub, col, glow) => {
        p.push(); if (glow && !REDUCE) { p.drawingContext.shadowBlur = 18 + 8 * Math.sin(p.frameCount / 12); p.drawingContext.shadowColor = col; }
        p.stroke(col); p.strokeWeight(1.6); p.fill('#0e1830'); p.rect(x - w / 2, y - hh / 2, w, hh, 10); p.pop();
        p.noStroke(); p.fill('#e8f0ff'); p.textAlign(p.CENTER, p.CENTER); p.textSize(12.5); p.textStyle(p.BOLD); p.text(label, x, y - 7);
        p.textStyle(p.NORMAL); p.textSize(10.5); p.fill('#aab8d4'); p.text(sub, x, y + 10);
      };
      p.draw = () => {
        p.background('#0a1222');
        const cx = W * 0.1, ex = W * 0.4, ox = W * 0.85, cy = H * 0.56, ry = H * 0.18;
        p.push(); p.stroke('#fb7185'); p.strokeWeight(1.2); p.drawingContext.setLineDash([5, 5]); p.noFill(); p.rect(ox - W * 0.13, H * 0.28, W * 0.26, H * 0.6, 12); p.pop();
        p.noStroke(); p.fill('#fb7185'); p.textSize(10.5); p.textAlign(p.CENTER); p.text(tr('home NAT · nothing in'), ox, H * 0.24);
        p.stroke('#bef264'); p.strokeWeight(2); p.line(cx + 26, cy, ex - 50, cy);
        p.stroke(path === 'direct' ? '#5eead4' : '#fbbf24'); p.drawingContext.setLineDash([7, 5]); p.drawingContext.lineDashOffset = REDUCE ? 0 : -p.frameCount * 0.6;
        if (path === 'direct') p.line(ex + 50, cy, ox - 50, cy); else { p.line(ex + 50, cy, W * 0.63, ry); p.line(W * 0.63, ry, ox - 50, cy); }
        p.drawingContext.setLineDash([]);
        if (path === 'derp') node(W * 0.63, ry, 78, 36, 'DERP', 'relay', '#fbbf24', false);
        node(cx, cy, 52, 50, tr('Client'), '', '#7dd3fc', false);
        node(ex, cy, 100, 58, tr('EDGE'), tr('auth'), '#bef264', true);
        node(ox, cy, 104, 54, 'proton', 'origin', '#5eead4', true);
        if (!pkt) return;
        pkt.t += REDUCE ? 0.05 : 0.02;
        const t = Math.min(pkt.t, 1); let x, y;
        if (pkt.k === 0) { x = p.lerp(cx + 26, ex - 50, t); y = cy; if (t >= 1) { if (!authed) { pkt = { k: 9, t: 0 }; say('401 — ' + (tr('refused at the edge')), '#fb7185'); } else pkt = { k: 1, t: 0 }; } }
        else if (pkt.k === 1) { if (path === 'direct') { x = p.lerp(ex + 50, ox - 50, t); y = cy; } else if (t < 0.5) { x = p.lerp(ex + 50, W * 0.63, t * 2); y = p.lerp(cy, ry, t * 2); } else { x = p.lerp(W * 0.63, ox - 50, (t - 0.5) * 2); y = p.lerp(ry, cy, (t - 0.5) * 2); } if (t >= 1) { pkt = { k: 2, t: 0 }; say('200 — ' + (tr('answered by proton')), '#bef264'); } }
        else if (pkt.k === 2) { x = p.lerp(ox - 50, cx + 26, t); y = cy + 14; if (t >= 1) pkt = null; }
        else { x = p.lerp(ex - 50, cx + 26, t); y = cy; if (t >= 1) pkt = null; }
        if (x !== undefined) { p.noStroke(); p.fill(pkt && pkt.k === 9 ? '#fb7185' : '#bef264'); p.drawingContext.shadowBlur = 14; p.drawingContext.shadowColor = '#bef264'; p.circle(x, y, 11); p.drawingContext.shadowBlur = 0; }
      };
    });
    disposers.push(() => inst.remove());
    const pair = (on, off, fn) => { $('#' + on).addEventListener('click', () => { fn(); $('#' + on).setAttribute('aria-pressed', 'true'); $('#' + off).setAttribute('aria-pressed', 'false'); }); };
    $('#natSend').addEventListener('click', () => { pkt = { k: 0, t: 0 }; say('…', '#aab8d4'); });
    pair('natAuthOn', 'natAuthOff', () => { authed = true; }); pair('natAuthOff', 'natAuthOn', () => { authed = false; });
    pair('natDirect', 'natDerp', () => { path = 'direct'; }); pair('natDerp', 'natDirect', () => { path = 'derp'; });
  }
  function mountHats() {
    const show = (k) => { $('#hatName').textContent = T(HATS[k].t); $('#hatDesc').textContent = T(HATS[k].d); const g = $('#hatGo'); g.href = '#t-' + HATS[k].go; g.textContent = '→ ' + T(TERMS[HATS[k].go].t);
      document.querySelectorAll('.hat').forEach((b) => b.setAttribute('aria-selected', String(b.dataset.hat === k))); };
    document.querySelectorAll('.hat').forEach((b) => b.addEventListener('click', () => show(b.dataset.hat)));
    show('proxy');
  }
  function mountLat() {
    const el = $('#latChart'); if (!el || !window.echarts) return;
    const chart = echarts.init(el, null, { renderer: 'canvas' });
    disposers.push(() => chart.dispose());
    const st = { rtt: 61, svc: 6, path: 'direct' };
    const draw = () => {
      const eo = st.path === 'derp' ? st.rtt + 55 : st.rtt;
      const legs = [18, 4, eo, st.svc, Math.round(eo * 0.9 + 20)];
      const measured = st.path === 'direct' && st.rtt === 61;
      $('#latP95').textContent = (tr('scenario ≈ ')) + legs.reduce((x, y) => x + y, 0) + ' ms';
      const names = [tr('client → edge (TLS)'), tr('edge auth + proxy'), tr('edge → origin'), tr('origin service'), tr('origin → client')];
      const col = ['#7dd3fc', '#bef264', measured ? '#4ade80' : '#a78bfa', '#5eead4', '#64748b'];
      chart.setOption({
        animation: !REDUCE, animationDuration: 380, animationEasing: 'cubicOut', backgroundColor: 'transparent',
        aria: { enabled: true, label: { description: el.getAttribute('aria-label') } },
        grid: { left: 150, right: 24, top: 10, bottom: 30 }, textStyle: { fontFamily: 'Inter, sans-serif', color: '#dbe6fb' },
        tooltip: { trigger: 'item', backgroundColor: '#0e1830', borderColor: '#2a3d61', textStyle: { color: '#e8f0ff' }, valueFormatter: (v) => v + ' ms' },
        xAxis: { type: 'value', name: 'ms', nameTextStyle: { color: '#aab8d4' }, axisLabel: { color: '#aab8d4' }, splitLine: { lineStyle: { color: '#1c2a45' } } },
        yAxis: { type: 'category', inverse: true, data: names, axisLabel: { color: '#e8f0ff', fontSize: 12 }, axisLine: { lineStyle: { color: '#2a3d61' } }, axisTick: { show: false } },
        series: [{ type: 'bar', barWidth: '58%', data: legs.map((v, i) => ({ value: v, itemStyle: { color: col[i], borderRadius: [0, 6, 6, 0], shadowBlur: i === 2 ? 14 : 0, shadowColor: col[i] } })),
          label: { show: true, position: 'right', color: '#e8f0ff', formatter: (p) => p.value + ' ms' + (p.dataIndex === 2 && measured ? (tr(' · observed')) : '') } }]
      });
    };
    const rtt = $('#latRtt'), svc = $('#latSvc');
    const sync = () => { $('#latRttV').textContent = st.rtt; $('#latSvcV').textContent = st.svc; rtt.value = st.rtt;
      document.querySelectorAll('[data-region]').forEach((b) => b.setAttribute('aria-pressed', String(+b.dataset.region === st.rtt)));
      $('#latDirect').setAttribute('aria-pressed', String(st.path === 'direct')); $('#latDerp').setAttribute('aria-pressed', String(st.path === 'derp')); draw(); };
    rtt.addEventListener('input', () => { st.rtt = +rtt.value; sync(); });
    svc.addEventListener('input', () => { st.svc = +svc.value; sync(); });
    $('#latDirect').addEventListener('click', () => { st.path = 'direct'; sync(); });
    $('#latDerp').addEventListener('click', () => { st.path = 'derp'; sync(); });
    document.querySelectorAll('[data-region]').forEach((b) => b.addEventListener('click', () => { st.rtt = +b.dataset.region; sync(); }));
    const ro = new ResizeObserver(() => chart.resize()); ro.observe(el); disposers.push(() => ro.disconnect());
    setTimeout(sync, 30); setTimeout(() => chart.resize(), 300);
  }

  /* ---------- navigation ---------- */
  function buildNav() {
    const link = (href, label, ic, n) => `<li><a class="nav-a" href="#${href}" data-nav="${href}">${n ? `<span class="nav-n">${n}</span>` : ic ? icon(ic, 'w-4 h-4 shrink-0') : ''}<span>${label}</span></a></li>`;
    $('#navList').innerHTML =
      `<ul class="space-y-0.5">${link('home', T(UI.home), 'crown')}${link('map', T(UI.map), 'mesh')}${tagNames.length ? link('tags', tr('Tags'), 'hub') : ''}</ul>` +
      `<p class="nav-h">${T(UI.chapters)}</p><ul class="space-y-0.5">${CHAPTERS.map((c) => link('ch-' + c.slug, T(c.t), null, c.n)).join('')}</ul>` +
      Object.keys(GROUPS).map((g) => `<p class="nav-h">${T(GROUPS[g])}</p><ul class="space-y-0.5">${termSlugs.filter((s) => TERMS[s].group === g).map((s) => link('t-' + s, T(TERMS[s].t), TERMS[s].icon)).join('')}</ul>`).join('') +
      (tagNames.length ? `<p class="nav-h">${tr('Tags')}</p><ul class="nav-tags">${tagNames.map((g) => `<li><a class="nav-tag" href="#tag-${g}" data-nav="tag-${g}">#${g}</a></li>`).join('')}</ul>` : '');
    $('#navSearch').placeholder = T(UI.search);
  }
  function markNav(r) {
    document.querySelectorAll('[data-nav]').forEach((a) => { if (a.dataset.nav === r) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current'); });
    const cur = $('[data-nav="' + r + '"]'); if (cur) cur.scrollIntoView({ block: 'nearest' });
  }
  function teardown() {
    while (roots.length) { try { roots.pop().unmount(); } catch (e) { /* already gone */ } }
    while (disposers.length) { try { disposers.pop()(); } catch (e) { /* already gone */ } }
    pendingFlows.length = 0; flowSeq = 0;
  }
  function pageTitle(r) {
    if (r === 'home') return T(UI.title);
    if (r === 'map') return T(UI.map);
    if (r === 'tags') return tr('Tags');
    if (r.startsWith('tag-')) return '#' + r.slice(4);
    if (r.startsWith('ch-')) { const c = chapterBy[r.slice(3)]; return c.n + '. ' + T(c.t); }
    return T(TERMS[r.slice(2)].t) + ' — ' + T(TERMS[r.slice(2)].s);
  }
  function render(keepScroll) {
    const r = routes[location.hash.slice(1)] ? location.hash.slice(1) : 'home';
    teardown();
    const view = $('#view');
    view.innerHTML = r === 'home' ? pageHome() : r === 'map' ? pageMap() : r === 'tags' ? pageTags() : r.startsWith('tag-') ? pageTag(r.slice(4)) : r.startsWith('ch-') ? pageChapter(chapterBy[r.slice(3)]) : pageTerm(r.slice(2));
    document.title = pageTitle(r) + (r === 'home' ? ' — MJ-TR-0257' : ' · MJ-TR-0257');
    const md = $('meta[name="description"]'); if (md) md.content = r.startsWith('t-') ? T(TERMS[r.slice(2)].s) : r.startsWith('ch-') ? T(chapterBy[r.slice(3)].lead) : T(UI.sub);
    document.documentElement.lang = lang;
    markNav(r);
    setTimeout(() => {
      pendingFlows.splice(0).forEach(([id, g]) => { const el = document.getElementById(id); if (el) mountFlow(el, g); });
      if ($('#natCanvas')) mountNat();
      if ($('#hatName')) mountHats();
      if ($('#latChart')) mountLat();
    }, 30);
    if (!keepScroll) { window.scrollTo(0, 0); const h1 = $('#view .h1'); if (h1) h1.focus({ preventScroll: true }); }
    try { const d = window.FlowbiteInstances && FlowbiteInstances.getInstance('Drawer', 'sidebar'); if (d && innerWidth < 1024) d.hide(); } catch (e) { /* drawer absent */ }
  }

  /* ---------- wiring ---------- */
  document.addEventListener('click', (e) => {
    const cp = e.target.closest('[data-copy]');
    if (cp) { const txt = cp.parentElement.querySelector('code').textContent; navigator.clipboard.writeText(txt).then(() => { cp.textContent = 'Copied'; }, () => { cp.textContent = 'Select and copy'; }); }
    const mx = e.target.closest('[data-max]');
    if (mx) { const f = document.getElementById(mx.dataset.max); const on = f.classList.toggle('max'); document.body.classList.toggle('noscroll', on); mx.setAttribute('aria-label', T(on ? UI.restore : UI.maximize)); setTimeout(() => dispatchEvent(new Event('resize')), 60); }
  });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') document.querySelectorAll('.fig.max').forEach((f) => { f.classList.remove('max'); document.body.classList.remove('noscroll'); setTimeout(() => dispatchEvent(new Event('resize')), 60); }); });
  $('#navSearch').addEventListener('input', (e) => {
    const q = e.target.value.toLowerCase().trim();
    document.querySelectorAll('#navList li').forEach((li) => { li.hidden = q && !li.textContent.toLowerCase().includes(q); });
  });
  const setLang = (x) => { lang = x; try { localStorage.setItem('mjtr-lang', x); } catch (e) { /* storage refused */ }
    $('#langEn').setAttribute('aria-pressed', String(x === 'en')); $('#langCs').setAttribute('aria-pressed', String(x === 'cs')); buildNav(); render(true); };
  $('#langEn').addEventListener('click', () => setLang('en'));
  $('#langCs').addEventListener('click', () => setLang('cs'));
  addEventListener('hashchange', () => render(false));
  $('#langEn').setAttribute('aria-pressed', String(lang === 'en')); $('#langCs').setAttribute('aria-pressed', String(lang === 'cs'));
  buildNav();
  render(true);
}
