// Step 40 (I4882): the run streams to the page over /events, and Cancel on the live panel stops it.
//
// On I0001's page the reader implements again and is answered the run step 20 left held: the
// live panel shows it queued, with the server's reason, and offers Retry placement. This node
// then asks for work (the fixture worker adapter appears where MAJORDOMUS_WORKER_ADAPTER names
// it), Retry placement places the run, and its steps and output lines arrive on the page one by
// one while the worker runs: bounded, its standard error marked, the planted credential replaced.
// The page asks nothing of the execution over HTTP while its socket is open. A cancel from
// another origin is refused; the panel's Cancel ends the run cancelled, the worker's process
// group is gone (asked by the exact id it wrote) and the timeline says the claim was released.
// Then I0003's run is implemented, streams to its end, and Deliver opens its pull request on the
// fixture forge, followed in the same panel. Close hands the panel back to the screen.
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { ask } from './20-implement-is-confirmed-by-the-server-and-started-once.mjs';

export const says = 'a held run was placed by Retry placement and streamed its steps and lines '
  + 'live with no polling, bounded and scrubbed, another origin could not cancel it, Cancel '
  + 'stopped its process group and released its claim, and a succeeded run was delivered';

const PLANTED = process.env.GH_TOKEN || '';

// the fixture forge's pull-request API: 201 with pull request 7, every request kept
function forge(port) {
  const seen = [];
  const server = createServer((req, res) => {
    let body = '';
    req.on('data', (c) => { body += c; });
    req.on('end', () => {
      seen.push({ method: req.method, path: req.url, auth: req.headers.authorization, body });
      const pull = req.method === 'POST' && req.url.endsWith('/pulls');
      const answer = pull ? '{"number":7,"html_url":"https://forge.invalid/owner/repo/pull/7"}' : '{}';
      // a length, not chunks: the server's client reads a body by its Content-Length
      res.writeHead(pull ? 201 : 404, {
        'Content-Type': 'application/json',
        'Content-Length': Buffer.byteLength(answer),
      });
      res.end(answer);
    });
  });
  return new Promise((resolve) => server.listen(port, '127.0.0.1', () => resolve({ server, seen })));
}

// the block of the run of an issue, as the panel shows it
const block = (page, label) => page.locator(
  `#implement [data-mj-implement-runs] section[data-mj-run-role="run"][aria-label$=" of ${label}"]`);

// The worker writes these two lines 0.8 s apart (worker.sh). Lines handed over together reach
// the page within a few milliseconds of each other, so a quarter of that gap tells the two apart.
const FIRST = 'line 1 of the work on I0001';
const LAST = 'waiting to be cancelled';
const SPREAD_MS = 200;

// note in the page when each text is first drawn as an output line. The page's own clock is
// read: counting lines from here took a round trip, which on a loaded runner outlasted the
// worker's whole output, so lines that had arrived one by one were read as arriving together.
// The body is watched, not the panel: the page's own reading replaces the screen the panel is in.
const stampArrivals = (page, ...texts) => page.evaluate((wanted) => {
  const at = {};
  window.mjArrivals = at;
  new MutationObserver(() => {
    const drawn = [...document.querySelectorAll('#implement [data-mj-run-line]')];
    for (const text of wanted) {
      if (!(text in at) && drawn.some((l) => l.textContent.includes(text))) at[text] = performance.now();
    }
  }).observe(document.body, { childList: true, subtree: true, characterData: true });
}, texts);

// confirm the preview and return the block of the run of `label`, once the server answered the
// start: a run it already held is shown from the page's load (I4883), so the block alone does not
// say the confirmed start was answered
async function confirm(page, label) {
  await page.click('#implement [data-mj-implement-confirm]');
  await page.waitForSelector('#implement [data-mj-implement-executions]');
  const run = block(page, label);
  await run.waitFor();
  return run;
}

