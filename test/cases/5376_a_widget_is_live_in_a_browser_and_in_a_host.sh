# majordomus-covers: none
# A widget is live in a browser and in an MCP Apps host (I5326), in a real browser.
#
#   bridge   share/ui/widget.js in a sandboxed frame against a simulated host written from the
#            specification: handshake, first result, reads, actions, refusal, retry, teardown.
#            The frame allows scripts and no forms: a submit never fires there, and an action
#            that waited for one did nothing at all (found 2026-12-18).
#   server   /ui/widgets of a real server: live at two widths, a widget added as two files while
#            the server runs, a refused action said as refused, a chosen subject kept in the
#            address, an unknown widget 404.
#
#   agent    what the page offers an agent in the browser (WebMCP): one tool that only reads,
#            described by the registry, and nothing where the browser has no such interface.
#   host     the document and the tool the same server's /mcp gives, in a sandboxed frame under
#            the specification's default content policy. The host is a stand-in: it proves the
#            server and the widget together, not Claude or any other real host.
#
# Needs a browser scripts/lib/browser.mjs can launch. Without one it skips locally and fails
# under CI=true, as case 3042 does.
. "$ROOT/test/lib.sh"
mj_runs node || skip "$(mj_runs_why node)"
command -v jq >/dev/null 2>&1 || skip "jq not installed"
[ -d "$ROOT/node_modules/playwright" ] || skip "playwright is not installed (npm ci)"
RB="$(rust_bin)" || rust_bin_exit $?

T="$(mktemp -d "${TMPDIR:-/tmp}/mj-5376.XXXXXX")"
PIDS=""
trap 'for p in $PIDS; do kill "$p" 2>/dev/null || true; done; rm -rf "$T"' EXIT

# walk <name> <floor> <command...>: the run passes, and it made at least <floor> checks
walk() {
  local name="$1" floor="$2" passed
  shift 2
  "$@" > "$T/$name.out" 2>&1 || { echo "    $name failed:"; sed 's/^/    | /' "$T/$name.out"; exit 1; }
  if grep -q '^NOBROWSER$' "$T/$name.out"; then
    [ -z "${CI:-}" ] || { echo "    no browser starts, and CI must run this"; exit 1; }
    skip "no browser starts"
  fi
  passed="$(grep -c '^PASS ' "$T/$name.out" || true)"
  [ "$passed" -ge "$floor" ] || { echo "    $name made $passed check(s), fewer than $floor"; exit 1; }
  echo "    ok: $name, $passed check(s)"
}
walk bridge 21 node "$ROOT/test/widget/bridge.mjs"

# the server reads a copy of share/, because the case adds a widget to it
cp -R "$ROOT/share" "$T/share"
export MAJORDOMUS_SHARE="$T/share"
R="$T/repo"
mkdir -p "$R" "$T/state"
(
  cd "$R" || exit
  git init -q .
  git config user.email t@example.com
  git config user.name t
  "$MJ" init >/dev/null
  "$MJ" update >/dev/null
  git add -A && git commit -qm base
)
# both tools over MCP, as a client calls them: the list is the files, and the one that is
# answered unasked is the one about the work
call() { # tool arguments: the JSON-RPC response frame
  { printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case5376","version":"0"}}}\n'
    printf '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
    printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"%s","arguments":%s}}\n' "$1" "$2"
  } | "$RB" mcp --standalone --repo "$R" 2>"$T/mcp.err" | sed -n 2p
}
bad() { echo "    $1"; head -c 600 "$T/frame.json"; echo; tail -3 "$T/mcp.err"; exit 1; }
call majordomus_widgets '{}' > "$T/frame.json"
jq -r '.result.structuredContent.widgets[].id' "$T/frame.json" > "$T/listed"
for f in "$MAJORDOMUS_SHARE"/widgets/*.yaml; do basename "$f" .yaml; done > "$T/files"
[ -s "$T/files" ] && cmp -s "$T/files" "$T/listed" || bad "majordomus_widgets does not list the declared widgets"
call majordomus_widget '{}' > "$T/frame.json"
jq -e '.result.structuredContent | .widget.id == "intent.control" and (.view.headline | length) > 0 and .html == null' \
  "$T/frame.json" >/dev/null || bad "majordomus_widget does not answer the intent unasked"
call majordomus_widget '{"widget":"none"}' > "$T/frame.json"
jq -e '.result.isError == true' "$T/frame.json" >/dev/null || bad "an unknown widget is not refused"
echo "    ok: mcp, both tools answer"

( cd "$R" && XDG_STATE_HOME="$T/state" exec "$RB" serve --port 0 --idle 0 --discovery filesystem </dev/null >"$T/serve.log" 2>&1 ) &
PIDS="$PIDS $!"
ready() { [ -n "$(jq -r '.url // empty' "$R/.ai/local/state/mcp/server.json" 2>/dev/null)" ]; }
i=0; until ready; do i=$((i + 1)); [ "$i" -lt 200 ] || { cat "$T/serve.log"; exit 1; }; sleep 0.2; done
url="$(jq -r '.url' "$R/.ai/local/state/mcp/server.json")"
walk server 18 node "$ROOT/test/widget/server.mjs" "$url" "$T/share"
walk agent 15 node "$ROOT/test/widget/agent.mjs" "$url"
walk host 11 node "$ROOT/test/widget/host.mjs" "$url" case.added - refused
