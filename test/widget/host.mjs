// The document a real server gives an MCP Apps host, in a sandboxed frame of a real browser and
// fed by that server's own /mcp: node host.mjs <url> <widget> <subject or -> <recorded|refused>.
// The HOST is a stand-in written from the stable specification (2026-01-26), with its default
// content policy and no forms. It proves the server and the widget together, not any real host.
import { launch } from '../../scripts/lib/browser.mjs';

const [, , base, widget, named, expected, shot] = process.argv;
const subject = named === '-' ? undefined : named;
const TYPE = 'text/html;profile=mcp-app';
const POLICY = "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; media-src 'self' data:; connect-src 'none'";
let failed = 0;
const check = (name, ok, more = '') => {
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name} ${ok ? '' : more}`);
  if (!ok) failed += 1;
};
const settled = (p) => p.then(() => true, () => false);

// ---------------------------------------------------------------- the host's MCP client
let session = null;
let next = 1;
async function post(message) {
  const headers = { 'Content-Type': 'application/json', Accept: 'application/json, text/event-stream' };
  if (session) headers['Mcp-Session-Id'] = session;
  const response = await fetch(`${base}/mcp`, {
    method: 'POST', headers, body: JSON.stringify({ jsonrpc: '2.0', ...message }),
  });
  session = response.headers.get('mcp-session-id') || session;
  const text = await response.text();
  if (!text) return null;
  return JSON.parse(text.startsWith('{') ? text
    : text.split('\n').filter((l) => l.startsWith('data:')).pop().slice(5));
}
async function ask(method, params) {
  const answer = await post({ id: next++, method, params });
  if (answer.error) throw new Error(`${method}: ${answer.error.message}`);
  return answer.result;
}
await ask('initialize', {
  protocolVersion: '2025-06-18',
  clientInfo: { name: 'widget-case-host', version: '1' },
  capabilities: { extensions: { 'io.modelcontextprotocol/ui': { mimeTypes: [TYPE] } } },
});
await post({ method: 'notifications/initialized' });
const tool = (await ask('tools/list', {})).tools.find((t) => t.name === 'majordomus_widget');
const uri = tool?._meta?.ui?.resourceUri;
check('the tool names the document that draws it', uri === 'ui://majordomus/widget', uri);
const document_ = (await ask('resources/read', { uri })).contents[0];
check('the document has the MCP Apps type', document_.mimeType === TYPE, document_.mimeType);
const opening = { name: 'majordomus_widget', arguments: { widget, subject } };
const opened = await ask('tools/call', opening);
check('a host that draws nothing reads text', opened.content.some((c) => c.type === 'text' && c.text));

// ------------------------------------------------------------------------------- its page
const browser = await launch();
if (!browser) { console.log('NOBROWSER'); process.exit(0); }
// Tall enough that nothing scrolls: headless Chrome loses a click on a sandboxed frame that the
// page has just scrolled, and that would be read as a widget that does nothing.
const page = await (await browser.newContext({ viewport: { width: 760, height: 1800 } })).newPage();
const errors = [];
const calls = [];
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
page.on('pageerror', (e) => errors.push(String(e)));
await page.exposeFunction('callTool', (params) => { calls.push(params); return ask('tools/call', params); });
await page.route('http://host.test/', (route) => route.fulfill({
  contentType: 'text/html',
  body: '<!DOCTYPE html><iframe id="f" sandbox="allow-scripts" style="width:100%;height:300px;border:0"></iframe>',
}));
await page.goto('http://host.test/');
await page.evaluate(({ html, policy, first }) => {
  const frame = document.getElementById('f');
  const send = (m) => frame.contentWindow.postMessage({ jsonrpc: '2.0', ...m }, '*');
  window.addEventListener('message', async (event) => {
    if (event.source !== frame.contentWindow) return;
    const { id, method, params } = event.data;
    if (method === 'ui/initialize') {
      send({ id, result: { protocolVersion: '2026-01-26', hostInfo: { name: 'case', version: '1' },
        hostCapabilities: { serverTools: {} }, hostContext: { theme: 'dark', displayMode: 'inline' } } });
    } else if (method === 'ui/notifications/initialized') {
      send({ method: 'ui/notifications/tool-result', params: first });
    } else if (method === 'ui/notifications/size-changed') {
      frame.style.height = `${params.height}px`;
    } else if (method === 'tools/call') {
      try { send({ id, result: await window.callTool(params) }); }
      catch (e) { send({ id, error: { code: -32000, message: String(e.message) } }); }
    }
  });
  const meta = `<meta http-equiv="Content-Security-Policy" content="${policy}">`;
  frame.srcdoc = html.replace('<head>', `<head>${meta}`);
}, { html: document_.text, policy: POLICY, first: opened });
const frame = page.frameLocator('#f');
const view = frame.locator('[data-part="view"]');
check('the widget is drawn in the frame', await settled(view.waitFor({ timeout: 60000 })));
check('it shows the state the tool answered',
  await view.getByText(opened.structuredContent.view.headline).count() > 0);
check('it is fed by asking the host again', await frame.locator('mj-widget').getAttribute('data-state') === 'polling');

const other = (opened.structuredContent.view.choices || []).find(
  (c) => c.id !== opened.structuredContent.view.subject);
if (other) {
  const shows = (id) => settled(frame.locator(`[data-part="controls"][data-subject="${id}"]`)
    .waitFor({ state: 'attached', timeout: 60000 }));
  const select = frame.locator('select[data-subjects]');
  await select.selectOption(other.id);
  check('another subject is shown through the host', await shows(other.id));
  await select.selectOption(opened.structuredContent.view.subject);
  await shows(opened.structuredContent.view.subject);
}

// ------------------------------------------------------------------ an action, through the host
const act = async (form, value) => {
  await form.locator('input').fill(value);
  await form.locator('button').click();
  const said = form.locator('[data-said]').filter({ hasText: /^(Recorded\.|Not done: .+)$/ });
  await settled(said.waitFor({ timeout: 30000 }));
  return form.locator('[data-said]').textContent();
};
const note = `seen from an MCP host ${new Date().toISOString()}`;
const observe = frame.locator('form[data-action="observe"]');
const refused = await act(observe, note);
check('without a claim the host is told why nothing was written', /^Not done: ./.test(refused), refused);
if (expected === 'recorded') {
  const native = await (await browser.newContext()).newPage();
  await native.goto(`${base}/ui/widgets/${widget}`);
  await native.locator('mj-widget[data-state="live"]').waitFor({ timeout: 60000 });
  if (subject) await native.locator('select[data-subjects]').selectOption(subject);
  const claimed = await act(frame.locator('form[data-action="claim"]'), 'Checking the widget from an MCP host');
  check('the claim is taken through the host', claimed === 'Recorded.', claimed);
  const wrote = await act(observe, note);
  check('the observation is written through the host', wrote === 'Recorded.', wrote);
  check('the frame shows it', await settled(view.getByText(note).waitFor({ state: 'attached', timeout: 60000 })));
  check('a browser on /ui shows it without a reload',
    await settled(native.getByText(note).waitFor({ state: 'attached', timeout: 60000 })));
  const http = await (await fetch(`${base}/api/v1/widgets/read?${new URLSearchParams({ widget, subject })}`)).json();
  const mcp = (await ask('tools/call', opening)).structuredContent;
  check('HTTP and MCP answer the same view', JSON.stringify(http.view) === JSON.stringify(mcp.view));
}
check('the host chose the session, never the frame', calls.every((c) => !('session' in c.arguments)));
check('nothing broke the content policy', errors.length === 0, errors.slice(0, 3).join(' | '));
if (shot) await page.screenshot({ path: shot, fullPage: true });
await browser.close();
console.log(failed ? `FAILED ${failed}` : 'ALL PASSED');
process.exit(failed ? 1 : 0);
