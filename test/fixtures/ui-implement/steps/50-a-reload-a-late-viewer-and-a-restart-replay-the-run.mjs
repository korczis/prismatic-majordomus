// Step 50 (I4883, on I4480's journal): a reload, a late viewer and a server restart each replay a
// run from its first kept event, then follow it live, and what the bound dropped is named.
//
// On the walk's server: I0003's page, loaded again after step 40, shows the run step 40 started
// and delivered without any click — a run started before the page loaded is followed as one this
// tab started — and its channel replays its lines and its end; a second tab, a late viewer,
// reads the same. Nothing asks the execution over HTTP.
//
// On a server of its own, over a copy of the fixture with the event bounds set small
// (MAJORDOMUS_EXECUTION_MAX_EVENTS, MAJORDOMUS_EXECUTION_JOURNAL_EVENTS): I0003 runs to its end,
// more events than either bound holds, and its page replays the newest the journal kept and names
// the range it dropped, by sequence. Then I0001 runs, the server is killed (SIGKILL) while it
// waits, the worker's process group is stopped by the exact id it wrote, and the server is
// started again: I0001's page shows its kept lines, then `unknown_outcome`, and nothing ran it
// again.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { copyFileSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const says = 'a run started before the page loaded was replayed on a reload and to a late '
  + 'viewer, a long run named the range its journal dropped, and a run killed with its server '
  + 'was replayed after the restart as unknown_outcome and not run again';

const block = (page, label) => page.locator(
  `#implement [data-mj-implement-runs] section[data-mj-run-role="run"][aria-label$=" of ${label}"]`);

// a server of this step's own over `root`, and its address once it listens (step 60 serves its
// own the same way)
// A step's server listens on loopback whatever the clone's mesh declaration says: a clone that
// trusts its own node key is enrolled, and an enrolled server binds every interface (ADR 0234)
// unless MAJORDOMUS_HTTP_HOST opts out. A server that never says where it listens fails the
// step by name within a minute rather than holding the walk until the job's bound kills it.
export function serve(w, root, env) {
  const child = spawn(w.mj, ['serve', '--repo', root, '--port', '0'], {
    cwd: root,
    env: { ...process.env, MAJORDOMUS_HTTP_HOST: '127.0.0.1', ...env },
    stdio: ['pipe', 'ignore', 'pipe'],
  });
  return new Promise((resolve, reject) => {
    let said = '';
    const late = setTimeout(() => {
      child.kill('SIGTERM');
      reject(new Error(`the step's server said no loopback address in 60 s: ${said.slice(-2000)}`));
    }, 60000);
    child.stderr.on('data', (chunk) => {
      said += chunk;
      const at = said.match(/listening on (http:\/\/127\.0\.0\.1:\d+)/);
      if (at) {
        clearTimeout(late);
        resolve({ child, base: at[1] });
      }
    });
    child.on('exit', (code) => {
      clearTimeout(late);
      reject(new Error(`the step's server exited ${code}: ${said}`));
    });
  });
}

// The server can still write runtime state after SIGTERM. Wait before removing its checkout.
export async function stopServer(w, { child }) {
  if (child.exitCode !== null || child.signalCode !== null) return;
  const exited = once(child, 'exit', { signal: AbortSignal.timeout(w.WAIT) });
  child.stdin.end();
  child.kill('SIGTERM');
  await exited;
}

// what a person's confirmed Implement sends, from the server's own origin
async function implement(base, issue) {
  const post = (body) => fetch(`${base}/api/v1/devtask/start`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Origin: base },
    body: JSON.stringify(body),
  }).then((r) => r.json());
  const preview = await post({ kind: 'issue', id: issue });
  const started = await post({ kind: 'issue', id: issue, confirmation: preview.confirmation.token });
  return started.started[0].execution.id;
}

export async function until(w, base, id, states) {
  for (let i = 0; i < 600; i++) {
    const now = await (await fetch(`${base}/api/v1/executions/get?id=${id}`)).json();
    if (states.includes(now.state)) return now;
    await new Promise((r) => setTimeout(r, 100));
  }
  return w.fail(`${id} never reached ${states}`);
}

