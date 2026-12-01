# majordomus-covers: start finish decision question
# majordomus-negative: start finish
# majordomus-skill: brainstorm
# A brainstorm closes into records (I4819, I4824, intent exploration-closes-into-records).
#
# The explore profile ships with the tool, so a fresh install has it, and the brainstorm skill
# opens its task under it. What is proved, in a fresh install:
#   1  the profile is seeded by init and starts a task, the skill's start line names it, and no
#      shipped profile invokes a skill the install does not ship
#   2  a task that wrote nothing still cannot finish completed without a decision record
#   3  a record written under .ai/ is the layer's, not a changed file: no verify command is
#      asked for; an explore task changes no source (I4821): a scope outside the record sections
#      does not start, and a file changed outside them refuses completed whatever the verify
#      command, and closes partial with the file named (case 4789 holds the rest)
#   4  with the decision recorded through `majordomus decision add`, it finishes completed
#   5  completed, partial and blocked each need a tracked record the task wrote, an intent or
#      an ADR among the files it touched (I4824): a decision, a question, a project file that
#      is no intent, the ADR index, a record an earlier task committed and a deleted ADR are
#      none; an intent in a new intents/ directory is one, and with a question open it closes
#      partial; no_match needs none; the decision is still asked of completed; and finish
#      lists every record the task wrote, the tracked ones by path and the local ones by text;
#      the requirement follows what start recorded, so a profile edited mid-task asks no less,
#      and context names it
. "$ROOT/test/lib.sh"
SKILL="$ROOT/.ai/repo/skills/brainstorm/SKILL.md"
[ -f "$SKILL" ] || { echo "    the brainstorm skill is missing"; exit 1; }
# the canonical copy ships with the tool; this repository's is the copy update installed (I4820)
cmp -s "$ROOT/share/skeleton/ai/repo/skills/brainstorm/SKILL.md" "$SKILL" \
  || { echo "    this repository's brainstorm skill is not the copy the tool ships"; exit 1; }
grep -q 'majordomus start ".*" --profile explore' "$SKILL" \
  || { echo "    the brainstorm skill does not open its task under the explore profile"; exit 1; }
grep -q '^  - every option closed into a record that travels with the repository - .* non_goals or Alternatives' "$SKILL" \
  || { echo "    the brainstorm skill's outputs do not name where the rejected options go"; exit 1; }
grep -q 'majordomus://skill/brainstorm' "$ROOT/.ai/repo/profiles/explore.yaml" \
  || { echo "    this repository's explore profile does not invoke the brainstorm skill"; exit 1; }
