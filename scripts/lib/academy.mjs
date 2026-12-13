#!/usr/bin/env node
/* academy.mjs — derive the Academy, Glossary and Blog sections of the site from one committed
   snapshot of the MJ-TR-0257 paper (site/data/academy/mj-tr-0257.json, written by
   academy-import.mjs) and the capability registry. Nothing about these sections is written
   twice: every chapter page, term page, tag page, relationship graph, backlink and
   "wired to backend" box is derived here.

   Writes (all derived, all committed, --check-diffed by scripts/generate-site-data):
     site/data/generated/academy.json     chapters, figures, per-chapter backend links
     site/data/generated/glossary.json    terms, tags, backlinks, neighbourhood graphs, backend
     site/data/generated/blog.json        posts, by date and tag
     site/content/academy/**              one page per chapter + section index
     site/content/glossary/**             one page per term, one per tag + section index
     site/content/blog/**                 one page per post + section index

   The term/chapter backend links are DERIVED from site/data/registry/registry.json (the MCP
   and HTTP projections of the capability registry) and docs/generated/web.json — never a
   hard-coded list. A term maps to the capabilities whose id namespace or id/name/title its
   slug or tags name; a term that names no capability says so honestly.

     scripts/lib/academy.mjs            write everything
     scripts/lib/academy.mjs --check    exit 10 if any committed output is stale

   Exit: 0 ok (or in sync) · 10 stale under --check · 12 a required input is missing. */
'use strict';
import { readFileSync, writeFileSync, existsSync, mkdirSync, readdirSync, rmSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, resolve as R, join } from 'node:path';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = R(HERE, '..', '..');
const argv = process.argv.slice(2);
const CHECK = argv.includes('--check');
const optv = (name, dflt) => { const i = argv.indexOf(name); return i >= 0 && argv[i + 1] ? argv[i + 1] : dflt; };
const read = (p) => readFileSync(R(ROOT, p), 'utf8');
const readJSON = (p) => JSON.parse(read(p));
// Where the derived data and content pages are written. generate-site-data stages into a temp
// directory and publishes atomically, so it passes --out <stage>/data and --content <stage>/content;
// a direct run writes into the committed trees. Inputs are always read from the committed ROOT.
const DATADIR = R(ROOT, optv('--out', 'site/data/generated'));
const CONTENTDIR = R(ROOT, optv('--content', 'site/content'));

// The committed paper snapshot is the one input; --snapshot points the derivation at a copy
// (the test uses a mutated copy to prove --check then fails) without touching the tree.
const SNAP = R(ROOT, optv('--snapshot', 'site/data/academy/mj-tr-0257.json'));
if (!existsSync(SNAP)) {
  console.error(`academy: ${SNAP} missing; run scripts/lib/academy-import.mjs first`);
  process.exit(12);
}
const snap = JSON.parse(readFileSync(SNAP, 'utf8'));
const registry = readJSON('site/data/registry/registry.json');

// ----- planned outputs, gathered then written (so --check diffs the whole set) -----
const outputs = new Map(); // repo-relative path -> string content
const plan = (p, s) => outputs.set(p, s);
const J = (o) => JSON.stringify(o, null, 2) + '\n';

// ----- routes -----
const termRoute = (slug) => `/glossary/${slug}/`;
const chapterRoute = (slug) => `/academy/${slug}/`;
const tagRoute = (tag) => `/glossary/tag/${slug(tag)}/`;
const postRoute = (s) => `/blog/${s}/`;
const slug = (s) => String(s).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');

