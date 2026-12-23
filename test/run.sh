#!/usr/bin/env bash
# Runs every test/cases/*.sh in a disposable temporary repository each.
# A case script gets: $MJ (path to bin/majordomus), $T (its scratch dir, already a git repo).
# Helpers come from test/lib.sh, which every case sources first.
#
#   bash test/run.sh                    every case, one after the other, output streamed
#   bash test/run.sh <name>...          only these cases (any name that matches nothing is exit 2)
#   MJ_TEST_JOBS=4 bash test/run.sh     bounded parallel run: four cases at a time, each
#                                       with its own log; then the cases that declare
#                                       "# majordomus-exclusive: <reason>" one at a time;
#                                       the verdicts are rendered in name order at the end
#   MJ_TEST_REPORT=<file>               also write one TSV row per case:
#                                       name, result, seconds, phase (parallel|exclusive|serial)
#   MJ_TEST_FAILURES=<file>             also write the output of every case that failed or
#                                       timed out, each under a "== <name>" line (with
#                                       MJ_TEST_JOBS > 1): the reason a case gives reaches a
#                                       file an artifact can carry, not only the job's log
#   MJ_TEST_SHARD=<i>/<n>               run only the i-th of n shards (with MJ_TEST_JOBS > 1):
#                                       cases are dealt longest-first over n x MJ_TEST_JOBS
#                                       worker slots by the seconds MJ_TEST_DURATIONS records,
#                                       the exclusive ones to the least-loaded shard, so every
#                                       shard computes the same deal and the union is the suite
#   MJ_TEST_DURATIONS=<file>            name<TAB>seconds per case (default
#                                       .ai/repo/ci/suite-durations.tsv); an unknown case
#                                       weighs 300 s. Stale numbers unbalance shards, never
#                                       drop a case
#   MJ_TEST_LIST=1                      print the cases this invocation would run and run none
#   MJ_TEST_KEEP=1                      keep each case's scratch dir and print where it is, to
#                                       debug a case; without it the dir is removed when the
#                                       case ends, fails, times out or the runner is interrupted
#   bash test/run.sh --no-skips [...]   a case that declines fails the run, unless its header
#                                       says where its subject is read instead:
#                                       "# majordomus-skip-runs-in: <job>"; CI runs the suite so
#   bash test/run.sh --no-skips --runs-in <job> [...]
#                                       only the cases that declare <job>, and there no skip is
#                                       excused: a case excused in one job is held in another
#   bash test/run.sh --verify-report <file>
#                                       exit 1 unless the report has exactly one row for every
#                                       case under test/cases/ and no other: what proves that a
#                                       sharded run left nothing out and ran nothing twice
#   MAJORDOMUS_BIN=<path>               the Rust cases drive this prebuilt executable instead
#                                       of building the crate (see rust_bin in test/lib.sh)
#   MJ_TEST_CASE_TIMEOUT=<seconds>      the bound every case runs under (default 5300). A
#                                       case that needs longer declares it itself with
#                                       "# majordomus-timeout: <seconds>"; 0 disables the
#                                       bound for a deliberate, supervised run
#   MJ_TEST_CALIBRATE=1|0               measure the runner's speed before the first case and
#                                       scale every bound by it (I5011; default 1 where CI is
#                                       set, else 0): a fixed workload is timed against the
#                                       reference .ai/repo/ci/suite.yaml records, and each
#                                       declared bound is multiplied by measured/reference,
#                                       never below 1 and never above the declared cap. A case
#                                       that reaches its bound on a runner measured slow (at
#                                       the start or again when the bound fires) is a
#                                       slow-runner timeout: run once more under the bound the
#                                       slower reading gives, reported `SLOW` if it times out
#                                       again — never `FAIL`, and never a pass either
#   MJ_TEST_CALIBRATION_MS=<ms>[,<ms>]  take this as the calibration's measurement instead of
#                                       timing the workload: the first before the first case, the
#                                       second (or the first again) when a bound fires (case 5011)
#
# Every case runs under a bound. A case that hangs is terminated, reported as `TIMEOUT` and
# the run continues: before this, one wedged case held the whole suite until CI's job timeout
# fired hours later and reported `cancelled`, which reads like infrastructure rather than the
# case that stopped. A wait with no bound is not a wait, it is a hang with a nice name.
#
# A case runs in its own repository and may read the checkout it lives in; it may not write
# into that checkout while other cases run. A case that must (the site cases build into
# site/public, the derived-artifacts case edits and regenerates a document) says so with the
# exclusive header and runs alone. The parallel phase proves the invariant: when it leaves
# `git status` of the checkout changed, the run fails naming the paths.
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=../lib/runnable.sh
. "$ROOT/lib/runnable.sh"; mj_node_env "$ROOT" || true

# A case builds repositories of its own, and git tells a hook which repository it is in
# through the environment: a pre-push hook run from a linked worktree gets GIT_DIR. A fixture
# that inherits it runs `git init`, `git branch -M`, `git commit`, `git config` and `git tag`
# in the repository the suite was started from. On 2026-10-10 that renamed a feature branch
# to master, moved master and gh-pages onto fixture commits, and left a fixture identity and
# core.bare=true in the configuration every worktree shares. So every variable git reads its
# repository from is dropped here, before a case can run: the ones git itself names, and
# five by name for a git too old to list them. The two that carry `git -c` settings stay,
# as they do when git enters another repository itself: they name no repository, and
# test/lib.sh keeps a case's git quiet through them. Case 1030 holds this and removes it to
# show what it prevents; scripts/ci/run-plan does the same for the gates it dispatches.
for mj_git_local in $(git rev-parse --local-env-vars 2>/dev/null) \
    GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR GIT_PREFIX; do
  case "$mj_git_local" in GIT_CONFIG_PARAMETERS|GIT_CONFIG_COUNT) continue ;; esac
  unset "$mj_git_local"
