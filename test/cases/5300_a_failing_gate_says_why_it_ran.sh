# majordomus-covers: none
# A failing gate's output names why the plan selected it, the command that reproduces it and
# what it answers to (I2350, acceptance criterion 4). scripts/ci/run-plan runs a written plan
# of three gates in one job:
#   G1  a gate a rule names (shell-lint, which project.portable-shell names) fails: under its
#       FAILED line stand its selection reason, its command, and the rule it answers to
#   G2  a gate no rule names fails: it answers to the model, with its job and lane
#   G3  a gate that passes prints none of the three, and the run exits 1 naming both failures
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "no jq"

S="$(mktemp -d "${TMPDIR:-/tmp}/mj-gate-why.XXXXXX")"; trap 'rm -rf "$S"' EXIT
cat > "$S/plan.json" <<'JSON'
{
  "mode": "affected",
  "reason": "a fixture plan",
  "selected": ["shell-lint", "fixture-orphan-gate", "fixture-passing-gate"],
  "gates": [
    { "id": "shell-lint", "job": "fixture", "lane": "proof", "runs": "exit 3",
      "selected": true, "network": false, "reason": "always" },
    { "id": "fixture-orphan-gate", "job": "fixture", "lane": "feedback", "runs": "exit 4",
      "selected": true, "network": false,
      "reason": "apps/majordomus-cli/src/fixture.rs (class rust)" },
    { "id": "fixture-passing-gate", "job": "fixture", "lane": "feedback", "runs": "true",
      "selected": true, "network": false, "reason": "always" }
  ]
}
JSON

rc=0
"$ROOT/scripts/ci/run-plan" --plan "$S/plan.json" --job fixture > "$S/out" 2>&1 || rc=$?
[ "$rc" = 1 ] || { echo "    run-plan exited $rc over two failing gates, not 1"; cat "$S/out"; exit 1; }
grep -q 'failed: shell-lint fixture-orphan-gate$' "$S/out" \
  || { echo "    the summary does not name both failures"; cat "$S/out"; exit 1; }

# the three lines that follow one gate's FAILED line, and nothing past the next gate
under() { awk -v g="$1" '$0 ~ "^==> " g ": FAILED" { on = 1; next } on && /^==> / { exit } on' "$S/out"; }

# ---------------------------------------------------------------- G1
under shell-lint > "$S/g1"
grep -qxF '    selected because: always' "$S/g1" \
  || { echo "    the failed gate does not say why it was selected"; cat "$S/out"; exit 1; }
grep -qF '    reproduce:        exit 3   (from the repository root)' "$S/g1" \
  || { echo "    the failed gate does not name the command that reproduces it"; cat "$S/out"; exit 1; }
grep -E '^    answers to: ' "$S/g1" | grep -qw 'project.portable-shell' \
  || { echo "    the failed gate does not name the rule it answers to"; cat "$S/out"; exit 1; }

# ---------------------------------------------------------------- G2
under fixture-orphan-gate > "$S/g2"
grep -qxF '    selected because: apps/majordomus-cli/src/fixture.rs (class rust)' "$S/g2" \
  || { echo "    the failed gate does not name the path that selected it"; cat "$S/out"; exit 1; }
grep -qF '    answers to:       no rule names it; the model owns it (.ai/repo/ci/gates.yaml, job fixture, lane feedback)' "$S/g2" \
  || { echo "    a gate no rule names does not say the model owns it"; cat "$S/out"; exit 1; }

# ---------------------------------------------------------------- G3
grep -q '^==> fixture-passing-gate: ok' "$S/out" || { echo "    the passing gate did not pass"; cat "$S/out"; exit 1; }
[ "$(grep -c '^    selected because: ' "$S/out")" = 2 ] \
  || { echo "    a passing gate printed a failure's diagnosis"; cat "$S/out"; exit 1; }
