/* The prose of record, derived. Everything below the marker in ../mj-tr-0257-fronting-a-home-origin.md
   is written from the paper's data (English, typeset), so the Markdown and the artifact can never
   say different things. `node prose.mjs` writes it; `node prose.mjs --check` exits 1 when it is
   stale (check.mjs runs that). The front-matter and the lines above the marker are kept by hand. */
import { readFileSync, writeFileSync } from 'node:fs';
import { loadPaper, ROOT } from './load.mjs';
const D = new URL('.', import.meta.url).pathname;
const FILE = ROOT + '.ai/repo/papers/mj-tr-0257-fronting-a-home-origin.md';
const MARK = '<!-- derived from .ai/repo/papers/mj-tr-0257/src by prose.mjs: edit the data, not the text below -->';
const P = loadPaper();
const E = (v) => (v && typeof v === 'object' && 'en' in v ? v.en : v || '');
const ent = (s) => s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, '&');
function md(html) {
  let s = String(html);
  s = s.replace(/<code>([\s\S]*?)<\/code>/g, (m, c) => '`' + ent(c.replace(/<[^>]+>/g, '')) + '`');
  s = s.replace(/<(strong|b)>([\s\S]*?)<\/\1>/g, '**$2**').replace(/<(em|i)>([\s\S]*?)<\/\1>/g, '*$2*');
  s = s.replace(/<a [^>]*>([\s\S]*?)<\/a>/g, '$1');
  s = s.replace(/<ol>([\s\S]*?)<\/ol>/g, (m, b) => '\n' + [...b.matchAll(/<li>([\s\S]*?)<\/li>/g)].map((x, i) => `${i + 1}. ${x[1].trim()}`).join('\n') + '\n\n');
  s = s.replace(/<ul>([\s\S]*?)<\/ul>/g, (m, b) => '\n' + [...b.matchAll(/<li>([\s\S]*?)<\/li>/g)].map((x) => `- ${x[1].trim()}`).join('\n') + '\n\n');
  s = s.replace(/<p>([\s\S]*?)<\/p>/g, '$1\n\n').replace(/<br\s*\/?>/g, '\n').replace(/<[^>]+>/g, '');
  return ent(s).replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n').trim();
}
const cell = (v) => md(E(v)).replace(/\|/g, '\\|').replace(/\n+/g, ' ');
function table(head, rows) {
  return `| ${head.map(cell).join(' | ')} |\n|${head.map(() => ' --- ').join('|')}|\n` + rows.map((r) => `| ${r.map(cell).join(' | ')} |`).join('\n');
}
const MUI = P.MUI || {};
function block(b) {
  if (b.h) return `### ${md(E(b.h))}`;
  if (b.p) return md(E(b.p));
  if (b.callout) return md(E(b.callout)).split('\n').map((l) => '> ' + l).join('\n');
  if (b.cards) return b.cards.map((k) => `- **${md(E(k.t))}**: ${md(E(k.d))}`).join('\n');
  if (b.steps) return b.steps.map((x, i) => `${i + 1}. ${md(E(x))}`).join('\n');
  if (b.flow) { const f = P.FLOWS[b.flow]; return `*Figure (${b.flow}).* ${md(E(b.cap))}` + (f && f.alt ? `\n\n> ${md(E(f.alt))}` : ''); }
  if (b.model) { const u = MUI[b.model] || {}; return `*Model: ${md(E(u.title))}.* ${md(E(u.cap))}`; }
  if (b.code) return '```text\n' + b.code + '\n```';
  if (b.table) {
    const rows = b.table.rows === 'EVAL' ? P.EVAL : b.table.rows === 'ACCEPT' ? P.ACCEPT : b.table.rows;
    return table(b.table.head, rows);
  }
  if (b.plan) return P.PLAN.map((p) => `- ${p[0]}: ${md(E(p[1]))}`).join('\n');
  if (b.terms) return b.terms.map((s) => `- ${md(E(P.TERMS[s].t))}`).join('\n');
  return '';
}
const out = [MARK, ''];
const chapters = P.CHAPTERS.slice().sort((x, y) => x.ord - y.ord);
chapters.forEach((c, i) => {
  out.push(`## ${i + 1}. ${md(E(c.t))}`, '', `*${md(E(c.lead))}*`, '');
  if (c.key && c.key.length) out.push(...c.key.map((k) => `- ${md(E(k))}`), '');
  (c.blocks || []).forEach((b) => { const x = block(b); if (x) out.push(x, ''); });
  if (c.src && c.src.length) out.push(`Sources: ${c.src.map((s) => '`' + s + '`').join(', ')}.`, '');
});
out.push('## Glossary', '');
const groups = Object.keys(P.GROUPS);
for (const g of groups) {
  const slugs = Object.keys(P.TERMS).filter((s) => P.TERMS[s].group === g);
  if (!slugs.length) continue;
  out.push(`### ${md(E(P.GROUPS[g]))}`, '');
  for (const s of slugs) {
    const t = P.TERMS[s];
    out.push(`#### ${md(E(t.t))}`, '', `*${md(E(t.perex || t.s))}*`, '');
    if (t.key && t.key.length) out.push(...t.key.map((k) => `- ${md(E(k))}`), '');
    (t.secs || []).forEach((x) => out.push(`**${md(E(x.h))}.** ` + md(E(x.b)), ''));
    if (t.src && t.src.length) out.push(`Sources: ${t.src.map((x) => '`' + x + '`').join(', ')}.`, '');
  }
}
const src = readFileSync(FILE, 'utf8');
const i = src.indexOf(MARK);
const headEnd = i >= 0 ? i : src.search(/^## 1\. /m);
const next = src.slice(0, headEnd).replace(/\s*$/, '\n\n') + out.join('\n').replace(/\n{3,}/g, '\n\n').trim() + '\n';
if (process.argv.includes('--check')) {
  if (next !== src) { console.log('FAIL prose: ' + FILE.slice(ROOT.length) + ' is stale; run node prose.mjs'); process.exit(1); }
  console.log('PASS prose: the prose of record matches the data');
} else { writeFileSync(FILE, next); console.log(FILE, next.split('\n').length, 'lines'); }