export async function walk(w) {
  const { page, base, fail } = w;
  const asked = [];
  page.on('request', (r) => asked.push(`${r.method()} ${new URL(r.url()).pathname}`));

  // a reload: the run step 40 started is shown, followed and replayed with no click
  await page.goto(`${base}/ui/prs?issue=I0003`, { waitUntil: 'networkidle' });
  const run = block(page, 'I0003');
  // shown at once in the state the server rendered, then replayed from its first event to its end
  await run.locator('[data-mj-run-event="execution.completed"]').waitFor();
  const replayed = await run.locator('[data-mj-run-output]').innerText();
  if (!replayed.includes('line 1 of the work on I0003') || !replayed.includes('the answer is written')) {
    fail(`the reload replayed ${replayed}`);
  }
  // a late viewer reads the same, line for line
  const late = await w.open();
  await late.goto(`${base}/ui/prs?issue=I0003`, { waitUntil: 'networkidle' });
  await block(late, 'I0003').locator('[data-mj-run-event="execution.completed"]').waitFor();
  const seen = await block(late, 'I0003').locator('[data-mj-run-output]').innerText();
  if (seen !== replayed) fail('the late viewer read another run than the reload');
  await late.close();
  const polled = asked.filter((r) => r.startsWith('GET /api/v1/executions'));
  if (polled.length) fail(`the page asked the execution over HTTP: ${polled.join(', ')}`);

  // a server of the step's own, over a clone with a forge of its own, with small bounds
  const root = join(mkdtempSync(join(tmpdir(), 'ui-implement-50-')), 'repo');
  w.sh('git', ['clone', '-q', '.', root]);
  const forge = join(root, '.forge', 'origin.git');
  w.sh('git', ['init', '-q', '--bare', forge]);
  w.sh('git', ['-C', root, 'remote', 'set-url', 'origin', forge]);
  w.sh('git', ['-C', root, 'push', '-q', 'origin', 'HEAD:refs/heads/master']);
  const adapter = join(root, '.forge', 'worker.sh');
  copyFileSync(fileURLToPath(new URL('../worker.sh', import.meta.url)), adapter);
  const env = {
    MAJORDOMUS_WORKER_ADAPTER: adapter,
    MAJORDOMUS_EXECUTION_MAX_EVENTS: '3',
    MAJORDOMUS_EXECUTION_JOURNAL_EVENTS: '8',
  };
  let own = await serve(w, root, env);
  try {
    // a long run: its page replays what the journal kept, and names what it dropped
    const long = await implement(own.base, 'I0003');
    const ended = await until(w, own.base, long, ['succeeded', 'failed', 'cancelled']);
    if (ended.state !== 'succeeded') fail(`the long run ended ${ended.state}: ${JSON.stringify(ended.error)}`);
    await page.goto(`${own.base}/ui/prs?issue=I0003`, { waitUntil: 'networkidle' });
    const kept = block(page, 'I0003');
    await kept.locator('[data-mj-run-event="execution.completed"]').waitFor();
    await kept.locator('[data-mj-run-said]', { hasText: 'dropped by the bound' }).waitFor();
    const range = await kept.getAttribute('data-mj-run-dropped');
    const [from, to] = range.split('-').map(Number);
    const history = await (await fetch(`${own.base}/api/v1/executions/events?id=${long}`)).json();
    if (from !== 1 || to < 2 || to + 1 !== history.events[0].sequence) {
      fail(`the page names ${range}, the journal holds from ${history.events[0].sequence}`);
    }
    if (!history.dropped || history.dropped.to !== to) fail(`the history names ${JSON.stringify(history.dropped)}`);
    // what was kept reaches the run's end: its last event is the history's last
    const shown = await kept.locator('[data-mj-run-event]').evaluateAll(
      (items) => items.map((i) => i.dataset.mjRunEvent));
    // a line goes to the output and a step's end to its own entry, not to a timeline item
    const items = history.events.map((e) => e.type)
      .filter((t) => t !== 'execution.log' && t !== 'execution.step.completed');
    const last = items[items.length - 1];
    if (shown[shown.length - 1] !== last) fail(`the page ends ${shown.at(-1)}, the history ${last}`);

    // a run killed with its server, replayed after the restart as unknown_outcome
    const waiting = await implement(own.base, 'I0001');
    const running = await until(w, own.base, waiting, ['running']);
    const pidFile = join(running.input.worktree, 'worker.pid');
    for (let i = 0; i < 100; i++) {
      const lines = await (await fetch(`${own.base}/api/v1/executions/events?id=${waiting}`)).json();
      if (JSON.stringify(lines).includes('waiting to be cancelled')) break;
      await new Promise((r) => setTimeout(r, 100));
    }
    own.child.removeAllListeners('exit');
    own.child.kill('SIGKILL');
    await new Promise((r) => own.child.once('exit', r));
    // the worker outlives a killed server: stopped by the exact id it wrote, never a pattern
    const pid = Number(readFileSync(pidFile, 'utf8').trim());
    try { process.kill(-pid, 'SIGKILL'); } catch { /* its group is already gone */ }
    own = await serve(w, root, env);
    await page.goto(`${own.base}/ui/prs?issue=I0001`, { waitUntil: 'networkidle' });
    const recovered = block(page, 'I0001');
    await recovered.locator('[data-mj-run-event="execution.unknown_outcome"]').waitFor();
    // the badge says it as the panel says an outcome that is not known
    if (await recovered.getAttribute('data-mj-run-state') !== 'unknown') {
      fail(`the recovered run reads ${await recovered.getAttribute('data-mj-run-state')}`);
    }
    const lines = await recovered.locator('[data-mj-run-output]').innerText();
    if (!lines.includes('waiting to be cancelled')) fail(`the restart replayed ${lines}`);
    const events = await recovered.locator('[data-mj-run-event]').evaluateAll(
      (items) => items.map((i) => i.dataset.mjRunEvent));
    if (events[events.length - 1] !== 'execution.unknown_outcome') fail(`the timeline ends ${events.at(-1)}`);
    await new Promise((r) => setTimeout(r, 500));
    const after = await (await fetch(`${own.base}/api/v1/executions/events?id=${waiting}`)).json();
    if (after.events.filter((e) => e.type === 'execution.started').length > 1) fail('the restart ran it again');
    await page.screenshot({ path: `${w.shots}/50-restarted.png`, fullPage: true });
    // the page leaves before its server stops, as step 60 does: a page left open on a stopped
    // server reconnects to nothing, and that refusal would be read as the next step's error
    await page.goto('about:blank');
  } finally {
    await stopServer(w, own);
    rmSync(join(root, '..'), { recursive: true, force: true, maxRetries: 20, retryDelay: 100 });
  }
}
