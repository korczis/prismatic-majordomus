// The last step of a page's head (I4871, rule project.every-page-carries-its-share-contract):
// what search, link previews and a home screen read and no template can write, because it needs
// the finished page in its own language, the pages above it, or every other page's title.
//
//   node scripts/lib/page-head.mjs <public-dir> [--root <repo>] [--base <url>]
//
// For every page of the site, source and translated copy alike:
//
//   titles        <title> and og:title no longer than a preview shows, shortened by leaving out
//                 the site's name (og:site_name says it) and then at a word; never two pages
//                 with one title where their own titles, or their sections, tell them apart
//   descriptions  description, og:description and twitter:description shortened at a sentence
//                 or a word; the text the visitor reads on the page is not touched
//   JSON-LD       from the head as it is finished, so it is in the page's language and equals
//                 the Open Graph values: WebSite and SoftwareSourceCode on a homepage, and a page
//                 type with a BreadcrumbList of the pages above it everywhere else
//   og:type       article, with the dates its source record declares, where the type is one
//   identity      robots previews on an indexable page, theme-color per scheme, application-name,
//                 author, licence, web manifest and touch icon
//
// and for the site: one manifest per language, the icons drawn from share/design/brand/logo-mark.svg
// and the licence's text. Every value is read from where it is declared (project.json, design.json,
// LICENSE, the record a page is made from) and the limits and types from site/data/page-head.json.
// A date that no record declares is left out, never replaced by the build's.
//
// scripts/site-build runs it after everything else that reads or writes a page: the documentation
// index keeps the full titles and descriptions, which are what a visitor searches. Pages of a
// mount another generator writes are not the site's and are left as they are. Idempotent: what it
// writes it first removes, and two runs write the same bytes.
//
// Exit 0 written, 12 the tree or a declaration cannot be read.

import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { deflateSync } from 'node:zlib';
import { decode, foreignMounts, routeOf } from './share-check.mjs';

const chars = (s) => [...s].length;
const escapeAttr = (s) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;')
  .replace(/>/g, '&gt;');

// ------------------------------------------------------------------------------------ words

/** `text` cut at the last word that leaves room for the ellipsis within `limit` characters. */
export function cut(text, limit) {
  if (chars(text) <= limit) return text;
  const room = [...text].slice(0, limit).join('');
  const space = room.lastIndexOf(' ');
  const head = space > 0 ? room.slice(0, space) : [...room].slice(0, limit - 1).join('');
  return `${head.replace(/[\s,;:.!?\u2013\u2014(\[<"'-]+$/u, '')}\u2026`;
}

