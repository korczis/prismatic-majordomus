# majordomus-covers: none
# A node the mesh lists as trusted and present but cannot link is said so, with why, on every
# surface that names it (I3835, the-mesh-works-out-of-the-box).
#
# On 2026-10-21 `mesh nodes` listed a node as trusted and present while a review request aimed
# at its runtime refused with a bare "not_found: no linked peer": discovery and linking
# disagreed and no surface said why, so the holder of an exclusive claim could not be reached.
#
# Two real servers on this machine, each a node of its own (a seeded identity each), serving
# two repositories declared as one mesh repository. B trusts only itself. A trusts whoever it
# hears (tofu), registers with B as its rendezvous — so B is in A's registry, present and
# trusted — and dials B as a seed, which B refuses as untrusted. What is proved, through the
# HTTP routes and the command line of A's server:
#
#   1. `mesh peers` and `mesh nodes` both name B as present, trusted and unlinked, with the
#      reason (dial_refused: untrusted) and the same words;
#   2. a review request aimed at B's runtime is refused with that reason, naming the runtime
#      and the node, and `mesh peer` answers the same;
#   3. `mesh doctor` reports the unlinked node as a failed `unlinked` check with its remedy;
#   4. B's declaration lists A's key and is committed, B's server retrusts at its next
#      generation with no restart, the link forms, and nothing reports B as unlinked any more.
#
# The crate's own suite proves the judgement's order and the other reasons without a network
# (src/mesh/unlinked.rs, cooperation::tests::a_present_unlinked_node_says_why).
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
command -v curl >/dev/null 2>&1 || skip "curl is not on PATH"
command -v jq >/dev/null 2>&1 || skip "jq is not on PATH"

SEED_A="$(printf 'a1'; printf '%062d' 3835)"
SEED_B="$(printf 'b2'; printf '%062d' 3835)"
PIDS=""
cleanup() { for p in $PIDS; do kill "$p" 2>/dev/null || true; done; for p in $PIDS; do wait "$p" 2>/dev/null || true; done; }
trap cleanup EXIT

# --- two repositories, one mesh repository identity ---------------------------------------
mkrepo() { # dir
  fixture_repo "$1" >/dev/null
  git -C "$1" init -q .
  git -C "$1" config user.email t@example.com
  git -C "$1" config user.name t
  git -C "$1" add -A >/dev/null
  git -C "$1" commit -qm fixture >/dev/null
}
RA="$T/a"; RB_DIR="$T/b"
mkrepo "$RA"; mkrepo "$RB_DIR"

# declare DIR POLICY ALLOW-LINES [SEED-URL]: the declaration, committed on the trunk (the copy
# a server obeys); A's names B as its rendezvous and its seed.
declare_mesh() {
  local dir="$1" policy="$2" allow="$3" seed="${4:-}"
  mkdir -p "$dir/.ai/repo/mesh"
  {
    printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n'
    printf 'multicast:\n  enabled: false\ntailscale:\n  enabled: false\nbroadcast:\n  mode: disabled\n'
    if [ -n "$seed" ]; then
      printf 'rendezvous:\n  endpoints:\n    - %s\n  interval_seconds: 1\n' "$seed"
    fi
    printf 'trust:\n  policy: %s\n' "$policy"
    if [ -n "$allow" ]; then printf '  allow:\n%s' "$allow"; fi
    printf 'cooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 3\n  repository: t3835\n'
    if [ -n "$seed" ]; then printf '  seeds:\n    - %s\n' "$seed"; fi
  } > "$dir/.ai/repo/mesh/majordomus.yaml"
  git -C "$dir" add .ai/repo/mesh/majordomus.yaml
  git -C "$dir" commit -qm "the mesh" >/dev/null
}

