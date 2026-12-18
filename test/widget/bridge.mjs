// widget.js in a sandboxed frame of a real browser, against a SIMULATED MCP Apps host written
// from the stable specification (2026-01-26). It proves the bridge's own behaviour, not any
// real host. The frame allows scripts and no forms, which is all the specification promises.
import { readFileSync } from 'node:fs';
import { launch } from '../../scripts/lib/browser.mjs';

const script = readFileSync(new URL('../../share/ui/widget.js', import.meta.url), 'utf8');
let failed = 0;
const check = (name, ok, more = '') => { console.log(`${ok ? 'PASS' : 'FAIL'} ${name} ${ok ? '' : more}`); if (!ok) failed += 1; };
const browser = await launch();
if (!browser) { console.log('NOBROWSER'); process.exit(0); }
const doc = `<!DOCTYPE html><html><body><mj-widget data-host="mcp"></mj-widget><script>${script}</script></body></html>`;
const open = async (mode) => {
  const page = await browser.newPage(); page.errors = []; page.on('pageerror', (e) => page.errors.push(String(e)));
  await page.route('http://host.test/', (route) => route.fulfill({ contentType: 'text/html', body: '<!DOCTYPE html><iframe id="f" sandbox="allow-scripts"></iframe>' }));
  await page.goto('http://host.test/');
  await page.evaluate(({ doc, mode }) => {
    const f = document.getElementById('f'); window.log = []; window.writes = []; window.rev = 1; window.notes = [];
    const call = { tool: 'write_tool', path: '/p', input: { kind: 'observation', task: 'i1' }, identity: 'session', retry_key: 'idempotency' };
    const html = () => `<div><p data-part="state"></p><div data-part="view"><b id="rev">rev ${window.rev}</b><details data-section="0"><summary>n</summary>${window.notes.join()}</details></div><div data-part="controls" data-subject="i1"><form data-action="o" data-call='${JSON.stringify(call)}'><input name="title" required><button type="submit" disabled>Go</button><p data-said></p></form></div></div>`;
    const answer = (draw) => ({ structuredContent: { widget: { id: 'w' }, view: { subject: 'i1' }, revision: String(window.rev), html: draw ? html() : undefined }, content: [] });
    const send = (m) => f.contentWindow.postMessage({ jsonrpc: '2.0', ...m }, '*'); window.send = send;
    addEventListener('message', (e) => {
      if (e.source !== f.contentWindow) return; const m = e.data; window.log.push(m);
      if (m.method === 'ui/initialize') send({ id: m.id, result: { protocolVersion: '2026-01-26', hostContext: { theme: 'dark' } } });
      if (m.method === 'ui/notifications/initialized' && mode !== 'silent') send({ method: 'ui/notifications/tool-result', params: answer(false) });
      if (m.method === 'tools/call') {
        if (m.params.name === 'majordomus_widget') send({ id: m.id, result: answer(m.params.arguments.draw) });
        else { window.writes.push(m.params.arguments);
          if (window.writes.length === 1 && mode === 'refuse') send({ id: m.id, result: { isError: true, content: [{ type: 'text', text: 'refused: no' }] } });
          else { window.notes.push(m.params.arguments.title); window.rev += 1; send({ id: m.id, result: { content: [], structuredContent: {} } }); } }
      }
    });
    f.srcdoc = doc;
  }, { doc, mode });
  return { page, frame: page.frameLocator('#f') };
};
const settled = (p) => p.then(() => true, () => false);
const run = {
  async normal() {
    const { page, frame } = await open('normal');
    check('the drawing arrives', await settled(frame.locator('#rev').waitFor({ timeout: 8000 })));
    const log = await page.evaluate(() => window.log.map((m) => m.method));
    check('handshake order', log[0] === 'ui/initialize' && log[1] === 'ui/notifications/initialized', log.join());
    const init = await page.evaluate(() => window.log[0].params);
    check('initialize parameters', init.protocolVersion === '2026-01-26' && !!init.appCapabilities && !!init.clientInfo && !!init.appInfo);
    const read = await page.evaluate(() => window.log.find((m) => m.method === 'tools/call').params.arguments);
    check('it reads the widget the host opened', read.widget === 'w' && read.subject === 'i1' && read.draw === true, JSON.stringify(read));
    check('the host theme is applied', await frame.locator('html').getAttribute('class').then((c) => (c ?? '').includes('dark')));
    check('it tells its size', await page.evaluate(() => window.log.some((m) => m.method === 'ui/notifications/size-changed' && m.params.height > 0)));
    await frame.locator('summary').click(); await frame.locator('input').fill('note <img src=x onerror=1>'); await frame.locator('button').click();
    check('an action says it was recorded', await settled(frame.getByText('Recorded.').waitFor({ timeout: 8000 })));
    const w = await page.evaluate(() => window.writes);
    check('one write, fixed input kept, no invented session', w.length === 1 && w[0].task === 'i1' && !('session' in w[0]) && /^[0-9a-f]{32}$/.test(w[0].idempotency), JSON.stringify(w));
    check('the new state is shown', (await frame.locator('#rev').textContent()) === 'rev 2');
    check('an opened list stays open', await frame.locator('details').evaluate((d) => d.open));
    await frame.locator('input').fill('half-written'); await page.evaluate(() => { window.rev = 9; });
    check('a poll brings a later state', await settled(frame.getByText('rev 9').waitFor({ timeout: 30000 })));
    check('a poll keeps what is being typed', (await frame.locator('input').inputValue()) === 'half-written');
    await page.evaluate(() => { window.log.length = 0; window.send({ id: 77, method: 'ui/resource-teardown', params: {} }); window.send({ id: 78, method: 'no/such' }); });
    await page.waitForFunction(() => window.log.filter((m) => m.id === 77 || m.id === 78).length === 2, null, { timeout: 5000 }).catch(() => {});
    const replies = await page.evaluate(() => window.log);
    check('teardown is answered', replies.some((m) => m.id === 77 && m.result)); check('an unknown request is refused', replies.some((m) => m.id === 78 && m.error?.code === -32601));
    check('teardown ends the polling', await frame.locator('mj-widget').evaluate((w) => w.started === false && w.unfollow === null));
    check('no script error', page.errors.length === 0, page.errors.join());
  },
  async refuse() {
    const { page, frame } = await open('refuse'); await frame.locator('input').fill('x'); await frame.locator('button').click();
    check('a refusal is said', await settled(frame.getByText('Not done: refused: no').waitFor({ timeout: 8000 }))); check('what was typed stays after a refusal', (await frame.locator('input').inputValue()) === 'x');
    await frame.locator('input').press('Enter'); await settled(frame.getByText('Recorded.').waitFor({ timeout: 8000 }));
    check('a retry carries the same key', await page.evaluate(() => window.writes.length === 2 && window.writes[0].idempotency === window.writes[1].idempotency));
  },
  async empty() {
    const { page, frame } = await open('normal'); await frame.locator('#rev').waitFor(); await frame.locator('button').click();
    await frame.locator('input:invalid').waitFor(); check('an empty required field sends nothing', (await page.evaluate(() => window.writes.length)) === 0);
  },
  async silent() {
    const { frame } = await open('silent');
    check('a host that sends no first result still gets a drawing', await settled(frame.locator('#rev').waitFor({ timeout: 16000 })));
  },
};
await Promise.all(Object.entries(run).map(([name, f]) => f().catch((e) => check(`${name} ran`, false, String(e).split('\n')[0]))));
await browser.close(); console.log(failed ? `FAILED ${failed}` : 'ALL PASSED'); process.exit(failed ? 1 : 0);
