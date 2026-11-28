# majordomus-covers: init start
# majordomus-skill: brainstorm
# A brainstorm gathers each declared advisor's position before converging, and carries the
# disagreements into the record it closes into (I4822, intent exploration-closes-into-records,
# criterion positions-are-gathered-before-converging).
#
# The brainstorm skill's step 5 names the reasoning commands that already exist (ADR 0098);
# no new transport. What is proved, in a fresh install:
#   1  the installed skill is the shipped one, and its step 5 names each command run below,
#      gathers the advisors' positions before the worker states its own, and says what to do
#      when none is available, in the tool's own words (`0 available`)
#   2  with two fixture advisors declared, `reasoning advisors` lists both available, the
#      framed question is recorded with no hypothesis, and the transport the skill names
#      records one completed position per advisor, before any position of the worker's
#   3  the disagreement recorded from those positions is derived: the assessment stands
#      disputed, the divergent assumptions are the advisors' own, a disagreement of one
#      position is refused, and every record stays under .ai/local/state/reasoning
#   4  with no advisor declared, and with the shipped catalogue on a machine that has none of
#      them, `reasoning advisors` reports `0 available`, the step the skill names for it, and
#      the transport consults nobody and decides locally
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
command -v jq >/dev/null 2>&1 || skip "no jq"
node="$(node -p 'process.execPath' 2>/dev/null)" || {
  [ -z "${CI:-}" ] || { echo "    node is required on CI: the reasoning transport cannot run"; exit 1; }
  skip "no node: the reasoning transport cannot run"; }
S="$(mktemp -d "${TMPDIR:-/tmp}/mj4799.XXXXXX")"; trap 'rm -rf "$S"' EXIT
MAJORDOMUS_FLEET=off; export MAJORDOMUS_FLEET
SK=.ai/repo/skills/brainstorm/SKILL.md

# ---------------------------------------------------------------- 1. the skill names the commands
"$MJ" init >/dev/null
git add -A >/dev/null 2>&1; git commit -qm "the installed layer" >/dev/null 2>&1 || true
cmp -s "$ROOT/share/skeleton/ai/repo/skills/brainstorm/SKILL.md" "$SK" \
  || { echo "    init did not seed the brainstorm skill the tool ships"; exit 1; }
awk '/^## 5\. Converge$/ { p = 1; next } /^## / { p = 0 } p' "$SK" > "$S/step5"
[ -s "$S/step5" ] || { echo "    the skill has no step 5 (Converge)"; exit 1; }
for named in 'majordomus reasoning advisors' 'majordomus reasoning record' \
  'scripts/advisor-consult --assessment' 'majordomus reasoning status' \
  'majordomus reasoning explain' '{"kind":"assessment"' '{"kind":"plan"' \
  '{"kind":"disagreement"' '"divergent_assumptions"' '`0 available`' \
  '"no advisor was declared"' '.ai/local/state/reasoning/' 'without a `hypothesis`' \
  '`disputed`' 'intent' 'ADR'; do
  grep -qF -- "$named" "$S/step5" || { echo "    step 5 of the skill does not name: $named"; cat "$S/step5"; exit 1; }
done
# the advisors are asked before the worker's position is shown, and ranking comes last
line() { grep -nF -- "$1" "$S/step5" | head -n 1 | cut -d: -f1; }
consult="$(line 'scripts/advisor-consult')"; own="$(line 'Only now state your own position')"
rank="$(line 'Rank the options')"
[ -n "$consult" ] && [ -n "$own" ] && [ -n "$rank" ] && [ "$consult" -lt "$own" ] && [ "$own" -lt "$rank" ] \
  || { echo "    step 5 does not gather the positions, then state the worker's, then rank"; cat "$S/step5"; exit 1; }

# the brainstorm's task, as step 1 of the skill opens it
"$MJ" start "how should the build cache be shared" --profile explore --scope .ai/repo/project \
  --exempt exploration --because "how should the build cache be shared" >/dev/null 2>&1 \
  || { echo "    the explore task did not start"; exit 1; }
task="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
[ -n "$task" ] || { echo "    no task id was recorded"; exit 1; }
STORE=".ai/local/state/reasoning/$task"

