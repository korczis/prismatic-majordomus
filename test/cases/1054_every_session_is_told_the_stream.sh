# majordomus-timeout: 300
# Every session is told the stream (ADR 0133, I2405): `majordomus context` carries a WHAT
# HAPPENED section from `majordomus monitor`, with what names the reader
# ($MAJORDOMUS_MONITOR_FOR) first; the session-start briefing prints it as a Monitor line
# under the mesh; and the provider bootstrap this repository renders for every agent names
# the command. With no server, the section is not written at all.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share"
unset MAJORDOMUS_MONITOR_FOR

PIDS=""
trap 'for p in $PIDS; do kill "$p" 2>/dev/null || true; done' EXIT

R="$T/repo"
mkdir -p "$R"
(
  cd "$R" || exit
  git init -q .
  git config user.email t@example.com
  git config user.name t
  "$MJ" init >/dev/null
  "$MJ" update >/dev/null
  mkdir -p .ai/repo/mesh
  printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n' > .ai/repo/mesh/majordomus.yaml
  printf 'multicast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: tofu\n' >> .ai/repo/mesh/majordomus.yaml
  printf 'cooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 4\n  repository: case-1054\n' >> .ai/repo/mesh/majordomus.yaml
  git add -A && git commit -qm base
)
mkdir -p "$T/state" "$T/bin"
# GitHub is the network: a gh that is not there is the answer this case expects
printf '#!/bin/sh\necho "gh: not here in this case" >&2\nexit 4\n' > "$T/bin/gh"
chmod +x "$T/bin/gh"
( cd "$R" && PATH="$T/bin:$PATH" XDG_STATE_HOME="$T/state" exec "$RB" serve --port 0 --idle 0 --discovery filesystem </dev/null >"$T/serve.log" 2>&1 ) &
SRV_PID=$!
PIDS="$PIDS $SRV_PID"
# Ready is the server answering that it is, not its lease naming a URL: a lease can name one
# before the server serves it. The wait follows the load rather than a fixed count — a loaded
# runner took over 40 s (lundra, six cases at a time at load 19) — and a server that exits
# is said at once rather than at the end of the wait.
ready() {
  local url
  url="$(jq -r '.url // empty' "$R/.ai/local/state/mcp/server.json" 2>/dev/null)"
  [ -n "$url" ] && curl -sS --max-time 10 "$url/api/v1/ready" 2>/dev/null | jq -e '.ready == true' >/dev/null 2>&1
}
i=0; until ready; do
  kill -0 "$SRV_PID" 2>/dev/null || { echo "    the server exited before it was ready"; cat "$T/serve.log"; exit 1; }
  i=$((i + 1)); [ "$i" -lt 600 ] || { echo "    the server was not ready in 120 s"; cat "$T/serve.log"; exit 1; }
  sleep 0.2
done
cd "$R" || exit

expect_exit 0 "$RB" mesh session open --session s1 --worker 3d --intent "the runtime train"
expect_exit 0 "$RB" mesh review request "1b, read PR #885 before it lands" --session s1

# ---------------------------------------------------------------- 1. context: what happened, for the reader first
CTX="$(MAJORDOMUS_BIN="$RB" MAJORDOMUS_MONITOR_FOR=1b "$MJ" context 2>/dev/null)"
grep -q '^## WHAT HAPPENED' <<<"$CTX" || { echo "    context has no WHAT HAPPENED section"; echo "$CTX" | head -40; exit 1; }
grep -qE '^[0-9]+ signal\(s\) in the last hour, 1 for you' <<<"$CTX" || { echo "    the summary does not count the review for 1b"; echo "$CTX" | sed -n '/WHAT HAPPENED/,/^$/p'; exit 1; }
grep -q '^  for you    3d (s1) asks anyone to review' <<<"$CTX" || { echo "    the review is not listed for 1b"; exit 1; }

