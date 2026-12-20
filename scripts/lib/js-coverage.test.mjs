// The JavaScript coverage gate's own tests (I4888): node --test scripts/lib/js-coverage.test.mjs.
// test/cases/4874 runs them under NODE_V8_COVERAGE and then holds every line of
// scripts/lib/js-coverage.mjs and scripts/js-coverage to having run, with the gate itself.
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { test } from 'node:test';
import * as cov from './js-coverage.mjs';
import { main, parse } from '../js-coverage';

const CLI = new URL('../js-coverage', import.meta.url).pathname;

// A repository of one commit, with git's identity set and nothing global read.
function repo(files) {
  const dir = mkdtempSync(join(tmpdir(), 'js-coverage-'));
  const g = (...a) => execFileSync('git', a, { cwd: dir, encoding: 'utf8' });
  g('init', '-q');
  g('config', 'user.email', 't@example.com');
  g('config', 'user.name', 't');
  for (const [f, text] of Object.entries(files)) {
    mkdirSync(join(dir, f, '..'), { recursive: true });
    writeFileSync(join(dir, f), text);
  }
  g('add', '-A');
  g('commit', '-qm', 'base');
  return { dir, g, head: g('rev-parse', 'HEAD').trim() };
}

// A reading of one script as V8 writes it: the whole script ran once, each [start, end, count]
// a block inside it.
function reading(dir, name, url, source, blocks) {
  mkdirSync(dir, { recursive: true });
  const ranges = [{ startOffset: 0, endOffset: source.length, count: 1 },
    ...blocks.map(([startOffset, endOffset, count]) => ({ startOffset, endOffset, count }))];
  writeFileSync(join(dir, name), JSON.stringify({ result: [{ url, source, functions: [{ ranges }] }] }));
}

function io() {
  const out = { log: [], error: [] };
  return { out, io: { log: (l) => out.log.push(l), error: (l) => out.error.push(l) } };
}

test('the mounts are the crate\'s own declarations', () => {
  assert.deepEqual(cov.MOUNTS, [
    { prefix: '/ui/assets/', dir: 'share/ui/' },
    { prefix: '/cockpit/assets/', dir: 'share/cockpit/' },
  ]);
  const crate = mkdtempSync(join(tmpdir(), 'crate-'));
  mkdirSync(join(crate, 'ui'));
  writeFileSync(join(crate, 'ui/mod.rs'), '// nothing declared\n');
  assert.throws(() => cov.mounts(crate), /ui\/mod\.rs declares no ASSETS_PREFIX; no served script/);
});

test('a served URL maps to its file under share/, and nothing else does', () => {
  assert.equal(cov.fileOf('http://127.0.0.1:1/ui/assets/live.js?v=00ff'), 'share/ui/live.js');
  assert.equal(cov.fileOf('http://127.0.0.1:1/cockpit/assets/moves.js'), 'share/cockpit/moves.js');
  assert.equal(cov.fileOf('not a url'), null);
  assert.equal(cov.fileOf('http://127.0.0.1:1/ui/issues'), null);
  assert.equal(cov.fileOf('http://127.0.0.1:1/ui/assets/ui.css'), null);
  assert.equal(cov.fileOf('http://127.0.0.1:1/ui/assets/vendor/cytoscape.min.js'), null);
  assert.equal(cov.fileOf('http://127.0.0.1:1/ui/assets/%2e%2e/x.js'), null);
  assert.ok(cov.isBrowserFile('share/cockpit/plan.js'));
  assert.ok(!cov.isBrowserFile('share/cockpit/vendor/echarts.min.js'));
  assert.ok(!cov.isBrowserFile('share/ui/ui.css'));
  assert.ok(cov.isNodeFile('scripts/lib/browser.mjs'));
  assert.ok(cov.isNodeFile('scripts/js-coverage'));
  assert.ok(cov.isNodeFile('test/fixtures/ui-implement/walk.mjs'));
  assert.ok(!cov.isNodeFile('scripts/ui'));
});

