# majordomus-timeout: 240
# majordomus-covers: capability:mesh.status
# A hosted hub keeps one key from a secret, advertises its URL, and shows the mesh only to
# those it trusts (I3826, ADR 0220 decisions 2 to 5).
#
# A hosted dyno's disk is gone at every boot: a server that minted its node key there would be
# a new, untrusted node after each restart. So a hub started with `--node-seed-env VAR` takes
# its key from that secret alone, and `--advertise URL` makes it advertise the public URL
# instead of the platform's internal interface addresses. What this case holds, through real
# servers on loopback:
#
#   1. two servers started with the same seed are the same node, across a restart;
#   2. with the variable named but unset, the mesh stays off and says which variable, and no
#      key is written to the state directory;
#   3. the advertised endpoint is the URL given, not an interface address;
#   4. the seed itself appears in no log and no answer.
#
# An advertised endpoint treats even loopback as a proxy (I5155). Check the local
# seed diagnostics on a non-advertised server. For the hosted server, assert that
# the private endpoint is closed and inspect its signed announcement at a trusted
# rendezvous in the fixture. The advertised address must never be dialled.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
command -v jq >/dev/null 2>&1 || skip "no jq"
command -v curl >/dev/null 2>&1 || skip "no curl"
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE

SEED="$(printf '5e' ; printf '%062d' 7)"   # 64 hex characters, a fixture key
R="$T/repo"; mkdir -p "$R"
(
  cd "$R" || exit 1
  git init -q .
  git config user.email t@example.com
  git config user.name t
  "$MJ" init >/dev/null
  "$MJ" update >/dev/null
  git add -- .ai .gitignore AGENTS.md CLAUDE.md GEMINI.md && git commit -qm base
) || { echo "    the fixture repository could not be made"; exit 1; }

# Replace the declaration that init installs. With two, the server can read the other one.
# The declaration lists the seed's own public key, so the hub's mesh opens (deny_unknown).
declare_mesh() { # allowed-key
  mkdir -p "$R/.ai/repo/mesh"
  printf 'schema: mesh/v1\nkind: mesh-declaration\nid: mesh\nenabled: true\nmulticast:\n  enabled: false\ntailscale:\n  enabled: false\nbroadcast:\n  mode: disabled\ncooperation:\n  enabled: false\ntrust:\n  policy: deny_unknown\n  allow:\n    - "%s"\n' "$1" > "$R/.ai/repo/mesh/mesh.yaml"
  git -C "$R" add -- .ai/repo/mesh/mesh.yaml
  git -C "$R" commit -qm "the mesh"
}

PIDS=""
cleanup() { for p in $PIDS; do kill "$p" 2>/dev/null || true; done; wait 2>/dev/null || true; }
trap cleanup EXIT
# serve NAME STATE CHECKOUT [server options]
serve() {
  local name="$1" state="$2" checkout="$3"; shift 3
  rm -f "$checkout/.ai/local/state/mcp/server.json"
  (
    cd "$checkout" || exit 1
    unset HUB_SEED
    if [ "$name" != unset ]; then export HUB_SEED="$SEED"; fi
    export XDG_STATE_HOME="$state" MAJORDOMUS_SELF_UPDATE=off
    exec "$RB" serve --host 127.0.0.1 --port 0 --idle 0 --discovery filesystem \
      --node-seed-env HUB_SEED "$@" </dev/null >"$T/$name.log" 2>&1
  ) &
  PIDS="$PIDS $!"
  local i=0
  while [ $i -lt 120 ]; do
    URL="$(jq -r '.url // empty' "$checkout/.ai/local/state/mcp/server.json" 2>/dev/null || true)"
    [ -n "$URL" ] && curl -fsS --max-time 2 "$URL/api/v1/live" >/dev/null 2>&1 && return 0
    sleep 0.5; i=$((i + 1))
  done
  echo "    the $name server did not answer"; exit 1
}
# a stopped server's status is the signal's, never the case's (the runner runs `bash -eu`)
stop_last() {
  local p="${PIDS##* }"
  kill "$p" 2>/dev/null || true
  wait "$p" 2>/dev/null || true
  PIDS="${PIDS% *}"
}
status() { curl -fsS --max-time 10 "$URL/api/v1/mesh"; }
# a key no seed here has; letters keep YAML from reading it as a number
PLACEHOLDER="$(printf 'ab%.0s' $(seq 32))"

