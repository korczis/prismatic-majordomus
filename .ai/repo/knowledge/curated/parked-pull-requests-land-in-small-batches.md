---
schema: knowledge/v1
id: parked-pull-requests-land-in-small-batches
kind: knowledge
class: fact
title: "Owner decision 2026-12-19: the pull requests parked on 2026-12-17 and 18 are brought current and landed in small batches, three or four at a time"
description: "When a session brings the pull requests closed under the conflicting-with-master decision back, or decides how many of them to put on the runners at once"
status: verified
epistemics: decided
date: 2026-12-19
tags:
  - decision
  - landing
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/rules/project/the-cooperation-model-is-the-owners-word.v2.md
relations:
  - type: relates_to
    target: file:.ai/repo/rules/project/the-cooperation-model-is-the-owners-word.v2.md
---

# Owner decision 2026-12-19: the pull requests parked on 2026-12-17 and 18 are brought current and landed in small batches, three or four at a time

On 2026-12-17 and 18 about 30 pull requests of this repository were closed unmerged under the
owner's decision that every pull request conflicting with master is saved and closed. Each
head is kept under `refs/rescue/conflicting-20261218/<branch>`, and each closing comment says
to bring the branch current and reopen it. On 2026-12-19 most of them merged with master
without a conflict. Master's validate runs on the self-hosted runners, so reopening all of them
at once would queue every run behind master's own.

The owner chose small batches: three or four pull requests at a time. How the lane carries it
out (its practice, not the owner's words): each branch is brought current by merging master
into it and deriving through `majordomus offload derive`, its pull request is reopened, and
the next batch waits until the landing seat has taken the current one and master's own run
has the runners back.

# Evidence

- When: 2026-12-19, before 01:40Z, when the repair lane that records it was started.
- Asker: session d9c5357a-9355-4dbd-8bac-f5a2a81c54f7, through AskUserQuestion.
- Question, verbatim: "In prismatic-majordomus, 30 PRs were parked on Dec 17-18 under your rule
  that a PR conflicting with master is saved and closed. Most of them now merge cleanly, but its
  trunk runs on 2 self-hosted runners. In what order should I land them?"
- Answer, verbatim: "In small batches" (three or four pull requests per repository at once).
- Recorded by the same session's repair lane, in the first branch it brought current.