// ----- rewrite the paper's in-prose anchors (#t-slug, #ch-slug) to site routes -----
const termSet = new Set(snap.terms.map((t) => t.slug));
const chapterSet = new Set(snap.chapters.map((c) => c.slug));
function rewrite(html) {
  if (!html) return html;
  return String(html)
    .replace(/href="#t-([a-z0-9-]+)"/g, (m, s) => (termSet.has(s) ? `href="${termRoute(s)}"` : m))
    .replace(/href="#ch-([a-z0-9-]+)"/g, (m, s) => (chapterSet.has(s) ? `href="${chapterRoute(s)}"` : m));
}
// which term slugs does a blob of HTML mention?
function mentions(html) {
  const out = new Set();
  if (!html) return out;
  const re = /#t-([a-z0-9-]+)/g; let m;
  while ((m = re.exec(html))) if (termSet.has(m[1])) out.add(m[1]);
  return out;
}

// ===== backend wiring, derived from the registry (no hard-coded per-term list) =====
const caps = new Map(); // id -> { id, mcp, http:{method,path}, title }
for (const t of registry.mcp.tools || []) caps.set(t.id, { id: t.id, mcp: t.name, title: t.title || '', http: null });
for (const rt of registry.http.routes || []) {
  const c = caps.get(rt.id) || { id: rt.id, mcp: null, title: '', http: null };
  c.http = { method: rt.method, path: rt.path };
  caps.set(rt.id, c);
}
// The canonical per-capability page route the site publishes, derived from executable.json
// (the same routes registry-capabilities.html links), so every backend link resolves.
const capRoute = new Map();
// executable.json is regenerated in the same generate-site-data run and staged into --out, so
// read the staged copy when it is there (keeps the derivation consistent with this generation).
const execStaged = R(DATADIR, 'executable.json');
const executable = JSON.parse(readFileSync(existsSync(execStaged) ? execStaged : R(ROOT, 'site/data/generated/executable.json'), 'utf8'));
for (const mod of executable.modules || []) for (const c of mod.capabilities || []) capRoute.set(c.id, c.route);
const capList = [...caps.values()].filter((c) => capRoute.has(c.id));
// Universal surfaces, linked to the pages the SITE publishes about them (the process routes
// /api, /swagger, /mcp, /cockpit are not on GitHub Pages, so a page here must not link them):
// the registry's capability index, its MCP-surface page, and the published OpenAPI document.
const universalSurfaces = [
  { label: 'Capabilities', sub: 'Every capability: schemas, exposures, claims and tests', href: '/registry/capabilities/', kind: 'api' },
  { label: 'MCP surface', sub: 'Every capability as a Model Context Protocol tool', href: '/registry/mcp/', kind: 'protocol' },
  { label: 'OpenAPI', sub: 'The generated OpenAPI document', href: '/openapi.json', kind: 'api', external: true },
];

const STOP = new Set(['the', 'and', 'for', 'with', 'that', 'this', 'from', 'into', 'over', 'how', 'why', 'who', 'may', 'its', 'one', 'not', 'has', 'are', 'you', 'your']);
// 'majordomus' is the prefix of every MCP tool name and the title of the whole product, so it
// matches everything; the universal surfaces already cover it. These tokens are too broad to
// identify a capability.
const BROAD = new Set(['majordomus', 'server', 'public', 'home', 'open']);
// A term's identifier tokens: its slug, its slug's segments and its tags (short ones kept —
// `mcp`, `nat`, `acl` identify a thing). Broad words that name no one capability are dropped.
function idTokens(term) {
  const toks = new Set();
  for (const r of [term.slug, ...term.slug.split('-'), ...(term.tags || [])]) {
    const w = String(r).toLowerCase().replace(/[^a-z0-9]/g, '');
    if (w.length >= 3 && !STOP.has(w) && !BROAD.has(w)) toks.add(w);
  }
  return toks;
}
// A term identifies a capability namespace when a token equals it, or either is the other with
// a trailing plural, or either starts the other (deploy/deployment, gate/gates).
function namesNamespace(toks, ns) {
  for (const t of toks) {
    if (t === ns || t + 's' === ns || t === ns + 's') return true;
    if (t.length >= 4 && (ns.startsWith(t) || t.startsWith(ns))) return true;
  }
  return false;
}
function backendFor(term) {
  const toks = idTokens(term);
  const matched = capList.filter((c) => namesNamespace(toks, c.id.split('.')[0].toLowerCase()));
  matched.sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  const capabilities = matched.slice(0, 6).map((c) => ({
    id: c.id,
    mcp: c.mcp,
    http: c.http,
    title: c.title,
    route: capRoute.get(c.id),
  }));
  return { capabilities, surfaces: universalSurfaces };
}