test('a served module is read back to its file through its versioned imports', () => {
  const file = "import { a } from './a.js';\nexport const b = a;\n";
  const served = "import { a } from './a.js?v=0123abcd';\nexport const b = a;\n";
  assert.equal(cov.unserve(file, file)(7), 7);
  const back = cov.unserve(served, file);
  assert.equal(back(5), 5, 'before the cut');
  assert.equal(back(served.indexOf('export')), file.indexOf('export'), 'after the cut');
  assert.equal(back(served.indexOf('?v=') + 3), file.indexOf("'", 20), 'inside the cut');
  assert.equal(cov.unserve(served.replace('b = a', 'b = 1'), file), null, 'another text');
});

test('a painting says which lines ran, which never did, and which hold nothing', () => {
  const source = 'const a = 1;\n// a comment\nfunction f() {\n  return 2;\n}\n\n#!x\nf();\n';
  const fnAt = source.indexOf('function');
  const state = cov.paint(source, [{ ranges: [{ startOffset: 0, endOffset: source.length, count: 1 }] },
    { ranges: [{ startOffset: fnAt, endOffset: source.indexOf('}') + 1, count: 0 }] }, {}]);
  assert.deepEqual(cov.lines(source, state), { covered: [1, 8], uncovered: [3, 4] });
  const other = cov.paint(source, [{ ranges: [{ startOffset: 0, endOffset: 9999, count: 1 }] }]);
  assert.deepEqual(cov.lines(source, cov.merge(state, other)).uncovered, []);
  assert.deepEqual(cov.lines('x();\n', cov.paint('x();\n', [])), { covered: [], uncovered: [] },
    'outside every range is neither');
  assert.ok(!cov.executable('  });'));
  assert.ok(cov.executable('  go();'));
});

test('exemptions carry their reasons, and a marker without one is a finding', () => {
  const src = [
    'a(); // untested: a reason',
    '// untested: the next line',
    'b();',
    '// untested-begin: a block',
    'c();',
    '// untested-end',
    'd(); // untested:',
    '// untested-end',
    '// untested-begin:',
    '// untested-end',
    'e(); // `// untested: quoted` is prose',
    '// untested-begin: never closed',
    'f();',
  ].join('\n');
  const { exempt, bad } = cov.exemptions(src);
  assert.equal(exempt.get(1), 'a reason');
  assert.equal(exempt.get(3), 'the next line');
  assert.equal(exempt.get(5), 'a block');
  assert.ok(!exempt.has(11));
  assert.equal(exempt.get(13), 'never closed');
  assert.deepEqual(bad, [7, 8, 9, 13]);
});

test('the base is the one given, the environment\'s, or the merge base, and else unknown', () => {
  const r = repo({ 'share/ui/a.js': 'a();\n' });
  assert.equal(cov.base(r.dir, r.head), r.head);
  assert.equal(cov.base(r.dir, 'no-such-ref'), null);
  assert.equal(cov.base(r.dir), null, 'no origin/master, no base');
  r.g('update-ref', 'refs/remotes/origin/master', r.head);
  assert.equal(cov.base(r.dir), r.head);
  process.env.MJ_COVERAGE_BASE = 'HEAD';
  try { assert.equal(cov.base(r.dir), 'HEAD'); } finally { delete process.env.MJ_COVERAGE_BASE; }
  assert.equal(cov.git(join(r.dir, 'missing'), ['status']), null);
});

test('the changed lines are the working tree\'s against the base, untracked files whole', () => {
  const r = repo({ 'share/ui/a.js': 'a();\nb();\nc();\n', 'share/ui/gone.js': 'x();\n', 'docs/x.md': 'x\n' });
  writeFileSync(join(r.dir, 'share/ui/a.js'), 'a();\nB();\nc();\nd();\ne();\n');
  rmSync(join(r.dir, 'share/ui/gone.js'));
  writeFileSync(join(r.dir, 'docs/x.md'), 'y\n');
  mkdirSync(join(r.dir, 'scripts'));
  writeFileSync(join(r.dir, 'scripts/new.mjs'), 'one();\ntwo();');
  writeFileSync(join(r.dir, 'share/ui/style.css'), 'a{}\n');
  const changed = cov.changedLines(r.dir, r.head);
  assert.deepEqual([...changed.keys()].sort(), ['scripts/new.mjs', 'share/ui/a.js']);
  assert.deepEqual([...changed.get('share/ui/a.js')], [2, 4, 5]);
  assert.deepEqual([...changed.get('scripts/new.mjs')], [1, 2]);
  assert.throws(() => cov.changedLines(r.dir, 'no-such-ref'), /git diff from no-such-ref failed/);
});

