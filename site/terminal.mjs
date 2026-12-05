// terminal.mjs: the terminal replay (I5046). One module, two readers.
//
// - In the browser, /terminal/ loads it as /js/terminal.mjs and `mount()` wires the page: tabs
//   per screen, play/pause and a scrubber over the recorded steps, terminal-size presets,
//   colour depth, the state in the address and a full-viewport mode Escape leaves.
// - In node, scripts/terminal-frames.mjs imports the same parser to draw the README figure, so
//   the figure and the page read ANSI one way and cannot disagree about a colour.
//
// The frames are the executable's own output (`majordomus mesh top --colour`), recorded by
// scripts/terminal-frames.mjs into site/data/terminal/frames.json. Nothing here lays out a
// panel or picks a colour of the TUI's: it parses SGR sequences and paints what they say.
// Docs: docs/TERMINAL_REPLAY.md. Rule: project.the-terminal-page-replays-current-frames.

// No colour here is a choice of this page. A frame names its colours as SGR codes, and this
// module only turns a code into the colour every terminal agrees it means: a 24-bit triple as
// itself, a 256-colour index by xterm's arithmetic, one of the sixteen by xterm's table. The
// terminal's own ground and ink, the colours a frame leaves unnamed, are the design's dark
// roles: the page draws the screen inside a `.dark` subtree on --mj-bg with --mj-fg, and the
// figure reads the same two roles from share/design/surface.css (scripts/terminal-frames.mjs).
// So design-check (project.design-tokens-declared-once) finds no colour literal here.

const hex = (n) => n.toString(16).padStart(2, '0');
export const hexOf = (r, g, b) => `#${hex(r)}${hex(g)}${hex(b)}`;

// The sixteen ANSI colours, as xterm's table gives them, so a 16-colour frame looks here as it
// does in a stock xterm.
export const ANSI16 = [
  [0, 0, 0], [205, 0, 0], [0, 205, 0], [205, 205, 0], [0, 0, 238], [205, 0, 205], [0, 205, 205],
  [229, 229, 229], [127, 127, 127], [255, 0, 0], [0, 255, 0], [255, 255, 0], [92, 92, 255],
  [255, 0, 255], [0, 255, 255], [255, 255, 255],
].map(([r, g, b]) => hexOf(r, g, b));

// xterm's 256-colour palette: 16 system colours, a 6×6×6 cube, 24 greys.
export function xterm256(n) {
  if (n < 16) return ANSI16[n];
  if (n < 232) {
    const i = n - 16;
    const v = (c) => (c === 0 ? 0 : 55 + c * 40);
    return hexOf(v(Math.floor(i / 36)), v(Math.floor(i / 6) % 6), v(i % 6));
  }
  const g = 8 + (n - 232) * 10;
  return hexOf(g, g, g);
}

const PLAIN = Object.freeze({ fg: null, bg: null, bold: false, dim: false, italic: false,
  underline: false, inverse: false });

// One SGR parameter list applied to a style; returns the new style. Unknown codes are ignored,
// as a terminal ignores them.
export function applySgr(style, params) {
  const s = { ...style };
  const p = params.length ? params : [0];
  for (let i = 0; i < p.length; i++) {
    const c = p[i];
    if (c === 0) Object.assign(s, PLAIN);
    else if (c === 1) s.bold = true;
    else if (c === 2) s.dim = true;
    else if (c === 3) s.italic = true;
    else if (c === 4) s.underline = true;
    else if (c === 7) s.inverse = true;
    else if (c === 22) { s.bold = false; s.dim = false; }
    else if (c === 23) s.italic = false;
    else if (c === 24) s.underline = false;
    else if (c === 27) s.inverse = false;
    else if (c >= 30 && c <= 37) s.fg = ANSI16[c - 30];
    else if (c >= 90 && c <= 97) s.fg = ANSI16[c - 90 + 8];
    else if (c >= 40 && c <= 47) s.bg = ANSI16[c - 40];
    else if (c >= 100 && c <= 107) s.bg = ANSI16[c - 100 + 8];
    else if (c === 39) s.fg = null;
    else if (c === 49) s.bg = null;
    else if (c === 38 || c === 48) {
      const key = c === 38 ? 'fg' : 'bg';
      if (p[i + 1] === 5 && i + 2 < p.length) { s[key] = xterm256(p[i + 2] & 255); i += 2; }
      else if (p[i + 1] === 2 && i + 4 < p.length) {
        s[key] = hexOf(p[i + 2] & 255, p[i + 3] & 255, p[i + 4] & 255); i += 4;
      }
    }
  }
  return s;
}