/** A summary no longer than `limit`: its whole sentences when they fill half of it, else cut. */
export function summary(text, limit) {
  if (chars(text) <= limit) return text;
  let end = 0;
  for (const m of text.matchAll(/(?<=[\p{L}\p{N})"'\u201c\u201d]{2})[.!?](?=\s+\p{Lu})/gu)) {
    if (chars(text.slice(0, m.index + 1)) <= limit) end = m.index + 1;
  }
  return end && chars(text.slice(0, end)) >= limit / 2 ? text.slice(0, end) : cut(text, limit);
}

/** A title without the site's own name at either end; one that is only the name keeps it. */
export function unbranded(title, site) {
  if (title.endsWith(` \u2014 ${site}`)) return title.slice(0, -(site.length + 3)).trim() || title;
  if (title.startsWith(`${site} \u2014 `)) return title.slice(site.length + 3).trim() || title;
  return title;
}

/** Keep the start the titles share and, after an ellipsis, the words in which they differ. */
function differing(text, others, limit) {
  const words = text.split(/\s+/);
  let at = words.length;
  for (const o of others) {
    const w = o.split(/\s+/);
    let i = 0;
    while (i < words.length && words[i] === w[i]) i += 1;
    at = Math.min(at, i);
  }
  at = Math.min(at, words.length - 1);
  const tail = cut(words.slice(at).join(' '), Math.floor(limit / 2));
  const head = cut(words.slice(0, at).join(' '), limit - chars(tail) - 1);
  return head ? `${head.replace(/\u2026$/, '')}\u2026 ${tail}` : tail;
}

/**
 * The title each page shows, as a Map from its `id`. An entry is { id, group, title, site,
 * section, slug, home }: pages of one `group` (a language) are told apart. A title that fits stays as it
 * is. One that does not loses the site's name and is cut at a word, but a homepage's, which is the
 * product sentence, is never cut. Pages that would then share a title name their section instead
 * of the site, then the words in which they differ, then, when their words are the same, the last
 * part of their address; what none of these tells apart keeps its whole title.
 */
export function titles(entries, limit) {
  const out = new Map();
  const groups = new Map();
  for (const e of entries) groups.set(e.group, [...(groups.get(e.group) ?? []), e]);
  const bare = (e) => unbranded(e.title, e.site);
  const stages = [
    (e) => (chars(e.title) <= limit ? e.title : e.home ? bare(e) : cut(bare(e), limit)),
    (e) => (e.section && !e.home
      ? `${cut(bare(e), limit - chars(e.section) - 3)} \u2014 ${e.section}` : e.title),
    (e, rest) => differing(bare(e), rest.filter((o) => o !== e).map(bare), limit),
    (e) => `${cut(bare(e), limit - chars(e.slug) - 3)} \u2014 ${e.slug}`,
    (e) => e.title,
  ];
  for (const group of groups.values()) {
    const taken = new Map();
    for (const e of group) taken.set(stages[0](e), [...(taken.get(stages[0](e)) ?? []), e]);
    for (const [title, same] of [...taken]) {
      if (same.length === 1) { out.set(same[0].id, title); continue; }
      taken.delete(title);
      for (const [i, stage] of stages.slice(1).entries()) {
        const named = same.map((e) => stage(e, same));
        const apart = new Set(named).size === same.length && !named.some((n) => taken.has(n));
        const fits = named.every((n) => chars(n) <= limit);
        if (!(apart && fits) && i < stages.length - 2) continue;
        same.forEach((e, j) => { out.set(e.id, named[j]); taken.set(named[j], [e]); });
        break;
      }
    }
  }
  return out;
}

// -------------------------------------------------------------------------- structured data

/** JSON for a <script>: nothing in a value can end the element or open a comment. */
export function scriptJson(value) {
  return JSON.stringify(value).replace(/[<>&\u2028\u2029]/g,
    (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, '0')}`);
}

/** The schema.org type of the page at `route`, its language prefix removed. */
export function typeOf(route, { children, essay }, types) {
  if (children) return types.collection;
  if (essay) return types.essay;
  const path = Object.keys(types.paths).filter((p) => route.startsWith(p))
    .sort((a, b) => b.length - a.length)[0];
  return path ? types.paths[path] : types.default;
}

/** The graph of a homepage: the site, and the source code it is about. */
export function homeGraph(page, project, site) {
  return [
    { '@type': 'WebSite', '@id': `${page.canonical}#website`, url: page.canonical,
      name: page.site, alternateName: project.short_name, description: page.description,
      inLanguage: page.lang, image: page.image },
    { '@type': 'SoftwareSourceCode', name: project.name, description: page.description,
      url: page.canonical, codeRepository: project.repository_url, license: site.license,
      programmingLanguage: site.languages, author: { '@type': 'Person', name: site.author } },
  ];
}

/** The graph of every other page: what it is, and the pages above it. */
export function pageGraph(page, site) {
  const article = site.types.articles.includes(page.type);
  return [
    { '@type': page.type, url: page.canonical, name: page.title,
      ...(article ? { headline: page.title, author: { '@type': 'Person', name: site.author } } : {}),
      description: page.description, inLanguage: page.lang, image: page.image,
      ...(page.dates.published ? { datePublished: page.dates.published } : {}),
      ...(page.dates.modified ? { dateModified: page.dates.modified } : {}),
      isPartOf: { '@type': 'WebSite', name: page.site, url: page.trail[0].url } },
    { '@type': 'BreadcrumbList', itemListElement: page.trail.map((c, i) => (
      { '@type': 'ListItem', position: i + 1, name: c.name, item: c.url })) },
  ];
}

