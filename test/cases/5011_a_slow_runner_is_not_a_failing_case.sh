# majordomus-covers: none
# A case bound scales with the runner it runs on, and a slow runner is not a failing case
# (I5011).
#
# On 2026-12-03 master ee6581a1e02's validate run 47113579011 had its shard 3 take two hours on
# a runner far slower than usual, and 430_economics hit its 600 s bound at 604 s while the
# other 188 cases passed. test/run.sh now times a fixed workload before the first case against
# the reference .ai/repo/ci/suite.yaml records (runner_speed), scales every bound by it, and
# calls a timeout on a runner measured slow a slow-runner one: run once more, and SLOW if it
# times out again. This case drives the runner in a harness of its own, with the measurement
# stated through MJ_TEST_CALIBRATION_MS so that what is proved is the arithmetic, not this
# machine's weather:
#
#   1  a runner measured at the reference keeps the declared bounds: a case over its bound is
#      TIMEOUT, and it is not retried
#   2  a runner measured three times slower scales the bounds by 300%: a case that needs twice
#      its declared bound passes; one five times slower is capped at 300%
#   3  on a slow runner a case that times out runs once more: a case that hangs is SLOW in the
#      line, the report and the totals, never FAIL, and the run still exits non-zero; a case
#      whose retry passes is ok, marked slow-runner in the report's fifth column
#   4  the parallel phase gives the same words and the same notes
#   5  scripts/ci/summary counts SLOW apart from the failures and lists the slow-runner cases
#   6  calibration is off unless CI is set or asked for (and then nothing is scaled), a real
#      measurement is printed and written to the job summary, and a case never inherits the
#      runner's measurement: a nested runner measures nothing unless its case asks
#   7  a runner_speed section stated wrongly is refused; a tree with none measures nothing
#   8  the repository states the section, and the runner reads it from there
. "$ROOT/test/lib.sh"

# The harness is a repository of its own, and what the runs leave behind lives outside it: the
# parallel phase fails a run whose checkout changed.
H="$T/h"; W="$(mktemp -d "${TMPDIR:-/tmp}/mj5011.XXXXXX")"; FLAKY="$W/flaky"; trap 'rm -rf "$W"' EXIT
mkdir -p "$H/test/cases" "$H/lib" "$H/.ai/repo/ci" "$W" "$FLAKY"
cp "$ROOT/test/run.sh" "$ROOT/test/lib.sh" "$H/test/"
cp "$ROOT/lib/sha256.sh" "$ROOT/lib/runnable.sh" "$H/lib/"
( cd "$H" && git init -q . )
speed() { # <reference ms> <cap %> <slow %>
  printf 'version: 1\nrunner_speed:\n  calibration_reference_ms: %s\n  max_factor_percent: %s\n  slow_percent: %s\n' \
    "$1" "$2" "$3" > "$H/.ai/repo/ci/suite.yaml"
}
speed 1000 300 200
cat > "$H/test/cases/01_quick.sh" <<'EOF'
true
EOF
cat > "$H/test/cases/02_twice_its_bound.sh" <<'EOF'
# majordomus-timeout: 2
sleep 4
EOF
cat > "$H/test/cases/03_hangs.sh" <<'EOF'
# majordomus-timeout: 1
sleep 60
EOF
# times out on its first run only: the retry finds the mark the first run left
cat > "$H/test/cases/04_slow_once.sh" <<'EOF'
# majordomus-timeout: 1
if [ -f "$FLAKY_DIR/04" ]; then exit 0; fi
: > "$FLAKY_DIR/04"
sleep 60
EOF
cat > "$H/test/cases/05_sees_no_measurement.sh" <<'EOF'
[ "${MJ_TEST_CALIBRATE:-}" = 0 ] || { echo "a case inherited calibration '${MJ_TEST_CALIBRATE:-}'"; exit 1; }
[ -z "${MJ_TEST_RUNNER_PERCENT:-}" ] || { echo "a case inherited the runner's measurement"; exit 1; }
[ -z "${MJ_TEST_CALIBRATION_MS:-}" ] || { echo "a case inherited the stated measurement"; exit 1; }
[ -z "${GITHUB_STEP_SUMMARY:-}" ] || { echo "a case could write the job summary"; exit 1; }
EOF

