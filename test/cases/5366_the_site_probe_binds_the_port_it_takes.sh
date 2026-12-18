# majordomus-covers: none
# The site probe takes a port it can bind, not one lsof does not name (I5298).
#
# lsof sees only the sockets of the user it runs as. On lundra the mesh hubs of another user
# listen on 8791-8793, so the runner's user was told 8791 was free, the probe's http.server
# failed to bind behind a /dev/null, and on 2026-12-18 site-probe-shard (6) of #3701 measured
# the hub instead: "local server did not serve /index.html (answered 404)".
#
# What is proved, with a fake lsof on PATH that names nothing (as another user's socket looks):
#   - neither port picker of scripts/site-probe asks lsof any more;
#   - probe_port skips a port another process listens on and answers the next free one;
#   - the picker it replaced would have answered the held port, so the case discriminates.
. "$ROOT/test/lib.sh"

PROBE="$ROOT/scripts/site-probe"
command -v python3 >/dev/null 2>&1 || { echo "    skip: python3 is not available"; exit 0; }
if grep -nE 'lsof -ti' "$PROBE"; then echo "    site-probe still picks its port by asking lsof"; exit 1; fi
[ "$(grep -c 'PORT="$(probe_port)"' "$PROBE")" = 2 ] \
  || { echo "    both the self-check and the run must take their port from probe_port"; exit 1; }
[ "$(grep -c '^ *probe_server_alive$' "$PROBE")" = 2 ] \
  || { echo "    both servers must be checked alive after they start"; exit 1; }

T="$(mktemp -d "${TMPDIR:-/tmp}/mj-test.XXXXXX")"
HOLD=""
trap '[ -n "$HOLD" ] && kill "$HOLD" 2>/dev/null; rm -rf "$T"' EXIT
mkdir -p "$T/fake"
printf '#!/bin/sh\nexit 1\n' > "$T/fake/lsof"; chmod +x "$T/fake/lsof"
sed -n '/^probe_port() {/,/^}/p' "$PROBE" > "$T/probe_port.sh"
[ -s "$T/probe_port.sh" ] || { echo "    site-probe defines no probe_port"; exit 1; }

pick() { env PATH="$T/fake:$PATH" bash -c '. "$1"; probe_port' sh "$T/probe_port.sh"; }
FIRST="$(pick)" || { echo "    no port of 8791-8796 is free on this host; nothing to prove"; exit 0; }

# Hold the port the picker would take, the way a hub holds 8791: listening on every interface.
python3 -c 'import socket, sys, time
s = socket.socket()
s.bind(("", int(sys.argv[1])))
s.listen(1)
open(sys.argv[2], "w").close()
time.sleep(120)' "$FIRST" "$T/held" & HOLD=$!
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -f "$T/held" ] && break; sleep 0.2; done
[ -f "$T/held" ] || { echo "    could not hold port $FIRST for the case"; exit 1; }

NEXT="$(pick)" || NEXT=""
[ -n "$NEXT" ] && [ "$NEXT" != "$FIRST" ] \
  || { echo "    probe_port answered '$NEXT' while $FIRST is held"; exit 1; }

# The picker it replaced: with an lsof that cannot see the holder, it takes the held port.
OLD="$(env PATH="$T/fake:$PATH" bash -c 'for c in 8791 8792 8793 8794 8795 8796; do
  lsof -ti ":$c" >/dev/null 2>&1 || { echo "$c"; break; }; done')"
[ "$OLD" = 8791 ] || { echo "    the lsof picker under a blind lsof should answer 8791, answered '$OLD'"; exit 1; }

echo "    ok: port $FIRST held, probe_port answered $NEXT; the lsof picker would have taken $OLD"