# a shipped profile invokes only a skill the install ships: an invocation of a skill a fresh
# layer lacks fails its skills verify and doctor (the critique of 2026-11-28)
for ref in $(grep -oh 'majordomus://skill/[a-z0-9-]*' "$ROOT"/share/skeleton/profiles/*.yaml | LC_ALL=C sort -u); do
  [ -f "$ROOT/share/skeleton/ai/repo/skills/${ref#majordomus://skill/}/SKILL.md" ] \
    || { echo "    a shipped profile invokes $ref, which no install receives"; exit 1; }
done

"$MJ" init >/dev/null
"$MJ" update >/dev/null
# the installed layer is committed, so that what a task writes is the task's own change
git add -A >/dev/null 2>&1; git commit -qm "the installed layer" >/dev/null 2>&1 || true
[ -f .ai/repo/profiles/explore.yaml ] || { echo "    init did not seed the explore profile"; exit 1; }
[ -f .ai/repo/skills/brainstorm/SKILL.md ] || { echo "    init did not seed the brainstorm skill"; exit 1; }
note() { printf '# Objective\no\n\n# Current State\ns\n\n# Next Action\nn\n' | "$MJ" handover >/dev/null; }
intent() { mkdir -p .ai/repo/project/intents; printf 'id: %s\ntitle: "%s"\nstatement: "%s"\nnon_goals:\n  - "a second cache: rejected - it duplicates the first"\n' "$1" "$1" "$1" > ".ai/repo/project/intents/$1.yaml"; }
NEEDS='profile explore requires a tracked record this task wrote'

# 1-2: nothing written, no decision: refused for the missing decision and the missing record,
# not for a verify command
expect_exit 0 "$MJ" start "which cache to use" --scope .ai/repo/project,.ai/repo/adrs --profile explore
expect_grep "profile=explore"
id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
head0="$(git rev-parse HEAD)"
note
expect_exit 10 "$MJ" finish --outcome completed
expect_grep "profile explore requires an entry 'Task: $id'"
expect_grep "FAIL record +$id — $NEEDS — an intent under \.ai/repo/project/intents/ or an ADR under \.ai/repo/adrs/ — and none is among the files touched since ${head0:0:12}"
expect_grep 'majordomus intent propose --title'
expect_no_grep "requires --verify-command"

# 5: a decision alone is no record, on completed, partial and blocked alike
expect_exit 0 "$MJ" decision add "keep the current cache" --why "options ranked by cost" \
  --rejected "a second cache: duplicates the first"
for outcome in completed partial blocked; do
  note
  expect_exit 10 "$MJ" finish --outcome "$outcome"
  expect_grep "$NEEDS"
  expect_grep "then majordomus finish --outcome $outcome"
done
expect_no_grep "count toward partial only"
# a question alone is checkout-local: it counts toward partial only, never as the record
expect_exit 0 "$MJ" question add "which tenant key does the cache use"
note
expect_exit 10 "$MJ" finish --outcome partial
expect_grep "$NEEDS.*; its 1 question\(s\) are checkout-local and count toward partial only: carry each into the record"
# a project file that is no intent, and the ADR section's index, are no record either
printf 'an option\n' > .ai/repo/project/option.txt
printf '\nan aside\n' >> .ai/repo/adrs/README.md
note
expect_exit 10 "$MJ" finish --outcome partial
expect_grep "$NEEDS"
git checkout -q -- .ai/repo/adrs/README.md; rm -f .ai/repo/project/option.txt
# an intent written into a new intents/ directory (git names the directory once) is the record;
# the open question still refuses completed, and partial closes it, listing every record
intent keep-the-current-cache
note
expect_exit 10 "$MJ" finish --outcome completed
expect_grep "OK +record +$id — 1 tracked record\(s\) this task wrote: \.ai/repo/project/intents/keep-the-current-cache\.yaml"
expect_no_grep "$NEEDS"
note
expect_exit 0 "$MJ" finish --outcome partial
expect_grep '^record +intent +\.ai/repo/project/intents/keep-the-current-cache\.yaml$'
expect_grep '^record +decision +keep the current cache \(checkout-local; majordomus continuity publish carries it\)$'
expect_grep '^record +question +which tenant key does the cache use \(checkout-local\)$'
expect_no_grep '^record +adr'
expect_grep "finish: $id partial"
expect_exit 0 "$MJ" question resolve "which tenant key" --answer "the tenant id"
git add -A >/dev/null 2>&1; git commit -qm "the intent" >/dev/null 2>&1 || true

# 5: a record an earlier task committed is not this task's; the decision alone is refused
expect_exit 0 "$MJ" start "how to shard the queue" --scope .ai/repo/project,.ai/repo/adrs --profile explore
id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
expect_exit 0 "$MJ" decision add "shard by tenant" --why "ranked first on isolation"
note
expect_exit 10 "$MJ" finish --outcome completed
expect_grep "$NEEDS"
# 3 (layer) and 4: an ADR the task wrote closes it completed, and no verify command is asked for
printf '# 1. Shard by tenant\n\n## Alternatives\n\n- by key: rejected, hot tenants\n' > .ai/repo/adrs/0001-shard-by-tenant.md
note
expect_exit 0 "$MJ" finish --outcome completed
expect_grep "verification $id — not required by profile explore"
expect_grep '^record +adr +\.ai/repo/adrs/0001-shard-by-tenant\.md$'
expect_grep '^record +decision +shard by tenant \(checkout-local; majordomus continuity publish carries it\)$'
expect_no_grep '^record +(intent|question)'
expect_grep "finish: $id completed"
git add -A >/dev/null 2>&1; git commit -qm "the record" >/dev/null 2>&1 || true

# 5: a deleted ADR is no record; an intent without the decision is refused for the decision
expect_exit 0 "$MJ" start "drop the shard record" --scope .ai/repo/project,.ai/repo/adrs --profile explore
id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
git rm -q .ai/repo/adrs/0001-shard-by-tenant.md
expect_exit 0 "$MJ" decision add "the shard record is withdrawn" --why "superseded by the intent"
note
expect_exit 10 "$MJ" finish --outcome completed
expect_grep "$NEEDS"
git reset -q HEAD -- .ai/repo/adrs/0001-shard-by-tenant.md; git checkout -q -- .ai/repo/adrs/0001-shard-by-tenant.md
note
expect_exit 0 "$MJ" finish --outcome no_match --note <(printf '# Reason\nthe record stays\n')
expect_grep "finish: $id no_match"
expect_exit 0 "$MJ" start "where the shard key lives" --scope .ai/repo/project,.ai/repo/adrs --profile explore
id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
intent the-shard-key-is-the-tenant
note
expect_exit 10 "$MJ" finish --outcome completed
expect_grep "profile explore requires an entry 'Task: $id'"
expect_grep "OK +record +$id — 1 tracked record"
rm -f .ai/repo/project/intents/the-shard-key-is-the-tenant.yaml
# no_match says the work went nowhere, and asks for no record
expect_exit 0 "$MJ" finish --outcome no_match --note <(printf '# Reason\nnothing worth recording\n')
expect_no_grep "$NEEDS"
expect_grep "finish: $id no_match"

# 5: the requirement is the one start recorded: a profile edited mid-task to drop it asks no
# less, and context names it
expect_exit 0 "$MJ" start "whether to cache at all" --scope .ai/repo/project,.ai/repo/adrs --profile explore
id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
expect_grep '^tracked_record_required: true$' .ai/local/state/current.yaml
expect_exit 0 "$MJ" context
expect_grep 'decision record, tracked record \(intent or ADR\), writes records only'
cp .ai/repo/profiles/explore.yaml explore.saved
sed 's/^  tracked_record_required: true$/  tracked_record_required: false/' explore.saved > .ai/repo/profiles/explore.yaml
grep -q '^  tracked_record_required: false$' .ai/repo/profiles/explore.yaml \
  || { echo "    the fixture profile still asks for a tracked record"; exit 1; }
expect_exit 0 "$MJ" decision add "no cache" --why "ranked first on simplicity"
note
expect_exit 10 "$MJ" finish --outcome partial
expect_grep "$NEEDS"
mv explore.saved .ai/repo/profiles/explore.yaml
expect_exit 0 "$MJ" finish --outcome no_match --note <(printf '# Reason\nthe question was withdrawn\n')
expect_grep "finish: $id no_match"

# 3 (outside the layer): a scope that names source does not start (I4821)
expect_exit 15 "$MJ" start "where the queue lives" --scope .ai/repo/project,notes --profile explore
expect_grep "scope entry 'notes' is outside the record sections"
# a changed file refuses completed, verify command or not, and is the only finding for it
expect_exit 0 "$MJ" start "where the queue lives" --scope .ai/repo/project --profile explore
id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
printf 'a sketch\n' > sketch.md
intent the-queue-stays-local
expect_exit 0 "$MJ" decision add "the queue stays local" --why "ranked first on latency"
note
expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -f sketch.md"
expect_grep 'FAIL scope +sketch\.md — outside the record sections .*: profile explore writes records only'
expect_no_grep 'sketch\.md — outside claimed scope'
# partial closes it, with the file named
note
expect_exit 0 "$MJ" finish --outcome partial
expect_grep 'WARN scope +sketch\.md — outside the record sections'
expect_grep "finish: $id partial"
