/* Builds the single-file artifact: Tailwind with Flowbite and Typography compiled and inlined,
   the paper's data, both languages typeset at build time, the models and the reader.
   Output goes to the repository's ignored tmp/, never beside the sources under .ai/.
   PAPER_ALLOW_MISSING=1 lets a string without Czech fall back to English (a draft); without it a
   missing translation fails the build, so the paper is bilingual or it is not built. */
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { loadPaper, dataSource, csPath, ROOT } from './load.mjs';
import { typeset } from './typo.mjs';
const D = new URL('.', import.meta.url).pathname;
const OUT = process.env.PAPER_OUT || ROOT + 'tmp/papers/mj-tr-0257/';
mkdirSync(OUT, { recursive: true });
execFileSync(D + 'node_modules/.bin/tailwindcss', ['-c', D + 'tailwind.config.cjs', '-i', D + 'src/input.css', '-o', OUT + 'dist.css', '--minify'], { stdio: ['ignore', 'ignore', 'inherit'], cwd: D });

/* The design's roles, from share/design/tokens.yaml through its generated surface.css: the light
   roles on :root as generated, the dark roles (generated for `.dark`) on a dark data-theme, on a
   dark system that the viewer did not override, and always on what is drawn dark (DARK: a figure,
   a code block, the scrim, what sits on lime). Print keeps the light roles. */
const DARK = '.fig, .code, .backdrop, .btn-lime, .step-n';
function tokens() {
  const css = readFileSync(ROOT + 'share/design/surface.css', 'utf8');
  const at = css.indexOf('  .dark {');
  const end = at < 0 ? -1 : css.indexOf('\n  }', at);
  if (end < 0) throw new Error('share/design/surface.css carries no .dark block');
  const body = css.slice(css.indexOf('{', at) + 1, end);
  const dark = `@layer base {\n  @media screen { .dark, :root[data-theme=dark], ${DARK} {${body}\n  } }\n`
    + `  @media screen and (prefers-color-scheme: dark) { :root:not([data-theme=light]) {${body}\n  } }\n}\n`;
  return css.slice(0, at) + css.slice(end + '\n  }'.length) + dark;
}

const P = loadPaper();
const CS = JSON.parse(readFileSync(csPath(), 'utf8'));
const missing = [...P.strings].filter((s) => !(s in CS));
const EN_T = {}, CS_T = {};
for (const s of P.strings) {
  const en = typeset(s, 'en'); if (en !== s) EN_T[s] = en;
  if (s in CS) CS_T[s] = typeset(CS[s], 'cs');
}
const unused = Object.keys(CS).filter((k) => !P.strings.has(k)).length;
console.log(`strings ${P.strings.size}, Czech ${P.strings.size - missing.length}, missing ${missing.length}, unused memory entries ${unused}`);
if (missing.length) {
  writeFileSync(OUT + 'missing-cs.json', JSON.stringify(Object.fromEntries(missing.map((s) => [s, ''])), null, 1));
  console.log('missing translations written to ' + OUT + 'missing-cs.json');
  if (!process.env.PAPER_ALLOW_MISSING) { console.error('FAIL: the paper is not bilingual; translate the strings above'); process.exit(1); }
}

let html = readFileSync(D + 'src/template.html', 'utf8');
const put = (mark, s) => { if (!html.includes(mark)) throw new Error('missing ' + mark); html = html.split(mark).join(s.replace(/<\/script/gi, '<\\/script')); };
const MEAS = readFileSync(D + 'data/measurements-2026-12-13.json', 'utf8');
put('/*__CSS__*/', tokens() + readFileSync(OUT + 'dist.css', 'utf8'));
put('/*__DATA__*/', dataSource() + `\nvar MEASURED = ${MEAS.trim()};\nvar BUILT = ${JSON.stringify({ at: process.env.PAPER_BUILT_AT || new Date().toISOString().slice(0, 10), commit: process.env.PAPER_COMMIT || '' })};`);
put('/*__TYPESET__*/', `var EN_T = ${JSON.stringify(EN_T)};\nvar CS_T = ${JSON.stringify(CS_T)};`);
put('/*__MODELS__*/', readFileSync(D + 'src/models.js', 'utf8'));
put('/*__APP__*/', readFileSync(D + 'src/app.js', 'utf8'));
html = html.replace(/<script data-inline-src="([^"]+)"><\/script>/g, (m, p) => '<script>' + readFileSync(D + 'node_modules/' + p, 'utf8').replace(/<\/script/gi, '<\\/script') + '</script>');
if (/data-inline-src=/.test(html)) throw new Error('an inline script was not replaced');
if (/cdn\.tailwindcss\.com/.test(html)) throw new Error('the Play CDN must not be used');
if (/fast.?flux/i.test(html)) throw new Error('a retired term is in the page');
writeFileSync(OUT + 'index.html', html);
console.log(OUT + 'index.html', html.length, 'bytes');
