# majordomus-covers: none
# claims: intent-links-resolve
# A criterion names what judges it, never its own intent's explain command (I4895).
#
# The intents were planned with `ref: "majordomus intent explain <own id>"` beside a planned
# proof in the criterion's text. The engine answers every `command` evidence as never met by
# itself, so such a criterion can never be met and its intent can never close, whatever is
# delivered. `intent validate` warns on that placeholder, by criterion, and stays valid; a
# command that judges something else, and a criterion that names a case, are not warned on.
#
# Then the repository itself: the two intents nearest closure carry no placeholder.
#
# It never skips: an executable is required.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || { echo "    jq is required"; exit 1; }
RB="$(rust_bin)" || { echo "    no executable: install cargo or set MAJORDOMUS_BIN"; exit 1; }
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE

"$MJ" init >/dev/null
mkdir -p .ai/repo/project/milestones .ai/repo/project/intents test/cases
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
evidence_required:
  - reached
YAML
printf '. "$ROOT/test/lib.sh"\ntrue\n' > test/cases/01_probe.sh
intent() { # <criteria>
  cat > .ai/repo/project/intents/probe.yaml <<YAML
id: probe
title: The probe's outcome is true
statement: "The outcome is true for the people it is for."
invariants:
  - The outcome is judged by its evidence, never by its own explain command
milestones:
  - probe
satisfaction:
$1
YAML
}

# --- the placeholder, spelt as the intents spell it and by a path to the launcher: a warning
#     per criterion, naming it, and the model stays valid
intent '  - id: by-name
    criterion: "It holds (planned proof: case 01)"
    evidence: command
    ref: "majordomus intent explain probe"
  - id: by-path
    criterion: "It holds again"
    evidence: command
    ref: "bin/majordomus intent explain probe"'
git add -A >/dev/null && git commit -qm placeholder
expect_exit 0 "$RB" intent validate
expect_grep '1 intent\(s\), 0 failure'
expect_grep 'WARN placeholder_evidence_ref +probe: criterion `by-name`: its ref `majordomus intent explain probe` is its own intent'
expect_grep 'WARN placeholder_evidence_ref +probe: criterion `by-path`'
n="$("$RB" intent validate --format json | jq '[.findings[] | select(.code == "placeholder_evidence_ref")] | length')"
[ "$n" = 2 ] || { echo "    expected two placeholder warnings, got $n"; exit 1; }

# --- its absence: the criterion names the case that judges it, or a command that judges
#     something other than the intent itself
intent '  - id: by-name
    criterion: "It holds (planned proof: case 01)"
    evidence: test
    ref: test/cases/01_probe.sh
  - id: by-path
    criterion: "It holds again"
    evidence: command
    ref: "majordomus intent explain another"'
git add -A >/dev/null && git commit -qm judged
expect_exit 0 "$RB" intent validate
expect_no_grep 'placeholder_evidence_ref'

# --- this repository: the intents nearest closure name what judges each criterion
for id in a-visitor-understands-and-checks-majordomus; do
  f="$ROOT/.ai/repo/project/intents/$id.yaml"
  grep -q "intent explain $id" "$f" && { echo "    $id still carries its own explain command as a proof"; exit 1; }
done
for ref in test/cases/333_homepage_narrative.sh \
  test/cases/4563_the_live_site_is_probed_in_a_real_browser.sh \
  test/cases/4864_every_page_carries_its_share_contract.sh; do
  [ -f "$ROOT/$ref" ] || { echo "    the visitor intent names $ref, which is not in the tree"; exit 1; }
done
# operation-convergence's one criterion is proved by nothing yet: it keeps its placeholder and
# is listed unproven, with its planned proof, in the issue record
grep -q 'the-method-is-measured-after-the-alpha' "$ROOT/.ai/repo/project/issues/I4895.yaml" \
  || { echo "    the unproven criterion of operation-convergence is not listed in I4895"; exit 1; }
