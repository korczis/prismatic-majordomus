// scripts/lib/page-head.mjs, the last step of a page's head (I4871): the words it shortens, the
// titles it keeps apart, the structured data it writes and the files it draws. What the built
// site must hold afterwards is scripts/lib/share-check.test.mjs, which runs this step on a tree.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cpSync, mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { contentFacts, copyrightHolder, cut, hex, icon, main, markShapes, recordDates, scriptJson,
  summary, titles, typeOf, unbranded } from './page-head.mjs';
import { imageInfo } from './share-check.mjs';

const REPO = new URL('../../', import.meta.url).pathname;

test('a text is cut at a word, within its limit, with no dangling punctuation', () => {
  assert.equal(cut('short', 10), 'short');
  assert.equal(cut('one two, three four', 10), 'one two\u2026');
  assert.equal(cut('a (bracketed thing', 5), 'a\u2026');
  assert.equal(cut('unbreakable', 5), 'unbr\u2026');
  assert.ok([...cut('p\u0159\u00edli\u0161 \u017elu\u0165ou\u010dk\u00fd k\u016f\u0148 \u{1F40E} b\u011b\u017e\u00ed', 20)].length <= 20);
});

test('a summary ends with a whole sentence when one fills half of it', () => {
  assert.equal(summary('It is short.', 40), 'It is short.');
  assert.equal(summary('It says what it does. Then it goes on for rather longer than that.', 40), 'It says what it does.');
  assert.equal(summary('No. Then it goes on for rather longer than that limit allows.', 40), 'No. Then it goes on for rather longer\u2026');
  assert.equal(summary('Version 1.5 of the tool, e.g. the one that runs here now.', 40), 'Version 1.5 of the tool, e.g. the one\u2026');
});

test('the site\'s name is left out at either end, and kept when it is all there is', () => {
  assert.equal(unbranded('Rules \u2014 Site', 'Site'), 'Rules');
  assert.equal(unbranded('Site \u2014 A sentence', 'Site'), 'A sentence');
  assert.equal(unbranded('Site', 'Site'), 'Site');
});

test('a title is shortened only when it must be, and never into another page\'s', () => {
  const e = (id, title, more = {}) => ({ id, group: 'en', title, site: 'Site', section: '', slug: id, ...more });
  const of = (...entries) => Object.fromEntries(titles(entries, 30));
  assert.deepEqual(of(e('a', 'Rules \u2014 Site')), { a: 'Rules \u2014 Site' });
  assert.deepEqual(of(e('a', 'A title that fits without it \u2014 Site')), { a: 'A title that fits without it' });
  assert.deepEqual(of(e('a', 'The product sentence is never cut at all \u2014 Site', { home: true })),
    { a: 'The product sentence is never cut at all' });
  // one title in two sections: each names its own
  assert.deepEqual(of(e('a', 'Bench \u2014 Site', { section: 'Commands' }), e('b', 'Bench \u2014 Site', { section: 'Reference' })),
    { a: 'Bench \u2014 Commands', b: 'Bench \u2014 Reference' });
  // one section, one start: the words in which they differ stay
  const twins = of(e('a', 'A claim the gate refuses when it is stale'), e('b', 'A claim the gate refuses when it is false'));
  assert.notEqual(twins.a, twins.b);
  assert.match(twins.a, /\u2026 stale$/);
  assert.match(twins.b, /\u2026 false$/);
  // the same words throughout: the address tells them apart
  assert.deepEqual(of(e('web', 'Surface \u2014 Site'), e('web-two', 'Surface \u2014 Site')),
    { web: 'Surface \u2014 web', 'web-two': 'Surface \u2014 web-two' });
  // nothing does: the title stays whole, and share-check refuses the pair
  assert.deepEqual(of(e('a', 'Same', { slug: 's' }), e('b', 'Same', { slug: 's' })), { a: 'Same', b: 'Same' });
  // a language is its own group, and one title begins with the whole other
  assert.deepEqual(of(e('a', 'Bench'), e('b', 'Bench', { group: 'cs' })), { a: 'Bench', b: 'Bench' });
  for (const t of Object.values(of(e('a', 'One two three four five six seven'), e('b', 'One two three four five six seven eight')))) {
    assert.ok(t.length <= 30, t);
  }
});

test('no value can end its script element', () => {
  const out = scriptJson({ name: '</script><script>x()</script><!-- & \u2028' });
  assert.doesNotMatch(out, /[<>&\u2028]/);
  assert.equal(JSON.parse(out).name, '</script><script>x()</script><!-- & \u2028');
});

