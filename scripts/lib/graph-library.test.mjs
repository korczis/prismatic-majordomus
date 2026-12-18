// The graph-library gate's own tests (scripts/lib/graph-library.mjs, I5325): each thing it
// refuses is planted in a tree of its own, and the tree without it passes.
//
//   node --test scripts/lib/graph-library.test.mjs
import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { DECLARATION, judge, main } from './graph-library.mjs';

const REPO = fileURLToPath(new URL('../..', import.meta.url));
const REAL = JSON.parse(readFileSync(join(REPO, DECLARATION), 'utf8'));
const made = [];
after(() => made.forEach((dir) => rmSync(dir, { recursive: true, force: true })));

// a tree that passes: the component draws, one old file is excepted, one flowchart is published
function tree(changes = {}, exceptions = [{ file: 'site/old.js', engine: 'cytoscape', count: 1, why: 'old', ends: 'I0001' }]) {
  const root = mkdtempSync(join(tmpdir(), 'mj-graph-library.'));
  made.push(root);
  const all = {
    [DECLARATION]: JSON.stringify({ ...REAL, exceptions }),
    'package.json': '{"devDependencies":{"cytoscape":"3","elkjs":"0.12.2","echarts":"6"}}',
    'share/ui/graph/viewer.js': 'var cy = cytoscape({ container: c }); new ELK();',
    'share/ui/vendor/cytoscape.min.js': 'cytoscape({})',
    'site/static/js/copy.js': 'cytoscape({})',
    'site/old.js': 'var cy = cytoscape({});',
    'site/charts.js': "option = { type: 'sankey' };",
    'docs/A.md': '# A\n\n```mermaid\nflowchart LR\n A --> B\n```\n\n```mermaid\nsequenceDiagram\n A->>B: hi\n```\n',
    ...changes,
  };
  for (const [file, text] of Object.entries(all)) {
    if (text == null) continue;
    mkdirSync(dirname(join(root, file)), { recursive: true });
    writeFileSync(join(root, file), text);
  }
  return root;
}
const findings = (changes, exceptions) => judge(tree(changes, exceptions)).findings;
const one = (list, shape) => { assert.equal(list.length, 1, list.join('\n')); assert.match(list[0], shape); };

test('the component, a vendored copy, a built copy, a chart and a counted exception pass', () => {
  const verdict = judge(tree());
  assert.deepEqual(verdict.findings, []);
  assert.equal(verdict.summary, '1 published flowchart(s) read whole, 1 exception(s) left outside the graph component');
  assert.deepEqual(findings({ 'package.json': null }), []);
  assert.deepEqual(findings({ 'package.json': '{}' }), []);
});

test('each engine is refused outside the component, with its file and line', () => {
  for (const [id, code] of Object.entries({
    cytoscape: 'x\nwindow.cytoscape ({ a: 1 })', elk: 'x\nnew ELK()', mermaid: 'x\nmermaid.render("a", s)',
    'echarts-graph': "x\ns = { type: 'graph' }", three: 'x\nnew THREE.Scene()', other: "x\nimport { forceLink } from 'd3-force'",
  })) {
    const what = REAL.engines.find((e) => e.id === id).what;
    one(findings({ 'share/ui/new.js': code }), new RegExp(`^share/ui/new\\.js:2: ${what} outside the graph component \\(1 here, 0 allowed\\)`));
  }
});

test('an exception covers what it counts and no more, and leaves when its drawing does', () => {
  one(findings({ 'site/old.js': 'cytoscape({});\ncytoscape({});' }), /^site\/old\.js:1,2: .*2 here, 1 allowed/);
  one(findings({ 'site/old.js': 'nothing' }), /site\/old\.js is allowed 1 cytoscape drawing\(s\) and has 0: remove the exception/);
  one(findings({}, [{ file: 'site/old.js', engine: 'cytoscape', count: 2, why: 'old', ends: 'I0001' }]), /and has 1: lower its count to 1/);
});

test('another graph library or a layout adapter in package.json is refused by name', () => {
  one(findings({ 'package.json': '{"dependencies":{"@xyflow/react":"12"}}' }), /^package\.json: @xyflow\/react is another graph library/);
  one(findings({ 'package.json': '{"devDependencies":{"cytoscape-elk":"2"}}' }), /^package\.json: cytoscape-elk is/);
});

test('a published flowchart that cannot be read whole is refused at its line', () => {
  one(findings({ 'docs/A.md': '# A\n\n```mermaid\nflowchart LR\n A --> B\n A -->\n```\n' }), /^docs\/A\.md:6: this flowchart statement cannot be read \(a node was expected/);
});

test('every exception of this repository names its reason and the issue that ends it', () => {
  for (const e of REAL.exceptions) assert.ok(e.why && /^I\d{4}$/.test(e.ends) && e.count > 0, JSON.stringify(e));
});

test('the command says its verdict and exits with it: 0, 10, and 12 without a declaration', () => {
  const said = [];
  const say = (line) => said.push(line);
  assert.equal(main(tree(), say, say), 0);
  assert.equal(main(tree({ 'site/new.js': 'new ELK()' }), say, say), 10);
  assert.equal(main(tree({ [DECLARATION]: 'not json' }), say, say), 12);
  assert.match(said.join('\n'), /graph-library: OK [\s\S]*FAIL {2}1 finding\(s\)[\s\S]*cannot be read/);
  const run = spawnSync(process.execPath, [join(REPO, 'scripts/lib/graph-library.mjs'), tree({ 'site/new.js': 'new ELK()' })], { encoding: 'utf8' });
  assert.equal(run.status, 10, run.stdout + run.stderr);
});
