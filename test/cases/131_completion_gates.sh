# majordomus-covers: evidence check finish
# majordomus-negative: evidence finish
# Completion is a state the repository decides. This case gives a disposable repository a
# CI model of its own, starts a task, and walks the states a gate can be in: never reported
# (queued, which is not pass), failing (refused), passing (accepted), and passing-then-stale
# once the code moves underneath it (refused again). It also proves the derived half — a
# source change implies tests, a document change implies docs, a deployment is owed only by
# a task that declares one — and that a reopened task inherits nothing from the task before.
# Finally it asserts that the executable's plan and scripts/ci-plan select the same gates
# over this repository's own model, since both are readers of one declaration.
. "$ROOT/test/lib.sh"
BIN="$(rust_bin)" || rust_bin_exit $?
S="$(mktemp -d "${TMPDIR:-/tmp}/mj131.XXXXXX")"; trap 'rm -rf "$S"' EXIT
"$MJ" init >/dev/null; "$MJ" update >/dev/null
printf '# Objective\n\nx\n\n# Current State\n\nx\n\n# Next Action\n\nx\n' > "$S/note.md"

# the fixture's own CI model: one gate every plan runs, one per path class, and one that
# cannot run without another, so `blocked` has something to be about
mkdir -p .ai/repo/ci lib docs test
cat > .ai/repo/ci/gates.yaml <<'YAML'
version: 1
gates:
  - id: lint
    job: structure
    always: true
    runs: "true"
    summary: every script parses
  - id: unit
    job: suite
    runs: sh test/unit.sh
    summary: the unit tests pass
  - id: docs-check
    job: structure
    runs: "true"
    summary: every reference in the documents resolves
  - id: generated
    job: structure
    runs: "true"
    summary: every projection is current
  - id: probe
    job: site
    requires: [generated]
    runs: "true"
    summary: every route answers
