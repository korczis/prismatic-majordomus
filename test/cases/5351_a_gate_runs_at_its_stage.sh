# majordomus-covers: evidence
# majordomus-negative: doctor finish evidence
# A gate the CI model marks `stage: [pre-commit, pre-push]` is run by the hook of that stage
# whenever the change touches its inputs, and its verdict is recorded as gate evidence
# (I5241). Before it a gate was something only CI ran: finish --check read recorded runs, and
# nothing ran them, so a fleet rule asking for a site audit on every push stayed prose.
#
#   the commit hook's doctor (MAJORDOMUS_DOCTOR_CONTEXT=commit) runs the pre-commit gates
#   over the staged paths, refuses on a failing one and records it under the active task;
#   the push hook's finish --check runs the pre-push gates over the pushed commits, with or
#   without a task (without one it records nothing and says so);
#   a gate the change does not touch, and a gate with no stage, is never run by a hook;
#   a run over its budget_seconds is a WARN with its elapsed time, and the verdict stands;
#   doctor refuses a stage that is not a hook, a stage written as a word, and a stage gate
#   without a command or a budget; evidence --run-gates --stage runs one hook's gates by hand.
. "$ROOT/test/lib.sh"
"$MJ" init >/dev/null; "$MJ" update >/dev/null
mkdir -p src site docs && echo a > src/a && echo ok > site/index.html && echo d > docs/a.md
git add . && git commit -qm base

mkdir -p .ai/repo/ci
cat > .ai/repo/ci/gates.yaml <<'Y'
version: 1
gates:
  - id: site-audit
    job: site
    runs: "touch .ran-site-audit; test ! -f site/bad"
    summary: the site passes its audit
    stage: [pre-commit, pre-push]
    budget_seconds: 30
  - id: slow-docs
    job: docs
    runs: "sleep 2"
    summary: the docs gate, slower than its budget
    stage: [pre-push]
    budget_seconds: 1
  - id: ci-only
    job: ci
    always: true
    runs: "touch .ran-ci-only; exit 7"
    summary: runs in CI and never in a hook
classes:
  - id: site
    paths: ["site/**"]
    gates: [site-audit]
  - id: docs
    paths: ["docs/**"]
    gates: [slow-docs]
  - id: src
    paths: ["src/**", ".ai/**", "*.md", ".gitignore"]
    gates: []
Y
printf -- '---\nschema: context/v1\nid: ai.repo.ci\nkind: context\ntitle: CI\ndescription: The gates.\nstatus: active\nscope: subtree\nproviders: ["*"]\ncomposition: extend\norder: 100\n---\n\n# CI\n' > .ai/repo/ci/README.md
printf '.ran-*\nremote.git/\nepisodes/\n' >> .gitignore
git add . && git commit -qm "a CI model with stage gates"
git init -q --bare "$T/remote.git" && git remote add origin "$T/remote.git" && git push -q origin HEAD:refs/heads/main
git fetch -q origin

# the two hook lines init advises, and nothing else: no adopter edits a hook to get this
printf '#!/bin/sh
MAJORDOMUS_DOCTOR_CONTEXT=commit %s doctor || exit $?
' "$MJ" > .git/hooks/pre-commit
printf '#!/bin/sh
%s finish --check || exit $?
' "$MJ" > .git/hooks/pre-push
chmod +x .git/hooks/pre-commit .git/hooks/pre-push

# --- the commit hook, with no task: a staged page the audit refuses is not committed
echo broken > site/bad && git add site/bad
before="$(git rev-parse HEAD)"
expect_exit 1 git commit -qm "a page the audit refuses"
expect_grep 'FAIL +stage-gate +site-audit — pre-commit: exit 1 after [0-9]+s; not recorded: no active task of this checkout'
expect_grep 'OK +stage-gate +\.ai/repo/ci/gates\.yaml — gates run by the hooks: pre-commit=1 pre-push=2'
[ "$(git rev-parse HEAD)" = "$before" ] || { echo "    the commit hook let a failing stage gate through"; exit 1; }
[ ! -e .ran-ci-only ] || { echo "    a gate with no stage ran in a hook"; exit 1; }

# --- the push hook, with no task: the gate runs, refuses, and records nothing
bad="$(git commit-tree -p HEAD -m "a page the audit refuses" "$(git write-tree)")"
git update-ref HEAD "$bad"
expect_exit 10 env MAJORDOMUS_PUSHED="$bad" "$MJ" finish --check
expect_grep 'FAIL +stage-gate +site-audit — pre-push: exit 1 after [0-9]+s; not recorded: no active task of this checkout'
expect_grep 'INFO +stage-gate +slow-docs — pre-push: the change touches none of its inputs'
expect_grep 'finish --check: 1 failing'
[ ! -e .ran-ci-only ] || { echo "    a gate with no stage ran in a hook"; exit 1; }
git rm -q site/bad && git commit -qm "the page goes"
rm -f .ran-site-audit

