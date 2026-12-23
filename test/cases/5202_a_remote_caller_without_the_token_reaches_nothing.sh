# majordomus-covers: none
# majordomus-timeout: 300
# A caller beyond the local network reaches nothing without the access token (I5155).
#
# On 2026-12-12 Gigalixir scaled the hosted hub to zero: anonymous internet callers, some
# of them hostile and some of them search-engine crawlers, were reading /mcp, /api/v1/*, /ui
# and /cockpit, because `serve --host 0.0.0.0` answered every host that reached the port
# (.ai/repo/knowledge/curated/the-hosted-hub-was-exposed-and-its-key-revoked.md). Every
# owner machine binds its mesh-facing interface the same way.
#
# The owner decided on 2026-12-19 ("LAN allowed, outside refused"): loopback and the local
# network (RFC 1918, link-local, IPv6 unique local) reach the server with no token, and every
# other caller without it gets 401. The caller is judged by the socket's peer address, never
# by a forwarding header. A test machine's only peers are itself, so a stranger is made the
# way a proxy makes one: a request that carries X-Forwarded-For came through a proxy, and its
# sender is a stranger whatever address the header claims (here the LAN's).
#
# A real server on every interface, asked from this machine's own address off loopback:
#
#   without MAJORDOMUS_HTTP_TOKEN, as a stranger (forwarded)
#     GET /api/v1/repository, /ui/, /cockpit, /, /openapi.json, /swagger -> 401
#     POST /mcp, POST /api/v1/peers/announce                            -> 401
#     GET /api/v1/live, /api/v1/ready, /robots.txt                      -> 200
#     POST /api/v1/mesh/link/hello (signed input)                       -> reaches its handler
#     GET /api/v1/repository from 127.0.0.1, forwarded                  -> 401
#     every response carries X-Robots-Tag: noindex, nofollow
#   without MAJORDOMUS_HTTP_TOKEN, not forwarded
#     GET /api/v1/repository from 127.0.0.1                             -> 200
#     the same from this machine's LAN address                          -> 200 (401 off a LAN)
#     POST /api/v1/peers/announce from the LAN address                  -> 403
#   with MAJORDOMUS_HTTP_TOKEN and no `remote_callers` in the policy
#     the start is refused, naming the policy key, and leaves no lease (ADR 0256)
#   with MAJORDOMUS_HTTP_TOKEN and `remote_callers.reads: token` with a reason
#     a stranger with the right bearer token reads; a wrong one, or none, is 401
#   with MAJORDOMUS_HTTP_BEHIND_PROXY=1 a loopback or LAN caller is a stranger, and the
#     token opens nothing: behind an ingress only the health and the mesh routes answer
#   a token shorter than 32 bytes stops the start, naming the variable, and leaves no lease
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "no jq"
command -v curl >/dev/null 2>&1 || skip "no curl"
RB="$(rust_bin)" || rust_bin_exit $?
MAJORDOMUS_SHARE="$ROOT/share"; MAJORDOMUS_LOG=error; export MAJORDOMUS_SHARE MAJORDOMUS_LOG
unset MAJORDOMUS_HTTP_HOST MAJORDOMUS_HTTP_TOKEN MAJORDOMUS_HTTP_BEHIND_PROXY
S="$(mktemp -d "${TMPDIR:-/tmp}/mj5202.XXXXXX")"
PID=""
lease=.ai/local/state/mcp/server.json
stop() { [ -n "$PID" ] && { kill "$PID" 2>/dev/null; wait "$PID" 2>/dev/null; }; PID=""; rm -f "$lease"; }
trap 'stop; rm -rf "$S"' EXIT

# this machine's address off loopback, as cases 1086 and 3861 find it; nothing is sent
own_address() {
  if command -v ip >/dev/null 2>&1; then
    ip -4 -o route get 192.0.2.1 2>/dev/null | sed -n 's/.* src \([0-9.]*\).*/\1/p'
  else
    ifc="$(route -n get 192.0.2.1 2>/dev/null | awk '/interface:/{print $2}')"
    [ -n "$ifc" ] && ipconfig getifaddr "$ifc" 2>/dev/null
  fi
}
LAN="$(own_address || true)"
case "$LAN" in
  ''|127.*) echo "    this machine has no address off loopback to send from (got '$LAN')"; exit 1 ;;