classes:
  - id: src
    paths: [lib/**, test/**]
    gates: [unit]
  - id: docs
    paths: [docs/**]
    gates: [docs-check]
  - id: layer
    paths: [.ai/repo/**, AGENTS.md, CLAUDE.md, .gitignore]
    gates: [generated, probe]
YAML
echo 'a() { :; }' > lib/a.sh; echo '# doc' > docs/guide.md; echo 'exit 0' > test/unit.sh
# Git quotes the accented name by default. The other name would be split into two words.
git config core.quotePath true
echo one > 'lib/mélissa.md'
echo two > 'lib/two words.md'
git add -A >/dev/null && git commit -qm base

# gates.completion, as this process sees it; every surface reads this same document
# A managed repository is not a distribution: it carries no share/ of its own, so the
# executable is told where the tool's is — the same directory `majordomus` itself reads the
# shipped vocabulary from, and the same fallback lib/gates.sh applies for the validator.
export MAJORDOMUS_SHARE="$ROOT/share"
# `.output` is the capability's own document; the envelope around it is the execution
completion() { "$BIN" run gates.completion --input '{}' --quiet --format json --repo . 2>/dev/null | jq -c '.output'; }
status_of() { completion | jq -r --arg g "$1" '.gates[] | select(.id == $g) | .status'; }

# ---------------------------------------------------------------- recording needs a gate
expect_exit 2 "$MJ" evidence --gate unit
expect_grep 'needs --exit'
expect_exit 12 "$MJ" evidence --gate unit --exit 0
expect_grep 'no active task'
expect_exit 0 "$MJ" start "gated work" --scope lib/ --scope test/
expect_exit 2 "$MJ" evidence --gate nonsense --exit 0
expect_grep "no gate 'nonsense'"
expect_exit 2 "$MJ" evidence --gate unit --exit maybe
expect_grep 'as a number'
expect_exit 2 "$MJ" evidence --gate unit --covers tests --exit 0
expect_grep 'a gate or an obligation, not both'

# ---------------------------------------------------------------- never reported is queued
echo 'b() { :; }' >> lib/a.sh
git add -A >/dev/null && git commit -qm change
[ "$(status_of unit)" = queued ] || { echo "    a planned gate nobody ran is $(status_of unit), not queued"; exit 1; }
[ "$(status_of docs-check)" = exempt ] || { echo "    docs-check should be exempt for a lib/ change, is $(status_of docs-check)"; exit 1; }
[ "$(completion | jq -r .finishable)" = true ] || { echo "    silence refused completion; it must be reported, not refused"; exit 1; }
expect_exit 0 "$MJ" check
expect_grep "required gate\(s\) have never reported: .*unit"
expect_grep 'never-reported is not green'

# ---------------------------------------------------------------- missing test: derived
# a source change implies `tests` from the token's own inputs; the task did not declare it
completion | jq -e '.obligations[] | select(.id == "tests") | .applicable and (.declared | not)' >/dev/null \
  || { echo "    a lib/ change did not imply the tests obligation"; exit 1; }
expect_grep "obligation:tests .*the change implies 'tests'"

# ---------------------------------------------------------------- failing test: refused
expect_exit 0 "$MJ" evidence --gate unit --exit 1 --command 'sh test/unit.sh'
expect_grep 'reported exit 1'
[ "$(status_of unit)" = fail ] || { echo "    a failing run reads $(status_of unit)"; exit 1; }
[ "$(completion | jq -r .finishable)" = false ] || { echo "    a known failure left the task finishable"; exit 1; }
expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai" --note "$S/note.md"
expect_grep 'FAIL gate +unit — fail: exit 1'
# an honest outcome is never refused over a gate
expect_exit 0 "$MJ" check
expect_grep 'gate +unit — fail: exit 1 .*\(not refused'

# ---------------------------------------------------------------- blocked by a prerequisite
echo 'x' > .ai/repo/marker
git add -A >/dev/null && git commit -qm layer
expect_exit 0 "$MJ" evidence --gate generated --exit 11 --command 'majordomus generate --check'
[ "$(status_of generated)" = fail ] || { echo "    dirty generated artifacts read $(status_of generated)"; exit 1; }
[ "$(status_of probe)" = blocked ] || { echo "    a gate whose prerequisite failed reads $(status_of probe), not blocked"; exit 1; }
completion | jq -e '.blocking | index("generated") and index("probe")' >/dev/null \
  || { echo "    blocking does not name both the failure and what it blocks"; exit 1; }
expect_exit 0 "$MJ" evidence --gate generated --exit 0 --command 'majordomus generate --check'
expect_exit 0 "$MJ" evidence --gate probe --exit 0 --command 'scripts/probe'

# ---------------------------------------------------------------- clean pass: accepted
expect_exit 0 "$MJ" evidence --gate unit --exit 0 --command 'sh test/unit.sh'
expect_exit 0 "$MJ" evidence --gate lint --exit 0 --command 'true'
[ "$(status_of unit)" = pass ] || { echo "    a passing run reads $(status_of unit); the shell and the executable disagree about the inputs hash"; exit 1; }
[ "$(completion | jq -r .finishable)" = true ] || { echo "    every gate passed and the task is not finishable"; exit 1; }
expect_exit 0 "$MJ" check
expect_grep 'OK   gate +.*every gate the change selects has reported over this tree'

# ---------------------------------------------------------------- the point: staleness
# the code moves underneath a passing run; the run proves nothing about the new tree
echo 'c() { :; }' >> lib/a.sh
git add -A >/dev/null && git commit -qm moved
[ "$(status_of unit)" = stale ] || { echo "    a passing run over an old tree reads $(status_of unit), not stale"; exit 1; }
[ "$(status_of docs-check)" = exempt ] || { echo "    a lib/ edit touched docs-check"; exit 1; }
expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai" --note "$S/note.md"
expect_grep 'FAIL gate +unit — stale: the run was taken over inputs'
# an uncommitted edit is part of the change set too: staleness does not wait for a commit
expect_exit 0 "$MJ" evidence --gate unit --exit 0 --command 'sh test/unit.sh'
expect_exit 0 "$MJ" evidence --gate lint --exit 0 --command 'true'
[ "$(status_of unit)" = pass ] || { echo "    re-recording over the new tree did not discharge it"; exit 1; }
for path in 'lib/mélissa.md' 'lib/two words.md'; do
  echo edited >> "$path"
  [ "$(status_of unit)" = stale ] || { echo "    editing $path left the run current"; exit 1; }
  git checkout -q -- "$path"
  [ "$(status_of unit)" = pass ] || { echo "    reverting $path did not restore the run"; exit 1; }
done
echo 'd() { :; }' >> lib/a.sh
[ "$(status_of unit)" = stale ] || { echo "    an uncommitted edit left the run $(status_of unit)"; exit 1; }
git checkout -q -- lib/a.sh
[ "$(status_of unit)" = pass ] || { echo "    reverting the edit did not restore the run"; exit 1; }

# ---------------------------------------------------------------- the done invariant
# The questions are share/completion.yaml's — its ids, in its order, each in the stage it
# names — and each carries the source that answered it and the evidence it read. The list
# is read from the file, never written here: the policy is the one definition of done.
awk '/^questions:/ { q = 1; next } /^[a-z]/ { q = 0 } q && /^  - id:/ { print $3 }' \
  "$ROOT/share/completion.yaml" > "$S/questions.want"
[ -s "$S/questions.want" ] || { echo "    no question was read from share/completion.yaml"; exit 1; }
completion | jq -r '.questions[].id' | cmp -s - "$S/questions.want" \
  || { echo "    the report does not ask share/completion.yaml's questions in its order"; exit 1; }
[ "$(completion | jq -r .policy)" = share/completion.yaml ] \
  || { echo "    the report does not name the policy it asked: $(completion | jq -r .policy)"; exit 1; }
awk '/^stages:/ { s = 1; next } /^questions:/ { s = 0 } s && /^  - id:/ { print $3 }' \
  "$ROOT/share/completion.yaml" > "$S/stages.want"
completion | jq -r '.stage.stages[].id' | cmp -s - "$S/stages.want" \
  || { echo "    the stage fold does not walk share/completion.yaml's stages in order"; exit 1; }
completion | jq -e --rawfile st "$S/stages.want" '[.questions[] | select(.stage as $s | ($st | split("\n") | index($s)) == null)] | length == 0' >/dev/null \
  || { echo "    a question names a stage the policy does not declare"; exit 1; }
# questions are still owed here, so the task is not complete, and the stage says what it owes
[ "$(completion | jq -r .complete)" = false ] || { echo "    a task with owed questions is complete"; exit 1; }
completion | jq -e '.stage.complete == false and (.stage.owing | length) >= 1 and (.stage.state == "pending" or .stage.state == "blocked")' >/dev/null \
  || { echo "    the stage does not hold the task where something is owed: $(completion | jq -c .stage)"; exit 1; }
completion | jq -e '[.questions[] | select((.source | length) == 0 or (.evidence | length) == 0)] | length == 0' >/dev/null \
  || { echo "    a question carries no source or no evidence"; exit 1; }
# every gate has reported and passed, so the CI question passes and says what it read
[ "$(completion | jq -r '.questions[] | select(.id == "ci") | .status')" = pass ] \
  || { echo "    every gate passed and the ci question does not"; exit 1; }
completion | jq -r '.questions[] | select(.id == "ci") | .evidence' | grep -q 'never reported' \
  || { echo "    the ci question does not state its denominator"; exit 1; }
# this task touched lib/ and test/ paths, so regression is answered from the change set
[ "$(completion | jq -r '.questions[] | select(.id == "regression-tested") | .status')" = queued ] \
  || { echo "    a change with no test path answered regression-tested with $(completion | jq -r '.questions[] | select(.id == "regression-tested") | .status')"; exit 1; }
# a question nothing here reaches is unknown and names the command that answers it
completion | jq -e '.questions[] | select(.id == "parity") | .status == "unknown"' >/dev/null \
  || { echo "    transport parity was answered by something that cannot answer it"; exit 1; }
completion | jq -r '.questions[] | select(.id == "issue") | .evidence' | grep -q 'majordomus plan status' \
  || { echo "    an unreachable question does not name what would answer it"; exit 1; }
# nothing is ever passed without something behind it
completion | jq -e '[.questions[] | select(.status == "pass")] | length >= 1' >/dev/null \
  || { echo "    no question passed at all on a tree where every gate passes"; exit 1; }
expect_exit 0 "$MJ" check
expect_grep 'done .*the done invariant is not yet answered'

# ---------------------------------------------------------------- deployment: derived
completion | jq -e '.obligations[] | select(.id == "deploy") | .applicable == false' >/dev/null \
  || { echo "    a task that deploys nothing was told it owes a deployment"; exit 1; }
completion | jq -r '.obligations[] | select(.id == "deploy") | .reason' | grep -q 'outside this tree' \
  || { echo "    not-applicable did not say why"; exit 1; }

# ---------------------------------------------------------------- finished, then reopened
expect_exit 0 "$MJ" finish --outcome completed --verify-command "test -d .ai" --note "$S/note.md"
expect_grep 'finish: .* completed'
# a new task on the same tree inherits no verdict: the runs belonged to the task before
expect_exit 0 "$MJ" start "reopened, and deploys" --scope docs/ --requires deploy
echo '# more' >> docs/guide.md
[ "$(status_of docs-check)" = queued ] || { echo "    a reopened task inherited a verdict: docs-check reads $(status_of docs-check)"; exit 1; }
[ "$(status_of unit)" = exempt ] || { echo "    a docs/ task planned unit: $(status_of unit)"; exit 1; }
completion | jq -e '.obligations[] | select(.id == "docs") | .applicable' >/dev/null \
  || { echo "    a document change did not imply the docs obligation"; exit 1; }
completion | jq -e '.obligations[] | select(.id == "deploy") | .applicable and .declared' >/dev/null \
  || { echo "    a task that declares a deployment was not told it owes one"; exit 1; }
# deployment required, and nothing here can establish it: finish refuses on the obligation
expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai" --note "$S/note.md"
expect_grep 'FAIL obligation +deploy'

# ---------------------------------------------------------------- no model, no verdict
git rm -q .ai/repo/ci/gates.yaml && git commit -qm 'no model'
expect_exit 0 "$MJ" check
expect_grep 'declares no CI model'

# ---------------------------------------------------------------- one declaration, two readers
# The executable's plan and scripts/ci-plan read the same file and must select the same set,
# and give each gate, and the plan, the same mode and reason in the same words: ci-plan's,
# which case 94 and the CI logs read, and which `gates done` and `finish` print.
# Over this repository's own model, for paths that fall in one class, several, and none.
tab="$(printf '\t')"
for paths in 'apps/majordomus-cli/src/lib.rs' 'docs/CLI.md' 'site/templates/index.html lib/check.sh' \
             'share/obligations.yaml' 'nowhere/declared.txt' '.ai/repo/ci/gates.yaml'; do
  sh_plan="$(printf '%s\n' $paths | (cd "$ROOT" && scripts/ci-plan --files - --format json))"
  sh_set="$(printf '%s' "$sh_plan" | jq -r '.gates[] | select(.selected) | .id' | LC_ALL=C sort | tr '\n' ' ')"
  input="$(printf '%s\n' $paths | jq -R . | jq -sc '{changed: .}')"
  rs_plan="$("$BIN" run gates.completion --input "$input" --quiet --format json --repo "$ROOT" 2>/dev/null \
    | jq -c '.output.plan')"
  rs_set="$(printf '%s' "$rs_plan" | jq -r '.selected | keys[]' | LC_ALL=C sort | tr '\n' ' ')"
  [ -n "$rs_set" ] && [ "$sh_set" = "$rs_set" ] || {
    echo "    the two readers of gates.yaml disagree for: $paths"
    echo "      ci-plan:    $sh_set"
    echo "      executable: $rs_set"
    exit 1
  }
  # The reasons. A plan ci-plan narrowed by a shape is set aside: the executable applies no
  # shape, by design (the model's header says so), so its plan of a shape-only change is the
  # union of the classes, and its reasons are the classes' rather than the shape's. That is a
  # declared difference, not a disagreement. A shape ci-plan only tried leaves a parenthesised
  # note on the plan's reason, the one part of a reason the executable cannot give; that note,
  # and nothing else, is taken off before the comparison.
  [ "$(printf '%s' "$sh_plan" | jq -r '.shape')" = null ] || continue
  printf '%s' "$sh_plan" | jq -r '
    "(plan)\t\(.mode)\t\(.reason | sub(" \\((not the shape |the head |git could not read the attributes ).*\\)$"; ""))",
    (.gates[] | "\(.id)\t\(if .selected then "run" else "skip" end)\t\(.reason)")' > "$S/sh.why"
  printf '%s' "$rs_plan" | jq -r '
    "(plan)\t\(.mode)\t\(.reason)",
    (.selected | to_entries[] | "\(.key)\trun\t\(.value)"),
    (.excluded | to_entries[] | "\(.key)\tskip\t\(.value)")' > "$S/rs.why"
  differ="$(awk -F"$tab" '
    NR == FNR { sh[$1] = $2 ": " $3; next }
    { rs[$1] = $2 ": " $3 }
    END {
      for (g in sh) if (!(g in rs) || sh[g] != rs[g]) print g "\t" sh[g] "\t" (g in rs ? rs[g] : "(absent)")
      for (g in rs) if (!(g in sh)) print g "\t(absent)\t" rs[g]
    }' "$S/sh.why" "$S/rs.why" | LC_ALL=C sort)"
  [ -z "$differ" ] || {
    echo "    the two readers of gates.yaml give different reasons for: $paths"
    printf '%s\n' "$differ" | while IFS="$tab" read -r g sh rs; do
      echo "      $g"
      echo "        ci-plan:    $sh"
      echo "        executable: $rs"
    done
    exit 1
  }
done
# ... and the same lane for every gate (ADR 0186, I3946): a field one reader ignores is the
# disagreement this section exists to catch, so the executable's gates.model and ci-plan's
# plan are compared gate by gate
(cd "$ROOT" && scripts/ci-plan --full --on-demand) | jq -r '.gates[] | "\(.id) \(.lane)"' | LC_ALL=C sort > "$S/sh.lanes"
"$BIN" run gates.model --input '{}' --quiet --format json --repo "$ROOT" 2>/dev/null \
  | jq -r '.output.gates[] | "\(.id) \(.lane)"' | LC_ALL=C sort > "$S/rs.lanes"
[ -s "$S/rs.lanes" ] && cmp -s "$S/sh.lanes" "$S/rs.lanes" || {
  echo "    the two readers of gates.yaml give different lanes:"
  diff "$S/sh.lanes" "$S/rs.lanes" | head -10
  exit 1
}
# ... and the same plan at every tier the model declares (ADR 0186, I3947): ci-plan --tier and
# gates.completion's tier select the same set and give every gate the same reason, over a
# change that plans everything and one of a single class
tiers="$(awk '/^tiers:$/ { t = 1; next } t && /^  [a-z-]+: \[/ { sub(/^  /, ""); sub(/:.*/, ""); print; next } { t = 0 }' "$ROOT/.ai/repo/ci/gates.yaml")"
[ -n "$tiers" ] || { echo "    the model declares no tiers to compare the readers at"; exit 1; }
for tier in $tiers; do
  for paths in '.ai/repo/ci/gates.yaml' 'apps/majordomus-cli/src/lib.rs'; do
    printf '%s\n' $paths | (cd "$ROOT" && scripts/ci-plan --files - --tier "$tier") \
      | jq -r '.gates[] | "\(.id)\t\(if .selected then "run" else "skip" end)\t\(.reason)"' | LC_ALL=C sort > "$S/sh.tier"
    input="$(printf '%s\n' $paths | jq -R . | jq -sc --arg t "$tier" '{changed: ., tier: $t}')"
    "$BIN" run gates.completion --input "$input" --quiet --format json --repo "$ROOT" 2>/dev/null \
      | jq -r '.output.plan | ((.selected | to_entries[] | "\(.key)\trun\t\(.value)"), (.excluded | to_entries[] | "\(.key)\tskip\t\(.value)"))' \
      | LC_ALL=C sort > "$S/rs.tier"
    [ -s "$S/rs.tier" ] && cmp -s "$S/sh.tier" "$S/rs.tier" || {
      echo "    the two readers of gates.yaml plan the $tier tier differently for: $paths"
      diff "$S/sh.tier" "$S/rs.tier" | head -10
      exit 1
    }
  done
done
exit 0
