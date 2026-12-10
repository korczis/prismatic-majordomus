# majordomus-timeout: 300
# majordomus-covers: none
# claims: none
# The proceed report is drawn for the terminal, and one model answers every surface.
#
# `proceed.report` is what a person watching a loop of /proceed steps reads: the selection,
# every milestone's DONE over its non-cancelled issues, the issues of the milestone in focus
# with their delivery stage, and every source read or unread. Proved through the built
# executable, in a repository that is not this one:
#
#   1. drawn at the size asked: no line wider, no more lines, the selected issue named, and
#      an unread source said unread (this fixture declares a mesh no server holds);
#   2. the size is measured: COLUMNS and LINES stand in for the device, a measured height
#      leaves the prompt its row, and the flags outrank them;
#   3. colour only on a terminal: a pipe gets no escape sequence, NO_COLOR or not;
#   4. one model on every surface: `--format json`, GET /api/v1/proceed/report, the MCP tool
#      majordomus_proceed_report and /cockpit/proceed answer the same milestones, issues and
#      canvas;
#   5. the tables of `plan status` and `plan list` hold their columns when a milestone id is
#      longer than the old fixed column, which pushed every column after it out of line.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq not installed"
command -v curl >/dev/null 2>&1 || skip "curl not installed"
command -v perl >/dev/null 2>&1 || skip "perl not installed"
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
W="$(mktemp -d "${TMPDIR:-/tmp}/mj5201.XXXXXX")"; SRV=""
trap 'serve_down; rm -rf "$W"' EXIT

fail=0
note() { printf '    %s\n' "$1"; fail=1; }
commit() { git add -A >/dev/null && git commit -qm "$1" >/dev/null; }
# the widest line of a file, in characters: perl decodes UTF-8 where mawk would count bytes,
# and the report's box characters and an em dash in a reason are one column each
widest() { perl -CSD -ne 'chomp; $w = length if length > $w; END { print $w + 0 }' "$1"; }
draw() { "$RB" proceed report "$@"; }

"$MJ" init >/dev/null; "$MJ" update >/dev/null

# ---------------------------------------------------------------- the fixture
LONG=a-bounded-task-is-carried-to-accepted-work
pj_init
pj_milestone M000 0
pj_milestone "$LONG" 1
pj_issue I0001 M000
pj_issue I0002 M000 I0001
pj_issue I0003 "$LONG"
commit "declare the plan"

# ---------------------------------------------------------------- 1. drawn at the size asked
rc=0; draw --width 80 --height 24 > "$W/80" 2> "$W/err" || rc=$?
[ "$rc" = 0 ] || { echo "    proceed report exited $rc:"; cat "$W/80" "$W/err"; exit 1; }
[ "$(wc -l < "$W/80" | tr -d ' ')" -le 24 ] || note "the 80x24 report is taller than 24 lines: $(wc -l < "$W/80")"
[ "$(widest "$W/80")" -le 80 ] || note "a line of the 80x24 report is wider than 80: $(widest "$W/80")"
grep -q 'proceed report' "$W/80" && grep -q 'I0001' "$W/80" \
  || { note "the report does not name itself and the selected issue I0001:"; cat "$W/80"; }
grep -q 'unread' "$W/80" || { note "the mesh this fixture declares and no server holds is not said unread:"; cat "$W/80"; }
draw --width 238 --height 59 > "$W/238"
[ "$(wc -l < "$W/238" | tr -d ' ')" -le 59 ] && [ "$(widest "$W/238")" -le 238 ] \
  || note "the 238x59 report overflows: $(wc -l < "$W/238") lines, $(widest "$W/238") columns"
grep -q "$LONG" "$W/238" || note "the wide report does not list the long milestone"

# ---------------------------------------------------------------- 2. the size is measured
COLUMNS=100 LINES=30 "$RB" proceed report --format json > "$W/env.json"
jq -e '.canvas == {"width": 100, "height": 30}' "$W/env.json" >/dev/null \
  || note "COLUMNS and LINES did not size the canvas: $(jq -c .canvas "$W/env.json")"
COLUMNS=100 LINES=30 draw > "$W/env"
[ "$(wc -l < "$W/env" | tr -d ' ')" -le 29 ] || note "a measured height of 30 did not leave the prompt its row"
COLUMNS=100 LINES=30 "$RB" proceed report --width 70 --height 20 --format json > "$W/flag.json"
jq -e '.canvas == {"width": 70, "height": 20}' "$W/flag.json" >/dev/null \
  || note "the flags did not outrank COLUMNS and LINES: $(jq -c .canvas "$W/flag.json")"
