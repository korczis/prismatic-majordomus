---
schema: adr/v1
id: adr-0246
kind: adr
title: The mesh decides by consensus; the owner is asked only what no record allows
status: accepted
date: 2026-12-05
tags:
  - mesh
  - governance
  - coordination
related:
  - file:.ai/repo/adrs/0167-work-moves-through-seats-on-the-mesh-and-lands-in-combined-tops.md
  - file:.ai/repo/rules/project/the-mesh-decides-by-consensus.v1.md
  - file:.ai/repo/rules/project/the-cooperation-model-is-the-owners-word.v2.md
  - file:.ai/repo/rules/project/an-expedited-landing-is-the-owners-word.v1.md
  - file:docs/MESH.md
  - test:test/cases/5055_the_mesh_decides_by_consensus.sh
provenance:
  origin: authored
---

# 246. The mesh decides by consensus; the owner is asked only what no record allows

## Context

ADR 0167 puts work into seats, each held as an exclusive mesh claim, and lets only the
landing seat merge. On 2026-12-05 the landing seat worked its own branch for an hour and
answered none of four mesh reviews, two of them carrying the owner's order "pokracuj, landuj
#3441 a #3448 asap". No other session might merge, so every question went back to the owner,
who repeated the order three times and then wrote:

> s mou autorizaci to udelej za me
>
> udelej oboji za me, mas me svoleni, pokracujte autonomne v mesh, minimalizujte need for
> human in loop, radeji dojdete jako ai/llm/nodes/mesh ke consensus
>
> udelej z toho .ai rule policy doctrine enforce it always propae through mesh

The repository already had the first half of this. The owner's standing rule of 2026-11-28,
recorded in the curated note `six-open-design-questions-reasoned-2026-11-28.md`, "sends an
open question first to the advisors, the git history and the repository's records, and only
what they cannot settle to the owner". What it lacked was a way for peers to settle a question
among themselves when one seat is silent.

## Decision

Rule `project.the-mesh-decides-by-consensus` amends ADR 0167:

1. **An order on record is carried out.** An order the owner gave, quoted verbatim where the
   work lives (the pull request, a mesh review, the issue), is carried out without asking the
   owner again. A relayed order whose words are not on record is not acted on
   (`project.an-expedited-landing-is-the-owners-word`).
2. **A blocker goes to the board.** A session that cannot proceed announces it on the board
   or as a mesh review, and the coordinator routes it. The owner is not the escalation path.
   An escalation that opens a forge issue for the owner, as the stall watchdog of pull request
   3438 does, goes to the mesh or the board first.
3. **Peers decide by one mesh review to all.** A proposal says what will be done and when.
   Consent is the inspected expiry of a 10-minute window with no objection, recorded as its own
   outcome. It is never a review verdict (`project.review-is-recorded-not-claimed`) and never
   counted as progress (`project.every-wait-is-bounded`). An objection names the change it asks
   for. The consent is between peers only. It is never the owner's approval and never a
   permission (`project.a-standing-approval-is-written-where-permissions-are-read`). It travels
   as signed mesh events and grants no trust (`project.mesh-cooperation-is-authenticated`,
   `project.mesh-is-observation-not-authority`).
4. **A silent seat is superseded for the work.** A seat whose exclusive claim is suspended for
   lack of progress (`project.an-exclusive-claim-lives-by-its-holders-progress`), or which
   answered no direct ask within 15 minutes, is superseded for that one piece of work by the
   coordinator's nomination. Its exclusive claims stay its own. Which seats exist stays the
   cooperation rule's.
5. **The owner is asked only what no record allows**: a credential, money, a hard limit such
   as a release on a red check, or a decision a rule reserves for the owner.

## Alternatives rejected

- **Wait for the seat.** That is what happened, and it cost the owner three repeats and an
  hour.
- **Let any session merge whenever the seat is quiet.** Two landers undo each other's
  judgement (`project.an-expedited-landing-is-the-owners-word`). A nomination keeps a single
  lander.
- **Count silence as the owner's approval.** That would turn an inference into a permission,
  which `project.a-standing-approval-is-written-where-permissions-are-read` refuses.

## Consequences

- Every provider's bootstrap carries one paragraph that names the rule, so every session reads
  it before any other rule. `docs/MESH.md` has the section "Consensus, not the owner".
- The windows (10 and 15 minutes) live in the rule and the manual. No code reads them yet, so
  they are not policy keys. A reader that enforces them, such as the vacant seat offered by
  I3912, moves them to the policy.
- The first use was #3441, landed at 04:09Z as merge `d4aeafdd2ec`, and the nomination of p3
  as the single lander by the coordinator through mesh review `r-22bf976c142c`.

## Verification

`test/cases/5055_the_mesh_decides_by_consensus.sh` checks three things: the rule is active
and states both windows, every bootstrap carries the paragraph, and the manual names the rule.
It fails when the rule or the manual section is reverted.
