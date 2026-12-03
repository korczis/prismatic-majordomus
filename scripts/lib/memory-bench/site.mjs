// The memory benchmark page as majordomus.dev serves it. The page the artifact carries loads its
// three libraries from a CDN; the site loads nothing from another origin (scripts/site-check,
// check 8), so here each library is served from the site's own /js/bench/, copied from the
// installed node_modules at the version the page pins, and a page that still names another
// origin is refused rather than published.

import fs from 'node:fs';
import path from 'node:path';
import { VERSIONS } from './page.mjs';

// Each library: the CDN address the page writes, the installed file, and where the site serves it.
export const LIBRARIES = [
  { name: 'echarts', file: 'echarts/dist/echarts.min.js', served: '/js/bench/echarts.min.js' },
  { name: 'flowbite', file: 'flowbite/dist/flowbite.min.js', served: '/js/bench/flowbite.min.js' },
  { name: 'alpinejs', file: 'alpinejs/dist/cdn.min.js', served: '/js/bench/alpine.min.js' },
  { name: 'mermaid', file: 'mermaid/dist/mermaid.min.js', served: '/js/bench/mermaid.min.js' },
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
export function siteBar(groups) {
  const links = groups.map((g) => `<li><a class="block rounded-lg px-3 py-2 hover:bg-[var(--mj-sunken)]" href="${escape(g.href)}">${escape(g.label)}</a></li>`).join('');
  return `<nav class="border-b border-[var(--mj-line)] bg-[var(--mj-raised)]" aria-label="majordomus.dev">
<div class="mx-auto flex max-w-screen-xl flex-wrap items-center justify-between gap-2 px-4 py-2 sm:px-6">
<a href="/" class="flex items-center gap-2 font-semibold"><img src="/favicon.svg" alt="" class="h-6 w-6">Majordomus</a>
<button data-collapse-toggle="navbar-main" type="button" class="inline-flex h-10 w-10 items-center justify-center rounded-lg hover:bg-[var(--mj-sunken)] md:hidden" aria-controls="navbar-main" aria-expanded="false"><span class="sr-only">Menu</span><span aria-hidden="true">☰</span></button>
<ul id="navbar-main" class="hidden w-full flex-col text-sm md:flex md:w-auto md:flex-row md:gap-1">${links}</ul>
</div></nav>`;
}

// The page with every library it loads served from the site; refused when one of `libraries`
// is not loaded, or when another origin remains.
export function selfHosted(html, groups = null, { libraries = LIBRARIES } = {}) {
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
    out = out.replace(/<body[^>]*>/, (m) => `${m}\n${siteBar(groups)}`)
      .replace('</body>', '<script defer src="/js/nav.js"></script>\n</body>');
  }
  // what the page loads: a script, or a link that fetches (a stylesheet, an icon, a preload or a
  // preconnect); a canonical or alternate address names the site itself and loads nothing
  const loads = (tag) => /^<script\b/.test(tag) || !/\brel="(?:canonical|alternate)"/.test(tag);
  const remote = [...out.matchAll(/<(?:script|link)\b[^>]*\b(?:src|href)="(https?:\/\/[^"]+)"[^>]*>/g)].find((m) => loads(m[0]));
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
