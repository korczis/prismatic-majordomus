// What a Mermaid flowchart says, as data (I5325): its nodes, its edges and its groups.
//
// The fence in the document stays the one place a relationship is written, and GitHub draws it
// with Mermaid. On this repository's own surfaces a node graph is drawn by one library,
// Cytoscape.js at positions ELK computed (rule project.a-graph-is-drawn-by-the-one-library), and
// that library takes data, not a picture. This file is the step between the two, and the only
// reader of flowchart syntax here: scripts/lib/diagrams.mjs takes a diagram's nodes from it.
//
// It is strict. A statement it cannot read is an entry in `errors`, never a node or an edge
// quietly left out, because a drawing with a missing edge is a wrong statement about the system.
// scripts/lib/graph-library.mjs refuses a published flowchart that has one.

// What opens a node's shape, longest first, with what closes it and what the shape is.
const SHAPES = [
  ['(((', ')))', 'double-circle'], ['((', '))', 'circle'], ['([', '])', 'stadium'],
  ['[[', ']]', 'subroutine'], ['[(', ')]', 'cylinder'], ['{{', '}}', 'hexagon'],
  ['[/', '/]', 'lean-right'], ['[/', '\\]', 'trapezoid'], ['[\\', '\\]', 'lean-left'], ['[\\', '/]', 'inverted-trapezoid'],
  ['[', ']', 'rect'], ['(', ')', 'round'], ['{', '}', 'diamond'], ['>', ']', 'flag'],
];
// `a-b` and `a.b` are ids; `A-->B` is the id `A` and a link
const ID = /[\p{L}\p{N}_]+(?:[.-][\p{L}\p{N}_]+)*/yu;
// Statements about how a chart looks, or what it is called, and not about what connects to what.
const PRESENTATION = /^(?:classDef|style|linkStyle|click|accTitle|accDescr)\b/;
const DIRECTION = { TB: 'down', TD: 'down', BT: 'up', LR: 'right', RL: 'left' };
const HEAD = { '>': 'arrow', '<': 'arrow', x: 'cross', o: 'circle' };
// A link written whole, and one that opens, carries its text, and closes.
const WHOLE = /([xo<])?(?:(--+)([-xo>])|(==+)([=xo>])|(-?\.+-)([xo>])?|(~~~+))/y;
const OPENS = /([xo<])?(--|==|-\.)/y;
const CLOSES = { '--': /--+([-xo>])/g, '==': /==+([=xo>])/g, '-.': /\.+-([xo>])?/g };
const LINE = { '--': 'solid', '==': 'thick', '-.': 'dotted' };

/** Whether a Mermaid source is a flowchart, the kind this file reads. */
export function isFlowchart(source) {
  const first = statements(source)[0];
  return Boolean(first) && /^(?:flowchart|graph)\b/.test(first.text);
}

// The source as statements, each with its line. A statement ends at a newline or a `;` outside
// quotes, brackets and `|text|`; a line that starts with %% is a comment.
function statements(source) {
  const out = [];
  let text = '', line = 1, from = 1, quoted = false, piped = false, depth = 0;
  const end = () => { if (text.trim()) out.push({ text: text.trim(), line: from }); text = ''; piped = false; depth = 0; };
  for (let i = 0; i < source.length; i++) {
    const c = source[i];
    if (!text.trim() && !quoted) {
      from = line;
      if (source.startsWith('%%', i)) { while (i + 1 < source.length && source[i + 1] !== '\n') i++; continue; }
    }
    if (c === '\n') { if (!quoted) end(); else text += '\n'; line++; continue; }
    if (c === '"') quoted = !quoted;
    else if (!quoted && c === '|') piped = !piped;
    else if (!quoted && '[({'.includes(c)) depth++;
    else if (!quoted && '])}'.includes(c)) depth--;
    if (c === ';' && !quoted && !piped && depth <= 0) { end(); continue; }
    text += c;
  }
  end();
  return out;
}

const unquote = (text) => text.trim().replace(/^"([\s\S]*)"$/, '$1').trim();

