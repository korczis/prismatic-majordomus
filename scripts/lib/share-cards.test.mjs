// The photo every route shares, over a small site of two languages: what is printed on it, which
// scene it is printed on, and that nothing but its own words and scene moves its address.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync,
  writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test, { after } from 'node:test';
import { fileURLToPath } from 'node:url';
import { launch } from './browser.mjs';
import { SIZE, SMALL, build, main, matrix, nameOf, pagesOf, reuse, roomOf, sceneOf } from './share-cards.mjs';

const ORIGIN = 'https://example.test';
const FONTS = fileURLToPath(new URL('../../share/design/brand/scenes/fonts', import.meta.url));
const made = [];
const temp = () => { made.push(mkdtempSync(join(tmpdir(), 'share-cards-'))); return made.at(-1); };
after(() => made.forEach((dir) => rmSync(dir, { recursive: true, force: true })));

const browser = await launch();
// in CI a photo nobody drew is not a photo that was checked, so only a local run may skip
const without = browser || process.env.CI ? false : 'no browser on this machine';
await browser?.close();

const page = (title, robots = '') => `<!doctype html><html><head>${robots}
<meta property="og:site_name" content="Example">
<meta property="og:title" content="${title}">
<meta property="og:image" content="${ORIGIN}/images/one.png">
<meta property="og:image:type" content="image/png">
<meta property="og:image:width" content="1280">
<meta property="og:image:height" content="640">
<meta property="og:image:alt" content="Example">
<meta name="twitter:image" content="${ORIGIN}/images/one.png">
<meta name="twitter:image:alt" content="Example">
<script type="application/ld+json">{"image":"${ORIGIN}/images/one.png"}</script>
</head><body><img src="${ORIGIN}/images/one.png"></body></html>`;
const NOINDEX = '<meta name="robots" content="noindex">';
const SITE = {
  'index.html': page('Example — It proves the work'),
  'docs/index.html': page('Documentation — Example'),
  'docs/mesh/index.html': page('Costs $1 &amp; &quot;more&quot; — Example'),
  'plan/i1/index.html': page('One issue — Example', NOINDEX),
  'cs/docs/index.html': page('Dokumentace — Example'),
  'cs/docs/mesh/index.html': page('Příliš žluťoučký kůň — Example'),
  'old/index.html': '<html><head><title>Redirect</title></head></html>',
};
const site = (files = SITE) => {
  const root = temp();
  for (const [file, html] of Object.entries(files)) {
    mkdirSync(dirname(join(root, file)), { recursive: true });
    writeFileSync(join(root, file), html);
  }
  return root;
};
// a photo of one grey pixel: the words are drawn on the page, so its size does not matter
const PIXEL = Buffer.from('/9j/4AAQSkZJRgABAQEASABIAAD/2wBDAP//////////////////////////////////////////////'
  + '////////////////////////////////////////wgALCAABAAEBAREA/8QAFBABAAAAAAAAAAAAAAAAAAAAAP/aAAgBAQABPxA=', 'base64');
