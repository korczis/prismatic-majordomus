# majordomus-timeout: 300
# The mesh is on in this repository, with least privilege, and it works as declared.
#
# The tool's default is off: the skeleton a new repository starts from ships no declaration
# (claim mesh-off-by-default; step 1 holds the skeleton to that). This repository
# decided otherwise and committed .ai/repo/mesh/majordomus.yaml enabled. What this case holds:
#
#   1. the committed declaration, as the executable reads it: enabled, multicast on the local
#      segment only (TTL 1), no broadcast, rendezvous hubs only at private or tailnet
#      addresses, no seed, cooperation at its defaults, trust `deny_unknown` with an
#      allowlist of public keys and nothing wider;
#   2. the mesh self-check holds over this repository on a machine with no identity yet;
#   3. a machine whose key is not on the allowlist keeps the mesh closed (no announcement, no
#      dial) and says which key to list; listed, two runtimes of one repository on it — two
#      worktrees, one node key, this repository's everyday shape — run from that
#      declaration, observe each other and link;
#   4. a runtime of the same repository under another key (another machine that nobody
#      listed) stays closed too: it dials nobody, so nobody has anything to refuse;
#   5. `mesh doctor` tells an unlisted machine its key is not listed, and how to list it.
#
# Offline and bounded: the fixture runtimes take the committed declaration and change only
# its transport — multicast off, and the declared hubs replaced by a loopback rendezvous
# endpoint (and, for the stranger, a seed) — so nothing is sent to the declared group, which
# a developer's own servers listen on, nothing is sent to the owner's hubs, and nothing
# depends on a network interface. The multicast path itself is proved by the crate's suite
# and test/mesh-lab/run. Every identity lives under $T.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share"
DECL="$ROOT/.ai/repo/mesh/majordomus.yaml"

PIDS=""
trap 'for p in $PIDS; do kill "$p" 2>/dev/null || true; done' EXIT

# poll N CMD... — run CMD every 0.2s until it succeeds, at most N tries.
poll() {
  local n="$1" i=0; shift
  while [ "$i" -lt "$n" ]; do
    "$@" >/dev/null 2>&1 && return 0
    i=$((i + 1)); sleep 0.2
  done
  printf '    gave up waiting for: %s\n' "$*"
  return 1
}

# ---------------------------------------------------------------- 1. the committed declaration
expect_file "$DECL"
# This repository's fleet is not the tool's default: the declaration the skeleton ships (ADR
# 0137) lists no key and names no endpoint, so a new repository inherits nobody's trust and
# dials nobody's hub — it stays closed until one of its own machines is enrolled.
skeleton_mesh="$ROOT/share/skeleton/ai/repo/mesh/mesh.yaml"
expect_file "$skeleton_mesh"
grep -q '^  allow: \[\]$' "$skeleton_mesh" && grep -q '^  policy: deny_unknown$' "$skeleton_mesh" \
  || { echo "    the skeleton's mesh declaration trusts somebody, or not by deny_unknown:"; cat "$skeleton_mesh"; exit 1; }
! grep -qE 'https?://|^rendezvous:|seeds:' "$skeleton_mesh" \
  || { echo "    the skeleton's mesh declaration names an endpoint a new repository would dial:"; cat "$skeleton_mesh"; exit 1; }
EMPTY="$T/no-identity"; mkdir -p "$EMPTY"
# The self-check runs in this process, under the state directory given here: `mesh doctor`
# would ask a server serving $ROOT, whose identity is the machine's and not the fixture's
# (its runtime verdict is case 494's subject). `run` executes the capability in-process.
( cd "$ROOT" && XDG_STATE_HOME="$EMPTY" "$RB" run mesh.doctor --format json ) \
  > "$T/doctor.run.json" 2> "$T/doctor.err" || { cat "$T/doctor.err"; exit 1; }
jq '.output' "$T/doctor.run.json" > "$T/doctor.json"
decl="$(jq -r '.checks[] | select(.check == "declaration") | .detail' "$T/doctor.json")"
case "$decl" in
  "majordomus: enabled=true, multicast=true, broadcast=false, rendezvous endpoints="*", trust=deny_unknown ("*" allowed key(s)), cooperation=true (heartbeat 5s, expiry 30s, 0 seed(s))") ;;
  *) echo "    the committed declaration is not the reviewed one (enabled, local multicast, no broadcast,"
     echo "    no seed, deny_unknown, cooperation at its defaults); the executable reads:"
     echo "    $decl"; exit 1 ;;
