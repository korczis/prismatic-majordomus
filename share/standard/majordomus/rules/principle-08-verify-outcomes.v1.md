---
id: majordomus.verify-outcomes
version: 1
kind: rule
title: Verify outcomes, not activity
description: A test that ran and passed is evidence; a sentence saying it did is not.
statement: Accept a verification command's recorded exit code as evidence of completion, and accept nothing that merely describes verification.
status: active
class: advisory
depends_on: []
tags: [principle]
---

# Rationale

Activity is easy to report and impossible to check. An outcome that a command produced, with its exit code and duration recorded, is checkable by anyone later.

Delegated work is where the difference is easiest to miss. A delegated worker's or subagent's report that it is "done", "completed" or "pushed" is a description, not an outcome: it is written by the party whose work is in question, and the harness that ran the worker reports only that its turn ended. In one observed case a worker's turn ended with "waiting for the full suite", its fixes staged and never committed, while the harness reported the task as completed. A coordinator that relayed the report would have announced a delivery that did not exist.

A study delegated to propose record changes went wrong the same way. It proposed a dozen cancellations, and none of the four with the strongest evidence held up against the records they named.

# Required behaviour

Accept a verification command's recorded exit code as evidence of completion, and accept nothing that merely describes verification.

When work was delegated, the coordinator observes the delivery itself before relaying the worker's report or acting on it:

- the working tree is clean, or holds only what is expected;
- the commit exists: `git log -1` in the worker's checkout names it;
- for a push, `git ls-remote origin refs/heads/<branch>` returns the sha the worker reported;
- CI is read for that exact sha, not for the branch's latest run or for an earlier commit.

What was not observed is reported as not observed, never as done.

A delegated study is a proposal, not a record. Before a study's proposed change to records lands (cancel, merge, close or stamp), each item is checked against the records it names:

- an issue that another issue names in an acceptance criterion closes when that issue lands, not before;
- an issue with a stated remainder is not a duplicate;
- an issue listed in another's `depends_on` is repointed before it is cancelled;
- a milestone whose evidence is not built is narrowed, with its unmet criteria moved to issues, never stamped done.

A run's conclusion is a summary of its jobs. Before calling a run red, read the job and the step that failed. A run whose jobs were all cancelled at one instant yielded to another run and says nothing about the change. A job that never started was queued and is no verdict either.

A check is evidence only when it can fail:

- A new check, assertion or gate is trusted after it has run against a build that has the defect and failed there. The planted defect must change the value the check compares, and the coordinator confirms that the defect is in place before reading the verdict.
- An assertion that something "contains nothing else" is paired with one that it "contains exactly this", and with a non-empty precondition. A check of a rule that has two outcomes has a fixture for each outcome.
- A generated output is judged by what it shows (a manifest of its content), not by the fact that a file of the right type exists.
- A watcher that returns at once has read nothing. Test it on a run whose state is known.

A delegated finding is a lead until the coordinator has read its source and traced the call path end to end. No delegated finding enters a published page or a message to a stakeholder before that. A delegated worker's change merges only after a reviewer that never saw the worker's report has read the diff. The reviewer is briefed with the intent and the failure classes to try, not with the worker's conclusions. A fix round is a new change and goes back to the same reviewer until it answers that nothing material remains.

A negative control is a step of its own. Mutate one tracked file with a tool that fails when the target text is absent, show the diff, run the check, then restore the file. A mutation that leaves the compared value unchanged proves nothing. An empty search proves an absence only after the same search, over every layer that could hold the answer, has found a term known to be there. A merge simulation runs every judge the trunk will run on the merged tree, rule resolution and `check` included, not only the tests.

# Failure behaviour

Nothing decides this rule directly, so a violation is reported by nobody; it is the rules that depend on it that decide what a machine can decide and stop or warn accordingly.

# Verification

The enforced rules whose `depends_on` names this one carry the validators, the tests and the CI wiring. `majordomus doctrine list` shows them.