// ------------------------------------------------------------------------- what pages are made of

/** The dates a record declares at its top level: `created_at` or `date` (when it was made) and
 *  `updated_at`. A modification that precedes the publication is a defect of the record, and is
 *  left out rather than published. */
export function recordDates(text) {
  const front = text.startsWith('---\n') ? text.slice(4, text.indexOf('\n---', 4)) : text;
  const of = (key) => new RegExp(`^${key}:\\s*["']?(\\d{4}-\\d{2}-\\d{2}(?:T[\\d:.]+(?:Z|[+-]\\d{2}:\\d{2}))?)["']?\\s*$`, 'm')
    .exec(front)?.[1];
  const published = of('created_at') ?? of('date');
  const modified = of('updated_at');
  return { published,
    modified: modified && (!published || Date.parse(modified) >= Date.parse(published)) ? modified : undefined };
}

/** Every page's content file by the route it is served at (Zola lowercases a path): the dates of
 *  the record it names as its source, and whether it has an authored translation. */
export function contentFacts(root) {
  const base = join(root, 'site', 'content');
  const facts = new Map();
  for (const name of readdirSync(base, { recursive: true }).sort()) {
    if (!name.endsWith('.md')) continue;
    const front = /^\+\+\+\n([\s\S]*?)\n\+\+\+/.exec(readFileSync(join(base, name), 'utf8'))?.[1] ?? '';
    const path = /^path\s*=\s*"([^"]*)"/m.exec(front)?.[1]
      ?? name.split('\\').join('/').replace(/(^|\/)_index\.md$/, '$1').replace(/\.md$/, '');
    const source = /^source\s*=\s*"([^"]*)"/m.exec(front)?.[1];
    const file = source && /\.(md|ya?ml)$/.test(source) ? join(root, source) : null;
    facts.set(`/${path.replace(/^\/|\/$/g, '')}/`.replace('//', '/').toLowerCase(), {
      essay: /^\[extra\.translations\]/m.test(front) && !path.includes('/'),
      dates: file && existsSync(file) ? recordDates(readFileSync(file, 'utf8')) : {} });
  }
  return facts;
}

/** The holder a licence text names: "Copyright (c) 2026 A Name". */
export function copyrightHolder(text) {
  const name = /^Copyright \(c\) [\d, -]+ (.+)$/m.exec(text)?.[1].trim();
  if (!name) throw new Error('LICENSE names no copyright holder');
  return name;
}

// ------------------------------------------------------------------------------ colours and marks

/** A colour of the design contract (#rgb, #rrggbb or oklch) as #rrggbb: a browser's chrome and a
 *  manifest read hex everywhere and oklch only in some. */
