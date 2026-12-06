# majordomus-covers: none
# majordomus-timeout: 300
# A caller on another host reads, and changes nothing it cannot authenticate (ADR 0126, I2123).
#
# On 2026-10-09 three servers on the owner's machine listened on every interface, and the
# only guard on a state-changing request was the `Origin` check, which stops a browser and
# no program. Any host on the LAN or the tailnet could transition a plan record, start any
# capability through `executions.start`, or post a mesh claim the node then signed with its
# own trusted key.
#
# The server is started from a copy of the executable on every interface, on a port the
# system picks, and only that process is stopped, by the pid this case started. Requests
# are sent to this machine's own address off loopback, which is what another host reaches:
#
#   POST plan/transition, executions/start, mesh/claims, peers/announce  -> 403 forbidden
#   GET  repository                                                     -> 200
#   POST plan/transition from 127.0.0.1                                 -> not 403
#
# The ingress variant (I3196, ADR 0249). `tailscale serve` and `cloudflared` connect to the
# origin from 127.0.0.1, so a deployment that declares an ingress gets a loopback door of its
# own, and every request through it is a remote caller. The same server is started again
# from a deployment object with one ingress, and requests are sent to that door from
# 127.0.0.1, exactly as the proxy sends them:
#
#   POST writers through the door, with tailscale's headers or none     -> 403 forbidden
#   GET  repository through the door under the external host            -> 200
#   GET  repository through the door under another host                 -> 403, whatever host
#                                                                          is forwarded with it
#   POST plan/transition to the listen port with X-Forwarded-For         -> 403
#   POST plan/transition to the listen port from 127.0.0.1               -> not 403
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "no jq"
command -v curl >/dev/null 2>&1 || skip "no curl"
RB="$(rust_bin)" || rust_bin_exit $?
MAJORDOMUS_SHARE="$ROOT/share"; MAJORDOMUS_LOG=error; export MAJORDOMUS_SHARE MAJORDOMUS_LOG
unset MAJORDOMUS_HTTP_HOST
S="$(mktemp -d "${TMPDIR:-/tmp}/mj1086.XXXXXX")"
PID=""
trap '[ -n "$PID" ] && kill "$PID" 2>/dev/null; rm -rf "$S"' EXIT

# this machine's address off loopback: the source the kernel picks for a documentation-only
# destination. Nothing is sent. A machine with no route off loopback cannot run this case,
# and says so rather than passing.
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
  ''|127.*) echo "    this machine has no address off loopback to send from (got '$LAN')"; exit 1 ;;
esac

cp "$RB" "$S/majordomus"
"$MJ" init >/dev/null
git add -A >/dev/null && git commit -qm layer

( exec "$S/majordomus" serve --host 0.0.0.0 --port 0 --idle 0 --discovery filesystem </dev/null >"$S/serve.log" 2>&1 ) &
PID=$!
PORT=""
for _ in $(seq 1 150); do
  PORT="$(jq -r --argjson pid "$PID" 'select(.pid == $pid) | .url // empty' .ai/local/state/mcp/server.json 2>/dev/null | sed -n 's/.*:\([0-9]*\)$/\1/p')"
  [ -n "$PORT" ] && break
  sleep 0.2
done
[ -n "$PORT" ] || { echo "    the server did not publish an address"; cat "$S/serve.log"; exit 1; }

# status and body of one request
call() { # method host path body
  curl -sS --max-time 30 -o "$S/body.json" -w '%{http_code}' -X "$1" \
    -H 'content-type: application/json' ${4:+--data "$4"} "http://$2:$PORT$3"
}

for route in plan/transition executions/start mesh/claims mesh/handovers/consume peers/announce; do
  status="$(call POST "$LAN" "/api/v1/$route" '{}')"
  if [ "$status" != 403 ] || ! jq -e '.error.code == "forbidden"' "$S/body.json" >/dev/null 2>&1; then
    echo "    POST /api/v1/$route from $LAN answered $status, not 403 forbidden:"
    sed 's/^/      /' "$S/body.json"; exit 1
  fi
done

status="$(call GET "$LAN" /api/v1/repository)"
[ "$status" = 200 ] || { echo "    a remote read answered $status"; sed 's/^/      /' "$S/body.json"; exit 1; }

status="$(call POST 127.0.0.1 /api/v1/plan/transition '{}')"
[ "$status" != 403 ] || { echo "    the same write from loopback was refused as remote"; exit 1; }