export async function walk(w) {
  const { page, base, fail } = w;
  const adapter = process.env.MAJORDOMUS_WORKER_ADAPTER;
  const port = Number(process.env.UI_IMPLEMENT_FORGE_PORT);
  if (!adapter || !port || PLANTED.length < 8) fail('the case set no adapter path, forge port or credential');
  const { server, seen } = await forge(port);
  try {
    // what the page asks over HTTP, and the channels it opens, from here on
    const asked = [];
    const channels = [];
    page.on('request', (r) => asked.push(`${r.method()} ${new URL(r.url()).pathname}`));
    page.on('websocket', (ws) => channels.push(new URL(ws.url()).pathname + new URL(ws.url()).search));

    await page.goto(`${base}/ui/prs?issue=I0001`, { waitUntil: 'networkidle' });
    await ask(page);
    const held = await confirm(page, 'I0001');
    await page.waitForSelector('#implement section[data-mj-run-role="run"][data-mj-run-state="queued"]');
    const id = await held.getAttribute('data-mj-run');
    if (id !== w.state.execution) fail(`the panel follows ${id}, not ${w.state.execution}`);
    await held.locator('[data-mj-run-event="execution.diagnostic"]', { hasText: 'not_placed' }).waitFor();
    if (await page.locator('#implement').getAttribute('aria-busy') !== 'true') {
      fail('a followed run does not keep the panel the reader\'s');
    }

    // this node asks for work: the adapter appears where the server looks for it
    w.sh('cp', [fileURLToPath(new URL('../worker.sh', import.meta.url)), adapter]);
    const from = asked.length;
    await stampArrivals(page, FIRST, LAST);
    await held.locator('[data-mj-run-act="retry"]').click();
    await held.locator('[data-mj-run-said]', { hasText: 'placement asked again: started' }).waitFor();
    const lines = held.locator('[data-mj-run-output] [data-mj-run-line]');
    await lines.filter({ hasText: LAST }).waitFor();
    const arrived = await page.evaluate(() => window.mjArrivals);
    const spread = arrived[LAST] - arrived[FIRST];
    if (!(spread >= SPREAD_MS)) {
      fail(`the lines arrived together, not as the worker wrote them: ${Math.round(spread)} ms apart`);
    }
    const out = await held.locator('[data-mj-run-output]').innerText();
    if (!out.includes('the worker sees GH_TOKEN=«credential»') || out.includes(PLANTED)) {
      fail(`the planted credential was not replaced: ${out}`);
    }
    const long = out.split('\n').find((l) => l.startsWith('long:'));
    if (!long || long.length > 2000 || !long.endsWith('…')) fail(`a long line reads ${long && long.length} characters`);
    if (await held.locator('[data-mj-run-line="stderr"]', { hasText: 'line 4 goes to standard error' }).count() !== 1) {
      fail('standard error is not marked');
    }
    if (await held.locator('[data-mj-run-step="work"]').count() !== 1) fail('the work step is not shown');
    if (await held.getAttribute('data-mj-run-state') !== 'running') fail('the run does not read running');

    // another origin may not stop it
    const refused = await fetch(`${base}/api/v1/executions/cancel`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Origin: 'https://evil.example' },
      body: JSON.stringify({ id }),
    });
    if (refused.status !== 403) fail(`a cancel from another origin was answered ${refused.status}`);
    const snapshot = await (await fetch(`${base}/api/v1/executions/get?id=${id}`)).json();
    if (snapshot.state !== 'running') fail(`another origin's cancel left it ${snapshot.state}`);
    const pid = readFileSync(`${snapshot.input.worktree}/worker.pid`, 'utf8').trim();
    // the group asked by the exact id the worker wrote: signal 0 delivers nothing
    const alive = () => { try { process.kill(-Number(pid), 0); return true; } catch { return false; } };
    if (!alive()) fail('the worker\'s process group is not running');

    // the panel's Cancel stops it, and says so
    await held.locator('[data-mj-run-act="cancel"]').click();
    await page.waitForSelector(`#implement section[data-mj-run="${id}"][data-mj-run-state="cancelled"]`);
    const said = await held.locator('[data-mj-run-said]').innerText();
    if (!said.startsWith('cancelled: the worker was stopped')) fail(`the panel says "${said}"`);
    const claim = await held.locator('[data-mj-run-event="execution.issue_claim"]').last().innerText();
    if (!claim.includes('released')) fail(`the claim reads "${claim}"`);
    if (await held.locator('[data-mj-run-act="cancel"]').count() !== 0) fail('a cancelled run still offers Cancel');
    // killed at once; a member reparented to init is gone once init has reaped it
    for (let i = 0; i < 100 && alive(); i++) await new Promise((r) => setTimeout(r, 100));
    if (alive()) fail('the worker\'s process group outlived its cancellation');

    // the run was followed on its channel, and never asked over HTTP while it was open
    if (!channels.some((c) => c === `/events?execution=${id}`)) fail(`no channel followed ${id}: ${channels}`);
    const polled = asked.slice(from).filter((r) => r.startsWith('GET /api/v1/executions'));
    if (polled.length) fail(`the page polled the execution: ${polled.join(', ')}`);
    await page.screenshot({ path: `${w.shots}/40-cancelled.png`, fullPage: true });

    // a run that succeeds is delivered from the panel
    await page.goto(`${base}/ui/prs?issue=I0003`, { waitUntil: 'networkidle' });
    await ask(page);
    const done = await confirm(page, 'I0003');
    await page.waitForSelector('#implement section[data-mj-run-role="run"][data-mj-run-state="succeeded"]', { timeout: w.WAIT });
    const finished = await done.locator('[data-mj-run-output]').innerText();
    if (!finished.includes('the answer is written')) fail(`the succeeded run wrote ${finished}`);
    if (await done.locator('[data-mj-run-step="push"][data-mj-run-step-state="ok"]').count() !== 1) {
      fail('the pushed branch is not shown');
    }
    await done.locator('[data-mj-run-act="deliver"]').click();
    const delivered = page.locator('#implement section[data-mj-run-role="delivery"]');
    const ends = ['succeeded', 'failed', 'refused', 'cancelled']
      .map((e) => `#implement section[data-mj-run-role="delivery"][data-mj-run-state="${e}"]`).join(', ');
    await page.waitForSelector(ends);
    if (await delivered.getAttribute('data-mj-run-state') !== 'succeeded') {
      fail(`the delivery ended: ${await delivered.innerText()}`);
    }
    const opened = await delivered.locator('[data-mj-run-step="deliver"]').innerText();
    if (!opened.includes('#7 https://forge.invalid/owner/repo/pull/7')) fail(`the delivery reads "${opened}"`);
    const pulls = seen.filter((r) => r.method === 'POST');
    if (pulls.length !== 1 || pulls[0].path !== '/repos/owner/repo/pulls') {
      fail(`the forge was asked ${JSON.stringify(seen.map((r) => r.path))}`);
    }
    if (await delivered.locator('[data-mj-run-act="deliver"]').count() !== 0) fail('a delivery offers Deliver');
    await page.screenshot({ path: `${w.shots}/40-delivered.png`, fullPage: true });

    // Close hands each run back, and the panel to the screen
    const shown = page.locator('#implement section[data-mj-run]');
    for (let n = await shown.count(); n > 0; n--) {
      await shown.first().locator('[data-mj-run-act="close"]').click();
    }
    if (await page.locator('#implement section[data-mj-run]').count() !== 0) fail('Close left a run shown');
    if (await page.locator('#implement').getAttribute('aria-busy') !== 'false') fail('Close left the panel busy');
  } finally {
    server.close();
    // the next walk starts from a node that has not asked for work, and from issues no branch
    // holds, as the first one did
    w.sh('rm', ['-f', adapter]);
    for (const issue of ['I0001', 'I0003']) {
      const branch = `feature/${issue}-issue-${issue}`;
      const tree = w.sh('git', ['worktree', 'list', '--porcelain'])
        .split('\n\n').find((t) => t.includes(`branch refs/heads/${branch}`));
      if (tree) w.sh('git', ['worktree', 'remove', '--force', tree.split('\n')[0].slice('worktree '.length)]);
      for (const git of [[], ['--git-dir', '.forge/origin.git']]) {
        if (w.sh('git', [...git, 'branch', '--list', branch])) w.sh('git', [...git, 'branch', '-D', branch]);
      }
    }
  }
}
