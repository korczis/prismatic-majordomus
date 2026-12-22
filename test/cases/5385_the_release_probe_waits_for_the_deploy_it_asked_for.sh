# majordomus-covers: none
# The release's live probe waits for the deploy it asked for, not for a fixed ten minutes (I5339).
# Rule: project.the-site-offers-the-release-it-published.
#
# On 2026-12-22 v1.5.1 was published correctly and its release run went red twice. The `live` job
# gave the pages run the publish had dispatched ten minutes; that run waited 51 minutes in the
# Actions queue, so the probe read the previous homepage and failed. The pages run then deployed
# and its own `release-live` step read the CDN 54 s after the push, still the previous homepage,
# and failed too; minutes later the homepage named 1.5.1. Held here, with a gh on PATH that
# answers `gh run list` from a sequence of files, no network and no browser:
#   1  --after-pages waits while the dispatched pages run is queued or in progress, and a run
#      that ends in failure is a FAIL (10) naming the run
#   2  a run that concludes success is followed by the reading of the site
#   3  a pages run dispatched before the time is not the one waited for
#   4  no run concluding within --pages-wait is NOT DETERMINED (12), never a pass
#   5  a listing that cannot be read five times in a row is 12; a malformed time is usage (2)
#   6  the workflows are wired: publish records when it asked for pages, `live` waits for that
#      run with a bound inside its job's, and pages' release-live reads again for the CDN
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq is not installed"
PROBE="$ROOT/scripts/release-probe"
[ -x "$PROBE" ] || { echo "    scripts/release-probe is missing or not executable"; exit 1; }

S="$(mktemp -d "${TMPDIR:-/tmp}/mj5385.XXXXXX")"; trap 'rm -rf "$S"' EXIT
mkdir -p "$S/bin" "$S/seq"
# gh run list answers the next file of $S/seq (1.json, 2.json, ...) and repeats the last one;
# a file holding `unreadable` makes gh fail. Every call is counted in $S/calls.
cat > "$S/bin/gh" <<'GH'
#!/usr/bin/env bash
[ "${1:-} ${2:-}" = "run list" ] || exit 1
d="$MJ5385_SEQ"; n=$(( $(cat "$d/../calls" 2>/dev/null || echo 0) + 1 )); echo "$n" > "$d/../calls"
f="$d/$n.json"; [ -f "$f" ] || f="$(ls "$d"/*.json | sort -V | tail -1)"
[ "$(cat "$f")" != unreadable ] || exit 1
cat "$f"
GH
chmod +x "$S/bin/gh"
runs() {   # <n> <json>: the n-th answer of gh run list
  printf '%s\n' "$2" > "$S/seq/$1.json"
}
reset() { rm -f "$S/seq/"*.json "$S/calls"; }
AT=2026-12-22T04:03:14Z
probe() {
  PATH="$S/bin:$PATH" MJ5385_SEQ="$S/seq" MJ_RP_PAGES_POLL=0 CI= \
    "$PROBE" --repo o/r --url http://127.0.0.1:9 --out "$S/out" "$@"
}
older='{"databaseId":100,"createdAt":"2026-12-22T01:32:55Z","status":"completed","conclusion":"success"}'
run() {   # <status> [conclusion]: the pages run the release dispatched
  printf '{"databaseId":200,"createdAt":"2026-12-22T04:03:19Z","status":"%s","conclusion":"%s"}' "$1" "${2:-}"
}

# ---------------------------------------------------------------- 1. a failed deploy is named
reset
runs 1 "[$older]"
runs 2 "[$(run queued),$older]"
runs 3 "[$(run in_progress),$older]"
runs 4 "[$(run completed failure),$older]"
expect_exit 10 probe --after-pages "$AT"
expect_grep 'FAIL the pages run 200 dispatched at or after 2026-12-22T04:03:14Z ended failure'
expect_grep 'actions/runs/200'
[ "$(cat "$S/calls")" = 4 ] || { echo "    the probe did not wait through queued and in_progress: $(cat "$S/calls") reading(s)"; exit 1; }
echo "    queued, in progress, then failure: waited through both and refused, naming run 200 (exit 10)"

