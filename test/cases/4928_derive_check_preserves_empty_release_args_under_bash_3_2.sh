# majordomus-covers: none
# `derive-check` also builds in the debug profile, where the optional cargo flag array is
# empty. Bash 3.2 with `set -u` requires the same guarded expansion as `scripts/derive`.
. "$ROOT/test/lib.sh"

if ! grep -Fq '"${release[@]+"${release[@]}"}"' "$ROOT/scripts/derive-check"; then
  echo "    derive-check does not guard the optional release array expansion"
  exit 1
fi

if ! /bin/bash -uc '
  release=()
  set -- cargo build "${release[@]+"${release[@]}"}"
  [ "$#" -eq 2 ] && [ "$1" = cargo ] && [ "$2" = build ] || exit 1
  release=(--release)
  set -- cargo build "${release[@]+"${release[@]}"}"
  [ "$#" -eq 3 ] && [ "$3" = --release ]
'; then
  echo "    derive-check's optional release flags do not survive Bash 3.2 nounset expansion"
  exit 1
fi

echo "    derive-check omits the empty profile flag and preserves --release"