test('a reading is painted onto this tree\'s files, and another tree\'s is refused', () => {
  const src = 'a();\nfunction f() {\n  g();\n}\n';
  const r = repo({ 'share/ui/a.js': src, 'share/ui/b.js': 'b();\n', 'share/ui/c.js': 'c();\n', 'scripts/n.mjs': 'n();\n' });
  const dir = join(r.dir, 'cov');
  const f = src.indexOf('function');
  reading(dir, '1.json', 'http://h/ui/assets/a.js?v=1', src, [[f, src.length - 1, 0]]);
  reading(dir, '2.json', 'http://h/ui/assets/b.js', 'b(); // not this tree\'s\n', []);
  reading(dir, '3.json', 'http://h/ui/assets/missing.js', 'm();\n', []);
  reading(dir, '4.json', 'http://h/elsewhere.js', 'e();\n', []);
  writeFileSync(join(dir, '5.json'), '{ not json');
  writeFileSync(join(dir, '6.json'), JSON.stringify({ result: [{ url: 'http://h/ui/assets/a.js', source: src }] }));
  writeFileSync(join(dir, '7.json'), JSON.stringify({}));
  writeFileSync(join(dir, '8.json'), JSON.stringify({ result: [{ source: src, functions: [{}] }] }));
  // the browser gave no source for this one: no line counted, and no claim of another text
  writeFileSync(join(dir, '9.json'), JSON.stringify({ result: [{ url: 'http://h/ui/assets/c.js', functions: [] }] }));
  writeFileSync(join(dir, 'notes.txt'), 'not a reading');
  const got = cov.read(dir, r.dir, 'browser');
  assert.deepEqual(got.files.get('share/ui/a.js'), { covered: [1], uncovered: [2, 3] });
  assert.deepEqual([...got.foreign.keys()], ['share/ui/b.js']);
  assert.equal(got.files.has('share/ui/c.js'), false, 'a reading without a source paints nothing');
  assert.match(got.unreadable[0], /^5\.json: /);
  assert.equal(cov.read(join(r.dir, 'none'), r.dir, 'browser'), null);
  assert.equal(cov.read(join(r.dir, 'share/ui/a.js'), r.dir, 'browser'), null, 'a file is no directory');

  const node = join(r.dir, 'node');
  const nodeSrc = readFileSync(join(r.dir, 'scripts/n.mjs'), 'utf8');
  for (const [name, url] of [['1.json', pathToFileURL(join(r.dir, 'scripts/n.mjs')).href],
    ['2.json', pathToFileURL(join(r.dir, 'share/ui/b.js')).href], ['3.json', 'node:fs']]) {
    reading(node, name, url, nodeSrc, []);
  }
  const n = cov.read(node, r.dir, 'node');
  assert.deepEqual([...n.files.keys()], ['scripts/n.mjs']);
  assert.deepEqual(n.files.get('scripts/n.mjs'), { covered: [1], uncovered: [] });
});