export function hex(colour) {
  const short = /^#([0-9a-f])([0-9a-f])([0-9a-f])$/i.exec(colour);
  if (short) return `#${short.slice(1).map((c) => c + c).join('')}`.toLowerCase();
  if (/^#[0-9a-f]{6}$/i.test(colour)) return colour.toLowerCase();
  const m = /^oklch\(([\d.]+)% ([\d.]+) ([\d.]+)\)$/.exec(colour);
  if (!m) throw new Error(`the design contract's colour ${colour} is neither hex nor oklch`);
  const [L, C, h] = [m[1] / 100, Number(m[2]), (m[3] * Math.PI) / 180];
  const [a, b] = [C * Math.cos(h), C * Math.sin(h)];
  const [l, n, s] = [L + 0.3963377774 * a + 0.2158037573 * b, L - 0.1055613458 * a - 0.0638541728 * b,
    L - 0.0894841775 * a - 1.291485548 * b].map((x) => x ** 3);
  return `#${[4.0767416621 * l - 3.3077115913 * n + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * n - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * n + 1.707614701 * s]
    .map((x) => (x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055))
    .map((x) => Math.round(Math.min(1, Math.max(0, x)) * 255).toString(16).padStart(2, '0')).join('')}`;
}

/** The mark's geometry: its strokes as segments and its dots, in the units of its viewBox. Only
 *  straight paths and circles are read; anything else is refused, so an icon is never drawn
 *  without a part the mark gained. */
export function markShapes(svg) {
  const box = /viewBox="0 0 ([\d.]+) ([\d.]+)"/.exec(svg);
  const stroke = /stroke-width="([\d.]+)"/.exec(svg);
  const drawn = svg.replace(/<!--[\s\S]*?-->|<title>[\s\S]*?<\/title>/g, '');
  const other = [...drawn.matchAll(/<([a-z]+)\b/gi)].map((m) => m[1])
    .find((n) => !['svg', 'g', 'path', 'circle'].includes(n));
  if (!box || !stroke || other) throw new Error(`the mark cannot be drawn: ${other ? `<${other}>` : 'no viewBox or stroke-width'}`);
  const segments = [];
  for (const [, d] of drawn.matchAll(/<path d="([^"]*)"/g)) {
    let [x, y, sx, sy] = [0, 0, 0, 0];
    const to = (nx, ny) => { segments.push([x, y, nx, ny]); [x, y] = [nx, ny]; };
    for (const [, op, args] of d.matchAll(/([a-z])([^a-z]*)/gi)) {
      const n = (args.match(/-?[\d.]+/g) ?? []).map(Number);
      const rel = op === op.toLowerCase();
      const pairs = () => n.flatMap((v, i) => (i % 2 ? [] : [[v, n[i + 1]]]));
      if (op === 'Z' || op === 'z') to(sx, sy);
      else if (op === 'h' || op === 'H') for (const v of n) to(rel ? x + v : v, y);
      else if (op === 'v' || op === 'V') for (const v of n) to(x, rel ? y + v : v);
      else if ('MmLl'.includes(op)) {
        pairs().forEach(([px, py], i) => {
          const [nx, ny] = rel ? [x + px, y + py] : [px, py];
          if ((op === 'M' || op === 'm') && i === 0) [x, y, sx, sy] = [nx, ny, nx, ny];
          else to(nx, ny);
        });
      } else throw new Error(`the mark cannot be drawn: the path command ${op}`);
    }
  }
  const circles = [...drawn.matchAll(/<circle cx="([\d.]+)" cy="([\d.]+)" r="([\d.]+)"/g)]
    .map((m) => m.slice(1).map(Number));
  return { size: Number(box[1]), half: stroke[1] / 2, segments, circles };
}

const CRC = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function chunk(type, data) {
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  let crc = 0xffffffff;
  for (const byte of body) crc = CRC[(crc ^ byte) & 255] ^ (crc >>> 8);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE((crc ^ 0xffffffff) >>> 0, body.length + 4);
  return out;
}

/** The mark as a square PNG of `px` pixels, `ink` on `paper` (#rrggbb), with the margin a home
 *  screen's rounded corner needs. The coverage of a pixel is its distance to the nearest stroke
 *  or dot, so it needs no browser and no image library, and one mark always gives one picture. */
export function icon(svg, px, ink, paper) {
  const { size, half, segments, circles } = markShapes(svg);
  const scale = (px * 0.72) / size;
  const margin = (px - size * scale) / 2;
  const rgb = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
  const [fg, bg] = [rgb(ink), rgb(paper)];
  const rows = Buffer.alloc(px * (px * 3 + 1));
  for (let j = 0; j < px; j += 1) {
    for (let i = 0; i < px; i += 1) {
      const [x, y] = [(i + 0.5 - margin) / scale, (j + 0.5 - margin) / scale];
      let d = Infinity;
      for (const [ax, ay, bx, by] of segments) {
        const [vx, vy] = [bx - ax, by - ay];
        const t = Math.min(1, Math.max(0, ((x - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy || 1)));
        d = Math.min(d, Math.hypot(x - ax - t * vx, y - ay - t * vy) - half);
      }
      for (const [cx, cy, r] of circles) d = Math.min(d, Math.hypot(x - cx, y - cy) - r);
      const cover = Math.min(1, Math.max(0, 0.5 - d * scale));
      for (let k = 0; k < 3; k += 1) {
        rows[j * (px * 3 + 1) + 1 + i * 3 + k] = Math.round(bg[k] + (fg[k] - bg[k]) * cover);
      }
    }
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(px, 0);
  header.writeUInt32BE(px, 4);
  header.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header), chunk('IDAT', deflateSync(rows, { level: 9 })), chunk('IEND', Buffer.alloc(0))]);
}

