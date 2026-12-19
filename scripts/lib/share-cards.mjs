// share-cards: every route of the built site gets a photo of its own for a shared link. The photo is
// a generated scene of share/design/brand/scenes with one blank card, and the page's own name is printed on
// that surface: nothing is typed per page, so a page added anywhere has its photo at the next build.
// Rule: project.every-page-carries-its-share-contract. Issue: I4870.
//
//   node scripts/lib/share-cards.mjs <public dir> <scenes dir> [--cache <dir>] [--published <ref>]
//
// It runs after the language pass, on finished pages: the words are the page's og:title and the title
// of its section's page, both already in the page's language. The scene follows the section, the
// variant the route. A photo is named by what is on it (words, scene, fonts, RENDERER), never by the
// commit, so an unrelated change moves no address, and a photo the cache holds or the published branch
// <ref> serves is not drawn again.
//
// Exit 0 with one summary line; 2 on a usage error; 10 when the photos together pass the budget that
// keeps the site under GitHub Pages' limit; 12 without a browser.

import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, statSync,
  writeFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './browser.mjs';

export const RENDERER = 1; // raised by a change that draws the same words differently
export const SIZE = { width: 1200, height: 630 }; // the size Facebook, LinkedIn and X show uncropped
// a page search engines are told to skip is shared rarely: the smallest size Facebook still shows as
// a large preview, so that thousands of plan and session records leave room for the rest
export const SMALL = { width: 600, height: 315 };
export const QUALITY = 30; // the print stays sharp; a higher one costs megabytes nobody sees
export const BUDGET = 170 * 1024 * 1024; // the site has 1 GB in all, and its pages take most of it
const SHEET = 1100; // the printed sheet's own width; its height follows the surface's proportions
const PAGES = 4;

const unescapeHtml = (s) => s.replace(/&quot;/g, '"').replace(/&#x27;|&#39;/g, "'")
  .replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');
const escapeHtml = (s) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;')
  .replace(/>/g, '&gt;');
const sha = (...parts) => parts.reduce((h, p) => h.update(p).update('\0'), createHash('sha256'))
  .digest('hex');
const meta = (head, key) => {
  const found = new RegExp(`<meta (?:property|name)="${key}" content="([^"]*)"`).exec(head);
  return found ? unescapeHtml(found[1]) : '';
};

/** A page's name as its photo shows it: its shared title without the site's own name, and without the
 * identifier its address already says when the title starts with it ("a-long-slug — What it is"). */
export function nameOf(head, route = '') {
  const said = siteless(head);
  const slug = route.split('/').at(-1);
  return slug.includes('-') && said.startsWith(`${slug} — `) ? said.slice(slug.length + 3) : said;
}

function siteless(head) {
  const site = meta(head, 'og:site_name');
  const title = meta(head, 'og:title');
  const end = ` — ${site}`;
  const start = `${site} — `;
  if (site && title.endsWith(end)) return title.slice(0, -end.length);
  return site && title.startsWith(start) ? title.slice(start.length) : title;
}

/** Every page with a share image: its route, language, section and the words its photo shows. */
export function pagesOf(pub, languages) {
  const pages = [];
  for (const file of readdirSync(pub, { recursive: true }).filter((f) => f.endsWith('.html')).sort()) {
    const html = readFileSync(join(pub, file), 'utf8');
    const head = html.slice(0, html.indexOf('</head>'));
    const image = meta(head, 'og:image');
    if (!image) continue;
    const parts = dirname(file).split('/').filter((p) => p !== '.');
    const lang = languages.includes(parts[0]) ? parts.shift() : '';
    const route = parts.join('/');
    pages.push({ file, lang, area: parts[0] ?? '', route, image, name: nameOf(head, route), site:
      meta(head, 'og:site_name'), small: /<meta name="robots" content="[^"]*noindex/.test(head) });
  }
  const names = new Map(pages.map((p) => [`${p.lang}|${p.route}`, p.name]));
  for (const page of pages) {
    const section = page.route !== page.area && names.get(`${page.lang}|${page.area}`);
    page.section = section || page.site;
  }
  return pages;
}

/** The scene of a page: one made for its section, else one made for any; which one, by its route. */
export function sceneOf(page, scenes) {
  const ids = Object.keys(scenes).sort();
  const own = ids.filter((id) => scenes[id].areas.includes(page.area));
  const from = own.length ? own : ids.filter((id) => scenes[id].areas.includes('*'));
  return from[parseInt(sha(page.route).slice(0, 8), 16) % from.length];
}

