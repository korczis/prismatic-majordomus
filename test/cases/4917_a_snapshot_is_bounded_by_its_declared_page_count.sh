# majordomus-covers: none
# A snapshot is bounded by its declared page count, not by the clock (I4921, from I4920).
#
# Until 2026-12-01 the pages workflow read the UI with --limit 4000 --budget-seconds 1200, so the
# clock ended every reading: two deploys of one commit, ce920ad21fc, published 729 and then 971
# UI pages, 124.1 and 173.4 MB of a gh-pages tree GitHub stops publishing at 1 GB. Held here
# with no Rust executable and no network: the producer is a stand-in that records how it was
# asked and writes the record a real reading writes.
#
#   1. the declaration   deploy.snapshots declares limit and budget_seconds for each snapshot,
#                        the UI's count is at most the 729 pages the slower runner read, and
#                        `scripts/pages snapshot-bounds` is their one reading
#   2. the workflow      no page count or second is written in pages.yml; each read step's own
#                        bound outlives the producer's clock, and the job's outlives the step
#   3. the steps run     the run blocks of the two read steps, executed as written, ask the
#                        producer with the model's bounds; a reading the clock ended is warned
#                        about, one the count ended is not
#   4. the readings      snapshot-bounds and snapshot-stopped refuse what they cannot read
#   5. negative control  a model with another count reaches the producer as that count, so the
#                        bound is the model's and no number the step carries
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq is not installed"

S="$(mktemp -d "${TMPDIR:-/tmp}/mj4917.XXXXXX")"; trap 'rm -rf "$S"' EXIT
TAB="$(printf '\t')"
WF="$ROOT/.github/workflows/pages.yml"
pages() { env -u MAJORDOMUS_ROOT -u MAJORDOMUS_SHARE "$ROOT/scripts/pages" "$@"; }

# ---------------------------------------------------------------- 1. the declaration
ui="$(pages snapshot-bounds ui)" || { echo "    scripts/pages snapshot-bounds ui could not read the model"; exit 1; }
cockpit="$(pages snapshot-bounds cockpit)" || { echo "    scripts/pages snapshot-bounds cockpit could not read the model"; exit 1; }
IFS="$TAB" read -r ui_limit ui_seconds <<EOF
$ui
EOF
IFS="$TAB" read -r ck_limit ck_seconds <<EOF
$cockpit
EOF
[ "$ui_limit" -le 729 ] && [ "$ui_limit" -gt 0 ] \
  || { echo "    the UI snapshot is bounded at $ui_limit pages; the slower runner of ce920ad read 729"; exit 1; }
[ "$ck_limit" = 1500 ] || { echo "    the Cockpit snapshot is bounded at $ck_limit pages, not the 1500 it was published with"; exit 1; }
[ "$ui_seconds" -gt 0 ] && [ "$ck_seconds" -gt 0 ] || { echo "    a snapshot has no clock net: $ui_seconds, $ck_seconds"; exit 1; }
echo "    declared: ui $ui_limit pages / $ui_seconds s, cockpit $ck_limit pages / $ck_seconds s"

# ---------------------------------------------------------------- 2. the workflow
if grep -nE 'web report (ui|cockpit)-snapshot.*--(limit|budget-seconds) [0-9]' "$WF"; then
  echo "    pages.yml writes a snapshot bound of its own; deploy.snapshots is the one place"; exit 1
fi
step() {   # <name>: the step of pages.yml with that name, up to the next step or job
  awk -v n="      - name: $1" '$0 == n { f = 1; print; next } f && (/^      - / || /^  [A-Za-z0-9_-]+:/) { exit } f' "$WF"
}
run_block() {   # <name>: the lines of the step's `run: |` block, unindented
  step "$1" | awk '/^        run: \|$/ { f = 1; next } f && /^          / { sub(/^          /, ""); print; next } f { exit }'
}
job_bound="$(awk '/^  ui-snapshot:$/ { f = 1 } f && /^    timeout-minutes: [0-9]+/ { sub(/.*: /, ""); print; exit }' "$WF")"
for pair in "the UI, read once at this commit:$ui_seconds" "the Cockpit, read once at this commit:$ck_seconds"; do
  name="${pair%:*}"; seconds="${pair##*:}"
  minutes="$(step "$name" | sed -n 's/^        timeout-minutes: \([0-9][0-9]*\).*/\1/p')"
  [ -n "$minutes" ] || { echo "    the step '$name' declares no timeout-minutes"; exit 1; }
  [ $(( minutes * 60 )) -gt "$seconds" ] \
    || { echo "    the step '$name' is killed at ${minutes}m, before the producer's own $seconds s clock can end the reading and say so"; exit 1; }
  [ "$job_bound" -gt "$minutes" ] || { echo "    the ui-snapshot job's ${job_bound}m does not outlive the step '$name' (${minutes}m)"; exit 1; }
  run_block "$name" | grep -q "scripts/pages snapshot-bounds" \
    || { echo "    the step '$name' does not read its bounds through scripts/pages snapshot-bounds"; exit 1; }
done
echo "    pages.yml writes no bound; each read step outlives its clock, the job outlives its steps"

