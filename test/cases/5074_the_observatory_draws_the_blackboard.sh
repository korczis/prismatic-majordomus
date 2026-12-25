# majordomus-covers: none
# majordomus-skip-runs-in: ui
# claims: observatory-draws-the-blackboard
# The Observatory's cooperation scene draws the blackboard (I2985): the wall display shows the
# workers /ui/peers shows, and follows the same frames, in a real browser over the real server,
# the real socket and the real scripts, at desktop and at phone width.
#
#   nobody     before any worker attaches, the scene is unavailable and says the blackboard
#              holds no worker: absent is never drawn as an empty dance
#   live       the stage says its live channel is open (data-channel) once it is
#   worker     a worker that attaches over MCP and announces after the page loaded is drawn,
#              with its claim, without a reload: a board peer with no mesh session, which the
#              scene's own join of the mesh journal never drew. The server is told to wait for
#              no changed reading, so every reading after a change frame comes back catching
#              up and the worker is drawn only because the script reads its page again
#   conflict   a second worker whose claim meets the first's is drawn with their conflict
#   private    the scene's projection carries neither the intent nor the claimed path
#   said       the fact line counts the workers and the claims that meet, and the status says
#              the scene is pushed by the server
#   phone      the same at 390 px, with no horizontal scroll
#   marks      every mark the painter knows (exclusive, conflicted and surplus ribbons, a
#              confirmed conflict, a review's thread, what waits for anyone, departed and
#              unread, a replay, a crowd too large to name) is drawn and said, never
#              quarantined; a model that is not the blackboard's is quarantined
#   fed        a channel that resyncs and drops is followed by a reading and said to be
#              reconnecting; a page whose socket client cannot load says it reads every minute
#   readings   one asked while another is in flight is made after it, a refused one is outlived,
#              and a display taken down closes its channel
#   errors     no console error, no uncaught exception, no quarantined scene
#
# The screenshots of the drawn scene are left in $CASE_5074_SHOTS when it names a directory.
# Needs a browser scripts/lib/browser.mjs can launch. Without one it skips locally and fails
# under CI=true, as case 3388 does.
. "$ROOT/test/lib.sh"
mj_runs node || skip "$(mj_runs_why node)"
command -v curl >/dev/null 2>&1 || skip "curl not installed"
command -v jq >/dev/null 2>&1 || skip "jq not installed"
[ -d "$ROOT/node_modules/playwright" ] || skip "playwright is not installed (npm ci)"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share"

T="$(mktemp -d "${TMPDIR:-/tmp}/mj-5074.XXXXXX")"
PIDS=""
# the server is waited for before its directory is removed: it may still be writing its state
trap 'for p in $PIDS; do kill "$p" 2>/dev/null || true; done; wait 2>/dev/null; rm -rf "$T"' EXIT
R="$T/repo"
mkdir -p "$R"
(
  cd "$R" || exit
  git init -q .
  git config user.email t@example.com
  git config user.name t
  "$MJ" init >/dev/null
  "$MJ" update >/dev/null
  git add -A && git commit -qm base
)
mkdir -p "$T/state" "$T/shots"
# A page reading waits for no blackboard that changed: each one after a change frame comes back
# catching up, so the scene is drawn only if the script reads its page again until it is current.
( cd "$R" && MAJORDOMUS_READING_PATIENCE_MS=0 XDG_STATE_HOME="$T/state" \
    exec "$RB" serve --port 0 --idle 0 --discovery filesystem </dev/null >"$T/serve.log" 2>&1 ) &
PIDS="$PIDS $!"
ready() { [ -n "$(jq -r '.url // empty' "$R/.ai/local/state/mcp/server.json" 2>/dev/null)" ]; }
i=0; until ready; do i=$((i + 1)); [ "$i" -lt 200 ] || { cat "$T/serve.log"; exit 1; }; sleep 0.2; done
url="$(jq -r '.url' "$R/.ai/local/state/mcp/server.json")"