done
unset mj_git_local
# The interface a server binds is the operator's choice for this machine, not a case's:
# .envrc.local exports MAJORDOMUS_HTTP_HOST=0.0.0.0 where the owner wants the shared
# server on the LAN, and a case that starts a server with it inherits a wildcard bind
# and fails what it measures about the default (case 85). A case that wants another
# interface states it itself.
unset MAJORDOMUS_HTTP_HOST
# Nor is the provider session the suite runs under a case's. A suite started from inside an
# agent inherits that agent's session id, and ADR 0164 reads it as an identity the caller
# supplied: with no episode keyed by it in the fixture, every ledger line a case writes is
# stamped with no session, and case 61's closed episode named no task. The names are the
# lifecycle adapters' own column (lib/capture.sh), so a provider added there is dropped here
# too. A case that needs a provider session sets one itself, as cases 111 and 3049 do.
# shellcheck source=../lib/capture.sh
for mj_provider_var in MAJORDOMUS_PROVIDER_SESSION MJ_SESSION_KEY \
    $( (. "$ROOT/lib/capture.sh" && mj_lifecycle_session_vars) 2>/dev/null); do
  unset "$mj_provider_var"
done
unset mj_provider_var
MJ="$ROOT/bin/majordomus"; export MJ ROOT
# A case must not act on the machine it measures: a build a case starts on a machine below the
# reclaim mark would otherwise run the reaper over this machine's real worktrees
# (lib/rust_bin.sh mj_rust_reclaim). Case 276 sets its own mark against a fixture.
MAJORDOMUS_RECLAIM_BELOW_MB=0; export MAJORDOMUS_RECLAIM_BELOW_MB
# Nor may a case's build sweep the build directory every worktree of this machine shares
# (lib/rust_bin.sh mj_rust_prune_build_dir): the incremental and deps sweeps are proved
# against fixtures by cases 3080, 3196 and 3197, which set their own ages; the bound's
# eviction (mj_rust_bound_build_dir) by case 3959, which sets its own.
MAJORDOMUS_INCREMENTAL_IDLE_MIN=0; MAJORDOMUS_DEPS_IDLE_MIN=0; MAJORDOMUS_PRIVATE_BUILD_IDLE_MIN=0; MAJORDOMUS_SHARED_BUILD_EVICT_IDLE_MIN=0
export MAJORDOMUS_INCREMENTAL_IDLE_MIN MAJORDOMUS_DEPS_IDLE_MIN MAJORDOMUS_PRIVATE_BUILD_IDLE_MIN MAJORDOMUS_SHARED_BUILD_EVICT_IDLE_MIN
# Nor may a case's verdict depend on how many cargo builds other sessions run on this machine
# (lib/rust_bin.sh mj_rust_builders_check, I3825): case 3825 proves the count against a stub
# process table and unsets this itself.
MAJORDOMUS_MAX_BUILDERS=0; export MAJORDOMUS_MAX_BUILDERS
# Nor on the shell wait loops other sessions run on it (lib/doctor.sh mj_report_wait_loops,
# I4584): case 4584 starts its own loop and sets this back on.
MAJORDOMUS_WAIT_LOOPS=off; export MAJORDOMUS_WAIT_LOOPS
pass=0; fail=0; skipped=0; slow=0; failed_names=""; skipped_names=""; slow_names=""
# The status a case exits with to say it declined to run; test/lib.sh's `skip` uses it.
# Read here rather than sourced: run.sh is the runner, not a case, and the two agree on one
# number whose only job is to be neither 0 nor a failure. The number is not the declaration
# on its own: `skip` also writes the file run_case names in MJ_SKIP_MARK, because a case
# under `set -e` ends with the status of whatever command failed, and `jq -e` fails with 4.
MJ_SKIP_STATUS=4

# ---------------------------------------------------------------- one case
# Runs one case in a fresh repository. The case's output streams through; the status is
# 0 passed, 1 failed, 2 the fixture could not be set up.
# The bound one case runs under: its own "# majordomus-timeout:" header when it declares
# one, else MJ_TEST_CASE_TIMEOUT, else 5300 seconds. The slowest cases legitimately take
# about forty minutes — on CI 95_executable_reference was killed at 2415-2418 s, the 2400 this
# default used to be plus its grace, in four runs between 2026-09-20 and 2026-09-24, so what it
# costs there is at least that and not yet measured — so the default is generous; the point of
# the bound is that a wedged case ends, not that a slow one is rushed. The number is declared
# in .ai/repo/ci/suite.yaml as case_bound_seconds, and test/cases/417 holds the two together.
# It is where a case is killed, not what it may cost: on CI the suite job fails any case over
# budget.slowest_case_seconds in that file, which sits below this bound.
# Only the header block is read -- the leading run of comments, up to the first line of
# actual script. A case that builds another case in a heredoc has the header's own text in
# its body, and scanning the whole file made such a case inherit the bound it was writing
# for its fixture. The header is a declaration about this file, and it is over once the
# file starts doing something.
case_timeout() {
  local declared
  declared="$(awk '/^[[:space:]]*$/ { next }
                   /^#/ { if (match($0, /^# majordomus-timeout: *[0-9]+/)) {
                            v = $0; sub(/^# majordomus-timeout: */, "", v); sub(/[^0-9].*$/, "", v)
                            print v; exit } ; next }
                   { exit }' "$1" 2>/dev/null | head -n 1)"
  if [ -n "$declared" ]; then printf '%s\n' "$declared"; else printf '%s\n' "${MJ_TEST_CASE_TIMEOUT:-5300}"; fi
}

