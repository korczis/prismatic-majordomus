---
schema: knowledge/v1
id: owner-answers-2026-12-13-ci-runners
kind: knowledge
class: fact
title: "Owner answers 2026-12-13: proton becomes a second self-hosted runner, the MJ_*_RUNNER variables were removed by the owner on purpose, and superseded CI runs may be cancelled"
description: "When a session asks why proton runs CI jobs, who removed the MJ_*_RUNNER variables and whether to restore them, or whether it may cancel queued runs"
status: verified
epistemics: decided
date: 2026-12-13
tags:
  - decision
  - ci
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:.github/workflows/validate.yml
    - file:docs/CI.md
relations:
  - type: relates_to
    target: file:.ai/repo/knowledge/curated/lundra-is-the-always-on-hub.md
---

# Owner answers 2026-12-13: CI runner capacity, routing and cancellation

Three answers given to session 58976437-37b5-49d4-b761-e50c97e00a92 (the edge lead, pid 6867)
through AskUserQuestion on 2026-12-13. The session kept them in its handover; this record gives
them a home in the repository, as the owner-answer rule requires.

## 1. proton becomes the second self-hosted runner (about 15:xxZ)

- **Question, verbatim:** "Landing je tvrdě zablokovaný propustností runnerů: master validate
  je červený (12_site_build / delivery.json) a každý PR validate yielduje na master's nejstarší
  běh (991 min), protože lundra — jediný self-hosted runner, 2 sloty, load ~70 — drží všechny
  shardy/aggregate/plan/pages per tvé rozhodnutí z 12-10. Landing #3619 by sám opravil master
  (nese re-derived delivery.json), ale nemůže zezelenat, dokud lundra neuvolní runnera. Mám
  povolit proton jako druhý self-hosted runner, aby se to úzké hrdlo prolomilo?"
- **Answer, verbatim:** "Ano, proton jako 2. runner (doporučeno)".

What was done:

- proton joined lundra's runner label pool as one unprivileged runner. This was pure capacity:
  no `MJ_*_RUNNER` variable, workflow or branch-protection setting changed.
- Its toolchain was verified first, and a job was proven on it before it took more.
- It is reversible: disable the runner's service on proton and delete the runner through the
  GitHub API.
- proton has 4 cores and runs other services, so it keeps exactly one runner.

## 2. The MJ_*_RUNNER variables were removed by the owner (after 17:25Z)

The session asked who had removed `MJ_SHARD_RUNNER`, `MJ_AGGREGATE_RUNNER`, `MJ_PAGES_RUNNER`
and `MJ_PLAN_RUNNER` at 17:25Z, which sent those jobs to hosted `ubuntu-latest`. Neither the
session nor its agents had done it, and no script or workflow on master deletes them. The
question's exact wording was not kept.

- **Answer, verbatim:** "Ano, já — hosted dočasně, obnov po lundře (doporučeno)".

What it binds:

- The owner removed the variables by hand. Hosted routing is temporary and was chosen while
  lundra was down.
- When lundra is back, the variables are restored to `lundra` and peers are told.
- Restoring them is the owner's decision as recorded here. It is not a session's own choice,
  and a session raises the trade-off when it applies: hosted runners cleared a two-day backlog
  quickly.

## 3. Superseded CI runs may be cancelled (evening)

The session asked whether to cancel superseded runs: about 16 queued runs of this repository
were holding the account's hosted-job cap and blocking other projects. The question's exact
wording was not kept.

- **Answer, verbatim:** "Ano, zruš superseded (doporučeno)".

What it allows, and only this:

- Cancel a run whose branch and workflow have a newer run, or a duplicate run of the same
  workflow.
- Keep the newest run of every branch.
- Never cancel a run of a pull request being landed, or of the active combined top.

Outcome: the approval came about 41 minutes after the question. By then the queue had drained
from 16 runs to 6 and none was superseded, so nothing was cancelled.