# Every reasoning call runs in an environment built from nothing: the advisors are the ones the
# share given declares, and an advisor installed on this machine is not on the PATH.
mkdir -p "$S/bin"
ln -sf "$(command -v git)" "$S/bin/git"; ln -sf "$node" "$S/bin/node"
for a in fake-alpha fake-beta; do printf '#!/bin/sh\nexit 0\n' > "$S/bin/$a"; chmod +x "$S/bin/$a"; done
ANSWERS=''
adv() { # adv <share> <command...>
  local share="$1"; shift
  env -i HOME="$S" TMPDIR="${TMPDIR:-/tmp}" PATH="$S/bin:/usr/bin:/bin" LANG=C.UTF-8 \
    MAJORDOMUS_SHARE="$share" MAJORDOMUS_CLI="$RB" MAJORDOMUS_FIXTURE_ANSWERS="$ANSWERS" "$@"
}
consult() { # the transport the skill names, with the fixture adapters
  adv "$1" node "$ROOT/scripts/advisor-consult" --adapters "$ROOT/test/fixtures/advisors" "${@:2}"
}
record() { # record one reasoning step; prints its id
  local out
  out="$(printf '%s' "$2" | adv "$1" "$RB" reasoning record --format json 2> "$S/record.err")" \
    || { printf '    the record was refused: %s\n    input: %s\n' "$(cat "$S/record.err")" "$2"; return 1; }
  printf '%s' "$out" | jq -r '.record.id'
}

# ---------------------------------------------------------------- 2. two advisors, their positions first
cp -R "$ROOT/share" "$S/two"
cat > "$S/two/advisors.yaml" <<'YAML'
version: 1
capabilities:
  - id: independent_reasoning
    description: A second, independent line of reasoning.
advisors:
  - id: alpha
    title: Alpha
    transport: cli
    adapter: fixture-scripted
    executable: fake-alpha
    capabilities: [independent_reasoning]
  - id: beta
    title: Beta
    transport: cli
    adapter: fixture-scripted
    executable: fake-beta
    capabilities: [independent_reasoning]
YAML
expect_exit 0 adv "$S/two" "$RB" reasoning advisors
expect_grep '2 available'
expect_grep '^  alpha +available '
expect_grep '^  beta +available '

Q='Should the build cache be one per worktree or shared?'
A="$(record "$S/two" "{\"kind\":\"assessment\",\"subject\":\"$Q\",\"materiality\":\"high\",\"facts\":[\"two worktrees rebuild the same objects\"],\"evidence\":[{\"kind\":\"file\",\"reference\":\".ai/repo/policy.yaml\"}]}")"
[ "$(jq -r '.body.hypothesis // "none"' "$STORE/$A.json")" = none ] \
  || { echo "    the framed question carries the worker's position"; exit 1; }

ANSWERS='{"alpha":{"answer":{"conclusion":"share_one_cache","stance":"supports","assumptions":["objects_are_reproducible_across_worktrees"]}},"beta":{"answer":{"conclusion":"one_cache_per_worktree","stance":"opposes","assumptions":["a_shared_cache_lets_one_branch_poison_another"]}}}'
expect_exit 0 consult "$S/two" --assessment "$A" --question "$Q"
expect_grep 'outcome    consult'
expect_grep 'advisor    alpha'
expect_grep 'advisor    beta'
ANSWERS=''
for a in alpha beta; do
  f="$(grep -l "\"advisor\": *\"$a\"" "$STORE"/consultation-*.json | head -n 1)"
  [ -n "$f" ] || { echo "    no position of $a was recorded"; ls "$STORE"; exit 1; }
  [ "$(jq -r '.body.status' "$f")" = completed ] || { echo "    the position of $a did not complete"; exit 1; }
  [ "$(jq -r '.body.question' "$f")" = "$Q" ] || { echo "    $a was not asked the framed question"; exit 1; }
done
c_alpha="$(basename "$(grep -l '"advisor": *"alpha"' "$STORE"/consultation-*.json)" .json)"
c_beta="$(basename "$(grep -l '"advisor": *"beta"' "$STORE"/consultation-*.json)" .json)"

