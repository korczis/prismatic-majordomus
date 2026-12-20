// js-coverage.mjs: the one reading of JavaScript coverage in this repository (I4888, rule
// project.new-code-is-covered, the owner's order that every line a change adds is run by a test).
//
// Two readings come in, both V8's own ScriptCoverage (functions, each with ranges whose first is
// the whole function and the rest its blocks, a nested range after the range that holds it):
//
//   browser  what scripts/lib/browser-coverage.mjs writes from every page a Playwright run opens
//            through scripts/lib/browser.mjs (MJ_JS_COVERAGE_DIR): the URL the server answered
//            and the source it served, mapped back to the file under share/ by MOUNTS
//   node     what Node writes under NODE_V8_COVERAGE: file:// URLs, the source read from disk
//
// Painting a script's ranges in that order leaves every character with the count of the
// innermost range around it; a line ran when one of its characters did (the template is
// sonic-playground's test/e2e/v8lines.cjs). The gate is that painting intersected with the lines
// git says a change added or modified: a changed executable line no test ran is refused, by file
// and line, unless it carries a written reason, and every reason is listed on every run.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

// Where the executable serves each surface's scripts from (ADR 0135): the URL prefix and the
// directory under share/, read from the crate's own declarations (cockpit::assets::{DIR, PREFIX}
// and ui::{ASSETS_DIR, ASSETS_PREFIX}) so that a surface moved there is followed here, never typed
// twice. A declaration that cannot be read stops the reading rather than mapping nothing.
const CRATE = fileURLToPath(new URL('../../apps/majordomus-cli/src/', import.meta.url));
export function mounts(crate = CRATE) {
  const constant = (file, name) => {
    const m = new RegExp(`pub const ${name}: &str = "([^"]+)";`)
      .exec(readFileSync(join(crate, file), 'utf8'));
    if (!m) throw new Error(`${file} declares no ${name}; no served script maps to a file`);
    return m[1];
  };
  return [
    { prefix: constant('ui/mod.rs', 'ASSETS_PREFIX'),
      dir: `share/${constant('ui/mod.rs', 'ASSETS_DIR')}/` },
    { prefix: constant('cockpit/assets.rs', 'PREFIX'),
      dir: `share/${constant('cockpit/assets.rs', 'DIR')}/` },
  ];
}
export const MOUNTS = mounts();

// A vendored library is a copy of someone else's release, built by scripts/cockpit-assets and
// not this repository's code to cover.
const VENDORED = /(^|\/)vendor\//;

/** The repository file a browser script URL was served from, or null when it is none. */
export function fileOf(url) {
  let path;
  try { path = new URL(url).pathname; } catch { return null; }
  const mount = MOUNTS.find((m) => path.startsWith(m.prefix));
  if (!mount) return null;
  const rest = decodeURIComponent(path.slice(mount.prefix.length));
  if (!/\.m?js$/.test(rest) || rest.split('/').includes('..') || VENDORED.test(rest)) return null;
  return mount.dir + rest;
}

/** Whether a repository path is browser JavaScript this gate holds. */
export function isBrowserFile(file) {
  return MOUNTS.some((m) => file.startsWith(m.dir)) && /\.m?js$/.test(file)
    && !VENDORED.test(file);
}

/** Whether a repository path is Node JavaScript a node reading can hold. */
export function isNodeFile(file) {
  return /^(scripts|test\/fixtures)\/.*\.m?js$/.test(file) || file === 'scripts/js-coverage';
}

/**
 * The way back from the source a page ran to the file it was read from, as a function of offsets,
 * or null when the two are not one text. The executable serves a module with each relative
 * import's specifier versioned (`'./socket.js'` becomes `'./socket.js?v=<digest>'`,
 * cockpit::assets::rewrite_imports), so V8's offsets are offsets into that text: every
 * `?v=<hex>` before a closing quote is taken out, and an offset after one moves back by its length.
 */
