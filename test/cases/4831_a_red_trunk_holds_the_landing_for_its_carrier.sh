# majordomus-timeout: 300
# A red on the trunk holds the landing for its carrier (I2709). `majordomus mesh trunk red`
# puts the red on the board with its commit, run and failed jobs, and carries it for the
# reading session unless --no-carry or somebody already does; while it is unpaid `mesh claim`
# refuses the landing seat (campaign/*/landing) to everyone but the carrier, naming the red;
# the board names the carrier or nobody; a green of the red commit itself is not later and
# pays nothing, a green of a later commit pays it; only the carrier releases a red, with a
# reason; and once paid anyone lands again.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq absent"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share" MAJORDOMUS_BIN="$RB"

PIDS=""
trap 'kill $PIDS 2>/dev/null || true' EXIT

R="$T/repo"
mkdir -p "$R"
cd "$R" || exit 1
git init -q .
git config user.email t@example.com
git config user.name t
git config commit.gpgsign false
"$MJ" init >/dev/null
"$MJ" update >/dev/null
mkdir -p .ai/repo/mesh
printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n' > .ai/repo/mesh/majordomus.yaml
printf 'multicast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: tofu\n' >> .ai/repo/mesh/majordomus.yaml
printf 'cooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 30\n  repository: case-4831\n' >> .ai/repo/mesh/majordomus.yaml
git add -A && git commit -qm "the commit that turned the trunk red"
RED="$(git rev-parse --short=10 HEAD)"
git commit -q --allow-empty -m "the fix"
FIX="$(git rev-parse --short=10 HEAD)"
mkdir -p "$T/state" "$T/bin"
printf '#!/bin/sh\necho "gh: not here in this case" >&2\nexit 4\n' > "$T/bin/gh"
chmod +x "$T/bin/gh"
export PATH="$T/bin:$PATH" XDG_STATE_HOME="$T/state"
( exec "$RB" serve --port 0 --idle 0 --discovery filesystem </dev/null >"$T/serve.log" 2>&1 ) &
PIDS="$PIDS $!"
ready() { [ -n "$(jq -r '.url // empty' .ai/local/state/mcp/server.json 2>/dev/null)" ]; }
i=0; until ready; do i=$((i + 1)); [ "$i" -lt 200 ] || { cat "$T/serve.log"; exit 1; }; sleep 0.2; done

LANDING="campaign/majordomus-autonomous-convergence/landing"
# claim <session> <want exit> -> the claim's key on $KEY when admitted, the output on $LAST_OUT
claim() {
  expect_exit "$2" "$RB" mesh claim "$LANDING" --session "$1" --intent "case 4831" || exit 1
  KEY="$(printf '%s\n' "$LAST_OUT" | sed -n 's/^written  *//p')"
}
board() { expect_exit 0 "$RB" mesh peers || exit 1; }

# ---------------------------------------------------------------- 1. a green trunk holds nobody
claim lander 0
expect_exit 0 "$RB" mesh release "$KEY" || exit 1
board
expect_no_grep '^red trunk' || exit 1

# ---------------------------------------------------------------- 2. a red nobody carries holds everybody
expect_exit 0 "$RB" mesh trunk red --session passer-by --commit "$RED" --run 41 \
  --job 'rust (3)' --no-carry || exit 1
expect_grep "^red trunk  $RED run 41 failed rust \\(3\\)" || exit 1
expect_grep '^carrier    nobody' || exit 1
expect_no_grep '^carried' || exit 1
claim lander 10
expect_grep 'trunk_red: the trunk is red' || exit 1
expect_grep "$RED run 41 failed rust \\(3\\)" || exit 1
expect_grep 'nobody carries it' || exit 1
expect_exit 0 "$RB" mesh claim "$LANDING" --session watcher --advisory || exit 1
board
expect_grep "^red trunk  $RED run 41 failed rust \\(3\\)" || exit 1
expect_grep '^carrier    nobody' || exit 1

# ---------------------------------------------------------------- 3. the next reader carries it, and only the carrier lands
expect_exit 0 "$RB" mesh trunk red --session fixer --commit "$RED" --job pages || exit 1
expect_grep '^carried    ' || exit 1
expect_grep '^carrier    .*/fixer — only the carrier may land' || exit 1
board
expect_grep "^red trunk  $RED run 41 failed rust \\(3\\), pages" || exit 1
expect_grep '^carrier    .*/fixer' || exit 1
claim lander 10
expect_grep 'its carrier is .*/fixer' || exit 1
claim fixer 0
expect_exit 0 "$RB" mesh release "$KEY" || exit 1

