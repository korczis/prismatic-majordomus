// The UI tooling's own tests: the discovery, the static scanner, the build's normalisations,
// the contrast arithmetic and what the audit does with a load. A built site is a fixture of
// files, a theme a fixture of CSS and a browser a fixture of scripted loads, so every claim
// here is made against one rather than against the repository's own.
// Run by `scripts/ui test`; the behaviour end to end is test/cases/85_ui_conformance.sh.
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import assert from 'node:assert/strict';

import { breakpointsFromCss, commonPrefix, criticalWidths, discoverPages, languageSample, tierPages, viewports, REFLOW_FLOOR } from './ui-discover.mjs';
import { alignCells, escapes, nameTaskCheckboxes, normalise, normaliseRendered, plainClasses, scan, scrollingTags, tags, textOf } from './ui-static.mjs';
import { contrast, enforce, measure, raise, MINIMUM } from './ui-contrast.mjs';
import { sample, siblingFamilies } from './ui-routes.mjs';
import { compare, cut, fragment, GENERATED, VERSION_SLOT } from './ui-navbar.mjs';
import { audit, auditPage, bareIssueIds, isUiRoute, rawMarkdown } from './ui-audit.mjs';

const tests = [];
const test = (name, fn) => tests.push([name, fn]);
// a test that cannot run here says why, and is counted as neither passed nor failed
const SKIPPED = Symbol('skipped');
const skip = (why) => ({ [SKIPPED]: why });

test('opening lines count intervening text and quoted attributes exactly once', () => {
  const text = '\r\n<div title=">\n">\r\n<a></a><span>\n\n</span></div>\n<hr>';
  assert.deepEqual(tags(text).map(({ name, line }) => [name, line]), [
    ['div', 2], ['a', 4], ['span', 4], ['hr', 7],
  ]);
  assert.deepEqual(tags('plain text'), []);
});

test('one scan retains tag, class and escape findings in diagnostic order', () => {
  const page = [
    '<div class="overflow-x-auto box">',
    '  <span class="sr-only">offscreen</span></div>',
    '<div class="ready" tabindex="0"></div>',
    '<style>.box{overflow-x:auto}.ready{overflow-x:scroll}</style>',
  ].join('\n');
  assert.deepEqual(scan(page).map(({ rule, line }) => [rule, line]), [
    ['ui.scrollable-region-focusable', 1],
    ['ui.scrollable-class-declared', 4],
    ['ui.positioned-escapes-scroller', 2],
  ]);
  assert.deepEqual(escapes(page), scan(page).slice(-1));
});

