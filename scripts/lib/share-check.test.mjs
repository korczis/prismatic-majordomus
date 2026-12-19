// The share contract's validator (rule project.every-page-carries-its-share-contract), held to
// a fixture tree shaped like the built site: a valid tree passes, and each mutation the rule
// names is refused with its own finding, so the validator cannot pass by refusing everything
// nor by accepting everything.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync, readFileSync, copyFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { check, main, imageInfo, attributes, decode, parseHead, routeOf, foreignMounts,
  IMAGE_BUDGET, structuredData } from './share-check.mjs';
import { finish } from './page-head.mjs';
import { shareTags, sitemap } from './site-i18n.mjs';

const BASE = 'https://example.dev';
const LOCALES = { en: 'en_US', cs: 'cs_CZ' };
const REPO = new URL('../../', import.meta.url).pathname;
const DECLARED = JSON.parse(readFileSync(join(REPO, 'site', 'data', 'page-head.json'), 'utf8'));

function png(width, height, pad = 0) {
  const b = Buffer.alloc(33 + pad);
  b.writeUInt32BE(0x89504e47, 0); b.writeUInt32BE(0x0d0a1a0a, 4);
  b.writeUInt32BE(13, 8); b.write('IHDR', 12, 'ascii');
  b.writeUInt32BE(width, 16); b.writeUInt32BE(height, 20);
  return b;
}

/** A page's head as base.html and the i18n pass write it. */
function page({ lang = 'en', route, title = 'Features — Example', description = 'What it does.',
  canonical, alternates, extra = '', drop = [], robots = false, image = `/images${route}photo.png`,
  type = 'image/png', width = 1200, height = 630, body = '' }) {
  const self = `${BASE}${route}`;
  const canon = canonical ?? self;
  const en = route.startsWith('/cs/') ? route.slice(3) : route;
  const alts = alternates ?? [['en', `${BASE}${en}`], ['cs', `${BASE}/cs${en}`], ['x-default', `${BASE}${en}`]];
  const tags = [
    robots ? '<meta name="robots" content="noindex">' : '',
    `<title>${title}</title>`,
    `<meta name="description" content="${description}">`,
    `<link rel="canonical" href="${canon}">`,
    '<meta property="og:type" content="website">',
    '<meta property="og:site_name" content="Example">',
    `<meta property="og:locale" content="${LOCALES[lang]}">`,
    `<meta property="og:title" content="${title}">`,
    `<meta property="og:description" content="${description}">`,
    `<meta property="og:url" content="${canon}">`,
    `<meta property="og:image" content="${BASE}${image}">`,
    `<meta property="og:image:type" content="${type}">`,
    `<meta property="og:image:width" content="${width}">`,
    `<meta property="og:image:height" content="${height}">`,
    '<meta property="og:image:alt" content="Example — what it does">',
    '<meta name="twitter:card" content="summary_large_image">',
    `<meta name="twitter:image" content="${BASE}${image}">`,
    '<meta name="twitter:image:alt" content="Example — what it does">',
    ...alts.map(([l, h]) => `<link rel="alternate" hreflang="${l}" href="${h}">`),
    extra,
  ].filter((t) => t && !drop.some((d) => t.includes(`"${d}"`) || t.startsWith(`<${d}`)));
  const html = `<!doctype html>\n<html lang="${lang}">\n<head>\n<meta charset="utf-8">\n${tags.join('\n')}\n</head>\n<body>${body}</body>\n</html>\n`;
  return shareTags(html, LOCALES);
}

/** A repository with a built site, finished as scripts/site-build finishes it. `mutate` changes
 *  the pages before that last step and `after` the published tree behind it. */