# ---------------------------------------------------------------- 4. only a later green pays it, and only the carrier releases it
expect_exit 10 "$RB" mesh trunk release --session lander --reason "not mine" || exit 1
expect_grep 'not_own: only the red.s carrier releases it' || exit 1
expect_exit 10 "$RB" mesh trunk green --session lander --commit "$RED" || exit 1
expect_grep "not_later: $RED" || exit 1
expect_exit 10 "$RB" mesh trunk green --session lander --commit 0123456789abcdef || exit 1
expect_grep 'fetch the trunk first' || exit 1
expect_exit 0 "$RB" mesh trunk green --session lander --commit "$FIX" --run 42 || exit 1
expect_grep "^paid       $RED" || exit 1
board
expect_no_grep '^red trunk' || exit 1
expect_grep "^trunk      paid: $RED by the green of $FIX" || exit 1
claim lander 0
expect_exit 0 "$RB" mesh release "$KEY" || exit 1

# ---------------------------------------------------------------- 5. a red that was not the code's is released by its carrier
expect_exit 0 "$RB" mesh trunk red --session fixer --commit "$FIX" --job structure || exit 1
expect_grep '^carrier    .*/fixer' || exit 1
expect_no_grep '^carried' || exit 1
expect_exit 10 "$RB" mesh trunk release --session lander --reason "a runner fault" || exit 1
expect_exit 0 "$RB" mesh trunk release --session fixer --reason "a runner fault; re-run green" || exit 1
expect_grep "^trunk      paid: $FIX released by its carrier .*/fixer: a runner fault; re-run green" || exit 1
expect_exit 10 "$RB" mesh trunk release --session fixer --reason "again" || exit 1
expect_grep 'no unpaid red' || exit 1
claim lander 0

# ---------------------------------------------------------------- 6. an MCP client says the trunk's red for itself only
URL="$(jq -r '.url' .ai/local/state/mcp/server.json)"
mcp() { # id method params [curl args...] -> the response on stdout
  id="$1"; method="$2"; params="$3"; shift 3
  curl -fsS --connect-timeout 5 --max-time 30 -X POST "$URL/mcp" \
    -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' \
    "$@" -d "{\"jsonrpc\":\"2.0\",\"id\":$id,\"method\":\"$method\",\"params\":$params}"
}
mcp 1 initialize '{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case4831","version":"0"}}' \
  -D "$T/mcp.headers" > "$T/mcp.init" || { echo "    MCP initialize failed"; cat "$T/mcp.init"; exit 1; }
sid="$(tr -d '\r' < "$T/mcp.headers" | sed -n 's/^[Mm]cp-[Ss]ession-[Ii]d: //p' | head -n 1)"
[ -n "$sid" ] || { echo "    the MCP endpoint opened no session:"; cat "$T/mcp.headers"; exit 1; }
mcp 2 notifications/initialized '{}' -H "mcp-session-id: $sid" >/dev/null 2>&1 || true
mcp 3 tools/call "{\"name\":\"majordomus_mesh_trunk\",\"arguments\":{\"verdict\":\"red\",\"commit\":\"$FIX\",\"jobs\":[\"mcp (1)\"],\"carry\":false}}" \
  -H "mcp-session-id: $sid" > "$T/trunk-mcp.out" || { echo "    the MCP red failed"; cat "$T/trunk-mcp.out"; exit 1; }
grep -q '"isError":true' "$T/trunk-mcp.out" && { echo "    the MCP red was refused:"; cat "$T/trunk-mcp.out"; exit 1; }
grep -q 'mcp (1)' "$T/trunk-mcp.out" || { echo "    the MCP answer names no failed job:"; cat "$T/trunk-mcp.out"; exit 1; }
board
expect_grep "^red trunk  $FIX failed mcp \\(1\\)" || exit 1
mcp 4 tools/call '{"name":"majordomus_mesh_trunk","arguments":{"session":"fixer","verdict":"released","reason":"not mine"}}' \
  -H "mcp-session-id: $sid" > "$T/trunk-forged.out" || true
grep -q 'not_own' "$T/trunk-forged.out" \
  || { echo "    an MCP client spoke of the trunk for another session:"; cat "$T/trunk-forged.out"; exit 1; }
exit 0
