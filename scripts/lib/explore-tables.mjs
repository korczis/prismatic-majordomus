// The Explorer's tables (/explore/, I5078): one flat table per dataset the site is built from, and
// a manifest, written into the built site for DuckDB-WASM to query in the reader's browser.
//
// DuckDB is a projection here, never a store (ADR 0248, after ADR 0032 and ADR 0047): every
// row below is read from the same files the pages of this build were rendered from,
// site/data/generated/*.json and the docs/generated/*.json the site uses, and nothing is typed. A
// nested field is flattened to a scalar (a list to its length, a reference to its id) or given a
// table of its own (an edge, a wave member), so every column is one SQL type and every join is a
// join on an id.
//
// `links` is the site's link resolver as a table: every identity the generated data gives a page
// to, with its route, read through buildIndex (scripts/lib/diagrams.mjs), the same index that links
// the nodes of every diagram, and only for routes this build wrote. A graph node's id
// (majordomus://issue/I0001) resolves to the page of its label or identity. The page links a cell
// exactly when its text is an identity of this table.
//
//   node scripts/lib/explore-tables.mjs write <public dir> <site data dir> <docs generated dir>
//   node scripts/lib/explore-tables.mjs check <public dir> <site data dir> <docs generated dir>
//
// write: <public>/explore/tables/<name>.json for every table and manifest.json. check: derives the
// same tables again and compares them byte for byte with what the build holds, so a build whose
// Explorer disagrees with the data its pages were built from is refused (scripts/site-check, rule
// project.the-explorer-is-same-origin). Exit 0 clean, 10 findings, 12 an input missing.
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildIndex } from './diagrams.mjs';

/** Where the tables are published, under the site's root. */
export const DIR = 'explore/tables';

function readJson(dir, name) {
  const path = join(dir, name);
  if (!existsSync(path)) throw new Error(`${path} does not exist`);
  return JSON.parse(readFileSync(path, 'utf8'));
}

const scalar = (v) => (v === undefined || v === null ? null : typeof v === 'object' ? JSON.stringify(v) : v);
const count = (v) => (Array.isArray(v) ? v.length : 0);

// One table: its name, what it is, where it was read from, and its rows. Every row carries every
// column, null where the record has none, in the declared order.
function table(name, description, source, columns, rows) {
  return {
    name, description, source, columns,
    rows: rows.map((r) => Object.fromEntries(columns.map((c) => [c, scalar(r[c])]))),
  };
}

/**
 * Every table of the Explorer, derived from the generated data. `served(route)` says whether the
 * build wrote a route; the resolver offers no link to a page that does not exist.
 */
