# majordomus-covers: none
# Entering a repository must say when what it is about to show you is not current.
#
# The regression: every surface a person sees here — the banner, the `just` bridge, the
# completion, the shared MCP server — is a projection of one executable. When that file
# went missing (a peer reclaiming disk from an over-full volume took the build output with
# it) all of them stopped at once, and when it was merely old, all of them answered with
# code that was no longer in the tree. Neither state said so, and both read from the outside
# as features that had been deleted. Hours went into looking for the deletion.
#
# So: a missing executable names what is unavailable, not only that it is missing; an old
# one says the output is the previous build. Both are one line on standard error and both
# exit 0, because `.envrc` runs this on every `cd` and a non-zero exit there makes direnv
# report that the whole environment failed. Nothing here builds: a shell prompt is not the
# place to start a compiler. The staleness question itself lives in lib/rust_bin.sh so that
# this script and `bin/majordomus-cli` cannot disagree about the answer.
. "$ROOT/test/lib.sh"
# The subject is which executable the adapter finds beside the sources, so nothing ambient
# may answer for it. `test/run.sh` and CI both export MAJORDOMUS_BIN so the Rust cases can
# drive a prebuilt executable, and mj_rust_bin honours it before it looks at the crate at
# all — with it set, every assertion below read a real, current executable in another tree
# and the fixture proved nothing. CARGO_TARGET_DIR moves the directory the fixture writes
# into for the same reason. Step 5 sets MAJORDOMUS_BIN itself, per invocation, which is the
# only place it belongs here.
unset MAJORDOMUS_BIN MAJORDOMUS_BUILD_PROFILE CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR
# and no installed release of this machine may stand in for the stale one (I4930): what a
# stand-in does is test/cases/4927's, and here it would make the case depend on the machine
export MAJORDOMUS_INSTALLED_BIN="$T/no-installed-release"
fixture_repo "$T"

crate="$T/apps/majordomus-cli"
mkdir -p "$crate/src" "$crate/target/debug"
printf 'fn main() {}\n' > "$crate/src/main.rs"
printf '[package]\nname = "majordomus-cli"\n' > "$crate/Cargo.toml"
printf '# lock\n' > "$crate/Cargo.lock"
bin="$crate/target/debug/majordomus"

# --- 1. no executable: what is unavailable is named, and the exit is still 0
out="$("$T/bin/majordomus-env" export 2>&1 >/dev/null)"; code=$?
[ "$code" = 0 ] || { echo "    a missing executable exited $code; direnv reads that as the whole environment failing"; exit 1; }
for surface in banner "just" completion "shared server"; do
  case "$out" in
    *"$surface"*) ;;
    *) echo "    the missing-executable line does not name the $surface: $out"; exit 1 ;;
  esac
done
case "$out" in *"just build"*) ;; *) echo "    it does not name what to run: $out"; exit 1 ;; esac

# --- 2. an executable newer than its sources is current, and says nothing
cat > "$bin" <<'STUB'
#!/bin/sh
printf 'STUB RAN\n'
STUB
chmod +x "$bin"
out="$("$T/bin/majordomus-env" export 2>&1 >/dev/null)"
ran="$("$T/bin/majordomus-env" export 2>/dev/null)"
case "$out" in *older*) echo "    a current executable was called stale: $out"; exit 1 ;; esac
case "$ran" in *"STUB RAN"*) ;; *) echo "    the executable was not run"; exit 1 ;; esac

# --- 3. a source newer than the executable: it still runs, and it says the output is old
sleep 1; touch "$crate/src/main.rs"
out="$("$T/bin/majordomus-env" export 2>&1 >/dev/null)"; code=$?
[ "$code" = 0 ] || { echo "    a stale executable exited $code; entering a directory must not fail"; exit 1; }
case "$out" in
  *"older than the sources"*) ;;
  *) echo "    a stale executable said nothing: $out"; exit 1 ;;
esac
case "$out" in *"just build"*) ;; *) echo "    the staleness line does not name what to run: $out"; exit 1 ;; esac
ran="$("$T/bin/majordomus-env" export 2>/dev/null)"
case "$ran" in *"STUB RAN"*) ;; *) echo "    a stale executable must still answer, with a warning; it did not run"; exit 1 ;; esac

# --- 4. nothing is built on the way in, however stale it is
before="$(ls "$crate/target/debug")"
"$T/bin/majordomus-env" export >/dev/null 2>&1
[ "$(ls "$crate/target/debug")" = "$before" ] || { echo "    entering the repository changed the build output"; exit 1; }

# --- 5. an executable somebody named explicitly is never judged stale: whoever pointed at
#        a particular file owns whether it is current, and it need not sit beside sources
named="$T/named-majordomus"; cp "$bin" "$named"
out="$(MAJORDOMUS_BIN="$named" "$T/bin/majordomus-env" export 2>&1 >/dev/null)"
case "$out" in *older*) echo "    MAJORDOMUS_BIN was judged stale: $out"; exit 1 ;; esac

# --- 6. and the two callers agree, because they ask the same function
. "$T/lib/rust_bin.sh"
mj_rust_stale "$T" "$bin" || { echo "    lib/rust_bin.sh calls the stale executable current"; exit 1; }
touch "$bin"
mj_rust_stale "$T" "$bin" && { echo "    lib/rust_bin.sh calls a rebuilt executable stale"; exit 1; }
mj_rust_stale "$T" "$T/nowhere" || { echo "    a missing executable is not stale"; exit 1; }

# --- 7. a launcher named as the executable is refused at once, never run: each launcher
#        resolves the executable through MAJORDOMUS_BIN, so naming one there made it exec
#        itself without end, silently, while its caller held the machine's derive lock
# `generate` is a command bin/majordomus hands to the executable, which is what looped
MAJORDOMUS_BIN="$T/bin/majordomus" "$T/bin/majordomus-cli" generate --help >"$T/loop.out" 2>&1 &
pid=$!
for _ in 1 2 3 4 5 6 7 8 9 10; do kill -0 "$pid" 2>/dev/null || break; sleep 1; done
if kill -0 "$pid" 2>/dev/null; then
  pkill -P "$pid" 2>/dev/null; kill "$pid" 2>/dev/null
  echo "    MAJORDOMUS_BIN naming bin/majordomus still ran after 10 s: the launcher loops"; exit 1
fi
code=0; wait "$pid" || code=$?
[ "$code" = 12 ] || { echo "    a launcher named as the executable exited $code, not 12: $(cat "$T/loop.out")"; exit 1; }
grep -q 'a Majordomus launcher, not the executable' "$T/loop.out" \
  || { echo "    the refusal does not say why: $(cat "$T/loop.out")"; exit 1; }
# the installer's shim is a launcher too; a stub that only prints is not
printf '#!/bin/sh\n# Generated by the Majordomus installer. Reinstalling rewrites it.\nexec "$0"\n' > "$T/shim"
chmod +x "$T/shim"
mj_rust_is_launcher "$T/shim" || { echo "    the installer's shim is not recognised as a launcher"; exit 1; }
mj_rust_is_launcher "$named" && { echo "    a plain stub executable was called a launcher"; exit 1; }
mj_rust_is_launcher "$T/bin/majordomus-cli" || { echo "    bin/majordomus-cli is not recognised as a launcher"; exit 1; }