# The job a case's skip defers to: "# majordomus-skip-runs-in: <job>" in the header block, read
# the way the bound is, or nothing. A case declares it when the subject it cannot reach here
# is one another CI job has (409's rendered half needs the built site, which the suite runners
# do not have when it runs), and --runs-in <job> is what makes that job read it.
case_skip_runs_in() {
  awk '/^[[:space:]]*$/ { next }
       /^#/ { if (match($0, /^# majordomus-skip-runs-in: *[a-z0-9-]+/)) {
                v = $0; sub(/^# majordomus-skip-runs-in: */, "", v); sub(/[^a-z0-9-].*$/, "", v)
                print v; exit } ; next }
       { exit }' "$1" 2>/dev/null | head -n 1
}

# ---------------------------------------------------------------- the runner's speed
# I5011. On 2026-12-03 master ee6581a1e02's validate run 47113579011 had shard 3 take two hours
# for what usually takes far less, and 430_economics hit its 600 s bound at 604 s while the
# other 188 cases passed: a fixed wall-clock bound turned a slow runner into a red test. So the
# runner is measured before the first case, by a short fixed workload of the kind every case is
# made of (git repositories, commits, processes, shell arithmetic), against the reference
# .ai/repo/ci/suite.yaml records, and every bound is scaled by what it measured — at least 1,
# at most the declared cap. A bound that fires is measured again, there and then, because a
# runner that slows down during the run is the case the start's reading cannot see. A case
# that times out on a runner measured slow is a slow-runner timeout, retried once; its verdict
# is the retry's, and a retry that times out too is `SLOW`: not a failure of the case, not a
# pass, and the run is still not green, because nothing proved the case.
suite_model() { # <key>: the scalar of `  <key>:` in suite.yaml's runner_speed section
  sed -n "/^runner_speed:/,/^[^ #]/s/^  $1: *//p" "$ROOT/.ai/repo/ci/suite.yaml" 2>/dev/null \
    | head -n 1 | sed 's/[[:space:]]*#.*//'
}
SPEED_REF="$(suite_model calibration_reference_ms)"
SPEED_CAP="$(suite_model max_factor_percent)"
SPEED_SLOW="$(suite_model slow_percent)"
# A tree with no runner_speed section (a fixture that copied this runner) measures nothing and
# calls nothing slow; one that states it half or wrongly is refused rather than guessed.
SPEED_DECLARED=1
if [ -z "$SPEED_REF$SPEED_CAP$SPEED_SLOW" ]; then
  SPEED_DECLARED=0; SPEED_REF=1; SPEED_CAP=100; SPEED_SLOW=999999
fi
for mj_v in "$SPEED_REF" "$SPEED_CAP" "$SPEED_SLOW"; do
  case "$mj_v" in ''|*[!0-9]*|0) echo "run.sh: .ai/repo/ci/suite.yaml runner_speed must state calibration_reference_ms, max_factor_percent and slow_percent as positive whole numbers" >&2; exit 2 ;; esac
done
unset mj_v
# Milliseconds since the epoch, or nothing when this shell and this date have no clock finer
# than a second (bash 3.2 with BSD date): then the runner is not measured, and says so.
now_ms() {
  local t
  if [ -n "${EPOCHREALTIME:-}" ]; then t="${EPOCHREALTIME//[.,]/}"; printf '%s\n' "$(( 10#$t / 1000 ))"; return 0; fi
  t="$(date +%s%N 2>/dev/null)"
  case "$t" in ''|*[!0-9]*) return 1 ;; esac
  printf '%s\n' "$(( t / 1000000 ))"
}
# The calibration's milliseconds, or nothing when it could not be measured. `later` is the
# measurement taken when a bound fires; MJ_TEST_CALIBRATION_MS=<start>,<later> states both.
calibrate_ms() { # [start|later]
  if [ -n "${MJ_TEST_CALIBRATION_MS:-}" ]; then
    case "${1:-start}" in later) printf '%s\n' "${MJ_TEST_CALIBRATION_MS##*,}" ;; *) printf '%s\n' "${MJ_TEST_CALIBRATION_MS%%,*}" ;; esac
    return 0
  fi
  local d t0 t1 rc=0
  t0="$(now_ms)" || return 1
  d="$(mktemp -d "${TMPDIR:-/tmp}/mj-calibrate.XXXXXX")" || return 1
  ( cd "$d" && git init -q . && i=0 && x=0 &&
    while [ "$i" -lt 20 ]; do
      printf '%s\n' "$i" > "f$i" && git add "f$i" &&
        git -c user.email=t@example.com -c user.name=t -c core.hooksPath=/dev/null commit -q -m "c$i" || exit 1
      i=$((i + 1))
    done
    i=0; while [ "$i" -lt 60000 ]; do x=$(( (x * 31 + i) % 1000003 )); i=$((i + 1)); done ) >/dev/null 2>&1 || rc=1
  rm -rf "$d"
  [ "$rc" = 0 ] || return 1
  t1="$(now_ms)" || return 1
  printf '%s\n' "$(( t1 - t0 ))"
}
# measured milliseconds -> the factor, in percent: at least 100, at most the cap
speed_percent() {
  local p=$(( $1 * 100 / SPEED_REF ))
  [ "$p" -ge 100 ] || p=100
  [ "$p" -le "$SPEED_CAP" ] || p="$SPEED_CAP"
  printf '%s\n' "$p"
}
# A declared bound, scaled: 0 stays 0 (no bound), anything else rounded up.
scaled_bound() { # <seconds> <percent>
  [ "$1" = 0 ] && { echo 0; return; }
  echo $(( ($1 * $2 + 99) / 100 ))
}
# Whether calibration is on for this run.
calibrating() {
  [ "$SPEED_DECLARED" = 1 ] || return 1
  case "${MJ_TEST_CALIBRATE:-}" in 1) return 0 ;; 0) return 1 ;; esac
  [ -n "${CI:-}" ]
}
# The runner's factor now, for a bound that has just fired: the slower of the start's reading
# and a fresh one; the start's alone when calibration is off or the fresh one cannot be made.
speed_now() {
  local ms p="${MJ_TEST_RUNNER_PERCENT:-100}"
  if calibrating && ms="$(calibrate_ms later)" && [ -n "$ms" ]; then
    ms="$(speed_percent "$ms")"; [ "$ms" -le "$p" ] || p="$ms"
  fi
  printf '%s\n' "$p"
}

