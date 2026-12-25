# majordomus-covers: none
# The CI queue janitor cancels the runs that decide nothing and gives a starved master its
# runners, as a declared mechanism (I5010).
#
# On 2026-12-03 the account ran about three hosted jobs at once while 15 to 17 runs queued for
# hours and master's validate waited about 20 h; six of the queued runs were a superseded head or
# a second run of one commit, and an agent's hand cancel was refused as an ad hoc destructive
# act. `scripts/ci/release-path janitor` (the release path's schedule) reads the forge into one
# snapshot, the typed capability integration.ci_janitor (`majordomus prs janitor`) decides, and
# the adapter acts. This case feeds the adapter a stub `gh`, offline, drives the real executable,
# and reads what it asked the forge to do:
#
#   1  the queue of that day, cut down: a superseded validate and pr-meta run are cancelled, of
#      two runs of one commit the waiting one is, and master's runs, the schedule, the record
#      branch, the release workflow, a train top's current head and the caller are not; each
#      act and the trunk's wait reach the job summary
#   2  master's validate queued past master_wait_minutes: the pull-request validates holding no
#      runner yield — labelled ci:yielded, told why, cancelled — a train top and a run with jobs
#      running do not, one whose pull request cannot be labelled is left running, and `resume`
#      with that decision re-requests nothing
#   3  without the decision resume works as before: the starved hold is the decision's alone
#   4  an executable that does not answer `prs janitor`, a forge that cannot be read, and a
#      decision that fails each touch nothing and say why; nothing fails the job
#   5  the executable is found without --bin: master's newest built majordomus-exe artifact
#   6  the wiring: the schedule runs the janitor before resume and hands resume its decision,
#      and the model states the janitor's policy
#   7  resume does not re-request the waiting duplicate the janitor cancelled beside a run in
#      progress (or a green one) of the same head, which the next tick would only cancel again;
#      a head whose only run was cancelled is still re-requested
. "$ROOT/test/lib.sh"
RP="$ROOT/scripts/ci/release-path"
MODEL="$ROOT/.ai/repo/ci/release-path.yaml"
WF="$ROOT/.github/workflows/release-path.yml"
MJBIN="$(rust_bin)" || rust_bin_exit $?

FX="$T/fx"; LOG="$T/gh.log"; mkdir -p "$T/bin" "$FX"
cat > "$T/bin/gh" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$*" >> "$GH_STUB_LOG"
[ ! -f "$GH_STUB_FX/down" ] || { echo "HTTP 503: the forge is down" >&2; exit 1; }
[ "$1" = api ] || { echo "stub gh: only api" >&2; exit 1; }
shift
case "$*" in
  "-X POST repos/o/r/issues/"*"/labels -f"*)
    [ ! -f "$GH_STUB_FX/label-post.down" ] || { echo "HTTP 403: Resource not accessible by integration" >&2; exit 1; }
    echo '{}' ;;
  "-X POST "*) echo '{}' ;;
  "-X DELETE "*) echo '[]' ;;
  *"/actions/runs?status="*)
    a="$*"; s="${a#*status=}"; s="${s%%&*}"
    if [ -f "$GH_STUB_FX/runs-$s.json" ]; then cat "$GH_STUB_FX/runs-$s.json"; else echo '{"workflow_runs":[]}'; fi ;;
  *"/pulls?state=open"*) if [ -f "$GH_STUB_FX/pulls.json" ]; then cat "$GH_STUB_FX/pulls.json"; else echo '[]'; fi ;;
  *"/jobs?"*)
    id="${*%/jobs*}"; id="${id##*/}"
    if [ -f "$GH_STUB_FX/jobs-$id.json" ]; then cat "$GH_STUB_FX/jobs-$id.json"; else echo '{"jobs":[]}'; fi ;;
  *"/actions/workflows/validate.yml/runs?"*"head_sha="*)
    sha="${*#*head_sha=}"; sha="${sha%%&*}"
    if [ -f "$GH_STUB_FX/vruns-$sha.json" ]; then cat "$GH_STUB_FX/vruns-$sha.json"; else echo '{"workflow_runs":[]}'; fi ;;
  *"/actions/workflows/"*"/runs?"*) echo '{"workflow_runs":[]}' ;;
  *"/pulls/"[0-9]*)
    n="${*##*/pulls/}"
    if [ -f "$GH_STUB_FX/pull-$n.json" ]; then cat "$GH_STUB_FX/pull-$n.json"; else echo "HTTP 404: no pull $n" >&2; exit 1; fi ;;
  *"/issues?labels="*) if [ -f "$GH_STUB_FX/issues.json" ]; then cat "$GH_STUB_FX/issues.json"; else echo '[]'; fi ;;
  *"/actions/artifacts?name=majordomus-exe"*)
    if [ -f "$GH_STUB_FX/artifacts.json" ]; then cat "$GH_STUB_FX/artifacts.json"; else echo '{"artifacts":[]}'; fi ;;
  *"/actions/artifacts/"*"/zip") cat "$GH_STUB_FX/exe.zip" ;;
  *"/releases/latest") echo '{"tag_name":"v0.0.0"}' ;;
  *"/releases/tags/"*) echo '{"assets":[]}' ;;
  *) echo "stub gh: no answer for: $*" >&2; exit 1 ;;