/**
 * A flowchart as `{ direction, nodes, edges, groups, errors }`.
 *
 *   nodes   `{ id, label, shape, group, classes }`, in first-seen order; `group` is the id of the
 *           innermost subgraph the node stands in, or null
 *   edges   `{ id, source, target, label, line, start, end }`: `line` is solid, dotted, thick or
 *           hidden, `start` and `end` are arrow, cross, circle or none. Two edges between one
 *           pair are two edges: the id is the edge's place in the source, never its ends
 *   groups  `{ id, label, parent, direction }`; an edge's end may be a group
 *   errors  `{ line, text, why }`, one per statement that could not be read
 */
export function parse(source) {
  const all = statements(source);
  const header = /^(?:flowchart|graph)(?:\s+(TB|TD|BT|LR|RL))?$/.exec(all[0]?.text ?? '');
  const chart = { direction: 'down', nodes: [], edges: [], groups: [], errors: [] };
  if (!header) {
    chart.errors.push({ line: all[0]?.line ?? 1, text: all[0]?.text ?? '', why: 'not a flowchart header' });
    return chart;
  }
  chart.direction = DIRECTION[header[1]] ?? 'down';
  const nodes = new Map();
  const groups = new Map();
  const open = [];
  const node = (id) => {
    if (!nodes.has(id)) nodes.set(id, { id, label: id, shape: 'rect', group: null, classes: [] });
    return nodes.get(id);
  };

  for (const { text, line } of all.slice(1)) {
    const refuse = (why) => chart.errors.push({ line, text, why });
    if (PRESENTATION.test(text)) continue;
    let m = /^subgraph(?:\s+([\s\S]+))?$/.exec(text);
    if (m) {
      const named = /^([\p{L}\p{N}_.-]+)\s*\[([\s\S]*)\]$/u.exec(m[1] ?? '');
      const label = named ? unquote(named[2]) : unquote(m[1] ?? '');
      const id = named ? named[1] : label || `group-${groups.size + 1}`;
      if (groups.has(id)) { refuse(`the group ${id} is declared twice`); open.push(id); continue; }
      groups.set(id, { id, label, parent: open.at(-1) ?? null, direction: null });
      open.push(id);
      continue;
    }
    if (text === 'end') { if (open.pop() === undefined) refuse('an end with no subgraph open'); continue; }
    m = /^direction\s+(TB|TD|BT|LR|RL)$/.exec(text);
    if (m) {
      if (open.length) groups.get(open.at(-1)).direction = DIRECTION[m[1]]; else chart.direction = DIRECTION[m[1]];
      continue;
    }
    m = /^class\s+(\S+(?:\s*,\s*\S+)*)\s+([\w-]+)$/.exec(text);
    if (m) { for (const id of m[1].split(',')) node(id.trim()).classes.push(m[2]); continue; }

    const read = chain(text);
    if (read.why) { refuse(read.why); continue; }
    for (const set of read.sets) {
      for (const n of set) {
        const had = node(n.id);
        if (n.label != null) { had.label = n.label; had.shape = n.shape; }
        had.classes.push(...n.classes);
        // a node stands in the first subgraph that names it
        if (had.group == null && open.length) had.group = open.at(-1);
      }
    }
    read.links.forEach((link, i) => {
      for (const s of read.sets[i]) {
        for (const t of read.sets[i + 1]) chart.edges.push({ id: `e${chart.edges.length + 1}`, source: s.id, target: t.id, ...link });
      }
    });
  }
  if (open.length) chart.errors.push({ line: all.at(-1).line, text: `subgraph ${open.at(-1)}`, why: 'a subgraph that never ends' });
  // a group named as an edge's end, or inside another group, is the group and not a node
  for (const [id, g] of groups) {
    if (!nodes.has(id)) continue;
    if (g.parent == null && nodes.get(id).group !== id) g.parent = nodes.get(id).group;
    nodes.delete(id);
  }
  chart.nodes = [...nodes.values()];
  chart.groups = [...groups.values()];
  return chart;
}

