# majordomus-covers: none
# majordomus-skip-runs-in: ui
# The Implement walk, and the browser coverage it is measured by (I4888, milestone
# the-ui-implements-through-the-mesh, criterion it-is-proved-in-a-real-browser).
#
# One real browser walks /ui on a fixture repository through test/fixtures/ui-implement/walk.mjs,
# a step per issue of the milestone, in the order of the files in its steps/ directory. I4888's
# step opens the fixture issue from /ui/issues and reads its details; I4880 to I4885 each add a
# file there (Implement, the run, the stream and Cancel, persistence, a second viewer, a dropped
# socket and a restart), and this case holds every one of them, never a list of them:
#
#   walked      every step file in steps/ was walked, in order, and nothing else
#   measured    the browser's V8 coverage of the scripts the executable served was written
#               (MJ_JS_COVERAGE_DIR, scripts/lib/browser-coverage.mjs), mapped back to the files
#               under share/, and joined into one document per file and line with the Rust LCOV
#               beside it (`scripts/js-coverage report`)
#   refused     the walk is walked again on a copy of share/ with two lines planted in
#               share/ui/theme.js: one the page runs, and a function nothing calls. The gate
#               refuses the function's lines by file and line (exit 10) and not the line that
#               ran; with a written reason on the function it passes and lists the reason
#   harness     every line of the capture module ran (a Node reading of this case's own first
#               walk, held with `scripts/js-coverage lines`)
#
# When the job sets MJ_JS_COVERAGE_DIR, the first walk's reading (of this tree's own share/) is
# added to it, so the ui job's gate counts what this walk ran.
#
# Needs a browser scripts/lib/browser.mjs can launch, so it is held in the ui job (see 3220).
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
mj_runs node || skip "$(mj_runs_why node)"
[ -d "$ROOT/node_modules/playwright" ] \
  || skip "playwright is not installed (npm ci), so the Implement walk was not walked"
unset MAJORDOMUS_HTTP_HOST
OUTER="${MJ_JS_COVERAGE_DIR:-}"
FX="$ROOT/test/fixtures/ui-implement"
# Make the last write after SIGTERM deterministic, even on a fast machine.
server_step="$FX/steps/50-a-reload-a-late-viewer-and-a-restart-replay-the-run.mjs"
node --input-type=module - "$server_step" <<'JS' || exit 1
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { pathToFileURL } from 'node:url';
const { stopServer } = await import(pathToFileURL(process.argv[2]));
const child = new EventEmitter();
const events = [];
child.exitCode = child.signalCode = null;
child.stdin = { end: () => events.push('end') };
child.kill = (signal) => {
  events.push(signal);
  setImmediate(() => {
    events.push('last write');
    child.signalCode = signal;
    child.emit('exit', null, signal);
  });
};
await stopServer({ WAIT: 5000 }, { child });
assert.deepEqual(events, ['end', 'SIGTERM', 'last write']);
await stopServer({ WAIT: 5000 }, { child });
assert.equal(events.length, 3);
JS
. "$FX/fixture.sh"
ui_implement_fixture

# The node the walk is served by asks for work by naming a worker adapter at a path where none is
# yet (I4881's placement holds the run queued, as steps 20 and 30 read it); step 40 puts the
# fixture worker there, and takes it away again. The node's forge is a stub step 40 serves on a
# port chosen here, its credential a planted value no page may show (I4882), and this machine's
# room is not what the walk measures.
MAJORDOMUS_WORKER_ADAPTER="$PWD/.forge/worker.sh"
UI_IMPLEMENT_FORGE_PORT="$(node -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close();})')"
MAJORDOMUS_FORGE_API="http://127.0.0.1:$UI_IMPLEMENT_FORGE_PORT"
MAJORDOMUS_FORGE_REPOSITORY=owner/repo
GH_TOKEN=planted-credential-4882-walk
MAJORDOMUS_MIN_FREE_MB=0 MAJORDOMUS_MAX_BUILDERS=0 MAJORDOMUS_MIN_AVAILABLE_MEM_GIB=0
export MAJORDOMUS_WORKER_ADAPTER UI_IMPLEMENT_FORGE_PORT MAJORDOMUS_FORGE_API MAJORDOMUS_FORGE_REPOSITORY \
  GH_TOKEN MAJORDOMUS_MIN_FREE_MB MAJORDOMUS_MAX_BUILDERS MAJORDOMUS_MIN_AVAILABLE_MEM_GIB

# The share/ the server reads: a copy, in a repository of its own, so that a line can be planted
# in it and judged against the commit before it, while the first walk serves this tree's bytes.
mkdir -p tree && cp -R "$ROOT/share" tree/share
git -C tree init -q && git -C tree config user.email t@example.com && git -C tree config user.name t
git -C tree add -A && git -C tree commit -qm "this tree's share/"
MAJORDOMUS_SHARE="$PWD/tree/share"; export MAJORDOMUS_SHARE

SRV=""
trap 'serve_down' EXIT
# walk N: one server and one walk, its browser reading in cov-N
walk() {
  # each walk starts from a server that has accepted nothing, as the first did: the journal an
  # earlier walk's server wrote (I4480) would answer its executions, and their keys, again
  rm -rf .ai/local/state/executions
  serve_up "serve-$1.out" "serve-$1.err" || exit 1
  mkdir -p "shots-$1"
  rc=0
  # the first walk is also Node's reading of the capture module (harness, below)
  if [ "$1" = 1 ]; then NODE_V8_COVERAGE="$PWD/node-1"; export NODE_V8_COVERAGE; fi
  MJ_JS_COVERAGE_DIR="$PWD/cov-$1" \
    node "$FX/walk.mjs" "$U" "$ROOT/scripts/lib/browser.mjs" "$MJ" "$PWD/shots-$1" "$FX/steps" \
    > "walk-$1.out" 2>&1 || rc=$?
  unset NODE_V8_COVERAGE
  serve_down
  cat "walk-$1.out"
  case "$rc" in
    0) ;;
    3) skip "no browser could be launched, so the Implement walk was not walked" ;;
    *) echo "    walk $1 failed (exit $rc)"; exit 1 ;;
  esac
}