test('a page\'s type is its longest declared path\'s, unless it lists pages or is an essay', () => {
  const { types } = JSON.parse(readFileSync(join(REPO, 'site/data/page-head.json'), 'utf8'));
  const more = { ...types, paths: { ...types.paths, '/docs/cli/': 'WebPage' } };
  assert.equal(typeOf('/docs/mcp/', {}, types), 'TechArticle');
  assert.equal(typeOf('/docs/cli/x/', {}, more), 'WebPage');
  assert.equal(typeOf('/docs/', { children: true }, types), 'CollectionPage');
  assert.equal(typeOf('/teze/', { essay: true }, types), 'Article');
  assert.equal(typeOf('/map/', {}, types), 'WebPage');
});

test('a date is the record\'s or none', () => {
  assert.deepEqual(recordDates('---\ndate: 2026-09-05\n---\nupdated_at: 2026-09-09\n'), { published: '2026-09-05', modified: undefined });
  assert.deepEqual(recordDates('created_at: 2026-09-05\nupdated_at: "2026-09-06T01:02:03Z"\n'), { published: '2026-09-05', modified: '2026-09-06T01:02:03Z' });
  assert.deepEqual(recordDates('created_at: 2026-09-05\nupdated_at: 2026-09-01\n'), { published: '2026-09-05', modified: undefined });
  assert.deepEqual(recordDates('title: x\n  date: 2026-09-05\n'), { published: undefined, modified: undefined });
});

test('the holder is the licence\'s', () => {
  assert.equal(copyrightHolder('MIT\n\nCopyright (c) 2025-2026 Ada Example\n'), 'Ada Example');
  assert.throws(() => copyrightHolder('public domain'), /names no copyright holder/);
});

test('a colour of the design contract is given as hex', () => {
  assert.equal(hex('#fff'), '#ffffff');
  assert.equal(hex('#030712'), '#030712');
  assert.equal(hex('oklch(21% 0.034 264.665)'), '#101828');
  assert.throws(() => hex('rebeccapurple'), /neither hex nor oklch/);
});

test('the mark is drawn whole, the same every time, or refused', () => {
  const svg = (inner) => `<svg viewBox="0 0 10 10"><title>t</title><g stroke-width="2"><!-- <rect/> -->${inner}</g></svg>`;
  assert.deepEqual(markShapes(svg('<path d="M1 1h4v4H1V1"/>')).segments, [[1, 1, 5, 1], [5, 1, 5, 5], [5, 5, 1, 5], [1, 5, 1, 1]]);
  assert.deepEqual(markShapes(svg('<path d="m1 1 2 0l0 2Z"/><circle cx="5" cy="5" r="1"/>')),
    { size: 10, half: 1, segments: [[1, 1, 3, 1], [3, 1, 3, 3], [3, 3, 1, 1]], circles: [[5, 5, 1]] });
  assert.throws(() => markShapes(svg('<rect/>')), /cannot be drawn: <rect>/);
  assert.throws(() => markShapes(svg('<path d="M1 1C1 1 1 1 1 1"/>')), /the path command C/);
  assert.throws(() => markShapes('<svg/>'), /no viewBox or stroke-width/);
  const mark = readFileSync(join(REPO, 'share/design/brand/logo-mark.svg'), 'utf8');
  const drawn = icon(mark, 60, '#000000', '#ffffff');
  assert.deepEqual(imageInfo(drawn), { mime: 'image/png', width: 60, height: 60 });
  assert.ok(drawn.equals(icon(mark, 60, '#000000', '#ffffff')));
  assert.ok(!drawn.equals(icon(mark, 60, '#ffffff', '#ffffff')), 'the mark left no ink');
});