# --- the commit hook, under a task: a staged page runs the audit and records its verdict
expect_exit 0 "$MJ" start "stage gates" --scope src,site,docs
echo broken > site/bad && git add site/bad
expect_exit 10 env MAJORDOMUS_DOCTOR_CONTEXT=commit "$MJ" doctor
expect_grep 'FAIL +stage-gate +site-audit — pre-commit: exit 1 after [0-9]+s; recorded as gate evidence'
grep -q '"event":"task.gate".*"gate":"site-audit".*"exit":1' .ai/local/state/ledger.jsonl \
  || { echo "    the failing pre-commit run was not recorded as gate evidence"; exit 1; }
# the same staged change by hand, and the usage the option keeps
expect_exit 10 "$MJ" evidence --run-gates --stage pre-commit
expect_grep 'FAIL +stage-gate +site-audit — pre-commit: exit 1'
expect_exit 2 "$MJ" evidence --run-gates --stage pre-merge
expect_grep 'is one of: pre-commit pre-push'
expect_exit 2 "$MJ" evidence --run-gates --stage pre-commit --all
expect_exit 2 "$MJ" evidence --stage pre-commit --gate site-audit --exit 0
git rm -q --cached site/bad && rm site/bad

# a staged change outside the gate's inputs runs nothing
rm -f .ran-site-audit
echo b > src/a && git add src/a
expect_exit 0 env MAJORDOMUS_DOCTOR_CONTEXT=commit "$MJ" doctor
expect_grep 'INFO +stage-gate +site-audit — pre-commit: the change touches none of its inputs'
[ ! -e .ran-site-audit ] || { echo "    the audit ran for a change outside its inputs"; exit 1; }
# outside the commit hook doctor runs no gate at all
echo again > site/again.html && git add site/again.html
expect_exit 0 "$MJ" doctor
expect_no_grep 'stage-gate +site-audit'
[ ! -e .ran-site-audit ] || { echo "    doctor outside the commit hook ran a gate"; exit 1; }
git commit -qm "src and a page"

# --- the push hook, under the task: a passing run is recorded, and an overrun is a WARN
echo e > docs/b.md && git add docs/b.md && git commit -qm "docs"
expect_exit 0 env MAJORDOMUS_PUSHED="$(git rev-parse HEAD~1) $(git rev-parse HEAD)" "$MJ" finish --check
expect_grep 'OK +stage-gate +site-audit — pre-push: passed in [0-9]+s; recorded as gate evidence'
expect_grep 'OK +stage-gate +slow-docs — pre-push: passed in [0-9]+s; recorded as gate evidence'
expect_grep 'WARN +stage-gate +slow-docs — pre-push: took [0-9]+s, over its budget of 1s'
grep -q '"event":"task.gate".*"gate":"slow-docs".*"exit":0' .ai/local/state/ledger.jsonl \
  || { echo "    the passing pre-push run was not recorded as gate evidence"; exit 1; }
[ ! -e .ran-ci-only ] || { echo "    a gate with no stage ran in a hook"; exit 1; }
# and through git itself: the push hook's finish --check runs them over what the push publishes
expect_exit 0 git push origin HEAD:refs/heads/main
expect_grep 'OK +stage-gate +site-audit — pre-push: passed in [0-9]+s; recorded as gate evidence'
expect_grep 'OK +stage-gate +slow-docs — pre-push: passed'
# a push that publishes nothing runs nothing
expect_exit 0 env MAJORDOMUS_PUSHED="" "$MJ" finish --check
expect_grep 'INFO +stage-gate +site-audit — pre-push: the change touches none of its inputs'

# --- both commands say what they run at a stage
expect_exit 0 "$MJ" doctor --help
expect_grep 'gates the CI model marks stage: \[pre-commit\] whose inputs are staged'
expect_exit 0 "$MJ" evidence --help
expect_grep 'stage runs what that git hook runs'
# by hand, spelled --stage=: a staged change outside every stage gate runs nothing and passes
echo c > src/a && git add src/a
expect_exit 0 "$MJ" evidence --run-gates --stage=pre-commit
expect_grep 'INFO +stage-gate +site-audit — pre-commit: the change touches none of its inputs'
git commit -qm "src again"

# --- a task that is not active, or is another checkout's, enforces nothing, and the push hook
# still answers for the gates it ran: a failing one refuses, a passing one lets it through
cur=.ai/local/state/current.yaml
here="$(sed -n 's/^worktree: //p' "$cur")"
echo broken > site/bad && git add site/bad
git update-ref HEAD "$(git commit-tree -p HEAD -m "a page the audit refuses" "$(git write-tree)")"
sed -i.bak 's/^outcome: active$/outcome: completed/' "$cur" && rm -f "$cur.bak"
expect_exit 10 env MAJORDOMUS_PUSHED="$(git rev-parse HEAD)" "$MJ" finish --check
expect_grep 'already completed'
expect_grep 'FAIL +stage-gate +site-audit — pre-push: exit 1 after [0-9]+s; not recorded: no active task of this checkout'
expect_grep 'finish --check: 1 failing'
git rm -q site/bad && git commit -qm "the page goes again"
sed -i.bak -e 's/^outcome: completed$/outcome: active/' -e "s|^worktree: .*|worktree: $T/elsewhere|" "$cur" && rm -f "$cur.bak"
expect_exit 0 env MAJORDOMUS_PUSHED="$(git rev-parse HEAD)" "$MJ" finish --check
expect_grep "belongs to $T/elsewhere, not this checkout; nothing enforced here"
expect_grep 'OK +stage-gate +site-audit — pre-push: passed in [0-9]+s; not recorded: no active task of this checkout'
sed -i.bak "s|^worktree: .*|worktree: $here|" "$cur" && rm -f "$cur.bak"

