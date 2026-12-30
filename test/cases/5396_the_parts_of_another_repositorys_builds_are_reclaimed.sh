# majordomus-covers: none
# `scripts/reap-orphans --parts <repo>`: incremental state and coverage builds are reclaimed from
# the linked worktrees of any cargo repository, and nothing else is (I5413).
#
# On 2026-12-30 one neighbour repository's worktrees held 48.5GB of build output on a volume with
# 47GB free: 15.1GB of coverage builds, 12.6GB of incremental state. The sweep that exists looked
# only at this repository's own crate. What this case holds is mostly what the new one refuses:
# a worktree somebody works in, the primary checkout, finished executables, dependencies and
# coverage reports, a directory that is not cargo's, one that is a symlink, a report run, and
# everything when liveness cannot be measured.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
MAJORDOMUS_BIN="$RB"; export MAJORDOMUS_BIN
REAPER="$ROOT/scripts/reap-orphans"

FIX="$T/neighbour"; WTS="$T/neighbour-wt"
mkdir -p "$FIX/native/core" "$WTS"
(
  cd "$FIX"
  git init -q . && git config user.email t@example.com && git config user.name Test
  printf '[workspace]\n' > Cargo.toml
  printf '[package]\nname = "core"\nversion = "0.1.0"\n' > native/core/Cargo.toml
  echo target > .gitignore
  git add -A && git commit -qm base
) || { echo "    the fixture repository could not be built"; exit 2; }

mkbuild() { # target
  local p
  mkdir -p "$1/llvm-cov-target/debug/incremental/c" "$1/llvm-cov/html" "$1/notes/incremental"
  printf 'Signature: 8a477f597d28d172789f06886806bc55\n' > "$1/CACHEDIR.TAG"
  for p in debug release wasm32-unknown-unknown/release; do
    mkdir -p "$1/$p/incremental/a-1/s-1" "$1/$p/deps" "$1/$p/.fingerprint"
    echo x > "$1/$p/incremental/a-1/s-1/q.bin"; echo x > "$1/$p/deps/dep.rlib"; echo x > "$1/$p/app"
  done
  echo x > "$1/llvm-cov/html/index.html"; echo x > "$1/notes/incremental/mine"
}
addwt() {
  local gd f
  git -C "$FIX" worktree add -q -b "$1" "$WTS/$1" >/dev/null 2>&1 || return 1
  mkbuild "$WTS/$1/target"; mkbuild "$WTS/$1/native/core/target"
  gd="$(git -C "$WTS/$1" rev-parse --absolute-git-dir)"
  for f in HEAD index logs/HEAD; do [ ! -e "$gd/$f" ] || touch -t 202001010000 "$gd/$f"; done
}
for w in idle dirty live unmarked linked; do
  addwt "$w" || { echo "    could not add the $w worktree"; exit 2; }
done
mkbuild "$FIX/target"
echo draft > "$WTS/dirty/draft.rs"
# unmarked: nothing in either target says cargo wrote it
for t in "$WTS/unmarked/target" "$WTS/unmarked/native/core/target"; do
  rm -rf "$t/CACHEDIR.TAG" "$t/debug/.fingerprint" "$t/release/.fingerprint"
done
# linked: both targets are somebody else's bytes under this worktree's name
mkbuild "$T/elsewhere"
rm -rf "$WTS/linked/target" "$WTS/linked/native/core/target"
ln -s "$T/elsewhere" "$WTS/linked/target"
( cd "$WTS/live" && exec tail -f target/CACHEDIR.TAG ) >/dev/null 2>&1 &
LIVE=$!
# reaching: a triple that is a symlink to the primary checkout's own target
ln -s "$FIX/target" "$WTS/idle/target/shared"
# a worktree whose path and crate directory need care
# its crate directory: a space and two letters outside ASCII, which git quotes
ODD="$(printf '\305\276lu\305\245 x')"
git -C "$FIX" worktree add -q -b spaced "$WTS/a [b] c" >/dev/null 2>&1 || exit 2
( cd "$WTS/a [b] c" && mkdir "$ODD" && cp native/core/Cargo.toml "$ODD/" && git add -A && git commit -qm crate )
mkbuild "$WTS/a [b] c/$ODD/target"
gd="$(git -C "$WTS/a [b] c" rev-parse --absolute-git-dir)"
touch -t 202001010000 "$gd/HEAD" "$gd/index" "$gd/logs/HEAD"
trap 'kill "$LIVE" 2>/dev/null || true' EXIT