esac
allowed="$(printf '%s' "$decl" | sed -n 's/.*trust=deny_unknown (\([0-9]*\) allowed.*/\1/p')"
[ "${allowed:-0}" -ge 1 ] || { echo "    the declaration trusts no key: deny_unknown with an empty allowlist lists no machine"; exit 1; }
# The rest as the executable's index reads the committed object, comments stripped: the TTL,
# which the self-check does not print, the hubs and the allowlist.
( cd "$ROOT" && "$RB" run objects.get --input '{"uri":"majordomus://mesh-declaration/majordomus"}' --format json ) \
  > "$T/object.json" 2> "$T/object.err" || { cat "$T/object.err"; exit 1; }
jq -e '.output.metadata.enabled == true' "$T/object.json" >/dev/null \
  || { echo "    the index does not read the committed declaration as enabled:"; jq '.output' "$T/object.json"; exit 1; }
ttl="$(jq -r '.output.metadata.multicast.ttl // "absent"' "$T/object.json")"
[ "$ttl" = 1 ] || { echo "    multicast.ttl is '$ttl', not 1: announcements would leave the local segment"; exit 1; }
# A hub is reached over TLS, or it is on the owner's private network or tailnet (ADR 0220):
# an `https://` endpoint may be public; a cleartext one is RFC 1918 or the 100.64.0.0/10
# range an overlay hands out, never a public address.
public_hubs="$(jq -r '.output.metadata.rendezvous.endpoints // [] | .[]
  | select(test("^https://[A-Za-z0-9.-]+(:[0-9]+)?/?$") | not)
  | select(test("^http://(10\\.|192\\.168\\.|172\\.(1[6-9]|2[0-9]|3[01])\\.|100\\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7])\\.)[0-9.]+:[0-9]+$") | not)' "$T/object.json")"
[ -z "$public_hubs" ] || { echo "    a rendezvous hub is neither https nor on a private network or an overlay: $public_hubs"; exit 1; }
# a revoked key never returns: the hosted hub's key was exposed with its unauthenticated public
# surface on 2026-12-12 (the-hosted-hub-was-exposed-and-its-key-revoked), and neither the key
# nor the URL it served may come back; a hosted hub returns with a new key only
for revoked in 99ccc36201fe4e1d039faabe5b8674a88af639ceeaa78bc4198d830a5a78ff3e; do
  ! jq -e --arg k "$revoked" '.output.metadata.trust.allow // [] | index($k)' "$T/object.json" >/dev/null \
    || { echo "    the revoked key $revoked is back in trust.allow"; exit 1; }
done
! jq -e '.output.metadata.rendezvous.endpoints // [] | index("https://prismatic-majordomus.gigalixirapp.com")' "$T/object.json" >/dev/null \
  || { echo "    the revoked hosted hub is back in rendezvous.endpoints"; exit 1; }
# and the filter refuses what it must: a public cleartext hub, and an https URL with a path
for bad in http://203.0.113.5:8791 'https://hub.example/x' 'https://user@hub.example'; do
  printf '{"e":["%s"]}' "$bad" | jq -e '.e[] | select(test("^https://[A-Za-z0-9.-]+(:[0-9]+)?/?$") | not)
    | select(test("^http://(10\\.|192\\.168\\.|172\\.(1[6-9]|2[0-9]|3[01])\\.|100\\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7])\\.)[0-9.]+:[0-9]+$") | not)' >/dev/null \
    || { echo "    the hub filter admits $bad"; exit 1; }
done
# every allowlisted entry is a public key: 64 hex characters, never anything longer
bad_keys="$(jq -r '.output.metadata.trust.allow // [] | .[] | select(test("^[0-9a-f]{64}$") | not)' "$T/object.json")"
[ -z "$bad_keys" ] || { echo "    trust.allow holds something other than a public key: $bad_keys"; exit 1; }

# ---------------------------------------------------------------- 2. mesh doctor holds
jq -e '.ok == true' "$T/doctor.json" >/dev/null \
  || { echo "    mesh doctor does not hold over this repository:"; jq -r '.checks[] | select(.ok | not) | "    \(.check): \(.detail)"' "$T/doctor.json"; exit 1; }