// One statement of nodes and links: `A & B -->|text| C["label"]:::class --> D`.
function chain(text) {
  const sets = [];
  const links = [];
  let i = 0;
  const space = () => { while (/\s/.test(text[i] ?? '')) i++; };
  const fail = (why) => ({ why: `${why} at "${text.slice(i, i + 24)}"` });
  for (;;) {
    const set = [];
    for (;;) {
      space();
      ID.lastIndex = i;
      const m = ID.exec(text);
      if (!m) return fail('a node was expected');
      i = ID.lastIndex;
      const n = { id: m[0], label: null, shape: 'rect', classes: [] };
      if (text.startsWith('@{', i)) {
        const to = text.indexOf('}', i);
        if (to < 0) return fail('a node\'s @{ } never closes');
        const body = text.slice(i + 2, to);
        n.label = /\blabel:\s*"([^"]*)"/.exec(body)?.[1] ?? null;
        n.shape = /\bshape:\s*([\w-]+)/.exec(body)?.[1] ?? 'rect';
        i = to + 1;
      } else {
        const shaped = shape(text, i);
        if (shaped === undefined) return fail('a node\'s shape never closes');
        if (shaped) { n.label = shaped.label; n.shape = shaped.shape; i = shaped.to; }
      }
      while (text.startsWith(':::', i)) {
        const c = /[\w-]+/y;
        c.lastIndex = i + 3;
        const cls = c.exec(text);
        if (!cls) return fail('a class was expected');
        n.classes.push(cls[0]);
        i = c.lastIndex;
      }
      set.push(n);
      space();
      if (text[i] !== '&') break;
      i++;
    }
    sets.push(set);
    if (i >= text.length) return { sets, links };
    const link = readLink(text, i);
    if (!link) return fail('a link was expected');
    links.push(link.link);
    i = link.to;
  }
}

// A node's shape at `i`: null when there is none, undefined when it never closes.
function shape(text, i) {
  const opened = SHAPES.filter(([open]) => text.startsWith(open, i));
  if (!opened.length) return null;
  const longest = opened[0][0];
  let best;
  for (const [open, close, name] of opened.filter(([o]) => o === longest)) {
    let from = i + open.length;
    while (/\s/.test(text[from] ?? '')) from++;
    if (text[from] === '"') from = text.indexOf('"', from + 1);
    const to = from < 0 ? -1 : text.indexOf(close, from);
    if (to >= 0 && (!best || to < best.at)) best = { at: to, to: to + close.length, shape: name, label: unquote(text.slice(i + open.length, to)) };
  }
  return best;
}

function readLink(text, i) {
  WHOLE.lastIndex = i;
  let m = WHOLE.exec(text);
  if (m) {
    const line = m[2] ? 'solid' : m[4] ? 'thick' : m[6] ? 'dotted' : 'hidden';
    const link = { label: '', line, start: HEAD[m[1]] ?? 'none', end: HEAD[m[3] ?? m[5] ?? m[7]] ?? 'none' };
    let to = WHOLE.lastIndex;
    const piped = /\s*\|([^|]*)\|/y;
    piped.lastIndex = to;
    const worded = piped.exec(text);
    if (worded) { link.label = unquote(worded[1]); to = piped.lastIndex; }
    return { link, to };
  }
  OPENS.lastIndex = i;
  m = OPENS.exec(text);
  if (!m) return null;
  let from = OPENS.lastIndex;
  const start = from;
  while (/\s/.test(text[from] ?? '')) from++;
  if (text[from] === '"') from = text.indexOf('"', from + 1) + 1;
  const closer = new RegExp(CLOSES[m[2]]);
  closer.lastIndex = from;
  const c = closer.exec(text);
  if (!c) return null;
  return {
    link: { label: unquote(text.slice(start, c.index)), line: LINE[m[2]], start: HEAD[m[1]] ?? 'none', end: HEAD[c[1]] ?? 'none' },
    to: closer.lastIndex,
  };
}