# serve DIR SEED-VAR LOG: a server of DIR whose node key is the seed; URL is where it answers.
URL=""
serve() {
  local dir="$1" var="$2" log="$3"
  rm -f "$dir/.ai/local/state/mcp/server.json"
  ( cd "$dir" && exec env MAJORDOMUS_SHARE="$dir/share" XDG_STATE_HOME="$T/state" \
      MAJORDOMUS_SELF_UPDATE=off \
      "$RB" serve --port 0 --idle 3600 --node-seed-env "$var" </dev/null >"$log" 2>&1 ) &
  PIDS="$PIDS $!"
  local i=0
  while [ $i -lt 300 ]; do
    URL="$(jq -r '.url // empty' "$dir/.ai/local/state/mcp/server.json" 2>/dev/null || true)"
    [ -n "$URL" ] && curl -fsS --max-time 2 "$URL/api/v1/live" >/dev/null 2>&1 && return 0
    sleep 0.2; i=$((i + 1))
  done
  echo "    the server of $dir did not answer:"; sed 's/^/      /' "$log"; exit 1
}
stop_last() { local p="${PIDS##* }"; kill "$p" 2>/dev/null || true; wait "$p" 2>/dev/null || true; PIDS="${PIDS% *}"; }
# until JQ URL SECONDS WHAT: poll URL until jq -e accepts its answer
until_ok() {
  local path="$1" expr="$2" seconds="$3" what="$4" i=0 body=""
  while [ $i -lt $(( seconds * 4 )) ]; do
    body="$(curl -fsS --max-time 5 "$path" 2>/dev/null || true)"
    [ -n "$body" ] && jq -e "$expr" >/dev/null 2>&1 <<<"$body" && return 0
    sleep 0.25; i=$((i + 1))
  done
  echo "    never: $what"; echo "    last answer of $path:"; printf '%s\n' "$body" | head -c 4000 | sed 's/^/      /'
  echo "    A's log:"; tail -40 "$T/a.log" | sed 's/^/      /'; echo "    B's log:"; tail -40 "$T/b.log" | sed 's/^/      /'
  exit 1
}
mj() { local cwd="$1"; shift; ( cd "$cwd" && MAJORDOMUS_SHARE="$cwd/share" XDG_STATE_HOME="$T/state" "$RB" "$@" ); }

# --- B: its own key alone ----------------------------------------------------------------
PLACEHOLDER="$(printf 'ab%.0s' $(seq 32))"
declare_mesh "$RB_DIR" deny_unknown "    - $PLACEHOLDER
"
SEED_B="$SEED_B" serve "$RB_DIR" SEED_B "$T/b0.log"
KEY_B="$(curl -fsS "$URL/api/v1/mesh" | jq -r '.reason // empty' | grep -oE '[0-9a-f]{64}' | head -n 1 || true)"
stop_last
[ -n "$KEY_B" ] || { echo "    B's closed mesh does not name its key"; cat "$T/b0.log"; exit 1; }
declare_mesh "$RB_DIR" deny_unknown "    - $KEY_B
"
SEED_B="$SEED_B" serve "$RB_DIR" SEED_B "$T/b.log"
URL_B="$URL"
until_ok "$URL_B/api/v1/mesh" '.active == true' 20 "B's mesh active"
NODE_B="$(curl -fsS "$URL_B/api/v1/mesh" | jq -r '.identity.node_id')"
RUNTIME_B="$(curl -fsS "$URL_B/api/v1/mesh/cooperation" | jq -r '.runtime')"
[ -n "$RUNTIME_B" ] && [ "$RUNTIME_B" != null ] || { echo "    B names no runtime: $(curl -fsS "$URL_B/api/v1/mesh/cooperation")"; exit 1; }

# --- A: trusts on first use, hears B through B, dials B as a seed --------------------------
declare_mesh "$RA" tofu "" "$URL_B"
SEED_A="$SEED_A" serve "$RA" SEED_A "$T/a.log"
URL_A="$URL"
until_ok "$URL_A/api/v1/mesh" '.active == true' 20 "A's mesh active"
KEY_A="$(curl -fsS "$URL_A/api/v1/mesh" | jq -r '.identity.public_key')"

# ---------------------------------------------------------------- 1. both surfaces name B, unlinked, with why
until_ok "$URL_A/api/v1/mesh/peers" \
  ".unlinked[]? | select(.runtime == \"$RUNTIME_B\") | select(.reason == \"dial_refused\")" 30 \
  "A lists B as unlinked with dial_refused"
PEERS="$(curl -fsS "$URL_A/api/v1/mesh/peers")"
jq -e ".unlinked[] | select(.runtime == \"$RUNTIME_B\") | .node == \"$NODE_B\" and .presence == \"present\" and (.trust|tostring|test(\"trusted\")) and (.detail|test(\"untrusted\"))" >/dev/null <<<"$PEERS" \
  || { echo "    the peer tree's unlinked entry does not say present, trusted and untrusted-refused:"; jq '.unlinked' <<<"$PEERS"; exit 1; }
jq -e "[.machines[].runtimes[] | select(.runtime == \"$RUNTIME_B\")] | length == 0" >/dev/null <<<"$PEERS" \
  || { echo "    B must not be a linked runtime yet"; exit 1; }
NODES="$(curl -fsS "$URL_A/api/v1/mesh/nodes")"
jq -e ".nodes[] | select(.node_id == \"$NODE_B\") | .presence == \"present\"" >/dev/null <<<"$NODES" \
  || { echo "    the registry does not list B as present:"; jq '.nodes' <<<"$NODES"; exit 1; }
