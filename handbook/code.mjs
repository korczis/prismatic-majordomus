// Highlight every code block of the embedded corpus with the site's own engine.
//
// One highlighter on every surface (ADR 0166 §7): the site's code is highlighted by Zola, whose
// engine is giallo, and the executable embeds the same giallo for the Cockpit and the reports.
// The handbook renders its Markdown in the reader's browser, where neither runs, so its code
// blocks are highlighted here, at build time, by Zola itself under the site's own
// `[markdown.highlighting]` section and theme: the markup a block gets is the markup the site
// gives it, and the colours are share/design/code.css, which the edition inlines.
//
// The reader looks a block up by its language and its text, exactly as markdown-it hands them
// to its highlight hook; a block that is not found (one this extraction read differently) is
// drawn as plain text in the same frame, never by a second highlighter.
//
// Nothing is fetched and nothing is written beside the handbook: the scratch site lives in a
// temporary directory, and the result is code.b64 in the derived directory.
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gunzipSync, gzipSync } from 'node:zlib';

const ROOT = process.env.HANDBOOK_ROOT || dirname(dirname(fileURLToPath(import.meta.url)));
const OUT = process.env.HANDBOOK_DERIVED || join(ROOT, 'target', 'handbook');

// An opening fence as CommonMark reads it: up to three spaces, then three or more backticks or
// tildes, then the info string (a backtick fence's info may not hold a backtick).
const OPEN = /^( {0,3})(`{3,}|~{3,})(.*)$/;
// Zola renders a page's content as a template, so the blocks are handed to it inside one
// `{% raw %}` block, as scripts/generate-site-data hands it the site's pages; a block that
// would close that raw block itself is not handed to Zola and is drawn as plain text.
const RAW_END = /\{%-?\s*endraw\s*-?%\}/;
// A language name giallo could know; anything else is plain text, as on the site.
const LANG = /^[A-Za-z0-9_+#.-]+$/;
// One highlighted block of Zola's output; the text inside is escaped, so it holds no </pre>.
const BLOCK = /<pre class="giallo[^"]*"[^>]*>.*?<\/pre>/gs;

function stop(message) {
  process.stderr.write(`code: ${message}\n`);
  process.exit(12);
}

/** [language, content] of every fenced block, as markdown-it hands them to its hook. */
function fences(text) {
  const lines = text.split('\n');
  const found = [];
  for (let i = 0; i < lines.length; i++) {
    const m = OPEN.exec(lines[i]);
    if (!m || (m[2][0] === '`' && m[3].includes('`'))) continue;
    const close = new RegExp(`^ {0,3}${m[2][0]}{${m[2].length},}[ \\t]*$`);
    let body = '';
    for (i++; i < lines.length && !close.test(lines[i]); i++) {
      const strip = /^ */.exec(lines[i])[0].length;
      body += `${lines[i].slice(Math.min(strip, m[1].length))}\n`;
    }
    found.push([m[3].trim().split(/\s+/)[0], body]);
  }
  return found;
}

function zola(work) {
  try {
    execFileSync('zola', ['build', '--force', '--output-dir', join(work, 'out')], { cwd: work, stdio: 'pipe' });
  } catch (e) {
    if (e.code === 'ENOENT') stop("zola is required; the handbook's code is highlighted by the site's engine");
    stop(`zola could not highlight the corpus\n${String(e.stderr).slice(-2000)}`);
  }
}

const texts = JSON.parse(gunzipSync(Buffer.from(readFileSync(join(OUT, 'corpus.b64'), 'utf8'), 'base64')));
const blocks = new Map();
let plain = 0;
for (const [lang, content] of texts.flatMap(fences)) {
  if (lang === 'mermaid') continue;
  if (RAW_END.test(content)) plain++;
  else blocks.set(`${lang}\0${content}`, [lang, content]);
}
const keys = [...blocks.keys()].sort();

// the site's `[markdown.highlighting]` table, verbatim
const section = /^\[markdown\.highlighting\]\n(?:(?!\[).*\n)*/m.exec(readFileSync(join(ROOT, 'site', 'config.toml'), 'utf8'));
if (!section) stop('site/config.toml has no [markdown.highlighting] section');

const work = mkdtempSync(join(tmpdir(), 'mj-handbook-code.'));
let rendered;
try {
  for (const [, theme] of section[0].matchAll(/"([^"]+\.json)"/g)) {
    mkdirSync(dirname(join(work, theme)), { recursive: true });
    copyFileSync(join(ROOT, 'site', theme), join(work, theme));
  }
  mkdirSync(join(work, 'templates'));
  mkdirSync(join(work, 'content'));
  writeFileSync(join(work, 'config.toml'),
    `base_url = "https://example.invalid"\ncompile_sass = false\nbuild_search_index = false\n\n${section[0]}`);
  writeFileSync(join(work, 'templates', 'index.html'), '{{ section.content | safe }}');
  const parts = keys.map((key) => {
    const [lang, content] = blocks.get(key);
    const longest = Math.max(0, ...(content.match(/`+/g) || []).map((r) => r.length));
    const fence = '`'.repeat(Math.max(3, longest + 1));
    return `${fence}${LANG.test(lang) ? lang : ''}\n${content}${fence}\n`;
  });
  writeFileSync(join(work, 'content', '_index.md'), ['+++\n+++\n{% raw %}', ...parts, '{% endraw %}\n'].join('\n'));
  zola(work);
  rendered = readFileSync(join(work, 'out', 'index.html'), 'utf8').match(BLOCK) || [];
} finally {
  rmSync(work, { recursive: true, force: true });
}
if (rendered.length !== keys.length) stop(`${keys.length} block(s) handed to zola, ${rendered.length} highlighted`);

const blob = Buffer.from(JSON.stringify(Object.fromEntries(keys.map((k, i) => [k, rendered[i]]))));
const gz = gzipSync(blob, { level: 9 });
writeFileSync(join(OUT, 'code.b64'), gz.toString('base64'));
console.log('code', keys.length, 'block(s) highlighted by zola', 'plain', plain, 'raw', blob.length, 'gz', gz.length);
