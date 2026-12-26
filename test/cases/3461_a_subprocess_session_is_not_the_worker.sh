# majordomus-covers: capture session
# A headless or nested provider session is not the worker (I3061): its start opens a local
# episode bound to nothing, and its end, interrupted or not, never hands the checkout's task
# over and never writes a tracked record. The worker's own interrupted end keeps today's
# behaviour (case 54). Every event is driven through the shim the provider runs.
#
# Reported by an adopter on 0.30.0, 2026-10-19: a `claude -p` review run inside a supervised
# worktree was killed mid-run, and its SessionEnd wrote a tracked record under
# .ai/repo/sessions/ and marked the worker's task handed_over.
. "$ROOT/test/lib.sh"

# the suite may itself run inside a provider session; this case names its sessions itself
unset MAJORDOMUS_PROVIDER_SESSION CLAUDE_CODE_SESSION_ID CLAUDE_CODE_SESSION_ATTENDED MJ_SESSION_KEY

"$MJ" init >/dev/null; "$MJ" update >/dev/null
# the server the start event would ensure is case 108's
sed 's/^  ensure_server_on_start: true /  ensure_server_on_start: false /' .ai/repo/policy.yaml > "$T/pol" \
  && cp "$T/pol" .ai/repo/policy.yaml
"$MJ" capture install >/dev/null
mkdir -p lib && echo a > lib/a && git add -A && git commit -qm base
PATH="$(dirname "$MJ"):$PATH"; export PATH

must() { local why="$1"; shift; "$@" || { printf '    %s\n' "$why"; exit 1; }; }
tracked_records() { find .ai/repo/sessions -maxdepth 1 -name '2*.md' 2>/dev/null | wc -l | tr -d ' '; }
local_records()   { find .ai/local/state/sessions -maxdepth 1 -name '2*.md' 2>/dev/null | wc -l | tr -d ' '; }
sessions_clean()  { [ -z "$(git status --porcelain -- .ai/repo/sessions)" ]; }
task_outcome()    { sed -n 's/^outcome: //p' .ai/local/state/current.yaml | head -n 1; }
start_event() { printf '{"session_id":"%s","source":"startup"}' "$1" | ./.claude/hooks/majordomus-session-start; }
end_event()   { printf '{"session_id":"%s","reason":"%s"}' "$1" "$2" | ./.claude/hooks/majordomus-session-end; }
OPEN=.ai/local/state/sessions-open
# What Claude Code 2.1.355 hands its hooks (measured 2026-12-22): its own session id, whoever
# spawned it, and whether a person attends the session.
headless() { local e="$1"; shift; CLAUDE_CODE_SESSION_ID="$1" CLAUDE_CODE_SESSION_ATTENDED=0 "$e" "$@"; }
attended() { local e="$1"; shift; CLAUDE_CODE_SESSION_ID="$1" CLAUDE_CODE_SESSION_ATTENDED=1 "$e" "$@"; }

# ---------------------------------------------------------------- the worker and its task
start_event worker >/dev/null 2>&1
must "the worker's start opened no episode" [ -f "$OPEN/worker.yaml" ]
MAJORDOMUS_PROVIDER_SESSION=worker "$MJ" start "the worker's task" --scope lib >/dev/null 2>&1
must "the worker's task did not start" [ "$(task_outcome)" = active ]
head0="$(git rev-parse HEAD)"; tracked0="$(tracked_records)"; local0="$(local_records)"

# ---------------------------------------------------------------- a session spawned inside it
# The hook's environment names the worker's provider session; the payload names another one.
CLAUDE_CODE_SESSION_ID=worker start_event nested-1 >/dev/null 2>"$T/err"
grep -qF 'not the worker' "$T/err" || { echo "    the nested start was not told apart"; sed 's/^/    | /' "$T/err"; exit 1; }
must "the nested session opened no local episode" [ -f "$OPEN/nested-1.yaml" ]
CLAUDE_CODE_SESSION_ID=worker end_event nested-1 other >/dev/null 2>"$T/err"
must "the nested end handed the worker's task over" [ "$(task_outcome)" = active ]
must "the nested end wrote a tracked record" [ "$(tracked_records)" = "$tracked0" ]
must "the nested end left .ai/repo/sessions dirty" sessions_clean
must "the nested end committed something" [ "$(git rev-parse HEAD)" = "$head0" ]
must "the nested end kept no local record" [ "$(local_records)" = "$((local0 + 1))" ]
must "the nested end left its episode open" [ ! -f "$OPEN/nested-1.yaml" ]
grep -qF 'outcome: interrupted' "$(find .ai/local/state/sessions -maxdepth 1 -name '2*.md' | LC_ALL=C sort | tail -n 1)" \
  || { echo "    the local record does not say the guest was interrupted"; exit 1; }
