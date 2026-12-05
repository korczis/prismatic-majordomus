// page.e2e.mjs: /terminal/ in a real browser (I5046, rule
// project.the-terminal-page-replays-current-frames).
//
//   node scripts/lib/terminal/page.e2e.mjs [--public DIR] [--node-coverage DIR]
//   node scripts/lib/terminal/page.e2e.mjs --live https://majordomus.dev/terminal/ [--commit SHA]
//
// Without --live it serves the built site (site/public, or DIR) at the site's own origin, as
// scripts/lib/browser.mjs does for every check, and refuses any request to another origin. With
// --live it drives the deployed page and, given --commit, first holds /build.json to that commit.
//
// At desktop and at phone width: the replay replaces its fallback; every tab selects itself
// alone and shows a frame of its size; every size preset draws that many rows and columns;
// every colour depth paints what it says; play advances and pause stops; the slider and the
// arrow keys step; a deep link opens its frame and keeps the parameters it does not own; the
// full window fills the viewport and Escape leaves it, then the zoom; the zoom keys open their
// panels; nothing overflows the page sideways; no console error. Then, without --live, every
// line of site/terminal.mjs ran here or in the node tests (--node-coverage, NODE_V8_COVERAGE of
// `node --test scripts/lib/terminal/*.test.mjs`).
//
// Exit 0 every check held, 10 a check failed, 12 no browser (refused under CI=true) or no site.
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { launch, serveSite, siteOrigin } from '../browser.mjs';
import { nodeRuns, unrunLines } from './coverage.mjs';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const MODULE = join(ROOT, 'site/terminal.mjs');
const args = process.argv.slice(2);
const opt = (k) => { const i = args.indexOf(k); return i >= 0 ? args[i + 1] : null; };
const live = opt('--live');
const pub = resolve(opt('--public') || join(ROOT, 'site/public'));
const nodeCoverage = opt('--node-coverage');
const commit = opt('--commit');

const results = [];
const say = (ok, line) => { results.push(ok); console.log(`${ok ? 'ok  ' : 'FAIL'} ${line}`); };

if (!live && !existsSync(join(pub, 'terminal/index.html'))) {
  console.error(`page.e2e: ${pub}/terminal/index.html is missing; run scripts/site-build`);
  process.exit(12);
}
const browser = await launch();
if (!browser) {
  console.error('page.e2e: no browser could be launched');
  process.exit(12);
}

const origin = live ? new URL(live).origin : siteOrigin(ROOT);
const address = live || `${origin}/terminal/`;
const frames = JSON.parse(readFileSync(join(ROOT, 'site/data/terminal/frames.json'), 'utf8'));
const xterm = new Set();
{
  const { xterm256 } = await import(MODULE);
  for (let n = 0; n < 256; n++) xterm.add(xterm256(n));
}

if (live && commit) {
  const build = await (await fetch(`${origin}/build.json`, { cache: 'no-store' })).json();
  say(build.commit === commit, `the deployed site was built from ${commit.slice(0, 12)} (it says ${String(build.commit).slice(0, 12)})`);
}

let browserRuns = [];

