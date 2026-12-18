// Where every card, group and label of a flowchart stands (I5325): the build half of a drawn
// flowchart. flowchart.mjs reads the source, this file hands it to ELK Layered, and the one graph
// component draws the positions it returns.
//
// layout() returns { right, down, phone }, each an arrangement
// { dir, width, height, nodes, edges }, the form the network views of I5292 use, with what a
// flowchart has besides: `groups`
// (id -> box), `labels` (edge id -> box and lines) and the lines of every card. An edge is keyed
// by its own id, because a flowchart may draw two edges between one pair.
//
// ELK is handed in, and so may be `measure(text, role)`, the width in px of one line of text as the
// page will draw it. The site sets its text in the reader's own system font, so no build can
// know that width; textWidth() is an upper bound, the widest of the fonts the stack names.
//
//   node scripts/lib/flowchart-layout.mjs <public dir> [<base url>]
//
// reads every flowchart of a built site, after scripts/lib/diagrams.mjs has named them, writes
// graphs/flowchart/<hash of the source>.json for each distinct one and puts its address on the
// diagram as data-diagram-layout. Exit 0 with one summary line, 2 on a usage error, 10 when a
// flowchart holds a statement that cannot be read. With --check it writes nothing and exits 10
// when a flowchart of the site has no layout: the viewer would draw that one with Mermaid.

import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { escapeHtml, unescapeHtml } from './diagrams.mjs';
import { isFlowchart, parse } from './flowchart.mjs';

// The advance width of each printable ASCII character in hundredths of an em, at the regular and
// the semibold weight: the widest of system-ui, Helvetica Neue and Arial, read from Chrome's
// canvas on 2026-12-18. Any other character counts as a whole em, which no letter exceeds.
const ADVANCE = {
  400: [28,28,43,61,61,100,67,28,34,34,41,61,28,43,28,34,61,56,57,60,61,59,62,56,60,62,28,28,61,61,61,56,102,67,69,73,73,67,62,78,73,28,52,67,56,88,73,78,67,78,73,67,62,73,67,95,67,67,62,33,34,33,61,56,50,56,60,54,60,56,31,58,56,23,23,52,23,86,56,58,60,60,34,50,32,56,50,76,52,50,50,34,26,34,61],
  600: [28,34,48,63,64,100,73,28,37,37,44,64,28,44,28,38,64,56,60,62,64,62,65,57,64,65,34,34,64,64,64,62,98,73,73,75,75,67,62,78,75,30,56,73,62,91,75,78,67,78,73,67,62,75,67,96,67,67,65,37,38,37,64,56,50,58,62,58,62,58,34,62,62,28,28,58,28,91,62,62,62,62,39,56,36,62,56,82,56,56,52,39,28,39,64],
};
/** How each text is set, shared with share/ui/graph/flowchart.js through the written layout. */
export const TYPE = { card: { size: 13, weight: 600 }, label: { size: 11, weight: 400 }, group: { size: 12, weight: 600 } };

export function textWidth(text, role) {
  const { size, weight } = TYPE[role];
  let hundredths = 0;
  for (const c of text) hundredths += ADVANCE[weight][c.codePointAt(0) - 32] ?? 100;
  return hundredths * size / 100;
}

export const WIDE = { card: 30, label: 24, node: 24, layer: 48, edge: 12, pad: 16, min: 96 };
export const PHONE = { card: 18, label: 14, node: 12, layer: 34, edge: 8, pad: 8, min: 72 };
// A phone's frame at the smallest scale a card is read at: 358 px at 0.75.
export const PHONE_WIDTH = Math.floor(358 / 0.75);
// A flowchart of more cards than this is not narrowed for a phone: the plan's own graph (124
// cards) took 38 s to try and came out no narrower, and a reader pans it at any width.
const NARROWED = 40;
const LINE = { card: 18, label: 15 };

const ENTITY = { '&lt;': '<', '&gt;': '>', '&amp;': '&', '&quot;': '"' };