// ===== backlinks and neighbourhood =====
// term -> set of {kind:'term'|'chapter', slug} that mention it
const back = new Map(); // slug -> array of refs
const addBack = (slug, ref) => { if (!back.has(slug)) back.set(slug, []); if (!back.get(slug).some((r) => r.slug === ref.slug && r.kind === ref.kind)) back.get(slug).push(ref); };
for (const t of snap.terms) {
  const refs = new Set([...(t.related || [])]);
  for (const f of ['body', 'how', 'here', 'perex', 'pitfalls', 'evidence']) for (const s of mentions(t[f] && t[f].en)) refs.add(s);
  for (const s of refs) if (termSet.has(s) && s !== t.slug) addBack(s, { kind: 'term', slug: t.slug, title: t.title.en });
}
for (const c of snap.chapters) {
  const refs = new Set([...(c.related || [])]);
  const scan = JSON.stringify(c.blocks);
  for (const s of mentions(scan)) refs.add(s);
  for (const s of refs) if (termSet.has(s)) addBack(s, { kind: 'chapter', slug: c.slug, title: c.title.en });
}

// a per-term neighbourhood graph for partials/graph.html
function neighbourhood(term) {
  const nodes = new Map();
  const edges = [];
  const push = (id, label, kind, route, summary) => { if (!nodes.has(id)) nodes.set(id, { id, label, kind, route, summary }); };
  push(term.slug, term.title.en, 'term', termRoute(term.slug), term.summary.en);
  for (const rs of term.related || []) {
    const rt = byTerm.get(rs); if (!rt) continue;
    push(rs, rt.title.en, 'term', termRoute(rs), rt.summary.en);
    edges.push({ source: term.slug, target: rs, kind: 'relates' });
  }
  for (const ref of back.get(term.slug) || []) {
    if (ref.kind === 'term') {
      const rt = byTerm.get(ref.slug); if (!rt) continue;
      push(ref.slug, rt.title.en, 'term', termRoute(ref.slug), rt.summary.en);
      if (!edges.some((e) => e.source === ref.slug && e.target === term.slug)) edges.push({ source: ref.slug, target: term.slug, kind: 'relates' });
    } else {
      push('ch-' + ref.slug, ref.title, 'chapter', chapterRoute(ref.slug), null);
      edges.push({ source: 'ch-' + ref.slug, target: term.slug, kind: 'teaches' });
    }
  }
  return { source: 'MJ-TR-0257 · ' + term.slug, edge_kinds: { relates: 'related technology', teaches: 'a chapter that teaches it' }, nodes: [...nodes.values()], edges };
}
const byTerm = new Map(snap.terms.map((t) => [t.slug, t]));

// ===== tags index =====
const tagMap = new Map(); // tag -> [slug]
for (const t of snap.terms) for (const tg of t.tags || []) { if (!tagMap.has(tg)) tagMap.set(tg, []); tagMap.get(tg).push(t.slug); }
const tags = [...tagMap.entries()].sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)).map(([name, slugs]) => ({ name, slug: slug(name), count: slugs.length, terms: slugs }));