# The case running now, so that a runner interrupted or killed between a case's start and its
# end leaves no fixture behind (I3834). Orphaned $TMPDIR/mj-test.* were the machine's steady
# disk drain: 13 GiB of them on 2026-10-21, from runs a pre-push hook or a session had stopped.
# The case's process group is stopped first, so nothing writes into the directory as it goes.
MJ_CASE_DIR="" MJ_CASE_PID=""
case_cleanup() {
  [ -n "$MJ_CASE_PID" ] && kill -TERM "-$MJ_CASE_PID" 2>/dev/null
  [ -n "$MJ_CASE_DIR" ] && drop_case_dir "$MJ_CASE_DIR"
  MJ_CASE_DIR="" MJ_CASE_PID=""
}
trap case_cleanup EXIT
trap 'case_cleanup; trap - EXIT; exit 130' INT
trap 'case_cleanup; trap - EXIT; exit 143' TERM HUP

# Removes a case's scratch dir and its skip mark, unless MJ_TEST_KEEP asks to keep them.
drop_case_dir() {
  if [ "${MJ_TEST_KEEP:-0}" = 1 ]; then
    echo "    kept $1" >&2
  else
    rm -rf "$1" "$1.skip"
  fi
}

# Runs one case in a fresh repository. The case's output streams through; the status is
# 0 passed, 1 failed, 2 the fixture could not be set up, 3 the bound fired.
run_case() { # <case> [percent the bound is scaled by; default the run's]
  local case="$1" T rc=0 limit pid waited grace mark declined=0
  T="$(mktemp -d "${TMPDIR:-/tmp}/mj-test.XXXXXX")"
  MJ_CASE_DIR="$T"
  # where `skip` says it was called: beside the fixture rather than in it, so a case that
  # empties its own directory cannot erase the declaration, and unique because $T is
  mark="$T.skip"
  ( cd "$T" && git init -q . && git config user.email t@example.com && git config user.name t \
    && git commit -q --allow-empty -m init ) || { case_cleanup; return 2; }
  limit="$(scaled_bound "$(case_timeout "$case")" "${2:-${MJ_TEST_RUNNER_PERCENT:-100}}")"
  # a case that runs the runner itself (26 does, in a harness of its own) gets a fresh
  # serial runner, never this run's worker mode, log directory, pool or report
  #
  # Job control is enabled around the spawn, not inside it: a background job started while
  # `set -m` is on becomes the leader of a process group of its own, so the signal below
  # reaches the servers and children the case started. Turning it on inside the subshell
  # is too late -- the subshell is already in this shell's group by then, and a killed case
  # leaves its background server holding a port for the next one.
  set -m
  # the runner's own selection never reaches a case: a case that runs test/run.sh itself
  # (123, 413, 26, 94 do) would otherwise run its own shard of a suite it did not choose
  #
  # stdin is closed. Bash gives a background job /dev/null for stdin only while job control
  # is off, and it is on here, so every case inherited the runner's stdin. A case whose
  # command reads stdin (54's `session close` reads a summary) then waited for ever whenever
  # that was an open pipe: 39 minutes on 2026-10-09, with nothing printed.
  #
  # Nor its measurement of the runner: a nested runner measures nothing unless its case asks
  # (MJ_TEST_CALIBRATE=1), and writes nothing into this job's summary.
  ( cd "$T" && unset MJ_TEST_WORKER MJ_TEST_LOGDIR MJ_TEST_JOBS MJ_TEST_REPORT \
      MJ_TEST_FAILURES MJ_TEST_SHARD MJ_TEST_DURATIONS MJ_TEST_LIST \
      MJ_TEST_RUNNER_PERCENT MJ_TEST_CALIBRATION_MS GITHUB_STEP_SUMMARY \
    && T="$T" MJ_SKIP_MARK="$mark" MJ_TEST_CALIBRATE=0 bash -eu "$case" < /dev/null ) &
  pid=$!
  MJ_CASE_PID="$pid"
  set +m
  if [ "$limit" = 0 ]; then
    wait "$pid" || rc=$?
  else
    waited=0
    while kill -0 "$pid" 2>/dev/null; do
      if [ "$waited" -ge "$limit" ]; then
        # terminate the group first so the case's own EXIT traps run and release its
        # servers, then insist; a process that ignores both is reported, never waited on
        kill -TERM "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
        grace=0
        while kill -0 "$pid" 2>/dev/null && [ "$grace" -lt 10 ]; do grace=$((grace+1)); sleep 1; done
        kill -KILL "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
        echo "    the case did not finish within ${limit}s and was terminated" >&2
        MJ_CASE_PID=""; case_cleanup
        return 3
      fi
      sleep 1; waited=$((waited+1))
    done
    wait "$pid" || rc=$?
  fi
  [ -f "$mark" ] && declined=1
  MJ_CASE_PID=""; case_cleanup
  # Only two statuses mean anything to the caller besides 0: the skip the case declared, and
  # failure. A case's own exit 2 or 3 is a failure of that case and must not be read as this
  # function's "the fixture could not be set up" or "the bound fired", which are the
  # runner's own words and are returned above. A 4 is a skip only when `skip` wrote the
  # mark; a 4 without it is a command that failed with that status, and a failure.
  case "$rc" in
    0) return 0 ;;
    "$MJ_SKIP_STATUS") [ "$declined" = 1 ] && return 4; return 1 ;;
    *) return 1 ;;
  esac
}
# Runs one case as run_case does, and a bound that fires on a runner measured slow once more
# (I5011): the status is run_case's, or 5 when the retry timed out too. JUDGED_NOTE says
# `slow-runner` when there was a retry, whatever it gave.
run_judged() {
  local case="$1" rc=0 p
  JUDGED_NOTE=""
  run_case "$case" || rc=$?
  [ "$rc" = 3 ] || return "$rc"
  p="$(speed_now)"
  [ "$p" -ge "$SPEED_SLOW" ] || return 3
  JUDGED_NOTE="slow-runner"
  echo "    the runner is measured at ${p}% of the reference speed's time (slow from ${SPEED_SLOW}%): a slow-runner timeout, so the case runs once more under the bound that reading gives" >&2
  rc=0; run_case "$case" "$p" || rc=$?
  [ "$rc" = 3 ] && return 5
  return "$rc"
}
verdict() {   # name status seconds phase [note] -> counts it, prints its line, records it
  local name="$1" rc="$2" sec="$3" phase="$4" note="${5:-}"
  case "$rc" in
    0) pass=$((pass+1)); if [ -n "$note" ]; then echo "ok   $name (passed on its retry after a slow-runner timeout)"; else echo "ok   $name"; fi ;;
    2) fail=$((fail+1)); failed_names="$failed_names $name"; echo "FAIL $name (setup)" ;;
    3) fail=$((fail+1)); failed_names="$failed_names $name"; echo "TIMEOUT $name" ;;
    4) skipped=$((skipped+1)); skipped_names="$skipped_names $name"; echo "skip $name" ;;
    5) slow=$((slow+1)); slow_names="$slow_names $name"; echo "SLOW $name (slow-runner: timed out twice on a runner measured slow; not a failure of the case, and not proved)" ;;
    *) fail=$((fail+1)); failed_names="$failed_names $name"; echo "FAIL $name" ;;
  esac
  # The word the ledger reads back. A skip is written as a skip: `majordomus evidence
  # record` maps it to an outcome that does not prove, so a case that declined can never
  # enter the ledger as the proof of the claim it names. A slow-runner timeout is SLOW, which
  # proves nothing either; a fifth column says `slow-runner` for every case that was retried.
  local word; case "$rc" in 0) word=ok ;; 3) word=TIMEOUT ;; 4) word=SKIP ;; 5) word=SLOW ;; *) word=FAIL ;; esac
  if [ -n "${report:-}" ]; then
    if [ -n "$note" ]; then printf '%s\t%s\t%s\t%s\t%s\n' "$name" "$word" "$sec" "$phase" "$note" >> "$report"
    else printf '%s\t%s\t%s\t%s\n' "$name" "$word" "$sec" "$phase" >> "$report"; fi
  fi
  return 0
}