function site(mutate = () => {}, after = () => {}) {
  const root = mkdtempSync(join(tmpdir(), 'share-check-'));
  const pub = join(root, 'site', 'public');
  const files = {
    'index.html': page({ route: '/', title: 'Example — a sentence' }),
    'cs/index.html': page({ lang: 'cs', route: '/cs/', title: 'Example — věta' }),
    'features/index.html': page({ route: '/features/' }),
    'cs/features/index.html': page({ lang: 'cs', route: '/cs/features/', title: 'Funkce — Example' }),
    'plan/I1/index.html': page({ route: '/plan/I1/', robots: true, title: 'I1 — Example' }),
    'cs/plan/I1/index.html': page({ lang: 'cs', route: '/cs/plan/I1/', robots: true, title: 'I1 — Example' }),
    '404.html': '<!doctype html><html lang="en"><head><meta name="robots" content="noindex"><title>Not found</title></head><body></body></html>',
    'old/index.html': `<!doctype html><html lang="en"><head><meta charset="utf-8"><link rel="canonical" href="${BASE}/features/"><meta http-equiv="refresh" content="0; url=${BASE}/features/"><title>Redirect</title></head><body></body></html>`,
    'rustdoc/x/index.html': '<!doctype html><html><head><title>x</title></head></html>',
    'sitemap.xml': `<urlset><url><loc>${BASE}/</loc></url><url><loc>${BASE}/cs/</loc></url><url><loc>${BASE}/features/</loc></url><url><loc>${BASE}/cs/features/</loc></url></urlset>`,
  };
  const assets = { 'images/features/photo.png': png(1200, 630) };
  mutate(files, assets);
  // every page's own photo, the pages a test adds included
  for (const text of Object.values(files)) {
    for (const [, photo] of (text ?? '').matchAll(/\/(images\/[^"]*photo\.png)"/g)) assets[photo] ??= png(1200, 630);
  }
  for (const [rel, text] of Object.entries(files)) {
    if (text === null) continue;
    mkdirSync(dirname(join(pub, rel)), { recursive: true });
    writeFileSync(join(pub, rel), text);
  }
  for (const [rel, buf] of Object.entries(assets)) {
    mkdirSync(dirname(join(pub, rel)), { recursive: true });
    writeFileSync(join(pub, rel), buf);
  }
  mkdirSync(join(root, 'docs', 'generated'), { recursive: true });
  writeFileSync(join(root, 'docs', 'generated', 'web.json'), JSON.stringify({ surfaces: [
    { id: 'rustdoc', kind: 'static-directory', mount: '/rustdoc', availability: 'both' },
    { id: 'app', kind: 'static-directory', mount: '/', availability: 'published-only' },
    { id: 'ui', kind: 'native-route', mount: '/ui', availability: 'served-only' },
    { id: 'docs', kind: 'static-directory', mount: '/docs', availability: 'served-only' },
  ] }));
  mkdirSync(join(root, '.ai', 'repo', 'ci'), { recursive: true });
  writeFileSync(join(root, '.ai', 'repo', 'ci', 'pages.yaml'),
    'deploy:\n  snapshots:\n    - surface: ui\n      artifact: target/web/ui\n    # a comment\n    - surface: nope\nother: 1\n');
  mkdirSync(join(root, 'site', 'i18n'), { recursive: true });
  writeFileSync(join(root, 'site', 'i18n', 'languages.json'), JSON.stringify({ source: 'en', languages: ['en', 'cs'], locales: LOCALES }));
  writeFileSync(join(root, 'site', 'config.toml'), `base_url = "${BASE}"\n`);
  const write = (rel, text) => { mkdirSync(dirname(join(root, rel)), { recursive: true }); writeFileSync(join(root, rel), text); };
  write('site/data/generated/project.json', JSON.stringify({ name: 'Example', short_name: 'Ex', repository_url: 'https://forge.example/x', requirements: ['bash 3.2 or newer'] }));
  write('LICENSE', 'MIT License\n\nCopyright (c) 2026 Ada Example\n');
  write('site/content/adrs/adr-1.md', '+++\ntitle = "x"\n[extra]\nsource = "adrs/1.md"\n+++\n');
  write('adrs/1.md', '---\nid: adr-1\ndate: 2026-09-05\nupdated_at: 2026-10-01T10:00:00Z\n---\n');
  for (const rel of ['site/data/page-head.json', 'site/data/registry/design.json', 'share/design/brand/logo-mark.svg']) {
    mkdirSync(dirname(join(root, rel)), { recursive: true });
    copyFileSync(join(REPO, rel), join(root, rel));
  }
  finish({ publicDir: pub, root, base: BASE });
  after((rel, change) => writeFileSync(join(pub, rel), change(readFileSync(join(pub, rel), 'utf8'))), pub);
  return { root, pub };
}

function judge(mutate, after) {
  const { root, pub } = site(mutate, after);
  try {
    return check({ publicDir: pub, base: BASE, locales: LOCALES, declared: DECLARED, foreign: foreignMounts(root) });
  } finally { rmSync(root, { recursive: true, force: true }); }
}

function refused(mutate, pattern, after) {
  const { findings } = judge(mutate, after);
  assert.ok(findings.some((f) => pattern.test(f)),
    `expected a finding matching ${pattern}, got:\n${findings.join('\n') || '(none)'}`);
}

test('a valid tree passes and its inventory is derived', () => {
  const { findings, inventory } = judge();
  assert.deepEqual(findings, []);
  assert.equal(inventory.content, 6);
  assert.equal(inventory.indexable, 4);
  assert.equal(inventory.noindex, 2);
  assert.equal(inventory.redirect, 1);
  assert.equal(inventory.error, 1);
  assert.equal(inventory.foreign, 1);
  assert.deepEqual(inventory.foreign_by_mount, { '/rustdoc/': 1 });
  assert.equal(inventory.share_assets, 6);
  assert.equal(inventory.sitemap, 4);
});

test('a new valid page and its copy pass without being named anywhere', () => {
  const { findings, inventory } = judge((f) => {
    f['essays/new/index.html'] = page({ route: '/essays/new/', title: 'New — Example' });
    f['cs/essays/new/index.html'] = page({ lang: 'cs', route: '/cs/essays/new/', title: 'Nové — Example' });
  });
  assert.deepEqual(findings, []);
  assert.equal(inventory.content, 8);
});

test('a new HTML file with no head contract is refused, not skipped', () => {
  refused((f) => { f['stray/index.html'] = '<html><body>hi</body></html>'; }, /^\/stray\/: no <\/head>/);
  refused((f) => { f['stray/index.html'] = '<html><body>hi</body></html>'; }, /^\/stray\/: no og:image$/);
});

for (const name of ['description', 'canonical', 'og:title', 'og:description', 'og:type', 'og:url',
  'og:site_name', 'og:locale', 'og:image', 'og:image:type', 'og:image:width', 'og:image:height',
  'og:image:alt', 'twitter:card', 'twitter:image', 'twitter:image:alt']) {
  test(`a content page without ${name} is refused`, () => {
    refused((f) => { f['features/index.html'] = page({ route: '/features/', drop: [name] }); },
      new RegExp(`^/features/: no ${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`));
  });
}

test('twitter:title and twitter:description are the finished og values', () => {
  const html = page({ route: '/features/', title: 'A &amp; B' });
  assert.match(html, /<meta name="twitter:title" content="A &amp; B">/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/' }).replace(/\n<meta name="twitter:title"[^>]*>/, ''); },
    /^\/features\/: no twitter:title$/);
});

test('a missing or empty title is refused', () => {
  refused((f) => { f['features/index.html'] = page({ route: '/features/', drop: ['title'] }); }, /0 <title> elements/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', title: ' ' }); }, /an empty <title>/);
});

test('a second canonical or a duplicated Open Graph singleton is refused; repeated alternates are not', () => {
  refused((f) => { f['features/index.html'] = page({ route: '/features/', extra: `<link rel="canonical" href="${BASE}/x/">` }); },
    /2 canonical elements/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', extra: '<meta property="og:title" content="Other">' }); },
    /2 og:title elements/);
  const { findings } = judge();
  assert.ok(!findings.some((f) => /og:locale:alternate/.test(f)));
});

test('a canonical naming the homepage, a missing page, a redirect or a chain is refused', () => {
  refused((f) => { f['features/index.html'] = page({ route: '/features/', canonical: `${BASE}/` }); }, /the canonical names the homepage/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', canonical: `${BASE}/gone/` }); }, /names a page the build does not hold/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', canonical: `${BASE}/old/` }); }, /names a redirect page/);
  refused((f) => { f['cs/features/index.html'] = page({ lang: 'cs', route: '/cs/features/', canonical: `${BASE}/plan/I1/` });
    f['plan/I1/index.html'] = page({ route: '/plan/I1/', robots: true, canonical: `${BASE}/cs/plan/I1/` }); },
  /names a page whose own canonical is/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', canonical: 'https://elsewhere.dev/features/' }); }, /is not on https:\/\/example\.dev/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', canonical: '/features/' }); }, /is not an absolute URL/);
});

test('og:url other than the canonical is refused', () => {
  refused((f) => { f['features/index.html'] = page({ route: '/features/' }).replace(/(og:url" content=")[^"]*/, `$1${BASE}/x/`); },
    /og:url .* is not the canonical/);
});

test('shareTags makes og:url the canonical a duplicate copy names', () => {
  const html = page({ lang: 'cs', route: '/cs/features/', canonical: `${BASE}/features/` })
    .replace(/(og:url" content=")[^"]*/, `$1${BASE}/cs/features/`);
  assert.match(shareTags(html, LOCALES), new RegExp(`og:url" content="${BASE}/features/"`));
});

test('a noindex page, an error page or a redirect in the sitemap is refused', () => {
  const add = (loc) => (f) => { f['sitemap.xml'] = f['sitemap.xml'].replace('</urlset>', `<url><loc>${BASE}${loc}</loc></url></urlset>`); };
  refused(add('/plan/I1/'), /lists .*plan\/I1\/, which is noindex/);
  refused(add('/404.html'), /lists .*404\.html, a error page/);
  refused(add('/old/'), /lists .*\/old\/, a redirect page/);
  refused(add('/missing/'), /which the build does not hold/);
  refused((f) => { f['cs/features/index.html'] = page({ lang: 'cs', route: '/cs/features/', canonical: `${BASE}/features/` }); },
    /lists .*\/cs\/features\/, whose canonical is/);
});

test('an hreflang counterpart that is missing, in another language or silent is refused', () => {
  refused((f) => { f['cs/features/index.html'] = null; f['sitemap.xml'] = f['sitemap.xml'].replace(`<url><loc>${BASE}/cs/features/</loc></url>`, ''); },
    /the cs alternate .* is not in the build/);
  refused((f) => { f['cs/features/index.html'] = page({ lang: 'en', route: '/cs/features/' }); }, /the cs alternate .* is in en/);
  refused((f) => { f['cs/features/index.html'] = page({ lang: 'cs', route: '/cs/features/', alternates: [['cs', `${BASE}/cs/features/`]] }); },
    /^\/features\/: the cs alternate .* does not name this page back/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', alternates: [['cs', `${BASE}/cs/features/`]] }); },
    /do not name the page itself under en/);
});

test('og:locale and og:locale:alternate must agree with the language and the alternates', () => {
  refused((f) => { f['cs/features/index.html'] = page({ lang: 'cs', route: '/cs/features/' }).replace('content="cs_CZ"', 'content="en_US"'); },
    /og:locale is en_US; the page is in cs/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/' }).replace(/\n<meta property="og:locale:alternate"[^>]*>/, ''); },
    /og:locale:alternate is \[\]; its hreflang alternates give \[cs_CZ\]/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/' }).replace('content="cs_CZ">', 'content="cs_CZ">\n<meta property="og:locale:alternate" content="cs_CZ">'); },
    /names one locale twice/);
});

test('a share image that is missing, not an image, mis-declared or too large is refused', () => {
  refused((f) => { f['features/index.html'] = page({ route: '/features/', image: '/images/none.png' }); }, /og:image .* resolves to no file/);
  refused((f, a) => { a['images/features/photo.png'] = Buffer.from('<!doctype html><html>404</html>'); }, /is not an image/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', type: 'image/jpeg' }); }, /og:image:type says image\/jpeg; the asset is image\/png/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', width: 1280 }); }, /og:image:width says 1280; the asset is 1200 wide/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', height: 640 }); }, /og:image:height says 640; the asset is 630 high/);
  refused((f, a) => { a['images/features/photo.png'] = png(1200, 630, IMAGE_BUDGET); }, /over the 512000-byte budget/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/' }).replace(`og:image" content="${BASE}`, 'og:image" content="http://cdn.example.dev'); },
    /og:image http:\/\/cdn\.example\.dev.* is not an absolute https URL/);
});

test('a value carrying a raw tag, markup, a loopback address or a local path is refused', () => {
  refused((f) => { f['features/index.html'] = page({ route: '/features/', description: 'see http://localhost:8080/' }); }, /description carries a loopback address/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', description: `built in ${['', 'Users', 'someone', 'dev'].join('/')}` }); }, /description carries a local path/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/' }).replace('content="What it does."', 'content="a **bold** claim"'); }, /description carries Markdown/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', description: 'a {{ key }}' }); }, /carries a template marker/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/' }).replace('content="What it does."', 'content="What <i>it</i> does."'); }, /description carries a raw tag/);
  const prose = judge((f) => { f['features/index.html'] = page({ route: '/features/', description: 'a server bound to 0.0.0.0 or 127.0.0.1' }); });
  assert.deepEqual(prose.findings, []);
  const escaped = judge((f) => { f['features/index.html'] = page({ route: '/features/', description: 'the &lt;repo&gt;-wt/&lt;branch> path' }); });
  assert.deepEqual(escaped.findings, []);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', title: 'A <b>bold</b> title' }); }, /the <title> carries a raw tag/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', description: 'say "hi" there' }); }, /a malformed tag in the head/);
  const { findings } = judge((f) => { f['features/index.html'] = page({ route: '/features/', description: 'say &quot;hi&quot; &amp; go' }); });
  assert.deepEqual(findings, []);
});

