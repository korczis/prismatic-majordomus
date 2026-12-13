/* Writes the whole paper as JSON for other surfaces (the site's Academy, Blog and Glossary):
   every chapter and term with its strings in English and Czech, typeset, plus the figures and
   the derived links. Output: tmp/papers/mj-tr-0257/paper.json. */
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { loadPaper, csPath, ROOT } from './load.mjs';
import { typeset } from './typo.mjs';
const P = loadPaper();
const CS = JSON.parse(readFileSync(csPath(), 'utf8'));
const bi = (v) => (v && typeof v === 'object' && typeof v.en === 'string' && Object.keys(v).length === 1)
  ? { en: typeset(v.en, 'en'), cs: v.en in CS ? typeset(CS[v.en], 'cs') : null } : v;
const deep = (v) => Array.isArray(v) ? v.map(deep) : (v && typeof v === 'object') ? (('en' in v && Object.keys(v).length === 1) ? bi(v) : Object.fromEntries(Object.entries(v).map(([k, x]) => [k, deep(x)]))) : v;
const OUT = process.env.PAPER_OUT || ROOT + 'tmp/papers/mj-tr-0257/';
mkdirSync(OUT, { recursive: true });
const doc = { schema: 'paper/v1', id: 'mj-tr-0257', terms: deep(P.TERMS), chapters: deep(P.CHAPTERS.slice().sort((x, y) => x.ord - y.ord)), flows: deep(P.FLOWS), groups: deep(P.GROUPS), parts: deep(P.PARTS) };
writeFileSync(OUT + 'paper.json', JSON.stringify(doc, null, 1));
console.log(OUT + 'paper.json', Object.keys(doc.terms).length, 'terms', doc.chapters.length, 'chapters');