# A worker, spawned by the parallel phase for one case: the log, the status and the
# duration go into files the parent renders; the verdict line is progress, printed as the
# case finishes. It always exits 0: the case's status is the .rc file, and a non-zero exit
# here would make xargs stop dispatching the cases behind it.
if [ "${MJ_TEST_WORKER:-}" = 1 ]; then
  name="$1"; L="$MJ_TEST_LOGDIR"
  t0="$(date +%s)"
  run_judged "$ROOT/test/cases/$name.sh" > "$L/$name.log" 2>&1; rc=$?
  sec=$(( $(date +%s) - t0 ))
  printf '%s\n' "$rc" > "$L/$name.rc"; printf '%s\n' "$sec" > "$L/$name.sec"
  [ -z "$JUDGED_NOTE" ] || printf '%s\n' "$JUDGED_NOTE" > "$L/$name.note"
  case "$rc" in
    0) printf 'ok      %s  %ss%s\n' "$name" "$sec" "${JUDGED_NOTE:+ (after a slow-runner retry)}" ;;
    3) printf 'TIMEOUT %s  %ss\n' "$name" "$sec" ;;
    5) printf 'SLOW    %s  %ss\n' "$name" "$sec" ;;
    4) printf 'skip    %s  %ss\n' "$name" "$sec" ;;
    *) printf 'FAIL    %s  %ss\n' "$name" "$sec" ;;
  esac
  exit 0