test('an error page must be noindex and name no canonical or og:url; a redirect must lead somewhere', () => {
  refused((f) => { f['404.html'] = '<html lang="en"><head><title>x</title></head></html>'; }, /an error page without robots noindex/);
  refused((f) => { f['404.html'] = `<html lang="en"><head><meta name="robots" content="noindex"><link rel="canonical" href="${BASE}"></head></html>`; },
    /an error page names a canonical/);
  refused((f) => { f['404.html'] = `<html lang="en"><head><meta name="robots" content="noindex"><meta property="og:url" content="${BASE}"></head></html>`; },
    /an error page names an og:url/);
  refused((f) => { f['old/index.html'] = f['old/index.html'].replaceAll('/features/', '/gone/'); }, /a redirect to .*gone.*, which the build does not hold/);
  refused((f) => { f['old/index.html'] = '<html><head><title>Redirect</title></head></html>'; }, /a redirect with no refresh target/);
});

test('the foreign mounts are derived from the web topology and the publication snapshots', () => {
  const { root } = site();
  try {
    const m = foreignMounts(root);
    assert.deepEqual([...m.keys()].sort(), ['/rustdoc', '/ui']);
    assert.match(m.get('/ui'), /snapshot of surface ui/);
    rmSync(join(root, 'docs', 'generated', 'web.json'));
    assert.throws(() => foreignMounts(root), /web\.json is missing/);
  } finally { rmSync(root, { recursive: true, force: true }); }
  refused((f) => { f['ui/x/index.html'] = '<html><body/></html>'; f['uix/index.html'] = '<html></html>'; }, /^\/uix\/: no <\/head>/);
});

