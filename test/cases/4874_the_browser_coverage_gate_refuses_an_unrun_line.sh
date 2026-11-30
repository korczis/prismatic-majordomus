# majordomus-covers: none
# The JavaScript coverage gate (I4888, scripts/js-coverage; rule project.new-code-is-covered;
# the owner's order that every line a change adds is run by a test, refused by a gate).
#
#   its tests   scripts/lib/js-coverage.test.mjs passes, run under NODE_V8_COVERAGE, and the gate
#               holds itself: every line of scripts/lib/js-coverage.mjs and scripts/js-coverage
#               ran under those tests (`scripts/js-coverage lines --node`)
#   fail first  on a fixture repository, a line planted in share/ui/app.js that V8 measured as
#               never run is refused by file and line (exit 10) and the line that ran is not;
#               once a test runs it the gate passes (exit 0); with a written reason instead it
#               passes and lists the reason
#   never green a changed browser line with no reading is BLOCKED (exit 12), a reading of another
#               tree is BLOCKED (exit 12), and a base git cannot name is UNKNOWN (exit 13)
#
# The reading here is V8's own block coverage of the script, taken by Node and handed over as the
# browser's capture writes it (its URL the one the executable serves, its source the file's), so
# the gate reads exactly what scripts/lib/browser-coverage.mjs writes; case 4873 takes the same
# reading in a real browser.
. "$ROOT/test/lib.sh"
mj_runs node || skip "$(mj_runs_why node)"
command -v jq >/dev/null 2>&1 || skip "no jq"
JC="$ROOT/scripts/js-coverage"

# ---------------------------------------------------------------- its tests
NODE_V8_COVERAGE="$PWD/self" node --test "$ROOT/scripts/lib/js-coverage.test.mjs" > unit.txt 2>&1 \
  || { echo "    the gate's unit tests fail"; grep -E '^not ok|Error' unit.txt | head -20; exit 1; }
expect_exit 0 "$JC" lines --root "$ROOT" --node self scripts/lib/js-coverage.mjs scripts/js-coverage \
  || exit 1
echo "    its tests: $(grep -c '^ok ' unit.txt) passed; $(echo "$LAST_OUT" | sed -n 's/^js-coverage lines: \([0-9]*\) line.*/\1/p') line(s) of the gate, every one run by them"

# ---------------------------------------------------------------- fail first
mkdir -p share/ui
cat > share/ui/app.js <<'JS'
function greet(name) {
  return 'hello ' + name;
}
globalThis.said = greet('reader');
JS
git add -A && git commit -qm "the base: a script every line of which runs"
BASE="$(git rev-parse HEAD)"
cat >> share/ui/app.js <<'JS'
globalThis.planted = true;
function plantedNeverCalled() {
  return 'only a caller runs this';
}
JS
# measure: V8's coverage of the script as it stands, handed over as the browser's capture writes it
measure() {
  rm -rf node-cov && mkdir -p "$1"
  NODE_V8_COVERAGE="$PWD/node-cov" node "$PWD/share/ui/app.js"
  # (the temporary directory may be reached through a symbolic link, so the URL's tail is matched)
  jq --rawfile source share/ui/app.js \
    '{result: [.result[] | select(.url | endswith("/share/ui/app.js")) | {url: "http://127.0.0.1:1/ui/assets/app.js?v=0", source: $source, functions}]}' \
    node-cov/*.json > "$1/reading.json"
  [ "$(jq '.result | length' "$1/reading.json")" = 1 ] || { echo "    V8 wrote no reading of app.js"; exit 1; }
}
measure planted
expect_exit 10 "$JC" gate --root "$PWD" --base "$BASE" --browser planted || exit 1
echo "$LAST_OUT" | grep -qx 'FAIL    share/ui/app.js:7: never ran under the tests: return '"'"'only a caller runs this'"'"';' \
  || { echo "    the gate did not refuse the planted body by file and line:"; echo "$LAST_OUT"; exit 1; }
if echo "$LAST_OUT" | grep -q 'app.js:5:'; then echo "    the gate refused the planted line that ran:"; echo "$LAST_OUT"; exit 1; fi
echo "    fail first: $(echo "$LAST_OUT" | grep '^FAIL' | sed 's/^FAIL *//; s/: never ran.*//' | tr '\n' ' ')refused; app.js:5, which ran, was not"
# a test calls it: the gate passes
printf 'globalThis.called = plantedNeverCalled();\n' >> share/ui/app.js
measure called
expect_exit 0 "$JC" gate --root "$PWD" --base "$BASE" --browser called || exit 1
echo "$LAST_OUT" | grep -q '^PASS' || { echo "    the gate did not say PASS:"; echo "$LAST_OUT"; exit 1; }
echo "    once a test runs it: $(echo "$LAST_OUT" | grep '^js-coverage gate')"
# instead, a written reason: the gate passes and lists it
git checkout -q -- share/ui/app.js
cat >> share/ui/app.js <<'JS'
globalThis.planted = true;
// untested-begin: case 4874 proves a reason is listed
function plantedNeverCalled() {
  return 'only a caller runs this';
}
// untested-end
JS
measure reasoned
expect_exit 0 "$JC" gate --root "$PWD" --base "$BASE" --browser reasoned || exit 1
echo "$LAST_OUT" | grep -qx 'exempt  share/ui/app.js:8: untested: case 4874 proves a reason is listed' \
  || { echo "    the gate passed without listing the reason:"; echo "$LAST_OUT"; exit 1; }
echo "    with a reason: $(echo "$LAST_OUT" | grep -c '^exempt') exempt line(s) listed, the gate passes"

# ---------------------------------------------------------------- never green
expect_exit 12 "$JC" gate --root "$PWD" --base "$BASE" || exit 1
expect_exit 12 "$JC" gate --root "$PWD" --base "$BASE" --browser planted || exit 1
echo "$LAST_OUT" | grep -q "not this tree's" || { echo "    another tree's reading was not named:"; echo "$LAST_OUT"; exit 1; }
expect_exit 13 "$JC" gate --root "$PWD" --base no-such-commit --browser reasoned || exit 1
echo "    never green: no reading and another tree's reading are BLOCKED (12), an unnamed base UNKNOWN (13)"
