# majordomus-covers: knowledge
# A promoted note resolves in every checkout, not only where it was promoted (I2694, evidence
# promoted_note_resolves_in_a_second_clone_case).
#
# On 2026-10-14 the evolve skill promoted five candidates whose provenance named `session:` and
# `task:` ids. `knowledge check` passed in the worktree that promoted them and failed in another
# worktree of the same repository: a task resolved only through the ledger or the task store,
# both under .ai/local, which git does not carry. Held here:
#
#   1  a candidate whose episode is still open is refused by `promote` (exit 10), naming
#      `majordomus session close`, and nothing is written;
#   2  once the episode is closed its tracked session record lists the task, the note is
#      promoted and committed, and `knowledge check` passes in a second clone that has only
#      what git carries.
. "$ROOT/test/lib.sh"

unset MAJORDOMUS_PROVIDER_SESSION CLAUDE_CODE_SESSION_ID

"$MJ" init >/dev/null; "$MJ" update >/dev/null
git add -A >/dev/null 2>&1; git commit -qm "the layer" >/dev/null 2>&1 || true
PATH="$(dirname "$MJ"):$PATH"; export PATH

STATE=.ai/local/state
CAND=.ai/repo/knowledge/candidates
CUR=.ai/repo/knowledge/curated

"$MJ" session start >/dev/null
SID="$(sed -n 's/^session_id: //p' "$STATE/session-current.yaml" | head -n 1)"
[ -n "$SID" ] || { echo "    session start opened no episode"; exit 1; }
"$MJ" start "a lesson in an episode" --scope lib >/dev/null
TASK="$(sed -n 's/^id: //p' "$STATE/current.yaml" | head -n 1)"
[ -n "$TASK" ] || { echo "    start recorded no task"; exit 1; }

# a candidate of this episode and its task, as the deriver writes one
ID=lesson-of-the-episode
mkdir -p "$CAND"
{
  printf -- '---\nschema: knowledge/v1\nid: %s\nkind: knowledge\nclass: lesson\n' "$ID"
  printf 'title: "A lesson learned in an episode"\ndescription: "Promoted in one clone, checked in another."\n'
  printf 'status: candidate\nepistemics: inferred\ndate: 2026-10-14\ntags:\n  - provenance\n'
  printf 'provenance:\n  origin: extracted\n  derived_from:\n    - session:%s\n    - task:%s\n' "$SID" "$TASK"
  printf -- '---\n\n# A lesson learned in an episode\n\nPromoted in one clone, checked in another.\n'
} > "$CAND/$ID.md"

# ---------------------------------------------------------------- 1. the episode is open
expect_exit 10 sh -c "printf 'Verified by case 5292.\n' | \"$MJ\" knowledge promote $ID"
expect_grep "$SID" || { echo "    the refusal does not name the open episode"; exit 1; }
expect_grep 'majordomus session close' || { echo "    the refusal does not name the remedy"; exit 1; }
[ -f "$CUR/$ID.md" ] && { echo "    a refused promotion wrote a curated record"; exit 1; }
grep -q '^status: candidate$' "$CAND/$ID.md" || { echo "    a refused promotion rewrote the candidate"; exit 1; }
echo "    a candidate of an open episode is refused, naming majordomus session close"

# ---------------------------------------------------------------- 2. closed, promoted, cloned
"$MJ" finish --outcome completed >/dev/null 2>&1 || true
"$MJ" session close >/dev/null 2>&1 || { echo "    session close failed"; exit 1; }
rec="$(grep -l "^session_id: $SID$" .ai/repo/sessions/*.md 2>/dev/null | head -n 1)"
[ -n "$rec" ] || { echo "    closing the episode wrote no tracked session record"; exit 1; }
grep -Eq "^(task_id: \"?$TASK\"?|  - \"?$TASK\"?)$" "$rec" \
  || { echo "    the tracked session record does not name the task:"; sed 's/^/    | /' "$rec"; exit 1; }
# the note is promoted from inside a newer episode, which is open and so must not be named
"$MJ" session start >/dev/null
NEW="$(sed -n 's/^session_id: //p' "$STATE/session-current.yaml" | head -n 1)"
[ -n "$NEW" ] && [ "$NEW" != "$SID" ] || { echo "    no second episode was opened"; exit 1; }
printf 'Verified by case 5292.\n' | "$MJ" knowledge promote "$ID" >/dev/null 2>"$T/promote.err" \
  || { echo "    promote after the episode closed was refused:"; sed 's/^/    | /' "$T/promote.err"; exit 1; }
[ -f "$CUR/$ID.md" ] || { echo "    promote wrote no curated record"; exit 1; }
grep -q "$NEW" "$CUR/$ID.md" && { echo "    the note names the open episode $NEW that promoted it"; exit 1; }
grep -q "^    - session:$SID$" "$CUR/$ID.md" || { echo "    the note lost the episode it came from"; exit 1; }
expect_exit 0 "$MJ" knowledge check || { echo "    the note fails where it was promoted"; exit 1; }
git add -A >/dev/null; git commit -qm "a promoted lesson and its episode" >/dev/null

SECOND="$(mktemp -d "${TMPDIR:-/tmp}/mj5292.XXXXXX")"; trap 'rm -rf "$SECOND"' EXIT
git clone -q . "$SECOND/clone"
[ ! -e "$SECOND/clone/.ai/local/state/ledger.jsonl" ] || { echo "    the clone carries the ledger"; exit 1; }
( cd "$SECOND/clone" && "$MJ" knowledge check ) > "$T/second.out" 2>&1 \
  || { echo "    knowledge check fails in a second clone:"; sed 's/^/    | /' "$T/second.out"; exit 1; }
grep -q '^knowledge check: 1 record(s), 0 failing' "$T/second.out" \
  || { echo "    the second clone did not judge the note:"; sed 's/^/    | /' "$T/second.out"; exit 1; }
echo "    the promoted note resolves in a second clone through the tracked session record"
