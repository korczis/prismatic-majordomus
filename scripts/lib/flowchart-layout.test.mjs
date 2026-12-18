// The flowchart layout's own tests (scripts/lib/flowchart-layout.mjs, I5325), over ELK itself.
//
//   node --test scripts/lib/flowchart-layout.test.mjs
import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { parse } from './flowchart.mjs';
import { arrange, build, drawing, layout, lines, main, PHONE, PHONE_WIDTH, textWidth, WIDE } from './flowchart-layout.mjs';

const ELK = createRequire(import.meta.url)('elkjs/lib/elk.bundled.js');
const elk = new ELK();
const measure = (text) => text.length * 7;
const draw = (source, dir = 'down', k = WIDE, bound = 0) => arrange(elk, parse(source), dir, k, measure, bound);
const apart = (a, b) => a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
const inside = (a, b) => a.x >= b.x && a.y >= b.y && a.x + a.w <= b.x + b.w && a.y + a.h <= b.y + b.h;

test('a label keeps its own breaks, loses its tags and is wrapped between words', () => {
  assert.deepEqual(lines('<b>one</b> two<br/>three &lt;four&gt; &amp; &quot;five&quot;', 14), ['one two', 'three <four> &', '"five"']);
  assert.deepEqual(lines('a-word-longer-than-the-line next', 8), ['a-word-longer-than-the-line', 'next']);
  assert.deepEqual(lines('', 8), []);
});

test('a card is as large as its text, and carries the lines it was sized for', async () => {
  const A = await draw('flowchart TD\n A[one] --> B["a name that is long enough to take two lines"]\n C[" "]');
  assert.deepEqual(A.nodes.A.text, ['one']);
  assert.equal(A.nodes.A.w, WIDE.min);
  assert.equal(A.nodes.B.text.length, 2);
  assert.ok(A.nodes.B.h > A.nodes.A.h && A.nodes.B.w >= measure(A.nodes.B.text[0]) + 32);
  assert.equal(A.nodes.C.h, A.nodes.A.h);
});

test('the direction is the one asked for', async () => {
  const [down, right] = [await draw('flowchart LR\n A --> B'), await draw('flowchart TD\n A --> B', 'right')];
  assert.deepEqual([down.dir, right.dir], ['down', 'right']);
  assert.ok(down.nodes.B.y > down.nodes.A.y + down.nodes.A.h);
  assert.ok(right.nodes.B.x > right.nodes.A.x + right.nodes.A.w);
});

test('two edges between one pair are two routes, each with its own label', async () => {
  const A = await draw('flowchart TD\n A -->|yes| B\n A -->|no| B\n A --> B');
  assert.deepEqual(Object.keys(A.edges), ['e1', 'e2', 'e3']);
  assert.deepEqual(Object.entries(A.labels).map(([id, l]) => [id, l.text]), [['e1', ['yes']], ['e2', ['no']]]);
  assert.notDeepEqual(A.edges.e1, A.edges.e2);
  assert.ok(apart(A.labels.e1, A.labels.e2));
  for (const l of Object.values(A.labels)) for (const n of Object.values(A.nodes)) assert.ok(apart(l, n));
});

test('a group holds its cards and its groups, nobody else\'s, and can be an edge\'s end', async () => {
  const A = await draw('flowchart TD\n subgraph out [Outside]\n  A\n  subgraph in\n   B\n  end\n end\n subgraph " "\n  D\n end\n C --> A --> B\n C --> out\n C --> D');
  assert.ok(inside(A.nodes.A, A.groups.out) && inside(A.groups.in, A.groups.out) && inside(A.nodes.B, A.groups.in));
  assert.ok(apart(A.nodes.C, A.groups.out) && apart(A.nodes.D, A.groups.out));
  assert.equal(A.edges.e3.at(-1)[1], A.groups.out.y);
});

test('an edge meets a diamond on its outline, not on its box', async () => {
  const on = ([x, y], b) => Math.abs(x - b.x - b.w / 2) / (b.w / 2) + Math.abs(y - b.y - b.h / 2) / (b.h / 2);
  for (const dir of ['down', 'right']) {
    const A = await draw('flowchart TD\n S --> Q{ready?}\n T --> Q\n Q -->|yes| A\n Q -->|no| B\n Q --> C', dir);
    for (const p of [A.edges.e1.at(-1), A.edges.e2.at(-1), A.edges.e3[0], A.edges.e4[0], A.edges.e5[0]]) {
      assert.ok(Math.abs(on(p, A.nodes.Q) - 1) < 0.04, `${dir}: ${p} is ${on(p, A.nodes.Q)} of the way to the outline`);
    }
  }
});

test('a phone gets the arrangement with the most cards beside each other that it can read', async () => {
  const star = (n) => parse(`flowchart LR\n${Array.from({ length: n }, (_, i) => ` A --> N${i}[number ${i}]`).join('\n')}`);
  const small = await layout(elk, parse('flowchart LR\n A --> B'), measure);
  assert.deepEqual([small.right.dir, small.down.dir, small.phone.dir], ['right', 'down', 'down']);
  assert.deepEqual(small.phone, await arrange(elk, parse('flowchart LR\n A --> B'), 'down', PHONE, measure));
  const wide = await layout(elk, star(6), measure);
  assert.ok(wide.down.width > PHONE_WIDTH && wide.phone.width <= PHONE_WIDTH, `${wide.down.width} -> ${wide.phone.width}`);
  assert.deepEqual(wide.phone, await arrange(elk, star(6), 'down', PHONE, measure, 2));
  // a name no width can hold: the narrowest arrangement is kept, and the reader pans
  const stuck = await layout(elk, parse(`flowchart LR\n A[${'x'.repeat(90)}] --> B\n A --> C`), measure);
  assert.ok(stuck.phone.width > PHONE_WIDTH);
});

