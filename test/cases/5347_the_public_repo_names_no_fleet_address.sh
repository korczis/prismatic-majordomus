# majordomus-covers: none
# The gate that refuses a tree naming an address of the owner's private fleet.
#
# This repository is public, and the owner's NDA rule is that no private address
# is ever published, in any form (project.no-fleet-address). The mesh declaration once listed
# every machine by its LAN and tailnet address, and the same values spread into the docs, the
# knowledge base, the issues and the mesh/offload code's examples — and from the doc-comment
# examples into the generated registry and OpenAPI projections. The fix removed them and left
# this gate so they cannot return.
#
# What must hold is that the gate is wired into core-check, that this repository passes it,
# and — the part worth a test — that it fails on each shape it refuses: a committed tailnet
# host, a private LAN host, a committed MagicDNS name, and a word on the out-of-tree denylist.
# Two files still carry an address a running machine reads; the gate names them on every run
# and refuses a count that grows, or that falls without the list following. A gate that cannot
# fail is decoration, so each is shown failing against a repository that carries the fault.
#
# Every address below is assembled at run time and none is a real fleet address: this file is
# committed, so a literal fleet value here would be the leak the gate exists to catch.
. "$ROOT/test/lib.sh"

GATE="$ROOT/scripts/ci/no-fleet-addresses"

# ---------------------------------------------------------------- wired, and passing here
expect_grep 'scripts/ci/no-fleet-addresses' "$ROOT/scripts/ci/core-check"
expect_exit 0 "$GATE" "$ROOT"

# ---------------------------------------------------------------- a fixture repository
R="$T/repo"; mkdir -p "$R/.ai/repo/mesh" "$R/docs"
git -C "$R" init -q
git -C "$R" config user.email t@example.com
git -C "$R" config user.name Test
commit_fixture() {
  git -C "$R" add -A
  git -C "$R" -c core.hooksPath=/dev/null commit -qm "${1:-fixture}"
}

# a clean declaration, not at the pending file's path: empty endpoints, keys by node id
cat > "$R/.ai/repo/mesh/mesh.yaml" <<'YAML'
rendezvous:
  endpoints: []
trust:
  allow:
    - 946e8aa593fe16c58d5eb43493338810896cd10bc6bdd44ffa8e9bfebd37ca1f  # node 641bdb94
YAML
printf 'The hub example answers at %s:8791 (a documentation address).\n' "100.64.0.9" > "$R/docs/mesh.md"
commit_fixture clean
expect_exit 0 "$GATE" "$R"

# ------------------------------------------------- it fails on a committed tailnet host
# second octet 66: inside 65..=126, so a fleet address, and not the owner's own
tailnet="100.66.$(( RANDOM % 200 + 1 )).$(( RANDOM % 200 + 1 ))"
printf 'The hub answers at %s:8791.\n' "$tailnet" > "$R/docs/mesh.md"
commit_fixture "tailnet host"
expect_exit 1 "$GATE" "$R"

printf 'The hub example answers at %s:8791 (a documentation address).\n' "100.64.0.9" > "$R/docs/mesh.md"
commit_fixture "tailnet reworded to the documentation block"
expect_exit 0 "$GATE" "$R"

# ------------------------------------------------- and on a committed MagicDNS name
# assembled so the committed case file holds no literal MagicDNS suffix
magicdns="host.tailnet.$(printf 'ts').$(printf 'net')"   # a <host>.<tailnet>.ts.net name
printf 'Reach it at %s.\n' "$magicdns" > "$R/docs/mesh.md"
commit_fixture "magicdns name"
expect_exit 1 "$GATE" "$R"

printf 'Reach it at %s.\n' "host.tailnet.ts.example" > "$R/docs/mesh.md"
commit_fixture "magicdns reworded to a placeholder suffix"
expect_exit 0 "$GATE" "$R"