# ---------------------------------------------------------------- walked
walk 1
want="$(for f in "$FX"/steps/*.mjs; do f="${f##*/}"; case "$f" in ([0-9]*-*.mjs) echo "$f" ;; esac; done \
  | grep -E '^[0-9]+-[a-z0-9-]+\.mjs$' | sort -t- -k1,1n -k2 | tr '\n' ' ' | sed 's/ $//')"
got="$(sed -n 's/^walked: //p' walk-1.out)"
[ -n "$want" ] || { echo "    steps/ holds no step"; exit 1; }
[ "$got" = "$want" ] || { echo "    walked \"$got\", but steps/ holds \"$want\""; exit 1; }
echo "    walked: $got"

# ---------------------------------------------------------------- measured
ls cov-1/*.json >/dev/null 2>&1 || { echo "    the walk wrote no browser coverage"; exit 1; }
printf 'TN:\nSF:apps/majordomus-cli/src/ui/issues.rs\nDA:10,3\nDA:11,0\nLF:2\nLH:1\nend_of_record\n' > rust.lcov
expect_exit 0 "$ROOT/scripts/js-coverage" report --root "$ROOT" --browser cov-1 --rust-lcov rust.lcov \
  --lcov browser.lcov --out lines.json || exit 1
echo "$LAST_OUT" | sed 's/^/    /'
for f in share/ui/ui.js share/ui/theme.js; do
  grep -q "^SF:$f\$" browser.lcov || { echo "    the browser reading has nothing of $f"; exit 1; }
  [ "$(jq -r --arg f "$f" '.files[$f].language' lines.json)" = javascript ] \
    || { echo "    the joined document has no line of $f"; exit 1; }
done
[ "$(jq -r '.files["apps/majordomus-cli/src/ui/issues.rs"].lines["10"]' lines.json)" = 3 ] \
  || { echo "    the joined document lost the Rust LCOV's line"; exit 1; }
[ "$(jq '[.files[] | select(.language == "javascript") | .lines[] | select(. > 0)] | length' lines.json)" -gt 0 ] \
  || { echo "    no line of browser JavaScript reads as run"; exit 1; }
echo "    measured: $(jq -r '.totals.javascript | "\(.covered)/\(.lines)"' lines.json) browser line(s) ran, joined with the Rust LCOV per file and line"
if [ -n "$OUTER" ]; then mkdir -p "$OUTER" && cp cov-1/*.json "$OUTER/"; fi

# ---------------------------------------------------------------- refused
T=tree/share/ui/theme.js
n="$(wc -l < "$T" | tr -d ' ')"
cat >> "$T" <<'JS'
// planted by case 4873: the line below runs when a page loads theme.js
window.mjPlantedRan = true;
function mjPlantedNeverCalled() {
  return 'only something that calls this runs it';
}
JS
walk 2
expect_exit 10 "$ROOT/scripts/js-coverage" gate --root tree --base HEAD --browser cov-2 || exit 1
echo "$LAST_OUT" | grep -q "FAIL    share/ui/theme.js:$((n + 3)): never ran" \
  || { echo "    the gate did not refuse the function nothing calls:"; echo "$LAST_OUT"; exit 1; }
echo "$LAST_OUT" | grep -q "share/ui/theme.js:$((n + 4)): never ran" \
  || { echo "    the gate did not refuse the function's body:"; echo "$LAST_OUT"; exit 1; }
if echo "$LAST_OUT" | grep -q "theme.js:$((n + 2)):"; then
  echo "    the gate refused the planted line the page runs:"; echo "$LAST_OUT"; exit 1
fi
echo "    refused: $(echo "$LAST_OUT" | grep -c '^FAIL') planted line(s) no test ran, by file and line; the planted line the page ran was not held"
# a reason on the function: the gate passes, and says so on its run
awk -v a="$((n + 3))" -v b="$((n + 5))" '
  NR == a { print "// untested-begin: planted by case 4873 to prove the gate lists a reason" }
  { print }
  NR == b { print "// untested-end" }' "$T" > theme.js && cp theme.js "$T"
walk 3
expect_exit 0 "$ROOT/scripts/js-coverage" gate --root tree --base HEAD --browser cov-3 || exit 1
echo "$LAST_OUT" | grep -q "^exempt  share/ui/theme.js:$((n + 4)): untested: planted by case 4873" \
  || { echo "    the gate passed without listing the exemption:"; echo "$LAST_OUT"; exit 1; }
echo "    passed with the reason listed: $(echo "$LAST_OUT" | grep -c '^exempt') exempt line(s)"
# the third walk's reading is of the planted copy: held against this tree, it is refused
expect_exit 12 "$ROOT/scripts/js-coverage" lines --root "$ROOT" --browser cov-3 share/ui/theme.js || exit 1

# ---------------------------------------------------------------- harness
expect_exit 0 "$ROOT/scripts/js-coverage" lines --root "$ROOT" --node node-1 \
  scripts/lib/browser-coverage.mjs || { echo "$LAST_OUT"; exit 1; }
echo "    harness: every line of the capture module ran under the walk"
