---
schema: knowledge/v1
id: owner-moves-the-shards-back-to-hosted-2026-12-16
kind: knowledge
class: fact
title: "Owner answers 2026-12-16: the shards went to hosted runners at 12:11Z and back to lundra at 16:39Z; the verdict stays on proton"
description: "When a session asks where validate's shard matrices run, or finds master's validate starved on a self-hosted runner"
status: verified
epistemics: decided
date: 2026-12-16
tags:
  - decision
  - ci
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:docs/CI.md
relations:
  - type: relates_to
    target: file:docs/CI.md
---

# Owner answer 2026-12-16: shards back on hosted runners

Given to session 58976437-37b5-49d4-b761-e50c97e00a92 through AskUserQuestion. The answer
arrived at 13:11 local time (12:11Z) on 2026-12-16. It supersedes the owner's routing answer
of 2026-12-15 17:13Z ("Shardy na lundra"), which had set MJ_SHARD_RUNNER, MJ_PAGES_RUNNER and
MJ_PLAN_RUNNER to lundra.

- **Question, verbatim:** "Master validate (8ded34f) waits 18 h for its 16 shard jobs on
  lundra (8 cores, load ~60, 2 runners), and every PR validate yields to it, so nothing can
  land. On lundra a `cargo test --doc` process of ghrunner has been running for 3.5 h with no
  parent process; it looks like a leftover of a cancelled job, but I have not proven that.
  Shards routed to lundra is your decision of 2026-12-15 17:13Z. What should I do?"
- **Answer, verbatim:** "Shards back on hosted". The option read: "Unset MJ_SHARD_RUNNER,
  MJ_PAGES_RUNNER and MJ_PLAN_RUNNER (the verdict stays on proton), stop the stale doc-test
  process tree on lundra by exact PID, and re-request master's validate. Hosted holds ~20
  slots shared with other repos."

## What was measured

- Master's validate run 49553197892 (8ded34f7e908) had 16 jobs queued for the label
  `lundra`, and had waited 1102 minutes for a runner. Every pull request's validate yielded
  to it under the release path (`ci:yielded`), so no pull request could reach a verdict.
- Lundra has 8 cores and its two runners were busy. The load average was 57 to 103. It runs
  other services too: a `beam.smp` at 88 % of a core for 17 h, and runners of other
  repositories.
- A `bash scripts/rust-check --ci` had been reparented to init. It ran for 6.9 h with 31
  processes under it, among them `cargo test --doc` and its rustdoc and rustc children. It
  was older than every live Runner.Worker of the runner directory it came from, so it was the
  remnant of a cancelled job.
- The four ui-shard jobs of that master run that failed had all run on lundra.

## What was done

The three variables were deleted, and only MJ_AGGREGATE_RUNNER=proton remains. The orphaned
tree was stopped by its exact PIDs. Master's run was cancelled and its failed and cancelled
jobs re-run, so that they are bound to `ubuntu-latest`. Variables are read when a run starts,
so a job that is already queued keeps its old label.

## How to apply

- A self-hosted label with fewer runners than a matrix has shards turns a run into a queue of
  hours. Before routing a matrix to such a label, count its runners and read the host's load.
- A cancelled job on a self-hosted runner can leave its cargo tree behind, reparented to
  init. Look for processes of the runner user that are older than every live Runner.Worker.

## Superseded the same day, 16:39Z: the shards go back to lundra

A second question went to the same session through AskUserQuestion. The answer arrived at
17:39 local time (16:39Z).

- **Question, verbatim:** "Since 14:30, GitHub's hosted runners have started only 2 jobs of
  prismatic-majordomus. Every other repo of the account is queued too: 37 runs here, about
  25 elsewhere, almost nothing running. githubstatus says Actions is operational, so it
  looks like an account-level throttle. Master's validate has been waiting 3 h for 3 fan-in
  jobs that are hard-coded to ubuntu-latest. lundra-1 and lundra-3 are busy, while
  proton-ci and imac-1 are idle. What now?"
- **Answer, verbatim:** "Shards back to lundra". The option read: "Set MJ_SHARD_RUNNER,
  MJ_PAGES_RUNNER and MJ_PLAN_RUNNER back to lundra. The 3 queued fan-ins still need hosted,
  because their label is hard-coded."

The three variables were set to `lundra` again at 16:39Z. What the day shows is that neither
pool is enough on its own. Two lundra runners starve a matrix. The hosted pool can hand this
account almost nothing for hours, with no incident posted. And a job whose label is
hard-coded to `ubuntu-latest` waits for the hosted pool whatever the variables say.
