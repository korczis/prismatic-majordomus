// Step 60 (I4885): nothing of a run is lost silently.
//
// On a server of its own, over a copy of the fixture whose claims run out in three seconds:
//   - a socket dropped mid-run (the walk closes the page's channel once it carried line 2) is
//     reconnected by the page, which says so, from the sequence it rendered last, and the page
//     then holds every event of the run once: no gap, no duplicate;
//   - the worker killed mid-run by its exact pid ends the run failed, interrupted, with every
//     line it kept and its claim released, and the page offers Implement again;
//   - Implement again previews and starts the next attempt, under implement-I0001-attempt-2, and
//     the first attempt's record is unchanged;
//   - the server killed while that attempt runs, and started again: the next server stops the
//     worker it was left by the pid the run named (the walk does not), and the page shows the
//     attempt with its kept lines, the worker stopped and its outcome not known; nothing ran it
//     again, and a keyed start sent again after the restart is answered its execution;
//   - Reconcile reads what the attempt left behind, says it, and ends it failed: origin holds no
//     branch of it; a page reloaded after it shows the same end, not the outcome that was not
//     known.
import { copyFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ask } from './20-implement-is-confirmed-by-the-server-and-started-once.mjs';
import { serve, until } from './50-a-reload-a-late-viewer-and-a-restart-replay-the-run.mjs';

export const says = 'a dropped socket resumed from the last rendered sequence with no gap or '
  + 'duplicate, a killed worker ended its run interrupted, Implement again started attempt 2 '
  + 'leaving the first unchanged, a killed server\'s worker was stopped by its successor, the '
  + 'run read unknown_outcome and was not run again, and Reconcile said what it found';

const block = (page, id) => page.locator(`#implement [data-mj-implement-runs] section[data-mj-run="${id}"]`);
const lines = (run) => run.locator('[data-mj-run-output] [data-mj-run-line]');
const alive = (pid) => { try { process.kill(-pid, 0); return true; } catch { return false; } };

async function gone(pid) {
  for (let i = 0; i < 100 && alive(pid); i++) await new Promise((r) => setTimeout(r, 100));
  return !alive(pid);
}

// the run's event sequences as the page holds them, and as the server's history holds them
async function sequences(run) {
  return run.locator('[data-mj-run-seq]').evaluateAll(
    (items) => items.map((i) => Number(i.dataset.mjRunSeq)));
}

async function history(base, id) {
  return (await (await fetch(`${base}/api/v1/executions/events?id=${id}&limit=500`)).json()).events;
}

const post = (base, path, body) => fetch(`${base}${path}`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json', Origin: base },
  body: JSON.stringify(body),
}).then(async (r) => ({ status: r.status, body: await r.json() }));