# ---------------------------------------------------------------- 3. the disagreement, derived
# a disagreement needs two positions: the worker's alone is refused
expect_exit 1 record "$S/two" "{\"kind\":\"disagreement\",\"assessment\":\"$A\",\"positions\":[{\"source\":\"primary\",\"position\":\"share, keyed by commit\"}],\"discriminating_question\":\"q\"}"
expect_grep 'at least two positions'
# the divergent assumptions are the advisors' own, read back from their positions
divergent="$(jq -c -s '[.[].body.assumptions[]]' "$STORE/$c_alpha.json" "$STORE/$c_beta.json")"
[ "$(printf '%s' "$divergent" | jq length)" = 2 ] || { echo "    the positions carry no assumptions: $divergent"; exit 1; }
D="$(record "$S/two" "{\"kind\":\"disagreement\",\"assessment\":\"$A\",\"positions\":[{\"source\":\"$c_alpha\",\"position\":\"share one cache\"},{\"source\":\"$c_beta\",\"position\":\"one cache per worktree\"},{\"source\":\"primary\",\"position\":\"share, keyed by commit\"}],\"divergent_assumptions\":$divergent,\"discriminating_question\":\"does a rebuilt object differ between worktrees?\"}")"
J="$(adv "$S/two" "$RB" reasoning status --format json 2>/dev/null)"
[ "$(printf '%s' "$J" | jq -r --arg a "$A" '.state.assessments[] | select(.id == $a) | .standing')" = disputed ] \
  || { echo "    the assessment does not stand disputed"; printf '%s\n' "$J"; exit 1; }
[ "$(printf '%s' "$J" | jq -r --arg d "$D" '[.state.disagreements[] | select(.id == $d)] | length')" = 1 ] \
  || { echo "    the disagreement is not in the derived state"; exit 1; }
# every advisor answered before the worker's position appeared
printf '%s' "$J" | jq -e '[.state.timeline[].phase] | (index("disagreement")) > (rindex("advisor_response"))' >/dev/null \
  || { echo "    a position of the worker's came before an advisor's"; printf '%s' "$J" | jq '.state.timeline'; exit 1; }
E="$(adv "$S/two" "$RB" reasoning explain "$D" --format json 2>/dev/null)"
for want in objects_are_reproducible_across_worktrees a_shared_cache_lets_one_branch_poison_another; do
  printf '%s' "$E" | jq -e --arg w "$want" '.record.body.divergent_assumptions | index($w)' >/dev/null \
    || { echo "    the disagreement does not carry the divergent assumption $want"; exit 1; }
done
expect_exit 0 adv "$S/two" "$RB" reasoning status
expect_grep 'consultations 2 completed'
expect_grep 'disagreement +3 positions; decided by: does a rebuilt object differ between worktrees\?'
# the positions are checkout state: nothing of the layer's tracked records changed
[ -z "$(git status --porcelain -- .ai/repo)" ] || { echo "    a reasoning record left .ai/local"; git status --porcelain; exit 1; }
[ "$(find "$STORE" -name 'consultation-*.json' | wc -l | tr -d ' ')" = 2 ] \
  || { echo "    the positions are not under $STORE"; exit 1; }

# ---------------------------------------------------------------- 4. no advisor
cp -R "$ROOT/share" "$S/none"
printf 'version: 1\ncapabilities:\n  - id: independent_reasoning\n    description: x\nadvisors: []\n' \
  > "$S/none/advisors.yaml"
expect_exit 0 adv "$S/none" "$RB" reasoning advisors
expect_grep '0 available · 0 optional unavailable'
# the shipped catalogue on a machine with none of its advisors takes the same branch
expect_exit 0 adv "$ROOT/share" "$RB" reasoning advisors
expect_grep '0 available · [0-9]+ optional unavailable'
N="$(record "$S/none" '{"kind":"assessment","subject":"Is the cache key the commit?","materiality":"high","facts":["f"],"evidence":[{"kind":"file","reference":".ai/repo/policy.yaml"}]}')"
before="$(find "$STORE" -name 'consultation-*.json' | wc -l | tr -d ' ')"
expect_exit 0 consult "$S/none" --assessment "$N" --question 'Is the cache key the commit?'
expect_grep 'outcome    decide_locally'
expect_grep 'no available advisor offers independent_reasoning'
expect_no_grep '\[reasoning\] consultation'
[ "$(find "$STORE" -name 'consultation-*.json' | wc -l | tr -d ' ')" = "$before" ] \
  || { echo "    a position was recorded with no advisor declared"; exit 1; }
