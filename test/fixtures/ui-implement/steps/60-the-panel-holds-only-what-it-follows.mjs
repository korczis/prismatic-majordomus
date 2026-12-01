// Step 60 (the review of I4882 and I4883): what the Implement panel holds in the browser is
// bounded, and it lets go of what nobody reads.
//
// In a tab of its own, whose WebSocket constructor this step counts (an init script; the page's
// client is unchanged), on the walk's server:
//   - I0003's page, served naming a bound of 2 (the server renders the most it replays of a run,
//     `data-mj-implement-bound`; this step rewrites the number), replays the run step 40 ran to
//     its end and keeps its newest 2 lines and 2 timeline entries, saying that older ones left;
//   - I0001 is implemented again under a key of this step's own, and held queued (no worker has
//     asked for work since step 40). Its page follows that run and the one step 40 cancelled:
//     the cancelled run's channel closes once its replay reached its end, the held run's stays
//     open, and a preview closed meanwhile leaves the panel the reader's (`aria-busy`), so the
//     screen's refresh does not replace it;
//   - the panel removed from the page, as a refresh replacing it would, closes the held run's
//     channel;
//   - the same page served naming 0 runs followed live at once (`data-mj-implement-follow-max`)
//     shows both runs and opens no channel for either, saying so.
import { ask } from './20-implement-is-confirmed-by-the-server-and-started-once.mjs';

export const says = 'a long run kept its newest lines and events and said so, an ended run\'s '
  + 'channel closed after its replay, a closed preview left a followed run\'s panel busy, a '
  + 'removed panel closed its channels, and runs past the live limit opened none';

// the block of the run `id` in the panel
const block = (page, id) => page.locator(`#implement section[data-mj-run="${id}"]`);

// the execution channels the tab has opened, and how many of them are open now
const channels = (page) => page.evaluate(() => window.mjSockets
  .filter((s) => s.url.includes('execution='))
  .map((s) => ({ url: s.url, open: s.readyState <= 1 })));

// serve `issue`'s page with its Implement panel's attributes rewritten by `rewrite`; the answer
// is the server's otherwise. Returns what undoes it.
async function rewritten(page, issue, rewrite) {
  const mine = (url) => url.pathname === '/ui/prs' && url.searchParams.get('issue') === issue;
  await page.route(mine, async (route) => {
    const response = await route.fetch();
    const headers = { ...response.headers() };
    delete headers['content-length'];
    const body = rewrite(await response.text());
    await route.fulfill({ status: response.status(), headers, body });
  });
  return () => page.unroute(mine);
}

// what a person's confirmed Implement sends, from the server's own origin, under `key`
async function implement(base, issue, key) {
  const post = (body) => fetch(`${base}/api/v1/devtask/start`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Origin: base },
    body: JSON.stringify(body),
  }).then((r) => r.json());
  const preview = await post({ kind: 'issue', id: issue, idempotency_key: key });
  const token = preview.confirmation && preview.confirmation.token;
  const confirmed = { kind: 'issue', id: issue, idempotency_key: key, confirmation: token };
  const started = await post(confirmed);
  const run = (started.started || [])[0];
  if (!run) throw new Error(`${issue} under ${key} started nothing: ${JSON.stringify(started)}`);
  return run;
}

export async function walk(w) {
  const { base, fail } = w;
  const page = await w.open();
  await page.addInitScript(() => {
    const Native = window.WebSocket;
    window.mjSockets = [];
    window.WebSocket = class extends Native {
      constructor(...args) {
        super(...args);
        window.mjSockets.push(this);
      }
    };
  });

  // a bound of 2: the newest 2 lines and 2 timeline entries of the run step 40 ran, said so
  let undo = await rewritten(page, 'I0003',
    (html) => html.replace(/data-mj-implement-bound="\d+"/, 'data-mj-implement-bound="2"'));
  await page.goto(`${base}/ui/prs?issue=I0003`, { waitUntil: 'networkidle' });
  const done = page.locator('#implement section[data-mj-run-role="run"]');
  await done.locator('[data-mj-run-event="execution.completed"]').waitFor();
  const note = { hasText: 'keeps the newest 2 of each' };
  await done.locator('p[data-mj-run-trimmed]', note).waitFor();
  const lines = await done.locator('[data-mj-run-output] [data-mj-run-line]').count();
  const items = await done.locator('[data-mj-run-steps] > li').count();
  if (lines !== 2 || items !== 2) fail(`a bound of 2 kept ${lines} lines and ${items} entries`);
  if (await done.getAttribute('data-mj-run-kept') !== '2') fail('the run does not name its bound');
  await undo();

  // a run held queued, and the one step 40 cancelled, on I0001's page
  const held = await implement(base, 'I0001', 'walk-60-held');
  if (held.standing !== 'queued') fail(`the run under this step's key is ${held.standing}`);
  const id = held.execution.id;
  await page.goto(`${base}/ui/prs?issue=I0001`, { waitUntil: 'networkidle' });
  const cancelled = block(page, w.state.execution);
  await cancelled.locator('[data-mj-run-event="execution.cancelled"]').waitFor();
  const queued = block(page, id);
  const reason = { hasText: 'not_placed' };
  await queued.locator('[data-mj-run-event="execution.diagnostic"]', reason).waitFor();
  // the ended run's channel lets go once its replay reached its end; the held run's stays
  await cancelled.locator('[data-mj-run-channel]', { hasText: 'offline' }).waitFor();
  await page.waitForFunction((held) => {
    const open = window.mjSockets.filter((s) => s.url.includes('execution=') && s.readyState <= 1);
    return open.length === 1 && open[0].url.includes(`execution=${held}`);
  }, id);
  if (await page.locator('#implement').getAttribute('aria-busy') !== 'true') {
    fail('a followed run left the panel the screen\'s');
  }

  // a preview closed while runs are followed leaves the panel the reader's
  await ask(page);
  await page.click('#implement [data-mj-implement-cancel]');
  if (await page.locator('#implement').getAttribute('aria-busy') !== 'true') {
    fail('closing a preview handed a panel with followed runs back to the screen\'s refresh');
  }

  // the panel removed, as a refresh replacing it would: its open channel is closed
  await page.evaluate(() => document.getElementById('implement').remove());
  await page.waitForFunction(() => window.mjSockets.every(
    (s) => !s.url.includes('execution=') || s.readyState > 1));
  await page.screenshot({ path: `${w.shots}/60-removed.png`, fullPage: true });

  // no run followed live at once: both are shown, and no channel is opened for either
  undo = await rewritten(page, 'I0001', (html) => html.replace(
    /data-mj-implement-follow-max="\d+"/, 'data-mj-implement-follow-max="0"'));
  await page.goto(`${base}/ui/prs?issue=I0001`, { waitUntil: 'networkidle' });
  for (const run of [w.state.execution, id]) {
    const said = block(page, run).locator('[data-mj-run-said]', { hasText: 'not followed live' });
    await said.waitFor();
  }
  const opened = await channels(page);
  if (opened.length) fail(`past the live limit the page opened ${JSON.stringify(opened)}`);
  await undo();
}
