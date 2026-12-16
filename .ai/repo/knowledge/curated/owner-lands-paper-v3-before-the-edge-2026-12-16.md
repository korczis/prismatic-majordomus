---
schema: knowledge/v1
id: owner-lands-paper-v3-before-the-edge-2026-12-16
kind: knowledge
class: fact
title: "Owner answer 2026-12-16: paper MJ-TR-0257 v3 lands first, and the edge pull request takes it"
description: "When collision-check refuses the paper v3 pull request, or the edge pull request carries its own copy of the paper"
status: verified
epistemics: decided
date: 2026-12-16
tags:
  - decision
  - papers
  - collision
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/papers/README.md
relations:
  - type: relates_to
    target: file:.ai/repo/papers/README.md
---

# Owner answer 2026-12-16: paper v3 lands first, and the edge takes it

Given to session 58976437-37b5-49d4-b761-e50c97e00a92 through AskUserQuestion. The answer
arrived at 15:06 local time (14:06Z) on 2026-12-16.

- **Question, verbatim:** "Paper MJ-TR-0257 v3 (PR #3652) adds 41 files. 14 of them are also
  added, in an older version, by the edge PR #3653 (feature/edge-proton-public-face, the
  Gigalixir edge, last pushed 12-14). collision-check refuses #3652 until a person decides.
  Neither copy holds a fleet address. How should it go?"
- **Answer, verbatim:** "v3 lands, edge takes it". The option read: "I label #3652
  collision:accepted for you, land it, then merge master into #3653 taking v3 for the 14 paper
  files, so the edge PR carries no paper copy of its own."

## What follows

- On the owner's word, #3652 carries the label `collision:accepted`. The label is the
  person's act that collision-check asks for.
- After #3652 lands, master is merged into #3653. For each of the 14 shared paths (the paper's
  sources under `.ai/repo/papers/mj-tr-0257*` and `site/i18n/cs/papers/mj-tr-0257.json`), the
  merge keeps the trunk's v3, so the edge's diff no longer touches the paper.
- Neither copy holds a fleet address. That was checked before the question was asked, with
  the same address shapes the public gate refuses.
