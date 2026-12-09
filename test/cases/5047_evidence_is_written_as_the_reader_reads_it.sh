# majordomus-covers: plan
# majordomus-negative: plan
# Evidence is written as the reader reads it (I5047). `plan evidence` wrote every value as
# `"<value>"` with only `"` escaped. A value carrying a newline became a multi-line scalar
# the layer's YAML subset has no form for, and the whole project model stopped parsing
# (`cannot parse line N`), so every later plan command failed until the record was repaired
# by hand; and neither reader unescapes a double-quoted scalar, so `"` came back as `\"`.
#
# What it proves, in order:
#   1  a newline in --command (the observed value began with two) exits 2 naming --command,
#      the record is byte for byte as it was, and no ledger line is written
#   2  a carriage return, a tab, a control character and DEL are refused the same way, on
#      --result, --artifact and --command; a newline in --covers is refused rather than
#      read by grep as two patterns, one of which matches a declared token
#   3  a value holding `"`, `\`, a literal `\n`, `: `, ` # `, `'` and non-ASCII text is
#      recorded, and both readers give it back byte for byte: the shell reader through
#      `plan show`, the executable's index through objects.get
#   4  a value without `"` or `\` keeps the double-quoted form every existing entry has;
#      a value of quotes only round-trips too
#   5  the model still parses: plan validate exits 0
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
"$MJ" init >/dev/null
pj_init
pj_milestone M000
pj_issue I0001 M000
git add -A >/dev/null
git commit -qm "the plan"
export MAJORDOMUS_NOW=2026-12-05T10:00:00Z
F=.ai/repo/project/issues/I0001.yaml
L=.ai/local/state/ledger.jsonl
S="$T/.git/case5047"; mkdir -p "$S"
cp "$F" "$S/before"
unchanged() {
  cmp -s "$S/before" "$F" && return 0
  echo "    the record changed although the value was refused:"; cat "$F"; exit 1
}
evidence_lines() {
  local n; n="$(grep -c '"event":"plan_evidence"' "$L" 2>/dev/null)" || :
  printf '%s' "${n:-0}"
}

# --- 1  the observed value: a newline (two, leading) in --command
expect_exit 2 "$MJ" plan evidence I0001 --covers proof --type ci \
  --command $'\n\nbash test/run.sh 1' --result ok
expect_grep 'evidence --command carries a newline'
expect_grep 'nothing was written'
unchanged
expect_exit 2 "$MJ" plan evidence I0001 --covers proof --type ci --command x \
  --result $'line one\nline two'
expect_grep 'evidence --result carries a newline'
unchanged
[ "$(evidence_lines)" = 0 ] || { echo "    a refused value wrote a ledger line"; exit 1; }

# --- 2  every other control character, on every field
expect_exit 2 "$MJ" plan evidence I0001 --covers proof --type ci --command x \
  --result $'ok\r'
expect_grep 'evidence --result carries a carriage return'
unchanged
expect_exit 2 "$MJ" plan evidence I0001 --covers proof --type artifact \
  --artifact $'out/a\tb.json'
expect_grep 'evidence --artifact carries a tab'
unchanged
expect_exit 2 "$MJ" plan evidence I0001 --covers proof --type ci --command $'x\001y'
expect_grep 'evidence --command carries a control character'
unchanged
expect_exit 2 "$MJ" plan evidence I0001 --covers proof --type ci --command $'x\177'
expect_grep 'evidence --command carries a control character'
unchanged
expect_exit 2 "$MJ" plan evidence I0001 --covers $'proof\nzzz' --type ci --command x
expect_grep 'evidence --covers carries a newline'
unchanged
[ "$(evidence_lines)" = 0 ] || { echo "    a refused value wrote a ledger line"; exit 1; }
expect_exit 0 "$MJ" plan validate

# --- 3  a value with every character the old writer lost round-trips through both readers
V='say "hi" \n back\slash: colon # hash it'"'"'s ünïcødé → ok'
expect_exit 0 "$MJ" plan evidence I0001 --covers proof --type ci --command "$V" --result "$V"
expect_exit 0 "$MJ" plan show I0001
grep -qxF "| proof | ci | \`$V\` | $V |" <<<"$LAST_OUT" \
  || { echo "    plan show does not give the value back:"
       printf '%s\n' "$LAST_OUT" | grep -F '| proof'; exit 1; }
RB_OUT="$(MAJORDOMUS_SHARE="$ROOT/share" "$RB" run objects.get --input '{"uri":"majordomus://issue/I0001"}' --format json \
  --repo "$T" 2>/dev/null)" || { echo "    objects.get failed"; exit 1; }
jq -e --arg v "$V" '.output.metadata.evidence[0] | .command == $v and .result == $v
    and .covers == "proof"' <<<"$RB_OUT" >/dev/null \
  || { echo "    the executable's index does not give the value back:"; \
       jq '.output.metadata.evidence' <<<"$RB_OUT"; exit 1; }

# --- 4  the ordinary form is kept; quotes only round-trip
expect_exit 0 "$MJ" plan evidence I0001 --covers proof --type artifact \
  --artifact "it's out/a.json"
grep -qxF "    artifact: \"it's out/a.json\"" "$F" \
  || { echo "    a value without \" or \\ lost its double quotes:"; cat "$F"; exit 1; }
Q="'\"''\"'"
expect_exit 0 "$MJ" plan evidence I0001 --covers proof --type ci --command "$Q"
RB_OUT="$(MAJORDOMUS_SHARE="$ROOT/share" "$RB" run objects.get --input '{"uri":"majordomus://issue/I0001"}' --format json \
  --repo "$T" 2>/dev/null)" || { echo "    objects.get failed"; exit 1; }
jq -e --arg a "it's out/a.json" --arg q "$Q" '.output.metadata.evidence
    | (.[1].artifact == $a) and (.[2].command == $q)' <<<"$RB_OUT" >/dev/null \
  || { echo "    the index does not give the quoted values back:"; \
       jq '.output.metadata.evidence' <<<"$RB_OUT"; exit 1; }
expect_exit 0 "$MJ" plan show I0001
grep -qxF "| proof | ci | \`$Q\` |  |" <<<"$LAST_OUT" \
  || { echo "    plan show does not give the quotes back:"
       printf '%s\n' "$LAST_OUT" | grep -F '| proof'; exit 1; }

# --- 5  the model parses
expect_exit 0 "$MJ" plan validate
[ "$(evidence_lines)" = 3 ] \
  || { echo "    expected three plan_evidence lines:"; grep plan_evidence "$L"; exit 1; }
