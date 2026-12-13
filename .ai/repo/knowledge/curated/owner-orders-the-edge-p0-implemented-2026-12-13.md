---
schema: knowledge/v1
id: owner-orders-the-edge-p0-implemented-2026-12-13
kind: knowledge
class: fact
title: "Owner answer 2026-12-13: implement the edge review's P0 (I5177, I5178) rather than only map it"
description: "When a session weighs whether the public edge's authorization and exposure work is the owner's priority, or meets review 1 of MJ-TR-0257 pasted again"
status: verified
epistemics: decided
date: 2026-12-13
tags:
  - decision
  - edge
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/adrs/0257-the-gigalixir-edge-fronts-the-proton-origin.md
    - file:.ai/repo/project/issues/I5177.yaml
    - file:.ai/repo/project/issues/I5178.yaml
relations:
  - type: relates_to
    target: file:.ai/repo/project/issues/I5177.yaml
---

# Owner answer 2026-12-13: the edge review's P0 is implemented, not only mapped

Given to session d62449c3-8959-480e-b3f8-0fb38e64a9ac through AskUserQuestion on 2026-12-13,
shortly before 19:13Z. The owner had pasted review 1 of MJ-TR-0257 (`.ai/repo/papers/mj-tr-0257-review-1.md`)
ten times, unchanged.

- **Question, verbatim:** "Oponenturu MJ_TR_0256 jsi poslal podesáté beze změny. V návrhu je
  zapracovaná: PR #3653 (ADR 0257, jeden origin) a issue I5172–I5182, ale implementace zatím
  nezačala a všech 11 issue je otevřených. Co s ní mám udělat teď?"
- **Answer, verbatim:** "Implementovat P0 (doporučeno)". The option read: "Převezmu po dohodě s
  edge leadem (6867) issue I5177 (význam bearer tokenu na originu) a I5178 (exposure policy, kde
  bez rozhodnutí platí zákaz) jako jeden PR s testy přijímací matice. Lokální build blokuje málo
  místa na disku, proto poběží přes offload."

## What followed

- The question's premise was wrong. PR #3653 already carried an implementation of both issues,
  verified only on loopback. The session had read the issues' status and not the code.
- Reading that code found a P0 defect. An admitted edge request was dispatched as this machine
  (`with_remote(None)`), so the grant bound only the top-level target, and nested calls ran with
  local authority. A second defect was a shared cache scope that would hand one grant's answer to
  a narrower one.
- The edge lead agreed: this change lands the origin's authorization model, and #3653 keeps the
  edge process. I5178's exposure policy renders only into the edge process's files, so it stays
  with that process. See `docs/EDGE.md`, "How the origin decides a request the edge delivered".
