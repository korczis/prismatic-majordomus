# majordomus-covers: none
# majordomus-timeout: 300
# A server that follows a superseded one names the address it followed, and says why it is
# not serving it (I4952).
#
# On 2026-10-08 a server the owner had put on every interface lost its lease to a successor
# started by a launcher whose environment did not carry MAJORDOMUS_HTTP_HOST. The successor
# bound loopback on another port, and nothing said that the address had changed. The
# successor cannot simply take the old address: a superseded server keeps its socket until
# its sessions are handed on. So it says, on every surface that reports where it stands:
#
#   a server on 0.0.0.0, made an older release than this executable     the predecessor
#   serve ensure for its port, without MAJORDOMUS_HTTP_HOST             the successor: started,
#                                                                         on loopback (the same port
#                                                                         where the platform lets it)
#   the successor's lease: follows.url, .superseded, .differs           both addresses, and why
#   server.log                                                          a line that a server bound
#                                                                         beyond loopback is replaced
#                                                                         by a loopback one
#   serve status (text and JSON), serve ensure (text)                   both addresses, and why
#
# Only the processes this case started are stopped, by the pids it read for them.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "no jq"
RB="$(rust_bin)" || rust_bin_exit $?
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
unset MAJORDOMUS_HTTP_HOST MAJORDOMUS_LOG
S="$(mktemp -d "${TMPDIR:-/tmp}/mj4938.XXXXXX")"
OLD=""
NEW=""
trap '[ -n "$OLD" ] && kill "$OLD" 2>/dev/null; [ -n "$NEW" ] && kill "$NEW" 2>/dev/null; rm -rf "$S"' EXIT

"$MJ" init >/dev/null
git add -A >/dev/null && git commit -qm layer
LEASE=.ai/local/state/mcp/server.json
LOG=.ai/local/state/mcp/server.log

# ---------------------------------------------------------------- the predecessor
( MAJORDOMUS_HTTP_HOST=0.0.0.0 exec "$RB" serve --port 0 --idle 0 </dev/null >"$S/old.log" 2>&1 ) &
OLD=$!
OLD_URL=""
for _ in $(seq 1 150); do
  OLD_URL="$(jq -r --argjson pid "$OLD" 'select(.pid == $pid) | .url // empty' "$LEASE" 2>/dev/null || true)"
  [ -n "$OLD_URL" ] && break
  sleep 0.2
done
[ -n "$OLD_URL" ] || { echo "    the predecessor did not publish an address"; cat "$S/old.log"; exit 1; }
case "$OLD_URL" in
  http://0.0.0.0:*) ;;
  *) echo "    the predecessor is not on every interface: $OLD_URL"; exit 1 ;;
esac
OLD_PORT="${OLD_URL##*:}"

# an older release than this executable: the election supersedes it (I2163). The token stays,
# so the predecessor goes on holding the lease until a successor takes it.
jq '.version = "0.0.1"' "$LEASE" > "$LEASE.edit" && mv "$LEASE.edit" "$LEASE"

# ---------------------------------------------------------------- the successor
# started the way a session start starts one: no MAJORDOMUS_HTTP_HOST, the port the
# predecessor published
"$RB" serve ensure --port "$OLD_PORT" --wait 60 --format json > "$S/ensure.json" 2>"$S/ensure.err" \
  || { echo "    serve ensure did not bring a successor up"; cat "$S/ensure.json" "$S/ensure.err" "$LOG"; exit 1; }
NEW="$(jq -r '.pid // empty' "$S/ensure.json")"
NEW_URL="$(jq -r '.url // empty' "$S/ensure.json")"
jq -e --arg old "$OLD_URL" '.standing == "ready" and .started == true and .follows.url == $old' \
  "$S/ensure.json" >/dev/null \
  || { echo "    serve ensure does not report a started successor that follows $OLD_URL"; cat "$S/ensure.json"; exit 1; }
[ "$NEW" != "$OLD" ] || { echo "    the predecessor was reported as its own successor"; exit 1; }
case "$NEW_URL" in
  http://127.0.0.1:*) ;;
  *) echo "    the successor is not on loopback: $NEW_URL"; exit 1 ;;
esac
# The port: whether loopback on the predecessor's port can be bound beside its wildcard socket
# is the platform's to say (macOS allows it, Linux refuses it), so either is accepted, and the
# lease must then say which it was.
if [ "${NEW_URL##*:}" = "$OLD_PORT" ]; then
  PORT_WHY='(.follows.differs | contains("port") | not)'
else
  PORT_WHY='(.follows.differs | contains("port " + $port + " was still held"))'
fi

# the lease names both addresses and why they differ
jq -e --arg old "$OLD_URL" --arg port "$OLD_PORT" '
  .follows.url == $old
  and (.follows.superseded | contains("older than this executable"))
  and (.follows.differs | contains("the interface is 127.0.0.1: neither --host nor MAJORDOMUS_HTTP_HOST"))
  and '"$PORT_WHY" "$LEASE" >/dev/null \
  || { echo "    the successor's lease does not say what it followed and why it moved"; jq . "$LEASE"; exit 1; }

# server.log says that a server bound beyond loopback was replaced by a loopback one
grep -F "the superseded server at $OLD_URL was bound beyond loopback and is replaced by a loopback server at $NEW_URL" "$LOG" >/dev/null \
  || { echo "    server.log has no line for the narrowing to loopback"; cat "$LOG"; exit 1; }

# serve status names both addresses and why, in text and in JSON
"$RB" serve status > "$S/status.txt" 2>"$S/status.err" \
  || { echo "    serve status failed"; cat "$S/status.txt" "$S/status.err"; exit 1; }
grep -F "the superseded server at $OLD_URL was bound beyond loopback and is replaced by a loopback server at $NEW_URL: the interface is 127.0.0.1" "$S/status.txt" >/dev/null \
  || { echo "    serve status does not name both addresses and why"; cat "$S/status.txt"; exit 1; }
"$RB" serve status --format json > "$S/status.json" 2>"$S/status.err" \
  || { echo "    serve status --format json failed"; cat "$S/status.err"; exit 1; }
jq -e --arg old "$OLD_URL" '
  (.servers[] | select(.this_checkout) | .lease.follows.url) == $old
  and (.this_process.follows.differs | contains("the interface is 127.0.0.1"))' "$S/status.json" >/dev/null \
  || { echo "    server.status does not carry what the successor followed"; jq . "$S/status.json"; exit 1; }

# a later serve ensure attaches to the successor and says the same
"$RB" serve ensure --port "$OLD_PORT" --wait 30 > "$S/ensure.txt" 2>"$S/ensure.err" \
  || { echo "    a second serve ensure is not ready"; cat "$S/ensure.txt" "$S/ensure.err"; exit 1; }
grep -F "replaced by a loopback server at $NEW_URL" "$S/ensure.txt" >/dev/null \
  || { echo "    serve ensure does not name the address it followed"; cat "$S/ensure.txt"; exit 1; }
exit 0
