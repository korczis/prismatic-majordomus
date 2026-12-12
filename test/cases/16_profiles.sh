# majordomus-covers: start finish
# majordomus-negative: start finish
. "$ROOT/test/lib.sh"
# Every profile a fresh install ships is runnable, its axes reach the worker's view of
# the task, and the verification it declares is actually enforced by finish. A loop
# rather than a case per profile, so adding a profile keeps it covered.
# covers-all: profiles
"$MJ" init >/dev/null
# init adds the local-state ignore line; commit it so the task that follows starts from a clean tree
git add .gitignore >/dev/null 2>&1; git commit -qm "ignore local ai state" >/dev/null 2>&1 || true
"$MJ" update >/dev/null
mkdir -p lib test
# the value a fix changes: committed, so every task below starts at a commit where it is old
printf 'old\n' > lib/value.txt
git add lib/value.txt >/dev/null 2>&1; git commit -qm "the value before the fix" >/dev/null 2>&1

PROFILES="$(for f in .ai/repo/profiles/*.yaml; do basename "$f" .yaml; done)"
[ -n "$PROFILES" ] || { echo "    a fresh install shipped no profiles"; exit 1; }

field() { sed -n "s/^  *$2: //p" ".ai/repo/profiles/$1.yaml" | head -n1; }
NOTE='# Objective\no\n\n# Current State\ns\n\n# Next Action\nn\n'
ROOT_CAUSE='\n# Root Cause\nobserved: value.txt read old; mechanism: never rewritten; invariant: it is new\n'
LEDGER=.ai/local/state/ledger.jsonl

# A regression proof (I3309): the case the task names must fail at the commit the task started
# at and pass at the head, and the completed note says the root cause. Refused: no case named
# while an unrelated test file is touched (a touched test path was enough until this), a case
# that passes on the base as well, a note without a Root Cause. Accepted: a case that fails
# without the fix and passes with it, recorded with both revisions. partial and blocked are
# untouched by any of it.
regression_proof() {
  local p="$1" id="$2" base base12 line plain caused
  rust_bin >/dev/null || rust_bin_exit $?
  base="$(sed -n 's/^head: //p' .ai/local/state/current.yaml)"; base12="$(printf '%s' "$base" | cut -c1-12)"
  # the notes live outside the repository: a file in it would be outside the task's scope
  plain="$(mktemp "${TMPDIR:-/tmp}/mj.note.XXXXXX")"; printf '%b' "$NOTE" > "$plain"
  caused="$(mktemp "${TMPDIR:-/tmp}/mj.note.XXXXXX")"; printf '%b' "$NOTE$ROOT_CAUSE" > "$caused"
  printf 'new\n' > lib/value.txt
  printf 'echo unrelated\n' > test/unrelated_test.sh

  # a touched test file is not a regression proof
  expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai" --note "$caused"
  expect_grep "profile $p requires a regression proof"
  expect_no_grep "a test path was touched"

  # a case that passes without the fix detects nothing, and the refusal names it and the base
  expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai" --note "$caused" \
    --regression-case test/unrelated_test.sh
  expect_grep "test/unrelated_test.sh also passes on the base $base12"
  line="$(grep -F '"event":"task.refused"' "$LEDGER" | tail -n 1)"
  printf '%s' "$line" | grep -qF '"verdict":"passes_on_base"' \
    || { echo "    the refusal does not record the proof: $line"; exit 1; }

  # a case that fails without the fix and passes with it, but a note without a Root Cause
  printf 'grep -qx new lib/value.txt\n' > test/value_is_new.sh
  expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai" --note "$plain" \
    --regression-case test/value_is_new.sh
  expect_grep "lacks section\(s\): Root Cause"
  expect_grep "test/value_is_new.sh fails on the base $base12"

  # with the root cause said, it finishes, and the record names the case and both revisions
  expect_exit 0 "$MJ" finish --outcome completed --verify-command "test -d .ai" --note "$caused" \
    --regression-case test/value_is_new.sh
  expect_grep "finish: $id completed"
  line="$(grep -F '"event":"task.finished"' "$LEDGER" | tail -n 1)"
  for want in '"regression":{"case":"test/value_is_new.sh"' "\"base_commit\":\"$base\"" \
      "\"head_commit\":\"$(git rev-parse HEAD)\"" '"base_exit":1' '"head_exit":0' \
      '"verdict":"proved"'; do
    printf '%s' "$line" | grep -qF "$want" \
      || { echo "    task.finished lacks $want: $line"; exit 1; }
  done

  # partial and blocked of the same fixture finish as before: no case, no root cause
  for outcome in partial blocked; do
    expect_exit 0 "$MJ" start "fix under $p, $outcome" --scope lib,test --profile "$p"
    id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
    printf '%b' "$NOTE" | "$MJ" handover >/dev/null
    expect_exit 0 "$MJ" finish --outcome "$outcome"
    expect_grep "finish: $id $outcome"
  done
  printf 'old\n' > lib/value.txt
  rm -f test/unrelated_test.sh test/value_is_new.sh "$plain" "$caused"
}

for p in $PROFILES; do
  expect_exit 0 "$MJ" start "work under $p" --scope lib,test --profile "$p"
  expect_grep "profile=$p"
  id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"

  # the axes come back out of the task record, not out of a template
  expect_exit 0 "$MJ" check --explain
  expect_grep "^# profile $p$"
  for axis in capability effort verbosity checkpoint_interval; do
    expect_grep "^  $axis=" || { echo "    profile $p exposes no $axis"; exit 1; }
  done

  if [ "$(field "$p" regression_proof)" = true ]; then
    regression_proof "$p" "$id"
    continue
  fi

  # a profile that requires a regression test refuses an outcome without one
  if [ "$(field "$p" regression_test_required)" = true ]; then
    printf 'x\n' > lib/touched.txt
    printf '%b' "$NOTE" | "$MJ" handover >/dev/null
    expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai"
    expect_grep "profile $p requires a regression test"
    printf 'x\n' > test/regression.txt
  fi

  # a profile that requires a decision record refuses an outcome without one
  if [ "$(field "$p" decision_record_required)" = true ]; then
    printf 'x\n' > lib/touched.txt
    printf '%b' "$NOTE" | "$MJ" handover >/dev/null
    expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai"
    expect_grep "profile $p requires an entry 'Task: $id'"
    printf '\n## a decision\nTask: %s\n' "$id" >> .ai/local/state/decisions.md
  fi

  printf '%b' "$NOTE" | "$MJ" handover >/dev/null
  expect_exit 0 "$MJ" finish --outcome completed --verify-command "test -d .ai"
  expect_grep "finish: $id completed"
  rm -f lib/touched.txt test/regression.txt
done

# the shipped debugging profile is the one that asks for the proof
[ "$(field debugging regression_proof)" = true ] \
  || { echo "    the debugging profile declares no regression proof"; exit 1; }

# an unknown profile is refused rather than silently defaulted
expect_exit 12 "$MJ" start "work" --scope lib --profile no-such-profile
expect_grep "no profile 'no-such-profile'"

# the default named by the policy is one of the shipped profiles
def="$(sed -n 's/^  default: //p' .ai/repo/policy.yaml)"
[ -f ".ai/repo/profiles/$def.yaml" ] || { echo "    policy default '$def' has no profile file"; exit 1; }
