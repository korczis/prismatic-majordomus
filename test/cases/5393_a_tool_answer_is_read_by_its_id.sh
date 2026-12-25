# majordomus-covers: none
# claims: none
# A case reads a tool's answer by the id its call sent, never as the last line of the frames
# (I5387, evidence a_tool_answer_is_read_by_its_id).
#
# On 2026-12-24 case 99 failed twice on one macOS 13 host and nowhere else: its /usr/bin/tail
# printed two lines for `tail -n 1` when the last one was long, so the initialize answer was
# read beside the tool's. Nine more cases read their answers the same way.
#
#   1  mcp_answer takes the call's own document from a file and from a pipe, whatever stands
#      beside it, and refuses a refusal, a null, a missing, a doubled and an empty answer
#   2  mcp_frame hands a refusal over whole, because some cases assert one
#   3  the scanner scripts/ci/shell-lint runs finds exactly what its fixture says, nothing in
#      this tree's scripts and cases, and the old reader put back into a copy of case 99
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq absent"

# --- 1. the document, and nothing that is not one
init='{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"x"}}'
good='{"jsonrpc":"2.0","id":2,"result":{"isError":false,"structuredContent":{"a":1}}}'
refusal='{"jsonrpc":"2.0","id":2,"result":{"isError":true,"content":[{"type":"text","text":"no"}]}}'
printf '%s\n' "$init" "$good" > "$T/ok"
printf '%s\n' "$good" "$init" > "$T/first"
printf '%s\n' "$init" > "$T/missing"
printf '%s\n' "$init" "$refusal" > "$T/refused"
printf '%s\n' "$init" '{"jsonrpc":"2.0","id":2,"result":{"isError":false,"structuredContent":null}}' > "$T/null"
printf '%s\n' "$init" '{"jsonrpc":"2.0","id":2,"error":{"code":-32602,"message":"no"}}' > "$T/error"
printf '%s\n' "$init" "$good" "$good" > "$T/doubled"
: > "$T/empty"
for f in ok first; do
  [ "$(mcp_answer "$T/$f" | jq -c .)" = '{"a":1}' ] || { echo "    mcp_answer does not find the answer in '$f'"; exit 1; }
done
[ "$(mcp_answer < "$T/ok" | jq -c .)" = '{"a":1}' ] || { echo "    mcp_answer does not read standard input"; exit 1; }
for f in missing refused null error doubled empty; do
  if mcp_answer "$T/$f" > "$T/out" 2> "$T/err"; then echo "    mcp_answer took an answer that is $f: $(cat "$T/out")"; exit 1; fi
  [ ! -s "$T/out" ] || { echo "    mcp_answer refused '$f' and still printed $(cat "$T/out")"; exit 1; }
  [ -s "$T/err" ] || { echo "    mcp_answer refused '$f' and did not say so"; exit 1; }
done

# --- 2. a refusal is a frame
[ "$(mcp_frame "$T/refused" | jq -r '.result.content[0].text')" = no ] || { echo "    mcp_frame does not hand over a refusal"; exit 1; }
if mcp_frame "$T/doubled" >/dev/null 2>&1; then echo "    mcp_frame took two answers for one"; exit 1; fi

# --- 3. nothing reads an answer by its place
scan="$ROOT/scripts/lib/positional-answers.awk"; fixture="$ROOT/scripts/lib/positional-answers.fixture"
grep -qF 'pa_awk=scripts/lib/positional-answers.awk' "$ROOT/scripts/ci/shell-lint" \
  || { echo "    scripts/ci/shell-lint no longer runs the scanner"; exit 1; }
want="$(sed -n 's/^# The known answer for .* is: //p' "$fixture")"
got="$(LC_ALL=C awk -f "$scan" "$fixture" | sed -E 's#^.*:([0-9]+): .*#\1#' | tr '\n' ' ' | sed 's/ $//')"
[ -n "$want" ] && [ "$got" = "$want" ] || { echo "    the scanner found [$got] in its fixture, whose answer is [$want]"; exit 1; }
"$ROOT/scripts/ci/shell-lint" --list | sed "s#^#$ROOT/#" > "$T/files"
for f in "$ROOT"/test/cases/*.sh; do printf '%s\n' "$f"; done >> "$T/files"
[ "$(wc -l < "$T/files")" -gt 100 ] || { echo "    the scan has too few files to read; it proves nothing"; exit 1; }
while IFS= read -r f; do LC_ALL=C awk -f "$scan" "$f"; done < "$T/files" > "$T/hits"
[ ! -s "$T/hits" ] || { echo "    an answer is read by its place:"; sed 's/^/    | /' "$T/hits"; exit 1; }
# the reader case 99 had, put back; its words are kept apart here, or the scan would find this line
last="tail -n"
sed "s#^  mcp_answer \"\\\$out\" .*#  $last 1 \"\$out\" | jq '.result.structuredContent'#" \
  "$ROOT/test/cases/99_plan_capabilities.sh" > "$T/mutant.sh"
cmp -s "$ROOT/test/cases/99_plan_capabilities.sh" "$T/mutant.sh" && { echo "    the mutant is case 99 unchanged"; exit 1; }
[ "$(LC_ALL=C awk -f "$scan" "$T/mutant.sh" | wc -l | tr -d ' ')" = 1 ] || { echo "    the scanner does not find the old reader in case 99"; exit 1; }
echo "    an answer is one document under the call's id; $(wc -l < "$T/files" | tr -d ' ') files read none by its place"