esac
# whether that address is on a local network the owner admits without a token
case "$LAN" in
  10.*|192.168.*|169.254.*|172.1[6-9].*|172.2[0-9].*|172.3[01].*) on_lan=1 ;;
  *) on_lan=0 ;;
esac
# set to an address to send the request as a proxy would forward it
FWD=""

cp "$RB" "$S/majordomus"
"$MJ" init >/dev/null
git add -A >/dev/null && git commit -qm layer

start() {
  ( exec "$S/majordomus" serve --host 0.0.0.0 --port 0 --idle 0 --discovery filesystem </dev/null >"$S/serve.log" 2>&1 ) &
  PID=$!
  PORT=""
  for _ in $(seq 1 150); do
    PORT="$(jq -r --argjson pid "$PID" 'select(.pid == $pid) | .url // empty' "$lease" 2>/dev/null | sed -n 's/.*:\([0-9]*\)$/\1/p' || true)"
    [ -n "$PORT" ] && break
    sleep 0.2
  done
  [ -n "$PORT" ] || { echo "    the server did not publish an address"; cat "$S/serve.log"; exit 1; }
}

# status of one request; body in $S/body, headers in $S/headers
req() { # method host path [authorization] [body]
  curl -sS --max-time 30 -D "$S/headers" -o "$S/body" -w '%{http_code}' -X "$1" \
    -H 'content-type: application/json' ${4:+-H "Authorization: $4"} ${5:+--data "$5"} \
    ${FWD:+-H "X-Forwarded-For: $FWD"} \
    "http://$2:$PORT$3" || true
}
expect() { # status method host path [authorization] [body]
  local want="$1"; shift
  local got; got="$(req "$@")"
  if [ "$got" != "$want" ]; then
    echo "    $1 $3 from $2 answered $got, not $want:"; sed 's/^/      /' "$S/body"; exit 1
  fi
  grep -qi '^x-robots-tag: noindex, nofollow' "$S/headers" \
    || { echo "    $1 $3 from $2 is not marked noindex:"; sed 's/^/      /' "$S/headers"; exit 1; }
}

# ---------------------------------------------------------------- no token: a stranger reaches nothing
start
# a header claiming the LAN: it never admits, and carrying it makes the sender a stranger
FWD=192.168.1.20
for path in /api/v1/repository /ui/ /cockpit / /openapi.json /swagger /api/v1/blackboard; do
  expect 401 GET "$LAN" "$path"
  jq -e '.error.code == "unauthorized"' "$S/body" >/dev/null \
    || { echo "    GET $path: the refusal is not 'unauthorized':"; sed 's/^/      /' "$S/body"; exit 1; }
  grep -qi '^www-authenticate: Bearer' "$S/headers" || { echo "    GET $path: no WWW-Authenticate"; exit 1; }
done
expect 401 POST "$LAN" /mcp '' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}'
expect 401 POST "$LAN" /api/v1/peers/announce '' '{"intent":"x"}'
grep -q 'MAJORDOMUS_HTTP_TOKEN' "$S/body" \
  || { echo "    the refusal does not name the variable that opens it:"; sed 's/^/      /' "$S/body"; exit 1; }
# what a stranger still reaches: the health a platform polls, robots.txt, the signed mesh routes
expect 200 GET "$LAN" /api/v1/live
expect 200 GET "$LAN" /api/v1/ready
expect 200 GET "$LAN" /robots.txt
grep -q '^Disallow: /$' "$S/body" || { echo "    robots.txt does not disallow everything"; exit 1; }
status="$(req POST "$LAN" /api/v1/mesh/link/hello '' '{"body":{},"sig":""}')"
case "$status" in
  401|403) echo "    the signed hello was refused by the caller's address ($status), not judged by its signature"; exit 1 ;;
esac
# a proxy on this machine forwarded it: the sender is a stranger, not this machine
expect 401 GET 127.0.0.1 /api/v1/repository
FWD=""
# this machine needs no token, and nor does its local network
expect 200 GET 127.0.0.1 /api/v1/repository
if [ "$on_lan" = 1 ]; then
  expect 200 GET "$LAN" /api/v1/repository
  # a LAN caller is still another host's: it writes nothing
  expect 403 POST "$LAN" /api/v1/peers/announce '' '{"intent":"x"}'
