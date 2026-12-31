// share-check — every page the build publishes is classified, and every content page carries the
// share contract in its head. Rule: project.every-page-carries-its-share-contract.
//
//   node scripts/lib/share-check.mjs <public-dir> [--root <repo>] [--base <url>] [--json <out>]
//
// The tree is the built one (site/public as scripts/site-build left it), parsed as it is served:
// the template is never read, so what is judged is what a crawler or a link preview receives.
// Every HTML file gets one class, derived and never listed:
//
//   foreign   below a mount another generator writes: the static directories the web topology
//             composes into the publication (docs/generated/web.json) and the snapshots the
//             publication holds (.ai/repo/ci/pages.yaml snapshots); counted, held to nothing
//             yet (I4872)
//   redirect  a Zola alias (<title>Redirect</title>): its refresh target must be a page the
//             build holds, and it is never in the sitemap
//   error     404.html in any language: noindex, no canonical, no og:url, never in the sitemap
//   content   everything else, a new file included: the full contract below
//
// A content page carries exactly one non-empty <title>, description, canonical and each Open
// Graph and Twitter singleton; a canonical that is absolute, on the site's origin, resolves to a
// content page of the build that is its own canonical, and is the homepage only for a homepage;
// og:url equal to the canonical; an og:image and twitter:image that resolve to an image of the
// build whose decoded type and size are what og:image:type, og:image:width and og:image:height
// say, no larger than 500 kB; og:locale the page language's locale (site/i18n/languages.json)
// and og:locale:alternate exactly the locales of its hreflang alternates; hreflang alternates
// that resolve, are in the language they claim and name the page back; and no value carrying a
// raw (unescaped) tag, Markdown, a template marker, a loopback address or a local path; an escaped
// placeholder such as &lt;id&gt; is text, and passes. A
// sitemap entry is an indexable content page whose canonical is itself.
//
// Prints `OK share ...` and `FAIL share ...` lines and the derived inventory; exits 0 when clean,
// 10 on any finding, 12 when the tree or a declaration cannot be read.

