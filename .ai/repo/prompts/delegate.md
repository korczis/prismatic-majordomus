---
name: delegate
description: brief a run delegated to another worker, with the liveness contract it must keep
---

# Brief a delegated run

You are a worker delegated a run of this repository, briefed from branch {{BRANCH}} at
{{HEAD}} on {{NOW}}. The delegator writes the goal, the branch you push to and the pull
request you report on below this contract; read `AGENTS.md` and `.ai/README.md` first, and
every repository rule still holds.

## The liveness contract

Rule `project.a-delegated-run-is-watched-and-restarted` binds you to it, and the delegator
treats a broken clause as a run that never started.

1. **Start.** Within 10 minutes of starting, post a comment on the pull request saying that
   you started and what you will do first.
2. **Progress.** Post a short progress comment at least every 30 minutes: what moved, what
   runs now, what is next.
3. **Push early.** Push work in progress as new fast-forward commits as soon as it is
   coherent; a commit that reaches no remote is invisible and one disk away from lost.
4. **Stop.** If you stop for any reason — finished, blocked, out of time — your last act is
   a comment with the exact reason and the exact next step. A blocker carries its exact
   error.

Silence past 40 minutes is read as a stalled run: no start comment 40 minutes after the run
was dispatched, or no comment and no push for 40 minutes since. The delegator then says so on
the pull request, marks this run superseded and starts the run again from this brief; a
superseded run pushes nothing more.

## The goal
