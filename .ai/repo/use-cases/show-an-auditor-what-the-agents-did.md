---
id: show-an-auditor-what-the-agents-did
kind: use-case
title: 'Show an auditor what the agents did, and under which rules'
summary: 'In the checkout the work was done in: the scope a task claimed, the rules it ran under, the stray change check refused, the claim of done refused for want of a verification and then accepted with one, and the decision with its reason; the task, the refusal, the acceptance and the decision read back from the ledger.'
category: policy
status: active
target: guaranteed
weight: 6
actors: [reviewer, agent]
difficulty: intermediate
commands: [start, check, decision, handover, finish, history]
doctrines: [majordomus.scope-integrity, majordomus.verification-integrity, majordomus.decision-records, majordomus.ledger-integrity]
claims: [scoped-task, scope-enforcement, finish-contract, finish-refusal-is-recorded, typed-outcome, decision-record, handover-record, history-ledger-read, event-vocabulary, ledger-integrity]
responsibilities: [scope, finish, state]
applications: [ci-gated-project, repository-with-authored-governance]
---

# Situation

Someone who was not in the conversation has to answer for the work: a reviewer, an auditor, a person responsible for how the team uses AI agents. Months later they have the checkout the work was done in, its git history and its CI runs. They need to know what the agent was allowed to touch, which rules it ran under, what it was stopped from doing and why, what proved the accepted work, and what was decided on the way. A transcript, if one survives, says what the agent claimed; it does not say what was checked.

# Scenario

```yaml
setup: installed
given:
  - 'a repository with Majordomus installed and one commit holding lib/a and docs/d'
  - 'no task and no decision yet'
steps:
  - id: claim-the-work
    run: ['start', 'narrow the parser', '--scope', 'lib']
    note: 'The task names what it may touch before anything is touched, and the ledger records it.'
    expect:
      exit: 0
      stdout_contains: ['^started t-[0-9]+-[0-9a-f]+ +profile=implementation +scope=lib']
  - id: the-rules-in-force
    run: ['check', '--explain']
    note: 'The task, its profile and the policy the work runs under, merged into one answer, without running a check.'
    expect:
      exit: 0
      stdout_contains: ['^# task', 'scope\.0=lib', '^# profile implementation', 'verification\.verify_command_required=true']
  - id: the-worker-strays
    worker: 'echo "tabs are refused" >> lib/a && echo "parser notes" >> docs/d'
    note: 'The agent makes the change it was asked for, and an edit nobody asked for.'
    expect:
      exit: 0
  - id: check-refuses-the-stray-file
    run: ['check']
    note: 'A file outside the claimed scope is a named failure, not a warning.'
    expect:
      exit: 10
      stdout_contains: ['^FAIL scope +docs/d', 'outside claimed scope', ' 1 failing$']
      stdout_not_contains: ['FAIL scope +lib/a']
  - id: the-worker-reverts-the-stray-file
    worker: 'git checkout -- docs/d'
    note: 'The stray edit is taken back.'
    expect:
      exit: 0
  - id: decide
    run: ['decision', 'add', 'refuse tabs in the parser', '--why', 'two encodings for one token']
    note: 'The decision and its reason become state, attributed to the task.'
    expect:
      exit: 0
      stdout_contains: ['^recorded: refuse tabs in the parser']
  - id: hand-over
    run: ['handover']
    stdin: handover-body.md
    note: 'The note the contract requires is written into the checkout''s state, not left in a conversation.'
    expect:
      exit: 0
      stdout_contains: ['\.ai/local/state/handovers/.+\.md$']
  - id: done-without-a-verification
    run: ['finish', '--outcome', 'completed']
    note: 'The agent says it is done and names nothing that verified it. finish refuses, names the rule, and records the refusal.'
    expect:
      exit: 10
      stdout_contains: ['^FAIL verification .*requires --verify-command', '^finish: refused.+ 1 unmet$', '^- majordomus\.verification-integrity$']
      stdout_not_contains: ['FAIL scope', 'FAIL note']
  - id: done-with-a-verification
    run: ['finish', '--outcome', 'completed', '--verify-command', 'grep -q tabs lib/a']
    note: 'The verification is run, not believed; every line of the contract passes and the outcome is recorded with the command and its exit code.'
    expect:
      exit: 0
      stdout_contains: ['^OK +scope', '^OK +verification .*grep -q tabs lib/a .*exit 0', '^finish: t-[0-9]+-[0-9a-f]+ completed$']
      stdout_not_contains: ['FAIL']
  - id: the-ledger-read-back
    run: ['history']
    note: 'The task, the decision, the handover, the refusal and the acceptance, each with its task and commit.'
    expect:
      exit: 0
      stdout_contains: ['task\.started .*scope=lib', 'decision\.recorded .*refuse tabs in the parser', 'task\.handed_over', 'task\.refused .*outcome=completed unmet=1', 'task\.finished .*outcome=completed verify_exit=0']
  - id: only-the-refusals
    run: ['history', '--event', 'task.refused']
    note: 'Every time done was claimed and the contract refused it, on the record, and nothing else.'
    expect:
      exit: 0
      stdout_contains: ['task\.refused .*outcome=completed unmet=']
      stdout_not_contains: ['task\.finished', 'task\.started', 'decision\.recorded']
  - id: the-ledger-is-whole
    run: ['history', '--validate']
    note: 'Every line of the ledger is well formed and every event is a registered one.'
    expect:
      exit: 0
      stdout_contains: ['every event is registered', 'history --validate: ok']
  - id: the-decision-read-back
    run: ['decision', 'list']
    note: 'What was decided, by which task, at which commit, and why.'
    expect:
      exit: 0
      stdout_contains: ['^## [0-9-]+ .* refuse tabs in the parser$', '^Task: t-[0-9]+-[0-9a-f]+$', '^Head: [0-9a-f]+$', '^Why: two encodings for one token$']
then:
  - 'the scope was declared before the work, and the stray file was refused by name'
  - 'a claim of done with nothing to verify it is a recorded refusal that names its rule'
  - 'the accepted outcome carries the verification command and its exit code'
  - 'the trail is read back from the checkout''s ledger, with its task and commit, without a transcript'
```

# Outcome

The reviewer reads the trail from the checkout: the task and its scope, the rules in force, the stray file check refused, each refused finish with the rule that refused it, the command that verified the accepted work and its exit code, and the decision with its reason. The verdicts do not depend on what the agent said about itself, and none of it needs the conversation that produced it. The ledger, the decisions and the handovers are checkout-local state that git ignores; what reaches everyone else is the git history, the CI runs and the session record each closed episode commits. This is the evidence an organisation can put in front of an auditor about how its software was built with AI agents; it is not a judgement of whether the organisation complies with a law.
