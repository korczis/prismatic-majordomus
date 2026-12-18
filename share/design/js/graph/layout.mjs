// Where every node of a site graph stands. ELK computes it at build time, so the browser downloads
// no layout engine and the positions ship beside the page (I5292; the owner's orders of
// 2026-12-18: network views in homenet's "The network, live" look, drawn by Cytoscape.js with
// ELK's positions and bend points applied as a preset, never through cytoscape-elk).
//
// A graph is the data a page carries: { nodes: [{ id, kind, ... }], edges: [{ source, target,
// kind }] }. It is laid out twice, as ELK Layered with orthogonal routes, both with card nodes:
//   right  left to right, for a frame wide enough to read it at READABLE scale
//   down   top to bottom, for a narrow one (site/graph.js chooses)
// The drawing opens layered (homenet's "Tree"). A figure that asks for the network method
// (data-graph-method="network": /map/, /evidence/) gets a third arrangement, `network`, the
// switch's other way: ELK stress places the nodes by their links, the centres are stretched to
// a box of the graph's own size, and ELK sporeOverlap pushes the cards apart until none covers
// another (korczis.github.io's network()); route() then runs its edges orthogonally round the
// cards. Stress is the slow one (2.8 s for 98 nodes, 22 s for 596), so it runs here, never in a
// browser. When the page names an order of kinds (the figure's data-graph-rings:
// "entry,module,artifact"), each kind is one band of layers in that order; when it names none,
// the kinds the data holds are the bands, so a group stays together. An edge ELK returns no
// route for (a self-loop) is drawn straight between the centres.
//
// No edge passes through a card that is not one of its ends, in any arrangement: `--check
// <built site>` reads every layout a build wrote and exits 1 naming each crossing (case 12 runs
// it on the real build, case 5363 on a fixture).
//
// The command `node share/design/js/graph/layout.mjs <built site>` reads every page of a build,
// takes each figure's graph from the page itself (its inline JSON, or the published JSON its
// data-graph-src names), and writes <built site>/graphs/layout/<graph id>.json. scripts/site-build
// runs it after Zola. Nothing here names a graph: the pages do.
import ELK from 'elkjs/lib/elk.bundled.js';
import { mkdirSync, readFileSync, readdirSync, existsSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// A card: the role icon, the name and the kind on two lines, the status dot in its corner.
export const CARD = [208, 52];
export const DIRECTIONS = { right: 'RIGHT', down: 'DOWN' };

// The key an edge is known by in the layout, the renderer and the tests: one per kind of relation
// between two nodes, so two relations between one pair are two edges.
export const edgeKey = (e) => `${e.source}|${e.target}|${e.kind}`;

const BASE = {
  'elk.algorithm': 'layered',
  'elk.edgeRouting': 'ORTHOGONAL',
  // every edge its own lane: merged, parallel edges sharing one channel read as a single line
  'elk.layered.mergeEdges': 'false',
  'elk.layered.spacing.edgeEdgeBetweenLayers': '12',
  'elk.layered.spacing.edgeNodeBetweenLayers': '12',
  'elk.spacing.edgeEdge': '10',
  'elk.spacing.edgeNode': '12',
  'elk.separateConnectedComponents': 'true',
  // Not 'elk.layered.considerModelOrder': with it the why graph (266 nodes, 939 edges) took 123 s
  // to lay out; without it, 8 s, and the bands keep the page's order of kinds anyway.
};
export const OPTIONS = {
  right: { ...BASE, 'elk.direction': 'RIGHT', 'elk.spacing.nodeNode': '16', 'elk.layered.spacing.nodeNodeBetweenLayers': '56', 'elk.spacing.componentComponent': '48' },
  down: { ...BASE, 'elk.direction': 'DOWN', 'elk.spacing.nodeNode': '16', 'elk.layered.spacing.nodeNodeBetweenLayers': '40', 'elk.spacing.componentComponent': '48' },
};

// The graph's own edges between nodes it has, each once: a page's data may name an edge twice or
// name a node it does not carry, and neither is drawn.
export function clean(graph) {
  const ids = new Set(graph.nodes.map((n) => n.id));
  const seen = new Set();
  const edges = [];
  for (const e of graph.edges || []) {
    const key = edgeKey(e);
    if (!ids.has(e.source) || !ids.has(e.target) || seen.has(key)) continue;
    seen.add(key);
    edges.push({ ...e, key });
  }
  return { nodes: graph.nodes, edges };
}

async function arrange(elk, graph, order, dir) {
  const [w, h] = CARD;
  const banded = order.length > 0;
  const band = (kind) => { const i = order.indexOf(kind); return i === -1 ? order.length : i; };
  // One port per card, side and kind of edge: every edge of a kind that leaves a card leaves by
  // one port and runs as one trunk until it branches, and every kind has its own port, spread
  // along the side, so a hub's thirty edges are a few trunks, not a comb of thirty stubs.
  const [outSide, inSide] = dir === 'right' ? ['EAST', 'WEST'] : ['SOUTH', 'NORTH'];
  const ports = new Map(graph.nodes.map((n) => [n.id, new Map()]));
  const port = (node, way, kind) => {
    const id = `${node}\u0000${way}\u0000${kind}`;
    if (!ports.get(node).has(id)) {
      ports.get(node).set(id, { id, width: 1, height: 1, layoutOptions: { 'elk.port.side': way === 'out' ? outSide : inSide } });
    }
    return id;
  };
  const wires = graph.edges.map((e) => ({ id: e.key, sources: [port(e.source, 'out', e.kind)], targets: [port(e.target, 'in', e.kind)] }));
  const g = await elk.layout({
    id: 'graph',
    // A band holds across the whole drawing only when ELK lays it out as one: a node with no edges
    // would otherwise be a component of its own, placed apart from the bands.
    layoutOptions: { ...OPTIONS[dir], ...(banded ? { 'elk.partitioning.activate': 'true', 'elk.separateConnectedComponents': 'false' } : {}) },
    children: graph.nodes.map((n) => ({
      id: n.id, width: w, height: h,
      ports: [...ports.get(n.id).values()],
      layoutOptions: {
        'elk.portConstraints': 'FIXED_SIDE',
        ...(banded ? { 'elk.partitioning.partition': String(band(n.kind)) } : {}),
      },
    })),
    edges: wires,
  });
  const nodes = {};
  for (const c of g.children) nodes[c.id] = { x: Math.round(c.x), y: Math.round(c.y), w, h };
  const centre = (n) => [n.x + n.w / 2, n.y + n.h / 2];
  const routed = new Map((g.edges || []).map((e) => [e.id, e.sections && e.sections[0]]));
  const edges = {};
  for (const e of graph.edges) {
    const s = routed.get(e.key);
    edges[e.key] = s
      ? [s.startPoint, ...(s.bendPoints || []), s.endPoint].map((p) => [Math.round(p.x), Math.round(p.y)])
      : [centre(nodes[e.source]), centre(nodes[e.target])];
  }
  return { dir, width: Math.round(g.width), height: Math.round(g.height), nodes, edges };
}

// The network arrangement: stress, stretched to a box of the graph's own size, then overlap removal.
export async function network(elk, graph) {
  const [w, h] = CARD;
  const stress = await elk.layout({
    id: 'graph',
    layoutOptions: { 'elk.algorithm': 'stress', 'elk.stress.desiredEdgeLength': '110' },
    children: graph.nodes.map((n) => ({ id: n.id, width: 80, height: 26 })),
    edges: graph.edges.map((e) => ({ id: e.key, sources: [e.source], targets: [e.target] })),
  });
  const at = new Map(stress.children.map((c) => [c.id, [c.x + c.width / 2, c.y + c.height / 2]]));
  const xs = [...at.values()].map((q) => q[0]);
  const ys = [...at.values()].map((q) => q[1]);
  const [x0, y0] = [Math.min(...xs), Math.min(...ys)];
  // a box with room for every card twice over, at the 8:5 of a desktop frame
  const width = Math.max(4 * w, Math.sqrt(graph.nodes.length * w * h * 2 * 1.6));
  const height = Math.max(4 * h, width / 1.6);
  const kx = width / (Math.max(...xs) - x0 || 1);
  const ky = height / (Math.max(...ys) - y0 || 1);
  const spread = await elk.layout({
    id: 'graph',
    // the gap between two cards is a corridor an edge can run in (route() keeps GAP from a card)
    layoutOptions: { 'elk.algorithm': 'sporeOverlap', 'elk.spacing.nodeNode': String(4 * GAP) },
    children: graph.nodes.map((n) => {
      const [cx, cy] = at.get(n.id);
      return { id: n.id, width: w, height: h, x: Math.round((cx - x0) * kx - w / 2), y: Math.round((cy - y0) * ky - h / 2) };
    }),
    edges: [],
  });
  apart(spread.children, 2 * GAP + 2);
  const left = Math.min(...spread.children.map((c) => c.x));
  const top = Math.min(...spread.children.map((c) => c.y));
  const nodes = {};
  for (const c of spread.children) nodes[c.id] = { x: Math.round(c.x - left), y: Math.round(c.y - top), w, h };
  const edges = route(nodes, graph.edges);
  const span = (a, b) => Math.max(...Object.values(nodes).map(b)) - Math.min(...Object.values(nodes).map(a));
  return { dir: 'network', width: span((n) => n.x, (n) => n.x + n.w), height: span((n) => n.y, (n) => n.y + n.h), nodes, edges };
}

// sporeOverlap may leave two cards touching or overlapping (one pair of the 596 claims did): each
// such pair is pushed apart along the axis it overlaps least, until every two cards are at least
// `room` apart on one axis, so a corridor runs between any two of them.
function apart(cards, room) {
  for (let round = 0; round < 200; round += 1) {
    let moved = false;
    for (let i = 0; i < cards.length; i += 1) {
      for (let j = i + 1; j < cards.length; j += 1) {
        const a = cards[i], b = cards[j];
        const ox = Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x) + room;
        const oy = Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y) + room;
        if (ox <= 0 || oy <= 0) continue;
        moved = true;
        if (ox < oy) {
          const d = Math.ceil(ox / 2), sign = a.x + a.width / 2 <= b.x + b.width / 2 ? 1 : -1;
          a.x -= sign * d; b.x += sign * d;
        } else {
          const d = Math.ceil(oy / 2), sign = a.y + a.height / 2 <= b.y + b.height / 2 ? 1 : -1;
          a.y -= sign * d; b.y += sign * d;
        }
      }
    }
    if (!moved) return;
  }
}

