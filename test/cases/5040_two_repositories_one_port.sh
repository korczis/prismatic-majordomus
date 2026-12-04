# majordomus-covers: none
# Two repositories of one machine and one port (I5040). On 2026-12-04 two repositories of
# one Mac both held 8741 — every repository's primary checkout asked for it, one bound every
# interface and the other loopback, and macOS let them — so a third repository's `serve
# ensure` said ready while its clients reached a server that was not theirs.
#
# What it proves: a primary checkout whose policy declares no port derives one of its own,
# different from another repository's; a policy's `server.port` is the port it asks for;
# when another repository's server answers on that port, `serve status` names that
# repository under `foreign` with the fix, `serve ensure` starts this checkout's server on
# another port and reports ready only for it, and `majordomus doctor` reports the port as a
# WARN with the fix.
#
# The first server is started with `--port 0`: the default port belongs to whatever is
# already serving this machine, and a case may never take it.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
command -v jq >/dev/null 2>&1 || skip "jq not installed"

mkdir -p "$T/x" "$T/y"; X="$(cd "$T/x" && pwd -P)"; Y="$(cd "$T/y" && pwd -P)"
for r in "$X" "$Y"; do
  git -C "$r" init -q .
  git -C "$r" config user.email t@example.com
  git -C "$r" config user.name t
  ( cd "$r" && "$MJ" init >/dev/null )
  git -C "$r" add -A >/dev/null && git -C "$r" commit -qm base >/dev/null
done
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
MAJORDOMUS_LOG=warn; export MAJORDOMUS_LOG
trap '"$RB" serve stop --repo "$X" >/dev/null 2>&1 || true; "$RB" serve stop --repo "$Y" >/dev/null 2>&1 || true' EXIT

mj() { local cwd="$1"; shift; ( cd "$cwd" && "$RB" "$@" ); }

# ---------------------------------------------------------------- 1. two repositories derive two ports
px="$(mj "$X" serve status --checkouts this --format json | jq -r '.desired.port')"
py="$(mj "$Y" serve status --checkouts this --format json | jq -r '.desired.port')"
[ -n "$px" ] && [ "$px" != "$py" ] || { echo "    two repositories derive one port: $px / $py"; exit 1; }
[ "$px" -ge 9741 ] && [ "$px" -le 10739 ] || { echo "    a primary checkout derived $px, outside 9741-10739"; exit 1; }

# ---------------------------------------------------------------- 2. X serves; Y declares X's port
mj "$X" serve ensure --port 0 --idle 60 --wait 40 --format json > "$T/x.json" 2>&1 \
  || { echo "    serve ensure in X did not converge:"; cat "$T/x.json"; exit 1; }
taken="$(jq -r '.url' "$T/x.json" | sed 's/.*://')"
printf 'server:\n  port: %s\n' "$taken" >> "$Y/.ai/repo/policy.yaml"
mj "$Y" serve status --checkouts this --format json > "$T/y.json"
jq -e --argjson p "$taken" '.desired.port == $p' "$T/y.json" >/dev/null \
  || { echo "    the declared port is not the one Y asks for:"; cat "$T/y.json"; exit 1; }
jq -e --argjson p "$taken" '.foreign.port == $p and .foreign.shadowed == false
  and .foreign.occupant.kind == "majordomus" and .foreign.occupant.repository == "x"' "$T/y.json" >/dev/null \
  || { echo "    Y's status does not name X's server on its port:"; cat "$T/y.json"; exit 1; }
expect_exit 0 mj "$Y" serve status --checkouts this
expect_grep '^foreign    .*repository `x`'
expect_grep 'fix: .*server\.port'

# ---------------------------------------------------------------- 3. ensure in Y: its own server, elsewhere
mj "$Y" serve ensure --idle 60 --wait 40 --format json > "$T/ye.json" 2>&1 \
  || { echo "    serve ensure in Y did not converge:"; cat "$T/ye.json"; exit 1; }
jq -e --arg p ":$taken" '.standing == "ready" and (.url | endswith($p) | not)' "$T/ye.json" >/dev/null \
  || { echo "    Y's ensure reported ready on X's port:"; cat "$T/ye.json"; exit 1; }
mj "$Y" serve status --checkouts this --format json > "$T/y2.json"
jq -e '.standing == "ready" and (has("foreign") | not)' "$T/y2.json" >/dev/null \
  || { echo "    Y's own server is not ready, or a foreign occupant is still reported:"; cat "$T/y2.json"; exit 1; }
expect_exit 0 mj "$Y" serve stop

# ---------------------------------------------------------------- 4. doctor names it
( cd "$Y" && "$MJ" doctor ) > "$T/doctor.out" 2>&1 || true
grep -q '^WARN server *port — .*repository `x`' "$T/doctor.out" \
  || { echo "    doctor does not name X's server on Y's port:"; grep -i 'server' "$T/doctor.out"; exit 1; }
grep -q 'server\.port' "$T/doctor.out" || { echo "    doctor gives no fix"; exit 1; }