jq -e ".unlinked[] | select(.runtime == \"$RUNTIME_B\") | .reason == \"dial_refused\"" >/dev/null <<<"$NODES" \
  || { echo "    mesh nodes does not carry the unlinked judgement:"; jq '.unlinked' <<<"$NODES"; exit 1; }
DETAIL_PEERS="$(jq -r ".unlinked[] | select(.runtime == \"$RUNTIME_B\") | .detail" <<<"$PEERS")"
DETAIL_NODES="$(jq -r ".unlinked[] | select(.runtime == \"$RUNTIME_B\") | .detail" <<<"$NODES")"
[ "$DETAIL_PEERS" = "$DETAIL_NODES" ] || { echo "    the two surfaces disagree on why: '$DETAIL_PEERS' vs '$DETAIL_NODES'"; exit 1; }
# and the command line prints both, in the same words
expect_exit 0 mj "$RA" mesh peers
expect_grep "unlinked   [0-9a-f]{8}…-[0-9a-f]{16} .* present, trusted — dial_refused: .*untrusted"
expect_exit 0 mj "$RA" mesh nodes
expect_grep "$NODE_B-[0-9a-f]{16} .* trusted .* present .* UNLINKED dial_refused: .*untrusted"

# ---------------------------------------------------------------- 2. a request aimed at B is refused with the reason
expect_exit 10 mj "$RA" mesh review request --session s3835 --reviewer "$RUNTIME_B" feature/x
expect_grep "not_found"
expect_grep "$RUNTIME_B"
expect_grep "node $NODE_B"
expect_grep "present and trusted but unlinked — dial_refused: .*untrusted"
PEER="$(curl -fsS "$URL_A/api/v1/mesh/peer?runtime=$RUNTIME_B")"
jq -e '.found == false and (.reason|test("present and trusted but unlinked — dial_refused"))' >/dev/null <<<"$PEER" \
  || { echo "    mesh peer does not answer with the reason:"; printf '%s\n' "$PEER"; exit 1; }

# ---------------------------------------------------------------- 3. the doctor reports it as a finding
DOCTOR="$(curl -fsS "$URL_A/api/v1/mesh/doctor")"
jq -e ".checks[] | select(.check == \"unlinked\") | .ok == false and (.detail|test(\"$RUNTIME_B\")) and (.detail|test(\"dial_refused\")) and (.remediation|test(\"trust.allow\"))" >/dev/null <<<"$DOCTOR" \
  || { echo "    the doctor's unlinked check does not fail naming B and its remedy:"; jq '.checks[] | select(.check == "unlinked")' <<<"$DOCTOR"; exit 1; }
expect_exit 10 mj "$RA" mesh doctor
expect_grep "FAIL  unlinked"

# ---------------------------------------------------------------- 4. B trusts A: the link forms, nothing reports it, no restart
declare_mesh "$RB_DIR" deny_unknown "    - $KEY_B
    - $KEY_A
"
# the next request B answers reads the new generation of its repository and retrusts
curl -fsS "$URL_B/api/v1/mesh" >/dev/null
until_ok "$URL_A/api/v1/mesh/peers" \
  "([.machines[].runtimes[] | select(.runtime == \"$RUNTIME_B\") | select(.link.state == \"connected\")] | length == 1) and ([.unlinked[]? | select(.runtime == \"$RUNTIME_B\")] | length == 0)" 60 \
  "A links B and stops reporting it unlinked"
NODES="$(curl -fsS "$URL_A/api/v1/mesh/nodes")"
jq -e ".linked | index(\"$RUNTIME_B\") != null" >/dev/null <<<"$NODES" || { echo "    mesh nodes does not list B as linked:"; jq '{linked, unlinked}' <<<"$NODES"; exit 1; }
jq -e "[.unlinked[]? | select(.runtime == \"$RUNTIME_B\")] | length == 0" >/dev/null <<<"$NODES" || { echo "    mesh nodes still reports B unlinked"; exit 1; }
DOCTOR="$(curl -fsS "$URL_A/api/v1/mesh/doctor")"
jq -e '.checks[] | select(.check == "unlinked") | .ok == true' >/dev/null <<<"$DOCTOR" \
  || { echo "    the doctor's unlinked check still fails:"; jq '.checks[] | select(.check == "unlinked")' <<<"$DOCTOR"; exit 1; }
expect_exit 0 mj "$RA" mesh review request --session s3835 --reviewer "$RUNTIME_B" feature/x
expect_grep "written"
# the same pid served throughout: no restart happened on either side
for log in a b; do
  n="$(grep -c "listening on" "$T/$log.log" || true)"
  [ "$n" = 1 ] || { echo "    the $log server listened $n times: it restarted"; exit 1; }
done