// ===== GLOSSARY json + pages =====
const groupOrder = Object.keys(snap.groups);
const termsOut = snap.terms.map((t, i) => ({
  slug: t.slug,
  group: t.group,
  group_label: (snap.groups[t.group] || { en: t.group }).en,
  icon: t.icon,
  title: t.title,
  summary: t.summary,
  perex: t.perex,
  tags: t.tags,
  body: { en: rewrite(t.body.en), cs: rewrite(t.body.cs) },
  how: t.how ? { en: rewrite(t.how.en), cs: rewrite(t.how.cs) } : null,
  here: t.here ? { en: rewrite(t.here.en), cs: rewrite(t.here.cs) } : null,
  pitfalls: t.pitfalls ? { en: rewrite(t.pitfalls.en), cs: rewrite(t.pitfalls.cs) } : null,
  evidence: t.evidence ? { en: rewrite(t.evidence.en), cs: rewrite(t.evidence.cs) } : null,
  related: (t.related || []).filter((s) => termSet.has(s)).map((s) => ({ slug: s, title: byTerm.get(s).title.en, summary: byTerm.get(s).summary.en })),
  backlinks: (back.get(t.slug) || []).map((r) => ({ ...r, route: r.kind === 'term' ? termRoute(r.slug) : chapterRoute(r.slug) })),
  graph: neighbourhood(t),
  backend: backendFor(t),
  tag_routes: (t.tags || []).map((tg) => ({ name: tg, route: tagRoute(tg) })),
}));
const glossaryIndex = {}; termsOut.forEach((t, i) => (glossaryIndex[t.slug] = i));
plan('site/data/generated/glossary.json', J({
  schema: 'glossary/v1',
  paper: snap.paper,
  groups: snap.groups,
  group_order: groupOrder,
  terms: termsOut,
  index: glossaryIndex,
  tags,
}));

// A declarative figure (React Flow nodes/edges in the paper) rendered through the site's one
// graph viewer (partials/graph.html / Cytoscape): nodes keep their position and link, edges
// keep their direction and label. The polished ELK-laid-out flow look is issue I5186.
function flowToGraph(id, flow) {
  if (!flow) return null;
  const edgeKinds = {};
  const nodes = (flow.nodes || []).map((n) => {
    const route = n.go && termSet.has(n.go) ? termRoute(n.go) : null;
    return { id: n.id, label: (n.t && n.t.en) || n.id, summary: n.s ? n.s.en : null, kind: n.tone || 'step', route, x: n.x, y: n.y };
  });
  const edges = (flow.edges || []).map((e) => {
    const kind = e.l ? e.l.en : (e.tone || 'flow');
    edgeKinds[kind] = e.l ? 'a labelled step' : 'a step';
    return { source: e.s, target: e.t, kind, label: e.l ? e.l.en : '' };
  });
  if (!Object.keys(edgeKinds).length) edgeKinds.flow = 'a step';
  return { source: 'MJ-TR-0257 · figure ' + id, edge_kinds: edgeKinds, nodes, edges };
}

// ===== ACADEMY json + pages =====
const chaptersOut = snap.chapters.map((c) => {
  const relTerms = (c.related || []).filter((s) => termSet.has(s)).map((s) => ({ slug: s, title: byTerm.get(s).title.en, summary: byTerm.get(s).summary.en, route: termRoute(s) }));
  // backend for a chapter = union of the backend of the terms it teaches
  const capSeen = new Map();
  for (const rt of relTerms) for (const cap of backendFor(byTerm.get(rt.slug)).capabilities) if (!capSeen.has(cap.id)) capSeen.set(cap.id, cap);
  const blocks = JSON.parse(rewrite(JSON.stringify(c.blocks)));
  return {
    slug: c.slug, order: c.order, eyebrow: c.eyebrow, title: c.title, lead: c.lead,
    route: chapterRoute(c.slug),
    related: relTerms,
    blocks,
    figures: (c.blocks || []).filter((b) => b.flow).map((b) => ({ id: b.flow, caption: b.cap || null, graph: flowToGraph(b.flow, snap.flows[b.flow]) })),
    backend: { capabilities: [...capSeen.values()].slice(0, 8), surfaces: universalSurfaces },
  };
});
const academyIndex = {}; chaptersOut.forEach((c, i) => (academyIndex[c.slug] = i));
// neighbourhood graph of the whole course (chapters -> terms)
const courseNodes = new Map(); const courseEdges = [];
for (const c of chaptersOut) {
  courseNodes.set('ch-' + c.slug, { id: 'ch-' + c.slug, label: c.title.en, kind: 'chapter', route: c.route, summary: c.lead.en });
  for (const rt of c.related) { courseNodes.set(rt.slug, { id: rt.slug, label: rt.title, kind: 'term', route: rt.route, summary: rt.summary }); courseEdges.push({ source: 'ch-' + c.slug, target: rt.slug, kind: 'teaches' }); }
}
plan('site/data/generated/academy.json', J({
  schema: 'academy/v1',
  paper: snap.paper,
  chapters: chaptersOut,
  index: academyIndex,
  flows: snap.flows,
  tables: snap.tables,
  graph: { source: 'MJ-TR-0257 · course', edge_kinds: { teaches: 'a chapter teaches a technology' }, nodes: [...courseNodes.values()], edges: courseEdges },
}));