/** A label as the lines a reader sees: its own breaks kept, a longer line wrapped at `max`. */
export function lines(label, max) {
  const out = [];
  for (const part of label.split(/<br\s*\/?>|\n/i)) {
    const text = part.replace(/<[^>]*>/g, '').replace(/&(?:lt|gt|amp|quot);/g, (e) => ENTITY[e]);
    let at = '';
    for (const word of text.split(/\s+/).filter(Boolean)) {
      if (at && at.length + 1 + word.length > max) { out.push(at); at = word; } else at = at ? `${at} ${word}` : word;
    }
    if (at) out.push(at);
  }
  return out;
}

function card(node, k, measure) {
  const text = lines(node.label, k.card);
  const w = Math.max(k.min, Math.ceil(Math.max(0, ...text.map((t) => measure(t, 'card')))) + 32);
  const h = Math.max(1, text.length) * LINE.card + 22;
  // a diamond holds its text in the middle half of its box
  return node.shape === 'diamond' ? { text, w: Math.ceil(w * 1.35), h: Math.ceil(h * 1.7) } : { text, w, h };
}

// ELK ends an edge on a card's box; a diamond's outline is inside it, straight along the segment.
function ontoDiamond([x, y], b) {
  const cx = b.x + b.w / 2, cy = b.y + b.h / 2;
  if (Math.abs(Math.abs(y - cy) - b.h / 2) <= 1.5) {
    return [x, Math.round(cy + Math.sign(y - cy) * (b.h / 2) * (1 - Math.abs(x - cx) / (b.w / 2)))];
  }
  return [Math.round(cx + Math.sign(x - cx) * (b.w / 2) * (1 - Math.abs(y - cy) / (b.h / 2))), y];
}

