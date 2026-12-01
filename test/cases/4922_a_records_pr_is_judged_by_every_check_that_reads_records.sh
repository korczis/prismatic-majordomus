# majordomus-covers: none
# A records pull request is judged by every check that reads records (I4922).
#
# On 2026-12-01 three records-only members passed their own runs and broke combined tops:
# #2962 and #3261 each added a milestone no lane of share/board.yaml held, and the crate's
# board tests, which only rust-check runs, failed on the tops; #2962 also carried a commit
# naming an issue id a later commit of the branch renumbered, and commit-policy, which no
# records plan selected, refused it on the top. What is proved here:
#   1  the plan: a milestone record with its projections (the plan-record shape), an intent
#      (the union) and share/board.yaml alone each select board-lanes; every plan, a records
#      plan among them, selects commit-policy; a template change does not select board-lanes
#      (the negative control), and the model without the two changes plans neither for the
#      milestone record (the mutation is not vacuous);
#   2  board-lanes, run with the command .ai/repo/ci/gates.yaml declares, refuses a fixture
#      whose open milestone is in no lane, naming it, and passes once a lane holds it;
#   3  commit-policy refuses a branch whose earlier commit names an issue a later commit
#      renumbered, naming the id, and passes a branch that names the id the tree holds.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq absent"
PLAN="$ROOT/scripts/ci-plan"; MODEL="$ROOT/.ai/repo/ci/gates.yaml"
has() { case " $1 " in *" $2 "*) return 0 ;; *) return 1 ;; esac; }
selected() { "$PLAN" --model "$1" --files - | jq -r '.selected | join(" ")'; }
BASE_DIR="$PWD"

echo "  1. a records change plans the checks that read records"
MS="$(ls "$ROOT"/.ai/repo/project/milestones/*.yaml 2>/dev/null | head -1)"
[ -n "$MS" ] || { echo "    this repository holds no milestone record"; exit 1; }
MS_PATH=".ai/repo/project/milestones/$(basename "$MS")"
cat > milestone.txt <<L
$MS_PATH
docs/PLAN_STATUS.md
docs/generated/graph.json
site/data/generated/plan.json
site/data/generated/roadmap.json
L
p="$("$PLAN" --files - < milestone.txt)"
[ "$(printf '%s' "$p" | jq -r '.shape.id // ""')" = plan-record ] \
  || { printf '%s' "$p" | jq -r .reason; echo "    a milestone and its projections are not of the plan-record shape"; exit 1; }
s="$(printf '%s' "$p" | jq -r '.selected | join(" ")')"
for g in board-lanes commit-policy; do has "$s" "$g" || { echo "    the milestone record did not plan $g: $s"; exit 1; }; done
s="$(echo .ai/repo/project/intents/one-kit-on-every-surface.yaml | selected "$MODEL")"
for g in board-lanes commit-policy intent-check; do has "$s" "$g" || { echo "    an intent change did not plan $g: $s"; exit 1; }; done
s="$(echo share/board.yaml | selected "$MODEL")"
has "$s" board-lanes || { echo "    a change to the lanes did not plan board-lanes: $s"; exit 1; }
s="$(echo site/templates/base.html | selected "$MODEL")"
has "$s" board-lanes && { echo "    a template change planned board-lanes, which reads no template: $s"; exit 1; }
has "$s" commit-policy || { echo "    a template change did not plan commit-policy, which judges every branch: $s"; exit 1; }
# the mutation: the model as it stood before I4922, the gate gone, commit-policy classed again
awk '
  /^  - id: board-lanes$/ { skip = 1; next }
  skip && /^  - id: / { skip = 0 }
  skip { next }
  /^  - id: board$/ { cls = 1; next }
  cls && /^  - id: / { cls = 0 }
  cls { next }
  /^  - id: commit-policy$/ { cp = 1 }
  cp && /^    always: true$/ { cp = 0; next }
  { gsub(/, board-lanes\]/, "]"); print }
' "$MODEL" > before.yaml
grep -v '^ *#' before.yaml | grep -q 'board-lanes' && { echo "    the mutation left board-lanes in the model"; exit 1; }
expect_exit 0 "$PLAN" --model before.yaml --check
s="$(sed 1q milestone.txt | selected before.yaml)"
has "$s" commit-policy && { echo "    the mutation is vacuous: the model before I4922 plans commit-policy for a record: $s"; exit 1; }
has "$s" rust-check && { echo "    a records change planned rust-check before I4922, so the board tests ran: $s"; exit 1; }

