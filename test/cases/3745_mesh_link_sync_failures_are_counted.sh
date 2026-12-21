# majordomus-timeout: 300
# majordomus-covers: none
# A mesh link counts the sync rounds it attempted and the ones that failed (I3772).
#
# On 2026-10-20 a server reported 153,632 completed outbound rounds and 153,372 failed ones while
# every link read connected: one success reset the only per-link count, so nothing said which link
# failed, how often or since when. The ratio, the window and the doctor's warning are the crate's
# own tests (mesh::cooperation, test_mesh_link_sync_failures_are_counted_and_shown). This case
# proves the reading over two real servers:
#
#   1. while both run, the dialer's link shows rounds attempted and none failed, and mesh doctor
#      holds its link_rounds check without a remedy;
#   2. once the peer is gone, the same link shows failed rounds, the time and the words of the
#      last one, and keeps every round it attempted before;
#   3. the Cockpit's line says attempted, failed and answered, and not the old "out (failed)".
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq absent"
command -v curl >/dev/null 2>&1 || skip "curl not installed"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share" MAJORDOMUS_BIN="$RB"
export XDG_STATE_HOME="$T/state"
mkdir -p "$T/state"

PIDS=""
trap 'for p in $PIDS; do kill "$p" 2>/dev/null || true; done' EXIT

repo() {   # repo DIR SEED: a checkout whose mesh declaration dials SEED, or nobody
  mkdir -p "$1"
  ( cd "$1" || exit 1
    git init -q . && git config user.email t@example.com && git config user.name t
    # init lays down the layer and refuses one it did not write, so the mesh comes after it
    "$MJ" init >/dev/null && "$MJ" update >/dev/null
    mkdir -p .ai/repo/mesh
    printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n' > .ai/repo/mesh/majordomus.yaml
    printf 'multicast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: tofu\n' >> .ai/repo/mesh/majordomus.yaml
    printf 'cooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 60\n  repository: case-3745\n' >> .ai/repo/mesh/majordomus.yaml
    [ -z "$2" ] || printf '  seeds: ["%s"]\n' "$2" >> .ai/repo/mesh/majordomus.yaml
    git add -A && git commit -qm "mesh enabled" )
}
serve() {   # serve DIR: a server of DIR; its address in URL and its process in PID
  ( cd "$1" && exec "$RB" serve --port 0 --idle 0 --discovery filesystem </dev/null >"$1.log" 2>&1 ) &
  PID=$!
  PIDS="$PIDS $PID"
  local i=0 at="$1/.ai/local/state/mcp/server.json"
  until [ -n "$(jq -r '.url // empty' "$at" 2>/dev/null)" ]; do
    i=$((i + 1)); [ "$i" -lt 200 ] || { echo "    no server for $1:"; tail -5 "$1.log"; exit 1; }
    sleep 0.2
  done
  URL="$(jq -r '.url' "$at")"
}

repo "$T/b" ""
serve "$T/b"
b_url="$URL" b_pid="$PID"
repo "$T/a" "$b_url"
serve "$T/a"
a_url="$URL"

link() { curl -fsS --max-time 30 "$a_url/api/v1/mesh/cooperation" | jq -c '.peers[0] // {}'; }
until_link() {   # until_link FILTER WHAT: wait for the link to satisfy a jq filter
  local i=0
  until link | jq -e "$1" >/dev/null 2>&1; do
    i=$((i + 1)); [ "$i" -lt 120 ] || { echo "    $2:"; link; exit 1; }
    sleep 0.5
  done
}

# ---------------------------------------------------------------- 1. rounds that hold
until_link '.rounds_out >= 5' "the dialer counted no five rounds"
before="$(link)"
printf '%s' "$before" | jq -e '.rounds_failed == 0 and .state == "connected" and (has("last_failure_at") | not)' >/dev/null \
  || { echo "    a link with no failed round shows one: $before"; exit 1; }
( cd "$T/a" && "$RB" mesh doctor --format json 2>/dev/null ) \
  | jq -e '.checks[] | select(.check == "link_rounds") | .ok and (has("remediation") | not)' >/dev/null \
  || { echo "    mesh doctor does not hold link_rounds over a sound link"; exit 1; }

# ---------------------------------------------------------------- 2. the peer is gone
kill "$b_pid"; wait "$b_pid" 2>/dev/null || true
until_link '.rounds_failed >= 1' "no failed round was counted after the peer ended"
after="$(link)"
printf '%s' "$after" | jq -e --argjson was "$(printf '%s' "$before" | jq .rounds_out)" \
  '.rounds_out > $was and .rounds_failed < .rounds_out and (.last_failure_at | length) > 0 and (.last_error | length) > 0' >/dev/null \
  || { echo "    the failed rounds are not counted beside the ones that held: $after"; exit 1; }

# ---------------------------------------------------------------- 3. the Cockpit's words
page="$(curl -fsS --max-time 60 "$a_url/cockpit/mesh")"
printf '%s' "$page" | grep -qE '[0-9]+ attempted, [0-9]+ failed, [0-9]+ answered' \
  || { echo "    the Cockpit does not say attempted, failed and answered rounds"; exit 1; }
! printf '%s' "$page" | grep -qE '[0-9]+ out \([0-9]+ failed\)' \
  || { echo "    the Cockpit still prints the failed rounds as part of the completed"; exit 1; }

echo "    a link says how many rounds it attempted, how many failed and when one last did"