/** One arrangement. `bound` is the most cards a layer may hold; 0 leaves that to ELK. */
export async function arrange(elk, chart, dir, k, measure = textWidth, bound = 0) {
  const groups = new Map(chart.groups.map((g) => [g.id, g]));
  const name = (id) => (groups.has(id) ? `group:${id}` : `node:${id}`);
  const made = new Map(chart.groups.map((g) => [g.id, {
    id: name(g.id), children: [],
    labels: g.label ? [{ text: g.label, width: Math.ceil(measure(g.label, 'group')), height: 16 }] : [],
    layoutOptions: { 'elk.padding': `[top=34,left=${k.pad},bottom=16,right=${k.pad}]`, 'elk.nodeSize.constraints': 'NODE_LABELS', 'elk.nodeLabels.placement': 'INSIDE V_TOP H_CENTER' },
  }]));
  const root = {
    id: 'flowchart', children: [], edges: [],
    layoutOptions: {
      'elk.algorithm': 'layered', 'elk.direction': dir === 'right' ? 'RIGHT' : 'DOWN',
      'elk.edgeRouting': 'ORTHOGONAL', 'elk.json.edgeCoords': 'ROOT',
      // Groups are laid out with what they hold, as one drawing. Without groups, the parts that no
      // edge joins are laid out apart and packed side by side: the plan's own graph opened on a
      // column of milestones nothing depends on, beside an empty frame.
      ...(chart.groups.length ? { 'elk.hierarchyHandling': 'INCLUDE_CHILDREN' }
        : { 'elk.separateConnectedComponents': 'true', 'elk.spacing.componentComponent': String(k.node * 2), 'elk.aspectRatio': dir === 'right' ? '1.6' : '1' }),
      'elk.layered.considerModelOrder.strategy': 'NODES_AND_EDGES',
      'elk.spacing.nodeNode': String(k.node), 'elk.layered.spacing.nodeNodeBetweenLayers': String(k.layer),
      'elk.spacing.edgeEdge': String(k.edge), 'elk.layered.spacing.edgeEdgeBetweenLayers': '12',
      'elk.spacing.edgeNode': String(k.edge + 2), 'elk.layered.spacing.edgeNodeBetweenLayers': '14',
      ...(bound ? { 'elk.layered.layering.strategy': 'COFFMAN_GRAHAM', 'elk.layered.layering.coffmanGraham.layerBound': String(bound) } : {}),
    },
  };
  for (const g of chart.groups) (g.parent ? made.get(g.parent) : root).children.push(made.get(g.id));
  const cards = new Map();
  for (const n of chart.nodes) {
    const c = card(n, k, measure);
    cards.set(n.id, c);
    (n.group ? made.get(n.group) : root).children.push({ id: name(n.id), width: c.w, height: c.h });
  }
  const said = new Map();
  for (const e of chart.edges) {
    const text = lines(e.label, k.label);
    said.set(e.id, text);
    root.edges.push({
      id: e.id, sources: [name(e.source)], targets: [name(e.target)],
      labels: text.length ? [{
        text: e.id, width: Math.ceil(Math.max(...text.map((t) => measure(t, 'label')))) + 16, height: text.length * LINE.label + 4,
        layoutOptions: { 'elk.edgeLabels.inline': 'true' },
      }] : [],
    });
  }
  const drawn = await elk.layout(root);
  const out = { dir, width: Math.max(1, Math.round(drawn.width)), height: Math.max(1, Math.round(drawn.height)), nodes: {}, groups: {}, edges: {}, labels: {} };
  const box = (b, x, y) => ({ x: Math.round(x), y: Math.round(y), w: Math.round(b.width), h: Math.round(b.height) });
  (function place(parent, x, y) {
    for (const c of parent.children ?? []) {
      const b = box(c, x + c.x, y + c.y), id = c.id.slice(c.id.indexOf(':') + 1);
      if (c.id.startsWith('group:')) out.groups[id] = b; else out.nodes[id] = { ...b, text: cards.get(id).text };
      place(c, x + c.x, y + c.y);
    }
  })(drawn, 0, 0);
  const shape = new Map(chart.nodes.map((n) => [n.id, n.shape]));
  for (const [i, e] of drawn.edges.entries()) {
    const { source, target } = chart.edges[i];
    const { startPoint, bendPoints = [], endPoint } = e.sections[0];
    const points = [startPoint, ...bendPoints, endPoint].map((p) => [Math.round(p.x), Math.round(p.y)]);
    if (shape.get(source) === 'diamond') points[0] = ontoDiamond(points[0], out.nodes[source]);
    if (shape.get(target) === 'diamond') points[points.length - 1] = ontoDiamond(points.at(-1), out.nodes[target]);
    out.edges[e.id] = points;
    for (const l of e.labels ?? []) out.labels[e.id] = { ...box(l, l.x, l.y), text: said.get(e.id) };
  }
  return out;
}

/**
 * Every arrangement a flowchart is offered in. The phone's is top to bottom with narrower cards,
 * and is the first of these a phone reads without panning: as ELK layers it, at most two cards
 * beside each other, at most one; where none fits, the narrowest.
 */
export async function layout(elk, chart, measure = textWidth) {
  const right = await arrange(elk, chart, 'right', WIDE, measure);
  const down = await arrange(elk, chart, 'down', WIDE, measure);
  let phone = null;
  for (const bound of chart.nodes.length <= NARROWED ? [0, 2, 1] : [0]) {
    const next = await arrange(elk, chart, 'down', PHONE, measure, bound);
    if (!phone || next.width < phone.width) phone = next;
    if (phone.width <= PHONE_WIDTH) break;
  }
  return { right, down, phone };
}

/** What the page fetches: the arrangements, and what the drawing needs that no position says. */
export async function drawing(elk, chart) {
  return {
    type: TYPE, direction: chart.direction,
    // a class is kept by its name: the plan's charts say an issue's status with it, and the page
    // has that word's colour; the colours a source writes beside it are Mermaid's and are not used
    cards: Object.fromEntries(chart.nodes.map((n) => [n.id, { shape: n.shape, name: lines(n.label, Infinity).join(' ') || n.id, ...(n.classes.length ? { classes: n.classes } : {}) }])),
    groups: Object.fromEntries(chart.groups.map((g) => [g.id, lines(g.label, Infinity).join(' ')])),
    edges: chart.edges.map(({ id, source, target, line, start, end, label }) => ({ id, source, target, line, start, end, label: lines(label, Infinity).join(' ') })),
    ...await layout(elk, chart),
  };
}

