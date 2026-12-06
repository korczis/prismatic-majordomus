# majordomus-covers: none
# majordomus-timeout: 600
# /ui/mesh says how a machine is reached, in a real browser (I3187): two checkouts with two node
# identities and two `majordomus serve` processes on loopback, the second seeded with the first.
# The inspector of the first machine, opened on the second's page, shows the link's path — the
# seed as the chosen candidate with the rule that chose it, its source and its last attempt —
# at desktop and at phone width, with no horizontal scroll and no console error.
#
#   path       "How it is reached" names the endpoint as "(chosen: only)", source seed
#   attempt    the last attempt at it says "linked in N ms"
#   reason     the chosen endpoint's title says why
#   phone      the same at 390 px, with no horizontal scroll
#   errors     no console error and no uncaught exception
#
# The multi-process proof of the record itself is apps/majordomus-cli/tests/mesh_connectivity.rs.
# Needs a browser scripts/lib/browser.mjs can launch. Without one it skips locally and fails
# under CI=true, as case 3042 does.
. "$ROOT/test/lib.sh"
mj_runs node || skip "$(mj_runs_why node)"
command -v curl >/dev/null 2>&1 || skip "curl not installed"
command -v jq >/dev/null 2>&1 || skip "jq not installed"
[ -d "$ROOT/node_modules/playwright" ] || skip "playwright is not installed (npm ci)"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share"

PIDS=""
trap 'for p in $PIDS; do kill "$p" 2>/dev/null || true; done' EXIT

mkrepo() {
  mkdir -p "$1"
  (
    cd "$1" || exit
    git init -q .
    git config user.email t@example.com
    git config user.name t
    "$MJ" init >/dev/null
    "$MJ" update >/dev/null
    git add -A && git commit -qm base
  )
}

declare_mesh() { # repo [seed-url]
  mkdir -p "$1/.ai/repo/mesh"
  {
    printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n'
    printf 'multicast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: tofu\n'
    printf 'cooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 4\n  repository: case-3187\n'
    [ -z "${2:-}" ] || printf '  seeds:\n    - %s\n' "$2"
  } > "$1/.ai/repo/mesh/majordomus.yaml"
  # trust on first use is honoured only from the trunk's committed copy (I2135)
  git -C "$1" add .ai/repo/mesh/majordomus.yaml
  git -C "$1" commit -qm "the mesh declaration"
}

serve() { # repo state
  ( cd "$1" && XDG_STATE_HOME="$2" exec "$RB" serve --port 0 --idle 0 --discovery filesystem </dev/null >"$1.serve.log" 2>&1 ) &
  PIDS="$PIDS $!"
}

url_of() { jq -r '.url // empty' "$1/.ai/local/state/mcp/server.json" 2>/dev/null; }

poll() { # N CMD...
  local n="$1" i=0; shift
  while [ "$i" -lt "$n" ]; do
    "$@" >/dev/null 2>&1 && return 0
    i=$((i + 1)); sleep 0.2
  done
  printf '    gave up waiting for: %s\n' "$*"
  return 1
}

A="$T/machine-a"; B="$T/machine-b"
mkrepo "$A"; mkrepo "$B"
mkdir -p "$T/state-a" "$T/state-b"
declare_mesh "$A"
serve "$A" "$T/state-a"
poll 200 bash -c "[ -n \"\$(jq -r '.url // empty' '$A/.ai/local/state/mcp/server.json' 2>/dev/null)\" ]" || { cat "$A.serve.log"; exit 1; }
declare_mesh "$B" "$(url_of "$A")"
serve "$B" "$T/state-b"
poll 200 bash -c "[ -n \"\$(jq -r '.url // empty' '$B/.ai/local/state/mcp/server.json' 2>/dev/null)\" ]" || { cat "$B.serve.log"; exit 1; }
URL_B="$(url_of "$B")"

chosen() { curl -fsS "$URL_B/api/v1/mesh/peers" | jq -e '[.machines[] | select(.local == false) | .runtimes[].link.connectivity.chosen // empty] | length == 1'; }
poll 300 chosen || { cat "$A.serve.log" "$B.serve.log"; exit 1; }
NAME_A="$(curl -fsS "$URL_B/api/v1/mesh/peers" | jq -r '.machines[] | select(.local == false) | .name')"
ENDPOINT_A="$(curl -fsS "$URL_B/api/v1/mesh/peers" | jq -r '.machines[] | select(.local == false) | .runtimes[].link.connectivity.chosen // empty')"

cat > "$T/probe.mjs" <<JS
const { launch } = await import('$ROOT/scripts/lib/browser.mjs');
const [url, name, endpoint] = process.argv.slice(2);
const browser = await launch();
if (!browser) { console.log('NOBROWSER'); process.exit(0); }
let failed = false;
const say = (ok, line) => { console.log((ok ? 'ok ' : 'FAIL ') + line); if (!ok) failed = true; };
for (const [label, viewport] of [['desktop', { width: 1280, height: 900 }], ['phone', { width: 390, height: 844 }]]) {
  const context = await browser.newContext({ viewport, reducedMotion: 'reduce' });
  const page = await context.newPage();
  const errors = [];
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push('uncaught: ' + e.message));
  await page.goto(url + '/ui/mesh?node=' + encodeURIComponent(name) + '#node', { waitUntil: 'load' });
  const row = page.locator('#node tr[data-path-rule]').filter({ hasText: endpoint + ' (chosen: only)' });
  const shown = await row.first().waitFor({ timeout: 20000 }).then(() => true, () => false);
  say(shown && await page.getByText('How it is reached').count() > 0, label + ' path');
  const cells = shown ? await row.first().locator('td').allInnerTexts() : [];
  say(cells[2] === 'seed' && /^linked in \d+ ms$/.test(cells[4] || ''), label + ' attempt (' + cells.join(' | ') + ')');
  const title = shown ? await row.first().locator('td').nth(1).getAttribute('title') : null;
  say(/the one live candidate \(seed\)/.test(title || ''), label + ' reason (' + title + ')');
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  say(overflow <= 1, label + ' no horizontal scroll (' + overflow + ' px)');
  say(errors.length === 0, label + ' no error' + (errors.length ? ': ' + errors.slice(0, 3).join(' | ') : ''));
  await context.close();
}
await browser.close();
process.exit(failed ? 1 : 0);
JS
node "$T/probe.mjs" "$URL_B" "$NAME_A" "$ENDPOINT_A" > "$T/probe.out" 2>&1 || { echo "    the browser run failed:"; sed 's/^/    | /' "$T/probe.out"; exit 1; }
if grep -q '^NOBROWSER' "$T/probe.out"; then skip "no browser scripts/lib/browser.mjs can launch"; fi
for line in 'desktop path' 'desktop attempt' 'desktop reason' 'desktop no horizontal scroll' 'desktop no error' \
            'phone path' 'phone attempt' 'phone reason' 'phone no horizontal scroll' 'phone no error'; do
  grep -q "^ok $line" "$T/probe.out" || { echo "    not shown: $line"; sed 's/^/    | /' "$T/probe.out"; exit 1; }
done
echo "    /ui/mesh names the chosen endpoint, its source, its last attempt and why, at desktop and phone width"
