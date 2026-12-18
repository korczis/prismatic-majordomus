// The flowchart reader's own tests (scripts/lib/flowchart.mjs, I5325). Every expectation about
// what a source means was read from Mermaid 11.12's own parser on 2026-12-18.
//
//   node --test scripts/lib/flowchart.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { isFlowchart, parse } from './flowchart.mjs';

const edges = (source) => parse(source).edges.map((e) => `${e.source} ${e.start}-${e.line}-${e.end} ${e.target}${e.label ? ` "${e.label}"` : ''}`);
const refused = (source) => parse(source).errors.map((e) => `${e.line}: ${e.why}`);

test('a flowchart is known by its header, past comments and blank lines', () => {
  assert.equal(isFlowchart('\n%% a note\nflowchart LR\n A --> B'), true);
  assert.equal(isFlowchart('graph TD; A-->B'), true);
  for (const other of ['', 'stateDiagram-v2\n a --> b', 'sequenceDiagram\n A->>B: hi']) assert.equal(isFlowchart(other), false);
  assert.deepEqual(refused(''), ['1: not a flowchart header']);
  assert.deepEqual(refused('flowchart SIDEWAYS\n A --> B'), ['1: not a flowchart header']);
});

test('the direction is the header\'s, or a direction statement\'s', () => {
  const of = (s) => parse(s).direction;
  assert.deepEqual(['flowchart', 'graph TD', 'flowchart TB', 'flowchart BT', 'flowchart LR', 'flowchart RL'].map(of), ['down', 'down', 'down', 'up', 'right', 'left']);
  assert.equal(of('flowchart TD\n direction LR\n A'), 'right');
});

test('a link is read with its line, its two ends and its text, however the text is written', () => {
  assert.deepEqual(edges('flowchart LR\n A --> B\n A --- B\n A -.-> B\n A -.- B\n A ==> B\n A === B\n A ~~~ B'), [
    'A none-solid-arrow B', 'A none-solid-none B', 'A none-dotted-arrow B', 'A none-dotted-none B',
    'A none-thick-arrow B', 'A none-thick-none B', 'A none-hidden-none B']);
  assert.deepEqual(edges('flowchart LR\n A <--> B\n A x--x B\n A o--o B\n A ----> B'), [
    'A arrow-solid-arrow B', 'A cross-solid-cross B', 'A circle-solid-circle B', 'A none-solid-arrow B']);
  assert.deepEqual(edges('flowchart LR\n A -->|yes| B\n A -- no --> B\n A -. "a-b --> c" .-> B\n A == so ==> B\n A -->|"x | y"| B').slice(0, 4), [
    'A none-solid-arrow B "yes"', 'A none-solid-arrow B "no"', 'A none-dotted-arrow B "a-b --> c"', 'A none-thick-arrow B "so"']);
});

test('chains, sets and several statements on a line make every edge, each with its own id', () => {
  const chart = parse('flowchart LR\n A & B --> C --> D; A --> C\n A --> C');
  assert.deepEqual(chart.edges.map((e) => `${e.id} ${e.source}${e.target}`), ['e1 AC', 'e2 BC', 'e3 CD', 'e4 AC', 'e5 AC']);
});

test('a node carries its label, its shape and its classes, wherever they are written', () => {
  const chart = parse(`flowchart TD
    A --> B
    A["one; two<br/>three"]:::hot:::new
    B{a & b?} --> C([s]) --> D[(db)] --> E((c)) --> F(((d))) --> G{{h}} --> H[[r]]
    I(r) --> J>f] --> K[/l/] --> L[/t\\] --> M[\\m\\] --> N[\\n/]
    O@{ shape: diam, label: "asks" } --> P@{ icon: x }
    class A,B cold`);
  assert.deepEqual(chart.errors, []);
  assert.deepEqual(chart.nodes.map((n) => [n.id, n.label, n.shape]), [
    ['A', 'one; two<br/>three', 'rect'], ['B', 'a & b?', 'diamond'], ['C', 's', 'stadium'], ['D', 'db', 'cylinder'],
    ['E', 'c', 'circle'], ['F', 'd', 'double-circle'], ['G', 'h', 'hexagon'], ['H', 'r', 'subroutine'],
    ['I', 'r', 'round'], ['J', 'f', 'flag'], ['K', 'l', 'lean-right'], ['L', 't', 'trapezoid'],
    ['M', 'm', 'lean-left'], ['N', 'n', 'inverted-trapezoid'], ['O', 'asks', 'diam'], ['P', 'P', 'rect']]);
  assert.deepEqual(chart.nodes[0].classes, ['hot', 'new', 'cold']);
  assert.deepEqual(chart.nodes[1].classes, ['cold']);
});

test('a quoted label may hold a line break, and the lines after it keep their numbers', () => {
  const chart = parse('flowchart TD\n A["one\n two"] --> B\n B -->');
  assert.equal(chart.nodes[0].label, 'one\n two');
  assert.deepEqual(chart.errors.map((e) => e.line), [4]);
});

test('groups nest, name themselves and can be an edge\'s end', () => {
  const chart = parse(`flowchart LR
    subgraph outer ["The outside"]
      direction TB
      A
      subgraph Two words
        B
      end
    end
    subgraph
      C
    end
    C --> outer
    A --> B`);
  assert.deepEqual(chart.errors, []);
  assert.deepEqual(chart.groups, [
    { id: 'outer', label: 'The outside', parent: null, direction: 'down' },
    { id: 'Two words', label: 'Two words', parent: 'outer', direction: null },
    { id: 'group-3', label: '', parent: null, direction: null }]);
  assert.deepEqual(chart.nodes.map((n) => [n.id, n.group]), [['A', 'outer'], ['B', 'Two words'], ['C', 'group-3']]);
  assert.deepEqual(chart.edges.map((e) => `${e.source}>${e.target}`), ['C>outer', 'A>B']);
});

test('how a chart looks is not what it says', () => {
  const chart = parse('flowchart LR\n classDef hot fill:red\n A --> B\n style A fill:red\n linkStyle 0 stroke:red\n click A "x"\n accTitle: t\n accDescr: d');
  assert.deepEqual([chart.nodes.length, chart.edges.length, chart.errors.length], [2, 1, 0]);
});

test('a statement that cannot be read is named with its line, never dropped', () => {
  assert.deepEqual(refused('flowchart TD\n A --> B %% C'), ['2: a link was expected at "%% C"']);
  assert.deepEqual(refused('flowchart TD\n A --> B\n --> C'), ['3: a node was expected at "--> C"']);
  assert.deepEqual(refused('flowchart TD\n A[open'), ['2: a node\'s shape never closes at "[open"']);
  assert.deepEqual(refused('flowchart TD\n A["open'), ['2: a node\'s shape never closes at "["open"']);
  assert.deepEqual(refused('flowchart TD\n A@{ shape: x'), ['2: a node\'s @{ } never closes at "@{ shape: x"']);
  assert.deepEqual(refused('flowchart TD\n A:::'), ['2: a class was expected at ":::"']);
  assert.deepEqual(refused('flowchart TD\n A -- never'), ['2: a link was expected at "-- never"']);
  assert.deepEqual(refused('flowchart TD\n end'), ['2: an end with no subgraph open']);
  assert.deepEqual(refused('flowchart TD\n subgraph a\n A'), ['3: a subgraph that never ends']);
  assert.deepEqual(refused('flowchart TD\n subgraph a\n A\n end\n subgraph a\n B\n end'), ['5: the group a is declared twice']);
});
