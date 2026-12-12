// The Implement walk: one real browser walking /ui on the fixture repository, one step per
// issue of the milestone the-ui-implements-through-the-mesh (I4888 builds it with its first
// step; I4880 to I4885 each add theirs). test/cases/4873 runs it.
//
//   node walk.mjs <base URL> <scripts/lib/browser.mjs> <majordomus> <screenshots dir> <steps dir>
//
// A step is a module in steps/, named `<NN>-<what-it-proves>.mjs` and walked in the order of its
// number, so a later issue adds a file and touches nothing else:
//
//   export const says = 'one line: what the step proved';
//   export async function walk(w) { ... }   // throw (w.fail) on anything that does not hold
//
// `w` is what every step shares: `base`, `mj` (the executable), `browser`, `page` (the walk's
// tab; a step may open more with `w.open()`, each watched like the first), `shots`, `fail(why)`,
// `sh(cmd, args)`, `WAIT` and `state`, an object a step leaves facts in for the steps after it.
// The walk refuses any console error, uncaught exception or failed request on any watched page,
// and prints one line per step and then `walked: <file> ...`, which the case compares with the
// files in steps/ so that a step that was added and never walked is a failure.
import { execFileSync } from 'node:child_process';
import { readdirSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const [base, browserLib, mj, shots, stepsDir] = process.argv.slice(2);
const { launch } = await import(browserLib);
const browser = await launch();
if (!browser) { console.log('NO-BROWSER'); process.exit(3); }

const WAIT = 60000;
const problems = [];
const fail = (why) => { throw new Error(why); };
const watch = (page, name) => {
  page.on('pageerror', (e) => problems.push(`${name}: uncaught ${e.message}`));
  page.on('response', (r) => {
    if (r.status() >= 400) problems.push(`${name}: ${r.status()} ${new URL(r.url()).pathname}`);
  });
  page.on('console', (m) => {
    if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) {
      problems.push(`${name}: console ${m.text()}`);
    }
  });
  page.setDefaultTimeout(WAIT);
  return page;
};
const tabs = [];
const open = async (options = { viewport: { width: 1440, height: 1200 } }) => {
  const page = watch(await browser.newPage(options), `tab ${tabs.length + 1}`);
  tabs.push(page);
  return page;
};
const sh = (cmd, args) => execFileSync(cmd, args, { encoding: 'utf8' }).trim();

const steps = readdirSync(stepsDir).filter((f) => /^\d+-[a-z0-9-]+\.mjs$/.test(f))
  .sort((a, b) => parseInt(a, 10) - parseInt(b, 10) || (a < b ? -1 : 1));
const walked = [];
let at = 'launch';
try {
  const w = { base, mj, browser, shots, fail, sh, open, WAIT, state: {} };
  w.page = await open();
  for (const file of steps) {
    at = file;
    const step = await import(pathToFileURL(join(stepsDir, file)).href);
    await step.walk(w);
    if (problems.length) fail(`the pages reported: ${problems.join(' | ')}`);
    console.log(`    ${file}: ${step.says}`);
    walked.push(file);
  }
} catch (error) {
  console.log(`    the walk stopped at ${at}: ${error.message}`);
  process.exitCode = 1;
} finally {
  // each tab is closed before the browser, as a person closes them: what a tab ran is taken then
  for (const tab of tabs) await tab.close().catch(() => {});
  await browser.close();
}
console.log(`walked: ${walked.join(' ')}`);