# ---------------------------------------------------------------- through a declared ingress
kill "$PID" 2>/dev/null; wait "$PID" 2>/dev/null; PID=""
# two ports nothing here chose before; a collision fails the bind and the case says so
LISTEN=$((20000 + $$ % 20000)); DOOR=$((LISTEN + 1))
EXT_HOST=hub.example.invalid
mkdir -p .ai/repo/deployments
cat > .ai/repo/deployments/hub.yaml <<MD
schema: deployment/v1
kind: deployment
id: hub
title: The hub, reached through its tailnet ingress
application: hub
build:
  package: majordomus-cli
  binary: majordomus
  profile: release
  inputs:
    - .ai
listen:
  port: $LISTEN
  interface: loopback
  ingress:
    - name: tailnet
      provider: tailscale_serve
      external_url: https://$EXT_HOST
      visibility: tailnet
      auth: tailnet_identity
      origin_port: $DOOR
health:
  liveness: /api/v1/live
  readiness: /api/v1/ready
resources:
  cpu_kind: shared
  cpus: 1
  memory_mb: 256
machines:
  count: 1
  min_running: 0
  autostart: true
  autostop: true
region: fra
MD
git add -A >/dev/null && git commit -qm "the hub's deployment"

( MAJORDOMUS_LOG=info exec "$S/majordomus" serve --deployment hub --idle 0 --discovery filesystem </dev/null >"$S/hub.log" 2>&1 ) &
PID=$!
for _ in $(seq 1 150); do
  grep -q 'shared server listening' "$S/hub.log" 2>/dev/null && break
  kill -0 "$PID" 2>/dev/null || break
  sleep 0.2
done
grep -q "bound 127.0.0.1:$DOOR, the door of the ingress 'tailnet'" "$S/hub.log" \
  || { echo "    the server did not bind the ingress door 127.0.0.1:$DOOR:"; sed 's/^/      /' "$S/hub.log"; exit 1; }

# one request to 127.0.0.1:<port>, as the proxy sends it: the headers are the proxy's
door() { # method port path body header...
  m="$1"; p="$2"; path="$3"; b="$4"; shift 4
  curl -sS --max-time 30 -o "$S/body.json" -w '%{http_code}' -X "$m" \
    -H 'content-type: application/json' "$@" ${b:+--data "$b"} "http://127.0.0.1:$p$path"
}
TS_HEADERS="-H Host:$EXT_HOST -H X-Forwarded-For:100.92.246.32 -H X-Forwarded-Proto:https -H Tailscale-User-Login:owner@example.invalid"
for route in plan/transition executions/start mesh/claims peers/announce; do
  for headers in "$TS_HEADERS" "-H Host:$EXT_HOST"; do
    # shellcheck disable=SC2086
    status="$(door POST "$DOOR" "/api/v1/$route" '{}' $headers)"
    if [ "$status" != 403 ] || ! jq -e '.error.code == "forbidden"' "$S/body.json" >/dev/null 2>&1; then
      echo "    POST /api/v1/$route through the ingress door ($headers) answered $status, not 403:"
      sed 's/^/      /' "$S/body.json"; exit 1
    fi
  done
done
status="$(door GET "$DOOR" /api/v1/repository '' -H "Host: $EXT_HOST")"
[ "$status" = 200 ] || { echo "    a read through the ingress answered $status"; sed 's/^/      /' "$S/body.json"; exit 1; }
status="$(door GET "$DOOR" /api/v1/repository '' -H "Host: evil.example.invalid")"
[ "$status" = 403 ] || { echo "    a host outside the ingress answered $status"; sed 's/^/      /' "$S/body.json"; exit 1; }
status="$(door GET "$DOOR" /api/v1/repository '' -H "Host: other.example.invalid" -H "X-Forwarded-Host: $EXT_HOST")"
[ "$status" = 403 ] || { echo "    a forwarded host excused a foreign Host: $status"; sed 's/^/      /' "$S/body.json"; exit 1; }
status="$(door POST "$LISTEN" /api/v1/plan/transition '{}' -H 'X-Forwarded-For: 100.92.246.32')"
[ "$status" = 403 ] || { echo "    a proxied write to the listen port answered $status, not 403"; exit 1; }
status="$(door POST "$LISTEN" /api/v1/plan/transition '{}')"
[ "$status" != 403 ] || { echo "    a loopback write to the listen port was refused as remote"; exit 1; }
exit 0
