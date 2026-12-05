// Unit tests of the terminal replay (I5046): the ANSI reader and figure of site/terminal.mjs and
// the pure parts and the command of scripts/terminal-frames.mjs, the latter over a stand-in
// executable (stand-in.mjs beside this file) that prints what it was asked.
// Run: node --test scripts/lib/terminal/*.test.mjs
// The page itself is driven in a browser by scripts/lib/terminal/page.e2e.mjs.
import assert from 'node:assert/strict';
import { chmodSync, cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

import {
  ANSI16, applySgr, columns, frameSvg, framesOf, hexOf, paint, parseAnsi, runNode, searchFor,
  start, stateFrom, viewForKey, xterm256,
} from '../../../site/terminal.mjs';
import {
  DEPTHS, FIGURE, FRAMES, INPUT, ROLES, ROOT, SIZES, STEPS, darkRoles, dedupeDepths, digest, executable, help,
  inputDigest, main, stepOf, table, viewsFromHelp,
} from '../../terminal-frames.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const E = String.fromCharCode(27) + '[';
// Colours are written as triples: this file is held by design-check like any other, and a
// colour here is a value under test, never one the design chose.
const C = (r, g, b) => hexOf(r, g, b);
const RED = C(255, 0, 0);
const TINY = C(1, 2, 3);
const NINE = C(9, 9, 9);
const ONE = C(17, 17, 17);
const TWO = C(34, 34, 34);
const THEME = { ground: 'G', ink: 'I' };

test('the 256-colour palette is the xterm one: system colours, the cube and the greys', () => {
  assert.equal(xterm256(1), ANSI16[1]);
  assert.equal(xterm256(16), C(0, 0, 0));
  assert.equal(xterm256(196), RED);
  assert.equal(xterm256(21), C(0, 0, 255));
  assert.equal(xterm256(232), C(8, 8, 8));
  assert.equal(xterm256(255), C(238, 238, 238));
  assert.equal(hexOf(1, 2, 255).slice(1), '0102ff');
  assert.equal(ANSI16[12], C(92, 92, 255));
});

test('SGR codes set and clear every attribute a frame uses', () => {
  let s = applySgr({}, [1, 2, 3, 4, 7, 31, 42]);
  assert.deepEqual([s.bold, s.dim, s.italic, s.underline, s.inverse, s.fg, s.bg],
    [true, true, true, true, true, ANSI16[1], ANSI16[2]]);
  s = applySgr(s, [22, 23, 24, 27, 39, 49]);
  assert.deepEqual([s.bold, s.dim, s.italic, s.underline, s.inverse, s.fg, s.bg],
    [false, false, false, false, false, null, null]);
  s = applySgr(s, [91, 103]);
  assert.deepEqual([s.fg, s.bg], [ANSI16[9], ANSI16[11]]);
  s = applySgr(s, [38, 5, 196, 48, 2, 1, 2, 3]);
  assert.deepEqual([s.fg, s.bg], [RED, C(1, 2, 3)]);
  s = applySgr(s, []);
  assert.equal(s.fg, null, 'an empty list is a reset');
  s = applySgr({ fg: 'x' }, [38, 9, 58]);
  assert.equal(s.fg, 'x', 'an unknown colour form changes nothing');
  assert.equal(applySgr({}, [38, 5]).fg, undefined, 'a truncated 256 form is ignored');
});

test('a line becomes runs of one style, merging neighbours and ignoring other sequences', () => {
  const runs = parseAnsi(`${E}38;2;1;2;3mab${E}0m${E}1m${E}0mcd${E}2Kef${E}38;5;196m`);
  assert.deepEqual(runs.map((r) => r.text), ['ab', 'cdef']);
  assert.equal(runs[0].style.fg, TINY);
  assert.equal(runs[1].style.fg, null);
  assert.deepEqual(parseAnsi(''), []);
  assert.deepEqual(parseAnsi(`${E}1;38:2:9:9:9mx`)[0].style.fg, NINE, 'colons separate too');
  assert.equal(parseAnsi(`${E};1mx`)[0].style.bold, true, 'an empty parameter is a zero');
  assert.equal(parseAnsi(`${E}1m${E}mx`)[0].style.bold, false, 'no parameter at all is a reset');
});

test('paint follows inverse and the terminal defaults', () => {
  assert.deepEqual(paint({ fg: null, bg: null }), { fg: null, bg: null }, 'the terminal default is left to the surface');
  assert.deepEqual(paint({ fg: null, bg: null, inverse: true }, THEME), { fg: 'G', bg: 'I' });
  assert.deepEqual(paint({ fg: null, bg: null, inverse: true }), { fg: null, bg: null });
  assert.deepEqual(paint({ fg: ONE, bg: TWO, inverse: true }, THEME), { fg: TWO, bg: ONE });
  assert.equal(columns('╭─★█⣿'), 5);
});

test('a run becomes a span painted with every attribute it carries', () => {
  const doc = { createElement: (tag) => ({ tag, style: {} }) };
  const all = runNode(doc, { text: 'x', style: { fg: ONE, bg: TWO, bold: true, dim: true, italic: true, underline: true } }, THEME);
  assert.deepEqual([all.tag, all.textContent, all.style], ['span', 'x', { color: ONE, backgroundColor: TWO,
    fontWeight: '700', opacity: '0.6', fontStyle: 'italic', textDecoration: 'underline' }]);
  assert.deepEqual(runNode(doc, { text: 'y', style: { fg: null, bg: null } }, THEME).style, {}, 'the terminal ink sets nothing');
});

test('the figure places every run at its own column, escapes its text and wears the roles', () => {
  const svg = frameSvg([`${E}1;2;3;4;38;2;9;9;9;41mA<${E}0m b&`, '   ', `${E}7mz`], { title: 'T & U', ground: 'G', ink: 'I' });
  assert.ok(svg.startsWith('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 66 75"'));
  assert.ok(svg.includes('<title id="t">T &amp; U</title>'));
  assert.ok(svg.includes('<rect width="66" height="75" rx="10" fill="G"/>'), 'the ground is the role');
  assert.ok(svg.includes('font-size="14" fill="I">'), 'the ink is the role');
  assert.ok(svg.includes(`<rect x="12.0" y="12" width="16.8" height="17" fill="${ANSI16[1]}"/>`));
  assert.ok(svg.includes(`<text x="12.0" y="25.3" fill="${NINE}" font-weight="700" opacity="0.6" font-style="italic" text-decoration="underline">A&lt;</text>`));
  assert.ok(svg.includes('<text x="28.8" y="25.3">\u00a0b&amp;</text>'));
  assert.ok(svg.includes('<rect x="12.0" y="46" width="8.4" height="17" fill="I"/>'), 'an inverse default is ink on ground');
  assert.ok(svg.includes('<text x="12.0" y="59.3" fill="G">z</text>'));
  assert.doesNotMatch(svg, /y="42.3"/, 'a blank run draws no text');
  assert.match(frameSvg([], { ground: 'G', ink: 'I' }), /A terminal frame/);
});

test('the figure reads the dark roles of the design projection', () => {
  const css = ':root { --mj-bg: light; --mj-fg: dark; }\n  .dark {\n    --mj-bg: deep;\n    --mj-fg: white;\n  }';
  assert.deepEqual(darkRoles(css), { ground: 'deep', ink: 'white' });
  assert.throws(() => darkRoles(':root { --mj-bg: x; }'), /declares no dark/);
  assert.throws(() => darkRoles('.dark { --mj-bg: x; }'), /declares no dark/);
  assert.deepEqual(darkRoles(readFileSync(join(ROOT, ROLES), 'utf8')).ink.length > 0, true, 'the real projection has them');
});

const DATA = {
  steps: [{ label: 'a' }, { label: 'b' }, { label: 'c' }],
  views: [{ id: 'overview', key: '' }, { id: '1', key: '1' }],
  sizes: [{ id: '80x24' }, { id: '120x36' }],
  depths: [{ id: 'truecolor' }, { id: '16', same_as: 'truecolor' }],
  defaults: { view: 'overview', size: '120x36', depth: 'truecolor' },
  frames: { 'overview/80x24/truecolor': [[0]] },
};

test('the address decides the state, and falls back on anything the data does not hold', () => {
  assert.deepEqual(stateFrom('?view=1&size=80x24&depth=16&step=1&full=1', DATA),
    { view: '1', size: '80x24', depth: '16', step: 1, full: true });
  assert.deepEqual(stateFrom('?view=9&size=1x1&depth=x&step=7', DATA),
    { view: 'overview', size: '120x36', depth: 'truecolor', step: 2, full: false });
  assert.equal(stateFrom('?step=-1', DATA).step, 2);
});

test('the address keeps every parameter it does not own', () => {
  const s = { view: '1', size: '80x24', depth: 'mono', step: 0, full: true };
  assert.equal(searchFor('?tour=3&view=x', s), '?tour=3&view=1&size=80x24&depth=mono&step=0&full=1');
  assert.equal(searchFor('?full=1', { ...s, full: false }), '?view=1&size=80x24&depth=mono&step=0');
});

test('frames follow a depth the renderer draws as another, and keys open views', () => {
  assert.deepEqual(framesOf(DATA, { view: 'overview', size: '80x24', depth: '16' }), [[0]]);
  assert.equal(framesOf(DATA, { view: '1', size: '80x24', depth: 'truecolor' }), null);
  assert.equal(viewForKey(DATA, '1').id, '1');
  assert.equal(viewForKey(DATA, ''), null);
  assert.equal(viewForKey(DATA, 'q'), null);
});

test('start does nothing where there is no replay to mount', async () => {
  assert.equal(await start(undefined), null);
  assert.equal(await start({ querySelector: () => null }), null);
});

const HELP = readFileSync(join(HERE, 'help.fixture'), 'utf8');

test('the views are the panels the command zooms to, read from its help', () => {
  const v = viewsFromHelp(HELP);
  assert.deepEqual(v.map((x) => [x.id, x.label]), [['overview', 'Overview'], ['1', 'Machines'], ['5', 'Sessions'], ['k', 'Coordination']]);
  assert.equal(v[1].description, 'runtimes, versions');
  assert.equal(v[2].description, 'Sessions by machine and by client');
  assert.equal(viewsFromHelp('no zoom here').length, 1);
});

test('the timeline moves the machines and brings the unreachable one back', () => {
  const base = { at: 1000, local: { load: 10, mem_used_pct: 50, disk_free_g: 40 },
    probes: { bravo: { stats: { load: 4, mem_used_pct: 30, disk_free_g: 5 } },
      delta: { stats: null, err: 'host key unknown' }, echo: { stats: null, err: 'timeout' } } };
  const first = stepOf(base, 0);
  const late = stepOf(base, STEPS - 1);
  assert.equal(late.at, 1000 + 60 * (STEPS - 1));
  assert.equal(first.probes.delta.stats, null);
  assert.ok(late.probes.delta.stats, 'delta answers from the middle on');
  assert.equal(late.probes.echo.stats, null, 'a timeout stays a timeout');
  assert.notEqual(first.local.load, late.local.load);
  assert.equal(base.at, 1000, 'the base is not changed');
  assert.deepEqual(stepOf({ at: 1 }, 3), { at: 181 });
  const gh = { at: 0, runs: [{ name: 'ci', conclusion: 'failure', databaseId: 0 }], git: { sha: 'a', since_tag: 2 },
    prs: [{ number: 10 }, { number: 11 }] };
  const s5 = stepOf(gh, 5);
  assert.deepEqual(s5.runs.map((r) => [r.databaseId, r.conclusion]), [[903, 'failure'], [901, 'success'], [0, 'failure']]);
  assert.deepEqual([s5.git.sha, s5.git.since_tag], ['f00dfeed123', 3], 'master moved from the third minute');
  assert.deepEqual(s5.prs.map((p) => p.number), [10, 15], 'one merged, one opened');
  assert.deepEqual(stepOf(gh, 2).prs.map((p) => p.number), [10, 11]);
  assert.equal(stepOf({ at: 0, git: { sha: 'a' } }, 3).git.since_tag, 1);
});

test('the line table stores a line once', () => {
  const t = table();
  assert.deepEqual(t.add(['a', 'b', 'a']), [0, 1, 0]);
  assert.deepEqual(t.add(['b', 'c']), [1, 2]);
  assert.deepEqual(t.lines, ['a', 'b', 'c']);
});

test('a depth drawn exactly as another is recorded as that one', () => {
  const frames = { 'v/s/a': [[1]], 'v/s/b': [[1]], 'v/s/c': [[2]] };
  const d = dedupeDepths([{ id: 'a', label: 'A' }, { id: 'b', label: 'B' }, { id: 'c', label: 'C' }], frames);
  assert.deepEqual(d, [{ id: 'a', label: 'A', same_as: null }, { id: 'b', label: 'B', same_as: 'a' }, { id: 'c', label: 'C', same_as: null }]);
  assert.deepEqual(Object.keys(frames), ['v/s/a', 'v/s/c']);
  assert.equal(digest('a', 'b'), digest('a', 'b'));
  assert.notEqual(digest('a', 'b'), digest('ab'));
});

test('the executable is --bin, then MAJORDOMUS_BIN, then the launcher', () => {
  assert.match(executable(['--bin', 'x']), /\/x$/);
  assert.equal(executable([], { MAJORDOMUS_BIN: '/m' }), '/m');
  assert.equal(executable([], {}), join(ROOT, 'bin', 'majordomus'));
  assert.equal(help('/no/such/executable'), null);
});

function sandbox() {
  const dir = mkdtempSync(join(tmpdir(), 'terminal-frames-test.'));
  mkdirSync(join(dir, 'test/fixtures/terminal'), { recursive: true });
  mkdirSync(join(dir, 'scripts'), { recursive: true });
  cpSync(join(ROOT, 'scripts/terminal-frames.mjs'), join(dir, 'scripts/terminal-frames.mjs'));
  mkdirSync(join(dir, 'share/design'), { recursive: true });
  writeFileSync(join(dir, ROLES), '.dark { --mj-bg: ground; --mj-fg: ink; }\n');
  writeFileSync(join(dir, INPUT), JSON.stringify({ at: 1796400000, local: { load: 1, mem_used_pct: 10, disk_free_g: 9 } }, null, 2));
  const bin = join(dir, 'majordomus');
  writeFileSync(bin, `#!${process.execPath}\n${readFileSync(join(HERE, 'stand-in.mjs'), 'utf8')}`);
  cpSync(join(HERE, 'help.fixture'), join(dir, 'help.fixture'));
  chmodSync(bin, 0o755);
  const lines = [];
  const log = { out: (l) => lines.push(l), err: (l) => lines.push(l) };
  return { dir, bin, lines, log };
}

test('the command records every view, size, depth and step, and --check then finds it current', async () => {
  const { dir, bin, lines, log } = sandbox();
  try {
    assert.equal(await main(['--check', '--bin', bin], { root: dir, ...log }), 10, 'nothing written yet is stale');
    assert.equal(await main(['--bin', bin], { root: dir, ...log }), 0);
    const doc = JSON.parse(readFileSync(join(dir, FRAMES), 'utf8'));
    assert.equal(doc.schema, 'terminal-frames/v1');
    assert.equal(doc.renderer.version, 'majordomus 0.0.0-test');
    assert.equal(doc.inputs.digest, inputDigest(dir));
    assert.deepEqual(doc.views.map((v) => v.id), ['overview', '1', '5', 'k']);
    assert.deepEqual(doc.depths.map((d) => [d.id, d.same_as]), [['truecolor', null], ['256', null], ['16', '256'], ['mono', null]]);
    assert.equal(Object.keys(doc.frames).length, 4 * SIZES.length * (DEPTHS.length - 1));
    const at = (k, s) => doc.frames[k][s].map((i) => doc.lines[i]);
    assert.equal(at('k/80x24/truecolor', 2)[0], `${E}38;2;10;20;30mmesh top --width 80 --height 24 --zoom k --colour at=1796400120 seen=2${E}0m`);
    assert.equal(at('overview/60x20/mono', 0)[0], `mesh top --width 60 --height 20 at=1796400000 seen=0${E}0m`);
    assert.equal(doc.steps.length, STEPS);
    assert.equal(doc.steps[1].label, '+1 min');
    assert.match(readFileSync(join(dir, FIGURE), 'utf8'), /150 by 40, majordomus 0.0.0-test/);
    lines.length = 0;
    assert.equal(await main(['--check', '--bin', bin], { root: dir, ...log }), 0, lines.join('\n'));
    assert.ok(lines.every((l) => / is current$/.test(l)));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('without mesh top the frames are held to their inputs, and a changed input is refused', async () => {
  const { dir, bin, lines, log } = sandbox();
  try {
    const none = join(dir, 'none');
    writeFileSync(none, '#!/bin/sh\nexit 2\n');
    chmodSync(none, 0o755);
    assert.equal(await main(['--check', '--bin', none], { root: dir, ...log }), 12, 'nothing to hold');
    assert.equal(await main(['--bin', bin], { root: dir, ...log }), 0);
    lines.length = 0;
    assert.equal(await main(['--check', '--bin', none], { root: dir, ...log }), 0, lines.join('\n'));
    assert.match(lines[0], /offers no `mesh top`; the frames were not drawn again/);
    const roles = readFileSync(join(dir, ROLES), 'utf8');
    writeFileSync(join(dir, ROLES), ':root {}');
    lines.length = 0;
    assert.equal(await main(['--check', '--bin', none], { root: dir, ...log }), 12, 'no roles, no figure');
    assert.match(lines.join('\n'), /declares no dark/);
    writeFileSync(join(dir, ROLES), roles);
    writeFileSync(join(dir, FIGURE), 'old');
    assert.equal(await main(['--check', '--bin', none], { root: dir, ...log }), 10, 'a stale figure is found without the executable');
    writeFileSync(join(dir, INPUT), '{"at": 2}');
    lines.length = 0;
    assert.equal(await main(['--check', '--bin', none], { root: dir, ...log }), 10);
    assert.match(lines.join('\n'), /was recorded from other inputs/);
    const broken = join(dir, 'broken');
    writeFileSync(broken, `#!/bin/sh\ncase "$*" in "mesh top --help") cat "${join(dir, 'help.fixture')}";; *) exit 3;; esac\n`);
    chmodSync(broken, 0o755);
    lines.length = 0;
    assert.equal(await main(['--bin', broken], { root: dir, ...log }), 12);
    assert.match(lines.join('\n'), /could not draw a frame/);
    writeFileSync(join(dir, INPUT), 'not json');
    assert.equal(await main(['--check', '--bin', bin], { root: dir, ...log }), 12);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
