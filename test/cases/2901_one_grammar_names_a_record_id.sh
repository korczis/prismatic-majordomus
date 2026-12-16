# majordomus-covers: none
# claims: no-network
# One grammar names a record id, and every surface reads it (I2901).
#
# A record id is a capital letter followed by three or more digits — this repository's I2901,
# an adopter's V603, R022 or M048 — and a word names a record only when it has that shape
# *and* `<word>.yaml` is under the plan's issues or milestones. The grammar is declared once:
# the issue schema states it as the pattern of `id`, `plan::is_record_id` in the executable is
# the one predicate, and `majordomus plan ids` projects it for every shell, awk and script
# caller. This case holds the tree to that:
#
#   1. the scan      no file under apps/, bin/, lib/, scripts/, share/libexec/, share/ui or
#                    test/cases/ tests a word against a record-id shape of its own — a Rust
#                    starts_with('I') id test, an awk, sed or grep pattern such as `[MI][0-9]`
#                    or `I[0-9][0-9][0-9][0-9]`, a JS /I\d{4}/ — except the module that owns
#                    the grammar and this case; and the scan fails on a planted copy of each of
#                    the nine spellings the record found
#   2. validate      `plan validate` refuses an issue whose id is I12, i1234 or V-603, naming
#                    it, and passes a fixture with OSCILLA's layout (V603, U001, R022 under
#                    M048) and this repository
#   3. plan ids      lists every record file with its kind, whether it has the shape and its
#                    path, names the malformed issues; `--named-by` answers which ids a title
#                    and a branch name — V603 and U001 from 'feat(studio): V603 pinch zoom' and
#                    'chore/plan-done-v603-u001' — and nothing for H264 or a V999 nobody wrote
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
fail() { printf '    %s\n' "$*"; exit 1; }

# ---------------------------------------------------------------- 1. the scan
# scan <root>: every line of code under the scanned directories that spells a record-id shape.
# A comment line is not code; the module that owns the grammar and this case are the two
# places allowed to spell it.
scan() {
  local root="$1" dirs="" d
  for d in apps bin lib scripts share/libexec share/ui test/cases; do
    [ -d "$root/$d" ] && dirs="$dirs $root/$d"
  done
  [ -n "$dirs" ] || return 0
  # shellcheck disable=SC2086
  grep -rnIE --exclude-dir=target --exclude-dir=node_modules --exclude-dir=.git \
    -e "starts_with\(['\"][IM]['\"]\)" -e "strip_prefix\(['\"][IM]['\"]\)" \
    -e '\[MI\]\[0-9\]' -e '\[IM\]\[0-9\]' -e 'I\[0-9\]' -e 'I\\d' -e '\[A-Z\]\[0-9\]' \
    $dirs 2>/dev/null \
    | grep -vE '^[^:]+:[0-9]+:[[:space:]]*(#|//|\*([[:space:]]|$))' \
    | grep -vE "^$root/apps/majordomus-cli/src/plan\.rs:|^$root/test/cases/2901_" || true
}

hits="$(scan "$ROOT")"
if [ -n "$hits" ]; then
  echo "    a file spells a record-id shape of its own; plan::is_record_id and majordomus plan ids are the grammar:"
  printf '%s\n' "$hits" | sed 's/^/      /'
  exit 1
fi
echo "    scan: no second spelling of the record id grammar under the scanned directories"

# a planted copy of each spelling the record found on 2026-10-29 fails the scan
P="$T/planted"
plant() { # <relative file> <line>
  rm -rf "$P"; mkdir -p "$P/$(dirname "$1")"
  printf 'fn x() {\n%s\n}\n' "$2" > "$P/$1"
  [ -n "$(scan "$P")" ] || fail "the scan passed a planted copy in $1: $2"
}
plant apps/majordomus-cli/src/ui/prs.rs "    i.len() == 5 && i.starts_with('I') && i[1..].bytes().all(|b| b.is_ascii_digit())"
plant apps/majordomus-cli/src/release/commits.rs "        let looks_like = (c.starts_with('I') && c.len() == 5)"
plant apps/majordomus-cli/src/release/commits.rs "            || (c.starts_with('M') && c.len() == 4 && c[1..].chars().all(|d| d.is_ascii_digit()));"
plant apps/majordomus-cli/src/release/commits.rs '        let kind = if c.starts_with('"'"'I'"'"') { "issue" } else { "milestone" };'
plant apps/majordomus-cli/src/capability/builtin/brief.rs "        first.len() > 1 && first.starts_with('I') && first[1..].chars().all(|c| c.is_ascii_digit());"
plant test/cases/3220_the_idd_loop_is_walked_in_a_browser.sh '      for (const m of n.textContent.matchAll(/(?<![\/\w-])I\d{4}\b/g)) {'
plant scripts/ci/audit-plan-check '      while (match(t, /I[0-9][0-9][0-9][0-9]+/)) {'
plant scripts/github-sync "               for (i = 1; i <= n; i++) if (w[i] ~ /^I[0-9][0-9][0-9][0-9]+\$/) print w[i] }'"
plant scripts/github-sync "          if (f ~ /^I[0-9]+\\.yaml\$/) { sub(/\\.yaml\$/, \"\", f); print f } }'"
plant scripts/github-sync '    *)      cid="$(printf '"'"'%s'"'"' "$t" | sed -n '"'"'s/^\([MI][0-9][0-9]*\) — .*/\1/p'"'"')" ;;'
plant lib/plan.sh "  [ -n \"\$id\" ] && [[ \$id =~ ^[A-Z][0-9]{3,}\$ ]]"
# and a comment that mentions a shape is not code
rm -rf "$P"; mkdir -p "$P/lib"; printf '# an id used to be I[0-9][0-9][0-9][0-9]\n' > "$P/lib/x.sh"
[ -z "$(scan "$P")" ] || fail "the scan failed a comment line"
echo "    scan: each planted spelling fails it, and a comment does not"

