# majordomus-covers: none
# A sweep reads lsof's warnings as warnings, not as holes in the answer (I5252, I2787).
#
# On a host that runs containers lsof warns about every overlay file system it cannot stat,
# and each warning has a continuation line, "Output information may be incomplete.", that
# does not carry the word WARNING. lib/rust_bin.sh's mj_rust_open_under read that line as an
# error, so on 2026-12-15 no sweep of the build directory removed anything on proton, and the
# cases that prove the sweeps (1097, 3080, 3196) were red on master there.
#
# What is proved, with a fake lsof on PATH that warns the way the real one does:
#   - mj_rust_open_under exits 0 and names exactly the paths the fake reports open;
#   - with nothing open (lsof exits 1 and warns) it exits 0 with no output;
#   - a real error on stderr (not a warning) is still a hole: it exits 1.
. "$ROOT/test/lib.sh"

LIB="$ROOT/lib/rust_bin.sh"
grep -q '^mj_rust_open_under()' "$LIB" || { echo "    lib/rust_bin.sh defines no mj_rust_open_under"; exit 1; }
grep -qE 'lsof( -[^ ]+)* -w( [^ ]+)* \+D' "$LIB" || { echo "    mj_rust_open_under does not ask lsof with -w (warnings off)"; exit 1; }

T="$(mktemp -d "${TMPDIR:-/tmp}/mj-test.XXXXXX")"
trap 'rm -rf "$T"' EXIT
mkdir -p "$T/fake" "$T/dir"

# The fake lsof: honours -w the way lsof(8) does (no warnings), otherwise warns like a host
# running containers; MJ_FAKE_OPEN names the paths it reports open, MJ_FAKE_ERROR a real error.
cat > "$T/fake/lsof" <<'SH'
#!/bin/sh
quiet=0
for a in "$@"; do [ "$a" = -w ] && quiet=1; done
if [ "$quiet" = 0 ]; then
  echo "lsof: WARNING: can't stat() overlay file system /var/lib/docker/rootfs/overlayfs/0123" >&2
  echo "      Output information may be incomplete." >&2
fi
[ -z "${MJ_FAKE_ERROR:-}" ] || { echo "lsof: $MJ_FAKE_ERROR" >&2; exit 1; }
[ -n "${MJ_FAKE_OPEN:-}" ] || exit 1
echo "p4242"
for p in $MJ_FAKE_OPEN; do echo "n$p"; done
exit 0
SH
chmod +x "$T/fake/lsof"

run_open_under() {
  env PATH="$T/fake:$PATH" "$@" sh -c '. "$1"; mj_rust_open_under "$2"' sh "$LIB" "$T/dir"
}

OUT="$(run_open_under env MJ_FAKE_OPEN="$T/dir/a.rlib $T/dir/b.rlib" 2>&1)" || { echo "    a warning stopped the answer (exit $?): $OUT"; exit 1; }
[ "$OUT" = "$T/dir/a.rlib
$T/dir/b.rlib" ] || { echo "    the open paths were not answered whole: $OUT"; exit 1; }

OUT="$(run_open_under env 2>&1)" || { echo "    nothing open with a warning was read as a hole (exit $?): $OUT"; exit 1; }
[ -z "$OUT" ] || { echo "    nothing open should answer nothing: $OUT"; exit 1; }

if OUT="$(run_open_under env MJ_FAKE_ERROR="status error on /proc: Permission denied" 2>&1)"; then
  echo "    a real lsof error was not read as a hole: $OUT"; exit 1
fi

echo "    ok: lsof's warnings and their continuation lines are not holes; a real error still is"
