# majordomus-covers: none
# majordomus-skip-runs-in: ui
# majordomus-timeout: 600
# An operator acts on the blackboard from /ui/peers, through the capability that owns the record,
# in a real browser (I2999, ADR 0176, ADR 0126).
#
# The server runs a mesh of one runtime on every interface. Each viewport is given an open review,
# an untaken handover and a claim of this runtime's current run, and acts on each with a real
# click, at desktop and at phone width:
#
#   offered    each record carries its capability's form, wired by the script
#   declined   a question the operator declines sends nothing                       (desktop)
#   unnamed    answering with no session named sends nothing and says why            (desktop)
#   refused    an answer the capability refuses is shown with its reason, row kept   (desktop)
#   kept       what the operator typed survives the screen being read again          (desktop)
#   answered   the answer is a POST to mesh.review.answer's own route, the journal holds it,
#              the row waits while the blackboard's frames are held, and leaves with the next one
#   taken      the same for mesh.handover.consume
#   released   the same for mesh.release
#   phone      no horizontal scroll at 390 px; no console error at either width
#   remote     the same page read from this machine's address off loopback offers no action and
#              says, in each capability's words, why
#
# The frames are held by a relay in front of the page's socket (Playwright's routeWebSocket), so
# "the page changed nothing before the blackboard showed it" is measured, not raced. Needs a browser
# scripts/lib/browser.mjs can launch and an address off loopback, as case 1086 does.
. "$ROOT/test/lib.sh"
mj_runs node || skip "$(mj_runs_why node)"
command -v curl >/dev/null 2>&1 || skip "curl not installed"
command -v jq >/dev/null 2>&1 || skip "jq not installed"
[ -d "$ROOT/node_modules/playwright" ] || skip "playwright is not installed (npm ci)"
RB="$(rust_bin)" || rust_bin_exit $?
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
unset MAJORDOMUS_HTTP_HOST

# this machine's address off loopback, as case 1086 finds it: nothing is sent to 192.0.2.1
own_address() {
  if command -v ip >/dev/null 2>&1; then
    ip -4 -o route get 192.0.2.1 2>/dev/null | sed -n 's/.* src \([0-9.]*\).*/\1/p'
  else
    ifc="$(route -n get 192.0.2.1 2>/dev/null | awk '/interface:/{print $2}')"
    [ -n "$ifc" ] && ipconfig getifaddr "$ifc" 2>/dev/null
  fi
}
LAN="$(own_address)"
case "$LAN" in
  ''|127.*) echo "    this machine has no address off loopback to read the page from (got '$LAN')"; exit 1 ;;
esac

S="$(mktemp -d "${TMPDIR:-/tmp}/mj-5076.XXXXXX")"
PID=""
trap '[ -n "$PID" ] && kill "$PID" 2>/dev/null; rm -rf "$S"' EXIT
R="$T/repo"
mkdir -p "$R"
(
  cd "$R" || exit
  git init -q .
  git config user.email t@example.com
  git config user.name t
  "$MJ" init >/dev/null
  "$MJ" update >/dev/null
  mkdir -p lib && echo a > lib/a
  mkdir -p .ai/repo/mesh
  {
    printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n'
    printf 'multicast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: tofu\n'
    printf 'cooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 30\n  repository: case-5076\n'
  } > .ai/repo/mesh/majordomus.yaml
  git add -A && git commit -qm base
)
( cd "$R" && XDG_STATE_HOME="$S/state" exec "$RB" serve --host 0.0.0.0 --port 0 --idle 0 --discovery filesystem </dev/null >"$S/serve.log" 2>&1 ) &
PID=$!
PORT=""
for _ in $(seq 1 200); do
  PORT="$(jq -r --argjson pid "$PID" 'select(.pid == $pid) | .url // empty' "$R/.ai/local/state/mcp/server.json" 2>/dev/null | sed -n 's/.*:\([0-9]*\)$/\1/p')"
  [ -n "$PORT" ] && break
  sleep 0.2
done
[ -n "$PORT" ] || { echo "    the server did not publish an address"; cat "$S/serve.log"; exit 1; }
url="http://127.0.0.1:$PORT"
for _ in $(seq 1 150); do
  curl -fsS --max-time 5 "$url/api/v1/mesh/cooperation" 2>/dev/null | jq -e '.active == true' >/dev/null && break
  sleep 0.2
done
curl -fsS --max-time 5 "$url/api/v1/mesh/cooperation" | jq -e '.active == true' >/dev/null \
  || { echo "    the mesh of one runtime did not start:"; tail -5 "$S/serve.log" | sed 's/^/      /'; exit 1; }