// ------------------------------------------------------------------ orthogonal routes

// The room an edge keeps from a card it passes, in px.
export const GAP = 8;
// What one bend costs, in px of length: a route takes a detour of up to this to save a corner.
const BEND = 48;
// What passing through a card costs, in px: a route crosses one only where no way goes round
// (a card walled in by its neighbours), and then as few as it can.
const THROUGH = 20000;
// A search that has looked at this many states gives up, and its edge is drawn straight.
const BUDGET = 2000000;

// Whether the segment a-b enters the interior of the box r (its border excluded).
export function crosses(a, b, r) {
  const x1 = r.x + 0.5, y1 = r.y + 0.5, x2 = r.x + r.w - 0.5, y2 = r.y + r.h - 0.5;
  let t0 = 0, t1 = 1;
  const dx = b[0] - a[0], dy = b[1] - a[1];
  for (const [p, q] of [[-dx, a[0] - x1], [dx, x2 - a[0]], [-dy, a[1] - y1], [dy, y2 - a[1]]]) {
    if (p === 0) { if (q < 0) return false; continue; }
    const t = q / p;
    if (p < 0) { if (t > t1) return false; if (t > t0) t0 = t; } else { if (t < t0) return false; if (t < t1) t1 = t; }
  }
  return t1 - t0 > 1e-9;
}