// ===== BLOG json + pages =====
// posts live as markdown + front-matter under site/data/academy/blog/*.md (derived listing)
const BLOGSRC = 'site/data/academy/blog';
mkdirSync(R(ROOT, BLOGSRC), { recursive: true });
const posts = [];
const blogFiles = existsSync(R(ROOT, BLOGSRC)) ? readdirSync(R(ROOT, BLOGSRC)).filter((f) => f.endsWith('.md')) : [];
for (const f of blogFiles) {
  const txt = read(join(BLOGSRC, f));
  const m = txt.match(/^---\n([\s\S]*?)\n---\n([\s\S]*)$/);
  if (!m) continue;
  const fm = {}; for (const line of m[1].split('\n')) { const mm = line.match(/^(\w+):\s*(.*)$/); if (mm) fm[mm[1]] = mm[2]; }
  const s = f.replace(/\.md$/, '');
  posts.push({
    slug: s, route: postRoute(s),
    title: fm.title || s, date: fm.date || '', perex: fm.perex || '',
    tags: (fm.tags || '').split(',').map((x) => x.trim()).filter(Boolean),
    related: (fm.related || '').split(',').map((x) => x.trim()).filter(Boolean),
    body: m[2].trim(),
  });
}
posts.sort((a, b) => { const x = b.date || '', y = a.date || ''; return x < y ? -1 : x > y ? 1 : 0; });
const blogTags = {};
for (const p of posts) for (const tg of p.tags) { blogTags[tg] = (blogTags[tg] || 0) + 1; }
plan('site/data/generated/blog.json', J({ schema: 'blog/v1', posts, tags: Object.entries(blogTags).map(([name, count]) => ({ name, count })) }));

// ===== content pages =====
const fm = (obj) => '+++\n' + Object.entries(obj).map(([k, v]) => {
  if (k === 'extra') return `[extra]\n` + Object.entries(v).map(([ek, ev]) => `${ek} = ${JSON.stringify(ev)}`).join('\n');
  return `${k} = ${JSON.stringify(v)}`;
}).join('\n') + '\n+++\n';

// academy section + chapters
plan('site/content/academy/_index.md', fm({
  title: 'Academy', description: 'A course on the Majordomus edge fabric (MJ-TR-0257): one page per chapter, each paper-quality, with figures, a relationship graph and links to the live backend. Derived from the paper.',
  sort_by: 'weight', template: 'academy-section.html', page_template: 'academy-chapter.html', weight: 24,
}));
for (const c of chaptersOut) {
  plan(`site/content/academy/${c.slug}.md`, fm({
    title: c.title.en, description: c.lead.en, weight: c.order,
    extra: { slug: c.slug, lang: 'en', kind: 'chapter' },
  }));
}