fi

# Every argument names one case. Only the first was ever read, so `run.sh a b c` ran `a`,
# reported one pass and exited 0 as if `b` and `c` had passed too. A name that matches nothing
# is still a usage error, for each name rather than for the set.
if [ "${1:-}" = --verify-report ]; then
  rep="${2:-}"
  [ -f "$rep" ] || { echo "run.sh: --verify-report needs a report file, got '$rep'" >&2; exit 2; }
  want="$(for c in "$ROOT"/test/cases/*.sh; do basename "$c" .sh; done | LC_ALL=C sort)"
  have="$(cut -f1 "$rep" | LC_ALL=C sort)"
  missing="$(printf '%s\n' "$want" | LC_ALL=C comm -23 - <(printf '%s\n' "$have" | LC_ALL=C sort -u))"
  twice="$(printf '%s\n' "$have" | uniq -d)"
  unknown="$(printf '%s\n' "$have" | LC_ALL=C sort -u | LC_ALL=C comm -13 <(printf '%s\n' "$want") -)"
  bad=0
  [ -z "$missing" ] || { echo "run.sh: no row for: $(printf '%s ' $missing)"; bad=1; }
  [ -z "$twice" ] || { echo "run.sh: more than one row for: $(printf '%s ' $twice)"; bad=1; }
  [ -z "$unknown" ] || { echo "run.sh: rows for no case under test/cases/: $(printf '%s ' $unknown)"; bad=1; }
  [ "$bad" = 0 ] && echo "run.sh: the report has exactly one row for each of the $(printf '%s\n' "$want" | wc -l | tr -d ' ') cases"
  exit "$bad"
fi

# The flags come before the case names. --no-skips: a case that declines fails the run unless
# its header defers it to another job; --runs-in <job>: run exactly the cases that defer to
# <job>, where none is excused. Before --no-skips a run in which every case declined still
# exited 0, and 102 skipped "no zsh" on every CI run with nothing turning red.
no_skips=0; runs_in=""
while [ $# -gt 0 ]; do
  case "$1" in
    --no-skips) no_skips=1; shift ;;
    --runs-in)
      runs_in="${2:-}"
      case "$runs_in" in ''|*[!a-z0-9-]*) echo "run.sh: --runs-in needs a job name, got '$runs_in'" >&2; exit 2 ;; esac
      shift 2 ;;
    *) break ;;
  esac
done
[ -z "$runs_in" ] || [ "$no_skips" = 1 ] || { echo "run.sh: --runs-in reads cases whose skip is excused elsewhere; it means nothing without --no-skips" >&2; exit 2; }
# the job this run stands for, so a case that belongs to one job can tell it is in another: empty
# outside a --runs-in run (case 3220 walks its browser loop only under the ui job)
MAJORDOMUS_RUNS_IN="$runs_in"; export MAJORDOMUS_RUNS_IN

only=""
for n in "$@"; do
  [ -f "$ROOT/test/cases/$n.sh" ] || { echo "run.sh: no case matches '$n' (test/cases/$n.sh does not exist)" >&2; exit 2; }
  only="$only $n "
done
jobs="${MJ_TEST_JOBS:-1}"
case "$jobs" in ''|*[!0-9]*|0) echo "run.sh: MJ_TEST_JOBS must be a positive integer, got '$jobs'" >&2; exit 2 ;; esac
report="${MJ_TEST_REPORT:-}"
[ -n "$report" ] && : > "$report"
failures="${MJ_TEST_FAILURES:-}"
[ -n "$failures" ] && : > "$failures"

