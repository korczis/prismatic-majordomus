// Step 70 (I4884, ADR 0244): a second computer follows a run live through its own trusted node.
//
// Two servers of the step's own, each over a clone of the fixture with a node key of its own (its
// own XDG_STATE_HOME, which is what a separate machine is to the mesh), both keys in the clones'
// committed trust.allow, the viewer seeded to the origin. The origin runs I0003; the viewer's node
// is asked to follow it (`executions.follow`, as the run's links name the origin) and relays it
// over the mesh's signed relay. Then two tabs, one on each node's own /ui, show I0003's Implement
// panel: the origin's page follows the run it runs, the viewer's page follows the relayed run on
// its own loopback /events, and both show the same events in the same order and the same output.
// The viewer's run names the node that runs it, offers no Cancel and no Deliver, and a cancel
// sent to the viewer's node is refused by name while the run is not touched.
import { randomBytes, createPrivateKey, createPublicKey } from 'node:crypto';
import { spawn } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const says = 'a second node followed the run through its own trusted node: its page showed '
  + 'the same events in the same order as the origin\'s, named the node running it, offered no '
  + 'Cancel or Deliver, and its node refused a cancel by name';

// a node key, written where the server reads it, and its public half (hex)
function nodeKey(state) {
  const seed = randomBytes(32);
  const pkcs8 = Buffer.concat([Buffer.from('302e020100300506032b657004220420', 'hex'), seed]);
  const spki = createPublicKey(createPrivateKey({ key: pkcs8, format: 'der', type: 'pkcs8' }))
    .export({ format: 'der', type: 'spki' });
  mkdirSync(join(state, 'majordomus'), { recursive: true });
  writeFileSync(join(state, 'majordomus', 'node.json'), JSON.stringify({
    schema: 'majordomus-mesh-identity/v1',
    secret_key: seed.toString('hex'),
    created_at: new Date().toISOString(),
  }), { mode: 0o600 });
  return spki.subarray(spki.length - 32).toString('hex');
}

// a clone of the fixture whose trunk declares the mesh: both keys trusted, nothing discovered
// by broadcast or on the tailnet, seeded to `seed` when it is given
function clone(w, root, keys, seed) {
  w.sh('git', ['clone', '-q', '.', root]);
  const forge = join(root, '.forge', 'origin.git');
  w.sh('git', ['init', '-q', '--bare', forge]);
  w.sh('git', ['-C', root, 'remote', 'set-url', 'origin', forge]);
  const declared = [
    'schema: mesh/v1', 'kind: mesh-declaration', 'id: majordomus', 'enabled: true',
    'multicast:', '  enabled: false', 'tailscale:', '  enabled: false',
    'trust:', '  policy: deny_unknown', '  allow:', ...keys.map((k) => `    - ${k}`),
    'cooperation:', '  heartbeat_seconds: 1', '  expiry_seconds: 4',
    ...(seed ? ['  seeds:', `    - ${seed}`] : []),
  ];
  mkdirSync(join(root, '.ai', 'repo', 'mesh'), { recursive: true });
  writeFileSync(join(root, '.ai', 'repo', 'mesh', 'majordomus.yaml'), declared.join('\n') + '\n');
  w.sh('git', ['-C', root, 'add', '.ai/repo/mesh/majordomus.yaml']);
  w.sh('git', ['-C', root, '-c', 'user.email=t@example.com', '-c', 'user.name=t', 'commit', '-qm', 'the mesh']);
  w.sh('git', ['-C', root, 'push', '-q', 'origin', 'HEAD:refs/heads/master']);
  const adapter = join(root, '.forge', 'worker.sh');
  copyFileSync(fileURLToPath(new URL('../worker.sh', import.meta.url)), adapter);
  return adapter;
}

function serve(w, root, env) {
  const child = spawn(w.mj, ['serve', '--repo', root, '--port', '0'], {
    cwd: root,
    env: { ...process.env, ...env },
    stdio: ['pipe', 'ignore', 'pipe'],
  });
  return new Promise((resolve, reject) => {
    let said = '';
    child.stderr.on('data', (chunk) => {
      said += chunk;
      const at = said.match(/listening on (http:\/\/127\.0\.0\.1:\d+)/);
      if (at) resolve({ child, base: at[1] });
    });
    child.on('exit', (code) => reject(new Error(`the step's server exited ${code}: ${said}`)));
  });
}

const json = async (r) => r.json();
const post = (base, path, body) => fetch(`${base}${path}`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json', Origin: base },
  body: JSON.stringify(body),
});

async function until(w, what, check) {
  for (let i = 0; i < 600; i++) {
    if (await check()) return;
    await new Promise((r) => setTimeout(r, 100));
  }
  w.fail(`${what} never happened`);
}

const block = (page, role) => page.locator(
  `#implement [data-mj-implement-runs] section[data-mj-run-role="${role}"][aria-label$=" of I0003"]`);