// glossary section + terms
plan('site/content/glossary/_index.md', fm({
  title: 'Glossary', description: 'Every technology of the Majordomus edge fabric as its own page: a perex, how it works, its role here, pitfalls, evidence, a relationship graph, backlinks, tags and links to the live backend. Derived from the MJ-TR-0257 paper.',
  sort_by: 'weight', template: 'glossary-section.html', page_template: 'term.html', weight: 25,
}));
termsOut.forEach((t, i) => {
  plan(`site/content/glossary/${t.slug}.md`, fm({
    title: t.title.en, description: (t.perex && t.perex.en) || t.summary.en, weight: i + 1,
    extra: { slug: t.slug, lang: 'en', kind: 'term' },
  }));
});
// tag subsection + per-tag pages
plan('site/content/glossary/tag/_index.md', fm({
  title: 'Tags', description: 'The glossary by tag. Each tag gathers the technologies filed under it.',
  template: 'glossary-tags.html', page_template: 'glossary-tag.html', sort_by: 'title', weight: 1,
  extra: { noindex: true },
}));
for (const tg of tags) {
  plan(`site/content/glossary/tag/${tg.slug}.md`, fm({
    title: tg.name, description: `Technologies tagged “${tg.name}” in the Majordomus edge-fabric glossary.`,
    extra: { slug: tg.slug, tag: tg.name, lang: 'en', kind: 'tag' },
  }));
}

// blog section + posts
plan('site/content/blog/_index.md', fm({
  title: 'Blog', description: 'Notes from building Majordomus: dated, tagged and interlinked, derived from the repository.',
  sort_by: 'date', template: 'blog-section.html', page_template: 'blog-post.html', weight: 26,
}));
for (const p of posts) {
  plan(`site/content/blog/${p.slug}.md`, fm({
    title: p.title, description: p.perex, date: p.date,
    extra: { slug: p.slug, lang: 'en', kind: 'post', tags: p.tags },
  }) + '\n' + p.body + '\n');
}

// ===== write or check =====
// map a repo-relative planned path to its destination under DATADIR / CONTENTDIR
function resolveOut(p) {
  if (p.startsWith('site/data/generated/')) return R(DATADIR, p.slice('site/data/generated/'.length));
  if (p.startsWith('site/content/')) return R(CONTENTDIR, p.slice('site/content/'.length));
  return R(ROOT, p);
}
// clean any derived content pages that are no longer planned (a removed term/chapter/post)
function reconcileDir(rel, keep) {
  const abs = R(CONTENTDIR, rel);
  if (!existsSync(abs)) return;
  for (const d of readdirSync(abs, { withFileTypes: true })) {
    if (!d.isFile() || !d.name.endsWith('.md')) continue;
    const planned = `site/content/${rel}/${d.name}`;
    if (!keep.has(planned)) rmSync(R(abs, d.name));
  }
}

if (CHECK) {
  let stale = 0;
  for (const [p, s] of outputs) {
    const dst = resolveOut(p);
    const cur = existsSync(dst) ? readFileSync(dst, 'utf8') : null;
    if (cur !== s) { console.error(`academy --check: stale ${p}`); stale++; }
  }
  if (stale) process.exit(10);
  console.log('academy: all derived outputs in sync');
  process.exit(0);
}

for (const [p, s] of outputs) {
  const dst = resolveOut(p);
  mkdirSync(dirname(dst), { recursive: true });
  writeFileSync(dst, s);
}
// reconcile stale per-page files (only meaningful when writing into the committed tree)
const keep = new Set([...outputs.keys()]);
reconcileDir('academy', keep);
reconcileDir('glossary', keep);
reconcileDir('glossary/tag', keep);
reconcileDir('blog', keep);
console.log(`academy: wrote ${outputs.size} files into ${DATADIR === R(ROOT, 'site/data/generated') ? 'site/data/generated + site/content' : DATADIR} — ${chaptersOut.length} chapters, ${termsOut.length} terms, ${tags.length} tags, ${posts.length} posts`);