grep -qF 'is a guest of episode' .ai/local/session-contexts/.session-context.log \
  || { echo "    the guest's end said nothing in its local log"; exit 1; }

# ---------------------------------------------------------------- a second session beside it
# No environment this time: the active task was opened by the worker's episode, still open.
start_event review-2 >/dev/null 2>"$T/err"
grep -qF 'not the worker' "$T/err" || { echo "    the second session was taken for the worker"; sed 's/^/    | /' "$T/err"; exit 1; }
end_event review-2 other >/dev/null 2>&1
must "the second session's interrupted end handed the task over" [ "$(task_outcome)" = active ]
must "the second session's end wrote a tracked record" [ "$(tracked_records)" = "$tracked0" ]
must "the second session's end left .ai/repo/sessions dirty" sessions_clean
must "the second session's end committed something" [ "$(git rev-parse HEAD)" = "$head0" ]
must "the second session's end kept no local record" [ "$(local_records)" = "$((local0 + 2))" ]
# the decision does not outlive the session
must "a guest marker outlived its session" [ ! -e .ai/local/state/sessions-guest/review-2 ]

# ---------------------------------------------------------------- a guest's compaction
headless start_event review-3 >/dev/null 2>&1
printf '{"session_id":"review-3"}' | ./.claude/hooks/majordomus-session-compact >/dev/null 2>"$T/err"
grep -qF 'no knowledge is derived' "$T/err" || { echo "    a guest's compaction derived knowledge"; exit 1; }
headless end_event review-3 other >/dev/null 2>&1
must "the headless end wrote a tracked record" [ "$(tracked_records)" = "$tracked0" ]

# ---------------------------------------------------------------- a person's second window
# A person opens another window beside the worker, also from a terminal that inherited the
# worker's environment (tmux, an IDE): it is a worker of its own, it hands over and writes its
# record, and the task stays with the session that opened it (ADR 0164).
handovers() { find .ai/local/state/handovers -name '2*.md' 2>/dev/null | wc -l | tr -d ' '; }
hand0="$(handovers)"
CLAUDE_CODE_SESSION_ATTENDED=1 CLAUDE_CODE_SESSION_ID=worker start_event window-2 >/dev/null 2>"$T/err"
expect_no_grep 'not the worker' "$T/err"
CLAUDE_CODE_SESSION_ATTENDED=1 CLAUDE_CODE_SESSION_ID=worker end_event window-2 other >/dev/null 2>"$T/err"
expect_no_grep 'not the worker' "$T/err"
must "an attended window wrote no handover" [ "$(handovers)" = "$((hand0 + 1))" ]
must "an attended window wrote no tracked record" [ "$(tracked_records)" = "$((tracked0 + 1))" ]
must "an attended window took the worker's task" [ "$(task_outcome)" = active ]
tracked0="$((tracked0 + 1))"

# ---------------------------------------------------------------- the worker's own end
# No other live session: the interrupted end hands the task over and writes the tracked
# record, as case 54 holds.
must "the worker's episode was closed by a guest" [ -f "$OPEN/worker.yaml" ]
end_event worker other >/dev/null 2>"$T/err"
must "the worker's interrupted end did not hand the task over" [ "$(task_outcome)" = handed_over ]
must "the worker's end wrote no tracked record" [ "$(tracked_records)" = "$((tracked0 + 1))" ]
must "the worker's episode is still open" [ ! -f "$OPEN/worker.yaml" ]
grep -qF 'outcome: interrupted' "$("$MJ" session latest --path)" \
  || { echo "    the worker's record does not say it was interrupted"; exit 1; }