// what a page shows of a run: its timeline, in order, and its output
async function shown(run) {
  await run.locator('[data-mj-run-event="execution.completed"]').waitFor();
  return {
    events: await run.locator('[data-mj-run-event]').evaluateAll((items) => items.map((i) => i.dataset.mjRunEvent)),
    output: await run.locator('[data-mj-run-output]').innerText(),
  };
}

export async function walk(w) {
  const home = mkdtempSync(join(tmpdir(), 'ui-implement-70-'));
  const [originState, viewerState] = [join(home, 'origin-state'), join(home, 'viewer-state')];
  const keys = [nodeKey(originState), nodeKey(viewerState)];
  const servers = [];
  try {
    const originRoot = join(home, 'origin');
    const originAdapter = clone(w, originRoot, keys, null);
    const origin = await serve(w, originRoot, {
      XDG_STATE_HOME: originState, MAJORDOMUS_WORKER_ADAPTER: originAdapter,
    });
    servers.push(origin);
    const viewerRoot = join(home, 'viewer');
    clone(w, viewerRoot, keys, origin.base);
    const viewer = await serve(w, viewerRoot, { XDG_STATE_HOME: viewerState });
    servers.push(viewer);
    const runtime = (await json(await fetch(`${origin.base}/api/v1/mesh/cooperation`))).runtime;
    if (!runtime) w.fail('the origin\'s mesh did not start');
    await until(w, 'the viewer linking to the origin', async () => {
      const seen = await json(await fetch(`${viewer.base}/api/v1/mesh/cooperation`));
      return (seen.peers || []).some((p) => p.runtime === runtime && p.state === 'connected');
    });

    // the origin runs I0003, confirmed as a person confirms it there
    const preview = await json(await post(origin.base, '/api/v1/devtask/start', { kind: 'issue', id: 'I0003' }));
    const started = await json(await post(origin.base, '/api/v1/devtask/start', {
      kind: 'issue', id: 'I0003', confirmation: preview.confirmation.token,
    }));
    const id = started.started[0].execution.id;

    // the viewer's node follows it on the node the run's links name
    const followed = await json(await post(viewer.base, '/api/v1/executions/follow', { execution: id, node: runtime }));
    if (followed.links.origin.runtime !== runtime) w.fail(`the follow named ${JSON.stringify(followed.links)}`);
    await until(w, 'the viewer holding the run', async () =>
      (await fetch(`${viewer.base}/api/v1/executions/get?id=${id}`)).ok);

    // two computers, two pages, each on its own node
    const there = await w.open();
    await there.goto(`${origin.base}/ui/prs?issue=I0003`, { waitUntil: 'networkidle' });
    const here = await w.open();
    await here.goto(`${viewer.base}/ui/prs?issue=I0003`, { waitUntil: 'networkidle' });
    const relayed = block(here, 'relay');
    await relayed.waitFor();
    const [atOrigin, atViewer] = await Promise.all([shown(block(there, 'run')), shown(relayed)]);
    if (JSON.stringify(atViewer.events) !== JSON.stringify(atOrigin.events)) {
      w.fail(`the viewer shows ${atViewer.events.join(' ')}; the origin ${atOrigin.events.join(' ')}`);
    }
    if (atViewer.output !== atOrigin.output || !atViewer.output.includes('the answer is written')) {
      w.fail(`the viewer's output differs: ${atViewer.output}`);
    }
    // it names the node that runs it, and offers nothing that would write through the relay
    if (await relayed.getAttribute('data-mj-run-relayed') !== runtime) w.fail('the relayed run names no node');
    const said = await relayed.locator('[data-mj-run-said]').innerText();
    if (!said.includes('relayed read-only')) w.fail(`the relayed run says ${said}`);
    for (const act of ['cancel', 'deliver', 'retry']) {
      if (await relayed.locator(`[data-mj-run-act="${act}"]`).count()) w.fail(`the relayed run offers ${act}`);
    }
    await block(there, 'run').locator('[data-mj-run-act="deliver"]').waitFor();
    // a cancel asked of the viewer's node is refused by name; the run at the origin is untouched
    const refused = await post(viewer.base, '/api/v1/executions/cancel', { id });
    const why = (await json(refused)).error || {};
    if (refused.status !== 403 || !String(why.message).includes(runtime)) {
      w.fail(`the viewer's node answered a cancel ${refused.status}: ${JSON.stringify(why)}`);
    }
    const atEnd = await json(await fetch(`${origin.base}/api/v1/executions/get?id=${id}`));
    if (atEnd.state !== 'succeeded') w.fail(`the run at its origin is ${atEnd.state}`);
    await here.screenshot({ path: `${w.shots}/70-the-second-node.png`, fullPage: true });
    // the tabs close before their servers stop, so no channel of theirs reconnects to nothing
    await here.close();
    await there.close();
  } finally {
    for (const s of servers) {
      s.child.removeAllListeners('exit');
      s.child.stdin.end();
      s.child.kill('SIGTERM');
    }
    rmSync(home, { recursive: true, force: true });
  }
}
