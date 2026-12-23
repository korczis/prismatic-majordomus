---
schema: knowledge/v1
id: owner-answers-2026-12-22-a-rescued-branch-is-deleted-and-mac-ci-1-takes-shards
kind: knowledge
class: fact
title: "Owner answers 2026-12-22 evening: a rescued abandoned branch that collides is deleted, and the starved shard queue goes to mac-ci-1, then to GitHub-hosted runners"
description: "When a pull request's collision gate names an abandoned branch whose head equals its rescue ref, or when jobs queue on the shards label with one runner carrying it, or a session asks where MJ_SHARD_RUNNER or MJ_PLAN_RUNNER points"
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
    - file:scripts/ci/collision-gate
    - file:docs/CI.md
relations:
  - type: relates_to
    target: file:scripts/ci/collision-gate
  - type: relates_to
    target: file:docs/CI.md
---

Two answers the owner gave through AskUserQuestion on 2026-12-22, in session
fb71a7df-c7a0-462d-a2f7-25121e2f259c.

## The I5077 collision of #3773 (about 21:05Z)

Question, verbatim: "PR #3773 (the blackboard top: I5125, I2985, I2999) will be refused by the
collision gate on one file, .ai/repo/project/issues/I5077.yaml. The other copy is on
feature/I5078-the-explorer-queries-every-dataset, the branch of #3490, which was closed on
12-18. That branch's head eb0e945 is identical to its rescue ref
refs/rescue/conflicting-20261218/…, so deleting the branch loses nothing. Our copy is newer: it
has the I5100 history and your word of 12-10. How do I clear the collision?"

The options were "Delete the branch (Recommended)", "Label collision:accepted" and "Reconcile
the copies". Answer: "Delete the branch (Recommended)".

Done at 22:02Z, after the head was read again and found equal to
`refs/rescue/conflicting-20261218/feature/I5078-the-explorer-queries-every-dataset`
(eb0e9450e86d).

## The shard queue (about 23:00Z)

Question, verbatim: "95 CI jobs are queued on the 'shards' label, and only one online runner
carries it: lundra-1. lundra-3 no longer has the label, perhaps removed by the disk guard.
lundra's load is 60. #3770's shard jobs have waited since 19:19 (3.5 h), so at this rate none
of the 5 open PRs lands tonight. mac-ci-1 and mac-ci-2 are idle. They are the amd64 colima
runners on this Mac (107 GiB free), labelled lundra and mac-trial but not shards. What should
I do?"

The options were "Add shards to mac-ci (Recommended)", "Back to hosted" and "Wait". Answer:
"Add shards to mac-ci (Recommended)".

Done at 23:00Z, on mac-ci-1 only. mac-ci-1 has 15 GB of memory, 2 GiB of /dev/shm and 38 GB
of free disk. mac-ci-2 has 8 GB, below the 10 GiB container that was out-of-memory killed on a
Rust build, so it did not get the label. The label is removed again if mac-ci-1 is
out-of-memory killed.

## Reversed at about 00:25Z on 2026-12-23

The `shards` label was taken off mac-ci-1 again. A peer session measured that Rust lanes fail
there because of the runner, not the code:

- In run 51157299083 (#3761), `rust (2)` ran on mac-ci-1 with at least 25 library tests
  failing. Under amd64 emulation, starting a program that does not exist succeeds and the
  child exits 127, where the start should fail.
- `tests/bench.rs` hung for 50 minutes at zero CPU.
- Browser shards also timed out there, as measured on 2026-12-18.

mac-ci-1 therefore takes no `shards` or Rust lanes until the emulation passes the Rust suite.
The owner was asked where the shard and Rust lanes run; the answer follows.

## The shards go to GitHub-hosted runners (2026-12-23, about 01:30Z)

The peer session claude-code-adddb228-3c41-4d9a-bf0d-ad14d7d64c0f asked through
AskUserQuestion. The owner answered between 02:27 and 02:32 CET, and the variable was set at
01:32:37Z. The answer is also in that checkout's `majordomus decision` log.

Question, verbatim: "PR #3772 se na lundře zasekne: runner lundra-1 je jediný s labelem shards
a čeká na něj asi 185 jobů z 9 běhů. Teď tam přes 47 minut běží jediný job, takže by fronta
trvala nejspíš dny. Runnery GitHubu se mezitím uvolnily, Rust joby na nich začaly během pár
minut. Kam mám testy (suite-shard, ui-shard a další) směrovat?"

The options were "Na GitHub (Recommended)", "Přidat lundra-3" and "Počkat na lundru".
Answer: "Na GitHub (Recommended)", described as: "MJ_SHARD_RUNNER nastavím na ubuntu-latest.
Až doběhnou rozběhnuté joby #3772, zruším jen jeho čekající testy a pustím je znovu, hotové
joby zůstanou. Cena: mění to tvé včerejší přesměrování na lundru a fronta na GitHubu se může
znovu natáhnout. Ostatní PR přejdou až při dalším běhu."

`MJ_SHARD_RUNNER` is `ubuntu-latest` from then on, which supersedes the 2026-12-22 17:58Z order
to route the shards back to lundra. A job queued before the change keeps the label `shards`;
only a new run or a rerun is routed by the new value.

## The plan job runs on the label lundra (2026-12-22, 22:53:52Z)

The same peer session asked twice through AskUserQuestion and set the variable at 22:54Z.

- At 20:41:36Z: "Přepnout na shards (Recommended)". It replaced lundra-1, because one busy
  runner would have held every pull request's first job.
- At 22:53:52Z, the answer in force: "Přepnout na lundra (Recommended)".

Question of the second, verbatim: "MJ_PLAN_RUNNER ukazuje na label shards, ten teď ale nese už
jen lundra-1. U PR, které tuhle proměnnou čtou (teď #3768 a #3715, po jejich sloučení všechny),
by tak úvodní job plan zase čekal za dlouhými testy. Label lundra nesou čtyři runnery:
lundra-1, lundra-3 a oba na Macu. Mám proměnnou přepnout na lundra?"

The option not chosen was "Nechat shards". The chosen one was described as: "Job plan vezme
první volný ze čtyř runnerů. Cena: může běžet i na tomto Macu a sdílí frontu se závěrečným
jobem ci." So for `plan` and the closing `ci` job, the owner accepted that the label `lundra`
also matches mac-ci-1 and mac-ci-2.