const SAME = (a, b) => a.fg === b.fg && a.bg === b.bg && a.bold === b.bold && a.dim === b.dim
  && a.italic === b.italic && a.underline === b.underline && a.inverse === b.inverse;

// A line of terminal output as runs of one style each: [{ text, style }]. The style a line ends
// in is not carried into the next, because every recorded line is drawn on its own.
export function parseAnsi(line) {
  const runs = [];
  let style = PLAIN;
  let text = '';
  const push = () => {
    if (!text) return;
    const last = runs[runs.length - 1];
    if (last && SAME(last.style, style)) last.text += text;
    else runs.push({ text, style });
    text = '';
  };
  // eslint-disable-next-line no-control-regex
  const rx = /\x1b\[([0-9;:]*)([A-Za-z])/g;
  let at = 0;
  let m;
  while ((m = rx.exec(line))) {
    text += line.slice(at, m.index);
    at = rx.lastIndex;
    if (m[2] !== 'm') continue;
    push();
    style = applySgr(style, m[1] === '' ? [] : m[1].split(/[;:]/).map((x) => Number(x) || 0));
  }
  text += line.slice(at);
  push();
  return runs;
}

// The colours a style is painted in; null is the terminal's own, which the surface supplies.
// Inverse swaps them, and a swapped default becomes the terminal's ground or ink (`theme`).
export function paint(style, theme = { ground: null, ink: null }) {
  if (!style.inverse) return { fg: style.fg || null, bg: style.bg || null };
  return { fg: style.bg || theme.ground, bg: style.fg || theme.ink };
}

// The columns a string takes: one per code point. The recorded pages hold box drawing, blocks
// and Braille, all one cell wide; the renderer pads every line to the page width with them.
export const columns = (s) => Array.from(s).length;

const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
// A space in SVG text collapses with its neighbours wherever a renderer ignores xml:space, as
// an <img> of the figure does in Chrome: a no-break space keeps every column.
const keep = (s) => esc(s).replace(/ /g, '\u00a0');

// The README figure: one frame as SVG, each run placed at its own column so the boxes line up
// whatever monospace font the reader's browser picks. `title` is the figure's accessible name.
export function frameSvg(lines, { title, ground, ink, cell = 8.4, line = 17, font = 14, pad = 12 }) {
  const rows = lines.map(parseAnsi);
  const width = Math.max(0, ...lines.map((l) => columns(l.replace(/\x1b\[[0-9;:]*[A-Za-z]/g, ''))));
  const w = Math.ceil(width * cell + 2 * pad);
  const h = Math.ceil(rows.length * line + 2 * pad);
  const out = [];
  out.push(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" role="img" aria-labelledby="t">`);
  out.push(`<title id="t">${esc(title || 'A terminal frame')}</title>`);
  out.push(`<rect width="${w}" height="${h}" rx="10" fill="${ground}"/>`);
  const grounds = [];
  const texts = [];
  rows.forEach((runs, r) => {
    let col = 0;
    const y = pad + r * line;
    for (const run of runs) {
      const n = columns(run.text);
      const { fg, bg } = paint(run.style, { ground, ink });
      const x = (pad + col * cell).toFixed(1);
      if (bg) grounds.push(`<rect x="${x}" y="${y}" width="${(n * cell).toFixed(1)}" height="${line}" fill="${bg}"/>`);
      if (run.text.trim()) {
        const attrs = [`x="${x}"`, `y="${(y + line * 0.78).toFixed(1)}"`];
        if (fg) attrs.push(`fill="${fg}"`);
        if (run.style.bold) attrs.push('font-weight="700"');
        if (run.style.dim) attrs.push('opacity="0.6"');
        if (run.style.italic) attrs.push('font-style="italic"');
        if (run.style.underline) attrs.push('text-decoration="underline"');
        texts.push(`<text ${attrs.join(' ')}>${keep(run.text)}</text>`);
      }
      col += n;
    }
  });
  out.push(...grounds);
  out.push(`<g font-family="ui-monospace, SFMono-Regular, Menlo, Consolas, monospace" font-size="${font}" fill="${ink}">`);
  out.push(...texts);
  out.push('</g>', '</svg>');
  return out.join('\n') + '\n';
}

// ---------------------------------------------------------------------------------------------
// The page. Everything below reads frames.json (schema terminal-frames/v1) and the controls the
// template rendered from the same file; it adds no control of its own.

// The frames of one view, size and depth, following a depth the renderer draws as another.
export function framesOf(data, { view, size, depth }) {
  const d = data.depths.find((x) => x.id === depth);
  const drawn = d && d.same_as ? d.same_as : depth;
  return data.frames[`${view}/${size}/${drawn}`] || null;
}

// The state the address asks for, each key checked against what the data holds; a key the data
// does not know falls back to the default, so an old link never shows an empty screen.
export function stateFrom(search, data) {
  const q = new URLSearchParams(search);
  const pick = (k, list, dflt) => (list.includes(q.get(k)) ? q.get(k) : dflt);
  const last = data.steps.length - 1;
  const n = Number.parseInt(q.get('step') || '', 10);
  return {
    view: pick('view', data.views.map((v) => v.id), data.defaults.view),
    size: pick('size', data.sizes.map((s) => s.id), data.defaults.size),
    depth: pick('depth', data.depths.map((d) => d.id), data.defaults.depth),
    step: Number.isInteger(n) && n >= 0 && n <= last ? n : last,
    full: q.get('full') === '1',
  };
}

// The address for a state, keeping every parameter it does not own (lesson of 2026-12-03: a
// query writer merges, it never rebuilds).
export function searchFor(search, state) {
  const q = new URLSearchParams(search);
  q.set('view', state.view);
  q.set('size', state.size);
  q.set('depth', state.depth);
  q.set('step', String(state.step));
  if (state.full) q.set('full', '1'); else q.delete('full');
  return `?${q.toString()}`;
}

// The view a key opens, as the TUI's own zoom keys do; Escape is handled by the caller.
export const viewForKey = (data, key) => data.views.find((v) => v.key && v.key === key) || null;

export function runNode(doc, run, theme) {
  const span = doc.createElement('span');
  span.textContent = run.text;
  const { fg, bg } = paint(run.style, theme);
  if (fg) span.style.color = fg;
  if (bg) span.style.backgroundColor = bg;
  if (run.style.bold) span.style.fontWeight = '700';
  if (run.style.dim) span.style.opacity = '0.6';
  if (run.style.italic) span.style.fontStyle = 'italic';
  if (run.style.underline) span.style.textDecoration = 'underline';
  return span;
}

export function mount(root, data, win = window) {
  const doc = root.ownerDocument;
  const $ = (sel) => root.querySelector(sel);
  const $$ = (sel) => [...root.querySelectorAll(sel)];
  const screen = $('[data-term-screen]');
  const scrub = $('[data-term-step]');
  const play = $('[data-term-play]');
  const full = $('[data-term-full]');
  const status = $('[data-term-status]');
  const cache = new Map();
  // the terminal's ground and ink, as the design's dark roles resolve on this page
  const look = win.getComputedStyle(screen.parentElement);
  const theme = { ground: look.backgroundColor, ink: look.color };
  let state = stateFrom(win.location.search, data);
  let timer = null;

  const line = (i) => {
    if (!cache.has(i)) {
      const frag = doc.createDocumentFragment();
      for (const run of parseAnsi(data.lines[i])) frag.appendChild(runNode(doc, run, theme));
      cache.set(i, frag);
    }
    return cache.get(i).cloneNode(true);
  };

  const fit = () => {
    const size = data.sizes.find((s) => s.id === state.size);
    const box = Math.max(1, screen.parentElement.clientWidth);
    // 0.6 em is the advance of the monospace stack the page sets; 7 px is the smallest legible
    // size, below which the scroller takes over
    const px = Math.max(7, Math.min(16, Math.floor((box - 24) / (size.cols * 0.6) * 10) / 10));
    screen.style.fontSize = `${px}px`;
  };

  const draw = () => {
    const frames = framesOf(data, state);
    const rows = frames[Math.min(state.step, frames.length - 1)];
    const out = doc.createDocumentFragment();
    rows.forEach((i, r) => {
      if (r) out.appendChild(doc.createTextNode('\n'));
      out.appendChild(line(i));
    });
    screen.replaceChildren(out);
    const view = data.views.find((v) => v.id === state.view);
    const depth = data.depths.find((d) => d.id === state.depth);
    const size = data.sizes.find((s) => s.id === state.size);
    screen.setAttribute('aria-label', `majordomus mesh top, ${view.title}, ${size.cols} by ${size.rows}, ${depth.label}, step ${state.step + 1} of ${data.steps.length}`);
    for (const b of $$('[data-term-view]')) {
      const on = b.dataset.termView === state.view;
      b.setAttribute('aria-selected', String(on));
      b.tabIndex = on ? 0 : -1;
    }
    for (const b of $$('[data-term-size]')) b.setAttribute('aria-checked', String(b.dataset.termSize === state.size));
    for (const b of $$('[data-term-depth]')) b.setAttribute('aria-checked', String(b.dataset.termDepth === state.depth));
    scrub.value = String(state.step);
    $('[data-term-step-label]').textContent = `${state.step + 1} / ${data.steps.length} · ${data.steps[state.step].label}`;
    play.setAttribute('aria-pressed', String(timer !== null));
    play.querySelector('[data-term-play-label]').textContent = timer !== null ? 'Pause' : 'Play';
    root.toggleAttribute('data-term-maximized', state.full);
    full.setAttribute('aria-pressed', String(state.full));
    doc.documentElement.classList.toggle('overflow-hidden', state.full);
    status.textContent = depth.same_as
      ? `${data.renderer.version} draws ${depth.label} as ${data.depths.find((d) => d.id === depth.same_as).label}; shown as it draws it.`
      : `${data.renderer.version}, ${size.cols}×${size.rows}, ${depth.label}.`;
    fit();
    win.history.replaceState(null, '', searchFor(win.location.search, state));
  };

  const set = (patch) => { state = { ...state, ...patch }; draw(); };
  const stop = () => { if (timer !== null) { win.clearInterval(timer); timer = null; } };
  const toggle = () => {
    if (timer !== null) { stop(); draw(); return; }
    timer = win.setInterval(() => set({ step: (state.step + 1) % data.steps.length }), data.defaults.interval_ms);
    draw();
  };

  for (const b of $$('[data-term-view]')) b.addEventListener('click', () => set({ view: b.dataset.termView }));
  for (const b of $$('[data-term-size]')) b.addEventListener('click', () => set({ size: b.dataset.termSize }));
  for (const b of $$('[data-term-depth]')) b.addEventListener('click', () => set({ depth: b.dataset.termDepth }));
  scrub.addEventListener('input', () => { stop(); set({ step: Number(scrub.value) }); });
  play.addEventListener('click', toggle);
  full.addEventListener('click', () => set({ full: !state.full }));
  $('[role="tablist"]').addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
    const ids = data.views.map((v) => v.id);
    const i = ids.indexOf(e.target.dataset.termView) + (e.key === 'ArrowRight' ? 1 : -1);
    set({ view: ids[(i + ids.length) % ids.length] });
    root.querySelector(`[data-term-view="${state.view}"]`).focus();
    e.preventDefault();
  });
  // The TUI's own keys, while the screen has the focus or fills the viewport: its zoom keys open
  // a view, Escape leaves the full viewport first and the zoom second, space plays, the arrows
  // step through time.
  doc.addEventListener('keydown', (e) => {
    if (!state.full && !screen.contains(doc.activeElement)) return;
    if (e.key === 'Escape') {
      if (state.full) set({ full: false });
      else set({ view: data.defaults.view });
    } else if (e.key === ' ') toggle();
    else if (e.key === 'ArrowRight') { stop(); set({ step: Math.min(state.step + 1, data.steps.length - 1) }); }
    else if (e.key === 'ArrowLeft') { stop(); set({ step: Math.max(state.step - 1, 0) }); }
    else {
      const v = viewForKey(data, e.key);
      if (!v) return;
      set({ view: v.id });
    }
    e.preventDefault();
  });
  win.addEventListener('resize', fit);
  root.hidden = false;
  const fallback = doc.querySelector('[data-term-fallback]');
  if (fallback) fallback.hidden = true;
  draw();
  return { set, toggle };
}

// The page's own start: fetch the frames the root names and mount. A page without the root
// (node, or another page) does nothing.
export async function start(doc = globalThis.document) {
  const root = doc && doc.querySelector('[data-term-root]');
  if (!root) return null;
  const reply = await fetch(root.dataset.termSrc);
  return mount(root, await reply.json(), doc.defaultView);
}

if (globalThis.document) start();