run() { rc=0; LAST_OUT="$("$REAPER" "$@" 2>&1)" || rc=$?; }
want() { [ "$rc" = "$1" ] || { echo "    $2 (exit $rc, wanted $1)"; printf '%s\n' "$LAST_OUT" | sed 's/^/      /'; exit 1; }; }
there() { [ -e "$1" ] || { echo "    removed, and it must not be: ${1#"$T"/}"; exit 1; }; }
gone() { [ ! -e "$1" ] || { echo "    still there after a reclaim: ${1#"$T"/}"; exit 1; }; }

# ------------------------------------------------------------- a report changes nothing
run --parts "$FIX"
want 10 "the report did not say there is something to reclaim"
expect_grep 'neighbour-wt/idle .*would reclaim'
expect_grep 'neighbour-wt/live .*keep — somebody is working in it'
expect_no_grep 'neighbour-wt/unmarked'
expect_no_grep 'neighbour-wt/linked'
expect_no_grep 'neighbour  '
# a run named for the parts tables no other subject
expect_no_grep 'PID'
there "$WTS/idle/target/debug/incremental"

# ------------------------------------------------------------- no liveness, no removal
rc=0; LAST_OUT="$(MAJORDOMUS_BIN="$T/absent" "$REAPER" --parts "$FIX" --reclaim 2>&1)" || rc=$?
want 12 "a sweep without a liveness answer did not refuse"
there "$WTS/idle/target/debug/incremental"

# ------------------------------------------------------------- the reclaim
run --parts "$FIX" --reclaim
want 0 "the reclaim failed"
for w in idle dirty; do
  for t in "$WTS/$w/target" "$WTS/$w/native/core/target"; do
    gone "$t/llvm-cov-target"
    for p in debug release wasm32-unknown-unknown/release; do
      gone "$t/$p/incremental"
      there "$t/$p/app"; there "$t/$p/deps/dep.rlib"
    done
    there "$t/llvm-cov/html/index.html"; there "$t/notes/incremental/mine"
  done
done
there "$WTS/dirty/draft.rs"
for t in "$WTS/live/target" "$WTS/unmarked/target" "$FIX/target" "$T/elsewhere"; do
  there "$t/debug/incremental"; there "$t/llvm-cov-target"
done
expect_grep 'build output — reclaimed 3 '
gone "$WTS/a [b] c/$ODD/target/debug/incremental"

# Somebody comes back between the scan and the removal: the second answer decides. And an answer
# that is incomplete then stops the run, which says what it had already done.
mkbuild "$WTS/idle/target"; mkbuild "$WTS/dirty/target"
cat > "$T/fickle" <<STUB
#!/bin/sh
shift 3
n=\$(cat "$T/asked" 2>/dev/null || echo 0); echo \$((n + 1)) > "$T/asked"
if [ "\$n" -gt 0 ] && [ -f "$T/blind" ]; then printf "blind\\tclaims\\n"; exit 10; fi
v=reclaim; [ "\$n" -eq 0 ] || v=keep
for p; do printf "%s\\t%s\\tcame back\\n" "\$v" "\$p"; done
STUB
chmod +x "$T/fickle"
fickle() { rm -f "$T/asked"; rc=0; LAST_OUT="$(MAJORDOMUS_BIN="$T/fickle" "$REAPER" --parts "$FIX" --reclaim 2>&1)" || rc=$?; }
fickle; want 0 "a worktree somebody came back to stopped the sweep"
expect_grep "since the scan: came back"
there "$WTS/idle/target/debug/incremental"
touch "$T/blind"; fickle; want 12 "an incomplete second answer did not stop the sweep"
expect_grep "parts        — stopped partway: 0 worktree"
there "$WTS/idle/target/debug/incremental"
# another repository in the environment, as a git hook leaves it, and one named twice
GIT_DIR="$ROOT/.git" run --parts "$FIX" --parts "$WTS/idle" --reclaim
want 0 "the reclaim followed GIT_DIR or failed"
expect_grep "build output — reclaimed 2 "

# a second report finds nothing left that it may take
run --parts "$FIX"
want 0 "a swept repository was reported as work"

# ------------------------------------------------------------- what is not a repository
mkdir -p "$T/plain"
run --parts "$T/nowhere"; want 12 "a missing directory was swept"
run --parts;              want 12 "--parts without a path was accepted"
GIT_CEILING_DIRECTORIES="$T" run --parts "$T/plain"; want 12 "a directory that is no repository was swept"