# run <name> [VAR=value...] [-- case...]: the harness's runner, its output, report and status
RC=0
run() {
  local name="$1"; shift
  local vars=() cases=()
  while [ $# -gt 0 ]; do
    if [ "$1" = -- ]; then shift; cases=("$@"); break; fi
    vars+=("$1"); shift
  done
  rm -f "$FLAKY"/*
  RC=0
  env -u CI -u MJ_TEST_CALIBRATE -u MJ_TEST_CALIBRATION_MS -u GITHUB_STEP_SUMMARY \
    FLAKY_DIR="$FLAKY" MJ_TEST_REPORT="$W/$name.tsv" ${vars[@]+"${vars[@]}"} \
    bash "$H/test/run.sh" ${cases[@]+"${cases[@]}"} > "$W/$name.out" 2>&1 || RC=$?
}
has() { grep -q -- "$2" "$W/$1.out" || { echo "    $1: no line /$2/ in:"; sed 's/^/      /' "$W/$1.out"; exit 1; }; }
row() { # <run> <case> <word> [note]
  local got
  got="$(awk -F'\t' -v c="$2" '$1 == c { print $2 "|" $5 }' "$W/$1.tsv")"
  [ "$got" = "$3|${4:-}" ] || { echo "    $1: $2 was recorded '$got', not '$3|${4:-}'"; cat "$W/$1.tsv"; exit 1; }
}

# ---------------------------------------------------------------- 1. at the reference
run ref MJ_TEST_CALIBRATE=1 MJ_TEST_CALIBRATION_MS=1000 -- 01_quick 02_twice_its_bound 03_hangs
[ "$RC" != 0 ] || { echo "    a timeout at the reference speed passed the run"; exit 1; }
has ref 'scaled by 100%'
has ref '^TIMEOUT 02_twice_its_bound'
has ref '^TIMEOUT 03_hangs'
row ref 03_hangs TIMEOUT
row ref 01_quick ok
grep -q 'slow-runner timeout' "$W/ref.out" && { echo "    a timeout at the reference speed was retried as slow-runner"; exit 1; }
has ref 'tests: 1 passed, 2 failed, 0 skipped$'

# ---------------------------------------------------------------- 2. scaled, and capped
run slow MJ_TEST_CALIBRATE=1 MJ_TEST_CALIBRATION_MS=3000 -- 02_twice_its_bound
[ "$RC" = 0 ] || { echo "    a case needing twice its bound failed on a runner measured three times slower:"; cat "$W/slow.out"; exit 1; }
has slow 'took 3000 ms against a reference of 1000 ms, so every case bound is scaled by 300%'
row slow 02_twice_its_bound ok
run capped MJ_TEST_CALIBRATE=1 MJ_TEST_CALIBRATION_MS=5000 -- 01_quick
has capped 'scaled by 300% (at least 100, at most 300'
run fast MJ_TEST_CALIBRATE=1 MJ_TEST_CALIBRATION_MS=400 -- 01_quick
has fast 'scaled by 100%'

# ---------------------------------------------------------------- 3. slow-runner timeouts
run serial MJ_TEST_CALIBRATE=1 MJ_TEST_CALIBRATION_MS=3000 -- 01_quick 03_hangs 04_slow_once 05_sees_no_measurement
[ "$RC" != 0 ] || { echo "    a SLOW case left the run green"; exit 1; }
has serial '^SLOW 03_hangs (slow-runner'
has serial 'a slow-runner timeout, so the case runs once more'
has serial '^ok   04_slow_once (passed on its retry after a slow-runner timeout)'
has serial '^ok   05_sees_no_measurement$'
has serial 'tests: 3 passed, 0 failed, 0 skipped, 1 slow-runner$'
has serial '^slow-runner: 03_hangs'
grep -q '^FAIL\|^TIMEOUT\|^failed:' "$W/serial.out" && { echo "    a slow-runner timeout was reported as a failure:"; cat "$W/serial.out"; exit 1; }
row serial 03_hangs SLOW slow-runner
row serial 04_slow_once ok slow-runner
row serial 01_quick ok
# the retry ran under the scaled bound: 3 s, twice, and nothing near the hang's 60
sec="$(awk -F'\t' '$1 == "03_hangs" { print $3 }' "$W/serial.tsv")"
[ "$sec" -ge 6 ] && [ "$sec" -lt 40 ] || { echo "    03_hangs took $sec s, not two scaled bounds of 3 s"; exit 1; }

# a runner at the reference when the run starts and slow when the bound fires is slow: the
# reading taken then decides, and the retry runs under the bound it gives
run late MJ_TEST_CALIBRATE=1 MJ_TEST_CALIBRATION_MS=1000,3000 -- 04_slow_once
has late 'scaled by 100%'
has late 'measured at 300% of the reference'
has late '^ok   04_slow_once (passed on its retry'
row late 04_slow_once ok slow-runner
# and one slow at the start but not when the bound fires is still slow: the slower reading wins
run early MJ_TEST_CALIBRATE=1 MJ_TEST_CALIBRATION_MS=3000,1000 -- 03_hangs
has early 'measured at 300% of the reference'
row early 03_hangs SLOW slow-runner

# ---------------------------------------------------------------- 4. the parallel phase
run par MJ_TEST_JOBS=2 MJ_TEST_CALIBRATE=1 MJ_TEST_CALIBRATION_MS=3000 -- 01_quick 03_hangs 04_slow_once 05_sees_no_measurement
[ "$RC" != 0 ] || { echo "    a SLOW case left the parallel run green"; exit 1; }
has par '^SLOW    03_hangs'
has par '^ok      04_slow_once .*(after a slow-runner retry)'
has par 'tests: 3 passed, 0 failed, 0 skipped, 1 slow-runner$'
row par 03_hangs SLOW slow-runner
row par 04_slow_once ok slow-runner
row par 05_sees_no_measurement ok

# ---------------------------------------------------------------- 5. the job summary
env -u GITHUB_STEP_SUMMARY "$ROOT/scripts/ci/summary" --job suite --report "$W/par.tsv" > "$W/summary.md"
grep -q 'Suite: 4 cases, 0 failed, 0 skipped, 1 slow-runner,' "$W/summary.md" \
  || { echo "    the summary did not count SLOW apart:"; cat "$W/summary.md"; exit 1; }
grep -q '^Slow runner: ' "$W/summary.md" || { echo "    the summary did not list the slow-runner cases"; exit 1; }
grep -q '^| 04_slow_once | ok | ' "$W/summary.md" || { echo "    the summary did not list the case its retry passed"; exit 1; }
env -u GITHUB_STEP_SUMMARY "$ROOT/scripts/ci/summary" --job suite --report "$W/ref.tsv" > "$W/plain.md"
grep -q '^Slow runner: ' "$W/plain.md" && { echo "    a run without a slow runner listed slow-runner cases"; exit 1; }
grep -q '2 failed, 0 skipped, 0 slow-runner' "$W/plain.md" || { echo "    a TIMEOUT was not counted as failed:"; cat "$W/plain.md"; exit 1; }

# ---------------------------------------------------------------- 6. when it measures
run off MJ_TEST_CALIBRATION_MS=3000 -- 02_twice_its_bound
has off '^TIMEOUT 02_twice_its_bound'
grep -q 'runner speed' "$W/off.out" && { echo "    calibration ran without CI or MJ_TEST_CALIBRATE=1"; exit 1; }
run asked_off CI=true MJ_TEST_CALIBRATE=0 MJ_TEST_CALIBRATION_MS=3000 -- 02_twice_its_bound
has asked_off '^TIMEOUT 02_twice_its_bound'
run on_ci CI=true MJ_TEST_CALIBRATION_MS=3000 -- 02_twice_its_bound
has on_ci 'scaled by 300%'
# the real workload, measured on this machine, and written to the job summary
: > "$W/step-summary.md"
run measured MJ_TEST_CALIBRATE=1 GITHUB_STEP_SUMMARY="$W/step-summary.md" -- 05_sees_no_measurement
[ "$RC" = 0 ] || { echo "    a measured run failed:"; cat "$W/measured.out"; exit 1; }
grep -Eq 'runner speed: the calibration took [0-9]+ ms against a reference of 1000 ms' "$W/measured.out" \
  || grep -q 'runner speed: not measured' "$W/measured.out" \
  || { echo "    the measurement was not said:"; cat "$W/measured.out"; exit 1; }
grep -q 'runner speed: ' "$W/step-summary.md" || { echo "    the measurement did not reach the job summary"; exit 1; }

# ---------------------------------------------------------------- 7. the declaration
speed 1000 abc 200
run bad MJ_TEST_CALIBRATE=1 -- 01_quick
[ "$RC" = 2 ] || { echo "    a malformed runner_speed exited $RC, not 2"; exit 1; }
has bad 'runner_speed must state'
printf 'version: 1\n' > "$H/.ai/repo/ci/suite.yaml"
run none MJ_TEST_CALIBRATE=1 MJ_TEST_CALIBRATION_MS=3000 -- 02_twice_its_bound
has none '^TIMEOUT 02_twice_its_bound'
grep -q 'runner speed' "$W/none.out" && { echo "    a tree without runner_speed measured the runner"; exit 1; }

# ---------------------------------------------------------------- 8. the repository's own
for k in calibration_reference_ms max_factor_percent slow_percent; do
  sed -n '/^runner_speed:/,/^[^ #]/p' "$ROOT/.ai/repo/ci/suite.yaml" | grep -Eq "^  $k: [0-9]+" \
    || { echo "    .ai/repo/ci/suite.yaml runner_speed does not state $k"; exit 1; }
done
grep -q 'ROOT/.ai/repo/ci/suite.yaml' "$ROOT/test/run.sh" || { echo "    test/run.sh does not read the repository's suite.yaml"; exit 1; }
echo "    ok: bounds scale with the measured runner, capped; a slow-runner timeout is retried once and SLOW, never FAIL"