export function unserve(served, file) {
  if (served === file) return (o) => o;
  const cuts = [];
  let stripped = '';
  let last = 0;
  for (const m of served.matchAll(/\?v=[0-9a-f]+(?=['"])/g)) {
    stripped += served.slice(last, m.index);
    cuts.push([m.index, m[0].length]);
    last = m.index + m[0].length;
  }
  if (stripped + served.slice(last) !== file) return null;
  return (o) => {
    let shift = 0;
    for (const [at, len] of cuts) {
      if (o <= at) break;
      // an offset inside a cut is the end of the specifier it was added to
      if (o < at + len) return at - shift;
      shift += len;
    }
    return o - shift;
  };
}

/** Per character: -1 outside every range, 0 never executed, 1 executed. */
export function paint(source, functions) {
  const state = new Int8Array(source.length).fill(-1);
  for (const fn of functions || []) {
    for (const r of fn.ranges || []) {
      const end = Math.min(r.endOffset, source.length);
      state.fill(r.count > 0 ? 1 : 0, Math.max(0, r.startOffset), end);
    }
  }
  return state;
}

/** Two paintings of one source merged: executed anywhere is executed. */
export function merge(into, from) {
  for (let i = 0; i < into.length && i < from.length; i++) if (from[i] > into[i]) into[i] = from[i];
  return into;
}

// A line with nothing to execute: blank, a comment, or only punctuation.
const INERT = /^\s*(?:$|\/\/|\/\*|\*|#!|[{}()[\];,]+\s*$)/;

/** Whether a line of source holds anything to execute. */
export function executable(text) {
  return !INERT.test(text);
}

/** The lines (1-based) a painting says ran and the lines it says never ran. */
export function lines(source, state) {
  const covered = [];
  const uncovered = [];
  let at = 0;
  source.split('\n').forEach((text, i) => {
    if (executable(text)) {
      let seen = false;
      let ran = false;
      for (let k = 0; k < text.length && !ran; k++) {
        if (/\s/.test(text[k])) continue;
        const s = state[at + k];
        if (s === -1) continue;
        seen = true;
        ran = s === 1;
      }
      if (ran) covered.push(i + 1);
      else if (seen) uncovered.push(i + 1);
    }
    at += text.length + 1;
  });
  return { covered, uncovered };
}

/** The JSON readings in a directory, each `{ result: [ScriptCoverage] }`; unreadable ones named. */
function readings(dir) {
  const out = { entries: [], unreadable: [] };
  if (!dir || !existsSync(dir) || !statSync(dir).isDirectory()) return null;
  for (const name of readdirSync(dir).filter((n) => n.endsWith('.json')).sort()) {
    try {
      out.entries.push(...(JSON.parse(readFileSync(join(dir, name), 'utf8')).result || []));
    } catch (e) {
      out.unreadable.push(`${name}: ${e.message}`);
    }
  }
  return out;
}

/**
 * Read a coverage directory into file -> { covered, uncovered }. `kind` is 'browser' (the URL is
 * the server's, the source the one it served) or 'node' (a file:// URL, the source on disk).
 * A served source that is not this tree's file is refused as `foreign`: its offsets would paint
 * another text. An entry the browser gave no source for (a page left while its script was being
 * read) cannot be painted and says nothing of which text ran: it counts no line. Returns null when
 * the directory does not exist.
 */
export function read(dir, root, kind) {
  const found = readings(dir);
  if (!found) return null;
  const painted = new Map();
  const foreign = new Map();
  for (const entry of found.entries) {
    let file = null;
    if (kind === 'browser') file = fileOf(entry.url || '');
    else if ((entry.url || '').startsWith('file://')) {
      file = relative(root, fileURLToPath(entry.url)).split(sep).join('/');
      if (!isNodeFile(file)) file = null;
    }
    if (!file || !existsSync(join(root, file))) continue;
    if (kind === 'browser' && !entry.source) continue;
    const source = readFileSync(join(root, file), 'utf8');
    const back = kind === 'browser' ? unserve(entry.source || '', source) : (o) => o;
    if (!back) {
      foreign.set(file, `${file}: the page ran a source that is not this tree's (${entry.url})`);
      continue;
    }
    const functions = (entry.functions || []).map((fn) => ({
      ranges: (fn.ranges || []).map((r) => ({
        count: r.count, startOffset: back(r.startOffset), endOffset: back(r.endOffset),
      })),
    }));
    const state = paint(source, functions);
    const was = painted.get(file);
    painted.set(file, was ? merge(was, state) : state);
  }
  const files = new Map();
  for (const [file, state] of painted) {
    files.set(file, lines(readFileSync(join(root, file), 'utf8'), state));
  }
  return { files, foreign, unreadable: found.unreadable };
}

/** Line -> its exemption's reason, from the markers in the source; markers without a reason. */
export function exemptions(source) {
  // The marker is the line's trailing comment; one quoted in prose (between backticks) is not.
  const marker = /(?:^|[\s;{}(),])\/\/\s*untested(-begin|-end)?(?::\s*([^`]*?))?\s*$/;
  const text = source.split('\n');
  const exempt = new Map();
  const bad = [];
  let block = null;
  text.forEach((line, i) => {
    const m = marker.exec(line);
    const n = i + 1;
    if (m && m[1] === '-end') {
      if (block === null) bad.push(n);
      block = null;
    } else if (m && m[1] === '-begin') {
      if (!m[2]) bad.push(n);
      block = m[2] || '';
    } else if (block !== null) {
      exempt.set(n, block);
    } else if (m && !m[2]) {
      bad.push(n);
    } else if (m) {
      exempt.set(n, m[2]);
      // a marker alone on its line covers the next line
      if (line.trim().startsWith('//')) exempt.set(n + 1, m[2]);
    }
  });
  // a block left open would exempt the rest of the file
  if (block !== null) bad.push(text.length);
  return { exempt, bad };
}

/** Run git in a checkout; null when it fails. */
export function git(root, args) {
  try {
    const stdio = ['ignore', 'pipe', 'ignore'];
    return execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio });
  } catch {
    return null;
  }
}

/**
 * The commit a change is measured from: the one given, else MJ_COVERAGE_BASE (the Rust
 * differential's own variable, which CI sets to the pull request's base), else the merge base of
 * HEAD and origin/master. Null when git cannot name it: UNKNOWN, never a pass.
 */
export function base(root, given) {
  const want = given || process.env.MJ_COVERAGE_BASE || '';
  if (want) return git(root, ['rev-parse', '--verify', '--quiet', `${want}^{commit}`]) && want;
  const mb = (git(root, ['merge-base', 'HEAD', 'origin/master']) || '').trim();
  return mb || null;
}

// The directories a change to held JavaScript can be in.
const WHERE = ['share', 'scripts', 'test/fixtures'];

/** File -> the line numbers (1-based, in the working tree) a change added or modified. */
export function changedLines(root, from) {
  const out = new Map();
  const diff = git(root, ['diff', '-U0', '--no-color', '--no-ext-diff', from, '--', ...WHERE]);
  // a diff git could not make is no reading, never "nothing changed"
  if (diff === null) throw new Error(`git diff from ${from} failed`);
  let file = null;
  for (const line of diff.split('\n')) {
    const f = /^\+\+\+ (?:b\/(.+)|\/dev\/null)$/.exec(line);
    if (f) { file = f[1] || null; continue; }
    const h = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/.exec(line);
    if (h && file) {
      const set = out.get(file) || new Set();
      for (let i = 0; i < (h[2] === undefined ? 1 : Number(h[2])); i++) set.add(Number(h[1]) + i);
      out.set(file, set);
    }
  }
  const untracked = git(root, ['ls-files', '--others', '--exclude-standard', '--', ...WHERE]) || '';
  for (const file of untracked.split('\n').filter(Boolean)) {
    const n = readFileSync(join(root, file), 'utf8').split('\n').length;
    out.set(file, new Set(Array.from({ length: n }, (_, i) => i + 1)));
  }
  for (const file of [...out.keys()]) {
    if (!isBrowserFile(file) && !isNodeFile(file)) out.delete(file);
  }
  return out;
}

/**
 * Judge each file's lines against a reading. `want` is file -> the lines to hold (a change's, or
 * every line for a whole file); `reading` is what read() returned for the file's kind, or null.
 * A file the reading never loaded is wholly unrun: every executable line of it is uncovered.
 */
export function judge(root, want, readingOf) {
  const missing = [];
  const listed = [];
  const skipped = [];
  const blocked = [];
  let held = 0;
  for (const [file, set] of [...want].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
    if (!existsSync(join(root, file))) continue;
    const kind = isBrowserFile(file) ? 'browser' : 'node';
    const reading = readingOf(kind);
    if (!reading) {
      if (kind === 'node') skipped.push(`${file}: no node reading here (--node); not judged`);
      else blocked.push(`${file}: changed browser JavaScript and no browser reading (--browser)`);
      continue;
    }
    const source = readFileSync(join(root, file), 'utf8');
    const text = source.split('\n');
    const { exempt, bad } = exemptions(source);
    for (const n of bad) {
      missing.push(`${file}:${n}: an untested marker without a reason, or a block not closed`);
    }
    const seen = reading.files.get(file);
    // a file only another tree's reading speaks of is unread, not unrun: the reading is refused
    if (!seen && reading.foreign.has(file)) continue;
    const uncovered = new Set(seen ? seen.uncovered : []);
    if (!seen) text.forEach((t, i) => { if (executable(t)) uncovered.add(i + 1); });
    for (const n of [...set].sort((a, b) => a - b)) {
      if (!uncovered.has(n)) continue;
      held += 1;
      if (exempt.has(n)) listed.push(`${file}:${n}: untested: ${exempt.get(n)}`);
      else {
        const unloaded = seen ? '' : ' (no test loaded the file)';
        const what = text[n - 1].trim().slice(0, 80);
        missing.push(`${file}:${n}: never ran under the tests${unloaded}: ${what}`);
      }
    }
  }
  return { missing, listed, skipped, blocked, held };
}

/** LCOV of a reading, paths relative to the repository root: one DA line per executable line. */
export function lcov(files) {
  const out = [];
  for (const [file, { covered, uncovered }] of [...files].sort(([a], [b]) => (a < b ? -1 : 1))) {
    const all = [...covered.map((n) => [n, 1]), ...uncovered.map((n) => [n, 0])]
      .sort((a, b) => a[0] - b[0]);
    out.push('TN:', `SF:${file}`, ...all.map(([n, h]) => `DA:${n},${h}`), `LF:${all.length}`,
      `LH:${covered.length}`, 'end_of_record');
  }
  return out.length ? out.join('\n') + '\n' : '';
}

/** Parse LCOV into file -> Map(line -> hits). */
export function parseLcov(text) {
  const files = new Map();
  let file = null;
  for (const line of text.split('\n')) {
    if (line.startsWith('SF:')) {
      file = line.slice(3);
      if (!files.has(file)) files.set(file, new Map());
    }
    const da = /^DA:(\d+),(\d+)/.exec(line);
    if (da && file) {
      const lines = files.get(file);
      lines.set(Number(da[1]), (lines.get(Number(da[1])) || 0) + Number(da[2]));
    }
  }
  return files;
}

/**
 * One document per file and line from any number of LCOV inputs, each named by its language:
 * the browser's reading beside the Rust measurement scripts/rust-coverage --lcov writes (that
 * script stays the one authority on Rust; this only joins what each authority wrote).
 */
export function joined(inputs) {
  const files = {};
  const totals = {};
  for (const { language, text } of inputs) {
    for (const [file, lines] of parseLcov(text)) {
      const into = files[file] || (files[file] = { language, lines: {} });
      for (const [n, h] of lines) into.lines[n] = (into.lines[n] || 0) + h;
    }
  }
  for (const { language, lines } of Object.values(files)) {
    const t = totals[language] || (totals[language] = { lines: 0, covered: 0 });
    for (const h of Object.values(lines)) { t.lines += 1; if (h > 0) t.covered += 1; }
  }
  return { files, totals };
}
