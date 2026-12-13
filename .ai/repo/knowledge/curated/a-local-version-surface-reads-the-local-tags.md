---
schema: knowledge/v1
id: a-local-version-surface-reads-the-local-tags
kind: knowledge
class: lesson
title: "A local version-surface gate reads the checkout's own tags, so stale tags give a false BLOCKED"
description: "When run-plan --before-push reports FAILED version-surface, 'the contract requires a minor release and the version declares none', in a worktree"
status: verified
epistemics: observed
date: 2026-12-13
tags:
  - gates
  - release
  - run-plan
provenance:
  origin: extracted
  derived_from:
    - file:scripts/ci/version-matches-surface
relations:
  - type: relates_to
    target: file:.ai/repo/ci/gates.yaml
---

# A local version-surface gate reads the checkout's own tags, so stale tags give a false BLOCKED

## What happened

On 2026-12-13 the pre-push `run-plan --before-push` ran on `feature/edge-proton-public-face`,
whose commits change only docs and records on top of master `3332d7b`. It reported:

```
FAILED version-surface (4s): scripts/ci/version-matches-surface
  Status   BLOCKED
           the contract requires a minor release and the version declares none
  Fix      majordomus release bump
```

The coordinator ran `git fetch --tags` on the primary checkout and then
`majordomus release next`. The newest tag is v1.5.0 and the trunk declares 1.5.0. The change
moves the contract by none, so the next version is 1.5.0 and no bump is owed. The BLOCKED came
from tags missing in the worktree. `version-surface` reads the baseline's surface from the
registry committed at the newest release tag (`history_reads: [tags]` in
`.ai/repo/ci/gates.yaml`). A checkout without that tag measures against an older release, so
every capability added since then looks unreleased.

## What to do

- Before you trust a local `version-surface` verdict, run `git fetch --tags`. CI's checkout of
  the rust job fetches every tag, and its verdict is the one that holds.
- A local BLOCKED on a change that touches no public contract is almost always this. Do not
  answer it with `majordomus release bump` from a feature branch.
