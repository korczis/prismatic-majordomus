#!/usr/bin/env node
/* academy-import.mjs — import the MJ-TR-0257 paper's declarative data tables into one
   committed, normalised snapshot the site reads. The paper's source of record is the paper
   agent's (`.ai/repo/papers/mj-tr-0257/src/{data.js,deep.js}` + the Czech translation memory
   `site/i18n/cs/papers/mj-tr-0257.json`); this importer never edits it, it only reads it and
   writes `site/data/academy/mj-tr-0257.json`. The site build (scripts/lib/academy.mjs) reads
   only that snapshot, so the published site never depends on where the paper source lives.

   Nothing here is typed twice: every chapter, term, figure and table is read from the paper.

     scripts/lib/academy-import.mjs                 regenerate the snapshot from the default src
     scripts/lib/academy-import.mjs --src DIR        read data.js/deep.js from DIR
     scripts/lib/academy-import.mjs --cs FILE        read the Czech translation memory from FILE
     scripts/lib/academy-import.mjs --check          exit 10 if the committed snapshot is stale

   Exit: 0 written (or in sync under --check) · 10 stale under --check · 12 the paper source
   could not be read. */
'use strict';
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, resolve as pathResolve } from 'node:path';
import vm from 'node:vm';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = pathResolve(HERE, '..', '..');
const argv = process.argv.slice(2);
const opt = (name, dflt) => { const i = argv.indexOf(name); return i >= 0 && argv[i + 1] ? argv[i + 1] : dflt; };
const CHECK = argv.includes('--check');

const SRC = pathResolve(ROOT, opt('--src', '.ai/repo/papers/mj-tr-0257/src'));
const CS_FILE = pathResolve(ROOT, opt('--cs', 'site/i18n/cs/papers/mj-tr-0257.json'));
const OUT = pathResolve(ROOT, 'site/data/academy/mj-tr-0257.json');

const dataPath = pathResolve(SRC, 'data.js');
const deepPath = pathResolve(SRC, 'deep.js');
if (!existsSync(dataPath) || !existsSync(deepPath)) {
  console.error(`academy-import: paper source not found under ${SRC}\n` +
    `  data.js / deep.js are the paper agent's (.ai/repo/papers/mj-tr-0257/src). ` +
    `Pass --src or land the paper source first.`);
  process.exit(12);
}

// Czech translation memory, keyed by the English string (ADR 0218). Absent -> English fallback.
let CS = {};
if (existsSync(CS_FILE)) {
  try { CS = JSON.parse(readFileSync(CS_FILE, 'utf8')); } catch { CS = {}; }
}

// Evaluate the two paper files in one VM scope. data.js defines L, a, CS-consumer and the
// tables; deep.js defines DEEP using data.js's L and a. We inject CS so L.cs resolves.
const dataJs = readFileSync(dataPath, 'utf8');
const deepJs = readFileSync(deepPath, 'utf8');
const program = [
  'const CS = __CS__;',
  dataJs,
  deepJs,
  'globalThis.__TABLES__ = { TERMS, GROUPS, FLOWS, CHAPTERS, ACCEPT, PLAN, EVAL, HATS, UI, DEEP };',
].join('\n');

const sandbox = { __CS__: CS, globalThis: null };
sandbox.globalThis = sandbox;
try {
  vm.runInNewContext(program, sandbox, { filename: 'mj-tr-0257-paper.js' });
} catch (e) {
  console.error(`academy-import: could not evaluate the paper source: ${e.message}`);
  process.exit(12);
}
const T = sandbox.__TABLES__;

// An L object is `{ en, get cs }`: keys are exactly en + cs and both resolve to strings.
const isL = (v) => v && typeof v === 'object' && !Array.isArray(v) &&
  Object.keys(v).length === 2 && 'en' in v && 'cs' in v && typeof v.en === 'string';
const r = (v) => {
  if (v === null || typeof v !== 'object') return v;
  if (isL(v)) return { en: v.en, cs: v.cs };
  if (Array.isArray(v)) return v.map(r);
  const o = {};
  for (const k of Object.keys(v)) o[k] = r(v[k]);
  return o;
};

const snapshot = {
  schema: 'academy-snapshot/v1',
  paper: {
    id: 'mj-tr-0257',
    code: 'MJ-TR-0257',
    title: r(T.UI.title),
    subtitle: r(T.UI.sub),
    abstract: r(T.UI.abstractBody),
    status: r(T.UI.status),
    source: r(T.UI.source),
    kpi: r(T.UI.kpi),
  },
  groups: r(T.GROUPS),
  terms: Object.entries(T.TERMS).map(([slug, t]) => {
    const d = T.DEEP[slug] || {};
    return {
      slug,
      group: t.group,
      icon: t.icon,
      title: r(t.t),
      summary: r(t.s),
      body: r(t.b),
      related: t.r || [],
      perex: d.perex ? r(d.perex) : null,
      tags: d.tags || [],
      how: d.how ? r(d.how) : null,
      here: d.here ? r(d.here) : null,
      pitfalls: d.pitfalls ? r(d.pitfalls) : null,
      evidence: d.evidence ? r(d.evidence) : null,
    };
  }),
  chapters: T.CHAPTERS.map((c, i) => ({
    slug: c.slug,
    order: i + 1,
    eyebrow: r(c.e),
    title: r(c.t),
    lead: r(c.lead),
    related: c.rel || [],
    blocks: r(c.blocks),
  })),
  flows: r(T.FLOWS),
  tables: {
    accept: r(T.ACCEPT),
    eval: r(T.EVAL),
    plan: r(T.PLAN),
    hats: r(T.HATS),
  },
};

const text = JSON.stringify(snapshot, null, 2) + '\n';

if (CHECK) {
  const current = existsSync(OUT) ? readFileSync(OUT, 'utf8') : '';
  if (current !== text) {
    console.error(`academy-import --check: ${OUT} is stale; run scripts/lib/academy-import.mjs`);
    process.exit(10);
  }
  console.log('academy-import: snapshot in sync');
  process.exit(0);
}

writeFileSync(OUT, text);
console.log(`academy-import: wrote ${OUT} (${snapshot.terms.length} terms, ${snapshot.chapters.length} chapters, ${Object.keys(snapshot.flows).length} figures)`);
