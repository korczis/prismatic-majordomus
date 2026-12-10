# majordomus-covers: none
# majordomus-timeout: 180
# The watchdog finds the stalls of 2026-12-03 and answers each within a bound (I4009, I3182,
# docs/WATCHDOG.md). Master's validate run queued twenty hours, the v1.5.0 carrier eighteen
# hours in one state and the release currency overdue are replayed from a snapshot: each is
# overdue, the failed check is planned for one rerun and the rest for an escalation, and a
# snapshot is never acted on for real. Then a carrier whose command outlasts its deadline is
# escalated on the `watchdog` issue while it still runs, once, and a carrier whose command
# fails is escalated with its exit code — against a `gh` that records what it was asked.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share"

R="$T/repo"
mkdir -p "$R"
(
  cd "$R" || exit
  git init -q .
  git config user.email t@example.com
  git config user.name t
  "$MJ" init >/dev/null
  git add -A && git commit -qm base
)
cp "$ROOT/test/fixtures/watchdog/stalls-20261203.json" "$R/stalls.json"
mkdir -p "$T/state" "$T/bin"
# GitHub is the network: this gh answers the REST calls the escalation makes and logs them
cat > "$T/bin/gh" <<'GH'
#!/bin/sh
printf '%s\n' "$*" >> "$GH_LOG"
case "$*" in
  *"-X POST repos/{owner}/{repo}/issues -f"*) echo '{"number": 7}' ;;
  *"issues/7/comments -f body="*) echo '{"html_url": "https://github.com/o/r/issues/7#c1"}' ;;
  *"-X POST"*"labels"*) echo '[]' ;;
  *"-X DELETE"*) echo '{}' ;;
  *"issues?labels=watchdog"*) echo '[]' ;;
  *"comments?per_page"*) echo '[]' ;;
  *"repos/{owner}/{repo}") echo '{"owner": {"login": "owner"}}' ;;
  *) echo '{"workflow_runs": []}' ;;
esac
GH
chmod +x "$T/bin/gh"
export GH_LOG="$T/gh.log"
: > "$GH_LOG"
mj() { ( cd "$R" && PATH="$T/bin:$PATH" XDG_STATE_HOME="$T/state" MAJORDOMUS_HTTP_HOST=127.0.0.1 "$RB" "$@" ); }

# ---------------------------------------------------------------- the stalls of December
expect_exit 10 mj watchdog status --observed stalls.json
expect_grep '4 stalled of 6 waiting item'
expect_grep 'OVERDUE +trunk_run +validate on master .*`queued` 20h16m / 2h00m'
expect_grep 'OVERDUE +carrier +carrier release-v1.5.0 .*`waiting for master ci` 17h52m / 4h00m'
expect_grep 'OVERDUE +release'
expect_grep 'FAILED +trunk_run .*-> rerun 47113579011 once'
expect_grep 'waiting +trunk_run +validate on master .*`in_progress`'

expect_exit 0 mj watchdog act --dry-run --observed stalls.json
expect_grep 'act +planned +trunk_run:47113579011:failed:1 would rerun the failed jobs'
expect_grep 'act +planned +carrier:release-v1.5.0:waiting-for-master-ci'
expect_no_grep 'act +(rerun|escalated)'
[ ! -s "$GH_LOG" ] || { echo "    a dry run asked GitHub: $(cat "$GH_LOG")"; exit 1; }
expect_exit 13 mj watchdog act --observed stalls.json
expect_grep 'only with dry_run'

# ---------------------------------------------------------------- a carrier that overstays
expect_exit 0 mj watchdog carry --name landing-1 --state "waiting for master ci" --deadline 1 -- sleep 4
expect_grep 'carry +escalated carrier:landing-1:waiting-for-master-ci'
grep -q 'issues/7/comments -f body=@owner ' "$GH_LOG" || { echo "    the escalation named nobody: $(cat "$GH_LOG")"; exit 1; }
[ "$(grep -c 'issues/7/comments -f body=' "$GH_LOG")" = 1 ] || { echo "    escalated more than once: $(cat "$GH_LOG")"; exit 1; }
jq -e '.state == "waiting for master ci" and .deadline == 1' "$T/state/majordomus/carriers/landing-1.json" >/dev/null \
  || { echo "    the carrier's record: $(cat "$T/state/majordomus/carriers/landing-1.json")"; exit 1; }

# ---------------------------------------------------------------- a carrier whose step fails
: > "$GH_LOG"
expect_exit 3 mj watchdog carry --name landing-1 --state "tagging" --deadline 1h -- sh -c 'exit 3'
expect_grep 'carry +escalated carrier:landing-1:failed-in-tagging'
jq -e '.state == "failed in tagging (exit 3)"' "$T/state/majordomus/carriers/landing-1.json" >/dev/null \
  || { echo "    the carrier's record: $(cat "$T/state/majordomus/carriers/landing-1.json")"; exit 1; }