echo "  2. board-lanes refuses an open milestone no lane holds, and passes once one does"
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    no executable at $RB"; exit 1; }
runs="$(awk '/^  - id: board-lanes$/{f=1} f && /^    runs: /{sub(/^    runs: /, ""); print; exit}' "$MODEL")"
case "$runs" in "bin/majordomus-cli board snapshot"*) ;; *) echo "    board-lanes does not ask board snapshot: $runs"; exit 1 ;; esac
# The model's own command, with the launcher this tree ships: it reads the lanes from
# MAJORDOMUS_SHARE, which here is this tree's share with a board.yaml of the fixture's own.
gate="$ROOT/$runs"
# The fixture is the repository the harness made here; the share sits beside the layer,
# untracked and excluded, so that nothing of it is a record.
R="$BASE_DIR"
SHARE="$R/share-4922"; mkdir -p "$SHARE"; echo /share-4922/ >> .git/info/exclude
for e in "$ROOT"/share/*; do [ "$(basename "$e")" = board.yaml ] || ln -s "$e" "$SHARE/"; done
lanes() { printf 'version: 1\nlanes:\n  - key: land\n    title: "Landing"\n    milestones: [%s]\n' "$1" > "$SHARE/board.yaml"; }
MAJORDOMUS_SHARE="$ROOT/share" "$MJ" init >/dev/null
git config user.email t@example.org; git config user.name Tester; git config commit.gpgsign false
mkdir -p .ai/repo/project/milestones .ai/repo/project/issues
# A real milestone of this repository under a name of its own: the schema is strict, and a
# fixture that wrote its own record would be testing the fixture's idea of a milestone.
sed -e 's/^id: .*/id: a-milestone-in-no-lane/' -e 's/^slug: .*/slug: a-milestone-in-no-lane/' "$MS" \
  > .ai/repo/project/milestones/a-milestone-in-no-lane.yaml
git add -A
git ls-files --error-unmatch .ai/repo/project/milestones/a-milestone-in-no-lane.yaml >/dev/null
lanes ""
board() { MAJORDOMUS_SHARE="$SHARE" MAJORDOMUS_BIN="$RB" bash -c "$gate"; }
expect_exit 10 board
expect_grep 'a-milestone-in-no-lane'
expect_grep 'is in no lane'
lanes "a-milestone-in-no-lane"
expect_exit 0 board

echo "  3. commit-policy refuses an id a later commit renumbered, and passes the id the tree holds"
commit() { git -c core.hooksPath=/dev/null commit -q -m "$1"; }
commit "chore(plan): the fixture's layer and its milestone"
git checkout -q -B master
export MJ_ROOT="$R" MAJORDOMUS_BIN="$RB" MAJORDOMUS_SHARE="$ROOT/share"
expect_exit 0 "$ROOT/scripts/ci/commit-policy" --write-baseline
ISSUE="$(ls "$ROOT"/.ai/repo/project/issues/I*.yaml | head -1)"
# a real issue under an id of the branch's own; git removes the directory with its last file
issue() { mkdir -p .ai/repo/project/issues; sed -e "s/^id: .*/id: $1/" "$ISSUE" > ".ai/repo/project/issues/$1.yaml"; }
git checkout -q -b renumbered
issue I7001; git add .ai/repo/project/issues; commit "docs(plan): record I7001, the slice this branch opens"
git mv .ai/repo/project/issues/I7001.yaml .ai/repo/project/issues/I7002.yaml
issue I7002; git add .ai/repo/project/issues; commit "chore(plan): renumber the slice to I7002"
expect_exit 10 "$ROOT/scripts/ci/commit-policy"
expect_grep 'unresolved_reference'
expect_grep 'I7001'
git checkout -q master
git checkout -q -b named
issue I7002; git add .ai/repo/project/issues; commit "docs(plan): record I7002, the slice this branch opens"
expect_exit 0 "$ROOT/scripts/ci/commit-policy"
expect_grep 'branch .*\.\.HEAD, 0 failing'