class Heap {
  constructor() { this.items = []; }
  get size() { return this.items.length; }
  push(f, v) {
    const a = this.items; a.push([f, v]);
    for (let i = a.length - 1; i > 0;) { const p = (i - 1) >> 1; if (a[p][0] <= a[i][0]) break; [a[p], a[i]] = [a[i], a[p]]; i = p; }
  }
  pop() {
    const a = this.items, top = a[0], last = a.pop();
    if (a.length) {
      a[0] = last;
      for (let i = 0; ;) {
        const l = 2 * i + 1, r = l + 1; let m = i;
        if (l < a.length && a[l][0] < a[m][0]) m = l;
        if (r < a.length && a[r][0] < a[m][0]) m = r;
        if (m === i) break;
        [a[m], a[i]] = [a[i], a[m]]; i = m;
      }
    }
    return top[1];
  }
}

// Edges routed orthogonally around the cards of an arrangement whose positions are fixed (the
// network one: ELK's layered routing places the nodes itself). The grid is every card's centre
// line and the lines GAP outside its sides; a route is the shortest walk on it, a bend costing
// BEND, that enters no card but its two ends, cut where it leaves its source and meets its target.
export function route(nodes, edges) {
  const boxes = Object.entries(nodes);
  // The grid a route runs on: every card's centre lines, where routes start and end, and the
  // corridor lines GAP outside its sides. A corridor line closer than COMB_GAP to a line already
  // kept is dropped, so no two routes can run side by side closer than that.
  // Centre lines closer than that are one line, which the cards share: a route starts within
  // COMB_GAP of its card's centre and is cut at the card's side.
  const lines = (centre, sides) => {
    const kept = [];
    const near = (v) => kept.some((k) => Math.abs(k - v) < COMB_GAP);
    for (const v of boxes.map(([, b]) => centre(b)).sort((p, q) => p - q)) if (!near(v)) kept.push(v);
    for (const v of boxes.flatMap(([, b]) => sides(b)).sort((p, q) => p - q)) if (!near(v)) kept.push(v);
    return kept.sort((p, q) => p - q);
  };
  const nearest = (all, v) => all.reduce((best, k, i) => (Math.abs(k - v) < Math.abs(all[best] - v) ? i : best), 0);
  const xs = lines((b) => b.x + b.w / 2, (b) => [b.x - GAP, b.x + b.w + GAP]);
  const ys = lines((b) => b.y + b.h / 2, (b) => [b.y - GAP, b.y + b.h + GAP]);
  // the cards a segment might meet, by a 256 px bucket of the plane
  const SIZE = 256, buckets = new Map();
  for (const [id, b] of boxes) {
    for (let i = Math.floor(b.x / SIZE); i <= Math.floor((b.x + b.w) / SIZE); i += 1) {
      for (let j = Math.floor(b.y / SIZE); j <= Math.floor((b.y + b.h) / SIZE); j += 1) {
        const k = `${i},${j}`;
        if (!buckets.has(k)) buckets.set(k, []);
        buckets.get(k).push([id, b]);
      }
    }
  }
  const blocked = (a, b, s, t) => {
    for (let i = Math.floor(Math.min(a[0], b[0]) / SIZE); i <= Math.floor(Math.max(a[0], b[0]) / SIZE); i += 1) {
      for (let j = Math.floor(Math.min(a[1], b[1]) / SIZE); j <= Math.floor(Math.max(a[1], b[1]) / SIZE); j += 1) {
        for (const [id, r] of buckets.get(`${i},${j}`) || []) if (id !== s && id !== t && crosses(a, b, r)) return true;
      }
    }
    return false;
  };
  const STEP = [[1, 0], [-1, 0], [0, 1], [0, -1]];
  const centre = (b) => [b.x + b.w / 2, b.y + b.h / 2];
  // where a route from a card's centre leaves it, along its first segment
  const exit = (b, from, to) => {
    if (from[0] === to[0]) return [from[0], to[1] > from[1] ? b.y + b.h : b.y];
    return [to[0] > from[0] ? b.x + b.w : b.x, from[1]];
  };
  const out = {};
  for (const e of edges) {
    const sb = nodes[e.source], tb = nodes[e.target];
    const [sx, sy] = centre(sb), [tx, ty] = centre(tb);
    const start = [nearest(xs, sx), nearest(ys, sy)];
    const goal = [nearest(xs, tx), nearest(ys, ty)];
    const key = (i, j, d) => (i * ys.length + j) * 4 + d;
    const h = (i, j) => Math.abs(xs[i] - xs[goal[0]]) + Math.abs(ys[j] - ys[goal[1]]);
    const cost = new Map(), back = new Map(), heap = new Heap();
    for (let d = 0; d < 4; d += 1) { cost.set(key(start[0], start[1], d), 0); heap.push(h(start[0], start[1]), [start[0], start[1], d, 0]); }
    let found = null, looked = 0;
    while (heap.size && looked < BUDGET) {
      const [i, j, d, was] = heap.pop();
      const here = cost.get(key(i, j, d));
      if (was > here) continue; // a state reached again more cheaply since it was queued
      looked += 1;
      if (i === goal[0] && j === goal[1]) { found = [i, j, d]; break; }
      STEP.forEach(([di, dj], nd) => {
        const ni = i + di, nj = j + dj;
        if (ni < 0 || nj < 0 || ni >= xs.length || nj >= ys.length) return;
        const a = [xs[i], ys[j]], b = [xs[ni], ys[nj]];
        const g = here + Math.abs(b[0] - a[0]) + Math.abs(b[1] - a[1]) + (nd === d ? 0 : BEND) +
          (blocked(a, b, e.source, e.target) ? THROUGH : 0);
        const k = key(ni, nj, nd);
        if (cost.has(k) && cost.get(k) <= g) return;
        cost.set(k, g);
        back.set(k, [i, j, d]);
        heap.push(g + h(ni, nj), [ni, nj, nd, g]);
      });
    }
    if (!found) { out[e.key] = [[sx, sy], [tx, ty]]; continue; }
    const walk = [];
    for (let at = found; at; at = back.get(key(...at))) walk.push([xs[at[0]], ys[at[1]]]);
    walk.reverse();
    // the corners only, then cut at the two cards' sides
    const pts = walk.filter((q, k) => k === 0 || k === walk.length - 1 ||
      !((walk[k - 1][0] === q[0] && q[0] === walk[k + 1][0]) || (walk[k - 1][1] === q[1] && q[1] === walk[k + 1][1])));
    if (pts.length < 2) { out[e.key] = [[sx, sy], [tx, ty]]; continue; }
    // a route may turn inside its own cards: it starts where its last segment inside the source
    // leaves it, and ends where its first segment inside the target meets it
    let first = 0;
    while (first < pts.length - 2 && within(pts[first + 1], sb)) first += 1;
    let last = pts.length - 1;
    while (last > first + 1 && within(pts[last - 1], tb)) last -= 1;
    const kept = pts.slice(first, last + 1);
    kept[0] = exit(sb, kept[0], kept[1]);
    kept[kept.length - 1] = exit(tb, kept[kept.length - 1], kept[kept.length - 2]);
    out[e.key] = kept.map((q) => [Math.round(q[0] * 10) / 10, Math.round(q[1] * 10) / 10]);
  }
  return out;
}
const within = (q, b) => q[0] >= b.x && q[0] <= b.x + b.w && q[1] >= b.y && q[1] <= b.y + b.h;

