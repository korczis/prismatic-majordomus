// The memory benchmark page as majordomus.dev serves it. The page the artifact carries loads its
// three libraries from a CDN; the site loads nothing from another origin (scripts/site-check,
// check 8), so here each library is served from the site's own /js/bench/, copied from the
// installed node_modules at the version the page pins, and a page that still names another
// origin is refused rather than published.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadMemory } from '../site-i18n.mjs';
import { VERSIONS } from './page.mjs';
import { SITE } from './explain.mjs';

// Each library: the CDN address the page writes, the installed file, and where the site serves it.
export const LIBRARIES = [
  { name: 'echarts', file: 'echarts/dist/echarts.min.js', served: '/js/bench/echarts.min.js' },
  { name: 'flowbite', file: 'flowbite/dist/flowbite.min.js', served: '/js/bench/flowbite.min.js' },
  { name: 'alpinejs', file: 'alpinejs/dist/cdn.min.js', served: '/js/bench/alpine.min.js' },
  // Mermaid is the site's own runtime, at the address every diagram page loads it from
  // (scripts/site-build copies the same pinned file there; scripts/site-check, check 10).
  { name: 'mermaid', file: 'mermaid/dist/mermaid.min.js', served: '/js/mermaid.min.js' },
];
const CDN = 'https://cdn.jsdelivr.net/npm';
// The web font the artifact loads is left out: the site serves none, and the page's stack falls
// back to ui-sans-serif and system-ui, the site's own (share/design/theme.css, --font-sans).
export const FONT_ORIGIN = 'https://fonts.googleapis.com';
// The site's own icon (site/static/favicon.svg): without it a browser asks for /favicon.ico,
// which the site does not serve, and the page's first request is a 404.
export const ICON = '<link rel="icon" type="image/svg+xml" href="/favicon.svg">';
export const cdnOf = (lib) => `${CDN}/${lib.name}@${VERSIONS[lib.name]}/dist/${path.basename(lib.file)}`;

// The site's sections, as its navbar names them: every [[groups]] of site/data/nav.toml, its
// label and its address, in order. Derived, so the bar the page carries on the site is the
// site's own and moves when the site's does.
export function siteGroups(toml) {
  const out = [];
  for (const block of toml.split(/^\[\[groups\]\]$/m).slice(1)) {
    const label = /^label = "([^"]+)"$/m.exec(block)?.[1];
    const href = /^href = "([^"]+)"$/m.exec(block)?.[1];
    if (label && href) out.push({ label, href });
  }
  if (!out.length) throw new Error('site/data/nav.toml names no section');
  return out;
}

const escape = (v) => String(v).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

// The site's bar above the page: home, every section, and the menu on a phone, opened by the
// site's own navbar script (site/nav.js, data-collapse-toggle) as on every other page.
// The mark is written into the page, not loaded as an image: its lines take the text's colour
// (currentColor), which an image cannot, so a dark page showed a black mark on black.
const mark = fs.readFileSync(new URL('../../../site/static/favicon.svg', import.meta.url), 'utf8')
  .replace(/<!--[\s\S]*?-->/g, '').replace(/<title>[\s\S]*?<\/title>/, '')
  .replace(/<svg([^>]*?) width="\d+" height="\d+" role="img" aria-label="[^"]*">/, '<svg$1 class="h-6 w-6" aria-hidden="true">')
  .replace(/\s*\n\s*/g, '').trim();
if (!mark.includes('class="h-6 w-6" aria-hidden="true"')) throw new Error('site/static/favicon.svg is not the mark the site bar expects');

// The sections' names in another language, as the site itself translates them (site/i18n/<lang>/memory):
// a name the site has no words for stays as it is, as the rest of the site does.
export function localGroups(groups, lang, dir = new URL('../../../site/i18n/', import.meta.url)) {
  if (!groups || lang === 'en') return groups;
  const words = new Map([...loadMemory(fileURLToPath(new URL(`${lang}/memory/`, dir))).values()]
    .filter((e) => e[lang]).map((e) => [e.en, e[lang]]));
  return groups.map((g) => ({ label: words.get(g.label) ?? g.label, href: g.href.startsWith('/') ? `/${lang}${g.href}` : g.href }));
}

export function siteBar(groups, trigger = '') {
  const links = groups.map((g) => `<li><a class="block rounded-lg px-3 py-2 hover:bg-[var(--mj-sunken)]" href="${escape(g.href)}">${escape(g.label)}</a></li>`).join('');
  return `<nav class="border-b border-[var(--mj-line)] bg-[var(--mj-raised)]" aria-label="majordomus.dev">
<div class="mx-auto flex max-w-screen-xl flex-wrap items-center justify-between gap-2 px-4 py-2 sm:px-6">
<a href="/" class="flex items-center gap-2 font-semibold">${mark}Majordomus</a>
<button data-collapse-toggle="navbar-main" type="button" class="inline-flex h-10 w-10 items-center justify-center rounded-lg hover:bg-[var(--mj-sunken)] md:hidden" aria-controls="navbar-main" aria-expanded="false"><span class="sr-only">Menu</span><span aria-hidden="true">☰</span></button>
<ul id="navbar-main" class="hidden w-full flex-col text-sm md:flex md:w-auto md:flex-row md:gap-1">${links}</ul>
${trigger}</div></nav>`;
}