# ---------------------------------------------------------------- 2. no secret, no mesh, no key
declare_mesh "$PLACEHOLDER"
serve unset "$T/state-unset" "$R"
unset_status="$(status)"
printf '%s' "$unset_status" | jq -e '(.active // false) == false' >/dev/null \
  || { echo "    the mesh opened without its seed"; exit 1; }
printf '%s' "$unset_status" | grep -q 'HUB_SEED is not set' \
  || { echo "    the closed mesh does not name the variable it needs"; exit 1; }
[ ! -e "$T/state-unset/majordomus/node.json" ] \
  || { echo "    a hosted hub without its secret minted a key of its own"; exit 1; }
stop_last

# ---------------------------------------------------------------- 1. one seed, one node, every boot
# the seed's public key: an unlisted seeded hub stays closed and names the key it would need
serve probe "$T/state-probe" "$R"
probe="$(status)"
SEED_PUB="$(printf '%s' "$probe" | jq -r '.reason // empty' | grep -oE '[0-9a-f]{64}' | head -n 1 || true)"
stop_last
[ -n "$SEED_PUB" ] || { echo "    the unlisted seeded hub does not name its key"; exit 1; }
declare_mesh "$SEED_PUB"
serve first "$T/state-a" "$R"
st="$(status)"
first="$(printf '%s' "$st" | jq -r '.identity.node_id // empty')"
stop_last
serve second "$T/state-b" "$R"
st2="$(status)"
second="$(printf '%s' "$st2" | jq -r '.identity.node_id // empty')"
[ -n "$first" ] && [ "$first" = "$second" ] \
  || { echo "    one seed gave nodes '$first' and '$second'"; exit 1; }
printf '%s' "$st2" | jq -e --arg pk "$SEED_PUB" '.identity.public_key == $pk' >/dev/null \
  || { echo "    the hub's key is not the seed's"; exit 1; }
[ ! -e "$T/state-a/majordomus/node.json" ] && [ ! -e "$T/state-b/majordomus/node.json" ] \
  || { echo "    the seeded key was written to the state directory"; exit 1; }

# ---------------------------------------------------------------- 3. the advertised endpoint
printf '%s' "$st2" | jq -e '(.active // false) == true' >/dev/null \
  || { echo "    the seeded hub's mesh is not open though its key is listed"; exit 1; }

# A separate runtime registers with the local observer. The record's presence
# proves that the hosted runtime actually opened its mesh with the expected key.
observer="$URL"
hosted="$T/hosted"
git clone -q --local "$R" "$hosted"
mesh=.ai/repo/mesh/mesh.yaml
printf 'rendezvous:\n  endpoints:\n    - %s\n  interval_seconds: 1\n' "$observer" >> "$hosted/$mesh"
git -C "$hosted" add -- "$mesh"
git -C "$hosted" -c user.name=t -c user.email=t@example.com commit -qm "local rendezvous"
# A signed mesh advertisement carries an explicit numeric port (protocol::parse).
serve hosted "$T/state-hosted" "$hosted" --advertise https://hub.example:443
code="$(curl -sS --max-time 10 -o "$T/refusal" -w '%{http_code}' "$URL/api/v1/mesh")"
[ "$code" = 401 ] || { echo "    advertised hub returned $code for private status"; exit 1; }
[ ! -e "$T/state-hosted/majordomus/node.json" ] \
  || { echo "    the hosted hub persisted its seed"; exit 1; }
observed() {
  curl -fsS --max-time 5 "$observer/api/v1/mesh/nodes" > "$T/observed" &&
    jq -e --arg node "$first" --arg key "$SEED_PUB" '
      any(.nodes[]; .node_id == $node and .public_key == $key and
          .presence == "present" and .trust.state == "trusted" and
          .endpoints == ["https://hub.example:443"])
    ' "$T/observed" >/dev/null
}
i=0
until observed; do
  i=$((i + 1))
  [ "$i" -lt 60 ] || { echo "    the expected trusted hub announcement is missing"; exit 1; }
  sleep 0.5
done
stop_last
stop_last

# ---------------------------------------------------------------- 4. the secret stays secret
for f in "$T"/*.log "$T/refusal" "$T/observed"; do
  case "$(cat "$f")" in *"$SEED"*) echo "    the seed appeared in fixture output"; exit 1 ;; esac
done
for answer in "$unset_status" "$probe" "$st" "$st2"; do
  case "$answer" in *"$SEED"*) echo "    the seed appears in a status answer"; exit 1 ;; esac
done
echo "    one seed is one node across restarts, an unset secret closes the mesh, the URL is advertised, and the seed is never printed"