test('the judgement holds each wanted line against its kind\'s reading', () => {
  const r = repo({
    'share/ui/a.js': 'a();\nnever();\nskipped(); // untested: a reason\n',
    'share/ui/unloaded.js': '// a comment\nu();\n',
    'share/ui/bad.js': 'x(); // untested:\n',
    'share/ui/foreign.js': 'f();\n',
    'scripts/n.mjs': 'n();\n',
  });
  const browser = {
    files: new Map([['share/ui/a.js', { covered: [1], uncovered: [2, 3] }], ['share/ui/bad.js', { covered: [1], uncovered: [] }]]),
    foreign: new Map([['share/ui/foreign.js', 'foreign']]),
  };
  const want = new Map([
    ['share/ui/a.js', new Set([1, 2, 3])], ['share/ui/unloaded.js', new Set([1, 2])],
    ['share/ui/bad.js', new Set([1])], ['share/ui/foreign.js', new Set([1])],
    ['share/ui/deleted.js', new Set([1])], ['scripts/n.mjs', new Set([1])],
  ]);
  const v = cov.judge(r.dir, want, (kind) => (kind === 'browser' ? browser : null));
  assert.deepEqual(v.missing, [
    'share/ui/a.js:2: never ran under the tests: never();',
    'share/ui/bad.js:1: an untested marker without a reason, or a block not closed',
    'share/ui/unloaded.js:2: never ran under the tests (no test loaded the file): u();',
  ]);
  assert.deepEqual(v.listed, ['share/ui/a.js:3: untested: a reason']);
  assert.deepEqual(v.skipped, ['scripts/n.mjs: no node reading here (--node); not judged']);
  assert.equal(v.held, 3);
  const none = cov.judge(r.dir, new Map([['share/ui/a.js', new Set([1])]]), () => null);
  assert.deepEqual(none.blocked, ['share/ui/a.js: changed browser JavaScript and no browser reading (--browser)']);
});

test('a reading is written as LCOV and joined with the Rust measurement per file and line', () => {
  const files = new Map([['share/ui/b.js', { covered: [1], uncovered: [] }],
    ['share/ui/a.js', { covered: [3, 1], uncovered: [2] }]]);
  const text = cov.lcov(files);
  assert.equal(text, 'TN:\nSF:share/ui/a.js\nDA:1,1\nDA:2,0\nDA:3,1\nLF:3\nLH:2\nend_of_record\n'
    + 'TN:\nSF:share/ui/b.js\nDA:1,1\nLF:1\nLH:1\nend_of_record\n');
  assert.equal(cov.lcov(new Map()), '');
  const rust = 'SF:src/x.rs\nDA:1,4\nDA:2,0\nDA:x\nend_of_record\nDA:9,9\n';
  const doc = cov.joined([{ language: 'javascript', text }, { language: 'javascript', text },
    { language: 'rust', text: rust }]);
  assert.deepEqual(doc.files['share/ui/a.js'], { language: 'javascript', lines: { 1: 2, 2: 0, 3: 2 } });
  assert.deepEqual(doc.files['src/x.rs'], { language: 'rust', lines: { 1: 4, 2: 0, 9: 9 } });
  assert.deepEqual(doc.totals, { javascript: { lines: 4, covered: 3 }, rust: { lines: 3, covered: 2 } });
});