import { existsSync, readdirSync, readFileSync, statSync, openSync, readSync, closeSync,
  writeFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { isMain } from './is-main.mjs';

export const IMAGE_BUDGET = 500 * 1024;
export const IMAGE_TARGET = 300 * 1024;

const SINGLETONS = [
  ['meta', 'name', 'description'], ['link', 'rel', 'canonical'],
  ['meta', 'property', 'og:title'], ['meta', 'property', 'og:description'],
  ['meta', 'property', 'og:type'], ['meta', 'property', 'og:url'],
  ['meta', 'property', 'og:site_name'], ['meta', 'property', 'og:locale'],
  ['meta', 'property', 'og:image'], ['meta', 'property', 'og:image:type'],
  ['meta', 'property', 'og:image:width'], ['meta', 'property', 'og:image:height'],
  ['meta', 'property', 'og:image:alt'],
  ['meta', 'name', 'twitter:card'], ['meta', 'name', 'twitter:title'],
  ['meta', 'name', 'twitter:description'], ['meta', 'name', 'twitter:image'],
  ['meta', 'name', 'twitter:image:alt'],
];
const TEXT_KEYS = ['description', 'og:title', 'og:description', 'og:site_name', 'og:image:alt',
  'twitter:title', 'twitter:description', 'twitter:image:alt'];
const UNSAFE = [
  [/\b(?:https?|wss?):\/\/(?:localhost|127\.\d+\.\d+\.\d+|\[::1\]|0\.0\.0\.0)\b/i, 'a loopback address'],
  [/(^|[\s"'(])(\/Users\/|\/home\/|\/private\/|\/tmp\/|[A-Z]:\\)/, 'a local path'],
  [/file:\/\//i, 'a file: URL'],
  [/\{\{|\{%|%\}|\}\}/, 'a template marker'],
  [/\*\*|__|\]\(|^#{1,6}\s|`|(^|[\s(])\*[A-Za-z\u00C0-\u024F](?:[^*\n]*?[A-Za-z\u00C0-\u024F])?\*(?=[\s,;:)!?]|\.(?:\s|$)|$)/, 'Markdown'],
  [/<\/?t\d+\s*\/?>/, 'an unresolved translation placeholder'],
  [/\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|sk-(?:proj-|ant-)?[A-Za-z0-9_-]{32,}|AKIA[0-9A-Z]{16}|xox[abpr]-[A-Za-z0-9-]{10,})/, 'a credential'],
];
// the type a static host serves a file as is its extension's, whatever its bytes are
const EXTENSION_TYPES = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif',
  webp: 'image/webp' };

const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0' };
export function decode(s) {
  return s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (all, e) => {
    if (e[0] === '#') {
      const n = e[1].toLowerCase() === 'x' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10);
      return Number.isFinite(n) ? String.fromCodePoint(n) : all;
    }
    return ENTITIES[e.toLowerCase()] ?? all;
  });
}

/** One tag's attributes, strictly: name="v", name='v', name=v or a bare name. Anything else in
 *  the tag (a stray quote left by an unescaped value) makes it malformed. */
export function attributes(body) {
  const attrs = {};
  let rest = body.replace(/\/\s*$/, '');
  const one = /^\s+([^\s"'<>\/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/;
  for (;;) {
    if (!rest.trim()) return { attrs, malformed: false };
    const m = one.exec(rest);
    if (!m) return { attrs, malformed: true };
    const name = m[1].toLowerCase();
    if (Object.hasOwn(attrs, name)) return { attrs, malformed: true };
    attrs[name] = m[2] ?? m[3] ?? m[4] ?? '';
    rest = rest.slice(m[0].length);
  }
}

/** The head of one page as a crawler parses it: the html element's language, the titles, and
 *  every meta and link element with its attributes. */
export function parseHead(html) {
  const end = html.search(/<\/head\s*>/i);
  const head = end < 0 ? html.slice(0, 65536) : html.slice(0, end);
  const lang = /<html\b[^>]*\slang\s*=\s*"([^"]*)"/i.exec(html)?.[1] ?? '';
  const titles = [...head.matchAll(/<title\b[^>]*>([\s\S]*?)<\/title\s*>/gi)].map((m) => m[1]);
  const tags = [];
  // quote-aware: a quoted attribute value may hold a '>' (a translated placeholder does)
  for (const m of head.matchAll(/<(meta|link)\b((?:[^>"']|"[^"]*"|'[^']*')*)>/gi)) {
    const { attrs, malformed } = attributes(m[2]);
    tags.push({ tag: m[1].toLowerCase(), attrs, malformed, raw: m[0] });
  }
  return { lang, titles, tags, closed: end >= 0 };
}

/** The type and size an image's bytes say: PNG, JPEG, GIF or WebP; null when they are none. */
export function imageInfo(buf) {
  if (buf.length >= 24 && buf.readUInt32BE(0) === 0x89504e47 && buf.toString('ascii', 12, 16) === 'IHDR') {
    return { mime: 'image/png', width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
  }
  if (buf.length >= 10 && buf.toString('ascii', 0, 4) === 'GIF8') {
    return { mime: 'image/gif', width: buf.readUInt16LE(6), height: buf.readUInt16LE(8) };
  }
  if (buf.length >= 30 && buf.toString('ascii', 0, 4) === 'RIFF' && buf.toString('ascii', 8, 12) === 'WEBP') {
    const kind = buf.toString('ascii', 12, 16);
    if (kind === 'VP8X') return { mime: 'image/webp', width: 1 + buf.readUIntLE(24, 3), height: 1 + buf.readUIntLE(27, 3) };
    if (kind === 'VP8L') {
      const b = buf.readUInt32LE(21);
      return { mime: 'image/webp', width: 1 + (b & 0x3fff), height: 1 + ((b >> 14) & 0x3fff) };
    }
    if (kind === 'VP8 ') return { mime: 'image/webp', width: buf.readUInt16LE(26) & 0x3fff, height: buf.readUInt16LE(28) & 0x3fff };
    return null;
  }
  if (buf.length >= 4 && buf[0] === 0xff && buf[1] === 0xd8) {
    let i = 2;
    while (i + 9 < buf.length) {
      if (buf[i] !== 0xff) return null;
      const marker = buf[i + 1];
      const len = buf.readUInt16BE(i + 2);
      if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) {
        return { mime: 'image/jpeg', width: buf.readUInt16BE(i + 7), height: buf.readUInt16BE(i + 5) };
      }
      i += 2 + len;
    }
  }
  return null;
}

function walk(dir, out = []) {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) walk(p, out);
    else if (e.name.endsWith('.html')) out.push(p);
  }
  return out;
}

function readHead(file) {
  const fd = openSync(file, 'r');
  try {
    const buf = Buffer.alloc(131072);
    const n = readSync(fd, buf, 0, buf.length, 0);
    return buf.toString('utf8', 0, n);
  } finally { closeSync(fd); }
}

/** The route a built file is served at. */
export function routeOf(rel) {
  const p = rel.split('\\').join('/');
  if (p === 'index.html') return '/';
  if (p.endsWith('/index.html')) return `/${p.slice(0, -'index.html'.length)}`;
  return `/${p}`;
}

/** The mounts other generators write into the publication, from the declarations that make
 *  them: the web topology's composed static directories and the publication's snapshots. */
export function foreignMounts(root) {
  const mounts = new Map();
  const webFile = join(root, 'docs', 'generated', 'web.json');
  if (!existsSync(webFile)) throw new Error(`${webFile} is missing (regenerate: majordomus generate)`);
  const web = JSON.parse(readFileSync(webFile, 'utf8'));
  const surfaces = new Map(web.surfaces.map((s) => [s.id, s]));
  for (const s of web.surfaces) {
    if (s.kind === 'static-directory' && s.id !== 'app'
        && (s.availability === 'both' || s.availability === 'published-only')) {
      mounts.set(s.mount, `composed surface ${s.id} (docs/generated/web.json)`);
    }
  }
  const pagesFile = join(root, '.ai', 'repo', 'ci', 'pages.yaml');
  if (existsSync(pagesFile)) {
    const yaml = readFileSync(pagesFile, 'utf8');
    const block = /\n\s*snapshots:\s*\n((?:\s*(?:#.*|-.*|\w.*)?\n)*?)(?=\S)/.exec(`${yaml}\n`)?.[1] ?? '';
    for (const m of block.matchAll(/-\s+surface:\s*([\w-]+)/g)) {
      const s = surfaces.get(m[1]);
      if (s) mounts.set(s.mount, `snapshot of surface ${s.id} (.ai/repo/ci/pages.yaml)`);
    }
  }
  return mounts;
}

/** Judge a built tree. Returns { findings, inventory, pages }. */
export function check({ publicDir, base, locales, source = Object.keys(locales)[0], foreign = new Map() }) {
  const origin = new URL(base).origin;
  const baseUrl = base.replace(/\/$/, '');
  const findings = [];
  const fail = (route, msg) => findings.push(`${route}: ${msg}`);
  const files = walk(publicDir).sort();
  const pages = new Map();
  const foreignPrefixes = [...foreign.keys()].map((m) => m.replace(/^\/|\/$/g, '') + '/');
  const inventory = { published: files.length, content: 0, indexable: 0, noindex: 0,
    redirect: 0, error: 0, foreign: 0, foreign_by_mount: {}, share_assets: 0,
    share_bytes: 0, assets_over_target: 0 };

  for (const file of files) {
    const rel = relative(publicDir, file).split('\\').join('/');
    const route = routeOf(rel);
    const mount = foreignPrefixes.find((p) => rel.startsWith(p));
    if (mount) {
      inventory.foreign += 1;
      inventory.foreign_by_mount[`/${mount}`] = (inventory.foreign_by_mount[`/${mount}`] ?? 0) + 1;
      continue;
    }
    const html = readHead(file);
    const head = parseHead(html);
    const cls = head.titles.length === 1 && head.titles[0] === 'Redirect' ? 'redirect'
      : /(^|\/)404\.html$/.test(rel) ? 'error' : 'content';
    // a meta key is one key whichever attribute spells it: property="og:title" and
    // name="og:title" are two og:titles to a reader, so they are counted together
    const one = (tag, key, name) => head.tags.filter((t) => t.tag === tag
      && (tag === 'meta' && key !== 'http-equiv'
        ? [t.attrs.name, t.attrs.property].some((v) => (v ?? '').toLowerCase() === name)
        : (t.attrs[key] ?? '').toLowerCase() === name));
    const value = (tag, key, name) => {
      const v = one(tag, key, name);
      return v.length ? (tag === 'link' ? v[0].attrs.href : v[0].attrs.content) ?? '' : undefined;
    };
    const robots = (value('meta', 'name', 'robots') ?? '').toLowerCase();
    const page = { rel, route, cls, lang: head.lang, head, robots,
      noindex: /\bnoindex\b/.test(robots), canonical: value('link', 'rel', 'canonical'),
      alternates: head.tags.filter((t) => t.tag === 'link' && t.attrs.rel === 'alternate'
        && t.attrs.hreflang).map((t) => ({ lang: t.attrs.hreflang, href: t.attrs.href ?? '' })),
      value, one };
    pages.set(route, page);
    inventory[cls] += 1;
    if (cls === 'content') inventory[page.noindex ? 'noindex' : 'indexable'] += 1;
  }

  const pageAt = (url) => {
    if (!url || !url.startsWith(`${baseUrl}/`) && url !== baseUrl) return null;
    let path = url.slice(baseUrl.length).replace(/[?#].*$/, '') || '/';
    if (!path.endsWith('/') && !path.endsWith('.html')) path += '/';
    return pages.get(path) ?? null;
  };
  const fileAt = (url) => {
    if (!url.startsWith(`${baseUrl}/`)) return null;
    const p = join(publicDir, decodeURIComponent(url.slice(baseUrl.length).replace(/[?#].*$/, '')));
    return p.startsWith(resolve(publicDir)) && existsSync(p) && statSync(p).isFile() ? p : null;
  };
  const images = new Map();
  const imageAt = (url) => {
    if (images.has(url)) return images.get(url);
    const file = fileAt(url);
    let r;
    if (!file) r = { error: 'resolves to no file of the build' };
    else {
      const buf = readFileSync(file);
      const info = imageInfo(buf);
      r = info ? { ...info, bytes: buf.length } : { error: 'is not an image (its bytes are no PNG, JPEG, GIF or WebP)' };
      if (info) {
        inventory.share_assets += 1;
        inventory.share_bytes += buf.length;
        if (buf.length > IMAGE_TARGET) inventory.assets_over_target += 1;
      }
    }
    images.set(url, r);
    return r;
  };

  // every language's homepage: a page may name its own language's homepage canonical only
  // when it is that homepage
  const homes = new Set(['/', ...Object.keys(locales).map((l) => `/${l}/`)]);
  const multilingual = Object.keys(locales).length > 1;
  for (const page of pages.values()) {
    const { route, cls, head, value, one } = page;
    for (const t of head.tags) if (t.malformed) fail(route, `a malformed tag in the head: ${t.raw.slice(0, 120)}`);
    if (cls === 'redirect') {
      const refresh = value('meta', 'http-equiv', 'refresh') ?? '';
      const raw = /url=(.+)$/i.exec(refresh)?.[1]?.trim().replace(/^['"]|['"]$/g, '') ?? '';
      let to = '';
      try { to = raw ? new URL(raw, `${baseUrl}${route}`).href : ''; } catch { to = ''; }
      if (!raw) fail(route, 'a redirect with no refresh target');
      else if (!to) fail(route, `a redirect to ${raw}, which is not a URL`);
      else if (to.startsWith(`${baseUrl}/`) || to === baseUrl) {
        const target = pageAt(to);
        if (!target) fail(route, `a redirect to ${to}, which the build does not hold`);
        else if (target.cls !== 'content') fail(route, `a redirect to ${to}, a ${target.cls} page`);
      }
      continue;
    }
    if (cls === 'error') {
      if (!page.noindex) fail(route, 'an error page without robots noindex');
      if (page.canonical !== undefined) fail(route, `an error page names a canonical (${page.canonical})`);
      if (value('meta', 'property', 'og:url') !== undefined) fail(route, 'an error page names an og:url');
      continue;
    }
    // content
    if (!head.closed) fail(route, 'no </head>: the page is not one of the site\'s');
    if (!page.lang) fail(route, 'the html element names no lang');
    if (head.titles.length !== 1) fail(route, `${head.titles.length} <title> elements, not one`);
    else if (!decode(head.titles[0]).trim()) fail(route, 'an empty <title>');
    else if (/[<>]/.test(head.titles[0])) fail(route, 'the <title> carries a raw tag');
    for (const [tag, key, name] of SINGLETONS) {
      const n = one(tag, key, name).length;
      if (n === 0) fail(route, `no ${name}`);
      else if (n > 1) fail(route, `${n} ${name} elements, not one`);
      else if (!decode(value(tag, key, name)).trim()) fail(route, `an empty ${name}`);
    }
    if (one('meta', 'name', 'robots').length > 1) fail(route, 'more than one robots meta');
    for (const k of TEXT_KEYS) {
      const v = value('meta', k.includes(':') ? (k.startsWith('og:') ? 'property' : 'name') : 'name', k);
      if (v === undefined) continue;
      const d = decode(v);
      if (v.includes('<')) { fail(route, `${k} carries a raw tag: ${JSON.stringify(d.slice(0, 100))}`); continue; }
      for (const [re, what] of UNSAFE) if (re.test(d)) { fail(route, `${k} carries ${what}: ${JSON.stringify(d.slice(0, 100))}`); break; }
    }
    const title = head.titles.length === 1 ? decode(head.titles[0]) : '';
    for (const [re, what] of UNSAFE) if (re.test(title)) { fail(route, `the <title> carries ${what}`); break; }
    const canonical = page.canonical;
    if (canonical !== undefined) {
      let ok = true;
      try { if (new URL(canonical).origin !== origin) { fail(route, `the canonical ${canonical} is not on ${origin}`); ok = false; } }
      catch { fail(route, `the canonical ${canonical} is not an absolute URL`); ok = false; }
      if (ok) {
        const target = pageAt(canonical);
        if (!target) fail(route, `the canonical ${canonical} names a page the build does not hold`);
        else if (target.cls !== 'content') fail(route, `the canonical ${canonical} names a ${target.cls} page`);
        else if (target.canonical !== canonical) fail(route, `the canonical ${canonical} names a page whose own canonical is ${target.canonical}`);
        else {
          if (homes.has(target.route) && route !== target.route) fail(route, `the canonical names the homepage ${target.route}`);
          if (target.lang !== page.lang) fail(route, `the canonical ${canonical} is in ${target.lang || 'no language'}; the page is in ${page.lang}`);
          if (target.noindex && !page.noindex) fail(route, `an indexable page names ${canonical} canonical, which is noindex`);
        }
      }
      const ogUrl = value('meta', 'property', 'og:url');
      if (ogUrl !== undefined && ogUrl !== canonical) fail(route, `og:url ${ogUrl} is not the canonical ${canonical}`);
    }
    const declared = { type: value('meta', 'property', 'og:image:type'),
      width: value('meta', 'property', 'og:image:width'), height: value('meta', 'property', 'og:image:height') };
    for (const key of ['og:image', 'twitter:image']) {
      const url = value('meta', key.startsWith('og') ? 'property' : 'name', key);
      if (!url) continue;
      if (!url.startsWith('https://') && !url.startsWith(`${baseUrl}/`)) { fail(route, `${key} ${url} is not an absolute https URL`); continue; }
      const img = imageAt(url);
      if (img.error) { fail(route, `${key} ${url} ${img.error}`); continue; }
      if (img.bytes > IMAGE_BUDGET) fail(route, `${key} ${url} is ${img.bytes} bytes, over the ${IMAGE_BUDGET}-byte budget`);
      const ext = /\.([a-z0-9]+)$/i.exec(url.replace(/[?#].*$/, ''))?.[1]?.toLowerCase();
      if (EXTENSION_TYPES[ext] !== img.mime) {
        fail(route, `${key} ${url} is served as ${EXTENSION_TYPES[ext] ?? 'an unknown type'} by its extension; its bytes are ${img.mime}`);
      }
      if (key === 'og:image') {
        if (declared.type && declared.type !== img.mime) fail(route, `og:image:type says ${declared.type}; the asset is ${img.mime}`);
        if (declared.width && Number(declared.width) !== img.width) fail(route, `og:image:width says ${declared.width}; the asset is ${img.width} wide`);
        if (declared.height && Number(declared.height) !== img.height) fail(route, `og:image:height says ${declared.height}; the asset is ${img.height} high`);
      }
    }
    const locale = value('meta', 'property', 'og:locale');
    if (locale !== undefined && locales[page.lang] && locale !== locales[page.lang]) {
      fail(route, `og:locale is ${locale}; the page is in ${page.lang}, whose locale is ${locales[page.lang]}`);
    }
    const altLocales = one('meta', 'property', 'og:locale:alternate').map((t) => t.attrs.content);
    if (new Set(altLocales).size !== altLocales.length) fail(route, 'og:locale:alternate names one locale twice');
    const expected = [...new Set(page.alternates.map((a) => a.lang)
      .filter((l) => l !== 'x-default' && l !== page.lang && locales[l]).map((l) => locales[l]))].sort();
    const got = [...new Set(altLocales)].sort();
    if (expected.join() !== got.join()) fail(route, `og:locale:alternate is [${got}]; its hreflang alternates give [${expected}]`);
    // hreflang: only among canonical pages; a duplicate names its original canonical instead
    const self = `${baseUrl}${route}`;
    if (canonical === self && multilingual && !page.alternates.length) {
      fail(route, 'names no hreflang alternate: the site declares more than one language');
    }
    const hrefsByLang = new Map();
    for (const a of page.alternates) hrefsByLang.set(a.lang, new Set([...(hrefsByLang.get(a.lang) ?? []), a.href]));
    for (const [l, hrefs] of hrefsByLang) if (hrefs.size > 1) fail(route, `names ${hrefs.size} different ${l} alternates`);
    if (canonical === self && multilingual) {
      const prefix = Object.keys(locales).find((l) => l !== source && route.startsWith(`/${l}/`));
      const baseRoute = prefix ? route.slice(prefix.length + 1) : route;
      for (const l of Object.keys(locales)) {
        if (l === page.lang) continue;
        const counterpart = pages.get(l === source ? baseRoute : `/${l}${baseRoute}`);
        const there = counterpart && `${baseUrl}${counterpart.route}`;
        if (counterpart && counterpart.cls === 'content' && counterpart.lang === l
            && counterpart.canonical === there && !page.alternates.some((a) => a.lang === l && a.href === there)) {
          fail(route, `does not name its ${l} counterpart ${there}, which the build holds`);
        }
      }
    }
    if (page.alternates.length && canonical === self) {
      if (!page.alternates.some((a) => a.lang === page.lang && a.href === self)) {
        fail(route, `the hreflang alternates do not name the page itself under ${page.lang}`);
      }
      for (const a of page.alternates) {
        if (!a.href.startsWith(`${baseUrl}/`) && a.href !== baseUrl) { fail(route, `the ${a.lang} alternate ${a.href} is not on ${origin}`); continue; }
        if (a.lang === 'x-default') {
          const t = pageAt(a.href);
          if (!t || t.cls !== 'content') fail(route, `the x-default alternate ${a.href} is not a content page of the build`);
          continue;
        }
        if (a.href === self) continue;
        const target = pageAt(a.href);
        if (!target) { fail(route, `the ${a.lang} alternate ${a.href} is not in the build`); continue; }
        if (target.lang !== a.lang) fail(route, `the ${a.lang} alternate ${a.href} is in ${target.lang || 'no language'}`);
        if (target.canonical === a.href && !target.alternates.some((b) => b.href === self && b.lang === page.lang)) {
          fail(route, `the ${a.lang} alternate ${a.href} does not name this page back`);
        }
      }
    }
  }

  const sitemapFile = join(publicDir, 'sitemap.xml');
  if (existsSync(sitemapFile)) {
    const locs = [...readFileSync(sitemapFile, 'utf8').matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => decode(m[1]));
    for (const loc of locs) {
      if (!loc.startsWith(`${baseUrl}/`) && loc !== baseUrl) { fail('/sitemap.xml', `lists ${loc}, which is not on ${origin}`); continue; }
      const p = pageAt(loc);
      if (!p) { fail('/sitemap.xml', `lists ${loc}, which the build does not hold`); continue; }
      if (p.cls !== 'content') fail('/sitemap.xml', `lists ${loc}, a ${p.cls} page`);
      else if (p.noindex) fail('/sitemap.xml', `lists ${loc}, which is noindex`);
      else if (p.canonical !== loc) fail('/sitemap.xml', `lists ${loc}, whose canonical is ${p.canonical}`);
    }
    inventory.sitemap = locs.length;
  }
  return { findings, inventory, pages };
}

function readBase(root) {
  const config = readFileSync(join(root, 'site', 'config.toml'), 'utf8');
  const m = /^base_url\s*=\s*"([^"]+)"/m.exec(config);
  if (!m) throw new Error('site/config.toml declares no base_url');
  return m[1];
}

export function main(argv) {
  const args = { root: resolve(new URL('../..', import.meta.url).pathname) };
  const rest = [];
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === '--root') args.root = resolve(argv[++i]);
    else if (argv[i] === '--base') args.base = argv[++i];
    else if (argv[i] === '--json') args.json = argv[++i];
    else rest.push(argv[i]);
  }
  const publicDir = resolve(rest[0] ?? join(args.root, 'site', 'public'));
  let result;
  try {
    if (!existsSync(publicDir)) throw new Error(`${publicDir} does not exist (run scripts/site-build)`);
    const languages = JSON.parse(readFileSync(join(args.root, 'site', 'i18n', 'languages.json'), 'utf8'));
    if (!languages.locales) throw new Error('site/i18n/languages.json declares no locales');
    result = check({ publicDir, base: args.base ?? readBase(args.root), locales: languages.locales,
      source: languages.source,
      foreign: foreignMounts(args.root) });
  } catch (e) {
    console.log(`FAIL share      cannot judge the build: ${e.message}`);
    return 12;
  }
  const { findings, inventory } = result;
  const shown = findings.slice(0, 200);
  for (const f of shown) console.log(`FAIL share      ${f}`);
  if (findings.length > shown.length) console.log(`FAIL share      and ${findings.length - shown.length} more finding(s)`);
  const by = Object.entries(inventory.foreign_by_mount).map(([m, n]) => `${m} ${n}`).join(', ');
  console.log(`OK   share      inventory: ${inventory.published} published HTML file(s): ${inventory.content} content (${inventory.indexable} indexable, ${inventory.noindex} noindex), ${inventory.redirect} redirect(s), ${inventory.error} error page(s), ${inventory.foreign} foreign${by ? ` (${by})` : ''}; ${inventory.share_assets} share asset(s), ${inventory.share_bytes} bytes, ${inventory.assets_over_target} over the ${IMAGE_TARGET}-byte target`);
  if (!findings.length) console.log(`OK   share      every content page carries the share contract`);
  if (args.json) writeFileSync(args.json, `${JSON.stringify({ schema: 'share-check/v1', inventory, findings }, null, 2)}\n`);
  return findings.length ? 10 : 0;
}

if (isMain(import.meta.url)) process.exit(main(process.argv.slice(2)));