post() { # route body -> the answer
  curl -fsS --max-time 30 -X POST -H 'content-type: application/json' --data "$2" "$url/api/v1/$1"
}
records='{}'
head="$(git -C "$R" rev-parse HEAD)"
for v in desktop phone; do
  review="$(post mesh/reviews "{\"session\":\"asker\",\"subject\":\"case 5076 $v review\",\"issue\":\"I2999\"}" | jq -r '.key // empty')"
  claim="$(post mesh/claims "{\"session\":\"holder-$v\",\"scope\":[\"lib/$v\"],\"intent\":\"case 5076 $v claim\"}" | jq -r '.key // empty')"
  mkdir -p "$R/.ai/local/state/handovers"
  printf -- '---\nschema_version: 1\ntask_id: t-5076-%s\nbranch: main\nhead: %s\n---\n\n# Objective\ncarry %s on\n# Current State\nhalf done\n# Next Action\nfinish %s\n' \
    "$v" "$head" "$v" "$v" > "$R/.ai/local/state/handovers/5076-$v.md"
  handover="$(post mesh/handovers "{\"path\":\".ai/local/state/handovers/5076-$v.md\",\"issue\":\"I2999\"}" | jq -r '.key // empty')"
  [ -n "$review" ] && [ -n "$claim" ] && [ -n "$handover" ] \
    || { echo "    the $v records were not written: review '$review', claim '$claim', handover '$handover'"; exit 1; }
  records="$(jq -c --arg v "$v" --arg r "$review" --arg c "$claim" --arg h "$handover" \
    '.[$v] = {review: $r, claim: $c, handover: $h}' <<<"$records")"
done
# one more review, left open, for the page read from another host
post mesh/reviews '{"session":"asker","subject":"case 5076 seen from afar"}' >/dev/null \
  || { echo "    the review for the remote page was not written"; exit 1; }

cat > "$S/probe.mjs" <<JS
const { launch } = await import('$ROOT/scripts/lib/browser.mjs');
const [url, remoteUrl, recordsJson] = process.argv.slice(2);
const records = JSON.parse(recordsJson);
const state = async () => (await (await fetch(url + '/api/v1/mesh/state?view=full')).json()).state;
async function mcp(session, body) {
  const headers = { 'content-type': 'application/json', accept: 'application/json, text/event-stream' };
  if (session) headers['mcp-session-id'] = session;
  const reply = await fetch(url + '/mcp', { method: 'POST', headers, body: JSON.stringify(body) });
  if (!reply.ok) throw new Error('mcp ' + body.method + ' answered ' + reply.status);
  return { session: reply.headers.get('mcp-session-id'), text: await reply.text() };
}
const attached = await mcp(null, { jsonrpc: '2.0', id: 1, method: 'initialize',
  params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'case-5076', version: '1' } } });
const announce = (intent) => mcp(attached.session, { jsonrpc: '2.0', id: 2, method: 'tools/call',
  params: { name: 'majordomus_announce', arguments: { intent, scope: ['docs'] } } });

const browser = await launch();
if (!browser) { console.log('NOBROWSER'); process.exit(0); }
let failed = false;
const say = (ok, line) => { console.log((ok ? 'ok ' : 'FAIL ') + line); if (!ok) failed = true; };
const form = (record) => 'form[data-mj-record="' + record + '"]';
const until = (page, fn, arg, ms = 20000) => page.waitForFunction(fn, arg, { timeout: ms }).then(() => true, () => false);
const saidOn = (page, record) => page.evaluate((sel) => document.querySelector(sel + ' [data-mj-act-said]')?.textContent || '', form(record));

