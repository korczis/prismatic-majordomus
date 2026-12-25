# majordomus-covers: none
# New Python is refused: the one-stack ratchet (intent one-stack-no-python-full-coverage;
# the owner's order of 2026-12-25).
#
# No `majordomus-covers:` command: `stack check` is the Rust executable's, not the shell
# tool's. The gate is driven against a repository this case builds, so what is asserted is
# the check's behaviour rather than this checkout's baseline:
#
#   a tree with no Python passes, baseline or none;
#   a new .py and a new script that invokes python3 fail, each by name, with the remedy;
#   --write-baseline records today's set and the same tree passes;
#   a file that gains Python is refused; a file that lost it is refused until its line goes;
#   a .py under the economics fixture is counted, never refused, and a record of one is;
#   a mention in a comment, a word like `pythonic`, and Python under docs/ are not units.
# A tree that is not a repository (exit 12, not a pass) is the unit test's: `--repo` resolves
# the enclosing repository, so no path under the case's scratch tree is outside one.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
"$MJ" init >/dev/null

git init -q . 2>/dev/null || true
BASE=.ai/repo/python-baseline.txt
mkdir -p scripts/ci handbook docs test/fixtures/economics/subject

echo "  a repository with no Python passes, with no baseline at all"
expect_exit 0 "$RB" stack check --repo .
expect_grep 'OK +stack check: 0 Python file\(s\) and 0 invoking file\(s\)'
expect_grep '\(absent\)'

echo "  a new .py and a new script that invokes python3 are refused by name, with the remedy"
printf 'print(1)\n' > handbook/build.py
printf '#!/usr/bin/env bash\nexec python3 - <<'"'"'PY'"'"'\nprint(2)\nPY\n' > scripts/ci/link-check
expect_exit 10 "$RB" stack check --repo .
expect_grep 'python\.new +handbook/build\.py'
expect_grep 'python\.new +scripts/ci/link-check'
expect_grep 'Rust, Rhai or WASM'

echo "  the same verdict is a document"
expect_exit 10 "$RB" stack check --repo . --format json
expect_grep '"passes": false'
expect_grep '"path": "scripts/ci/link-check"'
expect_grep '"kind": "invocation"'

echo "  a comment, a longer word and a mention under docs/ are not units"
printf '#!/usr/bin/env bash\n# python3 would do it, but jq does\njq . x\n' > scripts/ci/clean
printf 'the pythonic way\n' > scripts/ci/words
printf 'python3 is named here, and docs are not governed\n' > docs/NOTE.md
expect_exit 10 "$RB" stack check --repo .
expect_no_grep 'scripts/ci/clean'
expect_no_grep 'scripts/ci/words'
expect_no_grep 'docs/NOTE'

echo "  the fixture's .py is counted apart and never refused"
printf 'print(3)\n' > test/fixtures/economics/subject/cli.py
expect_exit 10 "$RB" stack check --repo .
expect_no_grep 'test/fixtures/economics'
expect_grep '1 fixture file\(s\) counted apart'

echo "  --write-baseline records today's set, and the same tree passes"
expect_exit 0 "$RB" stack check --repo . --write-baseline
expect_file "$BASE"

grep -q '^handbook/build\.py$' "$BASE" || { echo "    the baseline does not record handbook/build.py"; cat "$BASE"; exit 1; }
grep -q '^scripts/ci/link-check$' "$BASE" || { echo "    the baseline does not record scripts/ci/link-check"; exit 1; }
grep -q 'economics' "$BASE" && { echo "    the baseline records the fixture"; exit 1; }
expect_exit 0 "$RB" stack check --repo .
expect_grep 'OK +stack check: 1 Python file\(s\) and 1 invoking file\(s\) outside the fixture, 2 recorded'

echo "  a file that gains Python is refused"
printf '#!/usr/bin/env bash\npython -m json.tool x\n' > scripts/ci/pretty
expect_exit 10 "$RB" stack check --repo .
expect_grep 'python\.new +scripts/ci/pretty'
rm scripts/ci/pretty

echo "  a file that lost its Python is refused until its baseline line goes"
printf '#!/usr/bin/env bash\njq . x\n' > scripts/ci/link-check
expect_exit 10 "$RB" stack check --repo .
expect_grep 'python\.stale +scripts/ci/link-check:[0-9]+'
expect_grep 'only shrinks'
grep -v '^scripts/ci/link-check$' "$BASE" > "$T/base" && mv "$T/base" "$BASE"
expect_exit 0 "$RB" stack check --repo .

echo "  a record of the fixture, and a line that is not a path, are findings on the baseline"
printf 'test/fixtures/economics/subject/cli.py\nnot a path\n' >> "$BASE"
expect_exit 10 "$RB" stack check --repo .
expect_grep 'python\.fixture +\.ai/repo/python-baseline\.txt:[0-9]+'
expect_grep 'python\.malformed +\.ai/repo/python-baseline\.txt:[0-9]+'
