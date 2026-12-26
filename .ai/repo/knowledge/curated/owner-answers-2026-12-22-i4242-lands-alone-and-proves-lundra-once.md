---
schema: knowledge/v1
id: owner-answers-2026-12-22-i4242-lands-alone-and-proves-lundra-once
kind: knowledge
class: fact
title: "Owner answers 2026-12-22: I4242 lands alone after its stale copies are rescued and removed, one dispatch proves the first wave on lundra, and ui-checks follows the shards"
description: "When a session lands, reviews or routes I4242 (the plan and the first wave on their variables), meets a collision on I4242's paths, or asks whether ui-checks gets a runner variable of its own"
status: verified
epistemics: decided
date: 2026-12-22
tags:
  - decision
  - ci
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:docs/CI.md
    - file:.ai/repo/project/issues/I4242.yaml
relations:
  - type: relates_to
    target: file:docs/CI.md
  - type: relates_to
    target: file:.ai/repo/project/issues/I4242.yaml
---

# Owner answers 2026-12-22: I4242 lands alone after its stale copies are rescued and removed, one dispatch proves the first wave on lundra, and ui-checks follows the shards

## The stale copies of I4242 are rescued, then removed

The branch that lands I4242 alone was refused by the collision check: three older branches
carried I4242's issue record and its cases 3345 and 4242 with other bytes (the closed
`chore/route-heavy-validate-jobs-to-the-mesh`, `integration/top-20261213-orch` with no pull
request, and `integration/top-20261214-orch`, open as #3676). The owner chose to save each under
`refs/rescue/`, delete the two branches no open pull request holds, and take I4242 out of #3676,
rather than accept the collision by label or park I4242.

## One dispatch proves the first wave on lundra

I4242's last criterion needs a validate dispatch with `runner=lundra` on its branch, which puts
the first wave (suite, coverage, probes and the rest) on lundra for that one run. The owner
approved one such run, while the runners are idle and lundra's load is under 20.

## ui-checks follows the shards

A branch of 2026-12-11 gave ui-checks a variable of its own, written after the shards' move to
lundra starved it. The owner chose that ui-checks follows `MJ_SHARD_RUNNER`, one variable for the
shards and ui-checks, so that branch stays out.

# Evidence

- When: 2026-12-22, about 17:45Z, while carrying the parked work of a closed session.
- Asker: session fb71a7df-c7a0-462d-a2f7-25121e2f259c, through AskUserQuestion.
- Question 1, verbatim: "The I4242 branch (plan job moves to lundra-1, nothing else changes today) is refused by CI's collision check. Three old branches hold different copies of its files: chore/route-heavy-validate-jobs-to-the-mesh (closed #3686, rescue ref exists), integration/top-20261213-orch (no PR, no rescue ref) and integration/top-20261214-orch (open #3676, conflicting). How do I clear it?"
- Answer 1, verbatim: "Rescue, then delete (Recommended)", described as "Save each under refs/rescue/, delete the two remote branches, and take I4242 out of #3676. That is one more derive, and #3676 needs work anyway."
- Question 2, verbatim: "I4242 still owes one criterion: a manual validate run on its branch with runner=lundra. That puts the first-wave jobs (suite, coverage, probes and others) on lundra for that one run. Should I run it?"
- Answer 2, verbatim: "Run it once (Recommended)", described as "One dispatch, while the runners are idle. lundra (8 cores, 15 GB) carries the wave for about 1-2 h. Skip it if lundra's load is over 20 at the time."
- Question 3, verbatim: "ui-checks: with I4242, ui-checks follows MJ_SHARD_RUNNER again. A branch from 12-11 (feature/I4242-ui-checks-own-runner) gives it its own MJ_UI_CHECKS_RUNNER instead, because moving the shards to lundra had starved it. Which do you want?"
- Answer 3, verbatim: "Follow the shards (Recommended)", described as "Simpler: one variable for the shards and ui-checks. If the shards go back to lundra, ui-checks goes with them."