export async function walk(w) {
  const { page, fail } = w;
  // a copy of the fixture, with a forge of its own and claims that run out in three seconds
  const root = join(mkdtempSync(join(tmpdir(), 'ui-implement-60-')), 'repo');
  w.sh('git', ['clone', '-q', '.', root]);
  const mesh = join(root, '.ai/repo/mesh/majordomus.yaml');
  writeFileSync(mesh, readFileSync(mesh, 'utf8').replace('expiry_seconds: 30', 'expiry_seconds: 3'));
  w.sh('git', ['-C', root, '-c', 'user.name=walk', '-c', 'user.email=walk@example.invalid',
    'commit', '-qam', 'claims run out in three seconds', '--no-verify']);
  const forge = join(root, '.forge', 'origin.git');
  w.sh('git', ['init', '-q', '--bare', forge]);
  w.sh('git', ['-C', root, 'remote', 'set-url', 'origin', forge]);
  w.sh('git', ['-C', root, 'push', '-q', 'origin', 'HEAD:refs/heads/master']);
  const adapter = join(root, '.forge', 'worker.sh');
  copyFileSync(fileURLToPath(new URL('../worker.sh', import.meta.url)), adapter);
  const env = { MAJORDOMUS_WORKER_ADAPTER: adapter };
  let own = await serve(w, root, env);
  try {
    // ---- a dropped socket: the walk closes the page's channel once it carried line 2
    const opened = [];
    let dropped = false;
    await page.routeWebSocket(/\/events\?execution=/, (ws) => {
      opened.push(new URL(ws.url()).search);
      const server = ws.connectToServer();
      server.onMessage((message) => {
        ws.send(message);
        if (!dropped && String(message).includes('line 2 of the work on I0001')) {
          dropped = true;
          ws.close();
        }
      });
    });
    await page.goto(`${own.base}/ui/prs?issue=I0001`, { waitUntil: 'networkidle' });
    // what the channel badge says, every time it says it
    await page.evaluate(() => {
      window.mjChannelSaid = [];
      new MutationObserver(() => {
        for (const badge of document.querySelectorAll('[data-mj-run-channel]')) {
          const said = window.mjChannelSaid;
          if (said[said.length - 1] !== badge.textContent) said.push(badge.textContent);
        }
      }).observe(document.querySelector('#implement'), { subtree: true, childList: true, characterData: true });
    });
    await ask(page);
    await page.click('#implement [data-mj-implement-confirm]');
    await page.waitForSelector('#implement [data-mj-implement-executions]');
    const first = await page.locator('#implement [data-mj-implement-executions]').getAttribute('data-mj-implement-executions');
    const run = block(page, first);
    await lines(run).filter({ hasText: 'waiting to be cancelled' }).waitFor();
    if (!dropped || opened.length < 2) fail(`the channel was not dropped and reopened: ${opened}`);
    const line2 = await lines(run).filter({ hasText: 'line 2 of the work on I0001' }).getAttribute('data-mj-run-seq');
    if (opened[1] !== `?execution=${first}&after=${line2}`) {
      fail(`the page reconnected with ${opened[1]}, not from the sequence it rendered last (${line2})`);
    }
    const said = await page.evaluate(() => window.mjChannelSaid);
    if (!said.includes('reconnecting') || said[said.length - 1] !== 'live') fail(`the channel said ${said}`);
    const shown = await sequences(run);
    if (new Set(shown).size !== shown.length) fail(`an event is shown twice: ${shown}`);
    const expected = (await history(own.base, first))
      .filter((e) => e.type !== 'execution.step.completed').map((e) => e.sequence);
    if (JSON.stringify([...shown].sort((a, b) => a - b)) !== JSON.stringify(expected)) {
      fail(`the page holds ${shown}, the run ${expected}`);
    }

    // ---- the worker killed mid-run, by the exact pid it wrote
    const firstRun = await until(w, own.base, first, ['running']);
    const pid = Number(readFileSync(join(firstRun.input.worktree, 'worker.pid'), 'utf8').trim());
    process.kill(-pid, 'SIGKILL');
    await page.waitForSelector(`#implement section[data-mj-run="${first}"][data-mj-run-state="failed"]`);
    const failed = await run.locator('[data-mj-run-event="execution.failed"]').innerText();
    if (!failed.includes('interrupted')) fail(`the run ended "${failed}"`);
    const claim = await run.locator('[data-mj-run-event="execution.issue_claim"]').last().innerText();
    if (!claim.includes('released')) fail(`the claim reads "${claim}"`);
    if (!(await lines(run).allInnerTexts()).some((l) => l.includes('waiting to be cancelled'))) {
      fail('the interrupted run lost its lines');
    }
    if (await run.locator('[data-mj-run-act="reconcile"]').count() !== 0) fail('a failed run offers Reconcile');
    const before = await (await fetch(`${own.base}/api/v1/executions/get?id=${first}`)).json();

    // ---- Implement again: the next attempt, under its own key
    await run.locator('[data-mj-run-act="again"]').click();
    await page.waitForSelector('#implement [data-mj-implement-confirm]');
    const title = await page.locator('#implement [data-mj-implement-preview] .mj-ui-detail-title').innerText();
    if (!title.includes('again?')) fail(`the preview reads "${title}"`);
    const admitted = await page.locator('#implement [data-mj-implement-admitted] li').allInnerTexts();
    if (!admitted.some((a) => a.includes('implement-I0001-attempt-2'))) fail(`the preview names ${admitted}`);
    await page.click('#implement [data-mj-implement-confirm]');
    const attempt = page.locator('#implement section[data-mj-run-role="run"]', { hasText: 'implement-I0001-attempt-2' });
    await attempt.waitFor();
    const second = await attempt.getAttribute('data-mj-run');
    if (second === first) fail('implementing again answered the run before it');
    await lines(attempt).filter({ hasText: 'waiting to be cancelled' }).waitFor();
    const after = await (await fetch(`${own.base}/api/v1/executions/get?id=${first}`)).json();
    if (JSON.stringify(after) !== JSON.stringify(before)) fail('the first attempt\'s record changed');
    await page.screenshot({ path: `${w.shots}/60-implemented-again.png`, fullPage: true });

    // a keyed start, sent once before the restart and once after it
    const keyed = { capability: 'executions.demonstrate', input: { steps: 600, delay_ms: 100 },
      idempotency_key: 'walk-60-retry' };
    const sent = await post(own.base, '/api/v1/executions/start', keyed);
    if (sent.status !== 200) fail(`the keyed start was answered ${sent.status}`);

    // ---- the server killed while the attempt runs, and started again
    const secondRun = await until(w, own.base, second, ['running']);
    const left = Number(readFileSync(join(secondRun.input.worktree, 'worker.pid'), 'utf8').trim());
    await page.goto('about:blank');
    own.child.removeAllListeners('exit');
    own.child.kill('SIGKILL');
    await new Promise((r) => own.child.once('exit', r));
    if (!alive(left)) fail('the killed server took its worker with it; nothing was left behind');
    own = await serve(w, root, env);
    if (!(await gone(left))) fail('the next server did not stop the worker it was left');
    const again = await post(own.base, '/api/v1/executions/start', keyed);
    if (again.status !== 200 || again.body.id !== sent.body.id || again.body.deduplicated !== true) {
      fail(`the key sent again after the restart was answered ${again.status} ${JSON.stringify(again.body)}`);
    }
    await page.goto(`${own.base}/ui/prs?issue=I0001`, { waitUntil: 'networkidle' });
    const lost = block(page, second);
    await page.waitForSelector(`#implement section[data-mj-run="${second}"][data-mj-run-state="unknown_outcome"]`);
    await lost.locator('[data-mj-run-event="execution.diagnostic"]', { hasText: 'worker_stopped' }).waitFor();
    if (!(await lines(lost).allInnerTexts()).some((l) => l.includes('waiting to be cancelled'))) {
      fail('the restart lost the attempt\'s lines');
    }
    if (await block(page, first).getAttribute('data-mj-run-state') !== 'failed') fail('the first attempt is not shown as it ended');
    const started = (await history(own.base, second)).filter((e) => e.type === 'execution.started');
    if (started.length !== 1) fail(`the attempt was started ${started.length} times`);
    if (await lost.locator('[data-mj-run-act="again"]').count() !== 1) fail('an unknown outcome offers no Implement again');
    await page.screenshot({ path: `${w.shots}/60-restarted.png`, fullPage: true });

    // ---- Reconcile: what the attempt left behind, read and said
    await lost.locator('[data-mj-run-act="reconcile"]').click();
    await lost.locator('[data-mj-run-said]', { hasText: 'reconciled: failed' }).waitFor();
    const found = await lost.locator('[data-mj-run-said]').innerText();
    if (!found.includes('origin holds no branch')) fail(`Reconcile said "${found}"`);
    await page.waitForSelector(`#implement section[data-mj-run="${second}"][data-mj-run-state="failed"]`);
    if (await lost.locator('[data-mj-run-event="execution.diagnostic"]', { hasText: 'reconciled' }).count() < 1) {
      fail('the findings did not reach the run\'s timeline');
    }
    if (await lost.locator('[data-mj-run-act="reconcile"]').count() !== 0) fail('a reconciled run offers Reconcile');
    const settled = await sequences(lost);
    if (new Set(settled).size !== settled.length) fail(`reconciling showed an event twice: ${settled}`);
    await page.screenshot({ path: `${w.shots}/60-reconciled.png`, fullPage: true });

    // ---- a reload replays past the outcome that was not known, to the one that was found
    await page.reload({ waitUntil: 'networkidle' });
    await page.waitForSelector(`#implement section[data-mj-run="${second}"][data-mj-run-state="failed"]`);
    await lost.locator('[data-mj-run-event="execution.failed"]').waitFor();
    await lost.locator('[data-mj-run-event="execution.diagnostic"]', { hasText: 'reconciled' }).first().waitFor();
    await lost.locator('[data-mj-run-channel]', { hasText: 'offline' }).waitFor();
    await page.goto('about:blank');
  } finally {
    await page.unrouteAll({ behavior: 'ignoreErrors' }).catch(() => {});
    own.child.removeAllListeners('exit');
    own.child.stdin.end();
    own.child.kill('SIGTERM');
    rmSync(join(root, '..'), { recursive: true, force: true, maxRetries: 20, retryDelay: 100 });
  }
}