// -------------------------------------------------------------------------------------- the pass

const OWN = [
  /\n?<meta name="(?:theme-color|application-name|author)"[^>]*>/g,
  /\n?<link rel="(?:license|manifest|apple-touch-icon)"[^>]*>/g,
  /\n?<meta property="article:[^"]*"[^>]*>/g,
  /\n?<script type="application\/ld\+json">[\s\S]*?<\/script>/g,
  /<meta name="robots" content="max-image-preview:large">\n?/g,
];
const metaOf = (head, key) => {
  const v = new RegExp(`<meta (?:name|property)="${key}" content="([^"]*)">`).exec(head)?.[1];
  return v === undefined ? undefined : decode(v);
};
const setMeta = (head, key, value) => head.replace(
  new RegExp(`(<meta (?:name|property)="${key}" content=")([^"]*)(">)`),
  (all, a, old, b) => (decode(old) === value ? all : `${a}${escapeAttr(value)}${b}`));

/** What the repository declares about the site, read once. */
export function declarations(root, base) {
  const json = (...p) => JSON.parse(readFileSync(join(root, ...p), 'utf8'));
  const { limits, types, icons } = json('site', 'data', 'page-head.json');
  const { locales, source } = json('site', 'i18n', 'languages.json');
  const project = json('site', 'data', 'generated', 'project.json');
  const { roles } = json('site', 'data', 'registry', 'design.json');
  const role = (name) => roles.find((r) => r.name === name);
  const licence = readFileSync(join(root, 'LICENSE'), 'utf8');
  return { base, limits, types, icons, project, source, languages: [
    ...(existsSync(join(root, 'apps', 'majordomus-cli', 'Cargo.toml')) ? ['Rust'] : []),
    ...(project.requirements.some((r) => /^bash\b/.test(r)) ? ['Bash'] : [])],
  copies: Object.keys(locales).filter((l) => l !== source), licence,
  license: `${base}/license.txt`, author: copyrightHolder(licence),
  paper: hex(role('bg').light), ink: hex(role('fg').light), dark: hex(role('bg').dark),
  mark: readFileSync(join(root, 'share', 'design', 'brand', 'logo-mark.svg'), 'utf8') };
}