# --- a verdict evidence --gate would refuse to file (the task is another live episode's,
# ADR 0164) is still run and still judged, and the line says it was not recorded
(
  unset MAJORDOMUS_PROVIDER_SESSION CLAUDE_CODE_SESSION_ID MJ_SESSION_KEY
  MAJORDOMUS_RUNTIME=off; export MAJORDOMUS_RUNTIME
  mkdir -p "$T/episodes" && cd "$T/episodes" || exit 1
  git init -q . && git config user.email t@example.com && git config user.name Test
  git commit -q --allow-empty -m init
  "$MJ" init >/dev/null; "$MJ" update >/dev/null
  mkdir -p site .ai/repo/ci && echo ok > site/index.html
  printf 'version: 1\ngates:\n  - id: site-audit\n    job: site\n    runs: "true"\n' > .ai/repo/ci/gates.yaml
  printf '    stage: [pre-commit]\n    budget_seconds: 30\n' >> .ai/repo/ci/gates.yaml
  printf 'classes:\n  - id: site\n    paths: ["site/**"]\n    gates: [site-audit]\n' >> .ai/repo/ci/gates.yaml
  git add -A && git commit -qm base
  expect_exit 0 "$MJ" session start --provider-session worker-a-5351 --worker worker-a
  expect_exit 0 env MAJORDOMUS_PROVIDER_SESSION=worker-a-5351 "$MJ" start "A's task" --scope site
  expect_exit 0 "$MJ" session start --provider-session worker-b-5351 --worker worker-b
  echo new > site/new.html && git add site/new.html
  expect_exit 0 env MAJORDOMUS_PROVIDER_SESSION=worker-b-5351 "$MJ" evidence --run-gates --stage pre-commit
  expect_grep 'OK +stage-gate +site-audit — pre-commit: passed in [0-9]+s; not recorded: evidence --gate refused it'
  if grep -q '"event":"task.gate"' .ai/local/state/ledger.jsonl; then
    echo "    B's run was filed under A's task"; exit 1
  fi
) || exit 1

# --- doctor refuses a stage declaration no hook can run
cat > .ai/repo/ci/gates.yaml <<'Y'
version: 1
gates:
  - id: worded
    job: a
    runs: "true"
    stage: pre-push
    budget_seconds: 5
  - id: unknown-hook
    job: a
    runs: "true"
    stage: [pre-merge]
    budget_seconds: 5
  - id: no-budget
    job: a
    runs: "true"
    stage: [pre-commit]
  - id: zero-budget
    job: a
    runs: "true"
    stage: [pre-push]
    budget_seconds: 0
  - id: unstaged
    job: a
    runs: "true"
    stage: []
  - id: commandless
    job: a
    stage: [pre-push]
    budget_seconds: 5
classes:
  - id: all
    paths: ["**"]
    gates: full
Y
expect_exit 10 "$MJ" doctor
expect_grep 'FAIL +stage-gate +\.ai/repo/ci/gates\.yaml — gate worded: stage is a list of hooks'
expect_grep 'gate unknown-hook: stage pre-merge is not a hook that runs gates'
expect_grep 'gate no-budget runs at a stage and declares no budget_seconds'
expect_grep 'gate zero-budget: budget_seconds is a positive number of seconds, not 0'
expect_grep 'gate commandless runs at a stage and declares no command'
expect_no_grep 'gate unstaged'
# the push hook names the commandless gate as a failure, and runs the rest
expect_exit 10 env MAJORDOMUS_PUSHED="$(git rev-parse HEAD)" "$MJ" finish --check
expect_grep 'FAIL +stage-gate +commandless — pre-push: the CI model runs it at this stage and declares no command'
expect_grep 'OK +stage-gate +zero-budget — pre-push: passed'
# a model that does not read is named, and runs nothing
sed -i.bak 's/^version: 1$/version: 2/' .ai/repo/ci/gates.yaml && rm -f .ai/repo/ci/gates.yaml.bak
expect_exit 0 env MAJORDOMUS_PUSHED="$(git rev-parse HEAD)" "$MJ" finish --check
expect_grep 'WARN +stage-gate +pre-push — the CI model at \.ai/repo/ci/gates\.yaml is not readable'
echo "ok: a gate runs at the stage it declares, over what the change touches, and its verdict is evidence"