for (const [name, viewport] of [['desktop', { width: 1280, height: 900 }], ['phone', { width: 390, height: 844 }]]) {
  const r = records[name];
  const context = await browser.newContext({ viewport, reducedMotion: 'reduce' });
  const page = await context.newPage();
  // the live channel through a relay that can hold the server's frames
  let hold = false;
  const held = [];
  let toPage = null;
  await page.routeWebSocket(/\/events/, (ws) => {
    const server = ws.connectToServer();
    ws.onMessage((m) => server.send(m));
    server.onMessage((m) => { if (hold) held.push(m); else ws.send(m); });
    toPage = ws;
  });
  const letGo = () => { hold = false; while (held.length) toPage.send(held.shift()); };
  const errors = [];
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push('uncaught: ' + e.message));
  let loads = 0;
  page.on('load', () => { loads += 1; });
  const posts = [];
  let readings = 0;
  let read = 0;
  const reading = (q) => { const u = new URL(q.url()); return u.pathname === '/ui/peers' && u.search.includes('fragment'); };
  page.on('request', (q) => {
    const u = new URL(q.url());
    if (q.method() === 'POST' && u.pathname.startsWith('/api/')) posts.push({ path: u.pathname, body: q.postDataJSON() });
    if (reading(q)) readings += 1;
  });
  page.on('requestfinished', (q) => { if (reading(q)) read += 1; });
  // a refusal the case asks for is a 4xx answer, which the browser logs as a failed load
  const refusals = [];
  page.on('response', (a) => {
    if (a.request().method() === 'POST' && a.status() >= 400) refusals.push(a.status() + ' ' + new URL(a.url()).pathname);
  });
  page.on('requestfailed', (q) => { if (reading(q)) read += 1; });
  // the screen at rest: no reading in flight, and none due because a source is catching up
  const settled = async () => {
    for (let i = 0; i < 100 && read < readings; i++) await page.waitForTimeout(100);
    await until(page, () => !document.querySelector('#main [data-catching-up]'), null);
    await page.waitForTimeout(300);
    return read === readings;
  };
  const asked = [];
  let answer = 'accept';
  page.on('dialog', (d) => { asked.push(d.message()); if (answer === 'accept') d.accept(); else d.dismiss(); });

  await page.goto(url + '/ui/peers', { waitUntil: 'load' });
  say(await until(page, () => /^Live:/.test(document.querySelector('[data-follow-state]')?.textContent?.trim() || ''), null, 30000),
    name + ' live');
  const offered = await until(page, (sels) => sels.every((s) => {
    const f = document.querySelector(s);
    return f && !f.querySelector('button').disabled;
  }), [form(r.review), form(r.handover), form(r.claim)]);
  say(offered, name + ' offered: a wired form beside the review, the handover and the claim');

  if (name === 'desktop') {
    answer = 'dismiss';
    await page.click(form(r.claim) + ' button');
    await page.waitForTimeout(400);
    say(posts.length === 0 && asked.length === 1 && asked[0].includes('(mesh.release)'),
      name + ' declined sends nothing (' + posts.length + ' post(s), asked: ' + asked.join(' | ') + ')');
    answer = 'accept';

    await page.click(form(r.review) + ' button');
    say(posts.length === 0 && /Name the session/.test(await saidOn(page, r.review)),
      name + ' unnamed sends nothing and says why');

    await page.fill('[data-mj-act-as]', 'asker');
    await page.click(form(r.review) + ' button');
    const refused = await until(page, (sel) => /mesh\.review\.answer refused: invalid_input: .*cannot answer it/
      .test(document.querySelector(sel + ' [data-mj-act-said]')?.textContent || ''), form(r.review));
    const open = (await state()).reviews.find((x) => x.key === r.review);
    say(refused && open && open.answers.length === 0 && !(await page.locator(form(r.review) + ' button').isDisabled()),
      name + ' refused: ' + (await saidOn(page, r.review)));

    // the operator goes on typing a note, and a frame reads the screen again under the cursor
    await page.fill(form(r.review) + ' input[name="note"]', 'case 5076 note');
    const intent = 'case 5076 kept ' + Date.now();
    const before = readings;
    await announce(intent);
    const reread = await until(page, (t) => document.body.innerText.includes(t), intent);
    const kept = await page.evaluate((sel) => [document.querySelector('[data-mj-act-as]').value,
      document.querySelector(sel + ' input[name="note"]').value,
      document.activeElement === document.querySelector(sel + ' input[name="note"]')], form(r.review));
    say(reread && readings > before && kept[0] === 'asker' && kept[1] === 'case 5076 note' && kept[2]
      && /refused/.test(await saidOn(page, r.review)),
      name + ' kept across a reading: ' + JSON.stringify(kept));
  }

  await page.fill('[data-mj-act-as]', 'case-operator');
  await page.selectOption(form(r.review) + ' select[name="verdict"]', 'approved');
  const acts = [
    { label: 'answered', record: r.review, route: '/api/v1/mesh/reviews/answer',
      sent: (b) => b.request === r.review && b.session === 'case-operator' && b.verdict === 'approved',
      done: (s) => (s.reviews.find((x) => x.key === r.review)?.answers || [])
        .some((a) => a.verdict === 'approved' && a.session.endsWith('case-operator')) },
    { label: 'taken', record: r.handover, route: '/api/v1/mesh/handovers/consume',
      sent: (b) => b.handover === r.handover && b.session === 'case-operator',
      done: (s) => (s.handovers.find((x) => x.id === r.handover)?.consumed_by || [])
        .some((c) => c.endsWith('case-operator')) },
    { label: 'released', record: r.claim, route: '/api/v1/mesh/claims/release',
      sent: (b) => b.claim === r.claim && !('session' in b),
      done: (s) => s.claims.find((x) => x.key === r.claim)?.state?.state === 'released' },
  ];
  for (const a of acts) {
    await settled();
    hold = true;
    const sent = posts.length;
    const readBefore = readings;
    await page.click(form(a.record) + ' button');
    const accepted = await until(page, (sel) => /accepted it/
      .test(document.querySelector(sel + ' [data-mj-act-said]')?.textContent || ''), form(a.record));
    const post = posts[sent];
    const journal = a.done(await state());
    await page.waitForTimeout(1200);
    const waited = await page.evaluate((sel) => {
      const f = document.querySelector(sel);
      return Boolean(f) && f.querySelector('button').disabled;
    }, form(a.record));
    say(accepted && posts.length === sent + 1 && post.path === a.route && a.sent(post.body) && journal
      && waited && readings === readBefore,
      name + ' ' + a.label + ': ' + JSON.stringify(post) + ', the journal holds it: ' + journal
      + ', the row waits while the frames are held: ' + waited);
    letGo();
    const gone = await until(page, ([sel, rec]) => !document.querySelector(sel)
      && (document.querySelector('[data-mj-acted]')?.textContent || '')
        .includes(rec + ', and the blackboard no longer shows it.'), [form(a.record), a.record]);
    say(gone && readings > readBefore, name + ' ' + a.label + ' leaves with the next frame');
  }
  say(loads === 1, name + ' never reloaded (' + loads + ' load(s))');
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  say(overflow <= 1, name + ' no horizontal scroll (' + overflow + ' px)');
  // each refusal the case provoked is the one failed load the browser logs for it; nothing else
  let expected = refusals.length;
  const unexpected = errors.filter((e) => !(/^Failed to load resource: .* status of 4\d\d/.test(e) && expected-- > 0));
  say(unexpected.length === 0 && refusals.length === (name === 'desktop' ? 1 : 0),
    name + ' no error (refusals asked for: ' + JSON.stringify(refusals) + ')'
    + (unexpected.length ? ': ' + unexpected.slice(0, 3).join(' | ') : ''));
  await context.close();
}

