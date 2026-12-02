# majordomus-covers: session
# The tracked session record carries what an auditor asks of a closed episode: the decisions,
# every refused finish with the doctrines that refused it, and every accepted finish with the
# verification that ran, its exit and its tree; and doctor notices an end event that never
# closed its episode (I4950).
#
# The record is the only part of an episode that reaches everybody: the ledger it is derived
# from is checkout-local. Before this, a refusal and a verification run never left the ledger,
# and in this repository's own primary checkout 116 end events had arrived since the last
# close without one closing its episode, because the checkout's hook carried no timeout and
# the provider stopped it after 1.5 seconds. The doctor counted failures, and a hook stopped
# before it could fail wrote none, so it said "none failed".
. "$ROOT/test/lib.sh"
"$MJ" init >/dev/null
git add . >/dev/null 2>&1; git commit -qm layer >/dev/null 2>&1 || true
mkdir -p lib && echo a > lib/a && git add lib && git commit -qm base
LED=.ai/local/state/ledger.jsonl

# ---------------------------------------------------------------- one audited episode
"$MJ" session start --owner tester >/dev/null
expect_exit 0 "$MJ" start 'narrow the parser' --scope lib
echo 'tabs are refused' >> lib/a
expect_exit 0 "$MJ" decision add 'Refuse tabs in the parser' --why 'the grammar counts columns'
printf '# Objective\no\n\n# Current State\nc\n\n# Next Action\nn\n' | "$MJ" handover >/dev/null
expect_exit 10 "$MJ" finish --outcome completed
expect_grep '^- majordomus\.verification-integrity$'
# The command names the checkout's own root, which a shared record must not carry.
expect_exit 0 "$MJ" finish --outcome completed --verify-command "grep -q tabs $PWD/lib/a"
rec="$(printf 'parser narrowed\n' | "$MJ" session close)"
[ -f "$rec" ] || { echo "    close printed a path that is not a file: $rec"; exit 1; }

expect_grep '^decisions:$' "$rec"
expect_grep '^  - "Refuse tabs in the parser"$' "$rec"
expect_grep '^refusals:$' "$rec"
expect_grep '^  - "t-[0-9]+-[0-9a-f]+: claimed completed, 1 unmet, refused by majordomus\.verification-integrity"$' "$rec"
expect_grep '^finishes:$' "$rec"
expect_grep '^  - "t-[0-9]+-[0-9a-f]+: completed, verified by `grep -q tabs lib/a` \(exit 0, tree [0-9a-f]{12}\)"$' "$rec"
# the root was dropped, not merely moved: no absolute path anywhere in the record
expect_no_grep "$PWD" "$rec"
# The tree is the one finish recorded, not a guess.
tree="$(grep '"event":"task.finished"' "$LED" | sed -n 's/.*"tree":"\([0-9a-f]\{12\}\).*/\1/p' | tail -n 1)"
[ -n "$tree" ] || { echo "    the ledger's finish carries no tree"; exit 1; }
expect_grep "tree $tree\\)\"\$" "$rec"
# The record still validates against its closed field set.
"$MJ" doctor > "$T/doc" 2>&1 || true
grep -qE 'FAIL +session ' "$T/doc" && { echo "    a record with the new fields fails its own contract"; grep -E 'FAIL +session ' "$T/doc"; exit 1; }
grep -qE 'OK +session ' "$T/doc" || { echo "    doctor did not judge the session records"; grep -i session "$T/doc"; exit 1; }

# ---------------------------------------------------------------- empty is written as empty
"$MJ" session start --owner tester >/dev/null
rec2="$(printf 'nothing judged\n' | "$MJ" session close)"
expect_grep '^refusals: \[\]$' "$rec2"
expect_grep '^finishes: \[\]$' "$rec2"

# ---------------------------------------------------------------- an accepted finish without a verification
"$MJ" session start --owner tester >/dev/null
expect_exit 0 "$MJ" start 'a partial piece' --scope lib
printf '# Objective\no\n\n# Current State\nc\n\n# Next Action\nn\n' | "$MJ" handover >/dev/null
expect_exit 0 "$MJ" finish --outcome partial
rec3="$(printf 'partial\n' | "$MJ" session close)"
expect_grep '^  - "t-[0-9]+-[0-9a-f]+: partial, no verification"$' "$rec3"
expect_no_grep '^  - "t-.*claimed' "$rec3"

# ---------------------------------------------------------------- an end event the provider cut short
# Before any unfinished end, doctor says every end closed or said why not.
"$MJ" session start --owner tester --provider claude-code --provider-session cc-cut-1 >/dev/null 2>&1 \
  || "$MJ" session start --owner tester >/dev/null
sid="$(sed -n 's/^session_id: //p' .ai/local/state/sessions-open/*.yaml .ai/local/state/session-current.yaml 2>/dev/null | head -n 1)"
[ -n "$sid" ] || { echo "    no open episode to cut short"; exit 1; }
# What a stopped hook leaves: the receipt, stamped with its episode, and nothing after it.
printf '{"ts":"%s","event":"provider.event.received","head":"x","branch":"main","by":"test","session":"%s","provider":"claude-code","provider_event":"end","provider_session":"cc-cut-1"}\n' \
  "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$sid" >> "$LED"
"$MJ" doctor > "$T/doc" 2>&1 || true
grep -qE 'FAIL +lifecycle +end events .*1 episode\(s\) received an end event and neither closed nor reported a failure' "$T/doc" \
  || { echo "    doctor did not name the episode whose end event never closed it"; cat "$T/doc"; exit 1; }
# Once the episode closes, the finding clears: it is about this shape, not about the count.
printf 'closed late\n' | "$MJ" session close >/dev/null 2>&1 || "$MJ" recover episodes >/dev/null 2>&1 || true
"$MJ" doctor > "$T/doc" 2>&1 || true
grep -qE 'FAIL +lifecycle +end events' "$T/doc" && { echo "    the finding outlived the close"; cat "$T/doc"; exit 1; }
grep -qE 'OK +lifecycle +end events' "$T/doc" \
  || { echo "    doctor did not say every end event closed its episode"; cat "$T/doc"; exit 1; }

# ---------------------------------------------------------------- the cause, read before it happens
# A hook configuration whose handlers carry no timeout is named by doctor every time, not only
# by `capture install`, which leaves a configuration somebody edited alone. Everything below
# acts on this case's own scratch repository.
if command -v jq >/dev/null 2>&1; then
  cfg=.claude/settings.json
  expect_exit 0 "$MJ" capture install --provider claude-code
  "$MJ" doctor > "$T/doc" 2>&1 || true
  grep -qE 'OK +lifecycle +hook timeouts .*every hook handler carries' "$T/doc" \
    || { echo "    doctor did not read the timeouts install wrote"; grep -i timeout "$T/doc"; exit 1; }
  # what this repository's own file looked like: hand-edited, every timeout absent
  sed -E -e '/^ *"timeout": [0-9]+$/d' -e 's/^( *"command": ".*"),$/\1/' "$cfg" > "$T/cfg"
  cp "$T/cfg" "$cfg"
  "$MJ" doctor > "$T/doc" 2>&1 || true
  grep -qE 'FAIL +lifecycle +hook timeouts .*: 4 hook handler\(s\) carry no timeout' "$T/doc" \
    || { echo "    doctor did not name the hooks that carry no timeout"; grep -i timeout "$T/doc"; exit 1; }
fi
exit 0