# ---------------------------------------------------------------- 2. the briefing prints it under the mesh
# shellcheck source=/dev/null
BRIEF="$(MJ_LIB_DIR="$ROOT/lib" MJ_ROOT="$R" bash -c '. "$MJ_LIB_DIR/common.sh" 2>/dev/null; . "$MJ_LIB_DIR/derive.sh"; mj_derive_briefing "ready http://x" "active — test" "3 signal(s) in the last hour, 1 for you"' 2>/dev/null)"
grep -q '^Mesh: active — test' <<<"$BRIEF" && grep -q '^Monitor: 3 signal(s) in the last hour, 1 for you' <<<"$BRIEF" \
  || { echo "    the briefing does not print the Monitor line under the mesh"; echo "$BRIEF" | head -30; exit 1; }

# ---------------------------------------------------------------- 3. no server, no section
kill $PIDS 2>/dev/null; wait 2>/dev/null; PIDS=""
CTX="$(MAJORDOMUS_BIN="$RB" "$MJ" context 2>/dev/null)"
grep -q '^## WHAT HAPPENED' <<<"$CTX" && { echo "    a context without a server grew a monitor section"; exit 1; }

# ---------------------------------------------------------------- 4. every agent's bootstrap names the command
for f in AGENTS.md CLAUDE.md; do
  grep -q 'monitor --follow --for' "$ROOT/$f" \
    || { echo "    $f does not name majordomus monitor --follow"; exit 1; }
done

# ---------------------------------------------------------------- 5. a monitor that does not answer never holds the start
# The read is bounded (I2405): a monitor that hangs is stopped at the budget, the briefing goes
# on, and its line says the summary was not read rather than show a quiet hour. The checkout
# here has a lease naming a server, so the brief asks; what the server would say is the stub's.
printf '#!/bin/sh\necho $$ > "%s/slow.pid"\nexec sleep 30\n' "$T" > "$T/bin/slow-monitor"
chmod +x "$T/bin/slow-monitor"
brief() { # <checkout> — the brief of that checkout, with the stub as the executable
  MAJORDOMUS_BIN="$T/bin/slow-monitor" MAJORDOMUS_MONITOR_BRIEF_SECONDS=1 MJ_LIB_DIR="$ROOT/lib" \
    bash -c '. "$MJ_LIB_DIR/common.sh" 2>/dev/null; . "$MJ_LIB_DIR/rust_bin.sh"; mj_rust_monitor_brief "$1"' _ "$1" 2>/dev/null
}
LEASED="$T/leased"
mkdir -p "$LEASED/.ai/local/state/mcp"
printf '{"url":"http://127.0.0.1:9","pid":1}\n' > "$LEASED/.ai/local/state/mcp/server.json"
START="$(date +%s)"
LINE="$(brief "$LEASED")"
ELAPSED=$(( $(date +%s) - START ))
[ "$ELAPSED" -le 5 ] || { echo "    a hung monitor held the brief for ${ELAPSED} s, past its 1 s budget"; exit 1; }
grep -q '^not read: majordomus monitor did not answer within 1 s' <<<"$LINE" \
  || { echo "    the bounded brief does not say the monitor was not read: '$LINE'"; exit 1; }
SLOW="$(cat "$T/slow.pid" 2>/dev/null)"
[ -n "$SLOW" ] || { echo "    the stub monitor never ran"; exit 1; }
if kill -0 "$SLOW" 2>/dev/null; then kill "$SLOW" 2>/dev/null; echo "    the hung monitor $SLOW outlived its budget"; exit 1; fi

# ---------------------------------------------------------------- 6. no lease, no ask: the same answer on every machine
# Whether the brief asks is read from the lease, never from how long the monitor took: the
# derived context transcripts run with no server, and a slow host must print what a fast one
# does — nothing — rather than `not read` (#3607's first validate, site/data/generated).
rm -f "$T/slow.pid"
UNLEASED="$T/unleased"
mkdir -p "$UNLEASED/.ai/local/state/mcp"
LINE="$(brief "$UNLEASED")"
[ -z "$LINE" ] || { echo "    a checkout with no server lease got a monitor line: '$LINE'"; exit 1; }
[ ! -f "$T/slow.pid" ] || { echo "    the monitor was started for a checkout with no server lease"; exit 1; }