// a page whose client of the API cannot be loaded offers no button it could not honour
{
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  const page = await context.newPage();
  let refusedLib = 0;
  await page.route(/\\/api\\.js/, (r) => { refusedLib += 1; return r.fulfill({ status: 404, body: 'gone' }); });
  await page.goto(url + '/ui/peers', { waitUntil: 'load' });
  for (let i = 0; i < 100 && refusedLib === 0; i += 1) await page.waitForTimeout(100);
  await page.waitForTimeout(500);
  const buttons = await page.evaluate(() => Array.from(document.querySelectorAll('form[data-mj-act] button'), (b) => b.disabled));
  say(refusedLib >= 1 && buttons.length >= 1 && buttons.every(Boolean),
    'without its client every button stays disabled (' + buttons.length + ' button(s))');
  await context.close();
}

const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
const page = await context.newPage();
await page.goto(remoteUrl + '/ui/peers', { waitUntil: 'load' });
const remote = await page.evaluate(() => ({
  shown: document.body.innerText.includes('case 5076 seen from afar'),
  forms: document.querySelectorAll('form[data-mj-act]').length,
  actAs: Boolean(document.querySelector('[data-mj-act-as]')),
  refused: Array.from(document.querySelectorAll('[data-mj-act-refused]'), (e) => e.dataset.mjActRefused + ': ' + e.textContent),
}));
say(remote.shown && remote.forms === 0 && !remote.actAs && remote.refused.length === 3
  && remote.refused.every((t) => t.includes('this request came from another host')),
  'remote offered nothing and said why: ' + JSON.stringify(remote));
await context.close();
await browser.close();
process.exit(failed ? 1 : 0);
JS
node "$S/probe.mjs" "$url" "http://$LAN:$PORT" "$records" > "$S/probe.out" 2>&1 \
  || { echo "    the browser run failed:"; sed 's/^/    | /' "$S/probe.out"; exit 1; }
if grep -q '^NOBROWSER' "$S/probe.out"; then skip "no browser scripts/lib/browser.mjs can launch"; fi
for line in 'desktop live' 'desktop offered' 'desktop declined' 'desktop unnamed' 'desktop refused' 'desktop kept' \
            'desktop answered:' 'desktop answered leaves' 'desktop taken:' 'desktop taken leaves' \
            'desktop released:' 'desktop released leaves' 'desktop never reloaded' 'desktop no horizontal scroll' \
            'desktop no error' 'phone live' 'phone offered' 'phone answered:' 'phone answered leaves' \
            'phone taken:' 'phone taken leaves' 'phone released:' 'phone released leaves' 'phone never reloaded' \
            'phone no horizontal scroll' 'phone no error' 'without its client every button stays disabled' \
            'remote offered nothing'; do
  grep -q "^ok $line" "$S/probe.out" || { echo "    not shown: $line"; sed 's/^/    | /' "$S/probe.out"; exit 1; }
done
echo "    /ui/peers answers a review, takes a handover and releases a claim through each capability's route, shows each only when the blackboard does, and offers nothing to another host"
