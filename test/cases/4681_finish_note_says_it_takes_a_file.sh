# majordomus-covers: finish
# majordomus-negative: finish
# finish --note takes a file, and says so (I4681). On 2026-11-17 two sessions ran
# `finish --note "<the note's text>"` and were told only `finish: refused, 1 unmet` with
# `majordomus.note-integrity` as the blocking doctrine; only `finish --help` said --note
# wants a path. A --note argument that is not a readable file is now refused before any
# doctrine is judged, with a message naming --note as a file path and the usage line.
. "$ROOT/test/lib.sh"
"$MJ" init >/dev/null; "$MJ" update >/dev/null
mkdir -p lib && echo a > lib/a && git add . && git commit -qm base

# ---------------------------------------------------------------- text, not a file
"$MJ" start "note as text" --scope lib >/dev/null
expect_exit 2 "$MJ" finish --outcome partial --note '# Objective x'
expect_grep '--note takes the path of a file holding the completion note'
expect_grep "'# Objective x' is not a readable file"
expect_grep '^usage: majordomus finish --outcome .*\[--note <file>\]'
expect_no_grep 'note-integrity'
expect_no_grep 'refused, [0-9]+ unmet'
expect_grep '^outcome: active$' .ai/local/state/current.yaml

# a long, multi-line note given as text is shown by its first line, cut, never whole
long="$(printf '# Objective\nthe whole note, which is long enough to be cut where the message shows it\n# Next Action\nn\n')"
expect_exit 2 "$MJ" finish --outcome partial --note "$long"
expect_grep "'# Objective\\.\\.\\.' is not a readable file"

# a directory is not a note either
expect_exit 2 "$MJ" finish --outcome partial --note lib
expect_grep "'lib' is not a readable file"

# --help still prints the same usage line
expect_exit 0 "$MJ" finish --help
expect_grep '^usage: majordomus finish --outcome'
expect_grep '^       majordomus finish --check'

# ---------------------------------------------------------------- a readable file, as on master
printf '# Objective\no\n# Current State\nc\n# Next Action\nn\n' > "$T/note.md"
expect_exit 0 "$MJ" finish --outcome partial --note "$T/note.md"
expect_grep 'OK +note'
expect_no_grep 'not a readable file'

# ---------------------------------------------------------------- negative control
# Without the refusal the same call reaches the doctrine and reports only note-integrity.
TOOL="$T/tool"; mkdir -p "$TOOL"; cp -R "$ROOT/bin" "$ROOT/lib" "$ROOT/share" "$TOOL/"
[ -d "$ROOT/docs/generated" ] && mkdir -p "$TOOL/docs" && cp -R "$ROOT/docs/generated" "$TOOL/docs/"
awk '/takes a file \(I4681\)/ { skip = 1 } skip && /^  fi$/ { skip = 0; next } !skip' \
  "$ROOT/lib/finish.sh" > "$TOOL/lib/finish.sh"
grep -q 'not a readable file' "$TOOL/lib/finish.sh" && { echo "    the mutant still refuses"; exit 1; }
"$MJ" start "the mutant's task" --scope lib >/dev/null
expect_exit 10 "$TOOL/bin/majordomus" finish --outcome partial --note '# Objective x'
expect_grep 'FAIL note'
expect_no_grep 'takes the path of a file'
exit 0
