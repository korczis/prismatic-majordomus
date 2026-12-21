# claim: derived-data-current
# An executable a checkout built at the path cargo gives it names its own commit: that
# checkout's HEAD, when it is not older than its sources and its crate holds nothing
# uncommitted or untracked (I5076). scripts/derive then borrows it over a merge of the same
# crate without MAJORDOMUS_BIN_COMMIT, instead of building in its place.
#
# On 2026-12-05 two sessions borrowed a deploy checkout's debug build through MAJORDOMUS_BIN
# to derive records-only merges below the disk floor. Without MAJORDOMUS_BIN_COMMIT the
# derive read the commit as unknown, printed one line, and ran cargo build at 30 GiB free.
# mj_rust_sibling already inferred a worktree's commit by this test; mj_rust_built_commit now
# asks it of any executable at <checkout>/apps/majordomus-cli/target/<profile>/majordomus.
#
# The fixture is case 4627's: a disposable repository with a copy of scripts/derive and its
# libraries, stub stages, a stub cargo that counts builds, and HEAD a merge of two crate
# changes. The executable sits in a clone of that repository:
#
#   1  the clone at HEAD, clean, the executable newer than its sources: borrowed, nothing built
#   2  the clone's crate has an uncommitted change: not borrowed, built once
#   3  the clone's crate has an untracked file: not borrowed, built once
#   4  a source touched after the executable: not borrowed, built once
#   5  the clone at the first side of the merge: its HEAD is named, the crate differs, built
#   6  an explicit MAJORDOMUS_BIN_COMMIT still wins over the inference
. "$ROOT/test/lib.sh"

fail() { printf '    %s\n' "$*"; exit 1; }
STUB="$(mktemp -d "${TMPDIR:-/tmp}/mj-5059-stub.XXXXXX")"
trap 'rm -rf "$STUB"' EXIT

mkdir -p scripts lib docs apps/majordomus-cli/src "$STUB/bin"
cp "$ROOT/scripts/derive" scripts/derive
cp "$ROOT/lib/machine_lock.sh" "$ROOT/lib/rust_bin.sh" lib/
printf '#!/bin/sh\nexit 0\n' > scripts/rules-package
printf '#!/bin/sh\nexit 0\n' > scripts/generate-site-data
printf '#!/bin/sh\nexit 0\n' > scripts/gitattributes
printf '[package]\nname = "fixture"\nversion = "0.1.0"\n' > apps/majordomus-cli/Cargo.toml
printf 'pub fn base() {}\n' > apps/majordomus-cli/src/lib.rs
printf 'target/\n' > .gitignore
echo seed > docs/seed.md
# a build: what cargo leaves, and what says it ran
cat > "$STUB/built" <<EOF
#!/bin/sh
echo built >> "$STUB/exe.log"
exit 0
EOF
cat > "$STUB/bin/cargo" <<EOF
#!/bin/sh
case " \$* " in *" build "*)
  echo build >> "$STUB/cargo.log"
  mkdir -p "\$CARGO_TARGET_DIR/debug" && cp "$STUB/built" "\$CARGO_TARGET_DIR/debug/majordomus" ;;
