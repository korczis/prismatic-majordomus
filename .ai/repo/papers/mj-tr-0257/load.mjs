/* Loads the paper's data in Node exactly as the page does: core.js, then content/*.js in name
   order, in one context. Used by build.mjs (typesetting, translation coverage) and export.mjs. */
import { readFileSync, readdirSync } from 'node:fs';
import vm from 'node:vm';
const D = new URL('.', import.meta.url).pathname;
export const ROOT = process.env.PAPER_ROOT || D + '../../../../';
export const contentFiles = () => readdirSync(D + 'src/content').filter((f) => f.endsWith('.js')).sort().map((f) => D + 'src/content/' + f);
export const dataSource = () => [D + 'src/core.js', ...contentFiles()].map((f) => `/* ${f.slice(D.length)} */\n` + readFileSync(f, 'utf8')).join('\n');
export function loadPaper() {
  const strings = new Set();
  const ctx = vm.createContext({ console });
  vm.runInContext(dataSource() + `\n;globalThis.__P = { TERMS, CHAPTERS, FLOWS, GROUPS, PARTS, UI,
    ACCEPT: typeof ACCEPT === 'undefined' ? [] : ACCEPT, PLAN: typeof PLAN === 'undefined' ? [] : PLAN,
    EVAL: typeof EVAL === "undefined" ? [] : EVAL, HATS: typeof HATS === "undefined" ? {} : HATS, MUI: typeof MUI === "undefined" ? {} : MUI, ABOUT: typeof ABOUT === "undefined" ? {} : ABOUT };`, ctx);
  const P = ctx.__P;
  /* every reader-visible string is an { en } object made by L(); collect them by walking the data */
  const walk = (v, seen = new Set()) => {
    if (!v || typeof v !== 'object' || seen.has(v)) return; seen.add(v);
    if (typeof v.en === 'string' && Object.keys(v).length === 1) { strings.add(v.en); return; }
    for (const k of Object.keys(v)) walk(v[k], seen);
  };
  walk(P);
  return { ...P, strings };
}
export const csPath = () => process.env.PAPER_CS || ROOT + 'site/i18n/cs/papers/mj-tr-0257.json';
