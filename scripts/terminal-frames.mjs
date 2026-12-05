#!/usr/bin/env node
// terminal-frames: the frames /terminal/ replays and the README figure, recorded from the
// executable itself (I5046, rule project.the-terminal-page-replays-current-frames).
//
//   node scripts/terminal-frames.mjs [--bin PATH]          record and write both files
//   node scripts/terminal-frames.mjs --check [--bin PATH]  write nothing; exit 10 when either is stale
//
// The input is one recorded collection, test/fixtures/terminal/collection.json (invented
// machines alpha to golf, nothing real). From it the generator derives a timeline of
// collections a minute apart (load, memory and disk moving, one machine coming back), and has
// `majordomus mesh top` draw every step through MESHMON_REPLAY, in a state directory of its own
// that carries the history from step to step, exactly as a watching terminal accumulates it.
// Every step is drawn at every size preset, for the whole page and for every panel the command
// zooms to (read from `mesh top --help`, never listed here), at every colour depth.
//
// Output:
//   site/data/terminal/frames.json            what the page reads (schema terminal-frames/v1)
//   site/static/images/readme/mesh-top.svg    the README figure, one frame drawn by site/terminal.mjs
//
// The executable is --bin, else $MAJORDOMUS_BIN, else bin/majordomus. When it offers no
// `mesh top` (a tree before I5042 landed), the frames cannot be drawn again: the check then
// holds frames.json to the digest of its inputs and the figure to frames.json, says on one line
// that the frames were not drawn again, and exits 0 only if both hold.
//
// Exit 0 current (or written), 10 stale, 12 cannot tell (an input or the executable unreadable).