test('a content file gives its route, its record\'s dates and whether it is an essay', () => {
  const root = mkdtempSync(join(tmpdir(), 'page-head-'));
  try {
    const put = (rel, text) => { mkdirSync(dirname(join(root, rel)), { recursive: true }); writeFileSync(join(root, rel), text); };
    put('site/content/_index.md', '+++\ntitle = "h"\n+++\n');
    put('site/content/plan/I1.md', '+++\n[extra]\nsource = "i1.yaml"\n+++\n');
    put('site/content/plan/gone.md', '+++\n[extra]\nsource = "gone.yaml"\n+++\n');
    put('site/content/api.md', '+++\npath = "docs/api/x"\n[extra]\nsource = "src"\n+++\n');
    put('site/content/essay.md', '+++\n[extra.translations]\ncs = "esej/"\n+++\n');
    put('site/content/notes.txt', 'x');
    put('site/content/plain.md', 'no front matter');
    put('i1.yaml', 'created_at: 2026-09-05\n');
    const facts = contentFacts(root);
    assert.deepEqual([...facts.keys()].sort(), ['/', '/docs/api/x/', '/essay/', '/plain/', '/plan/gone/', '/plan/i1/']);
    assert.equal(facts.get('/plan/i1/').dates.published, '2026-09-05');
    assert.deepEqual(facts.get('/plan/gone/').dates, {});
    assert.equal(facts.get('/essay/').essay, true);
    assert.equal(facts.get('/plan/i1/').essay, false);
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('the command finishes a tree once, writes the same bytes again, and says what it cannot read', () => {
  const root = mkdtempSync(join(tmpdir(), 'page-head-'));
  const said = [];
  const { log, error } = console;
  console.log = (s) => said.push(s);
  console.error = (s) => said.push(s);
  try {
    for (const rel of ['site/data/page-head.json', 'site/i18n/languages.json', 'site/data/registry/design.json',
      'site/data/generated/project.json', 'LICENSE', 'share/design/brand/logo-mark.svg', 'docs/generated/web.json',
      'site/config.toml', 'apps/majordomus-cli/Cargo.toml']) cpSync(join(REPO, rel), join(root, rel));
    mkdirSync(join(root, 'site/content'), { recursive: true });
    const pub = join(root, 'site', 'public');
    const put = (route, html) => { mkdirSync(join(pub, route), { recursive: true }); writeFileSync(join(pub, route, 'index.html'), html); };
    const page = (title, route, extra = '') => `<html lang="en"><head>${extra}<title>${title}</title>\n<meta name="description" content="d">`
      + `<link rel="canonical" href="https://x.test/${route}">\n<meta property="og:type" content="website">\n`
      + '<meta property="og:site_name" content="S"><meta property="og:locale" content="en_US">'
      + `<meta property="og:title" content="${title}"><meta property="og:description" content="d">`
      + '<meta property="og:image" content="https://x.test/i.png"></head><body><h1>kept</h1></body></html>';
    put('', page('S', ''));
    put('docs', page('Docs', 'docs/'));
    put('docs/twin', page('Twin \u2014 S', 'docs/twin/'));
    put('adrs/twin', page('Twin \u2014 S', 'adrs/twin/', '<meta name="robots" content="noindex">'));
    put('rustdoc/x', page('Another generator\'s', 'rustdoc/x/'));
    put('old', '<html><head><title>Redirect</title></head></html>');
    writeFileSync(join(pub, '404.html'), '<html lang="en"><head><meta name="robots" content="noindex"><title>No</title><meta property="og:locale" content="en_US"></head></html>');
    const tree = () => ['index.html', 'docs/index.html', 'docs/twin/index.html', 'adrs/twin/index.html', 'rustdoc/x/index.html',
      'old/index.html', '404.html', 'site.webmanifest', 'images/apple-touch-icon.png'].map((f) => readFileSync(join(pub, f), 'latin1'));
    assert.equal(main([pub, '--root', root, '--base', 'https://x.test/']), 0);
    const first = tree();
    assert.equal(main([pub, '--root', root, '--base', 'https://x.test']), 0);
    assert.deepEqual(tree(), first);
    assert.match(said[0], /^ {2}5 page\(s\) .*; 5 written/);
    assert.match(said[1], /; 0 written/);
    const [home, docs, twin, adr, foreign, old, missing] = first;
    assert.match(home, /"@type":"SoftwareSourceCode".*"programmingLanguage":\["Rust","Bash"\]/);
    assert.match(docs, /"@type":"CollectionPage"/);
    assert.match(twin, /<title>Twin \u2014 Docs<\/title>|<title>Twin/);
    assert.match(twin, /article:section" content="Docs"/);
    assert.match(adr, /<meta name="robots" content="noindex"><title>/);
    assert.doesNotMatch(adr, /max-image-preview/);
    assert.match(twin, /<h1>kept<\/h1>/);
    assert.doesNotMatch(foreign, /ld\+json/);
    assert.doesNotMatch(old, /theme-color/);
    assert.match(missing, /theme-color/);
    assert.doesNotMatch(missing, /ld\+json/);
    writeFileSync(join(root, 'site/config.toml'), 'base_url = "https://x.test"\n');
    assert.equal(main(['--root', root]), 0);
    rmSync(join(root, 'LICENSE'));
    assert.equal(main([pub, '--root', root]), 12);
    assert.match(said.at(-1), /^page-head: .*LICENSE/);
  } finally {
    Object.assign(console, { log, error });
    rmSync(root, { recursive: true, force: true });
  }
});
