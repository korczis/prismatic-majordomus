# majordomus-covers: usecase
# A scenario whose tool and use case are unchanged is read from its cache the second time
# (I0832). The cache shipped first never engaged: mj_uc_tool_key compared "$MJ_LIB_DIR" with
# "$MJ_ROOT/lib" as strings, bin/majordomus spells the first "<bin>/../lib", so no key was ever
# computed and every scenario ran again, while `generate-site-data --check` still passed with
# zero cache entries. A proof that passes on zero entries cannot tell a working cache from an
# absent one, so this case fails on zero reuse.
#
# The cache's own functions run against a fixture shaped like the tool's source tree (a crate
# manifest, lib/, bin/, committed), with MJ_LIB_DIR spelled the way bin/majordomus spells it
# and the scenario runner stubbed, so no scenario executes:
#
#   1  the key is computed; two runs of one use case execute it once, leave one entry, and
#      the second evidence is byte-identical to the first
#   2  the tool's tree carrying an uncommitted change computes no key, and both runs execute
#   3  the string comparison the first version made computes no key: the mutant is caught
#
# The store is one per clone, under git's common directory, and shared by every worktree
# (I2867, evidence shared_scenario_cache_case):
#
#   4  a linked worktree at the same tool reads the entry the primary checkout wrote, runs
#      nothing, and its evidence is byte-identical; nothing lands in the checkout's local half
#   5  two tools derived alternately keep both entries: neither write evicts the other
#   6  an entry nothing read or wrote for MJ_UC_CACHE_DAYS days is swept when an entry is
#      written, and a hit refreshes its entry's age so it survives the sweep
#   7  no MAJORDOMUS_BIN computes no key and the scenario runs
. "$ROOT/test/lib.sh"

R="$T/repo"
mkdir -p "$R/apps/majordomus-cli" "$R/lib" "$R/bin"
printf '[package]\nname = "fixture"\n' > "$R/apps/majordomus-cli/Cargo.toml"
printf 'tool\n' > "$R/lib/tool.sh"
git -C "$R" init -q && git -C "$R" add -A \
  && git -C "$R" -c user.email=case@example.invalid -c user.name=case commit -qm fixture \
  || { echo "    could not build the fixture tree"; exit 1; }