# ---------------------------------------------------------------- 2. validate
"$MJ" init >/dev/null
pj_init
pj_milestone M000
pj_issue I0001 M000
expect_exit 0 "$MJ" plan validate
for bad in I12 i1234 V-603; do
  pj_issue "$bad" M000
  "$MJ" plan validate > "$T/validate.out" 2>&1 && fail "plan validate passed an issue whose id is $bad"
  grep -q "id_grammar" "$T/validate.out" || fail "plan validate did not name the id grammar for $bad: $(cat "$T/validate.out")"
  grep -qF -- "$bad" "$T/validate.out" || fail "plan validate did not name $bad: $(cat "$T/validate.out")"
  rm -f ".ai/repo/project/issues/$bad.yaml"
done
echo "    validate: I12, i1234 and V-603 are each refused by name"

# OSCILLA's layout: a capital letter and three digits, with milestone M048
pj_milestone M048 2
pj_issue V603 M048
pj_issue U001 M048
pj_issue R022 M048 V603
expect_exit 0 "$MJ" plan validate
expect_grep '2 milestone\(s\), 4 issue\(s\), 0 failure\(s\)'
echo "    validate: V603, U001 and R022 under M048 pass"

# and this repository
( cd "$ROOT" && "$MJ" plan validate > "$T/repo.out" 2>&1 ) || fail "plan validate fails on this repository: $(tail -5 "$T/repo.out")"
echo "    validate: this repository passes"

# ---------------------------------------------------------------- 3. plan ids
"$RB" plan ids --format json > "$T/ids.json" || fail "plan ids failed"
ids() { jq -r "$1" "$T/ids.json"; }
[ "$(ids '.mode')" = declared ] || fail "plan ids answered mode $(ids '.mode')"
[ "$(ids '.ids | map(select(.kind == "issue")) | map(.id) | join(" ")')" = "I0001 R022 U001 V603" ] \
  || fail "plan ids lists the issues as $(ids '.ids | map(select(.kind == "issue")) | map(.id)')"
[ "$(ids '.ids | map(select(.kind == "milestone")) | map(.id) | join(" ")')" = "M000 M048" ] \
  || fail "plan ids lists the milestones as $(ids '.ids | map(select(.kind == "milestone")) | map(.id)')"
[ "$(ids '.ids | map(select(.shaped | not)) | length')" = 0 ] || fail "an id of the fixture is called unshaped"
[ "$(ids '.ids[] | select(.id == "V603") | .path')" = ".ai/repo/project/issues/V603.yaml" ] || fail "V603's path is not its file"
[ "$(ids '.malformed | length')" = 0 ] || fail "plan ids names a malformed issue where there is none"
# the text form the shell tool reads: one tab-separated line per record
"$RB" plan ids > "$T/ids.txt" || fail "plan ids (text) failed"
[ "$(awk -F'\t' '$2 == "issue" && $3 == "shaped" { n++ } END { print n + 0 }' "$T/ids.txt")" = 4 ] \
  || fail "the text form does not list four shaped issues: $(cat "$T/ids.txt")"
# a malformed issue is listed, unshaped, and named
pj_issue i1234 M000
"$RB" plan ids --format json > "$T/ids.json" || fail "plan ids failed over a malformed id"
[ "$(ids '.malformed | join(" ")')" = "i1234" ] || fail "plan ids does not name i1234 as malformed: $(ids '.malformed')"
[ "$(ids '.ids[] | select(.id == "i1234") | .shaped')" = false ] || fail "i1234 is not listed unshaped"
rm -f .ai/repo/project/issues/i1234.yaml
echo "    plan ids: every record with its kind, shape and path; a malformed issue is named"