test('a flowchart too large to narrow is laid out once for a phone, not three times', async () => {
  const many = parse(`flowchart LR\n${Array.from({ length: 41 }, (_, i) => ` A --> N${i}`).join('\n')}`);
  const { phone } = await layout(elk, many, measure);
  assert.deepEqual(phone, await arrange(elk, many, 'down', PHONE, measure));
});

test('parts no edge joins are packed beside each other, not stacked in one column', async () => {
  const A = await draw(`flowchart LR\n${Array.from({ length: 12 }, (_, i) => ` N${i}`).join('\n')}`, 'right');
  assert.ok(new Set(Object.values(A.nodes).map((n) => n.x)).size > 1);
});

test('a flowchart of no cards still has a size the viewer can scale', async () => {
  const A = await draw('flowchart LR\n classDef done fill:red');
  assert.deepEqual([A.width, A.height, A.nodes], [1, 1, {}]);
});

test('a text is at least as wide as each of its characters, an unknown one a whole em', () => {
  assert.equal(textWidth('', 'card'), 0);
  assert.equal(textWidth('i', 'card'), 28 * 13 / 100);
  assert.equal(textWidth('\u2192', 'label'), 11);
  assert.ok(textWidth('a', 'card') > textWidth('a', 'label'));
});

test('the page is given names, shapes, edges and groups beside the positions', async () => {
  const d = await drawing(elk, parse('flowchart RL\n subgraph g [A group]\n  A["one<br/>two"]:::done -.->|so| B{" "}\n end'));
  assert.deepEqual([d.direction, d.groups, Object.keys(d.type)], ['left', { g: 'A group' }, ['card', 'label', 'group']]);
  assert.deepEqual(d.cards, { A: { shape: 'rect', name: 'one two', classes: ['done'] }, B: { shape: 'diamond', name: 'B' } });
  assert.deepEqual(d.edges, [{ id: 'e1', source: 'A', target: 'B', line: 'dotted', start: 'none', end: 'arrow', label: 'so' }]);
  assert.ok(d.right && d.down && d.phone);
});

const made = [];
after(() => made.forEach((dir) => rmSync(dir, { recursive: true, force: true })));
function site(pages) {
  const dir = mkdtempSync(join(tmpdir(), 'mj-flowcharts.'));
  made.push(dir);
  for (const [path, html] of Object.entries(pages)) { mkdirSync(dirname(join(dir, path)), { recursive: true }); writeFileSync(join(dir, path), html); }
  return dir;
}
const pre = (source) => `<pre class="mermaid" id="diagram-a">${source}</pre>`;

test('a built site gets one layout per distinct flowchart, addressed from every page that draws it', async () => {
  const same = pre('flowchart LR\n A --&gt; B');
  const dir = site({ 'a/index.html': same + pre('stateDiagram-v2\n a --&gt; b'), 'cs/a/index.html': same, 'b/index.html': pre('graph TD\n X'), 'c.html': 'the word mermaid', 'd.html': 'none' });
  assert.deepEqual(await build(dir, 'https://example.org/', elk), { drawn: 3, pages: 3, distinct: 2, faults: [] });
  const read = (p) => readFileSync(join(dir, p), 'utf8');
  const address = /data-diagram-layout="https:\/\/example\.org(\/graphs\/flowchart\/[0-9a-f]{16}\.json)"/g;
  const [first] = [...read('a/index.html').matchAll(address)];
  assert.equal([...read('a/index.html').matchAll(address)].length, 1, 'the state diagram is not a flowchart');
  assert.ok(read('cs/a/index.html').includes(first[0]));
  assert.deepEqual(Object.keys(JSON.parse(read(first[1])).cards), ['A', 'B']);
  const once = read('a/index.html');
  await build(dir, 'https://example.org/', elk);
  assert.equal(read('a/index.html'), once, 'a second run changes nothing');
  assert.equal(readdirSync(join(dir, 'graphs/flowchart')).length, 2);
});

test('the command says what it laid out, and refuses a flowchart it cannot read and a missing site', async () => {
  const said = [];
  const run = (...argv) => main(argv, (l) => said.push(l), (l) => said.push(l));
  assert.equal(await run(site({ 'a.html': pre('flowchart LR\n A --&gt; B') })), 0);
  assert.equal(await run(site({ 'a.html': pre('flowchart LR\n A --&gt;') })), 10);
  assert.equal(await run(), 2);
  assert.match(said.join('\n'), /1 flowchart\(s\) on 1 page\(s\), 1 laid out\nflowcharts: a\.html: line 2 of a flowchart: a node was expected.*\nusage: /);
  said.length = 0;
  const whole = site({ 'a.html': pre('flowchart LR\n A --&gt; B') + pre('stateDiagram-v2\n a --&gt; b'), 'b.html': 'none' });
  assert.equal(await run('--check', whole), 10);
  assert.equal(await run(whole), 0);
  assert.equal(await run('--check', whole), 0);
  rmSync(join(whole, 'graphs'), { recursive: true });
  assert.equal(await run('--check', whole), 10);
  assert.match(said.join('\n'), /a\.html: a flowchart with no data-diagram-layout\n.*laid out\n1 flowchart\(s\), each with its layout\n.*\.json was not written$/);
  const file = fileURLToPath(new URL('./flowchart-layout.mjs', import.meta.url));
  const child = spawnSync(process.execPath, [file, site({ 'a.html': pre('flowchart LR\n A --&gt; B') })], { encoding: 'utf8' });
  assert.equal(child.status, 0, child.stderr);
});
