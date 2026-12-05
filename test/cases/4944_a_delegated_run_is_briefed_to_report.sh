# majordomus-covers: prompt
# A delegated run is briefed to report, and the brief is the one prompt the rule names.
#
# Rule project.a-delegated-run-is-watched-and-restarted (v1) came from a cloud worker briefed
# on 2026-12-03 for pull request 3427 that left no commit, no comment and no run for 13 hours
# while nobody noticed. Its contract lives in one place, the `delegate` prompt asset, so that
# every delegation is briefed with the same clauses and a clause cannot be lost from one brief
# by hand. This case holds the contract there:
#
#   - the repository's .ai/repo/prompts/delegate.md renders through `majordomus prompt render`
#     with no unknown token, in a fixture where no task is active (a delegator has none);
#   - the rendered brief carries the start, progress, push, stop and restart clauses with
#     their bounds: 10 minutes to the start comment, 30 minutes between progress comments,
#     40 minutes of silence before a restart;
#   - the rule and the prompt name each other, and the rule names this case, so renaming
#     either breaks this case rather than leaving a one-way reference.
#
# Each bound is changed in a copy of the brief and the case's own predicate must refuse the
# copy, so the assertions are shown to fail when the contract is wrong.
. "$ROOT/test/lib.sh"
"$MJ" init >/dev/null; "$MJ" update >/dev/null
echo a > a && git add -A && git commit -qm base

SRC="$ROOT/.ai/repo/prompts/delegate.md"
RULE="$ROOT/.ai/repo/rules/project/a-delegated-run-is-watched-and-restarted.v1.md"
[ -f "$SRC" ] || { echo "    $SRC is missing"; exit 1; }
[ -f "$RULE" ] || { echo "    $RULE is missing"; exit 1; }

# The contract, one clause per line: a name and the pattern the rendered brief must hold.
clauses='start|Within 10 minutes of starting, post a comment
progress|at least every 30 minutes
push|Push work in progress
stop|last act is
reason|exact reason and the exact next step
restart|Silence past 40 minutes
rule|project\.a-delegated-run-is-watched-and-restarted'

holds_contract() {
  local file="$1" name pat
  while IFS='|' read -r name pat; do
    grep -qE -- "$pat" "$file" || { printf '    the brief lost its %s clause (/%s/)\n' "$name" "$pat"; return 1; }
  done <<<"$clauses"
}

# ---------------------------------------------------------------- the brief renders
cp "$SRC" .ai/repo/prompts/delegate.md
expect_exit 0 "$MJ" prompt render delegate || exit 1
printf '%s\n' "$LAST_OUT" > rendered.md
expect_no_grep '\{\{' rendered.md || exit 1
holds_contract rendered.md || exit 1

# ---------------------------------------------------------------- the bounds agree
# The rule and the brief state the same three bounds; a bound changed in one and not the
# other is refused, and the contract check refuses a brief whose bound was changed.
for bound in "10 minutes" "30 minutes" "40 minutes"; do
  grep -q "$bound" "$RULE" || { echo "    the rule does not state the bound '$bound'"; exit 1; }
  grep -q "$bound" "$SRC" || { echo "    the brief does not state the bound '$bound'"; exit 1; }
done
for pair in "10 minutes|20 minutes" "30 minutes|60 minutes" "40 minutes|4 hours"; do
  sed "s/${pair%%|*}/${pair##*|}/g" "$SRC" > mutated.md
  if holds_contract mutated.md >/dev/null; then
    echo "    a brief whose ${pair%%|*} became ${pair##*|} still passed the contract check"; exit 1
  fi
done

# ---------------------------------------------------------------- an unknown token is refused
{ cat "$SRC"; printf 'Report to {{DELEGATOR}}.\n'; } > .ai/repo/prompts/delegate.md
expect_exit 10 "$MJ" prompt render delegate || { echo "    a brief with an unknown token rendered"; exit 1; }
cp "$SRC" .ai/repo/prompts/delegate.md

# ---------------------------------------------------------------- the references hold both ways
grep -q 'majordomus prompt render delegate' "$RULE" || { echo "    the rule no longer names the prompt"; exit 1; }
grep -q 'test/cases/4944_a_delegated_run_is_briefed_to_report.sh' "$RULE" \
  || { echo "    the rule no longer names this case"; exit 1; }
grep -q 'project.a-delegated-run-is-watched-and-restarted' "$SRC" \
  || { echo "    the prompt no longer names the rule"; exit 1; }
grep -q '^class: blocking$' "$RULE" || { echo "    the rule is not blocking"; exit 1; }
exit 0