export function deriveTables(dataDir, docsDir, served) {
  const plan = readJson(dataDir, 'plan.json');
  const delivery = readJson(dataDir, 'delivery.json');
  const graph = readJson(docsDir, 'graph.json').graph;
  const entities = readJson(dataDir, 'entities.json');
  const claims = readJson(dataDir, 'capabilities.json');
  const executable = readJson(dataDir, 'executable.json');
  const changelog = readJson(dataDir, 'changelog.json');
  const sessions = readJson(dataDir, 'sessions.json');

  const stage = new Map((delivery.issues || []).map((d) => [d.issue, d]));
  const perMilestone = new Map();
  for (const i of plan.issues || []) perMilestone.set(i.milestone, (perMilestone.get(i.milestone) || 0) + 1);

  const tables = [];
  tables.push(table('issues', 'Every issue of the plan, with its delivery stage', 'site/data/generated/plan.json#issues, delivery.json#issues',
    ['id', 'slug', 'title', 'milestone', 'status', 'stage', 'wave', 'priority', 'profile', 'parallel_safe',
      'depends_on', 'dependents', 'started_at', 'completed_at', 'verified_at'],
    (plan.issues || []).map((i) => ({ ...i, stage: stage.get(i.id)?.stage ?? null,
      depends_on: count(i.depends_on), dependents: count(i.dependents) }))));
  tables.push(table('milestones', 'Every milestone of the plan', 'site/data/generated/plan.json#milestones',
    ['id', 'slug', 'title', 'status', 'order', 'priority', 'issues'],
    (plan.milestones || []).map((m) => ({ ...m, issues: perMilestone.get(m.id) || 0 }))));
  tables.push(table('issue_edges', 'An issue that depends on another: from is needed by to', 'site/data/generated/plan.json#edges',
    ['from', 'to'], plan.edges || []));
  tables.push(table('milestone_edges', 'A milestone gated by another', 'site/data/generated/plan.json#milestone_edges',
    ['from', 'to', 'count'], plan.milestone_edges || []));
  tables.push(table('waves', 'The execution waves: each issue in the wave it can start in', 'site/data/generated/plan.json#waves',
    ['wave', 'issue'], (plan.waves || []).flatMap((w) => (w.issues || []).map((issue) => ({ wave: w.wave, issue })))));
  tables.push(table('findings', 'Every finding the plan validation reported', 'site/data/generated/plan.json#findings',
    ['level', 'code', 'subject', 'message'], plan.findings || []));
  tables.push(table('delivery', 'How far each issue has travelled, from branch to deployed', 'site/data/generated/delivery.json#issues',
    ['issue', 'milestone', 'status', 'stage', 'settled'], delivery.issues || []));
  tables.push(table('graph_nodes', 'Every node of the object graph', 'docs/generated/graph.json#graph.nodes',
    ['id', 'kind', 'label', 'summary', 'status', 'source'], graph.nodes || []));
  tables.push(table('graph_edges', 'Every edge of the object graph', 'docs/generated/graph.json#graph.edges',
    ['source', 'target', 'kind'], graph.edges || []));
  tables.push(table('entities', 'Every decision and rule the site has a page for', 'site/data/generated/entities.json#entities',
    ['kind', 'identity', 'slug', 'title', 'status', 'source'], entities.entities || []));
  tables.push(table('claims', 'Every claim of docs/CLAIMS.yaml with its declared status', 'site/data/generated/capabilities.json#claims',
    ['id', 'status', 'claim', 'source', 'implementation', 'test'], claims.claims || []));
  tables.push(table('capabilities', 'Every capability of the executable', 'site/data/generated/executable.json#capabilities',
    ['id', 'kind', 'module', 'resource', 'cli', 'claims'],
    (executable.capabilities || []).map((c) => ({ ...c, cli: typeof c.cli === 'object' && c.cli ? c.cli.command ?? JSON.stringify(c.cli) : c.cli, claims: count(c.claims) }))));
  const sections = changelog.sections || [];
  tables.push(table('releases', 'Every release of the changelog, with its number of changes', 'site/data/generated/changelog.json#sections',
    ['version', 'tag', 'date', 'unreleased', 'commit', 'changes'],
    sections.map((s) => ({ ...s, changes: (s.groups || []).reduce((n, g) => n + count(g.changes), 0) }))));
  tables.push(table('changes', 'Every change the changelog composed, with the release that carried it', 'site/data/generated/changelog.json#sections[].groups[].changes',
    ['version', 'kind', 'scope', 'subject', 'commit', 'breaking', 'issue'],
    sections.flatMap((s) => (s.groups || []).flatMap((g) => (g.changes || []).map((c) => ({
      ...c, version: s.version, issue: (c.references || []).find((r) => r.kind === 'issue')?.id ?? null }))))));
  tables.push(table('sessions', 'Every recorded session', 'site/data/generated/sessions.json#sessions',
    ['session_id', 'started_at', 'closed_at', 'outcome', 'branch'], sessions.sessions || []));

  // the resolver: the diagrams' index, then each graph node by its label or identity, then the
  // sessions by their recorded routes; every route one this build wrote
  const index = buildIndex(dataDir, served);
  const links = new Map();
  for (const [identity, e] of index) links.set(identity, { identity, route: e.href, kind: e.kind, title: e.title });
  for (const n of graph.nodes || []) {
    const tail = String(n.id || '').replace(/^majordomus:\/\/[^/]+\//, '');
    const hit = index.get(String(n.label || '').trim().toLowerCase()) || index.get(tail.toLowerCase());
    if (hit && !links.has(String(n.id).toLowerCase())) links.set(String(n.id).toLowerCase(), { identity: String(n.id).toLowerCase(), route: hit.href, kind: n.kind, title: hit.title });
  }
  for (const s of sessions.sessions || []) {
    const k = String(s.session_id || '').toLowerCase();
    if (k && s.route && served(s.route) && !links.has(k)) links.set(k, { identity: k, route: s.route, kind: 'session', title: s.session_id });
  }
  tables.push(table('links', 'The site\'s link resolver: every identity with a page, and its route', 'scripts/lib/diagrams.mjs buildIndex over site/data/generated',
    ['identity', 'route', 'kind', 'title'], [...links.values()].sort((a, b) => (a.identity < b.identity ? -1 : a.identity > b.identity ? 1 : 0))));
  return tables;
}

// A table's bytes: a JSON array, one row per line, so a diff of two builds reads row by row.
export function serialise(t) {
  return `[\n${t.rows.map((r) => JSON.stringify(r)).join(',\n')}\n]\n`;
}

/** Every file the build publishes for the Explorer, as path (under DIR) -> bytes. */
export function files(dataDir, docsDir, served) {
  const tables = deriveTables(dataDir, docsDir, served);
  const out = new Map();
  const manifest = { schema: 1, tables: [] };
  for (const t of tables) {
    const bytes = serialise(t);
    out.set(`${t.name}.json`, bytes);
    manifest.tables.push({ name: t.name, file: `${t.name}.json`, description: t.description, source: t.source,
      columns: t.columns, rows: t.rows.length, bytes: Buffer.byteLength(bytes),
      sha256: createHash('sha256').update(bytes).digest('hex') });
  }
  out.set('manifest.json', `${JSON.stringify(manifest, null, 1)}\n`);
  return out;
}

function main([mode, pub, dataDir, docsDir]) {
  if (!['write', 'check'].includes(mode) || !pub || !dataDir || !docsDir) {
    console.error('usage: explore-tables.mjs write|check <public dir> <site data dir> <docs generated dir>');
    process.exit(2);
  }
  if (!existsSync(pub)) { console.error(`explore-tables: ${pub} does not exist; run scripts/site-build`); process.exit(12); }
  const served = (route) => existsSync(join(pub, route, 'index.html'));
  let want;
  try { want = files(dataDir, docsDir, served); } catch (e) { console.error(`explore-tables: ${e.message}`); process.exit(12); }
  const dir = join(pub, DIR);
  if (mode === 'write') {
    mkdirSync(dir, { recursive: true });
    for (const [name, bytes] of want) writeFileSync(join(dir, name), bytes);
    const m = JSON.parse(want.get('manifest.json'));
    console.log(`  ${m.tables.length} table(s), ${m.tables.reduce((n, t) => n + t.rows, 0)} row(s) in ${DIR}/, from the data this build rendered`);
    return;
  }
  const findings = [];
  const held = existsSync(dir) ? readdirSync(dir).sort() : [];
  for (const [name, bytes] of want) {
    if (!held.includes(name)) findings.push(`${DIR}/${name} is missing from the build`);
    else if (readFileSync(join(dir, name), 'utf8') !== bytes) findings.push(`${DIR}/${name} differs from the table derived from the data the pages were built from`);
  }
  for (const name of held) if (!want.has(name)) findings.push(`${DIR}/${name} is no table of this build's data`);
  const m = JSON.parse(want.get('manifest.json'));
  const plan = readJson(dataDir, 'plan.json');
  const issues = m.tables.find((t) => t.name === 'issues');
  if (!issues || issues.rows !== (plan.issues || []).length) findings.push(`the issues table holds ${issues ? issues.rows : 'no'} row(s), plan.json ${(plan.issues || []).length}`);
  for (const f of findings) console.log(`FAIL explorer     ${f}`);
  if (findings.length) process.exit(10);
  console.log(`OK   explorer     ${m.tables.length} table(s) of ${DIR}/ are the data the pages were built from, byte for byte (${issues.rows} issues, as plan.json)`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main(process.argv.slice(2));
