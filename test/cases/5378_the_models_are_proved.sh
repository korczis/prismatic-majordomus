# majordomus-covers: none
# Proves docs/CLAIMS.yaml `extension-models-are-proved`.
# What proofs/ claims is proved, and the tables the Rust tests replay are the models' own.
#
# Each model is checked by the pinned compiler with nothing assumed; the table it prints is the
# committed one; and a model made false is refused, so a check that proves nothing would be seen.
. "$ROOT/test/lib.sh"
PATH="$HOME/.elan/bin:$PATH"; export PATH
command -v elan >/dev/null 2>&1 || skip "no elan, so the proofs were not checked"
pin="$(cat "$ROOT/proofs/lean-toolchain")"
elan toolchain list 2>/dev/null | grep -qF "${pin#leanprover/lean4:}" || skip "the pinned $pin is not installed, so the proofs were not checked"
T="$(mktemp -d "${TMPDIR:-/tmp}/mj-proofs.XXXXXX")"
trap 'rm -rf "$T"' EXIT
cp "$ROOT"/proofs/*.lean "$ROOT/proofs/lean-toolchain" "$T/"
cd "$T" || exit 1
for model in *.lean; do
  # a hole (`sorry`, `admit`) is a warning of the compiler, and here a warning is a failure
  if grep -nE '^ *(private |protected )?axiom |native_decide' "$model"; then echo "    $model assumes what it should prove"; exit 1; fi
  lean -DwarningAsError=true "$model" > said 2>&1 || { echo "    $model is not proved"; sed 's/^/    | /' said; exit 1; }
  table="$ROOT/proofs/tables/$(basename "$model" .lean | tr '[:upper:]' '[:lower:]').txt"
  lean --run "$model" | cmp - "$table" || { echo "    $table is not what $model prints"; exit 1; }
done
# a spacing one millisecond too short no longer proves three a second
sed 's/def spacing : Nat := 334/def spacing : Nat := 333/' Flash.lean > False.lean
cmp -s Flash.lean False.lean && { echo "    the planted fault did not land"; exit 1; }
if lean False.lean >/dev/null 2>&1; then echo "    a false spacing was accepted"; exit 1; fi
printf 'theorem hole : 1 = 2 := by sorry\n' > Hole.lean
if lean -DwarningAsError=true Hole.lean >/dev/null 2>&1; then echo "    a hole was accepted as a proof"; exit 1; fi