rc=0; "$RB" proceed report --width 0 >/dev/null 2>&1 || rc=$?
[ "$rc" = 2 ] || note "a width of 0 was not refused as usage (exit $rc)"
rc=0; "$RB" proceed report --milestone M999 >/dev/null 2>"$W/err" || rc=$?
[ "$rc" != 0 ] && grep -q 'M999' "$W/err" || note "a milestone the plan does not declare was not refused by name (exit $rc)"

# ---------------------------------------------------------------- 3. colour only on a terminal
esc="$(printf '\033')"
grep -q "$esc" "$W/80" && note "a pipe got escape sequences"
unset NO_COLOR
"$RB" proceed report --width 80 --height 24 | grep -q "$esc" && note "a pipe got colour without NO_COLOR"

# ---------------------------------------------------------------- 4. one model on every surface
model() { jq -S -c '{focus, milestones, issues: [.issues[] | {id, status, selected}], canvas, stages,
                     selected: .selection.issue}' "$1"; }
"$RB" proceed report --width 90 --height 20 --format json > "$W/cli.json"
model "$W/cli.json" > "$W/cli.model"
jq -e '.text | contains("proceed report")' "$W/cli.json" >/dev/null || note "the model carries no drawing in text"

{ printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case5201","version":"0"}}}\n'
  printf '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
  printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"majordomus_proceed_report","arguments":{"width":90,"height":20}}}\n'
} | "$RB" mcp 2>"$W/mcp.err" | tail -n 1 | jq '.result.structuredContent' > "$W/mcp.json" \
  || note "proceed.report could not be asked over MCP"
model "$W/mcp.json" > "$W/mcp.model" 2>/dev/null
cmp -s "$W/cli.model" "$W/mcp.model" \
  || { note "the MCP tool answered another model than the command line:"; diff "$W/cli.model" "$W/mcp.model" | head -10; }

serve_up "$W/srv.out" "$W/srv.err" || exit 1
curl -fsS --connect-timeout 5 --max-time 120 "$U/api/v1/proceed/report?width=90&height=20" > "$W/http.json" \
  || note "GET /api/v1/proceed/report failed"
model "$W/http.json" > "$W/http.model" 2>/dev/null
cmp -s "$W/cli.model" "$W/http.model" \
  || { note "GET /api/v1/proceed/report answered another model than the command line:"; diff "$W/cli.model" "$W/http.model" | head -10; }
curl -fsS --connect-timeout 5 --max-time 120 "$U/cockpit/proceed?width=90&height=20" > "$W/cockpit.html" \
  || note "/cockpit/proceed did not answer"
for want in 'The selection' 'As the terminal draws it, 90×20' 'I0001' 'role="progressbar"'; do
  grep -qF "$want" "$W/cockpit.html" || note "/cockpit/proceed lacks '$want'"
done
code="$(curl -s --connect-timeout 5 --max-time 60 -o /dev/null -w '%{http_code}' "$U/cockpit/proceed?width=wide")"
[ "$code" = 400 ] || note "/cockpit/proceed?width=wide answered $code, not 400"
serve_down

# ---------------------------------------------------------------- 5. the plan tables hold their columns
"$MJ" plan status > "$W/status"
grep -q '^M000   ' "$W/status" || { note "a short milestone id lost the old fixed column:"; cat "$W/status"; }
at() { awk -v id="$1" '$1 == id { print index($0, "Milestone ") }' "$W/status"; }
[ -n "$(at M000)" ] && [ "$(at M000)" = "$(at "$LONG")" ] \
  || { note "the titles of plan status do not start in one column:"; cat "$W/status"; }
grep -q '^next ready issue: I0001' "$W/status" || { note "plan status lost its next ready issue:"; cat "$W/status"; }
"$MJ" plan list > "$W/list"
[ "$(awk 'NR > 1' "$W/list" | wc -l | tr -d ' ')" = 3 ] \
  && [ -z "$(awk 'NR > 1 && $3 !~ /^[0-9]+$/' "$W/list")" ] \
  || { note "the third column of plan list is not the wave on every line:"; cat "$W/list"; }
"$MJ" plan list --milestone "$LONG" > "$W/one"
grep -q '^I0003 ' "$W/one" && ! grep -q '^I0001 ' "$W/one" || { note "plan list --milestone did not narrow:"; cat "$W/one"; }

[ "$fail" = 0 ]
