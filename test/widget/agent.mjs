// What /ui/widgets offers an agent in the browser (WebMCP): node agent.mjs <url> [widget.js].
// The browser's side is a STAND-IN with the interface of the draft of 2026-12-18, because no
// browser has it without a flag. Both places a browser may put it are walked, and neither.
import { readFileSync } from 'node:fs';
import { launch } from '../../scripts/lib/browser.mjs';

const [, , base, script] = process.argv;
let failed = 0;
const check = (name, ok, more = '') => {
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name} ${ok ? '' : more}`);
  if (!ok) failed += 1;
};
const browser = await launch();
if (!browser) { console.log('NOBROWSER'); process.exit(0); }
const about = await (await fetch(`${base}/api/v1/capability?id=widgets.read`)).json();

const open = async (place, answer) => {
  const page = await (await browser.newContext()).newPage();
  const seen = { asked: 0, errors: [] };
  page.on('pageerror', (e) => seen.errors.push(String(e)));
  if (script) {
    await page.route(/widget\.js/, (route) => route.fulfill({
      contentType: 'text/javascript', body: readFileSync(script, 'utf8') }));
  }
  await page.route(/\/api\/v1\/capability\?/, (route) => {
    seen.asked += 1;
    return answer ? route.fulfill(answer) : route.continue();
  });
  await page.addInitScript((where) => {
    window.offered = [];
    const tools = { registerTool: async (tool) => { window.offered.push(tool); } };
    if (where === 'window') Object.defineProperty(window, 'toolManager', { value: tools });
    if (where === 'document') Object.defineProperty(document, 'modelContext', { value: tools });
    if (where === 'none') {
      Object.defineProperty(window, 'toolManager', { value: undefined });
      Object.defineProperty(document, 'modelContext', { value: undefined });
    }
  }, place);
  await page.goto(`${base}/ui/widgets`);
  await page.waitForFunction(() => {
    const all = [...document.querySelectorAll('mj-widget')];
    return all.length > 1 && all.every((w) => w.dataset.state === 'live');
  }, null, { timeout: 60000 });
  await page.waitForLoadState('networkidle').catch(() => {});
  return { page, seen };
};

for (const place of ['window', 'document']) {
  const { page, seen } = await open(place);
  await page.waitForFunction(() => window.offered.length > 0, null, { timeout: 20000 }).catch(() => {});
  const offered = await page.evaluate(() => window.offered.map((t) => JSON.parse(JSON.stringify(t))));
  check(`${place}: a page of many widgets offers one tool`, offered.length === 1 && seen.asked === 1,
    `${offered.length} offered, asked ${seen.asked} times`);
  const [tool] = offered;
  const words = tool?.naturalLanguageProperties;
  check(`${place}: its words and schemas are the registry's`, tool?.name === about.exposure.mcp.tool
    && words.description === about.description
    && JSON.stringify(words.inputSchema) === JSON.stringify(about.input.schema)
    && JSON.stringify(words.outputSchema) === JSON.stringify(about.output.schema), JSON.stringify(tool)?.slice(0, 200));
  check(`${place}: it says that it only reads and that its text is not to be trusted`,
    words?.annotations.readOnlyHint && words?.annotations.untrustedContentHint);
  const read = await page.evaluate(() => window.offered[0].execute({ widget: 'mesh.status' }));
  const http = await (await fetch(`${base}/api/v1/widgets/read?widget=mesh.status`)).json();
  check(`${place}: it answers what the route answers`, read.widget.id === 'mesh.status'
    && read.view.headline === http.view.headline && !read.html);
  check(`${place}: what is refused there is refused here`, await page.evaluate(
    () => window.offered[0].execute({ widget: 'none' }).then(() => false, (e) => e.message.length > 0)));
  check(`${place}: no error on the page`, seen.errors.length === 0, seen.errors.join(' | '));
}
const none = await open('none');
check('a browser without it is asked for nothing', none.seen.asked === 0 && none.seen.errors.length === 0);
const writes = await open('window', { json: { ...about, execution: { ...about.execution, effect: 'repository_mutation' } } });
check('a capability that writes is not offered', writes.seen.asked === 1
  && await writes.page.evaluate(() => window.offered.length) === 0);
const broken = await open('window', { status: 500, json: {} });
check('a registry that does not answer leaves the page as it was', broken.seen.asked === 1
  && broken.seen.errors.length === 0 && await broken.page.evaluate(() => window.offered.length) === 0);
await browser.close();
console.log(failed ? `FAILED ${failed}` : 'ALL PASSED');
process.exit(failed ? 1 : 0);