import { execFile, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { availableParallelism, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { frameSvg } from '../site/terminal.mjs';

export const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
export const INPUT = 'test/fixtures/terminal/collection.json';
export const ROLES = 'share/design/surface.css';
export const FRAMES = 'site/data/terminal/frames.json';
export const FIGURE = 'site/static/images/readme/mesh-top.svg';
export const SCHEMA = 'terminal-frames/v1';

// The terminal sizes the page offers, smallest first: the TUI's minimum, the classic VT100, and
// the widths at which its layout changes (ADR 0245's breakpoints), up to a wide monitor.
export const SIZES = [
  { cols: 60, rows: 20, label: 'Minimum' },
  { cols: 80, rows: 24, label: 'VT100' },
  { cols: 100, rows: 30, label: 'Laptop' },
  { cols: 120, rows: 36, label: 'Medium' },
  { cols: 150, rows: 40, label: 'Wide' },
  { cols: 220, rows: 60, label: 'Ultra-wide' },
].map((s) => ({ id: `${s.cols}x${s.rows}`, ...s }));

// Colour depths as a terminal announces them. The executable decides what it draws from the
// environment; mono is the page without --colour.
export const DEPTHS = [
  { id: 'truecolor', label: '24-bit', colour: true, env: { COLORTERM: 'truecolor', TERM: 'xterm-256color' } },
  { id: '256', label: '256 colours', colour: true, env: { TERM: 'xterm-256color' } },
  { id: '16', label: '16 colours', colour: true, env: { TERM: 'xterm' } },
  { id: 'mono', label: 'No colour', colour: false, env: { TERM: 'xterm-256color', NO_COLOR: '1' } },
];

export const STEPS = 8;
export const FIGURE_AT = { view: 'overview', size: '150x40', depth: 'truecolor' };

// ---------------------------------------------------------------------------------------------
// Pure parts (scripts/lib/terminal/terminal.test.mjs)

// The panels `mesh top --zoom` accepts, from its help: "- K: Title: description".
export function viewsFromHelp(help) {
  const views = [{ id: 'overview', key: '', title: 'Overview', label: 'Overview',
    description: 'The whole page, every panel at once' }];
  const zoom = help.split(/\n\s*--/).find((b) => /^zoom\b/.test(b));
  if (!zoom) return views;
  for (const m of zoom.matchAll(/^\s*- ([0-9a-z]): (.+)$/gm)) {
    const title = m[2].trim();
    const cut = title.indexOf(':');
    const label = cut > 0 ? title.slice(0, cut) : title.split(' ')[0];
    views.push({ id: m[1], key: m[1], title, label,
      description: cut > 0 ? title.slice(cut + 1).trim() : title });
  }
  return views;
}

// A number that moves smoothly and deterministically with the step.
const wave = (base, amp, step, phase) => Math.round((base + amp * Math.sin(step * 0.9 + phase)) * 10) / 10;

// The collection of one step: a minute after the previous one, the machines' load, memory and
// disk moving, and the machine that could not be reached answering from the middle on.
export function stepOf(base, step) {
  const c = JSON.parse(JSON.stringify(base));
  c.at = base.at + 60 * step;
  if (c.local) {
    c.local.load = wave(c.local.load, 6, step, 0);
    c.local.mem_used_pct = Math.min(99, Math.round(wave(c.local.mem_used_pct - 8, 8, step, 1)));
    c.local.disk_free_g = wave(c.local.disk_free_g, 4, step, 2);
  }
  for (const [name, p] of Object.entries(c.probes || {})) {
    const k = name.length;
    if (p.stats) {
      p.stats.load = Math.max(0, wave(p.stats.load, 5, step, k));
      p.stats.mem_used_pct = Math.min(99, Math.max(1, Math.round(wave(p.stats.mem_used_pct - 6, 6, step, k + 1))));
      p.stats.disk_free_g = Math.max(1, wave(p.stats.disk_free_g + 3, 3, step, k + 2));
    } else if (step >= Math.floor(STEPS / 2) && p.err && /host key/.test(p.err)) {
      p.stats = { load: wave(3, 2, step, k), ncpu: 8, mem_used_pct: 41, disk_free_g: 120, up_s: 600 + 60 * step, via: 'ssh' };
      p.err = null;
    }
  }
  // what happens on GitHub meanwhile, each from its step on, so the change log fills as it would
  const iso = (t) => new Date(t * 1000).toISOString().replace('.000Z', 'Z');
  const at = (k) => step >= k;
  if (Array.isArray(c.runs) && c.runs.length) {
    for (let k = 1; k < step; k += 2) {
      c.runs.unshift({ ...base.runs[0], status: 'completed', conclusion: k === 3 ? 'failure' : 'success',
        databaseId: 900 + k, createdAt: iso(base.at + 60 * k) });
    }
  }
  if (c.git && at(3)) {
    c.git = { ...c.git, sha: 'f00dfeed123', at: base.at + 180, subject: 'Merge pull request #11 from example/replay',
      since_tag: (c.git.since_tag || 0) + 1 };
  }
  if (Array.isArray(c.prs) && c.prs.length) {
    if (at(3)) c.prs = c.prs.filter((p) => p.number !== 11);
    if (at(5)) c.prs.push({ ...base.prs[0], number: 15, title: 'The terminal replays its own frames', isDraft: false,
      mergeStateStatus: 'BLOCKED', headRefName: 'feature/replay', updatedAt: iso(base.at + 300) });
  }
  return c;
}

// Unique lines and frames that name them: a step that changes three rows stores three rows.
export function table() {
  const lines = [];
  const index = new Map();
  return {
    lines,
    add(page) {
      return page.map((l) => {
        if (!index.has(l)) { index.set(l, lines.length); lines.push(l); }
        return index.get(l);
      });
    },
  };
}

// A depth whose every frame is another depth's is recorded as that depth (`same_as`), so the
// page says the renderer draws it so instead of storing the same bytes twice.
export function dedupeDepths(depths, frames) {
  const out = [];
  for (const d of depths) {
    const keys = Object.keys(frames).filter((k) => k.endsWith(`/${d.id}`));
    const twin = out.find((o) => !o.same_as
      && keys.every((k) => JSON.stringify(frames[k]) === JSON.stringify(frames[k.replace(/[^/]+$/, o.id)])));
    out.push({ id: d.id, label: d.label, same_as: twin ? twin.id : null });
    if (twin) for (const k of keys) delete frames[k];
  }
  return out;
}

export const digest = (...parts) => createHash('sha256').update(parts.join('\0')).digest('hex');

// ---------------------------------------------------------------------------------------------
// The executable

export function executable(args, env = process.env) {
  const a = args.indexOf('--bin');
  if (a >= 0 && args[a + 1]) return resolve(args[a + 1]);
  if (env.MAJORDOMUS_BIN) return env.MAJORDOMUS_BIN;
  return join(ROOT, 'bin', 'majordomus');
}

export function help(bin) {
  try {
    return execFileSync(bin, ['mesh', 'top', '--help'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
  } catch {
    return null;
  }
}

function drawArgs({ replay, state, home, size, view, depth }) {
  const args = ['mesh', 'top', '--width', String(size.cols), '--height', String(size.rows)];
  if (view.key) args.push('--zoom', view.key);
  if (depth.colour) args.push('--colour');
  const env = { PATH: '/usr/bin:/bin', HOME: home, MESHMON_REPLAY: replay, MESHMON_STATE: state,
    MESHMON_REPO: home, MESHMON_ALIASES: 'charlie=c3', LANG: 'C.UTF-8', ...depth.env };
  return { args, env };
}

const page = (stdout) => stdout.replace(/\n$/, '').split('\n');

function draw(bin, job) {
  const { args, env } = drawArgs(job);
  return new Promise((done, fail) => {
    execFile(bin, args, { env, encoding: 'utf8', maxBuffer: 1 << 24 }, (e, stdout) => (e ? fail(e) : done(page(stdout))));
  });
}

// Run `jobs` (functions returning promises) at most `width` at a time; results in job order.
export async function pool(jobs, width) {
  const results = new Array(jobs.length);
  let next = 0;
  const lane = async () => {
    while (next < jobs.length) {
      const i = next++;
      results[i] = await jobs[i]();
    }
  };
  await Promise.all(Array.from({ length: Math.max(1, Math.min(width, jobs.length)) }, lane));
  return results;
}

// Every frame, drawn by the executable. Each step is collected once into the shared history, as
// a watching terminal would; each drawing then runs in its own copy of the history before that
// step, so neither the order nor the parallelism of the drawings can change what they show.
export async function record(bin, base, helpText, width = Math.max(1, availableParallelism() - 1)) {
  const views = viewsFromHelp(helpText);
  const work = mkdtempSync(join(tmpdir(), 'terminal-frames.'));
  try {
    const home = join(work, 'home');
    mkdirSync(home);
    const history = join(work, 'history');
    mkdirSync(history);
    const t = table();
    const frames = {};
    const steps = [];
    for (let s = 0; s < STEPS; s++) {
      const c = stepOf(base, s);
      const replay = join(work, `step-${s}.json`);
      writeFileSync(replay, JSON.stringify(c, null, 2));
      steps.push({ at: new Date(c.at * 1000).toISOString().replace('.000Z', 'Z'),
        label: s === 0 ? 'first collection' : `+${s} min` });
      const jobs = [];
      for (const size of SIZES) {
        for (const view of views) {
          for (const depth of DEPTHS) {
            const n = jobs.length;
            jobs.push(async () => {
              const state = join(work, `state-${s}-${n}`);
              cpSync(history, state, { recursive: true });
              try {
                return [`${view.id}/${size.id}/${depth.id}`, await draw(bin, { replay, state, home, size, view, depth })];
              } finally {
                rmSync(state, { recursive: true, force: true });
              }
            });
          }
        }
      }
      for (const [key, lines] of await pool(jobs, width)) (frames[key] ||= []).push(t.add(lines));
      // this step joins the history the next one is drawn over
      await draw(bin, { replay, state: history, home, size: SIZES[0], view: views[0], depth: DEPTHS[3] });
    }
    const depths = dedupeDepths(DEPTHS, frames);
    const version = execFileSync(bin, ['--version'], { encoding: 'utf8' }).trim();
    return { views, steps, depths, frames, lines: t.lines, version };
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

export function document({ views, steps, depths, frames, lines, version }, inputDigest) {
  return {
    schema: SCHEMA,
    generator: 'scripts/terminal-frames.mjs',
    command: 'majordomus mesh top --width W --height H [--zoom K] [--colour]',
    renderer: { version },
    inputs: { collection: INPUT, digest: inputDigest },
    defaults: { view: 'overview', size: '120x36', depth: 'truecolor', interval_ms: 900 },
    steps,
    sizes: SIZES,
    views,
    depths,
    lines,
    frames,
  };
}

// The terminal's ground and ink in the figure: the design's dark --mj-bg and --mj-fg, read from
// the projection of share/design/tokens.yaml the site's stylesheet imports, so the figure wears
// the colours the page's screen does.
export function darkRoles(css) {
  const dark = css.match(/\.dark\s*\{([^}]*)\}/);
  const role = (name) => dark && (dark[1].match(new RegExp(`--mj-${name}:\\s*([^;]+);`)) || [])[1];
  const ground = role('bg');
  const ink = role('fg');
  if (!ground || !ink) throw new Error('share/design/surface.css declares no dark --mj-bg and --mj-fg');
  return { ground: ground.trim(), ink: ink.trim() };
}

export function figureOf(doc, roles) {
  const { view, size, depth } = FIGURE_AT;
  const frames = doc.frames[`${view}/${size}/${depth}`];
  const last = frames[frames.length - 1];
  return frameSvg(last.map((i) => doc.lines[i]), {
    ...roles,
    title: `majordomus mesh top at ${size.replace('x', ' by ')}, ${doc.renderer.version}, drawn from the fixture at its last step`,
  });
}

// The digest frames.json is held to when the executable cannot draw it again: the collection,
// this generator and the module that draws the figure.
export function inputDigest(root = ROOT) {
  const read = (p) => readFileSync(join(root, p), 'utf8');
  return digest(read(INPUT), read('scripts/terminal-frames.mjs'));
}

export const serialise = (doc) => `${JSON.stringify(doc)}\n`;

// ---------------------------------------------------------------------------------------------

export async function main(args, { root = ROOT, out = console.log, err = console.error } = {}) {
  const check = args.includes('--check');
  const bin = executable(args);
  const at = (p) => join(root, p);
  let base;
  try {
    base = JSON.parse(readFileSync(at(INPUT), 'utf8'));
  } catch (e) {
    err(`terminal-frames: ${INPUT} cannot be read: ${e.message}`);
    return 12;
  }
  const want = inputDigest(root);
  const helpText = help(bin);
  let doc;
  if (helpText && /--zoom/.test(helpText)) {
    try {
      doc = document(await record(bin, base, helpText), want);
    } catch (e) {
      err(`terminal-frames: ${bin} could not draw a frame: ${e.message.split('\n')[0]}`);
      return 12;
    }
  } else {
    if (!existsSync(at(FRAMES))) {
      err(`terminal-frames: ${bin} offers no \`mesh top\` and ${FRAMES} does not exist; nothing can be drawn`);
      return 12;
    }
    doc = JSON.parse(readFileSync(at(FRAMES), 'utf8'));
    out(`terminal-frames: ${bin} offers no \`mesh top\`; the frames were not drawn again, only held to their inputs`);
    if (doc.inputs.digest !== want) {
      err(`terminal-frames: ${FRAMES} was recorded from other inputs (${doc.inputs.digest.slice(0, 12)}, these are ${want.slice(0, 12)}); record it with an executable that offers \`mesh top\``);
      return 10;
    }
  }
  let roles;
  try {
    roles = darkRoles(readFileSync(at(ROLES), 'utf8'));
  } catch (e) {
    err(`terminal-frames: ${ROLES}: ${e.message}`);
    return 12;
  }
  const files = [[FRAMES, serialise(doc)], [FIGURE, figureOf(doc, roles)]];
  let stale = 0;
  for (const [p, body] of files) {
    const now = existsSync(at(p)) ? readFileSync(at(p), 'utf8') : null;
    if (now === body) { out(`terminal-frames: ${p} is current`); continue; }
    if (check) {
      err(`terminal-frames: ${p} is stale; run: node scripts/terminal-frames.mjs`);
      stale++;
    } else {
      mkdirSync(dirname(at(p)), { recursive: true });
      writeFileSync(at(p), body);
      out(`terminal-frames: wrote ${p}`);
    }
  }
  return stale ? 10 : 0;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = await main(process.argv.slice(2));
}
