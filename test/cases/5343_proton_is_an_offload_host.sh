# majordomus-covers: none
# proton is the first derive offload host, and the pages that name the hosts agree with the
# declaration (owner's order 2026-12-14: "tohle by strasne offload vsem macbooks + lundra").
#
# On 2026-12-14 the MacBooks sat at or under the 35 GiB builder floor and lundra was 98% full,
# while proton (320fa1cb) had about 700 GB free and the korytnacka NAS mounted. The offload chose
# among lundra, macbook-2 and imac only, so every derive went to a machine that was short of
# disk. This case refuses three things:
#   1. a committed declaration in which proton is missing or not first (a tie goes to the host
#      listed first, so the order decides where an idle fleet derives);
#   2. a free-space minimum under the 35 GiB builder floor, or a proton address that is not
#      the tailnet address the mesh declaration dials it at;
#   3. a hosts sentence in docs/OFFLOAD.md that does not list the declaration's ids in order.
# It reads the declaration as the executable's index reads it, and contacts no host.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq absent"
RB="$(rust_bin)" || rust_bin_exit $?

get() {
  ( cd "$ROOT" && MAJORDOMUS_SHARE="$ROOT/share" "$RB" run objects.get \
      --input "{\"uri\":\"$1\"}" --format json ) > "$T/$2.json" 2> "$T/$2.err" \
    || { echo "    the index does not read $1:"; cat "$T/$2.err"; exit 1; }
}
get majordomus://derive-offload/derive offload
get majordomus://mesh-declaration/majordomus mesh

# ---------------------------------------------------------------- 1. proton, first
ids="$(jq -r '.output.metadata.hosts // [] | map(.id) | join(" ")' "$T/offload.json")"
first="${ids%% *}"
[ "$first" = proton ] \
  || { echo "    the first offload host is '$first', not proton (hosts: $ids)"; exit 1; }

# A host that also runs the CI runners keeps the 35 GiB builder floor (lundra filled at 10).
pmin="$(jq -r '.output.metadata | (.hosts[] | select(.id == "proton") | .min_free_gib) // .min_free_gib // 0' "$T/offload.json")"
[ "${pmin:-0}" -ge 35 ] \
  || { echo "    proton's free-space minimum is ${pmin} GiB, under the 35 GiB builder floor"; exit 1; }

# ---------------------------------------------------------------- 2. at the address the mesh dials
addr="$(jq -r '.output.metadata.hosts[] | select(.id == "proton") | .address' "$T/offload.json")"
host="${addr#*@}"
case "$host" in
  100.*) ;;
  *) echo "    proton's offload address '$addr' is not a tailnet address"; exit 1 ;;
esac
jq -e --arg h "$host" \
  '[.output.metadata.rendezvous.endpoints // [] | .[] | select(test("^https?://" + $h + ":"))] | length >= 1' \
  "$T/mesh.json" >/dev/null \
  || { echo "    proton's offload address $host is not a hub address of the mesh declaration"; exit 1; }

# ---------------------------------------------------------------- 3. the page agrees
said="$(grep -m1 '^The declared hosts, in the order that breaks a tie:' "$ROOT/docs/OFFLOAD.md" \
  | sed 's/^[^:]*: //' | grep -oE '`[a-z0-9-]+`' | tr -d '`' | tr '\n' ' ' | sed 's/ $//')"
[ "$said" = "$ids" ] \
  || { echo "    docs/OFFLOAD.md lists '$said' and the declaration '$ids'"; exit 1; }