[ -e "$EMPTY/majordomus/node.json" ] && { echo "    the self-check created an identity; it must only read"; exit 1; }

# ---------------------------------------------------------------- 3. two worktrees, one key
# The committed declaration with its transport made loopback-only: multicast off, and the
# declared hubs (the endpoint items and their comments) replaced by one loopback endpoint or
# none. Every other line is carried over as committed — trust, allowlist and cooperation
# included — and the number of lines changed is checked, so a reshaped declaration fails here
# rather than leaking a fixture's announcements onto the declared group or to a hub.
derive_declaration() { # out want-changes [rendezvous-url [seed-url [listed-key]]]
  awk -v rv="${3:-}" -v seed="${4:-}" -v key="${5:-}" '
    /^[a-z]/ { s = $1 }
    hubs && /^    / { next }
    { hubs = 0 }
    s == "trust:" && /^  allow:/ && key != "" { print; print "    - \"" key "\""; n++; next }
    s == "multicast:" && /^  enabled:/ { print "  enabled: false"; n++; next }
    # the tailnet stays quiet: a fixture on a machine that runs Tailscale would register with
    # the real hubs of the fleet and meet its siblings there
    /^trust:/ && !tailnet { print "tailscale:"; print "  enabled: false"; tailnet = 1; n++ }
    s == "rendezvous:" && /^  endpoints:/ {
      if (rv != "") { print "  endpoints:"; print "    - " rv } else print "  endpoints: []"
      hubs = 1; n++; next
    }
    s == "cooperation:" && seed != "" && !seeded { print; print "  seeds:"; print "    - " seed; seeded = 1; n++; next }
    { print }
    END {
      if (seed != "" && !seeded) { print "cooperation:"; print "  seeds:"; print "    - " seed; n++ }
      printf "%d\n", n > "/dev/stderr"
    }' "$DECL" > "$1" 2> "$T/changes"
  [ "$(cat "$T/changes")" = "$2" ] \
    || { echo "    the committed declaration no longer has the shape this case derives its fixture from ($(cat "$T/changes") of $2 transport line(s) changed)"; return 1; }
  local away
  away="$(grep -E '^ *- *http://' "$1" | grep -v -E '^ *- *http://127\.0\.0\.1:[0-9]+$' || true)"
  [ -z "$away" ] || { echo "    the fixture declaration still names an address beyond loopback: $away"; return 1; }
}

R="$T/repo"
mkdir -p "$R"
(
  cd "$R" || exit 1
  git init -q .
  git config user.email t@example.com
  git config user.name t
  "$MJ" init >/dev/null
  "$MJ" update >/dev/null
  git add -A && git commit -qm base
) || { echo "    the fixture repository could not be made"; exit 1; }
mkdir -p "$R/.ai/repo/mesh"
derive_declaration "$R/.ai/repo/mesh/majordomus.yaml" 3 || exit 1
git -C "$R" add .ai/repo/mesh/majordomus.yaml
git -C "$R" commit -qm "the committed mesh declaration, loopback-only"
B="$T/wt-b"; C="$T/wt-c"
git -C "$R" worktree add -q --detach "$B"
git -C "$R" worktree add -q --detach "$C"

MACHINE="$T/state-machine"; STRANGER="$T/state-stranger"
mkdir -p "$MACHINE" "$STRANGER"

serve() { # checkout state
  ( cd "$1" && XDG_STATE_HOME="$2" exec "$RB" serve --port 0 --idle 0 --discovery filesystem </dev/null >"$1.serve.log" 2>&1 ) &
  PIDS="$PIDS $!"
}
url_of() { jq -r '.url // empty' "$1/.ai/local/state/mcp/server.json" 2>/dev/null; }
has_url() { [ -n "$(url_of "$1")" ]; }
mj() { local cwd="$1" state="$2"; shift 2; ( cd "$cwd" && XDG_STATE_HOME="$state" "$RB" "$@" 2>/dev/null ); }
runtime_of() { mj "$1" "$2" mesh peers --format json | jq -r '.runtime // empty'; }

