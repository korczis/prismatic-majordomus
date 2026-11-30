# majordomus-covers: none
# majordomus-timeout: 240
# A port another repository's server holds on the loopback address is taken (I4890).
#
# On 2026-11-30 the primary checkout of one repository asked for 8741 on every interface while
# another repository's server held 127.0.0.1:8741. macOS bound the wildcard beside the loopback
# socket without an error, so the fallback to a free port never ran, and every loopback caller
# (the browser, the command line, the MCP clients) reached the other repository's server.
# Nothing said so. Here a stand-in for that server answers the loopback address of a port with
# the index document a Majordomus of another repository serves, and:
#
#   `serve ensure` asked for that port on every interface reaches a server of its own, on
#   another port, and says who holds the one it asked for (JSON `displaced`, and the text line)
#   `serve status` of a lease naming that address says the lease is stale and who answers there
#
# Every process this case starts is stopped by the pid it started, never by a name.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "no jq"
RB="$(rust_bin)" || rust_bin_exit $?
MAJORDOMUS_SHARE="$ROOT/share"; MAJORDOMUS_LOG=error; export MAJORDOMUS_SHARE MAJORDOMUS_LOG
S="$(mktemp -d "${TMPDIR:-/tmp}/mj4868.XXXXXX")"
S="$(cd "$S" && pwd -P)"
# the server ensure started is stopped by its pid too: a server sitting behind the stand-in
# answers no `serve stop` for this checkout, which is the defect this case catches
cleanup() {
  "$RB" serve stop >/dev/null 2>&1 || true
  pid="$(jq -r '.pid // empty' "$S/ensure.json" 2>/dev/null || true)"
  [ -z "$pid" ] || kill "$pid" 2>/dev/null || true
  stop_http; rm -rf "$S"
}
trap cleanup EXIT
"$MJ" init >/dev/null

mkdir -p "$S/foreign"
printf '%s' '{"name":"majordomus","version":"1.2.0","repository":"another-repository","repository_id":"f0a2337d"}' \
  > "$S/foreign/index.html"
start_http "$S/foreign" || skip "neither python3 nor node to stand in for another repository's server"
held="127.0.0.1:$HTTP_PORT is held by the Majordomus 1.2.0 server of repository another-repository \\(f0a2337d\\)"

# ---------------------------------------------------------------- 1. ensure takes another port
MAJORDOMUS_HTTP_HOST=0.0.0.0 "$RB" serve ensure --port "$HTTP_PORT" --idle 60 --wait 40 --format json \
  > "$S/ensure.json" 2> "$S/ensure.err" \
  || { echo "    ensure reached no server of its own:"; cat "$S/ensure.json" "$S/ensure.err"; exit 1; }
url="$(jq -r '.url' "$S/ensure.json")"
case "$url" in
  *":$HTTP_PORT") echo "    the server sits behind another repository's server at $url"; exit 1 ;;
esac
jq -r '.displaced // ""' "$S/ensure.json" > "$S/displaced.txt"
expect_grep "^port $HTTP_PORT, which this checkout asks for, is taken: $held" "$S/displaced.txt"

# the text line a person reads says the same about the server it finds
expect_exit 0 "$RB" serve ensure --port "$HTTP_PORT" --idle 60 --wait 40
expect_grep "^ready http://0\\.0\\.0\\.0:[0-9]+ .*\\(port $HTTP_PORT, which this checkout asks for, is taken: $held"
expect_exit 0 "$RB" serve stop

# ---------------------------------------------------------------- 2. status names who answers
lease=".ai/local/state/mcp/server.json"
mkdir -p "$(dirname "$lease")"
printf '{"schema":"majordomus-mcp-lease/v1","pid":2147483646,"token":"x","root":"%s","url":"http://127.0.0.1:%s","started_at":"2026-11-30T00:00:00Z","version":"1.2.0"}\n' \
  "$(pwd -P)" "$HTTP_PORT" > "$lease"
expect_exit 0 "$RB" serve status
expect_grep "does not answer for this checkout; $held"
rm -f "$lease"