test('the command line: usage, the gate\'s four answers, lines and the report', () => {
  assert.deepEqual(parse(['gate', '--rust-lcov', 'x', 'f']), { sub: 'gate', opts: { files: ['f'], rustLcov: 'x' } });
  for (const [argv, code, said] of [
    [['help'], 0, /js-coverage gate/], [[], 2, /a subcommand is needed/],
    [['nope'], 2, /unknown subcommand 'nope'/], [['gate', '--base'], 2, /--base needs a value/],
    [['gate', '--what'], 2, /unknown option --what/],
  ]) {
    const { out, io: o } = io();
    assert.equal(main(argv, o), code);
    assert.match([...out.log, ...out.error].join('\n'), said);
  }

  const src = 'a();\nfunction f() {\n  g();\n}\n';
  const r = repo({ 'share/ui/a.js': src });
  const planted = `${src}planted();\n`;
  writeFileSync(join(r.dir, 'share/ui/a.js'), planted);
  const run = (...argv) => { const { out, io: o } = io(); const code = main([...argv, '--root', r.dir], o); return { code, out }; };
  const f = planted.indexOf('function');

  // a changed browser line and no reading: BLOCKED, never a pass
  assert.equal(run('gate', '--base', r.head).code, 12);
  assert.equal(run('gate', '--base', r.head, '--browser', join(r.dir, 'none')).code, 12);
  // the base cannot be named: UNKNOWN
  assert.equal(run('gate', '--base', 'nope').code, 13);
  assert.match(run('gate').out.error.join('\n'), /no MJ_COVERAGE_BASE and no merge base/);
  // the planted line never ran: refused by file and line
  reading(join(r.dir, 'c1'), 'r.json', 'http://h/ui/assets/a.js', planted, [[f, src.length - 1, 0], [src.length, planted.length, 0]]);
  const refused = run('gate', '--base', r.head, '--browser', join(r.dir, 'c1'));
  assert.equal(refused.code, 10);
  assert.deepEqual(refused.out.error, ['FAIL    share/ui/a.js:5: never ran under the tests: planted();']);
  // it ran: the gate passes
  reading(join(r.dir, 'c2'), 'r.json', 'http://h/ui/assets/a.js', planted, [[f, src.length - 1, 0]]);
  const passed = run('gate', '--base', r.head, '--browser', join(r.dir, 'c2'));
  assert.equal(passed.code, 0);
  assert.match(passed.out.log.at(-1), /^PASS/);
  // a reading another tree wrote is refused as BLOCKED, and an unreadable one is named
  reading(join(r.dir, 'c3'), 'r.json', 'http://h/ui/assets/a.js', src, []);
  writeFileSync(join(r.dir, 'c3', 'bad.json'), '{');
  const foreign = run('gate', '--base', r.head, '--browser', join(r.dir, 'c3'));
  assert.equal(foreign.code, 12);
  assert.match(foreign.out.error.join('\n'), /not this tree's[\s\S]*an unreadable reading: bad\.json/);
  // node files with no node reading are named and not judged
  mkdirSync(join(r.dir, 'scripts'));
  writeFileSync(join(r.dir, 'scripts/x.mjs'), 'x();\n');
  const skipped = run('gate', '--base', r.head, '--browser', join(r.dir, 'c2'));
  assert.equal(skipped.code, 0);
  assert.match(skipped.out.log[0], /^skipped scripts\/x\.mjs/);
  assert.equal(run('gate', '--base', r.head, '--browser', join(r.dir, 'c2'), '--node', join(r.dir, 'none')).code, 12);

  // lines: every executable line of a file
  assert.equal(run('lines', 'share/ui/a.js').code, 2);
  assert.equal(run('lines', '--browser', join(r.dir, 'c2')).code, 2);
  assert.equal(run('lines', '--browser', join(r.dir, 'c2'), 'share/ui/a.js').code, 10);
  assert.equal(run('lines', '--browser', join(r.dir, 'c2'), 'share/ui/missing.js').code, 12);
  reading(join(r.dir, 'c4'), 'r.json', 'http://h/ui/assets/a.js', planted, []);
  assert.equal(run('lines', '--browser', join(r.dir, 'c4'), 'share/ui/a.js').code, 0);

  // report: LCOV of the reading, and one document joined with the Rust LCOV
  writeFileSync(join(r.dir, 'rust.lcov'), 'SF:src/x.rs\nDA:1,1\nend_of_record\n');
  const report = run('report', '--browser', join(r.dir, 'c4'), '--node', join(r.dir, 'c4'),
    '--rust-lcov', join(r.dir, 'rust.lcov'), '--lcov', join(r.dir, 'b.lcov'), '--out', join(r.dir, 'lines.json'));
  assert.equal(report.code, 0);
  assert.deepEqual(report.out.log, ['js-coverage report: javascript 4/4 line(s) ran across 1 file(s)',
    'js-coverage report: rust 1/1 line(s) ran across 1 file(s)']);
  assert.match(readFileSync(join(r.dir, 'b.lcov'), 'utf8'), /^TN:\nSF:share\/ui\/a\.js\n/);
  assert.equal(JSON.parse(readFileSync(join(r.dir, 'lines.json'), 'utf8')).files['src/x.rs'].lines[1], 1);
  assert.equal(run('report', '--browser', join(r.dir, 'c4')).code, 0, 'nothing written, totals said');
  assert.equal(run('report', '--rust-lcov', join(r.dir, 'missing.lcov')).code, 12);
});

test('the executable answers as main() does', () => {
  const r = spawnSync(process.execPath, [CLI, 'nope'], { encoding: 'utf8' });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /unknown subcommand 'nope'/);
});
