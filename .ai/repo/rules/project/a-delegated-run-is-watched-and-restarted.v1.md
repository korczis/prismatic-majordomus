---
id: project.a-delegated-run-is-watched-and-restarted
version: 1
kind: rule
title: A delegated run announces its start, reports its progress and is watched, and a silent one is restarted
description: A run handed to another worker — a cloud worker, a scheduled task, a subagent on another machine — is briefed with the liveness contract of the `delegate` prompt, recorded where the mesh sees it, and watched by its delegator with a deadline; silence past the deadline is a finding that leads to a restart, never a wait.
statement: A delegated run is briefed from the `delegate` prompt, which binds it to announce its start within 10 minutes, report progress at least every 30 minutes, push early and leave the exact reason and next step as its last act; its delegator records the delegation as a mesh handover naming the branch, the pull request and the deadline, watches it with a bounded wait, and treats a run silent past 40 minutes as stalled — said on the pull request and started again — never as one still working.
status: active
class: blocking
depends_on: [project.every-wait-is-bounded@2, project.a-worker-that-stops-leaves-its-work-behind@2]
tags: [liveness, delegation, mesh, process, doctrine]

x-majordomus:
  tests: [test/cases/4944_a_delegated_run_is_briefed_to_report.sh]
---

# Rationale

On 2026-12-03 a cloud worker was briefed to carry pull request 3427. Thirteen hours later it
had left no trace: no commit, no comment, no run on record, and nobody had noticed. The
monitor that would have shown it had nothing to show, because nothing recorded that the run
had been handed out; the delegator was not watching, because nothing said it had to; and the
brief did not ask the worker to say it had started, so its silence looked exactly like a
worker deep in its task. On 2026-12-04 the owner ordered that a silent stall must never happen
again.

Three rules already stood around the gap without covering it. `project.every-wait-is-bounded`
says a delegate is started together with the answer to how its completion will be observed,
and that silence is inspected and never read as progress — but it asks that of the worker
that waits, and a delegator that ends its turn after handing a run out is not waiting on
anything. `project.an-exclusive-claim-lives-by-its-holders-progress` suspends a claim whose
session stopped beating — but a run that never started never claimed. And
`project.a-worker-that-stops-leaves-its-work-behind` asks the stopped worker to leave its work
findable — but a worker that never began has nothing to leave. A delegation has two sides,
and each needs a duty: the delegate reports, and the delegator watches.

# Required behaviour

1. **The brief carries the contract.** A run delegated to another worker is briefed from
   `majordomus prompt delegate` (`.ai/repo/prompts/delegate.md`), followed by the goal. Its
   contract: a start comment on the pull request within 10 minutes; a progress comment at
   least every 30 minutes; work in progress pushed early as fast-forward commits; and, as the
   last act of a run that stops for any reason, a comment with the exact reason and the exact
   next step.
2. **The delegation is recorded where everyone reads.** Before the run is dispatched, the
   delegator publishes a mesh handover (`majordomus mesh handover publish`, MCP
   `majordomus_mesh_handover_publish`) naming the branch, the pull request, the delegate and
   the deadline. It appears on `majordomus monitor` as a `handover` signal, so a run handed out
   is visible to every session and not only to the one that sent it.
3. **The delegator watches with a deadline.** The delegator, or the seat it hands the watch
   to, reads the pull request's comments and its branch head at least every 30 minutes until
   the run's last comment, each read bounded by a timeout, as `project.every-wait-is-bounded`
   asks of any wait.
4. **Silence is a finding and leads to a restart.** A run with no start comment 10 minutes
   after dispatch, or no comment and no push for 40 minutes since, is stalled. The watcher
   says so on the pull request, naming the last sign of life and its time, and dispatches the
   run again from the same brief. A stalled run is never waited on further.

# Failure behaviour

`test/cases/4944_a_delegated_run_is_briefed_to_report.sh` refuses a `delegate` prompt that
loses a clause of the contract or does not render, and a rule that stops naming the prompt.
What the case cannot see is a delegation briefed by hand without the prompt, and a delegator
that does not watch: until the monitor raises a deadline-passed delegation itself (I5004),
those stay with review, and the evidence is the pull request's own comment trail.

# Verification

`bash test/run.sh 4944_a_delegated_run_is_briefed_to_report`: the prompt exists, renders
through `majordomus prompt delegate` with no unknown token, and carries the start, progress,
push, stop and restart clauses with their bounds (10 minutes, 30 minutes, 40 minutes); and
this rule names the prompt and the case.