named() { "$RB" plan ids --named-by "$@" --format json; }
got="$(named --title 'feat(studio): V603 pinch zoom' --branch 'chore/plan-done-v603-u001' | jq -r '.ids | map(.id) | join(" ")')"
[ "$got" = "V603 U001" ] || fail "the title and the branch name [$got], not [V603 U001]"
got="$(named --title 'feat(studio): V603 pinch zoom' | jq -r '.ids | map(.id + ":" + .kind) | join(" ")')"
[ "$got" = "V603:issue" ] || fail "the title names [$got]"
got="$(named --branch 'chore/plan-done-v603-u001' | jq -r '.ids | map(.id) | join(" ")')"
[ "$got" = "V603 U001" ] || fail "the branch names [$got]: an id inside a component, upper-cased"
got="$(named --title 'under M048 and I0001' | jq -r '.ids | map(.id + ":" + .kind) | join(" ")')"
[ "$got" = "M048:milestone I0001:issue" ] || fail "a milestone's kind is its directory: [$got]"
got="$(named --title 'H264 at v3.13.0, and V999' | jq -c '.ids')"
[ "$got" = "[]" ] || fail "H264 and V999 name $got, and no such record exists"
got="$(named --title 'H264 at v3.13.0, and V999' | jq -r '.unresolved | join(" ")')"
[ "$got" = "H264 V999" ] || fail "the words with the shape and no record are [$got], not [H264 V999]"
got="$(named --title 'I2418x I241 XI2419 (V603)' | jq -r '.ids | map(.id) | join(" ")')"
[ "$got" = "V603" ] || fail "an id inside a longer word is read: [$got]"
# the text form a script reads
"$RB" plan ids --named-by --title 'V603 and V999' > "$T/named.txt" || fail "plan ids --named-by (text) failed"
grep -qx "$(printf 'V603\tissue\tshaped\t.ai/repo/project/issues/V603.yaml')" "$T/named.txt" || fail "the text form lacks V603: $(cat "$T/named.txt")"
grep -qx "$(printf 'V999\t-\tunresolved\t-')" "$T/named.txt" || fail "the text form lacks the unresolved V999: $(cat "$T/named.txt")"
echo "    plan ids --named-by: the ids a title and a branch name, by the one predicate and the one scan"

# ---------------------------------------------------------------- 4. the MCP tool
# The same answer through the registry's MCP projection, against this repository: one
# standalone session, a tools/call of majordomus_plan_ids in each mode, no port and no lease.
# MAJORDOMUS_SHARE is unset for the child because an exported one from the operator's shell
# points at another checkout's distribution and makes the answer that checkout's.
mcp_call() { # tool arguments -> the typed answer on stdout
  { printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case2901","version":"0"}}}\n'
    printf '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
    printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"%s","arguments":%s}}\n' "$1" "$2"
  } | env -u MAJORDOMUS_SHARE "$RB" mcp --standalone --repo "$ROOT" 2>"$T/mcp.err" | sed -n 2p > "$T/mcp.frame"
  jq -e '.result.structuredContent' "$T/mcp.frame" 2>/dev/null \
    || fail "$1 returned no typed answer: $(head -c 400 "$T/mcp.frame") $(head -3 "$T/mcp.err")"
}
mcp_call majordomus_plan_ids '{}' > "$T/mcp-ids.json"
[ "$(jq -r '.mode' "$T/mcp-ids.json")" = declared ] || fail "majordomus_plan_ids answered mode $(jq -r '.mode' "$T/mcp-ids.json")"
[ "$(jq -r '.grammar' "$T/mcp-ids.json")" = '^[A-Z][0-9]{3,}$' ] || fail "majordomus_plan_ids answered grammar $(jq -r '.grammar' "$T/mcp-ids.json")"
[ "$(jq -r '.ids[] | select(.id == "I2901") | .kind + " " + .path' "$T/mcp-ids.json")" = "issue .ai/repo/project/issues/I2901.yaml" ] \
  || fail "majordomus_plan_ids does not list I2901 as an issue at its file"
mcp_call majordomus_plan_ids '{"named_by":true,"title":"feat(ui): one grammar (I2901), after Z9999"}' > "$T/mcp-named.json"
[ "$(jq -r '.ids | map(.id) | join(" ")' "$T/mcp-named.json")" = "I2901" ] || fail "majordomus_plan_ids --named-by names $(jq -c '.ids' "$T/mcp-named.json")"
[ "$(jq -r '.unresolved | join(" ")' "$T/mcp-named.json")" = "Z9999" ] || fail "majordomus_plan_ids leaves unresolved $(jq -c '.unresolved' "$T/mcp-named.json")"
echo "    mcp: majordomus_plan_ids answers both modes through the registry's MCP projection"
