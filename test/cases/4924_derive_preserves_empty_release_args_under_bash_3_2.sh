# majordomus-covers: none
# The normal derive profile has no cargo profile flag. With Bash 3.2 and `set -u`, expanding
# an empty array as `${release[@]}` aborts the merge repair before it can build. The guarded
# expansion must omit zero arguments when empty and preserve `--release` when present.
. "$ROOT/test/lib.sh"

if ! grep -Fq '"${release[@]+"${release[@]}"}"' "$ROOT/scripts/derive"; then
  echo "    derive does not guard the optional release array expansion"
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
  echo "    the optional release flags do not survive Bash 3.2 nounset expansion"
  exit 1
fi

echo "    debug omits the empty profile flag and release passes --release"