# ------------------------------------------------- and on a private LAN host, both spellings
# the third octet is outside the example subnets and made up here; it is not the owner's own
printf 'The NAS answers at %s.\n' "192.168.$(( RANDOM % 20 + 210 )).5" > "$R/docs/mesh.md"
commit_fixture "lan host"
expect_exit 1 "$GATE" "$R"
expect_grep '^docs/mesh.md:1  \(private-lan-host\)$'
! printf '%s' "$LAST_OUT" | grep -qE '192\.168\.2[0-9][0-9]' \
  || { echo "    the gate repeated the address it refused"; exit 1; }
printf 'let nas = Ipv4Addr::new(192, 168, %d, 5);\n' $(( RANDOM % 20 + 210 )) > "$R/docs/mesh.md"
commit_fixture "lan octets"
expect_exit 1 "$GATE" "$R"
printf 'The NAS answers at 192.168.0.5, or 192.168.1.5.\n' > "$R/docs/mesh.md"
commit_fixture "lan reworded to the example subnets"
expect_exit 0 "$GATE" "$R"

# ------------------------------------------------- a pending file: named, and only ever fewer
P=apps/majordomus-cli/assets/mesh-cache-provider/policy.json
mkdir -p "$R/$(dirname "$P")"
one="100.66.0.$(( RANDOM % 200 + 1 ))"
printf '{\n  "a": "%s"\n}\n' "$one" > "$R/$P"
commit_fixture "the pending count"
expect_exit 0 "$GATE" "$R"
expect_grep "^pending: $P still names a fleet address on 1 line"
printf '{\n  "a": "%s",\n  "b": "%s"\n}\n' "$one" "$one" > "$R/$P"
commit_fixture "one more than pending"
expect_exit 1 "$GATE" "$R"
printf '{\n  "a": "100.64.0.9"\n}\n' > "$R/$P"
commit_fixture "clean, and still listed as pending"
expect_exit 1 "$GATE" "$R"
git -C "$R" rm -q "$P"
commit_fixture "no pending file"

# ------------------------------------- it fails on a tailnet host written as octets in code
# Ipv4Addr::new(a, b, c, d) never spells the dotted form, so the dotted pattern alone missed
# a real tailnet address in a test of src/mesh/firewall.rs; the octets shape refuses it too.
printf 'let hub = Ipv4Addr::new(100, 66, %d, %d);\n' $(( RANDOM % 200 + 1 )) $(( RANDOM % 200 + 1 )) > "$R/docs/mesh.md"
commit_fixture "tailnet octets"
expect_exit 1 "$GATE" "$R"

printf 'let hub = Ipv4Addr::new(100, 64, 0, 9);\n' > "$R/docs/mesh.md"
commit_fixture "octets reworded to the documentation block"
expect_exit 0 "$GATE" "$R"

# ------------------------------------------------- and on a word from the out-of-tree denylist
# The owner-specific values (a home LAN subnet, the real tailnet domain, a machine name) are
# never committed, not even as a gate pattern; they are refused from a denylist kept outside
# the repository, which MAJORDOMUS_NDA_DENYLIST names.
# a clearly-fabricated stand-in for a private host name; never a real fleet value
private_word="fixturehost-$(printf 'nowhere')-lan"
printf '# the owner-specific denylist, kept outside the repository\n%s\n' "$private_word" > "$T/denylist.txt"
printf 'The machine %s advertised its hub.\n' "$private_word" > "$R/docs/mesh.md"
commit_fixture "a private word, with no denylist in force"
# without the denylist the committed generic patterns do not know the word: clean
expect_exit 0 "$GATE" "$R"
# with the denylist the gate refuses it
MAJORDOMUS_NDA_DENYLIST="$T/denylist.txt" expect_exit 1 "$GATE" "$R"

printf 'The machine host-a advertised its hub.\n' > "$R/docs/mesh.md"
commit_fixture "the private word removed"
MAJORDOMUS_NDA_DENYLIST="$T/denylist.txt" expect_exit 0 "$GATE" "$R"