// ------------------------------------------------------------------ language copies
test('a language copy is sampled per section at the root and under a mount alike', () => {
  const site = mkdtempSync(join(tmpdir(), 'mj-lang-'));
  try {
    mkdirSync(join(site, 'i18n'));
    mkdirSync(join(site, 'public'));
    writeFileSync(join(site, 'i18n', 'languages.json'), JSON.stringify({ source: 'en', languages: ['en', 'cs'] }));
    const keep = languageSample(join(site, 'public'));
    const routes = [
      '/docs/guarantees/a/', '/docs/guarantees/b/',
      '/docs/cs/guarantees/a/', '/docs/cs/guarantees/b/', '/docs/cs/guarantees/c/', '/docs/cs/adrs/x/',
      '/cs/', '/cs/roadmap/', '/cs/roadmap/now/',
    ];
    assert.deepEqual(routes.filter(keep), [
      '/docs/guarantees/a/', '/docs/guarantees/b/',
      '/docs/cs/guarantees/a/', '/docs/cs/adrs/x/',
      '/cs/', '/cs/roadmap/', '/cs/roadmap/now/',
    ], 'the source keeps every page; a copy keeps the first of each section at each depth, mounted or not');
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

test('a directory with no i18n beside it is sampled by the repository\'s declaration', () => {
  // the served documentation is built into target/web/docs: nothing beside it declares the
  // languages, and a sampler that knew none kept every page of every copy
  const web = mkdtempSync(join(tmpdir(), 'mj-web-'));
  try {
    mkdirSync(join(web, 'docs'));
    const keep = languageSample(join(web, 'docs'));
    const routes = ['/docs/cs/guarantees/', '/docs/cs/guarantees/a/', '/docs/cs/guarantees/b/', '/docs/guarantees/b/'];
    assert.deepEqual(routes.filter(keep), ['/docs/cs/guarantees/', '/docs/cs/guarantees/a/', '/docs/guarantees/b/'],
      'the copy is still sampled: its index and its first record page, every source page');
  } finally {
    rmSync(web, { recursive: true, force: true });
  }
});

// ------------------------------------------------------------------ route sampling
test('dozens of sibling families that differ in one segment are one renderer, sampled once', () => {
  const families = {};
  for (let k = 0; k < 29; k++) families[`/cockpit/objects/k${String(k).padStart(2, '0')}/*`] = [`/cockpit/objects/k${String(k).padStart(2, '0')}/a`, `/cockpit/objects/k${String(k).padStart(2, '0')}/b`];
  families['/cockpit/graphs/*'] = ['/cockpit/graphs/1', '/cockpit/graphs/2'];
  families['/cockpit/commands/*'] = ['/cockpit/commands/a'];
  const groups = siblingFamilies(families, 4);
  assert.equal(groups.filter((g) => g.length > 1).length, 1, 'the 29 kinds form one group');
  assert.equal(groups.filter((g) => g.length === 1).length, 2, 'a handful of hand-written siblings stay apart');
  const visited = sample({ document: true, entry: '/cockpit', navigation: [], families }, 4);
  const objects = visited.filter((r) => r.startsWith('/cockpit/objects/'));
  assert.equal(objects.length, 8, 'twice the sample, spread over the kinds');
  assert.ok(objects.includes('/cockpit/objects/k00/a') && objects.includes('/cockpit/objects/k28/a'), 'first and last kind');
  assert.ok(visited.includes('/cockpit/graphs/1') && visited.includes('/cockpit/commands/a'));
});

test('a few sibling families are each sampled in full, as before', () => {
  const families = { '/cockpit/a/*': ['/cockpit/a/1'], '/cockpit/b/*': ['/cockpit/b/1'], '/cockpit/c/*': ['/cockpit/c/1'] };
  assert.equal(siblingFamilies(families, 4).every((g) => g.length === 1), true);
});

// ------------------------------------------------------------------ the static scanner
test('a scrolling box a keyboard cannot reach is a failure, and one it can is not', () => {
  assert.equal(scan('<div class="overflow-x-auto"><table></table></div>').length, 1);
  assert.equal(scan('<div class="overflow-x-auto" tabindex="0"></div>').length, 0);
  assert.equal(scan('<a class="overflow-x-auto">x</a>').length, 0, 'a link is already focusable');
});

test('which elements the theme makes scroll is read from the stylesheet, in either dialect', () => {
  assert.deepEqual(
    scrollingTags('.format :where(pre):not(:where([class~=not-format] *)) { overflow-x: auto }'),
    ['pre'],
  );
  assert.deepEqual(scrollingTags('.x pre, .y table { overflow-x: scroll }'), ['pre', 'table']);
  assert.deepEqual(scrollingTags('.card { overflow-y: auto }'), [], 'the other axis is not this');
});

test('an arbitrary variant scrolls the descendant it names, not the element carrying it', () => {
  assert.deepEqual(scan('<article class="format [&_pre]:overflow-x-auto"></article>'), [],
    'the article does not scroll; its pre does, and the stylesheet says so');
  assert.equal(scan('<div class="overflow-x-auto"></div>').length, 1);
});

test('an absolutely positioned box inside a scroller that is not a containing block escapes it', () => {
  const caught = escapes('<div class="overflow-x-auto"><table><caption class="sr-only">c</caption></table></div>');
  assert.equal(caught.length, 1);
  assert.equal(caught[0].rule, 'ui.positioned-escapes-scroller');
  assert.match(caught[0].detail, /<caption>/);
  assert.deepEqual(
    escapes('<div class="relative overflow-x-auto"><table><caption class="sr-only">c</caption></table></div>'),
    [],
    'the scroller positions it, so it stays inside',
  );
});

test('a containing block between the scroller and the box is enough; a sibling of it is not', () => {
  assert.deepEqual(
    escapes('<div class="overflow-x-auto"><div class="relative"><span class="absolute">x</span></div></div>'),
    [],
    'the inner wrapper holds it',
  );
  assert.equal(
    escapes('<div class="overflow-x-auto"><div class="relative"></div><span class="absolute">x</span></div>').length,
    1,
    'a wrapper that closed before the span holds nothing',
  );
});

test('the escape check reads the resting state, not a variant', () => {
  assert.deepEqual(plainClasses('class="sr-only focus:not-sr-only focus:absolute sm:relative"'), ['sr-only']);
  assert.deepEqual(
    escapes('<div class="overflow-x-auto"><a class="text-sm focus:absolute">skip</a></div>'),
    [],
    'it is only positioned while focused, and then it is not in the scrolled content',
  );
});

test('a scroller with nothing positioned in it, and a positioned box outside one, are both fine', () => {
  assert.deepEqual(escapes('<div class="overflow-x-auto"><table><tr><td>x</td></tr></table></div>'), []);
  assert.deepEqual(escapes('<div><span class="sr-only">x</span></div><div class="overflow-x-auto"></div>'), []);
});

test('the escape is reported through scan, beside the offences it already finds', () => {
  const found = scan('<div class="overflow-x-auto" tabindex="0"><caption class="sr-only">c</caption></div>');
  assert.equal(found.length, 1, 'the tab order is satisfied; the containing block is not');
  assert.equal(found[0].rule, 'ui.positioned-escapes-scroller');
});

test('a page that declares a scrolling class it does not use has nothing wrong with it', () => {
  const page = '<style>.scroll { overflow-x: auto }</style><p>nothing scrolls here</p>';
  assert.deepEqual(scan(page), [], 'a class with no carrier is not a finding');
  const used = '<style>.scroll { overflow-x: auto }</style><div class="scroll"></div>';
  assert.equal(scan(used).length, 1, 'a carrier without a tabindex still is');
});

test('a document carrying its own stylesheet is judged by that stylesheet', () => {
  const page = '<style>.scroll { overflow-x: auto }</style><div class="scroll" tabindex="0"></div><pre></pre>';
  assert.deepEqual(scan(page, { scrollingTagNames: ['pre'] }), [],
    'the theme of some other page does not apply here');
});

test('normalising is idempotent and leaves a declared tabindex alone', () => {
  const once = normalise('<pre>a</pre><table></table><pre tabindex="-1"></pre>', { scrollingTagNames: ['pre', 'table'] });
  assert.equal(once.changed, 2);
  assert.match(once.text, /<pre tabindex="0">a<\/pre>/);
  assert.equal(normalise(once.text, { scrollingTagNames: ['pre', 'table'] }).changed, 0);
});

test('a task checkbox is named from the text beside it, and its tag stays a tag', () => {
  const r = nameTaskCheckboxes('<li><input disabled="" type="checkbox" checked=""/>ship it');
  assert.match(r.text, /aria-label="ship it — done"/);
  assert.doesNotMatch(r.text, /checkbox"\/ /, 'the self-closing slash is not an attribute');
  assert.equal(nameTaskCheckboxes(r.text).changed, 0);
});

test('a checkbox inside a label is left alone, and an arrow function is not a tag boundary', () => {
  const label = '<label><input type="checkbox" checked x-on:change="off.filter(x => x !== 5)" class="h">'
    + '<span>met</span></label>';
  assert.equal(nameTaskCheckboxes(label).changed, 0, 'a labelled control already has a name');
  assert.equal(nameTaskCheckboxes(label).text, label);
});

test('a Markdown table keeps its alignment and loses its inline style', () => {
  const page = '<table><thead><tr><th>source</th><th style="text-align: right">before</th></tr></thead>'
    + '<tbody><tr><td class="n" style="text-align:center;">a</td><td style="text-align: left">b</td></tr></tbody></table>';
  const r = alignCells(page);
  assert.equal(r.changed, 3);
  assert.doesNotMatch(r.text, /style=/, 'no inline style is left');
  assert.match(r.text, /<th class="text-right">before<\/th>/);
  assert.match(r.text, /<td class="n text-center">a<\/td>/);
  assert.match(r.text, /<td class="text-left">b<\/td>/);
  assert.equal(textOf(r.text), textOf(page), 'the reader sees the same words');
  assert.equal(alignCells(r.text).changed, 0, 'a second pass changes nothing');
});

test('an inline style a renderer did not write is left for the check to refuse', () => {
  for (const kept of [
    '<td style="color: red">a</td>',
    '<td style="text-align: right; color: red">a</td>',
    '<td style="text-align: justify">a</td>',
    '<p style="text-align: right">a</p>',
    '<td data-x="a > b" style="width: 3em">a</td>',
  ]) {
    const r = alignCells(kept);
    assert.equal(r.changed, 0, kept);
    assert.equal(r.text, kept);
  }
});

test('a normalisation that changed what the page says is refused, not written', () => {
  const page = '<li><input type="checkbox">do the thing<pre>code</pre>';
  const r = normaliseRendered(page, { scrollingTagNames: ['pre'] });
  assert.equal(textOf(r.text), textOf(page), 'the reader sees the same words');
  assert.equal(r.scrolling, 1);
  assert.equal(r.named, 1);
  assert.equal(r.aligned, 0);
  const table = normaliseRendered('<td style="text-align: right">3</td>');
  assert.equal(table.aligned, 1);
  assert.equal(table.text, '<td class="text-right">3</td>');
});

// ------------------------------------------------------------------ contrast
test('the contrast ratio is the one WCAG defines', () => {
  assert.equal(Math.round(contrast('#000', '#fff')), 21);
  assert.equal(Math.round(contrast('#fff', '#fff')), 1);
});

test('a colour is darkened only as far as the threshold, and no further', () => {
  const raised = raise('#22A4E6', '#F8F9FA');
  assert.ok(contrast(raised, '#F8F9FA') >= MINIMUM, raised);
  assert.ok(contrast(raised, '#F8F9FA') < MINIMUM + 0.1, `${raised} overshot`);
  assert.equal(raise('#111111', '#F8F9FA'), '#111111', 'a colour that passes is untouched');
});

test('a palette is raised to the threshold, keeps its ground, and settles in one pass', () => {
  const css = '.z-l-code { color: #5C6166; background-color: #F8F9FA; }\n.z-l-1 { color: #22A4E6; }\n';
  const first = enforce(css);
  assert.equal(first.background, '#F8F9FA');
  assert.match(first.css, /background-color: #F8F9FA/, 'the reference is never moved');
  assert.equal(measure(first.css).colours.filter((c) => c.ratio < MINIMUM).length, 0);
  assert.equal(enforce(first.css).changed, 0);
});

function fixture() {
  const root = mkdtempSync(join(tmpdir(), 'mj-ui-'));
  const write = (rel, body) => {
    const path = join(root, rel);
    mkdirSync(join(path, '..'), { recursive: true });
    writeFileSync(path, body);
  };
  return { root, write };
}

test('a directory with an index and a stray html file are both routes', () => {
  const { root, write } = fixture();
  write('index.html', '<h1>home</h1>');
  write('docs/index.html', '<h1>docs</h1>');
  write('docs/cli/index.html', '<h1>cli</h1>');
  write('render-test.html', '<h1>x</h1>');
  const routes = discoverPages(root).map((p) => p.route);
  assert.deepEqual(routes, ['/', '/docs/', '/docs/cli/', '/render-test.html']);
  rmSync(root, { recursive: true, force: true });
});

test('a sitemap of bare paths is read, as a build for a mount writes it', () => {
  const { root, write } = fixture();
  write('index.html', '<h1>docs</h1>');
  write('context/index.html', '<h1>context</h1>');
  write('sitemap.xml', '<urlset><url><loc>/docs/</loc></url><url><loc>/docs/context/</loc></url></urlset>');
  const pages = discoverPages(root);
  assert.deepEqual(pages.map((p) => p.route), ['/', '/context/']);
  assert.ok(pages.every((p) => p.published), 'a bare-path sitemap still names its pages');
});

test('a page the sitemap names but the build did not render is reported, not dropped', () => {
  const { root, write } = fixture();
  write('index.html', '<h1>home</h1>');
  write('sitemap.xml', '<urlset><url><loc>https://x.test/</loc></url><url><loc>https://x.test/gone/</loc></url></urlset>');
  const pages = discoverPages(root);
  const gone = pages.find((p) => p.route === '/gone/');
  assert.ok(gone, 'the sitemap route is in the target set');
  assert.equal(gone.rendered, false);
  assert.equal(gone.published, true);
  const home = pages.find((p) => p.route === '/');
  assert.equal(home.rendered && home.published, true);
  rmSync(root, { recursive: true, force: true });
});

test('an orphan the sitemap does not name is still audited', () => {
  const { root, write } = fixture();
  write('index.html', '<h1>home</h1>');
  write('orphan/index.html', '<h1>orphan</h1>');
  write('sitemap.xml', '<urlset><url><loc>https://x.test/</loc></url></urlset>');
  const orphan = discoverPages(root).find((p) => p.route === '/orphan/');
  assert.ok(orphan, 'the orphan is audited');
  assert.equal(orphan.published, false);
  rmSync(root, { recursive: true, force: true });
});

test('a surface composed into a build at its mount is not the build\'s page, and only that mount', () => {
  const { root, write } = fixture();
  write('index.html', '<h1>home</h1>');
  write('ref/index.html', '<h1>another producer</h1>');
  write('ref/api/index.html', '<h1>another producer</h1>');
  write('reference/index.html', '<h1>a page of the site whose name begins like the mount</h1>');
  // the mounts come from the topology (mj_web_composed); without them every page is the build's
  assert.deepEqual(discoverPages(root).map((p) => p.route), ['/', '/ref/', '/ref/api/', '/reference/']);
  assert.deepEqual(discoverPages(root, ['/ref']).map((p) => p.route), ['/', '/reference/']);
  rmSync(root, { recursive: true, force: true });
});

test('breakpoints come from the emitted media queries, in pixels, deduplicated', () => {
  const { root, write } = fixture();
  write('app.css', '@media (min-width:40rem){.a{}}@media (min-width:640px){.b{}}@media (min-width:64rem){.c{}}');
  // 40rem and 640px are the same width: one breakpoint, not two
  assert.deepEqual(breakpointsFromCss(join(root, 'app.css')), [640, 1024]);
  rmSync(root, { recursive: true, force: true });
});

test('a theme that adds a breakpoint adds a viewport, without this file changing', () => {
  const before = viewports([640, 1024]);
  const after = viewports([640, 900, 1024]);
  assert.ok(after.includes(900) && after.includes(899), 'the new boundary and the pixel below it');
  assert.ok(before.every((w) => after.includes(w)), 'and nothing already audited is lost');
});

test('every plan starts at the reflow floor and never below it', () => {
  const widths = viewports([320, 640]);
  assert.equal(widths[0], REFLOW_FLOOR);
  assert.ok(widths.every((w) => w >= REFLOW_FLOOR), 'a viewport under the floor is not audited');
});

test('the widths are sorted, unique, and hold each boundary with its neighbour below', () => {
  const widths = viewports([640, 768]);
  assert.deepEqual(widths, [...new Set(widths)].sort((a, b) => a - b));
  for (const b of [640, 768]) {
    assert.ok(widths.includes(b) && widths.includes(b - 1), `${b} and ${b - 1}`);
  }
});

test('a site published under a base path is compared at its own root', () => {
  const { root, write } = fixture();
  write('index.html', '<h1>home</h1>');
  write('docs/index.html', '<h1>docs</h1>');
  write('sitemap.xml',
    '<urlset><url><loc>https://x.test/project/</loc></url>' +
    '<url><loc>https://x.test/project/docs/</loc></url></urlset>');
  const pages = discoverPages(root);
  assert.deepEqual(pages.map((p) => p.route), ['/', '/docs/']);
  assert.ok(pages.every((p) => p.rendered && p.published), 'both mechanisms name the same routes');
  rmSync(root, { recursive: true, force: true });
});

test('the base path is the prefix every entry shares, and a site at the root has none', () => {
  assert.equal(commonPrefix(['/project/', '/project/docs/']), '/project/');
  assert.equal(commonPrefix(['/', '/docs/']), '');
  assert.equal(commonPrefix(['/a/x/', '/b/y/']), '');
});

test('every page is visited, and the sweep is spent on one page per section', () => {
  const widths = viewports([640, 1024]);
  const pages = tierPages(
    ['/', '/docs/', '/docs/cli/', '/docs/schemas/', '/skills/', '/skills/deploy/'].map((route) => ({ route })),
    widths,
  );
  assert.equal(pages.length, 6, 'no page is dropped');
  assert.ok(pages.every((p) => p.widths.length > 0), 'no page is visited at no width');
  const sweeps = pages.filter((p) => p.tier === 'sweep').map((p) => p.route);
  assert.deepEqual(sweeps, ['/', '/docs/', '/skills/'], 'the first page of each section');
  const later = pages.find((p) => p.route === '/docs/cli/');
  assert.deepEqual(later.widths, criticalWidths(widths));
  assert.ok(later.why.includes('docs'), later.why);
});

test('the critical widths always hold the reflow floor and the desktop end', () => {
  const widths = criticalWidths(viewports([640, 768, 1024]));
  assert.equal(widths[0], REFLOW_FLOOR);
  assert.equal(widths[widths.length - 1], 1440);
});

test('a new section brings its own sweep without a list changing', () => {
  const widths = viewports([640]);
  const before = tierPages([{ route: '/' }, { route: '/docs/' }], widths);
  const after = tierPages([{ route: '/' }, { route: '/docs/' }, { route: '/reports/' }], widths);
  assert.equal(before.filter((p) => p.tier === 'sweep').length, 2);
  assert.equal(after.filter((p) => p.tier === 'sweep').length, 3);
  assert.equal(after.find((p) => p.route === '/reports/').tier, 'sweep');
});

// ------------------------------------------------------------------ the site's bar
const builtPage = (origin) => `<html><body><a href="#main">skip</a>
<nav class="sticky" aria-label="Main"><a href="${origin}/">Majordomus <span data-release="0.27.0" data-version-role="stable" title="The stable release">v0.27.0</span> <span class="p" data-prerelease="1.0.0-alpha.3" data-version-role="prerelease" title="t">pre-release v1.0.0-alpha.3</span></a>
<!-- a comment of the build -->
<a href="#site-map-1">All 9 pages</a></nav><main><nav aria-label="Other">x</nav></main></body></html>`;

test('the bar is cut out of a built page as its first nav, by its place, and nothing after it', () => {
  const bar = cut(builtPage('https://example.test'));
  assert.ok(bar.startsWith('<nav class="sticky" aria-label="Main">') && bar.endsWith('</nav>'));
  assert.ok(!bar.includes('Other'));
  // found by its place, not its label: a translated page renames the landmark
  assert.ok(cut('<html><body><nav aria-label="Primary">x</nav><nav aria-label="Other"></nav></body></html>').includes('Primary'));
  assert.equal(cut('<html><body><p>no bar</p></body></html>'), null);
});

test('the copy leaves the version to the executable, drops the build\'s comments and leads the site map to the site', () => {
  const f = fragment(builtPage('https://example.test'), 'https://example.test');
  assert.ok(f.startsWith(GENERATED));
  // the badge names the executable's build, and says so; the site's pre-release is not carried
  assert.ok(f.includes(`data-release="${VERSION_SLOT}" data-version-role="build" `
    + `title="The version of the executable serving this page">v${VERSION_SLOT}<`), f);
  assert.ok(!f.includes('data-prerelease') && !f.includes('1.0.0-alpha.3'), f);
  assert.ok(!f.includes('0.27.0') && !f.includes('a comment of the build'), f);
  assert.ok(f.includes('href="https://example.test/#site-map-1"'), f);
  assert.ok(!f.includes('href="#'), f);
});

test('a badge that does not say its role is refused rather than cut into a bar with no slot', () => {
  const page = '<html><body><nav aria-label="Main"><a href="https://example.test/">'
    + '<span data-release="0.27.0">v0.27.0</span></a></nav></body></html>';
  assert.throws(() => fragment(page, 'https://example.test'), /data-version-role="stable"/);
});

test('a site built for another origin is refused, never copied', () => {
  assert.throws(() => fragment(builtPage('/docs'), 'https://example.test'), /another origin/);
  assert.throws(() => fragment('<html></html>', 'https://example.test'), /no <nav/);
});

test('two bars are compared element by element: a class, a box past a pixel, a style, a missing element', () => {
  const el = (over = {}) => ({ path: 'nav', tag: 'nav', cls: 'a', id: '', label: 'Main', text: '', hidden: false,
    box: [0, 0, 100, 73], style: { 'font-size': '16px', color: 'rgb(0, 0, 0)' }, ...over });
  assert.deepEqual(compare([el()], [el({ box: [0, 0, 101, 73] })]), [], 'one pixel is rounding');
  const d = compare([el(), el({ path: 'nav>a[0]', tag: 'a' })],
    [el({ cls: 'b', box: [0, 0, 100, 67], style: { 'font-size': '14px', color: 'rgb(0, 0, 0)' } })]);
  assert.ok(d.some((x) => /cls is "b" on the UI, "a" on the site/.test(x)), d.join('\n'));
  assert.ok(d.some((x) => /box 0,0,100,67 on the UI, 0,0,100,73 on the site/.test(x)), d.join('\n'));
  assert.ok(d.some((x) => /font-size is 14px on the UI, 16px on the site/.test(x)), d.join('\n'));
  assert.ok(d.some((x) => /nav>a\[0\]: only the site has this element/.test(x)), d.join('\n'));
  assert.deepEqual(compare(null, [el()]), ['the site page has no <nav aria-label="Main">']);
});

// ------------------------------------------------------------------ the audit's navigation
// A browser is a fixture too: a page whose goto answers from a script, and a browser that hands
// such pages out, so what the audit does with a slow, refused or cold load is shown without a
// server. Every goto of every page lands in one log, in the order the audit made it, and each
// answers on a later turn of the event loop, as a navigation does, so the tabs of a pool
// interleave rather than one draining the queue before the next has started.
const ORIGIN = 'http://audit.test';
const TIMEOUT = 'page.goto: Timeout 20000ms exceeded.\nCall log:\n  - navigating';
const REFUSED = 'page.goto: net::ERR_CONNECTION_REFUSED at http://audit.test/b/\nCall log:';
const answered = (status) => ({ status: () => status });
const visited = (g) => g.url && g.options.timeout === 20000;

function fakePage(answer, log = [], tab = 0) {
  return {
    removeAllListeners() {},
    on() {},
    async setViewportSize() {},
    async goto(url, options) {
      log.push({ tab, url, options });
      const n = log.filter((g) => g.url === url && g.tab === tab).length;
      await new Promise((resolve) => setImmediate(resolve));
      return answer(url, options, n);
    },
    async close() { log.push({ tab, closed: true }); },
  };
}

function fakeBrowser(answer) {
  const log = [];
  let tabs = 0;
  const context = {
    async newPage() { tabs += 1; return fakePage(answer, log, tabs - 1); },
  };
  const browser = { async newContext() { return context; }, async close() {} };
  return { log, launch: async () => browser };
}

test('a goto that times out is loaded once more, and the second load is measured', async () => {
  const log = [];
  const page = fakePage((url, options, n) => {
    if (n === 1) throw new Error(TIMEOUT);
    return answered(404);
  }, log);
  const visit = await auditPage(page, ORIGIN, '/docs/', 320);
  assert.equal(log.length, 2, 'the timed-out load is tried a second time');
  assert.deepEqual(visit.findings.map((f) => f.rule), ['page.status'],
    'a page that loads the second time is no page.unreachable');
});

test('a page that times out twice is unreachable, in as many attempts as loads', async () => {
  const log = [];
  const page = fakePage(() => { throw new Error(TIMEOUT); }, log);
  const visit = await auditPage(page, ORIGIN, '/docs/', 320);
  assert.equal(log.length, 2, 'two loads, and no third');
  assert.equal(visit.status, 0);
  // the count in the finding is the number of loads the log saw, not a number of its own
  assert.deepEqual(visit.findings, [{
    rule: 'page.unreachable',
    detail: `the page did not load in ${log.length} attempt(s): ` +
      'page.goto: Timeout 20000ms exceeded.',
  }]);
});

test('a refused connection is never loaded twice and is no finding about the page', async () => {
  const log = [];
  const page = fakePage(() => { throw new Error(REFUSED); }, log);
  await assert.rejects(auditPage(page, ORIGIN, '/b/', 320), /ERR_CONNECTION_REFUSED/,
    'the refusal reaches the run, which is what stops it');
  assert.equal(log.length, 1, 'a server that refused is not asked again');
});

test('a refused connection stops the run and says the server stopped answering', async () => {
  const { log, launch } = fakeBrowser((url, options) => {
    if (url === `${ORIGIN}/b/` && options.timeout === 20000) throw new Error(REFUSED);
    return answered(404);
  });
  const pages = ['/a/', '/b/', '/c/'].map((route) => ({ route, widths: [320], tier: 'sweep' }));
  const seen = [];
  const onVisit = (visit) => seen.push(visit.route);
  await assert.rejects(audit(ORIGIN, pages, { concurrency: 1, launch, onVisit }), {
    message: `the server at ${ORIGIN} stopped answering during the run, at /b/ ` +
      '(1 visit(s) measured); the audit cannot speak for the rest',
  });
  assert.deepEqual(seen, ['/a/'], 'no page is recorded unreachable for the server going away');
  assert.deepEqual(log.filter(visited).map((g) => g.url), [`${ORIGIN}/a/`, `${ORIGIN}/b/`],
    'the refusal is loaded once, and nothing after it');
});

test('a refusal in one tab of a pool stops every tab: none loads a page after it', async () => {
  let refusedAt = -1;
  const browser = fakeBrowser((url, options) => {
    if (url === `${ORIGIN}/b/` && options.timeout === 20000) {
      refusedAt = browser.log.length;
      throw new Error(REFUSED);
    }
    return answered(404);
  });
  const routes = ['/a/', '/b/', '/c/', '/d/', '/e/', '/f/', '/g/'];
  const pages = routes.map((route) => ({ route, widths: [320], tier: 'sweep' }));
  const seen = [];
  const onVisit = (visit) => seen.push(visit.route);
  await assert.rejects(
    audit(ORIGIN, pages, { concurrency: 2, launch: browser.launch, onVisit }),
    /stopped answering during the run, at \/b\//,
  );
  const tabs = new Set(browser.log.filter(visited).map((g) => g.tab));
  assert.equal(tabs.size, 2, 'the pool really was two tabs loading at once');
  assert.ok(refusedAt > 0, 'the refusal was answered');
  assert.deepEqual(browser.log.slice(refusedAt).filter(visited), [],
    'once the server has refused, no tab of the pool starts another load');
  assert.ok(seen.length < routes.length - 1, 'the rest of the plan is not measured');
  assert.ok(!seen.includes('/b/'), 'the refused page is no visit of its own');
});

test('every surface of the plan is warmed through its first page before any visit', async () => {
  const { log, launch } = fakeBrowser(() => answered(404));
  // the segments are this plan's, and none of them is a mount the repository serves: whatever
  // the audit warms, it read from the plan
  const routes = [
    '/', '/zeta/deep/', '/alpha/', '/zeta/', '/alpha/x/?q=1', '/omega?tab=1', '/omega/',
  ];
  const pages = routes.map((route) => ({ route, widths: [320, 1024], tier: 'sweep' }));
  const visits = await audit(ORIGIN, pages, { concurrency: 2, launch });
  assert.equal(visits.length, routes.length * 2, 'every visit is still made');
  const warm = log.filter((g) => g.tab === 0);
  assert.deepEqual(warm.map((g) => g.url ?? 'closed'),
    [ORIGIN, `${ORIGIN}/zeta/deep/`, `${ORIGIN}/alpha/`, `${ORIGIN}/omega?tab=1`, 'closed'],
    'the root, then the first planned route of each top-level segment, in plan order, once each');
  const firstVisit = log.findIndex((g) => g.tab > 0);
  assert.ok(firstVisit > log.findIndex((g) => g.tab === 0 && g.closed),
    'the warm tab is done before a worker loads');
});

test('a plan with one surface warms it alone, and one with none the root alone', async () => {
  const warmed = (log) => log.filter((g) => g.tab === 0 && g.url).map((g) => g.url);
  const one = fakeBrowser(() => answered(404));
  const report = [{ route: '/reports/a/', widths: [320] }];
  await audit(ORIGIN, report, { concurrency: 1, launch: one.launch });
  assert.deepEqual(warmed(one.log), [ORIGIN, `${ORIGIN}/reports/a/`]);
  const none = fakeBrowser(() => answered(404));
  await audit(ORIGIN, [{ route: '/', widths: [320] }], { concurrency: 1, launch: none.launch });
  assert.deepEqual(warmed(none.log), [ORIGIN], 'no segment of the plan, no surface of its own');
});

// links.bare-issue-id (I2914): an issue id of the plan on a /ui page is a link or a command to
// copy. The ids are the plan's list, handed in; nothing here knows what an id looks like.
test('the rule holds /ui pages and no other', () => {
  assert.ok(isUiRoute('/ui') && isUiRoute('/ui/idd') && isUiRoute('/ui/issues/I1'));
  assert.ok(!isUiRoute('/docs/') && !isUiRoute('/uigly/') && !isUiRoute('/'));
});

// a page whose evaluations answer by what they ask: the structure, the walk for bare ids (the
// one that is handed a list), the walk for markdown source, the engine's verdict
function scriptedPage({ bare = [], raw = [] } = {}) {
  const page = fakePage(() => answered(200));
  const asked = [];
  page.evaluate = async (what, given) => {
    const source = String(what);
    const about = Array.isArray(given) ? 'bare'
      : source.includes('axe.run') ? 'verdict'
        : typeof what === 'string' ? 'engine'
          : source.includes('landmarks') ? 'structure' : 'raw';
    asked.push(about);
    return {
      structure: { overflow: null, landmarks: { main: 1, nav: 1, h1: 1 }, headings: [], duplicate_ids: [], triggers: [] },
      verdict: { foreign: [], violations: [] },
      bare,
      raw,
    }[about];
  };
  page.asked = () => asked;
  return page;
}

test('a /ui page with a bare issue id fails the audit, naming the id and where it sits', async () => {
  const page = scriptedPage({ bare: [{ id: 'I0001', where: 'Scope', text: 'see I0001 for more' }] });
  const visit = await auditPage(page, ORIGIN, '/ui/idd', 320, { issueIds: ['I0001'] });
  assert.deepEqual(visit.findings.map((f) => f.rule), ['links.bare-issue-id']);
  assert.match(visit.findings[0].detail, /I0001.*in Scope/);
});

test('a page of another surface, or a run with no ids, is not walked for them', async () => {
  const docs = scriptedPage({ bare: [{ id: 'I0001', where: 'main', text: 'I0001' }] });
  assert.deepEqual((await auditPage(docs, ORIGIN, '/docs/', 320, { issueIds: ['I0001'] })).findings, []);
  assert.ok(!docs.asked().includes('bare'), 'the walk was not made');
  const none = scriptedPage({ bare: [{ id: 'I0001', where: 'main', text: 'I0001' }] });
  assert.deepEqual((await auditPage(none, ORIGIN, '/ui/idd', 320)).findings, []);
});

test('a linked id, a command to copy and a path segment are not bare; a loose id is', async () => {
  let chromium;
  try { ({ chromium } = await import('playwright')); } catch { return skip('playwright is not installed'); }
  const browser = await chromium.launch({ channel: 'chrome' }).catch(() => null);
  if (!browser) return skip('no browser');
  try {
    const page = await browser.newPage();
    await page.setContent(`<main>
      <p><a href="/ui/issues/I0001">I0001</a> <code>majordomus plan show I0002</code></p>
      <p>src/I0003 and feature/I0003-x are paths</p>
      <section aria-label="Scope"><p>blocked by I0004 today</p></section>
      <p hidden>I0005</p></main>`);
    const found = await bareIssueIds(page, ['I0001', 'I0002', 'I0003', 'I0004', 'I0005']);
    assert.deepEqual(found.map((f) => [f.id, f.where]), [['I0004', 'Scope']]);
  } finally {
    await browser.close();
  }
});

// text.raw-markdown (I3004): a record's prose is drawn, never its markdown source.
test('a /ui page that shows markdown source fails the audit, naming the mark and where it sits', async () => {
  const raw = [{ mark: '**every**', where: 'Objective', text: 'for **every** command' }];
  const visit = await auditPage(scriptedPage({ raw }), ORIGIN, '/ui/idd', 320);
  assert.deepEqual(visit.findings.map((f) => f.rule), ['text.raw-markdown']);
  assert.match(visit.findings[0].detail, /\*\*every\*\*.*in Objective/);
  const docs = await auditPage(scriptedPage({ raw }), ORIGIN, '/docs/', 320);
  assert.deepEqual(docs.findings, [], 'a page of another surface is not read for it');
});

test('a fence, a strong word and a code span are marks; drawn code and a lone star are not', async () => {
  let chromium;
  try { ({ chromium } = await import('playwright')); } catch { return skip('playwright is not installed'); }
  const browser = await chromium.launch({ channel: 'chrome' }).catch(() => null);
  if (!browser) return skip('no browser');
  try {
    const page = await browser.newPage();
    await page.setContent(`<main>
      <section aria-label="Fence"><p>\`\`\`sh</p></section>
      <section aria-label="Strong"><p>for **every** command</p></section>
      <section aria-label="Span"><p>run \`majordomus bench\` first</p></section>
      <p>run <code>a \`b\` **c**</code>, 2 * 3 ** 4, one \` alone</p><p hidden>**gone**</p></main>`);
    const found = await rawMarkdown(page);
    assert.deepEqual(found.map((f) => f.where), ['Fence', 'Strong', 'Span']);
  } finally {
    await browser.close();
  }
});

// the runner is the file's last statement: a test registered after it would never run
let failed = 0;
let skipped = 0;
for (const [name, fn] of tests) {
  try {
    const why = (await fn())?.[SKIPPED];
    if (why) skipped += 1;
    console.log(why ? `SKIP ${name} — ${why}` : `ok   ${name}`);
  } catch (error) {
    failed += 1;
    console.log(`FAIL ${name}\n     ${error.message}`);
  }
}
console.log(`ui: ${tests.length - failed - skipped} passed, ${failed} failed, ${skipped} skipped`);
process.exit(failed === 0 ? 0 : 1);