test('the command line prints the inventory and exits 0, 10 or 12', () => {
  const { root, pub } = site();
  const log = [];
  const orig = console.log;
  console.log = (s) => log.push(s);
  try {
    assert.equal(main([pub, '--root', root, '--json', join(root, 'r.json')]), 0);
    assert.ok(log.some((l) => /inventory: 9 published HTML file\(s\): 6 content \(4 indexable, 2 noindex\), 1 redirect\(s\), 1 error page\(s\), 1 foreign \(\/rustdoc\/ 1\)/.test(l)), log.join('\n'));
    assert.equal(JSON.parse(readFileSync(join(root, 'r.json'), 'utf8')).schema, 'share-check/v1');
    writeFileSync(join(pub, 'features', 'index.html'), '<html></html>');
    log.length = 0;
    assert.equal(main([pub, '--root', root, '--base', BASE]), 10);
    assert.ok(log.some((l) => l.startsWith('FAIL share      /features/:')));
    for (let i = 0; i < 30; i += 1) writeFileSync(join(pub, `s${i}.html`), '<html></html>');
    log.length = 0;
    assert.equal(main([pub, '--root', root]), 10);
    assert.ok(log.some((l) => /and \d+ more finding/.test(l)));
    assert.equal(main([join(root, 'nowhere'), '--root', root]), 12);
    writeFileSync(join(root, 'site', 'i18n', 'languages.json'), '{"source":"en","languages":["en"]}');
    assert.equal(main([pub, '--root', root]), 12);
    assert.ok(log.some((l) => /declares no locales/.test(l)));
    writeFileSync(join(root, 'site', 'i18n', 'languages.json'), JSON.stringify({ locales: LOCALES }));
    writeFileSync(join(root, 'site', 'config.toml'), 'title = "x"\n');
    assert.equal(main([pub, '--root', root]), 12);
    assert.ok(log.some((l) => /declares no base_url/.test(l)));
  } finally {
    console.log = orig;
    rmSync(root, { recursive: true, force: true });
  }
});