# ---------------------------------------------------------------- the fixture
F="$S/repo"; mkdir -p "$F/scripts" "$F/.ai/repo/ci" "$F/apps/majordomus-cli/target/debug"
cp "$ROOT/scripts/pages" "$F/scripts/pages"; cp -R "$ROOT/lib" "$F/lib"; cp -R "$ROOT/bin" "$F/bin"; cp -R "$ROOT/share" "$F/share"
cp "$ROOT/.ai/manifest.yaml" "$ROOT/.ai/README.md" "$F/.ai/"
cp "$ROOT/.ai/repo/ci/pages.yaml" "$F/.ai/repo/ci/pages.yaml"
# the producer, standing in: records its arguments, and writes the record a reading writes,
# ended by STOPPED (limit unless the case says budget)
cat > "$F/apps/majordomus-cli/target/debug/majordomus" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$*" >> "$ASKED"
surface="${3%-snapshot}"; limit="$5"
mkdir -p "target/web/$surface-snapshot"
jq -n --argjson l "$limit" --arg s "${STOPPED:-limit}" \
  '{pages: {"/a": "a/index.html", "/b": "b/index.html"}, limit: $l, stopped_by: $s}' \
  > "target/web/$surface-snapshot/snapshot.json"
STUB
chmod +x "$F/apps/majordomus-cli/target/debug/majordomus"
run_step() {   # <name> [STOPPED]: the step's run block, executed in the fixture as GitHub runs it
  run_block "$1" > "$S/step.sh"
  [ -s "$S/step.sh" ] || { echo "    the step '$1' has no run block to execute"; return 1; }
  ( cd "$F" && env -u MAJORDOMUS_ROOT -u MAJORDOMUS_SHARE ASKED="$S/asked" STOPPED="${2:-limit}" bash -e "$S/step.sh" )
}

# ---------------------------------------------------------------- 3. the steps run
: > "$S/asked"
expect_exit 0 run_step "the UI, read once at this commit"
expect_grep "pages snapshot-stopped: the ui snapshot wrote 2 page\(s\) of its bound $ui_limit, ended by limit"
expect_no_grep '::warning'
expect_exit 0 run_step "the Cockpit, read once at this commit"
expect_grep "the cockpit snapshot wrote 2 page\(s\) of its bound $ck_limit, ended by limit"
[ "$(cat "$S/asked")" = "web report ui-snapshot --limit $ui_limit --budget-seconds $ui_seconds
web report cockpit-snapshot --limit $ck_limit --budget-seconds $ck_seconds" ] \
  || { echo "    the producer was not asked with the model's bounds:"; cat "$S/asked"; exit 1; }
# a reading the clock ended is named, with what to change
expect_exit 0 run_step "the UI, read once at this commit" budget
expect_grep "::warning title=The ui snapshot ran out of time::its reading was ended by budget_seconds after 2 of $ui_limit page\(s\)"
expect_grep 'raise deploy\.snapshots budget_seconds or lower limit in \.ai/repo/ci/pages\.yaml'
echo "    the read steps, run as written, ask the producer with the model's bounds; the clock is warned about"

# ---------------------------------------------------------------- 4. the readings
fp() { ( cd "$F" && env -u MAJORDOMUS_ROOT -u MAJORDOMUS_SHARE scripts/pages "$@" ); }
expect_exit 2 fp snapshot-bounds
expect_grep 'name the surface'
expect_exit 12 fp snapshot-bounds docs
expect_grep 'declares no snapshot of the docs surface'
expect_exit 2 fp snapshot-stopped
expect_grep 'name the surface'
expect_exit 12 fp snapshot-stopped docs
expect_grep 'declares no snapshot of the docs surface'
rm -f "$F/target/web/ui-snapshot/snapshot.json"
expect_exit 12 fp snapshot-stopped ui
expect_grep 'target/web/ui-snapshot/snapshot\.json names nothing that ended the reading'
sed 's/^      limit: 600$/      limit: lots/' "$ROOT/.ai/repo/ci/pages.yaml" > "$F/.ai/repo/ci/pages.yaml"
expect_exit 12 fp snapshot-bounds ui
expect_grep 'deploy\.snapshots\.0 \(ui\) in \.ai/repo/ci/pages\.yaml must declare limit and budget_seconds, each a whole number'
expect_exit 12 run_step "the UI, read once at this commit"
echo "    snapshot-bounds and snapshot-stopped refuse what they cannot read; a step with no bound fails"

# ---------------------------------------------------------------- 5. negative control
sed "s/^      limit: $ui_limit\$/      limit: 37/" "$ROOT/.ai/repo/ci/pages.yaml" > "$F/.ai/repo/ci/pages.yaml"
grep -q '^      limit: 37$' "$F/.ai/repo/ci/pages.yaml" || { echo "    the control could not change the UI's limit"; exit 1; }
: > "$S/asked"
expect_exit 0 run_step "the UI, read once at this commit"
[ "$(cat "$S/asked")" = "web report ui-snapshot --limit 37 --budget-seconds $ui_seconds" ] \
  || { echo "    a model saying 37 pages did not reach the producer as 37:"; cat "$S/asked"; exit 1; }
echo "    another count in the model reaches the producer as that count"

echo "    a snapshot is bounded by its declared page count"
