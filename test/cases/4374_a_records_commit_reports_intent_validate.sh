# majordomus-covers: none
# A records commit reports intent validate before it leaves the machine (I4374). On 2026-10-29
# #2653 landed five issues with `serves: []` under milestones an intent realises; the commit
# hook ran doctor and plan validate, which only warn, never `intent validate`, and master's
# intent-check went red. The hook now runs CI's intent-check command when the staged change
# touches .ai/repo/project/, and reports its failure (a local gate reports, CI decides: I3830).
#
# This case runs the repository's real .githooks/pre-commit in a fixture whose records are
# real and whose launcher runs the real executable for `intent`; the hook's other checks are
# stubs that pass. It proves:
#   1  a staged issue with `serves: []` under a milestone an intent realises: the hook exits 0,
#      prints issue_without_purpose naming the issue, and names the gate and the reproduce line
#   2  a staged records change that keeps every criterion served: intent validate runs, and
#      nothing is reported
#   3  a commit that stages nothing under .ai/repo/project/: intent validate does not run
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
fail() { printf '    %s\n' "$*"; exit 1; }

"$MJ" init >/dev/null
pj_init
mkdir -p .ai/repo/project/intents .githooks bin scripts/ci test/cases lib
# the hook's first check, the foreign share (I4965), reads lib/common.sh: stubbed to pass, as in case 3948
printf 'mj_require_share_is_ours() { return 0; }\n' > lib/common.sh
printf '. "$ROOT/test/lib.sh"\ntrue\n' > test/cases/01_probe.sh
cp "$ROOT/.githooks/pre-commit" .githooks/pre-commit
stub() { printf '#!/bin/sh\n%s\n' "$2" > "$1"; chmod +x "$1"; }
stub bin/majordomus 'exit 0'
stub scripts/pages 'exit 0'
stub scripts/ci/providers-check 'exit 0'
# the launcher: the real executable for `intent`, and a record that it ran; the guard passes
stub bin/majordomus-cli 'case "$1" in
  intent) echo "$*" >> "$RAN"; exec "$RB" "$@" ;;
esac
exit 0'
export RB RAN="$T/ran"

cat > .ai/repo/project/milestones/probe.yaml <<'YAML'
id: probe
title: The probe reaches its outcome
slug: probe
order: 0
priority: p1
problem: "A problem."
outcome: "An outcome."
acceptance_criteria:
  - It is reached
validation:
  - "true"
evidence_required: []
YAML
cat > .ai/repo/project/intents/probe.yaml <<'YAML'
id: probe
title: The probe's outcome is true
statement: "The outcome is true for the people it is for."
invariants:
  - The probe stays a valid repository
milestones:
  - probe
satisfaction:
  - id: works
    criterion: The probe works
    evidence: test
    ref: test/cases/01_probe.sh
YAML
issue() { # <id> <serves-block>
  cat > ".ai/repo/project/issues/$1.yaml" <<YAML
id: $1
milestone: probe
title: Issue $1
slug: issue-$1
priority: p1
profile: implementation
objective: "Do the work of $1."
scope:
  - src/$1
$2
acceptance_criteria:
  - It is done
validation:
  - "true"
evidence_required:
  - done
YAML
}
issue I0001 'serves:
  - probe#works'
git add -A >/dev/null
git -c core.hooksPath=/dev/null commit -qm "a plan that carries its intent"
"$RB" intent validate >"$T/v.out" 2>&1 || { sed 's/^/    | /' "$T/v.out"; fail "the base plan should validate"; }
precommit() { sh .githooks/pre-commit; }

echo "  1  an issue with no purpose, staged: reported by the hook, the commit goes on"
issue I0002 'serves: []'
git add .ai/repo/project/issues/I0002.yaml
: > "$RAN"
expect_exit 0 precommit
expect_grep 'FAIL issue_without_purpose '
expect_grep 'I0002'
expect_grep '^pre-commit: intent-check \(reproduce: bin/majordomus-cli intent validate\) failed \(exit 10\); reported, not refused: CI holds the verdict$'
grep -qx 'intent validate' "$RAN" || fail "the hook did not run intent validate: $(cat "$RAN")"

echo "  2  a records change that keeps every criterion served: run, nothing reported"
issue I0002 'serves:
  - probe#works'
git add .ai/repo/project/issues/I0002.yaml
: > "$RAN"
expect_exit 0 precommit
expect_no_grep 'reported, not refused'
expect_no_grep 'issue_without_purpose'
grep -qx 'intent validate' "$RAN" || fail "the hook did not run intent validate: $(cat "$RAN")"
git -c core.hooksPath=/dev/null commit -qm "a second issue that serves the intent"

echo "  3  a commit that touches nothing under .ai/repo/project/ does not run intent validate"
issue I0003 'serves: []'
echo change > README.probe
git add README.probe
: > "$RAN"
expect_exit 0 precommit
expect_no_grep 'intent-check'
[ ! -s "$RAN" ] || fail "intent validate ran for a commit with no records: $(cat "$RAN")"