test('image bytes are decoded, not trusted', () => {
  assert.deepEqual(imageInfo(png(10, 20)), { mime: 'image/png', width: 10, height: 20 });
  const gif = Buffer.from('GIF89a\x05\x00\x07\x00', 'latin1');
  assert.deepEqual(imageInfo(gif), { mime: 'image/gif', width: 5, height: 7 });
  const jpeg = Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0, 0, 0xff, 0xc0, 0x00, 0x11, 8, 0x02, 0x76, 0x04, 0xb0, 3, 0, 0, 0, 0]);
  assert.deepEqual(imageInfo(jpeg), { mime: 'image/jpeg', width: 1200, height: 630 });
  assert.equal(imageInfo(Buffer.from([0xff, 0xd8, 0x00, 0x00, 0, 0, 0, 0, 0, 0, 0, 0])), null);
  const webp = (kind, fill) => { const b = Buffer.alloc(30); b.write('RIFF', 0); b.write('WEBP', 8); b.write(kind, 12); fill(b); return b; };
  assert.deepEqual(imageInfo(webp('VP8X', (b) => { b.writeUIntLE(1199, 24, 3); b.writeUIntLE(629, 27, 3); })), { mime: 'image/webp', width: 1200, height: 630 });
  assert.deepEqual(imageInfo(webp('VP8L', (b) => { b.writeUInt32LE((1199) | (629 << 14), 21); })), { mime: 'image/webp', width: 1200, height: 630 });
  assert.deepEqual(imageInfo(webp('VP8 ', (b) => { b.writeUInt16LE(1200, 26); b.writeUInt16LE(630, 28); })), { mime: 'image/webp', width: 1200, height: 630 });
  assert.equal(imageInfo(webp('VP8Z', () => {})), null);
  assert.equal(imageInfo(Buffer.from('<html>')), null);
});

test('the head parser reads attributes strictly and entities exactly', () => {
  assert.deepEqual(attributes(' name="a" content=\'b\' x=c flag /').attrs, { name: 'a', content: 'b', x: 'c', flag: '' });
  assert.equal(attributes(' content="a "b""').malformed, true);
  assert.equal(attributes(' a="1" a="2"').malformed, true);
  assert.equal(decode('&lt;&#60;&#x3c;&amp;&quot;&apos;&nbsp;&bogus;&#xZZ;'), '<<<&"\' &bogus;&#xZZ;');
  const h = parseHead('<html lang="cs"><head><title>A</title><meta name="x" content="y"></head><body><svg><title>B</title></svg>');
  assert.equal(h.lang, 'cs');
  assert.deepEqual(h.titles, ['A']);
  assert.equal(h.closed, true);
  assert.equal(routeOf('index.html'), '/');
  assert.equal(routeOf('a/b/index.html'), '/a/b/');
  assert.equal(routeOf('404.html'), '/404.html');
});

test('shareTags turns Markdown in a preview value into text', () => {
  const html = page({ route: '/features/', title: '`majordomus ui` is **the** surface', description: '**Planned.** a *typed* tree, see [the docs](/docs/) and `x`' });
  assert.match(html, /<title>majordomus ui is the surface<\/title>/);
  assert.match(html, /<meta name="description" content="Planned\. a typed tree, see the docs and x">/);
  assert.match(html, /<meta name="twitter:description" content="Planned\. a typed tree, see the docs and x">/);
  assert.match(shareTags('<html lang="en"><head><meta property="og:locale" content="en_US"><meta name="description" content="2 * 3 * 4"></head>', LOCALES), /content="2 \* 3 \* 4"/);
});

test('shareTags leaves a page that is not the site\'s as it is', () => {
  const alias = '<html><head><title>Redirect</title></head></html>';
  assert.equal(shareTags(alias, LOCALES), alias);
});