else
  expect 401 GET "$LAN" /api/v1/repository
fi
stop

# ---------------------------------------------------------------- a token nobody declared stops the start
MAJORDOMUS_HTTP_TOKEN="$(printf '%064d' 5202)"; export MAJORDOMUS_HTTP_TOKEN
if "$S/majordomus" serve --host 0.0.0.0 --port 0 --idle 5 --discovery filesystem </dev/null >"$S/undeclared.log" 2>&1; then
  echo "    a server honoured a token the policy does not declare:"; cat "$S/undeclared.log"; exit 1
fi
grep -q 'remote_callers.reads' "$S/undeclared.log" \
  || { echo "    the refusal does not name the policy key:"; cat "$S/undeclared.log"; exit 1; }
grep -q "$MAJORDOMUS_HTTP_TOKEN" "$S/undeclared.log" && { echo "    the refusal printed the token's value"; exit 1; }
[ ! -f "$lease" ] || { echo "    a refused start left a lease:"; cat "$lease"; exit 1; }

# ---------------------------------------------------------------- declared: the holder reads
printf '%s\n' 'remote_callers:' '  reads: token' '  reason: "case 5202 reads from this machine'"'"'s own address off loopback"' \
  >> .ai/repo/policy.yaml
git add -A >/dev/null && git commit -qm 'declare remote reads'
start
FWD=203.0.113.9
expect 200 GET "$LAN" /api/v1/repository "Bearer $MAJORDOMUS_HTTP_TOKEN"
expect 401 GET "$LAN" /api/v1/repository "Bearer ${MAJORDOMUS_HTTP_TOKEN%?}x"
expect 401 GET "$LAN" /api/v1/repository
# and still writes nothing: the token authorises reading (case 1086 holds the rest)
expect 403 POST "$LAN" /api/v1/peers/announce "Bearer $MAJORDOMUS_HTTP_TOKEN" '{"intent":"x"}'
FWD=""
stop

# ---------------------------------------------------------------- behind a proxy that strips the headers
MAJORDOMUS_HTTP_BEHIND_PROXY=1; export MAJORDOMUS_HTTP_BEHIND_PROXY
start
expect 401 GET 127.0.0.1 /api/v1/repository
expect 401 GET "$LAN" /api/v1/repository
expect 401 GET 127.0.0.1 /api/v1/repository "Bearer $MAJORDOMUS_HTTP_TOKEN"
expect 200 GET 127.0.0.1 /api/v1/live
expect 200 GET 127.0.0.1 /api/v1/ready
jq -e '.mesh == null' "$S/body" >/dev/null \
  || { echo "    readiness told a caller on another host the mesh's verdict:"; cat "$S/body"; exit 1; }
stop
unset MAJORDOMUS_HTTP_BEHIND_PROXY

# ---------------------------------------------------------------- a weak token stops the start
MAJORDOMUS_HTTP_TOKEN=zq9wk; export MAJORDOMUS_HTTP_TOKEN
if "$S/majordomus" serve --host 0.0.0.0 --port 0 --idle 5 --discovery filesystem </dev/null >"$S/weak.log" 2>&1; then
  echo "    a server started with a 5-byte token:"; cat "$S/weak.log"; exit 1
fi
grep -q 'MAJORDOMUS_HTTP_TOKEN is 5 bytes' "$S/weak.log" \
  || { echo "    the refusal does not name the variable and its length:"; cat "$S/weak.log"; exit 1; }
grep -q 'zq9wk' "$S/weak.log" && { echo "    the refusal printed the token's value"; exit 1; }
[ ! -f "$lease" ] || { echo "    a refused start left a lease:"; cat "$lease"; exit 1; }
echo "    without the token a stranger (beyond the LAN, or forwarded) reaches only the health, robots.txt and the signed mesh routes; the LAN reads with none; a token the policy does not declare stops the start; declared, it reads and still writes nothing; behind a proxy it opens nothing; a weak token stops the start"
exit 0