// The site's one search, as the site rendered it in a language: the navbar's trigger, the
// dialog it opens and the script that drives both, read from the built homepage of that
// language (site/templates/partials/navbar.html and site-search.html), so the page carries the
// site's search in the site's words and moves when it does. Null when no site was built there.
export function siteChrome(publicDir, lang, source = 'en') {
  const home = path.join(publicDir, ...(lang === source ? [] : [lang]), 'index.html');
  if (!fs.existsSync(home)) return null;
  const html = fs.readFileSync(home, 'utf8');
  const one = (what, rx) => {
    const all = html.match(rx) || [];
    if (all.length !== 1) throw new Error(`${home} carries ${all.length} ${what}, not one`);
    return all[0];
  };
  return {
    trigger: one('search trigger(s)', /<button\b[^>]*\bdata-site-search-open\b[^>]*>[\s\S]*?<\/button>/g),
    dialog: one('search dialog(s)', /<dialog\b[^>]*\bid="site-search"[^>]*>[\s\S]*?<\/dialog>/g),
    script: one('search script(s)', /<script\b[^>]*\bsrc="[^"]*\/js\/search\.js[^"]*"[^>]*><\/script>/g),
  };
}

// The pages in the site's sitemap, each with its copy in every other language as hreflang
// alternates, the form scripts/lib/site-i18n.mjs gives the site's own pages; once, however often
// the build runs. `routes` are the English routes, e.g. /benchmarks/memory/terms/budget.html.
export function joinSitemap(publicDir, routes, { base, languages, source = 'en' }) {
  const file = path.join(publicDir, 'sitemap.xml');
  if (!fs.existsSync(file)) throw new Error(`${file} does not exist: the site was not built there`);
  let xml = fs.readFileSync(file, 'utf8');
  const urlOf = (l, route) => `${base}${l === source ? '' : `/${l}`}${route.replace(/index\.html$/, '')}`;
  const fresh = routes.filter((r) => !xml.includes(`<loc>${urlOf(source, r)}</loc>`));
  if (!fresh.length) return 0;
  const entries = fresh.flatMap((r) => {
    const alternates = [...languages.map((l) => `<xhtml:link rel="alternate" hreflang="${l}" href="${urlOf(l, r)}"/>`),
      `<xhtml:link rel="alternate" hreflang="x-default" href="${urlOf(source, r)}"/>`].join('');
    return languages.map((l) => `  <url><loc>${urlOf(l, r)}</loc>${alternates}</url>`);
  });
  if (!xml.includes('</urlset>')) throw new Error(`${file} has no </urlset>`);
  xml = xml.replace('</urlset>', `${entries.join('\n')}\n</urlset>`);
  fs.writeFileSync(file, xml);
  return entries.length;
}

// The page with every library it loads served from the site; refused when one of `libraries`
// is not loaded, or when another origin remains.
export function selfHosted(html, groups = null, { libraries = LIBRARIES, chrome = null } = {}) {
  let out = html.split('\n').filter((line) => !(/^<link\b/.test(line) && line.includes(`href="${FONT_ORIGIN}`))).join('\n');
  for (const lib of libraries) {
    const from = cdnOf(lib);
    if (!out.includes(`"${from}"`)) throw new Error(`the page does not load ${lib.name} from ${from}`);
    out = out.split(`"${from}"`).join(`"${lib.served}"`);
  }
  if (!out.includes('</head>')) throw new Error('the page has no </head> to carry the site icon');
  // every page of the site states what it is in a description: the page's own, or its headline
  const h1 = /<h1[^>]*>([\s\S]*?)<\/h1>/.exec(out)?.[1].replace(/<[^>]+>/g, '').trim();
  const description = out.includes('<meta name="description"') || !h1 ? ''
    : `<meta name="description" content="${escape(h1.replace(/&amp;/g, '&'))}">\n`;
  out = out.replace('</head>', `${description}${ICON}\n</head>`);
  if (groups) {
    if (!/<body[^>]*>/.test(out)) throw new Error('the page has no <body> to carry the site bar');
    out = out.replace(/<body[^>]*>/, (m) => `${m}\n${siteBar(groups, chrome ? chrome.trigger : '')}`)
      .replace('</body>', `${chrome ? `${chrome.dialog}\n${chrome.script}\n` : ''}<script defer src="/js/nav.js"></script>\n</body>`);
  }
  // what the page loads: a script, or a link that fetches (a stylesheet, an icon, a preload or a
  // preconnect); a canonical or alternate address names the site itself and loads nothing
  const loads = (tag) => /^<script\b/.test(tag) || !/\brel="(?:canonical|alternate)"/.test(tag);
  // a link that names its address on the site takes it there: the other language lives at
  // /<lang>/benchmarks/memory/..., not beside the page as in the file pair
  out = out.replace(/<a\b([^>]*?)\bhref="[^"]*"([^>]*?)\bdata-site-href="([^"]+)"/g,
    (m, before, between, site) => `<a${before}href="${site}"${between}data-site-href="${site}"`);
  const remote = [...out.matchAll(/<(?:script|link)\b[^>]*\b(?:src|href)="(https?:\/\/[^"]+)"[^>]*>/g)]
    .find((m) => loads(m[0]) && !m[1].startsWith(`${SITE}/`));
  if (remote) throw new Error(`the page still loads ${remote[1]} from another origin`);
  return out;
}

// Copy each library into the site's static tree, refusing a version the page does not pin.
export function copyLibraries(modules, root) {
  for (const lib of LIBRARIES) {
    const pkg = path.join(modules, lib.name, 'package.json');
    if (!fs.existsSync(pkg)) throw new Error(`no ${lib.name} at ${pkg}; run: npm ci`);
    const { version } = JSON.parse(fs.readFileSync(pkg, 'utf8'));
    if (version !== VERSIONS[lib.name]) {
      throw new Error(`${lib.name} ${version} is installed and the page pins ${VERSIONS[lib.name]}`);
    }
    const to = path.join(root, lib.served);
    fs.mkdirSync(path.dirname(to), { recursive: true });
    fs.copyFileSync(path.join(modules, lib.file), to);
  }
}
