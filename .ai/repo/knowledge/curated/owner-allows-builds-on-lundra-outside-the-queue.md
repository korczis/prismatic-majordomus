---
schema: knowledge/v1
id: owner-allows-builds-on-lundra-outside-the-queue
kind: knowledge
class: fact
title: "Owner answer 2026-12-08: a session may build its own branches on lundra outside the offload queue, while the queue is empty, each build in a directory of its own that is removed afterwards"
description: "When a branch cannot be committed because no executable of its tree can be built under the rules: the Mac below its build floor, and the offload removing the build it made"
status: verified
epistemics: decided
date: 2026-12-08
tags:
  - decision
  - disk
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/rules/project/a-derive-offload-waits-its-turn.v1.md
relations:
  - type: relates_to
    target: file:.ai/repo/rules/project/a-derive-offload-waits-its-turn.v1.md
---

# Owner answer 2026-12-08: builds on lundra outside the offload queue, for one session

The answer was given to session 4e9a5457-0663-4212-a3b2-02c0b1187ea2 through AskUserQuestion
on 2026-12-08 at about 14:30 CET (13:30Z). It is an exception for that session, not a change
of rule `project.a-derive-offload-waits-its-turn`.

## What was blocked

A branch is committed only through the pre-commit hook, which needs an executable built from
the branch's own tree (ADR 0224). On 2026-12-08 the Mac had 12-15 GiB free, under the 35 GiB
build floor of rule `project.the-cooperation-model-is-the-owners-word`. On lundra the rule
`project.a-derive-offload-waits-its-turn` forbids a build started outside the offload queue,
and the offload removes its private build directory when the derive ends, so no executable of
the branch survives it. I5107 was derived, tested and staged, and could not be committed; PR
#3511 and other branches meet the same wall.

## The question and the answer

The question was asked in Czech; it is quoted in ASCII letters, with an English gloss.

- **Question, verbatim:** "Hub na Gigalixiru dnes kazdemu vyda stav mesh a pracovni stav
  (seznamy uloh, pracovniku, predani), i kdyz prime adresy spravne odmita. Oprava (I5107) je
  hotova, ma testy (4/4, s vypnutou kontrolou 3/4 selzou) a je pripravena ke commitu. Commit ale
  potrebuje spustitelny soubor sestaveny z teto vetve a neni kde ho povolene sestavit: Mac ma
  12-15 GiB volnych (hranice je 35), na lundre pravidlo zakazuje build mimo frontu a fronta build
  po sobe smaze. Stejne narazi #3511 a dalsi vetve Majordomu. Jak to mam odblokovat?"
- **Gloss:** The hosted hub hands the mesh's state and the working state (task, worker and
  handover lists) to anyone today, although it correctly refuses the direct routes. The fix
  (I5107) is done and tested (4/4; with the check switched off 3 of 4 fail) and ready to commit.
  The commit needs an executable built from this branch, and there is nowhere it may be built:
  the Mac has 12-15 GiB free (the floor is 35), on lundra the rule forbids a build outside the
  queue, and the queue deletes its build afterwards. #3511 and other Majordomus branches hit the
  same wall. How should I unblock it?
- **Answer, verbatim:** "Vyjimka na lundre (Recommended)" ("An exception on lundra").

## The scope and the limits of the exception

- Only this session's branches may be built on lundra outside the offload queue.
- Only while the offload queue is empty (`/tmp/offload-queue` holds no ticket) and no other
  cargo runs: one heavy build at a time.
- Each build uses a build directory of its own (`CARGO_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR`
  under `~/.cache`), and the directory is removed when the build's use is over.
- The rule stays as it is for every other session and every other build; a derive still goes
  through `majordomus offload derive`.
