# majordomus-covers: start finish decision
# majordomus-negative: start finish
# majordomus-skill: brainstorm
# A brainstorm closes into records (I4819, intent exploration-closes-into-records).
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
. "$ROOT/test/lib.sh"
SKILL="$ROOT/.ai/repo/skills/brainstorm/SKILL.md"
[ -f "$SKILL" ] || { echo "    the brainstorm skill is missing"; exit 1; }
# the canonical copy ships with the tool; this repository's is the copy update installed (I4820)
cmp -s "$ROOT/share/skeleton/ai/repo/skills/brainstorm/SKILL.md" "$SKILL" \
  || { echo "    this repository's brainstorm skill is not the copy the tool ships"; exit 1; }
grep -q 'majordomus start ".*" --profile explore' "$SKILL" \
  || { echo "    the brainstorm skill does not open its task under the explore profile"; exit 1; }
grep -q 'majordomus://skill/brainstorm' "$ROOT/.ai/repo/profiles/explore.yaml" \
  || { echo "    this repository's explore profile does not invoke the brainstorm skill"; exit 1; }
# a shipped profile invokes only a skill the install ships: an invocation of a skill a fresh
# layer lacks fails its skills verify and doctor (the critique of 2026-11-28)
for ref in $(grep -oh 'majordomus://skill/[a-z0-9-]*' "$ROOT"/share/skeleton/profiles/*.yaml | sort -u); do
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

# 1-2: nothing written, no decision: refused for the missing decision, not for a verify command
expect_exit 0 "$MJ" start "which cache to use" --scope .ai/repo/project --profile explore
expect_grep "profile=explore"
id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
note
expect_exit 10 "$MJ" finish --outcome completed
expect_grep "profile explore requires an entry 'Task: $id'"
expect_no_grep "requires --verify-command"

# 4 (no file): the decision closes it, and no verify command is asked for
expect_exit 0 "$MJ" decision add "keep the current cache" --why "options ranked by cost" \
  --rejected "a second cache: duplicates the first"
note
expect_exit 0 "$MJ" finish --outcome completed
expect_grep "finish: $id completed"

# 3 (layer): a record written under .ai/ asks for no verify command
expect_exit 0 "$MJ" start "how to shard the queue" --scope .ai/repo/project --profile explore
id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
mkdir -p .ai/repo/project
printf 'an option\n' > .ai/repo/project/option.txt
expect_exit 0 "$MJ" decision add "shard by tenant" --why "ranked first on isolation"
note
expect_exit 0 "$MJ" finish --outcome completed
expect_grep "verification $id — not required by profile explore"
expect_grep "finish: $id completed"
git add -A >/dev/null 2>&1; git commit -qm "the record" >/dev/null 2>&1 || true

# 3 (outside the layer): a scope that names source does not start (I4821)
expect_exit 15 "$MJ" start "where the queue lives" --scope .ai/repo/project,notes --profile explore
expect_grep "scope entry 'notes' is outside the record sections"
# a changed file refuses completed, verify command or not, and is the only finding for it
expect_exit 0 "$MJ" start "where the queue lives" --scope .ai/repo/project --profile explore
id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
printf 'a sketch\n' > sketch.md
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