esac
STUB
chmod +x "$T/bin/gh"

SUMMARY="$T/summary.md"
rp() {
  : > "$LOG"; : > "$SUMMARY"
  env -u GITHUB_ACTIONS -u GITHUB_REPOSITORY -u MAJORDOMUS_BIN GITHUB_STEP_SUMMARY="$SUMMARY" \
    PATH="$T/bin:$PATH" GH_STUB_LOG="$LOG" GH_STUB_FX="$FX" MJ_RELEASE_PATH_CANCEL_WAIT=0 \
    "$RP" "$@" --repo o/r
}
# one run, as GitHub lists it: id, workflow file, event, branch, sha, status, created, pr
run() {
  local pr=""
  [ -z "${8:-}" ] || pr="{\"number\":$8}"
  printf '{"id":%s,"path":".github/workflows/%s","event":"%s","head_branch":"%s","head_sha":"%s","status":"%s","created_at":"%s","html_url":"https://example.invalid/runs/%s","triggering_actor":{"login":"someone"},"pull_requests":[%s]}' \
    "$1" "$2" "$3" "$4" "$5" "$6" "$7" "$1" "$pr"
}
runs() { local s="$1"; shift; local IFS=,; printf '{"workflow_runs":[%s]}' "$*" > "$FX/runs-$s.json"; }
pull() { # number sha branch [label]
  local l=""; [ -z "${4:-}" ] || l="{\"name\":\"$4\"}"
  printf '{"number":%s,"head":{"sha":"%s","ref":"%s"},"labels":[%s]}' "$1" "$2" "$3" "$l"
}
pulls() { local IFS=,; printf '[%s]' "$*" > "$FX/pulls.json"; }
reset() { rm -rf "${FX:?}"/*; }
wrote() { grep -c -- "$1" "$LOG" || true; }
# the clock the adapter reads is the real one, so the fixture's times are set relative to it
ago() { # <minutes> -> RFC 3339 UTC, that long ago
  local t=$(( $(date +%s) - $1 * 60 ))
  date -u -d "@$t" +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || date -u -r "$t" +%Y-%m-%dT%H:%M:%SZ
}

# ---------------------------------------------------------------- 1. dead weight
reset
runs queued "$(run 1 validate.yml pull_request feature/a old queued "$(ago 300)" 7)" \
            "$(run 2 pr-meta.yml pull_request_target feature/a old queued "$(ago 300)" 7)" \
            "$(run 3 validate.yml pull_request feature/a new queued "$(ago 200)" 7)" \
            "$(run 5 validate.yml push master m1 queued "$(ago 10)")" \
            "$(run 6 release.yml push v9.9.9 r queued "$(ago 10)")" \
            "$(run 7 validate.yml workflow_dispatch release/record-v9.9.9 r queued "$(ago 10)")" \
            "$(run 8 validate.yml pull_request integration/top top queued "$(ago 60)" 9)" \
            "$(run 10 validate.yml schedule master m0 queued "$(ago 600)")"
runs pending "$(run 4 validate.yml pull_request feature/a new pending "$(ago 100)" 7)" \
             "$(run 900 release-path.yml schedule master m0 pending "$(ago 1)")"
runs in_progress "$(run 11 validate.yml pull_request feature/b b in_progress "$(ago 30)" 12)"
pulls "$(pull 7 new feature/a)" "$(pull 9 top integration/top train)" "$(pull 12 b feature/b)"
expect_exit 0 rp janitor --self 900 --bin "$MJBIN" --decision "$T/d1.json" || { echo "    the janitor failed the job"; exit 1; }
for id in 1 2 3; do
  [ "$(wrote "^api -X POST repos/o/r/actions/runs/$id/cancel")" = 1 ] || { echo "    run $id was not cancelled:"; cat "$LOG"; exit 1; }
done
for id in 4 5 6 7 8 10 11 900; do
  [ "$(wrote "actions/runs/$id/cancel")" = 0 ] || { echo "    run $id was cancelled, and nothing may touch it:"; cat "$LOG"; exit 1; }
done
[ "$(wrote '/labels')" = 0 ] || { echo "    a superseded or duplicate run was labelled to run again"; exit 1; }
grep -q 'superseded: #7 moved from old to new' "$SUMMARY" || { echo "    the summary does not say why run 1 went:"; cat "$SUMMARY"; exit 1; }
grep -q '| 3 | #7 | cancel | duplicate: run 4 ' "$SUMMARY" || { echo "    the summary does not say run 3 was the duplicate"; cat "$SUMMARY"; exit 1; }
grep -q "the trunk's validate run 5 has waited [0-9]* min" "$SUMMARY" || { echo "    the summary does not say how long master waited"; cat "$SUMMARY"; exit 1; }
grep -q 'past the bound' "$SUMMARY" && { echo "    master waiting 10 min was called starved"; exit 1; }
grep -q '3 run(s) cancelled or yielded' "$SUMMARY" || { echo "    the summary does not count the acts"; cat "$SUMMARY"; exit 1; }
expect_grep 'kept   run 8: #9 is labelled train, a train top' || { echo "    the train top's run was not said kept"; exit 1; }
[ "$(jq -r '.trunk_starved' "$T/d1.json")" = false ] || { echo "    the decision was not written for resume"; exit 1; }
# the snapshot carried what the forge said: the run in progress had its jobs asked
[ "$(wrote 'actions/runs/11/jobs')" = 1 ] || { echo "    the jobs of a validate run in progress were not read"; exit 1; }

# ---------------------------------------------------------------- 2. a starved trunk
reset
runs queued "$(run 21 validate.yml pull_request feature/a a queued "$(ago 50)" 7)" \
            "$(run 22 validate.yml pull_request integration/top top queued "$(ago 50)" 9)" \
            "$(run 23 pr-meta.yml pull_request_target feature/a a queued "$(ago 50)" 7)"
runs in_progress "$(run 24 validate.yml pull_request feature/b b in_progress "$(ago 80)" 12)" \
                 "$(run 25 validate.yml push master m in_progress "$(ago 90)")"
printf '{"jobs":[{"status":"completed","created_at":"%s"},{"status":"in_progress","created_at":"%s"}]}' "$(ago 80)" "$(ago 79)" > "$FX/jobs-24.json"
printf '{"jobs":[{"status":"completed","created_at":"%s"},{"status":"queued","created_at":"%s"}]}' "$(ago 90)" "$(ago 45)" > "$FX/jobs-25.json"
pulls "$(pull 7 a feature/a)" "$(pull 9 top integration/top train)" "$(pull 12 b feature/b)"
expect_exit 0 rp janitor --self 900 --bin "$MJBIN" --decision "$T/d2.json" || { echo "    the janitor failed the job"; exit 1; }
[ "$(wrote 'actions/runs/21/cancel')" = 1 ] || { echo "    a queued pull-request validate did not yield to a starved master:"; cat "$LOG"; exit 1; }
[ "$(wrote 'issues/7/labels -f labels\[\]=ci:yielded')" = 1 ] || { echo "    the yielded pull request was not labelled ci:yielded:"; cat "$LOG"; exit 1; }
grep -q "^api -X POST repos/o/r/issues/7/comments -f body=Validate run 21 of this pull request yielded to the trunk's verdict: master's validate run 25 has waited 4[0-9] min" "$LOG" \
  || { echo "    the yielded pull request was not told why:"; cat "$LOG"; exit 1; }
for id in 22 23 24 25; do
  [ "$(wrote "actions/runs/$id/cancel")" = 0 ] || { echo "    run $id yielded, and it may not"; cat "$LOG"; exit 1; }
done
grep -q 'past the bound: queued pull-request validates yield to it' "$SUMMARY" || { echo "    the summary does not say master is starved"; cat "$SUMMARY"; exit 1; }
grep -q '| 21 | #7 | yield | ' "$SUMMARY" || { echo "    the summary does not list the yield"; cat "$SUMMARY"; exit 1; }
# a pull request that cannot be labelled does not yield: no label-keyed reader would re-request it
: > "$FX/label-post.down"
expect_exit 0 rp janitor --self 900 --bin "$MJBIN" --decision "$T/d2b.json" || { echo "    the janitor failed the job"; exit 1; }
[ "$(wrote 'actions/runs/21/cancel')" = 0 ] || { echo "    a run whose pull request could not be labelled was cancelled:"; cat "$LOG"; exit 1; }
expect_grep 'left   run 21 [(]#7[)]: it could not be labelled ci:yielded, so it does not yield' || { echo "    the janitor did not say run 21 was left"; exit 1; }
grep -q '| 21 | #7 | yield | .* | left: not labelled |' "$SUMMARY" || { echo "    the summary does not say run 21 was left"; cat "$SUMMARY"; exit 1; }
rm -f "$FX/label-post.down"
# resume holds while master is starved
printf '[{"number":7,"pull_request":{}}]' > "$FX/issues.json"
expect_exit 0 rp resume --self 900 --decision "$T/d2.json"
expect_grep "master's validate is starved \\(run 25, 4[0-9] min\\); the runs that yielded wait" || { echo "    resume did not hold for a starved master"; exit 1; }
[ "$(wrote '^api')" = 0 ] || { echo "    resume asked the forge while master was starved:"; cat "$LOG"; exit 1; }

# ---------------------------------------------------------------- 3. resume without a starved decision
expect_exit 0 rp resume --self 900 --decision "$T/d1.json"
[ "$(wrote 'issues?labels=')" = 1 ] || { echo "    resume with a decision that is not starved did not read the yielded pull requests"; cat "$LOG"; exit 1; }
expect_exit 0 rp resume --self 900 --decision "$T/no-such-decision.json"
[ "$(wrote 'issues?labels=')" = 1 ] || { echo "    resume without a decision file did not run as before"; exit 1; }

# ---------------------------------------------------------------- 4. nothing that decides, nothing touched
cat > "$T/bin/old-majordomus" <<'EOF'
#!/bin/sh
echo "error: unrecognized subcommand 'janitor'" >&2; exit 2
EOF
chmod +x "$T/bin/old-majordomus"
expect_exit 0 rp janitor --self 900 --bin "$T/bin/old-majordomus" || { echo "    an old executable failed the job"; exit 1; }
expect_grep 'does not answer `prs janitor`' || { echo "    an old executable was not named"; exit 1; }
[ "$(wrote '^api -X')" = 0 ] || { echo "    an executable that cannot decide still acted:"; cat "$LOG"; exit 1; }
grep -q 'Nothing was touched: no executable decides' "$SUMMARY" || { echo "    the summary does not say why nothing was touched"; exit 1; }
# a decision that fails
cat > "$T/bin/broken-majordomus" <<'EOF'
#!/bin/sh
case "$*" in *--help*) exit 0 ;; esac
echo "the snapshot is not one" >&2; exit 12
EOF
chmod +x "$T/bin/broken-majordomus"
expect_exit 0 rp janitor --self 900 --bin "$T/bin/broken-majordomus"
expect_grep 'majordomus prs janitor failed: the snapshot is not one' || { echo "    a failed decision was not said"; exit 1; }
[ "$(wrote '^api -X')" = 0 ] || { echo "    a failed decision still acted"; exit 1; }
# a forge that cannot be read
: > "$FX/down"
expect_exit 0 rp janitor --self 900 --bin "$MJBIN" || { echo "    an unreadable forge failed the job"; exit 1; }
expect_grep 'the janitor touched nothing' || { echo "    an unreadable forge was not said"; exit 1; }
rm -f "$FX/down"
# open pull requests that cannot be read
mv "$FX/pulls.json" "$FX/pulls.saved"; printf 'not json' > "$FX/pulls.json"
expect_exit 0 rp janitor --self 900 --bin "$MJBIN"
expect_grep 'the open pull requests were not JSON; the janitor touched nothing' || { echo "    unreadable pull requests were not said"; exit 1; }
mv "$FX/pulls.saved" "$FX/pulls.json"

# ---------------------------------------------------------------- 5. master's built executable
if command -v zip >/dev/null 2>&1; then
  mkdir -p "$T/art" && cp "$MJBIN" "$T/art/majordomus" && chmod -x "$T/art/majordomus"
  ( cd "$T/art" && zip -q "$FX/exe.zip" majordomus )
  printf '{"artifacts":[{"id":31,"expired":false,"created_at":"2026-12-03T10:00:00Z","workflow_run":{"head_branch":"master"}},{"id":32,"expired":false,"created_at":"2026-12-03T11:00:00Z","workflow_run":{"head_branch":"feature/x"}}]}' > "$FX/artifacts.json"
  expect_exit 0 rp janitor --self 900 --decision "$T/d5.json"
  expect_grep "decided by master's built executable \\(artifact 31\\)" || { echo "    master's artifact was not used"; exit 1; }
  [ "$(wrote 'actions/artifacts/32')" = 0 ] || { echo "    a branch's artifact was downloaded"; exit 1; }
  [ "$(wrote 'actions/runs/21/cancel')" = 1 ] || { echo "    the artifact's decision was not carried out"; exit 1; }
fi
# no artifact and a release without the capability: nothing decides
rm -f "$FX/artifacts.json"
expect_exit 0 rp janitor --self 900
expect_grep "neither master's built executable" || { echo "    the absence of an executable was not said"; exit 1; }
[ "$(wrote '^api -X')" = 0 ] || { echo "    nothing decided, and something was done"; exit 1; }
# a launcher is no built executable: it is refused before it is asked, naming the fix (I4914)
printf '#!/bin/sh\n# Generated by the Majordomus installer. Reinstalling rewrites it.\necho ran > "%s"\n' "$T/launcher.ran" > "$T/launcher"
chmod +x "$T/launcher"
expect_exit 0 rp janitor --self 900 --bin "$T/launcher" || { echo "    the janitor failed the job on a launcher"; exit 1; }
expect_grep 'is a Majordomus launcher, not the executable' || { echo "    the launcher was not named as the reason"; exit 1; }
[ ! -e "$T/launcher.ran" ] || { echo "    the janitor ran the launcher it refuses"; exit 1; }
[ "$(wrote '^api -X')" = 0 ] || { echo "    a launcher decided nothing, and something was done"; exit 1; }

# ---------------------------------------------------------------- 7. a cancelled duplicate stays cancelled
reset
printf '[{"number":20,"pull_request":{}},{"number":21,"pull_request":{}}]' > "$FX/issues.json"
printf '{"state":"open","draft":false,"head":{"sha":"dup20"},"labels":[{"name":"ci:yielded"}]}' > "$FX/pull-20.json"
printf '{"state":"open","draft":false,"head":{"sha":"solo21"},"labels":[{"name":"ci:yielded"}]}' > "$FX/pull-21.json"
printf '{"workflow_runs":[%s,%s]}' \
  '{"id":501,"status":"in_progress","conclusion":null,"created_at":"2026-12-10T10:00:00Z"}' \
  '{"id":502,"status":"completed","conclusion":"cancelled","created_at":"2026-12-10T10:05:00Z"}' > "$FX/vruns-dup20.json"
printf '{"workflow_runs":[{"id":503,"status":"completed","conclusion":"cancelled","created_at":"2026-12-10T10:00:00Z"}]}' > "$FX/vruns-solo21.json"
expect_exit 0 rp resume --self 900 || exit 1
[ "$(wrote '^api -X POST repos/o/r/actions/runs/502/rerun')" = 0 ] \
  || { echo "    resume re-requested the duplicate the janitor cancelled beside run 501:"; cat "$LOG"; exit 1; }
expect_grep 'drop   #20: validate run 501 of dup20 still judges it' || { echo "    resume did not say why #20 was not re-requested"; exit 1; }
[ "$(wrote '^api -X POST repos/o/r/actions/runs/503/rerun-failed-jobs$')" = 1 ] \
  || { echo "    resume did not re-request the cancelled jobs of #21's only run:"; cat "$LOG"; exit 1; }

# ---------------------------------------------------------------- 6. the wiring and the model
grep -q 'run: scripts/ci/release-path janitor --self "$GITHUB_RUN_ID" --decision "$RUNNER_TEMP/janitor.json"' "$WF" \
  || { echo "    release-path.yml does not run the janitor with a decision file"; exit 1; }
grep -q 'run: scripts/ci/release-path resume --self "$GITHUB_RUN_ID" --decision "$RUNNER_TEMP/janitor.json"' "$WF" \
  || { echo "    release-path.yml does not hand resume the janitor's decision"; exit 1; }
j="$(grep -n 'release-path janitor' "$WF" | head -n 1 | cut -d: -f1)"; r="$(grep -n 'release-path resume' "$WF" | head -n 1 | cut -d: -f1)"
[ "$j" -lt "$r" ] || { echo "    the janitor does not run before resume"; exit 1; }
grep -qx '  workflows: .github/workflows/validate.yml,.github/workflows/pr-meta.yml' "$MODEL" \
  || { echo "    the model does not govern validate and pr-meta"; exit 1; }
grep -Eqx '  master_wait_minutes: [0-9]+' "$MODEL" || { echo "    the model does not state master_wait_minutes"; exit 1; }
echo "    ok: superseded and duplicate runs cancelled, a starved master yielded to, nothing protected touched, a cancelled duplicate not re-requested"
