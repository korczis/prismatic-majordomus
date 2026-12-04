// The xmemory datasets importer: reads the published bundles in their own YAML shape and
// returns typed scenarios, refusing anything outside the shape it was written against.
//
// The published inputs use a small, regular subset of YAML (a list of `write`/`read`
// actions, each with a double-quoted `query`, optional `categories` and, on a read,
// `labels.single_answer`). This parser accepts exactly that subset and throws on any
// other line, so a change upstream stops the run instead of silently dropping actions.

import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

export const SUITES = ['end_to_end', 'splitwise'];
export const END_TO_END_DOMAINS = ['corporate', 'education', 'finance', 'medical'];

// A YAML double-quoted scalar on one line. JSON's escapes are a subset of YAML's; any
// escape JSON does not know is refused rather than guessed.
export function parseQuoted(raw, where) {
  const text = raw.trim();
  if (!/^"(?:[^"\\]|\\.)*"$/.test(text)) {
    throw new Error(`${where}: expected a one-line double-quoted string, got ${text}`);
  }
  try {
    return JSON.parse(text);
  } catch (err) {
    throw new Error(`${where}: unsupported escape in ${text} (${err.message})`);
  }
}

// inputs/data.yml -> [{ op: 'write'|'read', query, categories, label? }]
export function parseInputs(source, file = 'data.yml') {
  const actions = [];
  let current = null;
  let section = null;
  const lines = source.split('\n');
  lines.forEach((line, index) => {
    const where = `${file}:${index + 1}`;
    if (/^\s*(#.*)?$/.test(line)) return;
    let m = line.match(/^- (write|read):\s*$/);
    if (m) {
      current = { op: m[1], query: null, categories: [] };
      actions.push(current);
      section = null;
      return;
    }
    if (!current) throw new Error(`${where}: content before the first action: ${line}`);
    m = line.match(/^ {4}query: (.*)$/);
    if (m) {
      if (current.query !== null) throw new Error(`${where}: a second query in one action`);
      current.query = parseQuoted(m[1], where);
      section = null;
      return;
    }
    if (/^ {4}categories:\s*$/.test(line)) {
      section = 'categories';
      return;
    }
    if (/^ {4}labels:\s*$/.test(line)) {
      if (current.op !== 'read') throw new Error(`${where}: labels on a ${current.op}`);
      section = 'labels';
      return;
    }
    m = line.match(/^ {6}- ([a-z_]+)\s*$/);
    if (m && section === 'categories') {
      current.categories.push(m[1]);
      return;
    }
    m = line.match(/^ {6}single_answer: (.*)$/);
    if (m && section === 'labels') {
      if ('label' in current) throw new Error(`${where}: a second label`);
      current.label = parseQuoted(m[1], where);
      return;
    }
    throw new Error(`${where}: outside the supported shape: ${line}`);
  });
  actions.forEach((a, i) => {
    if (a.query === null) throw new Error(`${file}: action ${i + 1} has no query`);
    if (a.op === 'read' && !('label' in a)) {
      throw new Error(`${file}: read ${i + 1} has no labels.single_answer`);
    }
  });
  return actions;
}

// The `instance_setup.from_plaintext_description.description: |-` block of a dataset.yml,
// or null when the dataset declares none.
export function parseInstanceDescription(source) {
  const lines = source.split('\n');
  const start = lines.findIndex((l) => /^\s+description: \|-?\s*$/.test(l));
  if (start < 0) return null;
  const keyIndent = lines[start].match(/^(\s*)/)[1].length;
  const body = [];
  for (const line of lines.slice(start + 1)) {
    if (line.trim() !== '' && line.match(/^(\s*)/)[1].length <= keyIndent) break;
    body.push(line);
  }
  const indent = Math.min(...body.filter((l) => l.trim()).map((l) => l.match(/^(\s*)/)[1].length));
  return body.map((l) => l.slice(indent)).join('\n').trim();
}

export function sha256(buffer) {
  return createHash('sha256').update(buffer).digest('hex');
}

function readScenario(root, id, domain, dir, inputsFile) {
  const dataPath = path.join(dir, 'inputs', inputsFile);
  const data = fs.readFileSync(dataPath);
  const datasetPath = path.join(dir, 'dataset.yml');
  const dataset = fs.existsSync(datasetPath) ? fs.readFileSync(datasetPath, 'utf8') : '';
  const schemaPath = path.join(dir, 'schema.yml');
  return {
    id,
    domain,
    file: path.relative(root, dataPath),
    sha256: sha256(data),
    setup: parseInstanceDescription(dataset),
    schema: fs.existsSync(schemaPath) ? fs.readFileSync(schemaPath, 'utf8') : null,
    actions: parseInputs(data.toString('utf8'), path.relative(root, dataPath)),
  };
}

// Every scenario of one suite, in a stable order.
export function loadSuite(root, suite) {
  if (suite === 'end_to_end') {
    return END_TO_END_DOMAINS.map((domain) =>
      readScenario(root, domain, domain, path.join(root, 'end_to_end', domain), 'data.yml'));
  }
  if (suite === 'splitwise') {
    const base = path.join(root, 'splitwise', 'benchmarks');
    return fs.readdirSync(base)
      .filter((name) => fs.statSync(path.join(base, name)).isDirectory())
      .sort()
      .map((name) => readScenario(root, name, 'splitwise', path.join(base, name), 'data.yml'));
  }
  throw new Error(`unknown suite ${suite}; one of ${SUITES.join(', ')}`);
}

export function suiteCounts(scenarios) {
  let writes = 0;
  let reads = 0;
  for (const s of scenarios) {
    for (const a of s.actions) {
      if (a.op === 'write') writes += 1;
      else reads += 1;
    }
  }
  return { scenarios: scenarios.length, writes, reads };
}