// Every arrangement of one graph. `order` is the page's order of kinds, or empty; `method` is
// the figure's, 'network' or empty.
export async function layout(graph, order = [], method = '') {
  const elk = new ELK();
  const g = clean(graph);
  // the groups ELK keeps together, each in its own band: the page's order of kinds, or else the
  // kinds the data holds in the order it first names them (one kind is no grouping)
  const kinds = [...new Set(g.nodes.map((n) => n.kind))];
  const groups = order.length ? order : kinds.length > 1 ? kinds : [];
  const out = { order: groups, right: await arrange(elk, g, groups, 'right'), down: await arrange(elk, g, groups, 'down') };
  if (method === 'network') out.network = await network(elk, g);
  return out;
}

// ------------------------------------------------------------------ the pages of a build

function htmlFiles(dir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) htmlFiles(path, out);
    else if (entry.name.endsWith('.html')) out.push(path);
  }
  return out;
}

const attr = (tag, name) => {
  const m = tag.match(new RegExp(`\\s${name}="([^"]*)"`));
  return m ? m[1].replace(/&amp;/g, '&') : '';
};

// A published path (an absolute URL or a site path, under whatever prefix the site is served
// at) as the file of the build that serves it: the longest tail of the path the build has.
export function servedFile(root, url) {
  const path = url.replace(/^[a-z]+:\/\/[^/]+/i, '').split(/[?#]/)[0];
  const parts = path.split('/').filter(Boolean);
  for (let i = 0; i < parts.length; i += 1) {
    const file = join(root, ...parts.slice(i));
    if (existsSync(file)) return file;
  }
  return null;
}

// Every figure of every page: { id, order, method, graph }. One graph id may be drawn on several pages
// (a page and its language copy): its nodes and edges are the union of what they carry, so one
// layout places every node any of them shows.
export function figures(root) {
  const byId = new Map();
  for (const file of htmlFiles(root)) {
    const html = readFileSync(file, 'utf8');
    for (const m of html.matchAll(/<figure\b[^>]*\sdata-graph="([^"]+)"[^>]*>/g)) {
      const tag = m[0];
      const dataId = m[1];
      const id = dataId.replace(/-data$/, '');
      let graph = null;
      const inline = html.match(new RegExp(`<script type="application/json" id="${dataId.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}">([\\s\\S]*?)</script>`));
      if (inline) graph = JSON.parse(inline[1]);
      else {
        const src = attr(tag, 'data-graph-src');
        const at = src && servedFile(root, src);
        if (at) graph = JSON.parse(readFileSync(at, 'utf8'));
      }
      if (!graph || !Array.isArray(graph.nodes)) continue;
      const order = attr(tag, 'data-graph-rings').split(',').filter(Boolean);
      const method = attr(tag, 'data-graph-method');
      const seen = byId.get(id);
      if (!seen) { byId.set(id, { id, order, method, graph: { nodes: [...graph.nodes], edges: [...(graph.edges || [])] } }); continue; }
      const have = new Set(seen.graph.nodes.map((n) => n.id));
      for (const n of graph.nodes) if (!have.has(n.id)) seen.graph.nodes.push(n);
      seen.graph.edges.push(...(graph.edges || []));
    }
  }
  return [...byId.values()].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}

// The command: lay out every figure of the build at `root`; returns what it wrote.
export async function main(root, log = () => {}) {
  const out = join(root, 'graphs', 'layout');
  const written = [];
  for (const f of figures(root)) {
    mkdirSync(out, { recursive: true });
    const file = join(out, `${f.id}.json`);
    writeFileSync(file, JSON.stringify(await layout(f.graph, f.order, f.method)));
    log(`  ${f.id}: ${f.graph.nodes.length} node(s) laid out${f.order.length ? ` in the order ${f.order.join(',')}` : ''}${f.method ? `, and as a ${f.method}` : ''}`);
    written.push(file);
  }
  return written;
}

// Every edge segment of every arrangement of the layouts under `root` that enters a card other
// than its edge's two ends, as lines '<graph> <arrangement>: <edge> through <card>'.
export function crossings(root) {
  const dir = join(root, 'graphs', 'layout');
  const found = [];
  for (const f of readdirSync(dir).filter((x) => x.endsWith('.json')).sort()) {
    const all = JSON.parse(readFileSync(join(dir, f), 'utf8'));
    for (const way of ['right', 'down', 'network']) {
      const at = all[way];
      if (!at) continue;
      const boxes = Object.entries(at.nodes);
      for (const [key, pts] of Object.entries(at.edges)) {
        const [s, t] = key.split('|');
        for (let i = 1; i < pts.length; i += 1) {
          for (const [id, r] of boxes) {
            if (id !== s && id !== t && crosses(pts[i - 1], pts[i], r)) found.push(`${f.replace(/\.json$/, '')} ${way}: ${key} through ${id}`);
          }
        }
      }
    }
  }
  return found;
}

// A comb: two edges of one card whose segments run side by side closer than COMB_GAP for longer
// than COMB_RUN, so the eye reads a block of stripes instead of lines. Edges that share a segment
// exactly are one trunk, not a comb.
export const COMB_GAP = 4;
export const COMB_RUN = 40;
export function combed(a, b) {
  const flat = (p, q) => (p[1] === q[1] ? 'h' : p[0] === q[0] ? 'v' : '');
  for (let i = 1; i < a.length; i += 1) {
    const ka = flat(a[i - 1], a[i]);
    if (!ka) continue;
    for (let j = 1; j < b.length; j += 1) {
      if (flat(b[j - 1], b[j]) !== ka) continue;
      const [u, v] = ka === 'h' ? [0, 1] : [1, 0];
      const gap = Math.abs(a[i][v] - b[j][v]);
      if (gap === 0 || gap >= COMB_GAP) continue;
      const lo = Math.max(Math.min(a[i - 1][u], a[i][u]), Math.min(b[j - 1][u], b[j][u]));
      const hi = Math.min(Math.max(a[i - 1][u], a[i][u]), Math.max(b[j - 1][u], b[j][u]));
      if (hi - lo > COMB_RUN) return true;
    }
  }
  return false;
}
export function combs(root) {
  const dir = join(root, 'graphs', 'layout');
  const found = [];
  for (const f of readdirSync(dir).filter((x) => x.endsWith('.json')).sort()) {
    const all = JSON.parse(readFileSync(join(dir, f), 'utf8'));
    for (const way of ['right', 'down', 'network']) {
      const at = all[way];
      if (!at) continue;
      const by = new Map(), judged = new Set();
      for (const key of Object.keys(at.edges)) {
        for (const end of new Set(key.split('|').slice(0, 2))) {
          if (!by.has(end)) by.set(end, []);
          by.get(end).push(key);
        }
      }
      for (const [card, keys] of by) {
        for (let i = 0; i < keys.length; i += 1) {
          for (let j = i + 1; j < keys.length; j += 1) {
            // two edges between the same two cards are one pair, judged once
            const pair = `${keys[i]}\u0000${keys[j]}`;
            if (judged.has(pair)) continue;
            judged.add(pair);
            if (combed(at.edges[keys[i]], at.edges[keys[j]])) found.push(`${f.replace(/\.json$/, '')} ${way}: ${keys[i]} beside ${keys[j]} at ${card}`);
          }
        }
      }
    }
  }
  return found;
}

// the command line; test/cases/5363 runs it, and scripts/site-build
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  if (process.argv[2] === '--check') {
    const root = process.argv[3];
    if (!root || !existsSync(join(root, 'graphs', 'layout'))) {
      process.stderr.write('layout.mjs: usage: node share/design/js/graph/layout.mjs --check <built site directory with graphs/layout>\n');
      process.exit(2);
    }
    const found = crossings(root);
    for (const line of found) process.stdout.write(`  ${line}\n`);
    process.stdout.write(`layout.mjs: ${found.length} edge segment(s) pass through a card\n`);
    const comb = combs(root);
    for (const line of comb) process.stdout.write(`  ${line}\n`);
    process.stdout.write(`layout.mjs: ${comb.length} pair(s) of one card's edges run closer than ${COMB_GAP} px for over ${COMB_RUN} px\n`);
    process.exit(found.length || comb.length ? 1 : 0);
  }
  const root = process.argv[2];
  if (!root || !existsSync(root)) {
    process.stderr.write('layout.mjs: usage: node share/design/js/graph/layout.mjs <built site directory>\n');
    process.exit(2);
  }
  main(root, (line) => process.stdout.write(`${line}\n`)).catch((err) => {
    process.stderr.write(`layout.mjs: ${err.stack || err}\n`);
    process.exit(1);
  });
}