# the cases in name order, the exclusive ones told apart by their header, never by a list here
parallel_names=""; exclusive_names=""
for case in "$ROOT"/test/cases/*.sh; do
  name="$(basename "$case" .sh)"
  if [ -n "$only" ]; then case "$only" in *" $name "*) ;; *) continue ;; esac; fi
  if [ -n "$runs_in" ] && [ "$(case_skip_runs_in "$case")" != "$runs_in" ]; then continue; fi
  if grep -q '^# majordomus-exclusive:' "$case"; then exclusive_names="$exclusive_names $name"
  else parallel_names="$parallel_names $name"; fi
done
# a job no case defers to is a usage error, never an empty success: the CI step that names it
# would otherwise pass while holding nothing
if [ -n "$runs_in" ] && [ -z "$parallel_names$exclusive_names" ]; then
  echo "run.sh: no case declares '# majordomus-skip-runs-in: $runs_in'${only:+ among$only}" >&2
  exit 2
fi

# ---------------------------------------------------------------- one shard
# Longest-processing-time first: cases sorted by their recorded seconds, each dealt to the
# least-loaded of n x jobs worker slots, slot s belonging to shard s mod n so that the
# heaviest cases open one per shard rather than all on the first (four 35-minute cases on one
# runner starve each other past their timeout); then the exclusive ones, each to the shard whose
# busiest worker finishes first. Pure arithmetic over one committed file, ties broken by
# name, so every shard of a run deals the same hand and their union is the whole suite.
if [ -n "${MJ_TEST_SHARD:-}" ]; then
  me="${MJ_TEST_SHARD%%/*}"; of="${MJ_TEST_SHARD##*/}"
  case "$me/$of" in *[!0-9/]*|/*|*/) echo "run.sh: MJ_TEST_SHARD must be <i>/<n>, got '$MJ_TEST_SHARD'" >&2; exit 2 ;; esac
  [ "$me" -ge 1 ] && [ "$me" -le "$of" ] || { echo "run.sh: MJ_TEST_SHARD $MJ_TEST_SHARD is out of range" >&2; exit 2; }
  [ "$jobs" -gt 1 ] || { echo "run.sh: MJ_TEST_SHARD needs MJ_TEST_JOBS > 1" >&2; exit 2; }
  durations="${MJ_TEST_DURATIONS:-$ROOT/.ai/repo/ci/suite-durations.tsv}"
  [ -f "$durations" ] || durations=/dev/null
  tab="$(printf '\t')"
  # A case the file does not record is dealt at the recorded median, not at a guess. The guess
  # was 300 s against a median of 9: 192 unrecorded cases weighed 16 h instead of 89 min, so
  # the deal put 87 minutes on one shard and 43 on another (run 39762797718, 2026-10-22).
  unrecorded="$(awk -F'\t' '$2 ~ /^[0-9]+$/ { print $2 }' "$durations" | LC_ALL=C sort -n |
    awk '{ v[NR] = $1 } END { print (NR ? v[int((NR + 1) / 2)] : 300) }')"
  dealt="$( { for n in $parallel_names; do printf '%s\tp\n' "$n"; done
              for n in $exclusive_names; do printf '%s\te\n' "$n"; done; } |
    awk -F'\t' -v OFS='\t' -v dur="$durations" -v unk="$unrecorded" '
      BEGIN { while ((getline l < dur) > 0) { split(l, f, "\t"); if (f[2] ~ /^[0-9]+$/) d[f[1]] = f[2] } }
      { print (($1 in d) ? d[$1] : unk), $1, $2 }' |
    LC_ALL=C sort -t "$tab" -k3,3r -k1,1nr -k2,2 |
    awk -F'\t' -v N="$of" -v J="$jobs" -v me="$me" '
      $3 == "p" { b = 0; for (s = 1; s < N * J; s++) if (slot[s] < slot[b]) b = s
                  slot[b] += $1; if (b % N == me - 1) print $2; next }
      { if (!ready) { for (k = 0; k < N; k++) { m = 0; for (w = 0; w < J; w++) if (slot[w * N + k] > m) m = slot[w * N + k]; load[k] = m }; ready = 1 }
        b = 0; for (k = 1; k < N; k++) if (load[k] < load[b]) b = k
        load[b] += $1; if (b == me - 1) print $2 }')"
  keep_p=""; keep_e=""
  for n in $dealt; do
    case " $exclusive_names " in *" $n "*) keep_e="$keep_e $n" ;; *) keep_p="$keep_p $n" ;; esac
  done
  # longest first within the shard, so the deal's arithmetic is also the start order
  parallel_names="$keep_p"; exclusive_names="$keep_e"
  [ -n "${MJ_TEST_LIST:-}" ] || echo "run.sh: shard $me of $of: $(printf '%s\n' $keep_p $keep_e | grep -c .) of the suite's cases"
fi

# MJ_TEST_LIST=1: the cases this invocation would run, one per line, and nothing run
if [ -n "${MJ_TEST_LIST:-}" ]; then
  printf '%s\n' $parallel_names $exclusive_names
  exit 0
fi

# The runner's speed, once, before the first case; every worker reads it from the environment.
MJ_TEST_RUNNER_PERCENT=100
if calibrating; then
  if speed_ms="$(calibrate_ms)" && [ -n "$speed_ms" ]; then
    MJ_TEST_RUNNER_PERCENT="$(speed_percent "$speed_ms")"
    speed_line="runner speed: the calibration took ${speed_ms} ms against a reference of ${SPEED_REF} ms, so every case bound is scaled by ${MJ_TEST_RUNNER_PERCENT}% (at least 100, at most ${SPEED_CAP}; slow from ${SPEED_SLOW}%)"
  else
    speed_line="runner speed: not measured (no clock finer than a second, or the workload failed); case bounds are as declared"
  fi
  echo "run.sh: $speed_line"
  [ -z "${GITHUB_STEP_SUMMARY:-}" ] || printf '%s\n\n' "Suite ${MJ_TEST_SHARD:+shard $MJ_TEST_SHARD }$speed_line." >> "$GITHUB_STEP_SUMMARY"
fi
export MJ_TEST_RUNNER_PERCENT

if [ "$jobs" = 1 ]; then
  # ---------------------------------------------------------------- serial
  # Name order, every case streaming its own output as it runs.
  for name in $(printf '%s\n' $parallel_names $exclusive_names | LC_ALL=C sort); do
    t0="$(date +%s)"
    run_judged "$ROOT/test/cases/$name.sh"; rc=$?
    verdict "$name" "$rc" $(( $(date +%s) - t0 )) serial "$JUDGED_NOTE"
  done