const PRE = /<pre\b([^>]*\bclass="(?:[^"]*\s)?mermaid(?:\s[^"]*)?"[^>]*)>([\s\S]*?)<\/pre>/g;
const ADDRESS = /\sdata-diagram-layout="[^"]*"/;

/** Every flowchart of the built site at `pub` laid out and addressed. `faults` names each that cannot be read. */
export async function build(pub, base, elk) {
  const root = base.replace(/\/+$/, '');
  const seen = new Map(), faults = [];
  let drawn = 0, pages = 0;
  const files = readdirSync(pub, { recursive: true }).filter((f) => f.endsWith('.html')).sort();
  for (const file of files) {
    const before = readFileSync(join(pub, file), 'utf8');
    if (!before.includes('mermaid')) continue;
    let here = 0;
    const after = before.replace(PRE, (whole, attrs, body) => {
      const source = unescapeHtml(body);
      if (!isFlowchart(source)) return whole;
      const chart = parse(source);
      if (chart.errors.length) { faults.push(`${file}: line ${chart.errors[0].line} of a flowchart: ${chart.errors[0].why}`); return whole; }
      const hash = createHash('sha256').update(source).digest('hex').slice(0, 16);
      seen.set(hash, chart);
      here += 1;
      return `<pre${attrs.replace(ADDRESS, '')} data-diagram-layout="${escapeHtml(`${root}/graphs/flowchart/${hash}.json`)}">${body}</pre>`;
    });
    if (!here) continue;
    drawn += here; pages += 1;
    if (after !== before) writeFileSync(join(pub, file), after);
  }
  const dir = join(pub, 'graphs', 'flowchart');
  if (seen.size) mkdirSync(dir, { recursive: true });
  for (const [hash, chart] of seen) writeFileSync(join(dir, `${hash}.json`), JSON.stringify(await drawing(elk, chart)));
  return { drawn, pages, distinct: seen.size, faults };
}

/** The flowcharts of a built site that no layout draws, as `<page>: <what is missing>`. */
export function undrawn(pub) {
  const found = [];
  let judged = 0;
  for (const file of readdirSync(pub, { recursive: true }).filter((f) => f.endsWith('.html')).sort()) {
    const html = readFileSync(join(pub, file), 'utf8');
    if (!html.includes('mermaid')) continue;
    for (const [, attrs, body] of html.matchAll(PRE)) {
      if (!isFlowchart(unescapeHtml(body))) continue;
      judged += 1;
      const name = /graphs\/flowchart\/[0-9a-f]+\.json/.exec(ADDRESS.exec(attrs)?.[0] ?? '')?.[0];
      if (!name) found.push(`${file}: a flowchart with no data-diagram-layout`);
      else if (!existsSync(join(pub, name))) found.push(`${file}: ${name} was not written`);
    }
  }
  return { judged, found };
}

export async function main(argv, log = console.log, warn = console.error) {
  const check = argv[0] === '--check';
  const [pub, base = ''] = check ? argv.slice(1) : argv;
  if (!pub || !existsSync(pub)) {
    warn('usage: node scripts/lib/flowchart-layout.mjs [--check] <public dir> [<base url>]');
    return 2;
  }
  if (check) {
    const { judged, found } = undrawn(pub);
    for (const line of found) warn(`flowcharts: ${line}`);
    if (found.length) return 10;
    log(`${judged} flowchart(s), each with its layout`);
    return 0;
  }
  const { default: ELK } = await import('elkjs/lib/elk.bundled.js');
  const { drawn, pages, distinct, faults } = await build(pub, base, new ELK());
  for (const fault of faults) warn(`flowcharts: ${fault}`);
  if (faults.length) return 10;
  log(`  ${drawn} flowchart(s) on ${pages} page(s), ${distinct} laid out`);
  return 0;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) process.exitCode = await main(process.argv.slice(2));
