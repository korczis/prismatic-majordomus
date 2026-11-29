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
# the installed layer is committed too: a records-only profile counts an untracked .ai/,
# which git reports whole, as a path outside the record sections
git add -A >/dev/null 2>&1; git commit -qm "the installed layer" >/dev/null 2>&1 || true
mkdir -p lib test

PROFILES="$(for f in .ai/repo/profiles/*.yaml; do basename "$f" .yaml; done)"
[ -n "$PROFILES" ] || { echo "    a fresh install shipped no profiles"; exit 1; }

field() { sed -n "s/^  *$2: //p" ".ai/repo/profiles/$1.yaml" | head -n1; }

for p in $PROFILES; do
  # a profile that writes records only (verification.writes) refuses a scope that names
  # source, and runs its lifecycle under a record section instead (I4821)
  scope=lib,test; dir=lib
  if [ -n "$(field "$p" writes)" ] && [ "$(field "$p" writes)" != any ]; then
    expect_exit 15 "$MJ" start "work under $p" --scope lib,test --profile "$p"
    expect_grep "scope entry 'lib' is outside the record sections"
    scope=.ai/repo/project; dir=.ai/repo/project; mkdir -p "$dir"
  fi
  expect_exit 0 "$MJ" start "work under $p" --scope "$scope" --profile "$p"
  expect_grep "profile=$p"
  id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"

  # the axes come back out of the task record, not out of a template
  expect_exit 0 "$MJ" check --explain
  expect_grep "^# profile $p$"
  for axis in capability effort verbosity checkpoint_interval; do
    expect_grep "^  $axis=" || { echo "    profile $p exposes no $axis"; exit 1; }
  done

  # a profile that requires a regression test refuses an outcome without one
  if [ "$(field "$p" regression_test_required)" = true ]; then
    printf 'x\n' > "$dir/touched.txt"
    printf '# Objective\no\n\n# Current State\ns\n\n# Next Action\nn\n' | "$MJ" handover >/dev/null
    expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai"
    expect_grep "profile $p requires a regression test"
    printf 'x\n' > test/regression.txt
  fi

  # a profile that requires a decision record refuses an outcome without one
  if [ "$(field "$p" decision_record_required)" = true ]; then
    printf 'x\n' > "$dir/touched.txt"
    printf '# Objective\no\n\n# Current State\ns\n\n# Next Action\nn\n' | "$MJ" handover >/dev/null
    expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai"
    expect_grep "profile $p requires an entry 'Task: $id'"
    printf '\n## a decision\nTask: %s\n' "$id" >> .ai/local/state/decisions.md
  fi

  # a profile that requires a tracked record refuses completed and partial alike without one,
  # and an intent the task wrote satisfies it (I4824); a profile without the key asks for none
  if [ "$(field "$p" tracked_record_required)" = true ]; then
    printf '# Objective\no\n\n# Current State\ns\n\n# Next Action\nn\n' | "$MJ" handover >/dev/null
    for outcome in completed partial; do
      expect_exit 10 "$MJ" finish --outcome "$outcome" --verify-command "test -d .ai"
      expect_grep "profile $p requires a tracked record this task wrote"
    done
    mkdir -p .ai/repo/project/intents
    printf 'id: %s-record\n' "$p" > ".ai/repo/project/intents/$p-record.yaml"
  fi

  printf '# Objective\no\n\n# Current State\ns\n\n# Next Action\nn\n' | "$MJ" handover >/dev/null
  expect_exit 0 "$MJ" finish --outcome completed --verify-command "test -d .ai"
  expect_grep "finish: $id completed"
  expect_no_grep "requires a tracked record"
  rm -f "$dir/touched.txt" test/regression.txt ".ai/repo/project/intents/$p-record.yaml"
done

# the profile table a template may include names what each profile's finish asks for, the
# tracked record only for a profile that sets the key (I4824)
mkdir -p .ai/repo/providers
cp "$ROOT/share/providers/claude-code.tmpl" .ai/repo/providers/claude-code.tmpl
printf '\n{{PROFILE_TABLE}}\n' >> .ai/repo/providers/claude-code.tmpl
expect_exit 0 "$MJ" update
for p in $PROFILES; do
  if [ "$(field "$p" tracked_record_required)" = true ]; then
    expect_grep "^\\| \`$p\` \\|.*, tracked record \\(intent or ADR\\) \\|$" CLAUDE.md
  else
    expect_grep "^\\| \`$p\` \\|" CLAUDE.md
    expect_no_grep "^\\| \`$p\` \\|.*tracked record" CLAUDE.md
  fi
done

# an unknown profile is refused rather than silently defaulted
expect_exit 12 "$MJ" start "work" --scope lib --profile no-such-profile
expect_grep "no profile 'no-such-profile'"

# the default named by the policy is one of the shipped profiles
def="$(sed -n 's/^  default: //p' .ai/repo/policy.yaml)"
[ -f ".ai/repo/profiles/$def.yaml" ] || { echo "    policy default '$def' has no profile file"; exit 1; }