# Unlisted first: the server creates the machine's identity and keeps the mesh closed, naming
# the key; then the key is listed and the server restarted.
serve "$R" "$MACHINE"
poll 300 has_url "$R" || { cat "$R.serve.log"; exit 1; }
KEY="$(mj "$R" "$MACHINE" mesh identity --format json | jq -r '.identity.public_key // empty')"
[ "${#KEY}" = 64 ] || { echo "    the server created no identity: '$KEY'"; exit 1; }
expect_exit 0 mj "$R" "$MACHINE" mesh status --format json
jq -e --arg key "$KEY" '.active == false and (.reason | startswith("closed: ") and contains($key))' <<<"$LAST_OUT" >/dev/null \
  || { echo "    an unlisted machine's mesh is not closed with its key named:"; echo "$LAST_OUT"; exit 1; }
mj "$R" "$MACHINE" serve stop >/dev/null || true
poll 100 sh -c "! [ -s '$R/.ai/local/state/mcp/server.json' ]" || true
derive_declaration "$R/.ai/repo/mesh/majordomus.yaml" 4 "" "" "$KEY" || exit 1
git -C "$R" commit -qam "this machine's key is listed"
serve "$R" "$MACHINE"
poll 300 has_url "$R" || { cat "$R.serve.log"; exit 1; }
URL_A="$(url_of "$R")"
derive_declaration "$B/.ai/repo/mesh/majordomus.yaml" 4 "$URL_A" "" "$KEY" || exit 1
serve "$B" "$MACHINE"
poll 300 has_url "$B" || { cat "$B.serve.log"; exit 1; }

expect_exit 0 mj "$R" "$MACHINE" mesh status
expect_grep '^mesh +active'
expect_exit 0 mj "$B" "$MACHINE" mesh status
expect_grep '^mesh +active'

RT_A="$(runtime_of "$R" "$MACHINE")"; RT_B="$(runtime_of "$B" "$MACHINE")"
[ -n "$RT_A" ] && [ -n "$RT_B" ] || { echo "    a runtime has no cooperation identity: A='$RT_A' B='$RT_B'"; cat "$R.serve.log" "$B.serve.log"; exit 1; }
[ "${RT_A%%-*}" = "${RT_B%%-*}" ] || { echo "    two worktrees of one machine are two nodes: $RT_A $RT_B"; exit 1; }
[ "$RT_A" != "$RT_B" ] || { echo "    two worktrees are one runtime: $RT_A"; exit 1; }

# each observes the other: one registry record, present, the other's runtime
observes() { # checkout runtime-id
  mj "$1" "$MACHINE" mesh nodes --format json \
    | jq -e --arg rt "${2#*-}" '[.nodes[] | select(.runtime == $rt and .presence == "present")] | length == 1'
}
poll 300 observes "$R" "$RT_B" || { echo "    A never observed B"; cat "$R.serve.log"; exit 1; }
poll 300 observes "$B" "$RT_A" || { echo "    B never observed A"; cat "$B.serve.log"; exit 1; }
# The fixture's key is listed now, and the registry says why B is trusted: the allowlist.
expect_exit 0 mj "$R" "$MACHINE" mesh nodes --format json
jq -e --arg rt "${RT_B#*-}" '.nodes[] | select(.runtime == $rt) | .trust.state == "trusted"' <<<"$LAST_OUT" >/dev/null \
  || { echo "    a listed key was not labelled trusted by discovery:"; echo "$LAST_OUT"; exit 1; }

# and they link
linked() { # checkout peer-runtime-id
  mj "$1" "$MACHINE" mesh peers --format json \
    | jq -e --arg rt "$2" '[.machines[].runtimes[] | select(.runtime == $rt and .link.state == "connected")] | length == 1'
}
poll 300 linked "$R" "$RT_B" || { echo "    A never linked B:"; mj "$R" "$MACHINE" mesh peers; cat "$R.serve.log"; exit 1; }
poll 300 linked "$B" "$RT_A" || { echo "    B never linked A:"; mj "$B" "$MACHINE" mesh peers; exit 1; }
expect_exit 0 mj "$R" "$MACHINE" mesh verify
expect_grep 'cooperation verified'
expect_exit 0 mj "$B" "$MACHINE" mesh verify
expect_grep 'cooperation verified'

# ---------------------------------------------------------------- 4. another machine, unlisted
# Its declaration names A as hub and seed, the same as a contributor's clone naming the
# repository's hubs; its own key is listed nowhere, so it stays closed and dials neither.
derive_declaration "$C/.ai/repo/mesh/majordomus.yaml" 4 "$URL_A" "$URL_A" || exit 1
serve "$C" "$STRANGER"
poll 300 has_url "$C" || { cat "$C.serve.log"; exit 1; }
expect_exit 0 mj "$C" "$STRANGER" mesh status --format json
jq -e '.active == false and (.reason | startswith("closed: ")) and ((.providers // []) | length == 0)' <<<"$LAST_OUT" >/dev/null \
  || { echo "    an unlisted machine opened its mesh:"; echo "$LAST_OUT"; cat "$C.serve.log"; exit 1; }