# ---------------------------------------------------------------- 2. a successful deploy is read
reset
runs 1 "[$(run in_progress),$older]"
runs 2 "[$(run completed success),$older]"
got=0; LAST_OUT="$(probe --after-pages "$AT" 2>&1)" || got=$?
expect_grep 'the pages run 200 dispatched at or after 2026-12-22T04:03:14Z concluded success'
expect_no_grep 'FAIL the pages run'
[ "$got" != 10 ] || { echo "    a deploy that succeeded was refused as one that failed:"; echo "$LAST_OUT"; exit 1; }
echo "    in progress, then success: the site is read next (exit $got from the reading, not the deploy)"

# ---------------------------------------------------------------- 3. an older run is not the one
reset
runs 1 "[$older]"
expect_exit 12 probe --after-pages "$AT" --pages-wait 0
expect_grep 'NOT DETERMINED — no pages run dispatched at or after 2026-12-22T04:03:14Z concluded within 0s'
expect_no_grep 'pages run 100'
echo "    a pages run dispatched before the release asked is not waited for, nor counted as its deploy"

# ---------------------------------------------------------------- 4. the bound is NOT DETERMINED
reset
runs 1 "[$(run in_progress),$older]"
expect_exit 12 probe --after-pages "$AT" --pages-wait 0
expect_grep 'last reading: 200 in_progress'
echo "    a deploy still running past --pages-wait is NOT DETERMINED (12), never a pass"

# ---------------------------------------------------------------- 5. unreadable and usage
reset
runs 1 unreadable
expect_exit 12 probe --after-pages "$AT"
expect_grep 'could not be read \(gh run list\), five times in a row'
[ "$(cat "$S/calls")" = 5 ] || { echo "    an unreadable listing was not retried five times: $(cat "$S/calls")"; exit 1; }
expect_exit 2 probe --after-pages "22 Dec 2026 04:03"
expect_grep 'takes a UTC time as YYYY-MM-DDTHH:MM:SSZ'
expect_exit 2 probe --after-pages "$AT" --pages-wait soon
echo "    an unreadable listing is 12 after five tries; a malformed time or bound is usage (2)"

# ---------------------------------------------------------------- 6. the workflows are wired
W="$ROOT/.github/workflows"
awk '/- name: ask Pages to publish the default branch/{f=1} f && /requested_at=/{print "ok"; exit}' "$W/release.yml" | grep -q ok \
  || { echo "    the publish job does not record when it asked for pages"; exit 1; }
grep -q 'pages_requested_at: \${{ steps.pages.outputs.requested_at }}' "$W/release.yml" \
  || { echo "    publish does not hand the time it asked for pages to its dependants"; exit 1; }
live="$(awk '/^  live:/{f=1; next} f && /^  [a-z]/{exit} f' "$W/release.yml")"
printf '%s\n' "$live" | grep -q -- '--after-pages "\$PAGES_REQUESTED_AT"' \
  || { echo "    live does not wait for the pages run the publish asked for"; exit 1; }
printf '%s\n' "$live" | grep -q 'PAGES_REQUESTED_AT: \${{ needs.publish.outputs.pages_requested_at }}' \
  || { echo "    live does not read the time from the publish job"; exit 1; }
printf '%s\n' "$live" | grep -qE '^      actions: read' \
  || { echo "    live cannot read the pages runs: no actions: read"; exit 1; }
job="$(printf '%s\n' "$live" | sed -n 's/^    timeout-minutes: \([0-9]*\)$/\1/p' | head -1)"
step="$(printf '%s\n' "$live" | sed -n 's/^        timeout-minutes: \([0-9]*\)$/\1/p' | sed -n 2p)"
pw="$(printf '%s\n' "$live" | sed -n 's/.*--pages-wait \([0-9]*\).*/\1/p')"
[ -n "$job" ] && [ -n "$step" ] && [ -n "$pw" ] \
  || { echo "    could not read live's bounds (job ${job:-?}, step ${step:-?}, --pages-wait ${pw:-?})"; exit 1; }
[ $(( pw + 600 )) -le $(( step * 60 )) ] && [ "$step" -lt "$job" ] && [ "$job" -le 360 ] \
  || { echo "    live's bounds do not nest: --pages-wait ${pw}s + 600s, step ${step} min, job ${job} min (GitHub's ceiling is 360)"; exit 1; }
awk '/- name: the release it offers/{f=1} f && /run: scripts\/pages release-live --wait [1-9]/{print "ok"; exit}' "$W/pages.yml" | grep -q ok \
  || { echo "    the pages workflow reads release-live once, with no time for the CDN"; exit 1; }
echo "    publish records the request; live waits for that run within its bounds; pages' release-live waits for the CDN"
