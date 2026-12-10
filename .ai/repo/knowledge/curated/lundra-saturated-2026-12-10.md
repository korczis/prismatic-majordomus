---
schema: knowledge/v1
id: lundra-saturated-2026-12-10
kind: knowledge
class: lesson
title: "A host was chosen by its free space and queue while it was saturated, and a run checked only at its start ran past the floor"
description: "When choosing a machine for a build, a derive or a test, or when a machine stops answering promptly."
status: verified
epistemics: observed
date: 2026-12-10
tags:
  - offload
  - machine
  - mesh
provenance:
  origin: extracted
  derived_from:
    - issue:I5134
relations:
  - type: documents
    target: file:.ai/repo/adrs/0253-a-pressured-host-takes-no-new-work-and-a-running-derive-yields.md
  - type: documents
    target: file:.ai/repo/rules/project/a-pressured-host-takes-no-new-work.v1.md
---

# lundra saturated, 2026-12-10

## What was measured

Around 02:00 local on 2026-12-10, `uptime`, `free`, `vmstat` and `ps` on lundra (x86_64
Linux, 8 cores, 15 GB RAM) showed:

- load 40-50, with a run queue of 24-31, CPU 85-88 % user, 12-15 % system and 0 % idle;
- RAM 13-15 of 15 GB in use, and swap 14-15.5 of 17-18 GB;
- about 14 processes in `D` state (blocked on IO);
- a vitest in `algoglyph-wt/feature/algorithm-folders` running for 63 minutes, a second
  vitest under `~/build`, the algoglyph runner and runners lundra-1 and lundra-3, a 7-day-old
  `beam.smp` at 44 % CPU, and the `rustc` of session I5130's offloaded derive.

That derive went to lundra because `majordomus offload` chose a host by two facts only:
its free-space minimum and its queue length. lundra's queue was short. Nothing watched the
host: the mesh monitor displayed its load, and nothing acted on it. The disk-guard that would
have watched the build host was never applied. It is installed only by `mesh build-cache
provision --apply`, which also starts lundra-2, and the owner keeps lundra-2 down.

The same night, on this Mac, a peer session's `cargo test` checked the 45 GiB floor when it
started and then ran for 15 minutes while free space fell from 34 to 25 GiB. The check
passed at admission, and nothing looked again.

No process on lundra was touched: the owner had not answered whether one may be.

## The lesson

1. **Free space and queue length do not tell whether a host can take work.** Load per core,
   swap in use, memory available and the age of the job holding the host have to be judged
   as well, against declared limits.
2. **A check made only at admission does not guard a run.** Pressure is measured again before
   the work starts and throughout the run. A run whose host stays over a limit yields instead
   of running on.
3. **A refusal names every host and the limit it is at,** so the session waits knowingly
   instead of piling onto a saturated machine.
4. **A pressured host's own work is reported, never killed** by a session that did not start
   it.

The decision is ADR 0253, the blocking rule is `project.a-pressured-host-takes-no-new-work`,
and the issue is I5134. `majordomus mesh doctor --pressure` and `majordomus offload probe`
report a machine over its limits.