# A heard nothing from it in several of the stranger's rendezvous rounds: no registration,
# no hello, so neither an observed node nor a refusal
sleep 4
expect_exit 0 mj "$R" "$MACHINE" mesh peers --format json
jq -e '[.refused[]? | select(.refusal.code == "untrusted")] | length == 0' <<<"$LAST_OUT" >/dev/null \
  || { echo "    the closed stranger dialed A:"; echo "$LAST_OUT"; exit 1; }
expect_exit 0 mj "$R" "$MACHINE" mesh nodes --format json
jq -e '[.nodes[] | select(.runtime != "'"${RT_A#*-}"'" and .runtime != "'"${RT_B#*-}"'")] | length == 0' <<<"$LAST_OUT" >/dev/null \
  || { echo "    A observed a runtime of the closed stranger:"; echo "$LAST_OUT"; exit 1; }

# ---------------------------------------------------------------- 5. an unlisted machine is told
# The fixture machine now has an identity, which is on no allowlist; the self-check over this
# repository names the key and the remedy instead of passing silently.
( cd "$ROOT" && XDG_STATE_HOME="$MACHINE" "$RB" run mesh.doctor --format json ) \
  > "$T/doctor-unlisted.run.json" 2>/dev/null || { echo "    mesh doctor failed to answer"; exit 1; }
jq '.output' "$T/doctor-unlisted.run.json" > "$T/doctor-unlisted.json"
jq -e '.ok == false and ([.checks[] | select(.check == "trust" and (.ok | not) and (.remediation | test("trust.allow")))] | length == 1)' \
  "$T/doctor-unlisted.json" >/dev/null \
  || { echo "    mesh doctor did not tell an unlisted machine so:"; cat "$T/doctor-unlisted.json"; exit 1; }
# ---------------------------------------------------------------- 5. enrol, as a client calls it
# `init` seeds a closed declaration (I2412): enabled, deny_unknown, nobody listed. The one step
# that opens it for a machine is `mesh enrol`, and an MCP client reaches it as the
# majordomus_mesh_enrol tool: the first call lists this machine's key, a second changes nothing.
E="$T/enrol"; ESTATE="$T/enrol-state"; mkdir -p "$E" "$ESTATE"
(
  cd "$E" || exit 1
  git init -q .
  git config user.email t@example.com
  git config user.name t
  "$MJ" init >/dev/null
  git add -A && git commit -qm base
) || { echo "    the enrol fixture could not be made"; exit 1; }
enrol() { # -> the tool's typed answer on stdout
  { printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case491","version":"0"}}}\n'
    printf '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
    printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"majordomus_mesh_enrol","arguments":{}}}\n'
  } | XDG_STATE_HOME="$ESTATE" MAJORDOMUS_SHARE="$ROOT/share" "$RB" mcp --standalone --repo "$E" 2>"$T/enrol.err" \
    | sed -n 2p | jq -e '.result.structuredContent'
}
first="$(enrol)" || { echo "    majordomus_mesh_enrol returned no typed answer:"; sed 's/^/    | /' "$T/enrol.err" | head -5; exit 1; }
key="$(printf '%s' "$first" | jq -r '.key')"
printf '%s' "$first" | jq -e '.added == true and (.key | length) == 64' >/dev/null \
  || { echo "    the first enrol did not add a key: $first"; exit 1; }
grep -qF "$key" "$E/$(printf '%s' "$first" | jq -r '.path')" \
  || { echo "    the declaration does not list the enrolled key"; exit 1; }
second="$(enrol)" || { echo "    a second majordomus_mesh_enrol returned no typed answer"; exit 1; }
printf '%s' "$second" | jq -e --arg k "$key" '.added == false and .key == $k' >/dev/null \
  || { echo "    a second enrol changed something: $second"; exit 1; }
echo "    majordomus_mesh_enrol lists this machine's key once, and a second call changes nothing"

echo "    ok: the declaration is on with deny_unknown; an unlisted machine stays closed, a listed one's worktrees link"