/** Finish every page of the built tree and write the files their heads name. */
export function finish({ publicDir, root, base: given, foreign = foreignMounts(root) }) {
  const base = given.replace(/\/$/, '');
  const site = declarations(root, base);
  const facts = contentFacts(root);
  const mounts = [...foreign.keys()].map((m) => `${m.replace(/\/$/, '')}/`);
  const copyOf = (route) => site.copies.find((l) => route.startsWith(`/${l}/`)) ?? '';
  const plainRoute = (route) => (copyOf(route) ? route.slice(copyOf(route).length + 1) : route);
  const homeOf = (route) => (copyOf(route) ? `/${copyOf(route)}/` : '/');

  const pages = new Map();
  const read = (file) => {
    const html = readFileSync(file, 'utf8');
    const end = html.indexOf('</head>');
    return { head: html.slice(0, Math.max(0, end)), rest: html.slice(Math.max(0, end)) };
  };
  (function walk(dir) {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      const file = join(dir, e.name);
      const route = routeOf(relative(publicDir, file));
      if (mounts.some((m) => `${route}/`.startsWith(m))) continue;
      if (e.isDirectory()) { walk(file); continue; }
      if (!e.name.endsWith('.html')) continue;
      const { head } = read(file);
      // the mark of a page base.html wrote: a redirect or another's page names no locale
      if (!/<meta property="og:locale" /.test(head)) continue;
      const title = decode(/<title>([^<]*)<\/title>/.exec(head)?.[1] ?? '');
      const canonical = /<link rel="canonical" href="([^"]*)">/.exec(head)?.[1];
      // a second run reads the name the first one gave the page, before any section was added
      const named = /"position":\d+,"name":("(?:[^"\\]|\\.)*")[^{}]*\}\]\}\]\}<\/script>/.exec(head)?.[1];
      pages.set(route, { route, file, title, canonical, ogTitle: metaOf(head, 'og:title') ?? '',
        lang: /<html[^>]*\slang="([^"]+)"/.exec(head)?.[1] ?? site.source,
        site: metaOf(head, 'og:site_name') ?? '', named: named && JSON.parse(named) });
    }
  }(publicDir));

  // the pages above a page: its path's own ancestors that the build holds, a homepage first
  const above = (route) => {
    const home = homeOf(route);
    const parts = route.slice(home.length).split('/').filter(Boolean);
    return [home, ...parts.slice(0, -1).map((_, i) => `${home}${parts.slice(0, i + 1).join('/')}/`)]
      .filter((r) => pages.has(r));
  };
  const parents = new Set([...pages.keys()].filter((r) => r !== homeOf(r)).map((r) => above(r).at(-1)));
  const label = (p) => (p.route === homeOf(p.route) ? p.site
    : p.named ?? cut(unbranded(p.ogTitle, p.site), site.limits.title));
  // a copy that names another page its original is never told apart from it
  const own = [...pages.values()].filter((p) => p.canonical === `${base}${p.route}`);
  const shown = (key, list) => titles(list.map((p) => {
    const up = above(p.route).at(-1);
    return { id: p.route, group: list === own ? p.lang : p.route, title: p[key], site: p.site,
      home: p.route === homeOf(p.route), slug: p.route.split('/').filter(Boolean).at(-1) ?? '', section: up && up !== homeOf(p.route) ? label(pages.get(up)) : '' };
  }), site.limits.title);
  const rest = [...pages.values()].filter((p) => !own.includes(p));
  const title = new Map([...shown('title', rest), ...shown('title', own)]);
  const ogTitle = new Map([...shown('ogTitle', rest), ...shown('ogTitle', own)]);

  let written = 0;
  let bytes = 0;
  const homes = [];
  for (const p of pages.values()) {
    const whole = read(p.file);
    let head = OWN.reduce((h, re) => h.replace(re, ''), whole.head);
    head = head.replace(/(<title>)([^<]*)(<\/title>)/, (all, a, old, b) => (decode(old) === title.get(p.route)
      ? all : `${a}${escapeAttr(title.get(p.route))}${b}`));
    for (const key of ['og:title', 'twitter:title']) head = setMeta(head, key, ogTitle.get(p.route));
    const og = metaOf(head, 'og:description') ?? '';
    head = setMeta(head, 'description', summary(metaOf(head, 'description') ?? '', site.limits.description));
    for (const key of ['og:description', 'twitter:description']) {
      head = setMeta(head, key, summary(og, site.limits.share_description));
    }
    const isHome = p.route === homeOf(p.route);
    const prefix = homeOf(p.route).slice(0, -1);
    const tags = [
      `<meta name="theme-color" media="(prefers-color-scheme: light)" content="${site.paper}">`,
      `<meta name="theme-color" media="(prefers-color-scheme: dark)" content="${site.dark}">`,
      `<meta name="application-name" content="${escapeAttr(site.project.short_name)}">`,
      `<meta name="author" content="${escapeAttr(site.author)}">`,
      `<link rel="license" href="${site.license}">`,
      `<link rel="manifest" href="${base}${prefix}/site.webmanifest">`,
      `<link rel="apple-touch-icon" sizes="${site.icons.touch}x${site.icons.touch}" href="${base}/images/apple-touch-icon.png">`,
    ];
    if (p.canonical !== undefined) {
      if (!/<meta name="robots"/.test(head)) {
        head = head.replace('<title>', () => '<meta name="robots" content="max-image-preview:large">\n<title>');
      }
      const original = p.canonical.startsWith(`${base}/`) ? p.canonical.slice(base.length) : p.route;
      const fact = facts.get(plainRoute(original).toLowerCase()) ?? { dates: {} };
      const page = { ...p, title: ogTitle.get(p.route), description: metaOf(head, 'og:description'),
        image: metaOf(head, 'og:image'), dates: fact.dates,
        type: typeOf(plainRoute(original), { children: parents.has(original), essay: fact.essay }, site.types),
        trail: [...above(original).map((r) => ({ name: label(pages.get(r)), url: `${base}${r}` })),
          { name: label(p), url: p.canonical }] };
      const article = !isHome && site.types.articles.includes(page.type);
      head = setMeta(head, 'og:type', article ? 'article' : 'website');
      if (article) {
        if (page.dates.published) tags.push(`<meta property="article:published_time" content="${page.dates.published}">`);
        if (page.dates.modified) tags.push(`<meta property="article:modified_time" content="${page.dates.modified}">`);
        if (page.trail.length > 2) tags.push(`<meta property="article:section" content="${escapeAttr(page.trail.at(-2).name)}">`);
      }
      tags.push(`<script type="application/ld+json">${scriptJson({ '@context': 'https://schema.org',
        '@graph': isHome ? homeGraph(page, site.project, site) : pageGraph(page, site) })}</script>`);
      if (isHome) homes.push({ ...page, prefix });
    }
    const next = `${head.replace(/\n+$/, '')}\n${tags.join('\n')}\n`;
    bytes += Buffer.byteLength(next) - Buffer.byteLength(whole.head);
    if (next === whole.head) continue;
    writeFileSync(p.file, `${next}${whole.rest}`);
    written += 1;
  }

  const put = (path, data) => { writeFileSync(join(publicDir, path), data); bytes += Buffer.byteLength(data); };
  mkdirSync(join(publicDir, 'images'), { recursive: true });
  put('license.txt', site.licence);
  put('images/apple-touch-icon.png', icon(site.mark, site.icons.touch, site.ink, site.paper));
  for (const px of site.icons.manifest) put(`images/icon-${px}.png`, icon(site.mark, px, site.ink, site.paper));
  for (const h of homes) {
    put(`${h.prefix}/site.webmanifest`, `${JSON.stringify({ name: site.project.name,
      short_name: site.project.short_name, description: h.description, lang: h.lang,
      id: `${base}${h.prefix}/`, start_url: `${base}${h.prefix}/`, scope: `${base}${h.prefix}/`,
      display: 'browser', background_color: site.paper, theme_color: site.paper,
      icons: site.icons.manifest.map((px) => ({ src: `${base}/images/icon-${px}.png`,
        sizes: `${px}x${px}`, type: 'image/png' })) }, null, 2)}\n`);
  }
  return { pages: pages.size, written, bytes };
}

export function main(argv) {
  const args = { root: resolve(new URL('../..', import.meta.url).pathname) };
  const rest = [];
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === '--root') args.root = resolve(argv[++i]);
    else if (argv[i] === '--base') args.base = argv[++i];
    else rest.push(argv[i]);
  }
  const publicDir = resolve(rest[0] ?? join(args.root, 'site', 'public'));
  try {
    const base = args.base
      ?? /^base_url\s*=\s*"([^"]+)"/m.exec(readFileSync(join(args.root, 'site', 'config.toml'), 'utf8'))[1];
    const r = finish({ publicDir, root: args.root, base });
    console.log(`  ${r.pages} page(s) carry structured data, preview-sized titles and the site's identity; ${r.written} written, ${r.bytes} byte(s) added`);
    return 0;
  } catch (e) {
    console.error(`page-head: ${e.message}`);
    return 12;
  }
}

if (import.meta.url === `file://${process.argv[1]}`) process.exit(main(process.argv.slice(2)));