else
  # ---------------------------------------------------------------- parallel
  L="$(mktemp -d "${TMPDIR:-/tmp}/mj-test-logs.XXXXXX")"
  MJ_TEST_LOGDIR="$L"; export MJ_TEST_LOGDIR
  before="$(git -C "$ROOT" status --porcelain --untracked-files=all 2>/dev/null || true)"
  # xargs bounds the pool: -P workers, one case per worker. bash 3.2 and BSD xargs both
  # have it, and no case is ever started with a bare `&`.
  if [ -n "$parallel_names" ]; then
    echo "run.sh: $(printf '%s\n' $parallel_names | wc -l | tr -d ' ') cases, $jobs at a time"
    printf '%s\n' $parallel_names | MJ_TEST_WORKER=1 xargs -n1 -P"$jobs" bash "$0"
  fi
  after="$(git -C "$ROOT" status --porcelain --untracked-files=all 2>/dev/null || true)"
  dirtied=""
  [ "$before" = "$after" ] || dirtied="$(printf '%s\n%s\n' "$before" "$after" | LC_ALL=C sort | uniq -u | sed 's/^...//' | LC_ALL=C sort -u | tr '\n' ' ')"
  if [ -n "$exclusive_names" ]; then
    echo "run.sh: $(printf '%s\n' $exclusive_names | wc -l | tr -d ' ') exclusive cases, one at a time"
    printf '%s\n' $exclusive_names | MJ_TEST_WORKER=1 xargs -n1 -P1 bash "$0"
  fi
  # the verdicts in name order; a failing case's whole log comes right before its line
  echo "run.sh: results"
  for name in $(printf '%s\n' $parallel_names $exclusive_names | LC_ALL=C sort); do
    phase=parallel; case " $exclusive_names " in *" $name "*) phase=exclusive ;; esac
    rc="$(cat "$L/$name.rc" 2>/dev/null || echo 2)"; sec="$(cat "$L/$name.sec" 2>/dev/null || echo 0)"
    [ "$rc" = 0 ] || [ "$rc" = 2 ] || [ "$rc" = 4 ] || cat "$L/$name.log" 2>/dev/null
    # the same reason, kept: a case's own words are the one account of why it failed, and a
    # job log is read by a person once while an artifact is read by the next tool (I4223)
    if [ -n "$failures" ] && [ "$rc" != 0 ] && [ "$rc" != 4 ]; then
      { printf '== %s\n' "$name"; cat "$L/$name.log" 2>/dev/null; } >> "$failures"
    fi
    verdict "$name" "$rc" "$sec" "$phase" "$(cat "$L/$name.note" 2>/dev/null)"
  done
  rm -rf "$L"
  if [ -n "$dirtied" ]; then
    fail=$((fail+1)); failed_names="$failed_names (checkout)"
    echo "FAIL run.sh: the checkout changed during the parallel phase: ${dirtied}— a case that writes into the checkout declares '# majordomus-exclusive: <reason>' and runs alone (or something else edited the checkout while the suite ran)"
  fi
fi
# --no-skips: a case that declined is a failure, unless it defers to another job and this run
# is not that job. A skip is still recorded as SKIP in the report above; what changes is
# whether the run may pass with it.
if [ "$no_skips" = 1 ]; then
  for name in $skipped_names; do
    job="$(case_skip_runs_in "$ROOT/test/cases/$name.sh")"
    if [ -n "$job" ] && [ "$job" != "$runs_in" ]; then
      echo "skip $name is excused here: its subject is read in the $job job (--no-skips --runs-in $job)"
    else
      fail=$((fail+1)); failed_names="$failed_names $name"
      if [ -n "$runs_in" ]; then
        echo "FAIL $name declined in the $runs_in job, the one place its skip is not excused (--no-skips)"
      else
        echo "FAIL $name declined, and --no-skips refuses a skip; a case whose subject only another job has declares '# majordomus-skip-runs-in: <job>'"
      fi
    fi
  done
fi
if [ "$slow" = 0 ]; then
  echo "tests: $pass passed, $fail failed, $skipped skipped"
else
  echo "tests: $pass passed, $fail failed, $skipped skipped, $slow slow-runner"
fi
[ -n "$failed_names" ] && echo "failed:$failed_names"
[ -n "$slow_names" ] && echo "slow-runner:$slow_names (timed out twice on a runner measured slow: rerun the shard; nothing in the case is known to be wrong, and nothing proved it)"
# A filter that matched nothing is not a pass. `run.sh 51_something` on a repository
# without that case printed "0 passed, 0 failed" and exited 0, and that zero was read as
# success — the same shape as a green CI that never ran the suite. Selecting a case that
# does not exist is a usage error, not an empty success.
# A case that declined counts as having run, here and below: `run.sh 09_site_mobile_first`
# on a machine without zola selects a case that exists and declines, which is neither a
# filter that matched nothing nor an empty suite.
if [ -n "$only" ] && [ "$pass" = 0 ] && [ "$fail" = 0 ] && [ "$skipped" = 0 ] && [ "$slow" = 0 ]; then
  echo "run.sh: no case matches '$only' (test/cases/$only.sh does not exist)" >&2
  exit 2
fi
[ "$pass" = 0 ] && [ "$fail" = 0 ] && [ "$skipped" = 0 ] && [ "$slow" = 0 ] && { echo "run.sh: no cases found in $ROOT/test/cases" >&2; exit 2; }
[ "$fail" = 0 ] && [ "$slow" = 0 ]