esac
exit 0
EOF
chmod +x "$STUB/built" "$STUB/bin/cargo" scripts/*
PATH="$STUB/bin:$PATH"; export PATH
export CARGO_TARGET_DIR="$STUB/target"
export MAJORDOMUS_DERIVE_LOCK="$STUB/machine/.derive.lock"
export MAJORDOMUS_DERIVE_PRIORITY="$STUB/machine/.derive.priority"
export MAJORDOMUS_DERIVE_TIMINGS=""
# the disk floor, the builder count and the sweeps are other cases' subjects
export MAJORDOMUS_MIN_FREE_MB=0 MAJORDOMUS_MAX_BUILDERS=0 MAJORDOMUS_RECLAIM_BELOW_MB=0
export MAJORDOMUS_INCREMENTAL_IDLE_MIN=0 MAJORDOMUS_PRIVATE_BUILD_IDLE_MIN=0
unset MAJORDOMUS_BIN_COMMIT
git add . && git commit -qm "a crate and a derive"
base="$(git rev-parse --abbrev-ref HEAD)"
D="$T/scripts/derive"

# two crate changes on two branches, merged: the derive judges the generation of what it borrows
git checkout -q -b two
printf 'pub fn two() {}\n' > apps/majordomus-cli/src/two.rs && git add . && git commit -qm "two"
git checkout -q "$base"
printf 'pub fn base() {}\npub fn one() {}\n' > apps/majordomus-cli/src/lib.rs
git add . && git commit -qm "one"
one="$(git rev-parse HEAD)"
git merge -q --no-ff -m "merge two" two
merge="$(git rev-parse HEAD)"

CO="$STUB/checkout"
EXE="$CO/apps/majordomus-cli/target/debug/majordomus"
# a fresh clone at <rev> holding its own build at the path cargo gives it
checkout() {
  rm -rf "$CO" && git clone -q "$T" "$CO" && git -C "$CO" checkout -q --detach "$1" || return 1
  mkdir -p "$(dirname "$EXE")"
  printf '#!/bin/sh\necho borrowed >> "%s/exe.log"\nexit 0\n' "$STUB" > "$EXE" && chmod +x "$EXE"
}
derive() { rm -f "$STUB/cargo.log" "$STUB/exe.log"; MAJORDOMUS_BIN="$EXE" "$D"; }
builds() { [ -f "$STUB/cargo.log" ] && grep -c . "$STUB/cargo.log" || echo 0; }
ran() { [ -f "$STUB/exe.log" ] && LC_ALL=C sort -u "$STUB/exe.log" | tr '\n' ' ' || true; }

# the function itself, before the derive asks it
checkout "$merge" || fail "the fixture could not clone"
. "$T/lib/rust_bin.sh"
[ "$(mj_rust_built_commit "$EXE")" = "$merge" ] \
  || fail "a clean checkout's build did not name the checkout's HEAD (got: $(mj_rust_built_commit "$EXE"))"
[ "$(MAJORDOMUS_BIN="$EXE" mj_rust_built_commit "$EXE")" = "$merge" ] \
  || fail "naming the build in MAJORDOMUS_BIN hid its checkout's HEAD"

# ---------------------------------------------------------------- 1. a clean checkout at HEAD
expect_exit 0 derive || exit 1
expect_no_grep 'not borrowing' || exit 1
[ "$(builds)" = 0 ] || fail "a checkout's own build of this generation was rebuilt (builds: $(builds))"
[ "$(ran)" = "borrowed " ] || fail "the checkout's build did not run (ran: $(ran))"

# ---------------------------------------------------------------- 2. an uncommitted crate change
printf '// edited\n' >> "$CO/apps/majordomus-cli/src/lib.rs" && touch -t 200001010000 "$CO/apps/majordomus-cli/src/lib.rs"
expect_exit 0 derive || exit 1
expect_grep 'not borrowing .*\(the commit it was built from is unknown' || exit 1
[ "$(builds)" = 1 ] || fail "a build over an uncommitted crate change was borrowed (builds: $(builds))"
[ "$(ran)" = "built " ] || fail "the derive ran the refused executable (ran: $(ran))"

# ---------------------------------------------------------------- 3. an untracked crate file
checkout "$merge" || fail "the fixture could not clone"
printf 'pub fn stray() {}\n' > "$CO/apps/majordomus-cli/src/stray.rs" && touch -t 200001010000 "$CO/apps/majordomus-cli/src/stray.rs"
expect_exit 0 derive || exit 1
expect_grep 'not borrowing .*\(the commit it was built from is unknown' || exit 1
[ "$(builds)" = 1 ] || fail "a build beside an untracked crate file was borrowed (builds: $(builds))"

# ---------------------------------------------------------------- 4. older than its sources
checkout "$merge" || fail "the fixture could not clone"
touch -t 200001010000 "$EXE" && touch "$CO/apps/majordomus-cli/src/lib.rs"
expect_exit 0 derive || exit 1
expect_grep 'not borrowing .*\(the commit it was built from is unknown' || exit 1
[ "$(builds)" = 1 ] || fail "a build older than its sources was borrowed (builds: $(builds))"

# ---------------------------------------------------------------- 5. a checkout of the other side
checkout "$one" || fail "the fixture could not clone"
expect_exit 0 derive || exit 1
expect_grep "the crate differs from $(printf '%.11s' "$one")" || exit 1
[ "$(builds)" = 1 ] || fail "a build of the merge's first side was borrowed over the merged crate"

# ---------------------------------------------------------------- 6. MAJORDOMUS_BIN_COMMIT wins
checkout "$merge" || fail "the fixture could not clone"
MAJORDOMUS_BIN_COMMIT="$one" expect_exit 0 derive || exit 1
expect_grep "the crate differs from $(printf '%.11s' "$one")" || exit 1
[ "$(builds)" = 1 ] || fail "the inference overrode an explicit MAJORDOMUS_BIN_COMMIT"
exit 0