/** The projective map of a w by h sheet onto four points (clockwise from top left), for CSS. */
export function matrix([a, b, c, d], w, h) {
  const rows = [[0, 0, a], [w, 0, b], [w, h, c], [0, h, d]].flatMap(([x, y, [u, v]]) => [
    [x, y, 1, 0, 0, 0, -u * x, -u * y, u], [0, 0, 0, x, y, 1, -v * x, -v * y, v]]);
  for (let i = 0; i < 8; i += 1) {
    let pivot = i;
    for (let r = i; r < 8; r += 1) if (Math.abs(rows[r][i]) > Math.abs(rows[pivot][i])) pivot = r;
    [rows[i], rows[pivot]] = [rows[pivot], rows[i]];
    for (let r = 0; r < 8; r += 1) {
      if (r === i) continue;
      const f = rows[r][i] / rows[i][i];
      for (let k = i; k < 9; k += 1) rows[r][k] -= f * rows[i][k];
    }
  }
  const m = rows.map((row, i) => row[8] / row[i]);
  return [m[0], m[3], 0, m[6], m[1], m[4], 0, m[7], 0, 0, 1, 0, m[2], m[5], 0, 1];
}

/** The room the name gets on a sheet: clear of the hands and the stand that cover a part of the card. */
export function roomOf({ bottom = 0, left = 0, right = 0 } = {}, height) {
  const side = (share) => Math.max(46, Math.round(share * SHEET) + 18 - 48);
  return { bottom: Math.max(34, Math.round(bottom * height) + 14), left: side(left), right: side(right) };
}

/** The scenes with the bytes of their photos, and the fonts as the style sheet that loads them. */
export function library(dir) {
  const scenes = JSON.parse(readFileSync(join(dir, 'scenes.json'), 'utf8'));
  for (const [id, scene] of Object.entries(scenes)) {
    const bytes = readFileSync(join(dir, `${id}.jpg`));
    const [a, b, , d] = scene.surface;
    const far = (p, q) => Math.hypot(p[0] - q[0], p[1] - q[1]);
    Object.assign(scene, { sha: sha(bytes, JSON.stringify([scene.surface, scene.covered]), scene.ink),
      url: `data:image/jpeg;base64,${bytes.toString('base64')}`,
      height: Math.round((SHEET * far(a, d)) / far(a, b)) });
  }
  const fonts = readdirSync(join(dir, 'fonts')).filter((f) => f.endsWith('.woff2')).sort()
    .map((f) => [f, readFileSync(join(dir, 'fonts', f))]);
  const css = fonts.map(([f, bytes]) => `@font-face{font-family:card;src:url(data:font/woff2;base64,${
    bytes.toString('base64')})${f.includes('-ext-') ? ';unicode-range:U+0100-02FF,U+1E00-1EFF' : ''}}`).join('');
  return { scenes, css, fonts: sha(...fonts.map(([, bytes]) => bytes)) };
}

const STYLE = `*{box-sizing:border-box}html,body{margin:0;overflow:hidden}
#photo{position:absolute;width:1200px;height:630px;transform-origin:0 0;background-size:100% 100%}
#sheet{position:absolute;left:0;top:0;width:${SHEET}px;transform-origin:0 0;padding:34px 48px;display:flex;
flex-direction:column;font-family:card;filter:blur(.35px);mix-blend-mode:multiply;color:#1d2433}
#sheet.light{mix-blend-mode:screen;color:#f3ead6}
#over{display:flex;justify-content:space-between;gap:32px;font-size:31px;line-height:1.2;color:#8a2c1d;
padding-bottom:13px;border-bottom:3px solid}
.light #over{color:#e0b878}#over span{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
#over span+span{flex:none}#room{flex:1;min-height:0;display:flex;align-items:center}
#name{line-height:1.1;text-wrap:balance}#name.id{white-space:nowrap}
#name.any{white-space:normal;overflow-wrap:anywhere}`;
const SHELL = '<div id=photo><div id=sheet><div id=over><span></span><span></span></div>'
  + '<div id=room><div id=name></div></div></div></div>';

