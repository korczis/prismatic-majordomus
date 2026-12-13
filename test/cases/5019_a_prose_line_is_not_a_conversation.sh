# majordomus-covers: knowledge
# majordomus-negative: knowledge
# claim: knowledge-integrity
# A prose line that begins with a trigger word is not a conversation (I5019).
#
# An adopter's curated note was refused by `knowledge check` because a wrapped paragraph put
# `messages` first on a line: the transcript test matched a trigger word followed by a space,
# and the refusal named no line. A turn is now a speaker label (the word, optionally after list
# or emphasis markup, then a colon) or a role/content pair, one definition for every caller:
#
#   prose lines opening with each of the five words   pass check, and pass as promote evidence,
#                                                     and as an observation
#   `assistant: ...`, `messages:`, `- **assistant:**` refused by check, naming the file and the
#   and a role/content pair in a body                 line; by promote, naming the line
#   `assistant: ...` as an observation                refused (exit 2)
#   lib/knowledge.sh                                  one definition of the pattern, no copy
. "$ROOT/test/lib.sh"

unset MAJORDOMUS_PROVIDER_SESSION CLAUDE_CODE_SESSION_ID

"$MJ" init >/dev/null; "$MJ" update >/dev/null
git add .gitignore >/dev/null 2>&1; git commit -qm "ignore local ai state" >/dev/null 2>&1 || true
PATH="$(dirname "$MJ"):$PATH"; export PATH

STATE=.ai/local/state
CAND=.ai/repo/knowledge/candidates
CUR=.ai/repo/knowledge/curated
fail() { printf '    %s\n' "$*"; exit 1; }
mkdir -p "$CAND"
"$MJ" session start >/dev/null
SID="$(sed -n 's/^session_id: //p' "$STATE/session-current.yaml" | head -n 1)"
[ -n "$SID" ] || fail "no open episode to reference"

# record ID BODY-LINE: a candidate whose body carries BODY-LINE after a heading
record() {
  {
    printf -- '---\nschema: knowledge/v1\nid: %s\nkind: knowledge\nclass: convention\n' "$1"
    printf 'title: "Every candidate is one assertion"\ndescription: "Hand-made for the transcript test."\n'
    printf 'status: candidate\nepistemics: decided\ndate: 2026-12-04\ntags:\n  - derived\n'
    printf 'provenance:\n  origin: extracted\n  derived_from:\n    - session:%s\n---\n\n# Every candidate is one assertion\n\n' "$SID"
    printf 'The queue is drained before the release.\n%s\n' "$2"
  } > "$CAND/$1.md"
}

# ---------------------------------------------------------------- prose passes every caller
for w in transcript messages assistant completion response; do
  record "prose-$w" "$w arrive in order once the queue drains, and nothing waits on them."
done
git add -A .ai/repo/knowledge >/dev/null
expect_exit 0 "$MJ" knowledge check
expect_no_grep '^FAIL'
for w in transcript messages assistant completion response; do
  expect_exit 0 sh -c "printf 'The case proves it.\n$w are checked by case 5019.\n' | \"$MJ\" knowledge promote prose-$w"
  expect_file "$CUR/prose-$w.md"
  expect_exit 0 "$MJ" knowledge observe --kind friction --subject lib "$w arrive in order once the queue drains"
done
git add -A .ai/repo/knowledge >/dev/null
expect_exit 0 "$MJ" knowledge check

# ---------------------------------------------------------------- a turn is refused, by its line
turn_refused() {   # id body-line
  record "$1" "$2"
  git add -A .ai/repo/knowledge >/dev/null
  expect_exit 10 "$MJ" knowledge check
  line="$(grep -nF -- "$2" "$CAND/$1.md" | head -n 1 | cut -d: -f1)"
  expect_grep "FAIL +knowledge .*$CAND/$1\.md.*conversation at line $line "
  rm -f "$CAND/$1.md"; git add -A .ai/repo/knowledge >/dev/null
}
turn_refused speaker 'assistant: yes, that is what we decided'
turn_refused bare-label 'messages:'
turn_refused markup '- **assistant:** yes, promote it'
turn_refused role-pair '{"role": "assistant", "content": "yes"}'
expect_exit 0 "$MJ" knowledge check

record promote-me 'The queue is drained first.'
git add -A .ai/repo/knowledge >/dev/null
expect_exit 10 sh -c "printf 'The case proves it.\nassistant: yes, promote it\n' | \"$MJ\" knowledge promote promote-me"
expect_grep 'evidence on stdin carries a conversation at line 2 '
expect_exit 10 sh -c "printf 'messages:\n' | \"$MJ\" knowledge promote promote-me"
expect_grep 'conversation at line 1 '
expect_exit 10 sh -c "printf 'ok\nrole: user\ncontent: promote it\n' | \"$MJ\" knowledge promote promote-me"
expect_grep 'conversation at line 2 '
[ ! -f "$CUR/promote-me.md" ] || fail "a refused promotion wrote a curated record"

expect_exit 2 "$MJ" knowledge observe --kind friction --subject lib "assistant: I did it"
expect_grep 'opens like a turn of a conversation'

# ---------------------------------------------------------------- one definition
n="$(grep -c 'transcript|messages|assistant|completion|response' "$ROOT/lib/knowledge.sh")"
[ "$n" = 1 ] || fail "lib/knowledge.sh spells the trigger words $n times, not once"
echo "    a prose line passes check, promote and observe; a turn is refused by the line it is on"