# ---------------------------------------------------------------- two windows, no task
# Without a task between them two windows stay two workers (case 111): each writes its record.
start_event win-a >/dev/null 2>&1
start_event win-b >/dev/null 2>"$T/err"
expect_no_grep 'not the worker' "$T/err"
end_event win-b clear >/dev/null 2>&1
must "a sibling window without a task was treated as a guest" [ "$(tracked_records)" = "$((tracked0 + 2))" ]
end_event win-a clear >/dev/null 2>&1
must "the first window wrote no record" [ "$(tracked_records)" = "$((tracked0 + 3))" ]

# ---------------------------------------------------------------- headless, and no task
# The provider says nobody attends the session, and another one is live here: a guest, with
# no task open and an environment that names only itself. The worker it met is headless too,
# and stays the worker although a second session was open when it ended.
tracked1="$(tracked_records)"; local1="$(local_records)"
headless start_event auto-a >/dev/null 2>"$T/err"
expect_no_grep 'not the worker' "$T/err"
headless start_event auto-b >/dev/null 2>"$T/err"
expect_grep 'not the worker' "$T/err"
headless end_event auto-a other >/dev/null 2>&1
must "a headless worker lost its record to a later session" [ "$(tracked_records)" = "$((tracked1 + 1))" ]
# the worker left first: the start's decision still holds
headless end_event auto-b other >/dev/null 2>&1
must "a headless guest wrote a tracked record once the worker had left" \
  [ "$(tracked_records)" = "$((tracked1 + 1))" ]
must "a headless guest kept no local record" [ "$(local_records)" = "$((local1 + 1))" ]

# ---------------------------------------------------------------- a guest that takes up work
# It outlives the worker and starts a task of its own: that task's worker is this session.
headless start_event auto-c >/dev/null 2>&1
headless start_event auto-d >/dev/null 2>&1
headless end_event auto-c other >/dev/null 2>&1
CLAUDE_CODE_SESSION_ID=auto-d "$MJ" start "the guest's own task" --scope lib >/dev/null 2>&1
must "the guest's own task did not start" [ "$(task_outcome)" = active ]
headless end_event auto-d other >/dev/null 2>&1
must "a session did not hand over the task it opened itself" [ "$(task_outcome)" = handed_over ]
must "a session with a task of its own wrote no record" [ "$(tracked_records)" = "$((tracked1 + 3))" ]

# ---------------------------------------------------------------- an episode opened by hand
# A person opened the episode and the task in the terminal, then started the provider: no
# other provider session is here, so this one is the worker.
"$MJ" session start --owner tester >/dev/null 2>&1
MJ_SESSION_KEY=hand "$MJ" start "opened by hand" --scope lib >/dev/null 2>&1
start_event joined >/dev/null 2>"$T/err"
expect_no_grep 'not the worker' "$T/err"
end_event joined other >/dev/null 2>&1
must "the session that joined a hand-opened episode wrote no record" [ "$(tracked_records)" = "$((tracked1 + 4))" ]
MJ_SESSION_KEY=hand "$MJ" handover --derive --close >/dev/null 2>&1
MJ_SESSION_KEY=hand "$MJ" session close </dev/null >/dev/null 2>&1

# ---------------------------------------------------------------- a worker that crashed
# Its end event never came. Past session.stranded_after its episode is nobody's, and the
# session that comes next is the worker, not a guest of a process that is gone.
start_event crashed >/dev/null 2>&1
MAJORDOMUS_PROVIDER_SESSION=crashed "$MJ" start "left behind" --scope lib >/dev/null 2>&1
start_event early >/dev/null 2>"$T/err"
expect_grep 'not the worker' "$T/err"
end_event early other >/dev/null 2>&1
crashed="$(sed -n 's/^session_id: //p' "$OPEN/crashed.yaml")"
sed 's/^started_at: .*/started_at: 2026-01-01T00:00:00Z/' "$OPEN/crashed.yaml" > "$T/o" && cp "$T/o" "$OPEN/crashed.yaml"
sed "/\"session\":\"$crashed\"/s/\"ts\":\"[^\"]*\"/\"ts\":\"2026-01-01T00:00:00Z\"/" .ai/local/state/ledger.jsonl > "$T/l" \
  && cp "$T/l" .ai/local/state/ledger.jsonl
tracked2="$(tracked_records)"
start_event next >/dev/null 2>"$T/err"
expect_no_grep 'not the worker' "$T/err"
end_event next other >/dev/null 2>&1
must "a crashed worker's episode cost the next session its record" [ "$(tracked_records)" = "$((tracked2 + 1))" ]
