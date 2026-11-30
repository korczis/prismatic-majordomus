# The fixture repository the Implement walk is walked on (I4888, milestone
# the-ui-implements-through-the-mesh). Sourced by test/cases/4873 after test/lib.sh, in the case's
# empty directory, with $MJ set: it writes the plan records the walk's steps read and commits
# them. Each issue of the milestone that needs more of the world (a fixture worker adapter, a
# fixture forge, a second node) adds it here, beside what is already written, never in a copy.
#
#   implement     the milestone the walk implements from
#   I0001         the issue the walk opens and implements: ready, serving the intent's criterion,
#                 with a check that fails before its work and passes after it
#   I0002         waits for I0001, so the page has a dependent to name
#   the-answer-is-known
#                 the intent I0001 serves
ui_implement_fixture() {
  "$MJ" init >/dev/null
  pj_init
  pj_milestone implement 1
  pj_issue I0001 implement
  pj_issue I0002 implement I0001
  for t in "I0001:The answer is written" "I0002:The answer is read"; do
    sed -i.bak "s#^title: Issue ${t%%:*}\$#title: ${t#*:}#" ".ai/repo/project/issues/${t%%:*}.yaml"
    rm -f ".ai/repo/project/issues/${t%%:*}.yaml.bak"
  done
  sed -i.bak 's#^objective: "Do the bounded piece of work called I0001."$#objective: "Write the answer the intent asks for into src/I0001/answer.txt."#' \
    .ai/repo/project/issues/I0001.yaml
  sed -i.bak 's#^  - "true"$#  - "sh checks/the-answer-holds.sh"#' .ai/repo/project/issues/I0001.yaml
  rm -f .ai/repo/project/issues/I0001.yaml.bak
  printf 'serves:\n  - the-answer-is-known#the-answer-holds\n' >> .ai/repo/project/issues/I0001.yaml
  mkdir -p checks .ai/repo/project/intents
  cat > checks/the-answer-holds.sh <<'SH'
#!/bin/sh
# The check I0001's work answers to: the answer it owes is in its scope.
if [ "$(cat src/I0001/answer.txt 2>/dev/null)" = 42 ]; then echo "the answer holds"; else echo "the answer does not hold"; exit 1; fi
SH
  cat > .ai/repo/project/intents/the-answer-is-known.yaml <<'YAML'
id: the-answer-is-known
title: The answer is known
statement: "Whoever asks finds the answer where the work put it."
invariants:
  - The answer is written once, in the scope of the issue that owes it
milestones:
  - implement
satisfaction:
  - id: the-answer-holds
    criterion: The answer the work owes is in its scope
    evidence: test
    ref: checks/the-answer-holds.sh
YAML
  git add -A >/dev/null
  git commit -qm "the fixture the Implement walk is walked on"
}
