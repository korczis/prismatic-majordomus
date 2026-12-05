# majordomus-covers: none
# majordomus-skip-runs-in: site
# claims: derived-data-current
# The terminal page and the README figure show frames the current executable draws (I5046,
# rule project.the-terminal-page-replays-current-frames).
#
#   1  the unit tests of the ANSI reader, the figure and the generator pass under node's runner,
#      over a stand-in executable, every exit code included
#   2  scripts/terminal-frames.mjs --check finds site/data/terminal/frames.json and the README
#      figure current: drawn again when the suite's executable offers `mesh top`, held to the
#      digest of their inputs when it does not
#   3  every line of scripts/terminal-frames.mjs ran in 1 and 2
#   4  the built /terminal/ in Chromium: every tab, size, depth, play and pause, the slider, the
#      keys, a deep link, the full window and Escape, at desktop and phone width, no overflow, no
#      console error, nothing from another origin, and every line of site/terminal.mjs run
#
# It reads the built site, so it runs in the site job after the build (majordomus-skip-runs-in);
# without a build, a browser or playwright it skips outside CI and fails under CI=true.
. "$ROOT/test/lib.sh"
mj_runs node || skip "$(mj_runs_why node)"
COV="$PWD/node-coverage"
mkdir -p "$COV"

# 1
out="$(cd "$ROOT" && NODE_V8_COVERAGE="$COV" node --test scripts/lib/terminal/*.test.mjs 2>&1)" \
  || { printf '%s\n' "$out" | grep -E '^not ok|^# (pass|fail)|error:' | sed 's/^/    /'; echo "    the unit tests failed"; exit 1; }

# 2
RB="$(rust_bin)" || rust_bin_exit $?
out="$(cd "$ROOT" && NODE_V8_COVERAGE="$COV" node scripts/terminal-frames.mjs --check --bin "$RB" 2>&1)" \
  || { printf '%s\n' "$out" | sed 's/^/    /'; echo "    the frames or the figure are stale"; exit 1; }
printf '%s\n' "$out" | grep -q 'frames.json is current' || { printf '%s\n' "$out" | sed 's/^/    /'; echo "    the check did not judge frames.json"; exit 1; }

# 3
unrun="$(cd "$ROOT" && node --input-type=module -e "
const { nodeRuns, unrunLines } = await import('./scripts/lib/terminal/coverage.mjs');
const { readFileSync } = await import('node:fs');
const p = process.cwd() + '/scripts/terminal-frames.mjs';
console.log(unrunLines(readFileSync(p, 'utf8'), nodeRuns('$COV', p)).join(' '));")"
[ -z "$unrun" ] || { echo "    lines of scripts/terminal-frames.mjs no test ran: $unrun"; exit 1; }

# 4
[ -f "$ROOT/site/public/terminal/index.html" ] || skip_case "site/public holds no /terminal/ (scripts/site-build), so the page was not driven"
[ -d "$ROOT/node_modules/playwright" ] || skip_case "playwright absent (npm ci), so the page was not driven"
rc=0
out="$(cd "$ROOT" && node scripts/lib/terminal/page.e2e.mjs --node-coverage "$COV" 2>&1)" || rc=$?
[ "$rc" = 12 ] && skip_case "$(printf '%s\n' "$out" | tail -1)"
[ "$rc" = 0 ] || { printf '%s\n' "$out" | grep -v '^ok' | sed 's/^/    /'; exit 1; }