// Runs in the page: puts one photo on it and returns whether the whole name is readable. A name that
// does not fit at the smallest readable size ends at a word with an ellipsis; it never leaves its sheet.
/* node:coverage disable */
function compose(job) {
  const at = (id) => document.getElementById(id);
  at('photo').style.backgroundImage = `url(${job.url})`;
  at('photo').style.transform = `scale(${job.scale})`;
  const sheet = at('sheet');
  sheet.className = job.ink;
  sheet.style.height = `${job.height}px`;
  sheet.style.transform = `matrix3d(${job.matrix})`;
  const [section, host] = at('over').children;
  section.textContent = job.section;
  host.textContent = job.host;
  const name = at('name');
  const room = at('room');
  sheet.style.paddingBottom = `${job.room.bottom}px`;
  room.style.padding = `0 ${job.room.right}px 0 ${job.room.left}px`;
  const width = room.clientWidth - job.room.left - job.room.right;
  const fits = () => name.offsetHeight <= room.clientHeight - 8 && name.scrollWidth <= width;
  name.textContent = job.name;
  // an identifier stays on one line and a word stays whole; only what fits no other way breaks anywhere
  for (const how of [job.name.includes(' ') ? '' : 'id', 'any']) {
    name.className = how;
    let size = 118;
    for (name.style.fontSize = `${size}px`; !fits() && size > 46; name.style.fontSize = `${size}px`) size -= 4;
    if (fits()) break;
  }
  const whole = fits();
  for (const words = job.name.split(' '); !fits() && words.length > 1;) {
    words.pop();
    name.textContent = `${words.join(' ').replace(/[\s,;:—-]+$/, '')}…`;
  }
  return { whole, inside: fits() };
}
/* node:coverage enable */

/** Takes the photos of `jobs` that the published branch `ref` already serves, since a photo's name is
 * what is on it, and returns the jobs it does not serve. A clone without them asks for all at once. */
export function reuse(jobs, ref, repo) {
  const git = (args, input) => spawnSync('git', ['-C', repo, ...args], { input, maxBuffer: 2 ** 30 });
  const served = new Map(git(['ls-tree', '-r', ref, '--', 'images/share']).stdout.toString().split('\n')
    .filter(Boolean).map((line) => [line.split('/').at(-1), line.split(/\s+/)[2]]));
  const oid = (job) => served.get(basename(job.to));
  const here = jobs.filter(oid);
  if (!here.length) return jobs;
  const wanted = here.map((job) => `${oid(job)}\n`).join('');
  const remote = ref.split('/')[0];
  if (git(['config', `remote.${remote}.promisor`]).status === 0) {
    git(['-c', 'fetch.negotiationAlgorithm=noop', 'fetch', '--quiet', '--no-tags', '--no-write-fetch-head',
      '--recurse-submodules=no', '--filter=blob:none', '--stdin', remote], wanted);
  }
  const bytes = git(['cat-file', '--batch'], wanted).stdout;
  const taken = new Set();
  for (let at = 0, i = 0; at < bytes.length; i += 1) {
    const end = bytes.indexOf(10, at);
    const [, type, size] = bytes.toString('utf8', at, end).split(' ');
    at = end + 1;
    if (type !== 'blob') continue;
    writeFileSync(here[i].to, bytes.subarray(at, at + Number(size)));
    taken.add(here[i]);
    at += Number(size) + 1;
  }
  return jobs.filter((job) => !taken.has(job));
}

/** Draws the photos `jobs` lists into files, on a few pages of one browser. */
async function draw(jobs, lib, start) {
  const browser = await start();
  if (!browser) return null;
  const cut = [];
  try {
    // a page keeps one size for good: a photo taken just after a resize can show the size before it
    const queues = Object.values(Object.groupBy(jobs, (job) => job.size.width));
    const pages = queues.flatMap((queue) => Array.from(
      { length: Math.min(Math.ceil(PAGES / queues.length), queue.length) }, () => queue));
    await Promise.all(pages.map(async (queue) => {
      const page = await browser.newPage({ viewport: queue[0].size });
      await page.setContent(`<style>${lib.css}${STYLE}</style>${SHELL}`);
      // a name measured before its letters have loaded would be measured in other letters
      const loaded = await page.evaluate(() => document.fonts.load('46px card', 'Aě').then((f) => f.length));
      if (loaded < 2) throw new Error(`the photo's font did not load (${loaded} of 2 parts)`);
      for (let job = queue.shift(); job; job = queue.shift()) {
        const scene = lib.scenes[job.scene];
        const said = await page.evaluate(compose, { url: scene.url, ink: scene.ink, height: scene.height,
          room: roomOf(scene.covered, scene.height),
          matrix: matrix(scene.surface, SHEET, scene.height), scale: job.size.width / SIZE.width,
          section: job.section, host: job.host, name: job.name });
        if (!said.inside) throw new Error(`"${job.name}" does not stay on the surface of ${job.scene}`);
        if (!said.whole) cut.push(job.name);
        writeFileSync(job.to, await page.screenshot({ type: 'jpeg', quality: QUALITY }));
      }
    }));
  } finally {
    await browser.close();
  }
  return cut;
}

