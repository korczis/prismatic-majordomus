---
schema: knowledge/v1
id: owner-answers-2026-12-25-the-i5077-collision-of-train-bc-is-accepted
kind: knowledge
class: fact
title: "Owner answer 2026-12-25: the I5077 collision of train BC is accepted, the newer record wins and the parked branch stays"
description: "When a session revives the parked branch of closed pull request 3490, meets two versions of the issue record I5077, or asks who accepted the collision of integration/train-20261224-bc"
status: verified
epistemics: decided
date: 2026-12-25
tags:
  - decision
  - ci
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:scripts/ci/collision-gate
    - file:.ai/repo/project/issues/I5077.yaml
relations:
  - type: relates_to
    target: file:scripts/ci/collision-gate
  - type: relates_to
    target: file:.ai/repo/project/issues/I5077.yaml
---

# Owner answer 2026-12-25: the I5077 collision of train BC is accepted, the newer record wins and the parked branch stays

The push of `integration/train-20261224-bc` was refused because the issue record I5077 differs in
a local branch, `feature/I5078-the-explorer-queries-every-dataset`. That branch belongs to pull
request 3490, which the owner had closed on 2026-12-17 while keeping the branch. Only a person may
accept a collision.

The owner accepted this one:

- The train's I5077, of 2026-12-23, is the record that counts. The branch holds the one of
  2026-12-08.
- The train is pushed from a clean clone that has only the branches on GitHub, with every hook on.
- The parked branch stays. Whoever revives it merges its version of I5077 into the trunk's.

The answer covers this collision and no other.

# Evidence

- Asker: session 0787745d-5af3-4da9-9735-6a60b6d2249d, through AskUserQuestion. Asked
  2026-12-25T00:32:55Z, answered 2026-12-25T00:58:19Z.
- Question, verbatim:

```text
Push vlaku se všemi opravami (Majordomus, větev integration/train-20261224-bc) blokuje kontrola kolizí. Záznam I5077 má jiný obsah v lokální větvi feature/I5078-the-explorer-queries-every-dataset z PR #3490, který jsi 17. 12. nechal zavřít a větev ponechat. Vlak nese novější verzi z 23. 12., větev starší z 8. 12. Kolizi smí přijmout jen člověk. Jak ji vyřešit?
```

- Answer, verbatim: "Přijmout kolizi (Recommended)", described as "Platí novější I5077 z vlaku.
  Pushnu z čistého klonu, který má jen větve z GitHubu, se všemi hooky. Odložená větev zůstane.
  Cena: až ji někdo oživí, bude muset svou verzi I5077 sloučit."
- The options not taken, verbatim: "Smazat lokální větev" and "Vyjmout I5077 z vlaku".