test('the sitemap lists a language copy only when it is its own canonical', () => {
  const dir = mkdtempSync(join(tmpdir(), 'share-sitemap-'));
  try {
    const put = (rel, text) => { mkdirSync(dirname(join(dir, rel)), { recursive: true }); writeFileSync(join(dir, rel), text); };
    put('a/index.html', page({ route: '/a/' }));
    put('cs/a/index.html', page({ lang: 'cs', route: '/cs/a/' }));
    put('b/index.html', page({ route: '/b/' }));
    put('cs/b/index.html', page({ lang: 'cs', route: '/cs/b/', canonical: `${BASE}/b-cz/` }));
    put('c/index.html', page({ lang: 'cs', route: '/c/' }));
    put('sitemap.xml', `<?xml version="1.0"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"><url><loc>${BASE}/a/</loc></url><url><loc>${BASE}/b/</loc></url><url><loc>${BASE}/c/</loc></url></urlset>`);
    sitemap({ publicDir: dir, base: BASE, routes: new Set(['/a/', '/b/', '/c/']), languages: ['en', 'cs'], source: 'en', authored: new Set(['/c/']) });
    const xml = readFileSync(join(dir, 'sitemap.xml'), 'utf8');
    const locs = [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1]);
    assert.deepEqual(locs, [`${BASE}/a/`, `${BASE}/cs/a/`, `${BASE}/b/`, `${BASE}/c/`]);
    assert.match(xml, /hreflang="cs" href="https:\/\/example\.dev\/cs\/a\/"/);
    assert.doesNotMatch(xml, /cs\/b\//);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

// I4879: the holes a review of I4869 found, each refused with its own finding
test('a canonical in another language, to any homepage, or to a noindex page is refused', () => {
  refused((f) => { f['cs/features/index.html'] = page({ lang: 'cs', route: '/cs/features/', canonical: `${BASE}/features/` });
    f['sitemap.xml'] = f['sitemap.xml'].replace(`<url><loc>${BASE}/cs/features/</loc></url>`, ''); },
  /^\/cs\/features\/: the canonical .*\/features\/ is in en; the page is in cs$/);
  refused((f) => { f['cs/features/index.html'] = page({ lang: 'cs', route: '/cs/features/', canonical: `${BASE}/cs/` });
    f['sitemap.xml'] = f['sitemap.xml'].replace(`<url><loc>${BASE}/cs/features/</loc></url>`, ''); },
  /the canonical names the homepage \/cs\//);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', canonical: `${BASE}/plan/I1/` }); f['plan/I1/index.html'] = page({ route: '/plan/I1/', robots: true, canonical: `${BASE}/plan/I1/` }); },
    /an indexable page names .*plan\/I1\/ canonical, which is noindex/);
});

test('one key spelt by name and by property is two of it', () => {
  refused((f) => { f['features/index.html'] = page({ route: '/features/', extra: '<meta name="og:title" content="Other">' }); }, /2 og:title elements/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/' }).replace('</head>', '<meta property="twitter:title" content="Other">\n</head>'); }, /2 twitter:title elements/);
});

test('hreflang: silent pages, two hrefs for one language, a dead x-default and an off-origin alternate are refused', () => {
  refused((f) => { f['features/index.html'] = page({ route: '/features/', alternates: [] }).replace(/\n<meta property="og:locale:alternate"[^>]*>/, ''); },
    /^\/features\/: names no hreflang alternate/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', alternates: [['en', `${BASE}/features/`], ['cs', `${BASE}/cs/features/`], ['cs', `${BASE}/cs/other/`], ['x-default', `${BASE}/features/`]] }); },
    /names 2 different cs alternates/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', alternates: [['en', `${BASE}/features/`], ['cs', `${BASE}/cs/features/`], ['x-default', `${BASE}/gone/`]] }); },
    /the x-default alternate .*gone.* is not a content page/);
  refused((f) => { f['features/index.html'] = page({ route: '/features/', alternates: [['en', `${BASE}/features/`], ['cs', 'https://elsewhere.dev/cs/features/'], ['x-default', `${BASE}/features/`]] }); },
    /the cs alternate https:\/\/elsewhere\.dev.* is not on https:\/\/example\.dev/);
});

test('a sitemap entry off the origin is refused', () => {
  refused((f) => { f['sitemap.xml'] = f['sitemap.xml'].replace('</urlset>', '<url><loc>http://localhost:1111/features/</loc></url></urlset>'); },
    /lists http:\/\/localhost:1111\/features\/, which is not on https:\/\/example\.dev/);
});

test('an image whose extension serves another type than its bytes is refused', () => {
  refused((f, a) => { a['images/card.jpg'] = png(1200, 630); f['features/index.html'] = page({ route: '/features/', image: '/images/card.jpg' }); },
    /og:image .*card\.jpg is served as image\/jpeg by its extension; its bytes are image\/png/);
});

test('a redirect is classed by its head and leads to a content page', () => {
  const { inventory } = judge((f) => { f['features/index.html'] = page({ route: '/features/', extra: '', description: 'What it does.' }).replace('<body>', '<body><p>&lt;title&gt;Redirect&lt;/title&gt; <code><title>Redirect</title></code></p>'); });
  assert.equal(inventory.redirect, 1);
  refused((f) => { f['old/index.html'] = f['old/index.html'].replaceAll(`${BASE}/features/`, `${BASE}/404.html`); }, /a redirect to .*404\.html, a error page/);
  refused((f) => { f['older/index.html'] = f['old/index.html'].replaceAll(`${BASE}/features/`, `${BASE}/old/`); }, /a redirect to .*\/old\/, a redirect page/);
});

test('single emphasis, underscores, translation placeholders and credentials in a value are refused', () => {
  const inject = (v) => (f) => { f['features/index.html'] = page({ route: '/features/' }).replace('content="What it does."', `content="${v}"`); };
  refused(inject('a *typed* tree'), /description carries Markdown/);
  refused(inject('a __bold__ tree'), /description carries Markdown/);
  refused(inject('built &lt;t1&gt;a8d7dec&lt;/t1&gt;'), /description carries an unresolved translation placeholder/);
  refused(inject(`token ${'ghp_'}${'a'.repeat(36)}`), /description carries a credential/);
  refused(inject(`key ${'AKIA'}${'A'.repeat(16)}`), /description carries a credential/);
  const fine = judge(inject('2 * 3 * 4 and snake_case and a_b'));
  assert.deepEqual(fine.findings, []);
});

test('quotes and a script in a title stay escaped through the emitter step', () => {
  const html = page({ route: '/features/', title: 'A &quot;quoted&quot; &lt;script&gt;x&lt;/script&gt; &amp; `code`' });
  assert.match(html, /<meta name="twitter:title" content="A &quot;quoted&quot; &lt;script&gt;x&lt;\/script&gt; &amp; code">/);
  assert.doesNotMatch(html.split('</head>')[0], /<script>x/);
  const { findings } = judge((f) => { f['features/index.html'] = html; });
  assert.deepEqual(findings, []);
});

// I4879, second review: the partial findings, each with its fixture
test('a page that leaves out a counterpart the build holds is refused, on either side', () => {
  refused((f) => {
    f['features/index.html'] = page({ route: '/features/', alternates: [['en', `${BASE}/features/`], ['x-default', `${BASE}/features/`]] }).replace(/\n<meta property="og:locale:alternate"[^>]*>/, '');
    f['cs/features/index.html'] = page({ lang: 'cs', route: '/cs/features/', alternates: [['cs', `${BASE}/cs/features/`]] }).replace(/\n<meta property="og:locale:alternate"[^>]*>/, '');
  }, /^\/features\/: does not name its cs counterpart .*\/cs\/features\/, which the build holds$/);
  refused((f) => {
    f['cs/features/index.html'] = page({ lang: 'cs', route: '/cs/features/', alternates: [['cs', `${BASE}/cs/features/`]] }).replace(/\n<meta property="og:locale:alternate"[^>]*>/, '');
  }, /^\/cs\/features\/: does not name its en counterpart .*\/features\/, which the build holds$/);
});

test('a relative or quoted refresh target is resolved before it is judged', () => {
  refused((f) => { f['old/index.html'] = '<html><head><meta http-equiv="refresh" content="0; url=/gone/"><title>Redirect</title></head></html>'; },
    /a redirect to https:\/\/example\.dev\/gone\/, which the build does not hold/);
  const quoted = judge((f) => { f['old/index.html'] = `<html><head><meta http-equiv="refresh" content="0; url='${BASE}/features/'"><title>Redirect</title></head></html>`; });
  assert.deepEqual(quoted.findings, []);
});

test('a void placeholder is unresolved; globs and slugs are not markup or credentials', () => {
  const inject = (v) => (f) => { f['features/index.html'] = page({ route: '/features/' }).replace('content="What it does."', `content="${v}"`); };
  refused(inject('built &lt;t1/&gt; ago'), /description carries an unresolved translation placeholder/);
  const fine = judge(inject('matches *.md and *.rs files; see sk-abcdefghijklmnopqrstu'));
  assert.deepEqual(fine.findings, []);
  assert.match(shareTags('<html lang="en"><head><meta property="og:locale" content="en_US"><meta name="description" content="*.md and *.rs, a *typed* tree"></head>', LOCALES),
    /content="\*\.md and \*\.rs, a typed tree"/);
});

test('a sitemap entry on the right host but over http is refused', () => {
  refused((f) => { f['sitemap.xml'] = f['sitemap.xml'].replace('</urlset>', '<url><loc>http://example.dev/features/</loc></url></urlset>'); },
    /lists http:\/\/example\.dev\/features\/, which is not on https:\/\/example\.dev/);
});

// I4871: what scripts/lib/page-head.mjs finishes a head with, each part refused when it is gone
const ADR = (f) => {
  for (const lang of ['en', 'cs']) {
    const at = lang === 'en' ? '' : 'cs/';
    f[`${at}adrs/index.html`] = page({ lang, route: `/${at}adrs/`, title: `${lang} decisions \u2014 Example` });
    f[`${at}adrs/adr-1/index.html`] = page({ lang, route: `/${at}adrs/adr-1/`, title: `${lang} one \u2014 Example`,
      description: `${lang}: what was decided.` });
  }
};
const spoiled = (change, pattern, rel = 'adrs/adr-1/index.html') => refused(ADR, pattern, (edit) => edit(rel, (h) => {
  const next = change(h);
  assert.notEqual(next, h, 'the mutation changed nothing');
  return next;
}));

test('a finished article and its copy pass, and carry their record\'s dates', () => {
  let head = '';
  const { findings } = judge(ADR, (edit) => edit('cs/adrs/adr-1/index.html', (h) => { head = h; return h; }));
  assert.deepEqual(findings, []);
  assert.match(head, /<meta property="og:type" content="article">/);
  assert.match(head, /article:published_time" content="2026-09-05"/);
  assert.match(head, /article:modified_time" content="2026-10-01T10:00:00Z"/);
  const [main, crumbs] = JSON.parse(parseHead(head).data[0])['@graph'];
  const said = (key) => new RegExp(`property="${key}" content="([^"]*)"`).exec(head)[1];
  assert.equal(main.name, said('og:title'));
  assert.equal(main.description, said('og:description'));
  assert.equal(main.inLanguage, 'cs');
  assert.deepEqual(crumbs.itemListElement.map((c) => c.name), ['Example', 'cs decisions', 'cs one']);
});

for (const [name, pattern] of [['application-name', /no application-name$/], ['author', /no author$/]]) {
  test(`a content page without ${name} is refused`, () => {
    spoiled((h) => h.replace(new RegExp(`<meta name="${name}"[^>]*>`), ''), pattern);
  });
}
for (const [rel, gone, file, pattern] of [
  ['license', /no license$/, '/nowhere.txt', /the licence .* resolves to no file/],
  ['manifest', /no manifest$/, '/nowhere.webmanifest', /the manifest .* resolves to no file/],
  ['apple-touch-icon', /no apple-touch-icon$/, '/images/features/photo.png', /the touch icon .* is not a 180x180 PNG/]]) {
  test(`a content page whose ${rel} is missing or leads nowhere is refused`, () => {
    spoiled((h) => h.replace(new RegExp(`<link rel="${rel}"[^>]*>`), ''), gone);
    spoiled((h) => h.replace(new RegExp(`(<link rel="${rel}"[^>]*href=")[^"]*`), `$1${BASE}${file}`), pattern);
  });
}

test('a manifest that does not parse, declares no name or names a false icon is refused', () => {
  const manifest = (change, pattern) => refused(ADR, pattern, (edit) => edit('site.webmanifest', change));
  manifest(() => '{', /the manifest .* does not parse/);
  manifest((m) => m.replace('"name": "Example"', '"name": ""'), /the manifest .* declares no name/);
  manifest((m) => m.replace('icon-192.png', 'icon-512.png'), /names the icon .*, which is not a 192x192 image\/png/);
  manifest((m) => m.replace('icon-192.png', 'gone.png'), /names the icon .*gone\.png/);
});

test('an indexable page without large previews, or without a colour for a scheme, is refused', () => {
  spoiled((h) => h.replace(/<meta name="robots"[^>]*>/, ''), /without robots max-image-preview:large/);
  spoiled((h) => h.replace(/<meta name="theme-color" media="\(prefers-color-scheme: dark\)"[^>]*>/, ''), /no single dark theme-color/);
  spoiled((h) => h.replace('content="#ffffff"', 'content="white"'), /no single light theme-color/);
});

test('a title or description longer than a preview shows is refused; the homepage\'s title is whole', () => {
  const long = 'word '.repeat(60).trim();
  for (const key of ['og:title', 'description', 'og:description']) {
    spoiled((h) => h.replace(new RegExp(`((?:name|property)="${key}" content=")[^"]*`), `$1${long}`), new RegExp(`${key} is 299 characters, over the`));
  }
  spoiled((h) => h.replace(/<title>[^<]*/, `<title>${long}`), /: title is 299 characters, over the 70/);
  const sentence = `The whole sentence ${'that says what it is '.repeat(5)}`.trim();
  assert.deepEqual(judge((f) => { f['index.html'] = page({ route: '/', title: `Example \u2014 ${sentence}` }); }).findings, []);
});

test('two indexable pages with one title are refused', () => {
  spoiled((h) => h.replace(/<title>[^<]*/, '<title>en decisions \u2014 Example'), /has the title of \/adrs\//);
});

test('structured data that is gone, broken, contradicts the head or claims what no page shows is refused', () => {
  const data = (change, pattern, rel) => spoiled((h) => h.replace(/(<script type="application\/ld\+json">)([\s\S]*?)(<\/script>)/,
    (all, a, json, b) => { const doc = JSON.parse(json); change(doc['@graph'], doc); return `${a}${JSON.stringify(doc)}${b}`; }), pattern, rel);
  spoiled((h) => h.replace(/<script type="application\/ld\+json">[\s\S]*?<\/script>/, ''), /0 JSON-LD scripts, not one/);
  spoiled((h) => h.replace('{"@context"', '{"@context'), /JSON-LD that does not parse/);
  data((g, doc) => { doc['@context'] = 'http://example.org'; }, /in the context "http:\/\/example\.org"/);
  data((g, doc) => { delete doc['@graph']; }, /JSON-LD names no page type the site declares/);
  data(([m]) => { m['@type'] = 'Product'; }, /JSON-LD names no page type the site declares/);
  data(([m]) => { m['@type'] = 'WebPage'; }, /og:type is article; its JSON-LD type is WebPage/);
  data(([m]) => { m.url = `${BASE}/`; }, /JSON-LD url .* is not the canonical/);
  data(([m]) => { m.name = 'Other'; }, /JSON-LD name "Other" is not og:title/);
  data(([m]) => { m.description = 'Other'; }, /JSON-LD description "Other" is not og:description/);
  data(([m]) => { m.image = 'x'; }, /JSON-LD image "x" is not og:image/);
  data(([m]) => { m.inLanguage = 'cs'; }, /JSON-LD inLanguage "cs" is not the page's language "en"/);
  data(([m]) => { m.datePublished = 'yesterday'; }, /datePublished "yesterday" is not an ISO 8601 date/);
  data(([m]) => { delete m.dateModified; }, /JSON-LD dateModified undefined is not article:modified_time/);
  data(([m]) => { m.dateModified = '2026-09-01'; }, /dateModified 2026-09-01 precedes datePublished 2026-09-05/);
  data(([m]) => { m.aggregateRating = { ratingValue: 5 }; }, /JSON-LD claims aggregateRating/);
  data(([m]) => { m.isPartOf = [{ offers: [] }]; }, /JSON-LD claims offers/);
  data((g) => { g.pop(); }, /the breadcrumb is \[\]; the pages above it are/);
  data(([, b]) => { b.itemListElement.splice(1, 1); }, /the breadcrumb is \[/);
  data(([, b]) => { b.itemListElement[1].name = ''; }, /a breadcrumb item with no name/);
  data((g) => { g.shift(); }, /JSON-LD names no WebSite/, 'index.html');
  data((g) => { g.pop(); }, /names no SoftwareSourceCode/, 'index.html');
  data(([, code]) => { delete code.codeRepository; }, /SoftwareSourceCode without codeRepository/, 'index.html');
});

test('a page that is no article is not held to Open Graph dates, only to real ones', () => {
  const want = { url: 'u', name: 'n', description: 'd', image: 'i', lang: 'en', ogType: 'website', trail: ['u'] };
  const doc = (more) => [JSON.stringify({ '@context': 'https://schema.org', '@graph': [
    { '@type': 'WebPage', url: 'u', name: 'n', description: 'd', image: 'i', inLanguage: 'en', ...more },
    { '@type': 'BreadcrumbList', itemListElement: [{ position: 1, name: 'n', item: 'u' }] }] })];
  assert.deepEqual(structuredData(doc({ dateModified: '2026-09-05' }), want, DECLARED.types), []);
  assert.deepEqual(structuredData(doc({ dateModified: '2026-13-45' }), want, DECLARED.types),
    ['JSON-LD dateModified "2026-13-45" is not an ISO 8601 date']);
});

test('a page that shares another page\'s photo is refused; its copy and a duplicate are not', () => {
  const as = (more) => (f) => { f['features/index.html'] = page({ route: '/features/', ...more }); };
  refused(as({ image: '/images/photo.png' }), /^\/: shares the photo of \/features\/: .*\/images\/photo\.png$/);
  // the copy of a page in another language may show the same words on the same photo
  assert.deepEqual(judge(as({ image: '/images/cs/features/photo.png' })).findings, []);
  // a page that names another page its original shows that page's photo
  assert.ok(!judge(as({ image: '/images/photo.png', canonical: `${BASE}/` })).findings.some((x) => /shares the photo/.test(x)));
});