async function session(name, viewport) {
  const context = await browser.newContext({ viewport, reducedMotion: 'reduce' });
  const foreign = [];
  if (live) {
    context.on('request', (r) => { const u = new URL(r.url()); if (u.origin !== origin && !/^(data|blob):/.test(u.protocol)) foreign.push(u.href); });
  } else {
    await serveSite(context, pub, origin, (u) => foreign.push(u));
  }
  const page = await context.newPage();
  const errors = [];
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push(`uncaught: ${e.message}`));
  const measure = name === 'desktop' && !live;
  if (measure) await page.coverage.startJSCoverage({ resetOnNavigation: false });

  const read = () => page.evaluate(() => {
    const screen = document.querySelector('[data-term-screen]');
    const lines = screen.textContent.split('\n');
    const colours = [...new Set([...screen.querySelectorAll('span')].map((s) => s.style.color).filter(Boolean))];
    const sel = (a) => [...document.querySelectorAll(`[${a}]`)].filter((b) => b.getAttribute(a === 'data-term-view' ? 'aria-selected' : 'aria-checked') === 'true').map((b) => b.getAttribute(a));
    return {
      rows: lines.length,
      cols: Math.max(...lines.map((l) => [...l].length)),
      text: screen.textContent,
      colours,
      view: sel('data-term-view'),
      size: sel('data-term-size'),
      depth: sel('data-term-depth'),
      step: document.querySelector('[data-term-step]').value,
      playing: document.querySelector('[data-term-play]').getAttribute('aria-pressed'),
      full: document.querySelector('[data-term-root]').hasAttribute('data-term-maximized'),
      status: document.querySelector('[data-term-status]').textContent,
      search: location.search,
      fallback: document.querySelector('[data-term-fallback]').hidden,
      overflow: document.documentElement.scrollWidth - window.innerWidth,
    };
  });
  const hex = (c) => {
    const m = c.match(/^rgb\((\d+), (\d+), (\d+)\)$/);
    return m ? `#${m.slice(1).map((x) => Number(x).toString(16).padStart(2, '0')).join('')}` : c;
  };

  await page.goto(address, { waitUntil: 'load' });
  await page.waitForFunction(() => document.querySelector('[data-term-screen]')?.textContent.length > 0, null, { timeout: 30000 });
  let s = await read();
  const dsize = frames.sizes.find((x) => x.id === frames.defaults.size);
  say(s.fallback && s.rows === dsize.rows && s.view[0] === frames.defaults.view,
    `${name}: the replay replaces its fallback and opens ${frames.defaults.view} at ${dsize.id} (${s.rows} rows)`);
  say(/MAJORDOMUS MESH MONITOR/.test(s.text) || /majordomus/i.test(s.text), `${name}: the screen shows the executable's page`);

  // every tab
  let tabs = 0;
  for (const v of frames.views) {
    await page.locator(`[data-term-view="${v.id}"]`).click();
    s = await read();
    if (s.view.length === 1 && s.view[0] === v.id && s.rows === dsize.rows && s.search.includes(`view=${v.id}`)) tabs++;
    else say(false, `${name}: tab ${v.id} selected ${s.view.join(',')} with ${s.rows} rows, address ${s.search}`);
  }
  say(tabs === frames.views.length, `${name}: each of ${frames.views.length} tabs selects itself alone and draws its frame`);
  await page.locator(`[data-term-view="${frames.defaults.view}"]`).press('Home');
  s = await read();
  say(s.view[0] === frames.views[frames.views.length - 1].id, `${name}: a key the tabs do not use moves nothing`);
  await page.locator(`[data-term-view="${frames.defaults.view}"]`).press('ArrowLeft');
  s = await read();
  say(s.view[0] === frames.views[frames.views.length - 1].id, `${name}: ArrowLeft on the first tab selects the last`);
  await page.locator(`[data-term-view="${s.view[0]}"]`).press('ArrowRight');
  s = await read();
  say(s.view[0] === frames.views[0].id, `${name}: ArrowRight on the last tab selects the first`);

  // every size
  let sizes = 0;
  for (const z of frames.sizes) {
    await page.locator(`[data-term-size="${z.id}"]`).click();
    s = await read();
    if (s.rows === z.rows && s.cols === z.cols && s.size[0] === z.id) sizes++;
    else say(false, `${name}: size ${z.id} drew ${s.cols}×${s.rows}`);
  }
  say(sizes === frames.sizes.length, `${name}: each of ${frames.sizes.length} terminal sizes draws exactly its columns and rows`);
  await page.locator(`[data-term-size="${frames.defaults.size}"]`).click();

  // every depth
  for (const d of frames.depths) {
    await page.locator(`[data-term-depth="${d.id}"]`).click();
    s = await read();
    const cs = s.colours.map(hex);
    const drawn = d.same_as || d.id;
    let ok = s.depth[0] === d.id;
    if (drawn === 'mono') ok = ok && cs.length === 0;
    else if (drawn === '256' || drawn === '16') ok = ok && cs.length > 0 && cs.every((c) => xterm.has(c));
    else ok = ok && cs.some((c) => !xterm.has(c));
    if (d.same_as) ok = ok && s.status.includes(`as ${frames.depths.find((x) => x.id === d.same_as).label}`);
    say(ok, `${name}: depth ${d.id} paints ${cs.length} colour(s)${d.same_as ? `, said to be drawn as ${d.same_as}` : ''}`);
  }
  await page.locator(`[data-term-depth="${frames.defaults.depth}"]`).click();

  // the slider, play and pause
  await page.locator('[data-term-step]').fill('2');
  s = await read();
  say(s.step === '2' && s.search.includes('step=2'), `${name}: the slider moves to minute 3 and the address follows`);
  await page.locator('[data-term-play]').click();
  await page.waitForFunction(() => document.querySelector('[data-term-step]').value !== '2', null, { timeout: 5000 }).catch(() => {});
  s = await read();
  say(s.playing === 'true' && s.step !== '2', `${name}: play advances the minute (now ${Number(s.step) + 1})`);
  await page.locator('[data-term-play]').click();
  const paused = (await read()).step;
  await page.waitForTimeout(frames.defaults.interval_ms * 2);
  s = await read();
  say(s.playing === 'false' && s.step === paused, `${name}: pause holds the minute`);

  // the keys, with the screen focused
  await page.locator('[data-term-step]').fill('3');
  await page.locator('[data-term-screen]').focus();
  const key = frames.views.find((v) => v.key);
  await page.keyboard.press(key.key);
  s = await read();
  say(s.view[0] === key.id, `${name}: key ${key.key} opens ${key.label}`);
  await page.keyboard.press('ArrowLeft');
  s = await read();
  say(s.step === '2', `${name}: ArrowLeft steps one minute back`);
  await page.keyboard.press('ArrowRight');
  s = await read();
  say(s.step === '3', `${name}: ArrowRight steps one minute forward`);
  await page.keyboard.press('q');
  s = await read();
  say(s.view[0] === key.id, `${name}: a key no panel has changes nothing`);
  await page.keyboard.press(' ');
  s = await read();
  const spaced = s.playing === 'true';
  await page.keyboard.press(' ');
  s = await read();
  say(spaced && s.playing === 'false', `${name}: space plays and pauses`);
  await page.keyboard.press('Escape');
  s = await read();
  say(s.view[0] === frames.defaults.view, `${name}: Escape leaves the zoom`);

  // the full window
  await page.locator('[data-term-full]').click();
  s = await read();
  const box = await page.locator('[data-term-root]').boundingBox();
  say(s.full && s.search.includes('full=1') && Math.abs(box.width - viewport.width) <= 16 && Math.abs(box.height - viewport.height) <= 1,
    `${name}: the full window fills the viewport (${Math.round(box.width)}×${Math.round(box.height)})`);
  await page.keyboard.press('3');
  await page.keyboard.press('Escape');
  s = await read();
  say(!s.full && !s.search.includes('full=1') && s.view[0] === '3', `${name}: Escape leaves the full window first, the zoom kept`);
  await page.locator('[data-term-full]').click();
  await page.locator('[data-term-full]').click();
  s = await read();
  say(!s.full, `${name}: the button leaves the full window too`);

  // keys elsewhere on the page are the page's
  await page.locator('h1').click();
  await page.keyboard.press('1');
  s = await read();
  say(s.view[0] === '3', `${name}: the keys belong to the replay only while it has the focus`);

  // a deep link
  const last = frames.steps.length - 1;
  const deep = frames.views[frames.views.length - 1].id;
  await page.goto(`${address}?tour=9&view=${deep}&size=${frames.sizes[1].id}&depth=mono&step=1&full=1`, { waitUntil: 'load' });
  await page.waitForFunction(() => document.querySelector('[data-term-screen]')?.textContent.length > 0);
  s = await read();
  say(s.view[0] === deep && s.size[0] === frames.sizes[1].id && s.depth[0] === 'mono' && s.step === '1' && s.full && s.search.startsWith('?tour=9&'),
    `${name}: a deep link opens its frame and keeps the parameters it does not own (${s.search})`);
  await page.goto(`${address}?view=nope&size=1x1&depth=x&step=99`, { waitUntil: 'load' });
  await page.waitForFunction(() => document.querySelector('[data-term-screen]')?.textContent.length > 0);
  s = await read();
  say(s.view[0] === frames.defaults.view && s.size[0] === frames.defaults.size && s.step === String(last),
    `${name}: a link to frames that do not exist opens the default`);

  s = await read();
  say(s.overflow <= 0, `${name}: nothing overflows the page sideways (${s.overflow} px)`);
  say(errors.length === 0, `${name}: no console error${errors.length ? `: ${errors.join(' | ')}` : ''}`);
  say(foreign.length === 0, `${name}: no request to another origin${foreign.length ? `: ${foreign.join(' ')}` : ''}`);
  if (measure) {
    const entries = await page.coverage.stopJSCoverage();
    browserRuns = entries.filter((e) => e.url.endsWith('/js/terminal.mjs')).map((e) => e.functions);
  }
  await context.close();
}

try {
  await session('desktop', { width: 1280, height: 900 });
  await session('phone', { width: 390, height: 844 });
} finally {
  await browser.close();
}

if (!live) {
  const source = readFileSync(MODULE, 'utf8');
  const runs = [...browserRuns, ...(nodeCoverage ? nodeRuns(nodeCoverage, MODULE) : [])];
  const unrun = runs.length ? unrunLines(source, runs) : ['(no coverage was recorded)'];
  say(unrun.length === 0, `every line of site/terminal.mjs ran${unrun.length ? `; not run: ${unrun.join(', ')}` : ''}${nodeCoverage ? '' : ' (browser only; pass --node-coverage)'}`);
}

const failed = results.filter((ok) => !ok).length;
console.log(`page.e2e: ${results.length - failed} of ${results.length} checks held`);
process.exit(failed ? 10 : 0);