/** Gives every page of `pub` its photo and names it in the page's head. */
export async function build(pub, dir, { cache = '', languages = [], budget = BUDGET,
  start = launch, published = '', repo = '.' } = {}) {
  const lib = library(dir);
  const pages = pagesOf(pub, languages);
  const jobs = new Map();
  mkdirSync(join(pub, 'images/share'), { recursive: true });
  if (cache) mkdirSync(cache, { recursive: true });
  for (const page of pages) {
    const scene = sceneOf(page, lib.scenes);
    const size = page.small ? SMALL : SIZE;
    const host = new URL(page.image).host;
    const id = sha(String(RENDERER), String(QUALITY), lib.fonts, lib.scenes[scene].sha, String(size.width),
      host, page.route, page.section, page.name).slice(0, 20);
    Object.assign(page, { size, scene, photo: `images/share/${id}.jpg` });
    jobs.set(id, { scene, size, host, section: page.section, name: page.name,
      to: join(pub, page.photo), kept: cache ? join(cache, `${id}.jpg`) : '' });
  }
  const missing = [...jobs.values()].filter((job) => {
    if (existsSync(job.to)) return false;
    if (!job.kept || !existsSync(job.kept)) return true;
    copyFileSync(job.kept, job.to);
    return false;
  });
  const undrawn = published ? reuse(missing, published, repo) : missing;
  const cut = undrawn.length ? await draw(undrawn, lib, start) : [];
  if (!cut) return null;
  for (const job of missing) if (job.kept) copyFileSync(job.to, job.kept);
  for (const page of pages) writeFileSync(join(pub, page.file), named(page, pub, lib));
  const bytes = [...jobs.values()].reduce((sum, job) => sum + statSync(job.to).size, 0);
  return { pages: pages.length, photos: jobs.size, drawn: undrawn.length, cut, bytes, over: bytes > budget };
}

/** The page's HTML with its own photo wherever its head named the one it had before. */
function named(page, pub, lib) {
  const html = readFileSync(join(pub, page.file), 'utf8');
  const end = html.indexOf('</head>');
  const alt = escapeHtml(`${page.name}. ${lib.scenes[page.scene].alt}`);
  const value = (key, text) => [new RegExp(`(<meta (?:property|name)="${key}" content=")[^"]*`), `$1${text}`];
  let head = html.slice(0, end).replaceAll(page.image, new URL(`/${page.photo}`, page.image).href);
  for (const [was, now] of [value('og:image:type', 'image/jpeg'), value('og:image:width', page.size.width),
    value('og:image:height', page.size.height), value('og:image:alt', alt.replaceAll('$', '$$$$')),
    value('twitter:image:alt', alt.replaceAll('$', '$$$$'))]) head = head.replace(was, now);
  return head + html.slice(end);
}

export async function main(argv, log = console.log, warn = console.error, limits = {}) {
  const given = { '--cache': '', '--published': '' };
  const rest = [];
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] in given) given[argv[i]] = argv[i += 1];
    else rest.push(argv[i]);
  }
  const { '--cache': cache, '--published': published } = given;
  const [pub, dir] = rest;
  if (!pub || !dir || cache === undefined || published === undefined
    || !existsSync(pub) || !existsSync(join(dir, 'scenes.json'))) {
    warn('usage: node scripts/lib/share-cards.mjs <public dir> <scenes dir> [--cache <dir>] [--published <ref>]');
    return 2;
  }
  const declared = fileURLToPath(new URL('../../site/i18n/languages.json', import.meta.url));
  const { languages, source } = JSON.parse(readFileSync(declared, 'utf8'));
  const done = await build(pub, dir, { cache, published, repo: dir, languages: languages.filter((l) => l !== source), ...limits });
  if (!done) {
    warn('share-cards: no browser to draw the photos with');
    return 12;
  }
  const megabytes = (done.bytes / 1048576).toFixed(1);
  log(`  ${done.photos} photo(s) for ${done.pages} page(s), ${done.drawn} drawn now, ${megabytes} MB; ${
    done.cut.length} name(s) shortened to fit`);
  if (!done.over) return 0;
  warn(`share-cards: the photos take ${megabytes} MB, over their budget; the site has 1 GB in all`);
  return 10;
}

if (process.argv[1] && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  process.exitCode = await main(process.argv.slice(2));
}