cat > "$T/probe.mjs" <<JS
const { launch } = await import('$ROOT/scripts/lib/browser.mjs');
const [url, shots, p5] = process.argv.slice(2);
// A checkout without the vendored p5 (scripts/cockpit-assets builds it; it is not committed)
// is asked for it by the Observatory's other scenes and answers 404, as the screen declares:
// that one refusal is the checkout's, not this scene's. Every other refusal is an error.
const unbuilt = (where) => p5 !== 'built' && /\/vendor\/p5\.min\.js/.test(where || '');
async function mcp(session, body) {
  const headers = { 'content-type': 'application/json', accept: 'application/json, text/event-stream' };
  if (session) headers['mcp-session-id'] = session;
  const reply = await fetch(url + '/mcp', { method: 'POST', headers, body: JSON.stringify(body) });
  if (!reply.ok) throw new Error('mcp ' + body.method + ' answered ' + reply.status);
  return { session: reply.headers.get('mcp-session-id'), text: await reply.text() };
}
// a worker: an MCP client that attaches to the board and announces; its board position is
// what the scene names it by
async function worker(name, intent, scope) {
  const attached = await mcp(null, { jsonrpc: '2.0', id: 1, method: 'initialize',
    params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name, version: '1' } } });
  const said = await mcp(attached.session, { jsonrpc: '2.0', id: 2, method: 'tools/call',
    params: { name: 'majordomus_announce', arguments: { intent, scope: [scope] } } });
  const id = (said.text.match(/\\\\?"id\\\\?":\\\\?"(p[0-9]+)/) || [])[1];
  if (!id) throw new Error('the announcement named no board position: ' + said.text.slice(0, 300));
  return id;
}
const browser = await launch();
if (!browser) { console.log('NOBROWSER'); process.exit(0); }
let failed = false;
const say = (ok, line) => { console.log((ok ? 'ok ' : 'FAIL ') + line); if (!ok) failed = true; };
// what the display holds and says: its own projection, never a second model
const inspect = () => {
  window.__stage = () => document.querySelector('[data-observatory]');
  window.__coop = () => {
    const display = window.__stage() && window.__stage().observatory;
    return display && display.data().scenes.find((s) => s.id === 'coop');
  };
  window.__said = () => ({
    fact: document.querySelector('.mj-obs-fact')?.textContent || '',
    status: document.querySelector('.mj-obs-status')?.textContent || '',
  });
};
async function open(viewport, prepare) {
  const context = await browser.newContext({ viewport, reducedMotion: 'reduce' });
  await context.addInitScript(inspect);
  const page = await context.newPage();
  const errors = [];
  page.on('console', (m) => { if (m.type() === 'error' && !unbuilt(m.location().url)) errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push('uncaught: ' + e.message));
  page.on('response', (r) => { if (r.status() >= 400 && !unbuilt(r.url())) errors.push(r.status() + ' ' + r.url()); });
  const seen = { loads: 0, readings: 0 };
  page.on('load', () => { seen.loads += 1; });
  page.on('request', (r) => { if (r.url().includes('fragment')) seen.readings += 1; });
  if (prepare) await prepare(page);
  await page.goto(url + '/ui/observatory?scene=coop', { waitUntil: 'load' });
  return { context, page, errors, seen };
}
const until = (page, fn, arg, timeout) => page.waitForFunction(fn, arg, { timeout }).then(() => true, () => false);

for (const [name, viewport] of [['desktop', { width: 1280, height: 900 }], ['phone', { width: 390, height: 844 }]]) {
  const { context, page, errors, seen } = await open(viewport);
  say(await until(page, () => window.__stage()?.dataset.channel === 'live', null, 30000), name + ' live');
  if (name === 'desktop') {
    const first = await page.evaluate(() => window.__coop());
    say(first && !first.available && /holds no worker/.test(first.reason || ''),
      name + ' nobody (' + JSON.stringify(first && { available: first.available, reason: first.reason }) + ')');
  }
  const intent = 'case 5074 private intent ' + name + ' ' + Date.now();
  const path = 'docs/case-5074-private-' + name;
  const one = await worker('case-5074-' + name + '-a', intent, path);
  const drawn = await until(page, (id) => {
    const scene = window.__coop();
    const w = scene && scene.available && scene.model.workers.find((x) => x.label === id);
    return Boolean(w && w.origin === 'board' && w.presence === 'attached' && w.claims.length === 1
      && w.claims[0].mode === 'advisory');
  }, one, 20000);
  say(drawn && seen.loads === 1, name + ' worker drawn (' + one + ', ' + seen.loads + ' load(s), ' + seen.readings + ' reading(s))');
  const two = await worker('case-5074-' + name + '-b', 'case 5074 second ' + name, path + '/meets');
  const met = await until(page, ([a, b]) => {
    const scene = window.__coop();
    const ends = (k) => k.slice(k.lastIndexOf('/') + 1);
    return Boolean(scene && scene.available && scene.model.conflicts.some((c) =>
      [ends(c.first), ends(c.second)].sort().join() === [a, b].sort().join()));
  }, [one, two], 20000);
  say(met && seen.loads === 1, name + ' conflict drawn (' + one + ' and ' + two + ', ' + seen.loads + ' load(s))');
  const carried = await page.evaluate(() => JSON.stringify(window.__stage().observatory.data()));
  say(!carried.includes(intent) && !carried.includes('case-5074-private'), name + ' nothing private carried');
  // the words are written on the display's next frame, at most a second away under reduced motion
  const words = await until(page, () => {
    const { fact, status } = window.__said();
    return /[0-9]+ worker\\(s\\)/.test(fact) && /[1-9][0-9]* claim pair\\(s\\) meet/.test(fact)
      && status.includes('pushed by the server') && window.__stage().dataset.scene === 'coop';
  }, null, 10000);
  if (!words) console.log('  said: ' + JSON.stringify(await page.evaluate(() => window.__said())));
  say(words, name + ' said');
  await page.waitForTimeout(1500);
  await page.locator('[data-observatory]').screenshot({ path: shots + '/coop-' + name + '.png' });
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  say(overflow <= 1, name + ' no horizontal scroll (' + overflow + ' px)');

  if (name === 'desktop') {
    // every mark the painter knows, from models of the shape the server projects: each is drawn
    // and said, and none is quarantined; a model that is not the blackboard's is a failure
    const w = (i, extra) => ({ key: 'board:c/p' + i, label: 'p' + i, origin: 'board', presence: 'attached',
      client: 'case', claims: [], asked: 0, addressed: 0, ...extra });
    const many = (n, origin) => Array.from({ length: n }, (_, i) => w(i, { key: origin + ':s/' + i, origin }));
    const models = {
      marks: { workers: [
          w(0, { claims: Array.from({ length: 10 }, (_, k) => ({ mode: k % 2 ? 'exclusive' : 'advisory', conflicted: k === 3 })),
                 asked: 1, addressed: 2 }),
          w(1, { origin: 'mesh', key: 'mesh:s/1', presence: 'active', claims: [{ mode: 'exclusive', conflicted: false }], addressed: 1 }),
          w(2, { presence: 'departed' }),
        ],
        conflicts: [{ certainty: 'confirmed', first: 'board:c/p0', second: 'mesh:s/1' },
                    { certainty: 'potential', first: 'board:c/p0', second: 'board:c/p2' },
                    { certainty: 'potential', first: 'board:c/p0', second: 'mesh:not-drawn' }],
        threads: [{ from: 'mesh:s/1', to: 'board:c/p0' }, { from: 'board:c/p0', to: 'mesh:not-drawn' }],
        known: 30, present: 2, conflicts_total: 3, reviews: 3, unaddressed: 1, handovers: 2,
        complete: false, unread: ['mesh (absent)'] },
      unnamed: { workers: many(30, 'mesh'), conflicts: [], threads: [], reviews: 0, unaddressed: 0, handovers: 0, replayed: true },
      crowd: { workers: many(60, 'board'), conflicts: [], threads: [], reviews: 0, unaddressed: 0, handovers: 0, present: 60 },
    };
    const expected = {
      marks: '3 worker(s) (3 of 30 drawn), 2 here · 3 claim pair(s) meet · 3 review(s) open · 2 handover(s) waiting · not read whole: mesh (absent)',
      unnamed: '30 worker(s), 30 here when recorded · 0 claim pair(s) meet · 0 review(s) open · 0 handover(s) waiting',
      crowd: '60 worker(s), 60 here · 0 claim pair(s) meet · 0 review(s) open · 0 handover(s) waiting',
    };
    for (const [id, model] of Object.entries(models)) {
      // a reading of the page may replace the model at any moment (a worker leaving its board is
      // a change too): it is given again until the display has drawn and said it
      const ok = await until(page, ([m, fact]) => {
        const scene = window.__coop();
        if (!scene.model || scene.model.case !== m.case) { scene.model = m; scene.available = true; }
        return window.__said().fact === fact;
      }, [{ ...model, case: id }, expected[id]], 15000);
      if (!ok) console.log('  said: ' + JSON.stringify(await page.evaluate(() => window.__said())));
      if (id === 'marks') await page.locator('[data-observatory]').screenshot({ path: shots + '/coop-every-mark.png' });
      say(ok, name + ' marks ' + id);
    }
    const quarantined = await page.evaluate(() => window.__stage().observatory.quarantined());
    say(errors.length === 0 && Object.keys(quarantined).length === 0,
      name + ' no error' + (errors.length ? ': ' + errors.slice(0, 3).join(' | ') : '') + ' ' + JSON.stringify(quarantined));
    say(await until(page, () => {
      const scene = window.__coop();
      if (!scene.model || !scene.model.sessions) scene.model = { sessions: 5 };
      return /lists no workers/.test(window.__stage().observatory.quarantined().coop || '');
    }, null, 10000),
      name + ' a model that is not the blackboard is quarantined');
  } else {
    const quarantined = await page.evaluate(() => window.__stage().observatory.quarantined());
    say(errors.length === 0 && Object.keys(quarantined).length === 0,
      name + ' no error' + (errors.length ? ': ' + errors.slice(0, 3).join(' | ') : '') + ' ' + JSON.stringify(quarantined));
  }
  await context.close();
}

// how the scene is fed, said truly when its channel is not live: a server that resyncs and then
// drops the channel is followed by a reading and said to be reconnecting, and a page whose
// socket client cannot be loaded is read every minute and says so
{
  const { context, page, seen } = await open({ width: 1280, height: 900 }, (p) =>
    p.routeWebSocket(/follow=blackboard/, (ws) => {
      ws.send(JSON.stringify({ type: 'stream.resync', data: { reason: 'case 5074' } }));
      setTimeout(() => ws.close(), 800);
    }));
  const asked = await until(page, () => window.__stage()?.dataset.channel === 'live', null, 30000);
  const read = await until(page, () => window.__stage()?.dataset.channel === 'reconnecting'
    && window.__said().status.includes('its live channel is reconnecting'), null, 15000);
  say(asked && read && seen.readings >= 1, 'resync and reconnecting (' + seen.readings + ' reading(s))');
  await context.close();
}
{
  const { context, page } = await open({ width: 1280, height: 900 }, (p) =>
    p.route(/socket\.js/, (r) => r.fulfill({ status: 404, body: 'gone' })));
  say(await until(page, () => window.__stage()?.dataset.channel === 'offline'
    && window.__said().status.includes('its live channel is closed, read every minute'), null, 30000),
  'no socket client is read every minute');
  await context.close();
}
// one reading at a time: one asked while another is in flight is made once more after it, a
// refused reading is outlived by the next, and a display taken down closes its live channel
{
  let refuse = null;
  let arrived = null;
  let channel = null;
  const { context, page, seen } = await open({ width: 1280, height: 900 }, async (p) => {
    await p.routeWebSocket(/follow=blackboard/, (ws) => {
      const server = ws.connectToServer();
      ws.onMessage((m) => server.send(m));
      server.onMessage((m) => ws.send(m));
      channel = ws;
    });
    await p.route(/fragment/, async (r) => {
      if (refuse === null) { await r.continue(); return; }
      const held = refuse;
      refuse = null;
      arrived();
      await held;
      await r.fulfill({ status: 503, body: 'case 5074' });
    });
  });
  const live = await until(page, () => window.__stage()?.dataset.channel === 'live', null, 30000);
  await page.waitForTimeout(1500); // the readings the channel's opening asked for are answered
  let letGo;
  const inFlight = new Promise((done) => { arrived = done; });
  refuse = new Promise((done) => { letGo = done; });
  const before = seen.readings;
  // what the server sends when the blackboard changed, twice while one reading is in flight
  const ask = () => channel.send(JSON.stringify({ type: 'blackboard.snapshot', data: {} }));
  ask();
  const held = await Promise.race([inFlight.then(() => true), page.waitForTimeout(10000).then(() => false)]);
  ask();
  await page.waitForTimeout(500);
  const during = seen.readings - before;
  letGo();
  for (let i = 0; i < 100 && seen.readings < before + 2; i += 1) await page.waitForTimeout(100);
  say(live && held && during === 1 && seen.readings >= before + 2,
    'a reading asked during another is made after it (' + during + ' in flight, ' + (seen.readings - before) + ' in all)');
  const closed = await page.evaluate(async () => {
    const close = WebSocket.prototype.close;
    let n = 0;
    WebSocket.prototype.close = function (...args) { n += 1; return close.apply(this, args); };
    window.__stage().observatory.dispose();
    WebSocket.prototype.close = close;
    return n;
  });
  say(closed >= 1, 'a display taken down closes its live channel (' + closed + ')');
  await context.close();
}
await browser.close();
process.exit(failed ? 1 : 0);
JS
p5=absent; [ -f "$ROOT/share/ui/vendor/p5.min.js" ] && p5=built
node "$T/probe.mjs" "$url" "$T/shots" "$p5" > "$T/probe.out" 2>&1 || { echo "    the browser run failed:"; sed 's/^/    | /' "$T/probe.out"; exit 1; }
if grep -q '^NOBROWSER' "$T/probe.out"; then skip "no browser scripts/lib/browser.mjs can launch"; fi
if [ -n "${CASE_5074_SHOTS:-}" ]; then mkdir -p "$CASE_5074_SHOTS" && cp "$T"/shots/*.png "$CASE_5074_SHOTS"/; fi
for line in 'desktop live' 'desktop nobody' 'desktop worker drawn' 'desktop conflict drawn' \
            'desktop nothing private carried' 'desktop said' 'desktop no horizontal scroll' \
            'desktop marks marks' 'desktop marks unnamed' 'desktop marks crowd' 'desktop no error' \
            'desktop a model that is not the blackboard is quarantined' \
            'phone live' 'phone worker drawn' 'phone conflict drawn' 'phone nothing private carried' \
            'phone said' 'phone no horizontal scroll' 'phone no error' \
            'resync and reconnecting' 'no socket client is read every minute' \
            'a reading asked during another is made after it' \
            'a display taken down closes its live channel'; do
  grep -q "^ok $line" "$T/probe.out" || { echo "    not shown: $line"; sed 's/^/    | /' "$T/probe.out"; exit 1; }
done
echo "    the cooperation scene draws the blackboard's workers and conflicts as they announce, without a reload, at desktop and phone width"
