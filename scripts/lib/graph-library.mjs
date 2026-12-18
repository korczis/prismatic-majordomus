// A graph of nodes and edges is drawn by one library, through one component (I5325, rule
// project.a-graph-is-drawn-by-the-one-library). This gate decides it, from one declaration:
// .ai/repo/graph-library.json names the component's paths, how each engine is recognised where
// it draws, the packages that may not be installed, and the exceptions that predate the rule.
//
//   node scripts/lib/graph-library.mjs [<root>]
//
// It refuses (exit 10):
//   - a file outside the component that draws a graph and is no exception, or draws more graphs
//     than its exception counts;
//   - an exception that counts more than the file draws, so the list can only shrink;
//   - a package in package.json that is another graph library, or a layout adapter of this one;
//   - a published flowchart scripts/lib/flowchart.mjs cannot read, because the component could
//     not draw it, or would draw it with an edge missing.
// Exit 12: the declaration cannot be read.
//
// Charts (a line, a bar, a sankey) are not graphs of nodes and are not judged here.
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

import { isFlowchart, parse } from './flowchart.mjs';

export const DECLARATION = '.ai/repo/graph-library.json';
// Where this repository's own code that can draw lives, and what is copied or derived there.
const CODE = ['share', 'site', 'handbook', 'apps/majordomus-cli/src'];
const CODE_FILE = /\.(?:js|mjs|html|rs)$/;
const DERIVED = /(?:^|\/)(?:node_modules|vendor|target|dist)\/|^site\/(?:public|static|content|data|i18n)\//;
// Where a published flowchart is written.
const DOCS = ['README.md', 'docs', 'site/content-src', '.ai/repo/adrs', '.ai/repo/rules', 'handbook'];
const FENCE = /^([ \t]*)```mermaid[ \t]*\n([\s\S]*?)^\1```/gm;

function files(root, at, wanted) {
  const path = join(root, at);
  if (!existsSync(path)) return [];
  if (/\.\w+$/.test(at)) return [at];
  const out = [];
  const walk = (dir) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const rel = relative(root, join(dir, entry.name)).split(sep).join('/');
      if (DERIVED.test(entry.isDirectory() ? `${rel}/` : rel)) continue;
      if (entry.isDirectory()) walk(join(dir, entry.name));
      else if (wanted.test(entry.name)) out.push(rel);
    }
  };
  walk(path);
  return out.sort();
}

/** Every place outside the component that draws a graph, as `{ file, engine, count, lines }`. */
export function drawings(root, declared) {
  const found = [];
  for (const file of CODE.flatMap((dir) => files(root, dir, CODE_FILE))) {
    if (declared.component.some((own) => file.startsWith(own))) continue;
    const text = readFileSync(join(root, file), 'utf8');
    for (const { id, pattern } of declared.engines) {
      const lines = [...text.matchAll(new RegExp(pattern, 'g'))].map((m) => text.slice(0, m.index).split('\n').length);
      if (lines.length) found.push({ file, engine: id, count: lines.length, lines });
    }
  }
  return found;
}

/** The packages of package.json that the declaration refuses. */
export function packages(root, declared) {
  const at = join(root, 'package.json');
  if (!existsSync(at)) return [];
  const { dependencies = {}, devDependencies = {} } = JSON.parse(readFileSync(at, 'utf8'));
  const refused = (name) => declared.packages.some((p) => (p.endsWith('*') ? name.startsWith(p.slice(0, -1)) : name === p));
  return Object.keys({ ...dependencies, ...devDependencies }).filter(refused).sort();
}

/** Every published flowchart: how many there are, and each statement that cannot be read. */
export function flowcharts(root) {
  let count = 0;
  const unread = [];
  for (const file of DOCS.flatMap((at) => files(root, at, /\.md$/))) {
    const text = readFileSync(join(root, file), 'utf8');
    for (const m of text.matchAll(FENCE)) {
      if (!isFlowchart(m[2])) continue;
      count++;
      const above = text.slice(0, m.index).split('\n').length;
      for (const e of parse(m[2]).errors) unread.push({ file, line: above + e.line, text: e.text, why: e.why });
    }
  }
  return { count, unread };
}

/** The verdict over one tree: `{ findings, summary }`. */
export function judge(root) {
  const declared = JSON.parse(readFileSync(join(root, DECLARATION), 'utf8'));
  const what = Object.fromEntries(declared.engines.map((e) => [e.id, e.what]));
  const findings = [];
  const found = drawings(root, declared);
  const key = (x) => `${x.file} ${x.engine}`;
  const drawn = new Map(found.map((d) => [key(d), d]));
  const allowed = new Map(declared.exceptions.map((e) => [key(e), e]));
  for (const d of found) {
    const most = allowed.get(key(d))?.count ?? 0;
    if (d.count > most) {
      findings.push(`${d.file}:${d.lines.join(',')}: ${what[d.engine]} outside the graph component (${d.count} here, ${most} allowed). Mount the component (${declared.component.join(', ')}) instead`);
    }
  }
  for (const e of declared.exceptions) {
    const now = drawn.get(key(e))?.count ?? 0;
    if (now < e.count) {
      findings.push(`${DECLARATION}: ${e.file} is allowed ${e.count} ${e.engine} drawing(s) and has ${now}: ${now ? `lower its count to ${now}` : 'remove the exception'}`);
    }
  }
  for (const name of packages(root, declared)) findings.push(`package.json: ${name} is another graph library or layout adapter; graphs are ${declared.library}`);
  const published = flowcharts(root);
  for (const u of published.unread) findings.push(`${u.file}:${u.line}: this flowchart statement cannot be read (${u.why}): ${u.text.split('\n')[0]}`);
  return { findings, summary: `${published.count} published flowchart(s) read whole, ${declared.exceptions.length} exception(s) left outside the graph component` };
}

export function main(root, out = console.log, err = console.error) {
  let verdict;
  try {
    verdict = judge(root);
  } catch (error) {
    err(`graph-library: ${DECLARATION} cannot be read: ${error.message}`);
    return 12;
  }
  for (const line of verdict.findings) out(`  ${line}`);
  if (verdict.findings.length) {
    out(`graph-library: FAIL  ${verdict.findings.length} finding(s)`);
    return 10;
  }
  out(`graph-library: OK  ${verdict.summary}`);
  return 0;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  process.exitCode = main(process.argv[2] ?? fileURLToPath(new URL('../..', import.meta.url)));
}