printf 'executable bytes\n' > "$T/bin.fixture"
printf 'use case\n' > "$T/demo.md"
S="$(git -C "$R" rev-parse --path-format=absolute --git-common-dir)/majordomus/cache/use-cases"
entries() { local n=0 f; for f in "$S"/*.json; do [ -f "$f" ] && n=$((n + 1)); done; echo "$n"; }

drive() {   # drive <usecase.sh to load> <cache dir>: prints "key=<0|1> calls=<n> entries=<n> same=<yes|no>"
  ( set -eu
    lib="$1" dir="$2"   # sourcing may reset the positional parameters
    MJ_LIB_DIR="$ROOT/lib"
    # shellcheck source=../../lib/common.sh
    . "$ROOT/lib/common.sh"
    # shellcheck disable=SC1090
    . "$lib"
    # shellcheck disable=SC2034  # these globals are read by the sourced lib/usecase.sh
    { MJ_ROOT="$R"; MJ_LIB_DIR="$R/bin/../lib"
      MJ_UC_DIR="$R/.ai/repo/use-cases"; MJ_AI_LOCAL_DIR="$dir"; }
    MAJORDOMUS_BIN="$T/bin.fixture"; export MAJORDOMUS_BIN
    calls=0
    mj_uc_run_one() { calls=$((calls + 1)); printf '{"evidence":"run %s"}\n' "$calls" > "$2"; }
    mj_uc_v() { printf 'demo'; }
    # shellcheck disable=SC2034  # read by mj_uc_tool_key in the sourced lib/usecase.sh
    MJ_UC_FILE_1="$T/demo.md"
    MJ_UC_TOOL_KEY="$(mj_uc_tool_key)"
    mkdir -p "$dir"; rm -rf "$S"
    mj_uc_run_cached 1 "$dir/one.json" 0
    mj_uc_run_cached 1 "$dir/two.json" 0
    n="$(entries)"
    printf 'key=%s calls=%s entries=%s same=%s\n' "$([ -n "$MJ_UC_TOOL_KEY" ] && echo 1 || echo 0)" \
      "$calls" "$n" "$(cmp -s "$dir/one.json" "$dir/two.json" && echo yes || echo no)" )
}

# ---------------------------------------------------------------- 1. reused
got="$(drive "$ROOT/lib/usecase.sh" "$T/local1")" || { echo "    the cache functions failed: $got"; exit 1; }
[ "$got" = "key=1 calls=1 entries=1 same=yes" ] \
  || { echo "    a repeated scenario was not read from its cache: $got"; exit 1; }

# ---------------------------------------------------------------- 2. a dirty tool is not keyed
printf 'changed\n' >> "$R/lib/tool.sh"
got="$(drive "$ROOT/lib/usecase.sh" "$T/local2")" || { echo "    the cache functions failed: $got"; exit 1; }
[ "$got" = "key=0 calls=2 entries=0 same=no" ] \
  || { echo "    a tool with an uncommitted change was keyed: $got"; exit 1; }
git -C "$R" checkout -q -- lib/tool.sh

# ---------------------------------------------------------------- 3. the string comparison
mutant="$T/usecase.mutant.sh"
sed 's|"$(cd "$MJ_LIB_DIR" 2>/dev/null \&\& pwd -P)" = "$(cd "$MJ_ROOT/lib" \&\& pwd -P)"|"$MJ_LIB_DIR" = "$MJ_ROOT/lib"|' \
  "$ROOT/lib/usecase.sh" > "$mutant"
cmp -s "$mutant" "$ROOT/lib/usecase.sh" \
  && { echo "    lib/usecase.sh no longer resolves the lib dirs where this case can mutate it"; exit 1; }
got="$(drive "$mutant" "$T/local3")" || { echo "    the mutant failed to load: $got"; exit 1; }
[ "$got" = "key=0 calls=2 entries=0 same=no" ] \
  || { echo "    the string comparison was not caught: $got"; exit 1; }

# ---------------------------------------------------------------- the shared store (I2867)
once() {   # once <tool root> <executable> <evidence file>: prints how many scenarios ran, or nokey
  ( set -eu
    root="$1" bin="$2" out="$3"
    MJ_LIB_DIR="$ROOT/lib"
    # shellcheck source=../../lib/common.sh
    . "$ROOT/lib/common.sh"
    # shellcheck source=../../lib/usecase.sh
    . "$ROOT/lib/usecase.sh"
    # shellcheck disable=SC2034  # these globals are read by the sourced lib/usecase.sh
    { MJ_ROOT="$root"; MJ_LIB_DIR="$root/bin/../lib"
      MJ_UC_DIR="$root/.ai/repo/use-cases"; MJ_AI_LOCAL_DIR="$T/local"; MJ_UC_FILE_1="$T/demo.md"; }
    if [ -n "$bin" ]; then MAJORDOMUS_BIN="$bin"; export MAJORDOMUS_BIN; else unset MAJORDOMUS_BIN; fi
    calls=0
    mj_uc_run_one() { calls=$((calls + 1)); printf '{"evidence":"run by %s"}\n' "$(basename "${MAJORDOMUS_BIN:-none}")" > "$2"; }
    mj_uc_v() { printf 'demo'; }
    MJ_UC_TOOL_KEY="$(mj_uc_tool_key)"
    mj_uc_run_cached 1 "$out" 0
    if [ -n "$MJ_UC_TOOL_KEY" ]; then echo "$calls"; else echo "nokey $calls"; fi )
}
rm -rf "$S"
WT="$T/wt2"
git -C "$R" worktree add -q "$WT" >/dev/null 2>&1 || { echo "    could not add a linked worktree to the fixture"; exit 1; }
mkdir -p "$WT/bin"   # git keeps no empty directory, and MJ_LIB_DIR is spelled through bin/
printf 'other executable\n' > "$T/bin2.fixture"

# ---------------------------------------------------------------- 4. another worktree reads it
[ "$(once "$R" "$T/bin.fixture" "$T/p.json")" = 1 ] || { echo "    the primary checkout did not run the scenario once"; exit 1; }
[ "$(entries)" = 1 ] || { echo "    the store under git's common directory holds $(entries) entries, not 1"; exit 1; }
got="$(once "$WT" "$T/bin.fixture" "$T/w.json")"
[ "$got" = 0 ] || { echo "    a linked worktree at the same tool ran the scenario again ($got run(s))"; exit 1; }
cmp -s "$T/p.json" "$T/w.json" || { echo "    the worktree's evidence differs from the entry the primary wrote"; exit 1; }
[ ! -e "$T/local/cache" ] || { echo "    an entry landed in the checkout's local half: $(ls -R "$T/local/cache")"; exit 1; }

# ---------------------------------------------------------------- 5. no eviction
[ "$(once "$WT" "$T/bin2.fixture" "$T/b.json")" = 1 ] || { echo "    another tool did not run its scenario"; exit 1; }
[ "$(entries)" = 2 ] || { echo "    two tools left $(entries) entries, not 2: a write evicted the other key"; exit 1; }
[ "$(once "$R" "$T/bin.fixture" "$T/p2.json")" = 0 ] || { echo "    the first tool's entry was evicted by the second's write"; exit 1; }
[ "$(once "$WT" "$T/bin2.fixture" "$T/b2.json")" = 0 ] || { echo "    the second tool's entry was evicted"; exit 1; }

# ---------------------------------------------------------------- 6. the age sweep
for f in "$S"/*.json; do touch -t 202001010000 "$f"; done
[ "$(once "$R" "$T/bin.fixture" "$T/p3.json")" = 0 ] || { echo "    an aged entry was not read"; exit 1; }
printf 'third executable\n' > "$T/bin3.fixture"
[ "$(once "$R" "$T/bin3.fixture" "$T/c.json")" = 1 ] || { echo "    a third tool did not run its scenario"; exit 1; }
[ "$(entries)" = 2 ] || { echo "    the sweep left $(entries) entries, not 2 (the one read and the one written)"; exit 1; }
[ "$(once "$R" "$T/bin.fixture" "$T/p4.json")" = 0 ] || { echo "    the entry a hit refreshed was swept"; exit 1; }
[ "$(once "$WT" "$T/bin2.fixture" "$T/b3.json")" = 1 ] || { echo "    the entry nothing read for the window survived the sweep"; exit 1; }

# ---------------------------------------------------------------- 7. no executable, no key
[ "$(once "$R" "" "$T/n.json")" = "nokey 1" ] || { echo "    a run without MAJORDOMUS_BIN was keyed or not run"; exit 1; }

# ---------------------------------------------------------------- 8. no clone, no store
# a key handed in from outside, over a tree git does not know: the scenario runs, nothing is kept
mkdir -p "$T/nogit"
got="$( ( set -eu
  # shellcheck disable=SC2034  # read by the sourced lib/common.sh
  MJ_LIB_DIR="$ROOT/lib"
  # shellcheck source=../../lib/common.sh
  . "$ROOT/lib/common.sh"
  # shellcheck source=../../lib/usecase.sh
  . "$ROOT/lib/usecase.sh"
  # shellcheck disable=SC2034  # read by the sourced lib/usecase.sh
  { MJ_ROOT="$T/nogit"; MJ_UC_TOOL_KEY=handed-in; }
  export GIT_CEILING_DIRECTORIES="$T"   # $T is a repository itself; $T/nogit must not find it
  calls=0
  mj_uc_run_one() { calls=$((calls + 1)); printf '{}\n' > "$2"; }
  mj_uc_run_cached 1 "$T/nogit/e.json" 0
  echo "$calls $(mj_uc_cache_dir)" ) )"
[ "$got" = "1 " ] || { echo "    outside a clone the store was used or the scenario not run: '$got'"; exit 1; }

echo "    a repeated scenario is read from its cache; a dirty tool and a string-compared lib dir are not; every worktree of a clone shares one store that no key's write evicts and an age bounds"