const SURFACE = [[300, 130], [850, 150], [845, 415], [305, 375]];
const scenes = (more = {}) => {
  const root = temp();
  const all = { 'any-1': { areas: ['*'], alt: 'A blank card.', surface: SURFACE, ink: 'dark' },
    'docs-1': { areas: ['docs'], alt: 'A "book".', surface: SURFACE, ink: 'light' }, ...more };
  writeFileSync(join(root, 'scenes.json'), JSON.stringify(all));
  for (const id of Object.keys(all)) writeFileSync(join(root, `${id}.jpg`), PIXEL);
  cpSync(FONTS, join(root, 'fonts'), { recursive: true });
  return root;
};
const read = (root, file) => readFileSync(join(root, file), 'utf8');
const photo = (html) => /og:image" content="[^"]*\/(images\/share\/[0-9a-f]{20}\.jpg)"/.exec(html)?.[1];

test('a name is the shared title without the name of the site', () => {
  const name = (title) => nameOf(page(title));
  assert.equal(name('Mesh — Example'), 'Mesh');
  assert.equal(name('Example — It proves the work'), 'It proves the work');
  assert.equal(name('A — B'), 'A — B');
  assert.equal(nameOf('<meta property="og:title" content="Alone">'), 'Alone');
});

test('a page is read with its language and the title of its section in that language', () => {
  const pages = Object.fromEntries(pagesOf(site(), ['cs']).map((p) => [p.file, p]));
  assert.deepEqual(Object.keys(pages).sort(), Object.keys(SITE).filter((f) => f !== 'old/index.html').sort());
  const said = (f) => [pages[f].lang, pages[f].route, pages[f].section, pages[f].name];
  assert.deepEqual(said('docs/mesh/index.html'), ['', 'docs/mesh', 'Documentation', 'Costs $1 & "more"']);
  assert.deepEqual(said('cs/docs/mesh/index.html'), ['cs', 'docs/mesh', 'Dokumentace', 'Příliš žluťoučký kůň']);
  assert.deepEqual(said('docs/index.html'), ['', 'docs', 'Example', 'Documentation']);
  assert.deepEqual(said('plan/i1/index.html'), ['', 'plan/i1', 'Example', 'One issue']);
  assert.deepEqual([pages['plan/i1/index.html'].small, pages['index.html'].small], [true, false]);
});

test('a scene is one of its section\'s, else one for any, and the same for both languages', () => {
  const all = { a: { areas: ['*'] }, b: { areas: ['docs'] }, c: { areas: ['docs'] } };
  const of = (area, route) => sceneOf({ area, route }, all);
  assert.equal(of('plan', 'plan/x'), 'a');
  const used = new Set(Array.from({ length: 40 }, (_, i) => of('docs', `docs/${i}`)));
  assert.deepEqual([...used].sort(), ['b', 'c']);
  assert.equal(of('docs', 'docs/mesh'), of('docs', 'docs/mesh'));
});

test('the sheet\'s corners land on the surface\'s', () => {
  const quads = [SURFACE, [[0, 0], [100, 0], [100, 50], [0, 50]], [[0, 10], [0, 90], [-60, 90], [-70, 12]]];
  for (const quad of quads) {
    const m = matrix(quad, 1100, 480);
    [[0, 0], [1100, 0], [1100, 480], [0, 480]].forEach(([x, y], i) => {
      const w = m[3] * x + m[7] * y + m[15];
      const at = [(m[0] * x + m[4] * y + m[12]) / w, (m[1] * x + m[5] * y + m[13]) / w];
      at.forEach((v, k) => assert.ok(Math.abs(v - quad[i][k]) < 1e-6, `${at} is not ${quad[i]}`));
    });
  }
});

test('every page names a photo of its own, with its size, type and words', { skip: without }, async () => {
  const root = site();
  const said = await build(root, scenes(), { languages: ['cs'] });
  assert.deepEqual([said.pages, said.photos, said.drawn, said.over, said.cut], [6, 6, 6, false, []]);
  const named = Object.keys(SITE).map((f) => photo(read(root, f))).filter(Boolean);
  assert.equal(new Set(named).size, 6);
  for (const name of named) assert.equal(readFileSync(join(root, name)).subarray(0, 3).toString('hex'), 'ffd8ff');
  const mesh = read(root, 'docs/mesh/index.html');
  const [head, body] = mesh.split('</head>');
  assert.ok(!head.includes('one.png'), 'the head names the old image nowhere, its structured data included');
  assert.ok(body.includes('one.png'), 'a picture the page itself shows is not the share image');
  assert.match(head, /og:image:type" content="image\/jpeg"/);
  assert.match(head, new RegExp(`og:image:width" content="${SIZE.width}"`));
  for (const key of ['og:image:alt', 'twitter:image:alt']) {
    assert.ok(head.includes(`"${key}" content="Costs $1 &amp; &quot;more&quot;. A &quot;book&quot;."`), key);
  }
  assert.match(read(root, 'plan/i1/index.html'), new RegExp(`og:image:height" content="${SMALL.height}"`));
  assert.equal(read(root, 'old/index.html'), SITE['old/index.html']);
});

test('a photo moves only with what is on it, and a kept one is not drawn again', { skip: without }, async () => {
  const cache = join(temp(), 'kept');
  const lib = scenes();
  const first = site();
  await build(first, lib, { languages: ['cs'], cache });
  const second = site({ ...SITE, 'docs/mesh/index.html': page('Renamed — Example') });
  const said = await build(second, lib, { languages: ['cs'], cache });
  assert.equal(said.drawn, 1);
  for (const file of ['index.html', 'cs/docs/mesh/index.html']) {
    assert.equal(photo(read(second, file)), photo(read(first, file)), file);
  }
  assert.notEqual(photo(read(second, 'docs/mesh/index.html')), photo(read(first, 'docs/mesh/index.html')));
  assert.equal(readdirSync(cache).length, 7);
  // a second pass over a finished site finds every photo in place
  assert.equal((await build(second, lib, { languages: ['cs'] })).drawn, 0);
});

test('a name too long for the surface ends at a word', { skip: without }, async () => {
  const long = Array.from({ length: 120 }, (_, i) => `word${i}`).join(' ');
  const root = site({ 'index.html': page(long), 'x/index.html': page('W'.repeat(60)) });
  const said = await build(root, scenes());
  assert.deepEqual(said.cut, [long]);
  await assert.rejects(build(site({ 'index.html': page('W'.repeat(900)) }), scenes()), /does not stay on the surface/);
});

test('the command answers with its exit code', { skip: without }, async () => {
  const said = [];
  const run = (argv, limits) => main(argv, (l) => said.push(l), (l) => said.push(l), limits);
  const lib = scenes();
  const root = site();
  assert.equal(await run([]), 2);
  assert.equal(await run([root, temp()]), 2);
  assert.equal(await run([root, lib, '--cache']), 2);
  assert.equal(await run([root, lib, '--cache', temp()]), 0);
  assert.match(said.at(-1), /6 photo\(s\) for 6 page\(s\), 6 drawn now/);
  assert.equal(await run([site(), lib], { budget: 10 }), 10);
  assert.match(said.at(-1), /over their budget/);
  const file = fileURLToPath(new URL('./share-cards.mjs', import.meta.url));
  assert.equal(spawnSync(process.execPath, [file]).status, 2);
  assert.ok(existsSync(join(root, 'images/share')));
});

test('a photo the published branch serves is taken from there and not drawn', { skip: without }, async () => {
  const git = (at, ...args) => {
    const did = spawnSync('git', ['-C', at, '-c', 'user.name=t', '-c', 'user.email=t@example.test', ...args]);
    assert.equal(did.status, 0, did.stderr.toString());
  };
  const lib = scenes();
  const live = site();
  await build(live, lib, { languages: ['cs'] });
  git(live, 'init', '-q', '-b', 'gh-pages');
  git(live, 'config', 'uploadpack.allowFilter', 'true');
  git(live, 'config', 'uploadpack.allowAnySHA1InWant', 'true');
  git(live, 'add', 'images');
  git(live, 'commit', '-q', '-m', 'a deploy');
  const whole = join(temp(), 'whole');
  const bare = join(temp(), 'without-blobs');
  git('.', 'clone', '-q', '--no-checkout', `file://${live}`, whole);
  git('.', 'clone', '-q', '--no-checkout', '--filter=blob:none', `file://${live}`, bare);
  for (const repo of [whole, bare]) {
    const next = site({ ...SITE, 'docs/index.html': page('Renamed — Example') });
    const said = await build(next, lib, { languages: ['cs'], published: 'origin/gh-pages', repo });
    assert.equal(said.drawn, 2, 'the renamed page, and the one that names it as its section');
    const same = photo(read(next, 'index.html'));
    assert.deepEqual(readFileSync(join(next, same)), readFileSync(join(live, same)));
  }
  const jobs = [{ to: join(live, 'images/share/none.jpg') }];
  assert.deepEqual(reuse(jobs, 'origin/nowhere', whole), jobs, 'a branch that is not there serves nothing');
  // a photo the branch names and nobody can send is left to be drawn
  const alone = join(temp(), 'alone');
  git('.', 'clone', '-q', '--no-checkout', '--filter=blob:none', `file://${live}`, alone);
  rmSync(join(live, '.git'), { recursive: true });
  const owed = [{ to: join(live, photo(read(live, 'index.html'))) }];
  assert.deepEqual(reuse(owed, 'origin/gh-pages', alone), owed);
});

test('a browser page keeps one size, so no photo shows the size before it', { skip: without }, async () => {
  const sizes = [];
  const start = async () => {
    const real = await launch();
    return { close: () => real.close(), newPage: async (options) => {
      const opened = await real.newPage(options);
      opened.setViewportSize = () => assert.fail('a page is resized between two photos');
      sizes.push(options.viewport.width);
      return opened;
    } };
  };
  assert.equal((await build(site(), scenes(), { languages: ['cs'], start })).drawn, 6);
  assert.deepEqual([...new Set(sizes)].sort(), [SIZE.width, SMALL.width]);
});

test('the name keeps clear of the hands and the stand that cover the card', () => {
  assert.deepEqual(roomOf(undefined, 600), { bottom: 34, left: 46, right: 46 });
  assert.deepEqual(roomOf({ bottom: 0.11, left: 0, right: 0.12 }, 600), { bottom: 80, left: 46, right: 102 });
});

test('without a browser the command says so and changes no page', async () => {
  const root = site();
  const said = [];
  const code = await main([root, scenes()], () => {}, (l) => said.push(l), { start: async () => null });
  assert.deepEqual([code, said], [12, ['share-cards: no browser to draw the photos with']]);
  assert.equal(read(root, 'index.html'), SITE['index.html']);
});
