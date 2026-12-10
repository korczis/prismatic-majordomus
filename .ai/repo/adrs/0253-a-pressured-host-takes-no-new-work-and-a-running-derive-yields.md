---
schema: adr/v1
id: adr-0253
kind: adr
title: "A pressured host takes no new work, and a derive whose host stays over its limits yields"
status: proposed
date: 2026-12-10
tags:
  - offload
  - mesh
  - machine
related:
  - file:.ai/repo/project/issues/I5134.yaml
  - file:.ai/repo/rules/project/a-pressured-host-takes-no-new-work.v1.md
  - file:.ai/repo/rules/project/a-derive-offload-waits-its-turn.v1.md
  - file:.ai/repo/knowledge/curated/lundra-saturated-2026-12-10.md
  - file:.ai/repo/offload/derive.yaml
provenance:
  origin: authored
  derived_from:
    - file:.ai/repo/knowledge/curated/lundra-saturated-2026-12-10.md
    - file:.ai/repo/project/issues/I5134.yaml
---

# 253. A pressured host takes no new work, and a derive whose host stays over its limits yields

## Context

`majordomus offload derive` chose a host by two facts: whether it had its free-space minimum
free, and how many derives were running or waiting there. On 2026-12-10 lundra (8 cores,
15 GB) ran at load 40-50 with swap at 14-15.5 of 17-18 GB and about 14 processes blocked on
IO. Its queue was short, so it was chosen, and session I5130's derive was sent into it. The
same night a peer's `cargo test` on this Mac checked the disk floor when it started and ran
on for 15 minutes while free space fell from 34 to 25 GiB. A check made only at admission
does not guard a run. The measured incident is in
`.ai/repo/knowledge/curated/lundra-saturated-2026-12-10.md`.

The build host's own disk-guard exists (`mesh/cache_provision.rs`). It is installed only by
`mesh build-cache provision --apply`, and that command also starts lundra-2, which the owner
keeps down, so it was never applied.

## Decision

1. **What is measured.** In the same round trip that reads a host's free space and queue,
   one POSIX shell probe (`offload::pressure::PROBE`) prints its online cores, its 1-minute
   load, its memory available, its swap total and used, and the age of a held derive lock.
   - On Linux these come from `/proc/cpuinfo`, `/proc/loadavg` and `/proc/meminfo`
     (`MemAvailable`, `SwapTotal`, `SwapFree`).
   - On macOS they come from `sysctl hw.ncpu`, `vm.loadavg` and `vm.swapusage`, and from
     `vm_stat`, where free, inactive and purgeable pages count as available.
   - A figure a host cannot give is left out. A missing figure is never a breach.

2. **The limits are declared policy.** They live in `pressure:` in
   `.ai/repo/offload/derive.yaml`, and a host may override them in its own `pressure:` block.
   Every limit has a default, so a declaration that names none still guards:

   | limit | default | breached when |
   |---|---|---|
   | `max_load_per_core` | 3.0 | the 1-minute load divided by the cores is above it |
   | `max_swap_used_pct` | 80 | the share of swap in use is above it |
   | `min_mem_available_mib` | 512 | the memory available is below it |
   | `max_job_minutes` | 120 | a derive has held the host's lock longer |
   | `watch_seconds` | 60 | (how often a running derive's host is looked at) |
   | `sustained` | 3 | (how many breaching looks in a row make it yield) |

   The free-space minimum stays `min_free_gib`. This repository declares 35, the owner's
   floor for a build or a derive. A limit that could never hold, such as a load limit of 0,
   swap above 100 % or a watch of 0 seconds, is refused at validation, naming where it is
   declared.

3. **Admission.** A host over any limit is `pressured`. It is never chosen, and its reason
   names each limit with its figure, for example "load 50.3 on 8 cores is 6.3 per core,
   over 3.0; swap 86% used (15500 of 17900 MiB), over 80%".
   - Of the hosts under every limit, the one with the fewest derives running or waiting is
     chosen, then the one with the lowest load per core, then the one declared first.
   - When no host can take the derive, the refusal names every host and the limit it is at.
     It exits **12**, the offload's existing "no host could take it" code. It is not 10,
     which already means "the derive failed".
   - A host named with `--host` is measured too and is refused the same way.

4. **The last look.** After the queue wait, once the lock is held and before the derive
   starts, the host is measured again. If it went over a limit while this derive waited, the
   derive does not start, and the offload exits **15** naming the limit. The lock is released
   as on every other exit.

5. **The watch.** While the derive runs, the client looks at the host every `watch_seconds`.
   - Its judge is the same one admission uses, without the lock's age: the running derive
     holds the lock, and its budget is the admission limit.
   - A look within the limits resets the count. A look that could not be taken counts as
     neither a pass nor a breach.
   - After `sustained` breaching looks in a row, the watch stops the derive through the
     existing `offload stop` path, under the session name `pressure-guard`. That path TERMs,
     then KILLs, the run's own process group and nothing else.
   - The offload then exits **15**, "the derive yielded on <host>", naming the limit and
     keeping the host's worktree. A reading that passed at admission and fails later is
     therefore seen and acted on.

6. **Reporting, never killing.**
   - `majordomus mesh doctor --pressure` measures this machine against the declaration's
     limits, or the defaults when it declares none. It fails while the machine is over one,
     naming each limit.
   - `majordomus offload probe --format json` carries each host's `pressure` and `breaches`.
     The mesh monitor's machines panel reads that field.
   - Nothing in this decision signals a process it did not start. A pressured host's own
     work is reported and left alone.

7. **The disk-guard is decoupled from lundra-2.** Installing a build host's disk-guard and
   observer must not require starting another runner. The follow-up gives
   `mesh build-cache provision` a guard-only apply (a separate issue), so the guard can be
   installed on lundra while lundra-2 stays down.

## Alternatives considered

- **A sampler inside the host's derive script.** It would need a second copy of the judge in
  shell, with its own thresholds and words. One judge in Rust, fed by one shell probe, serves
  admission, the last look, the watch and the doctor.
- **Yield at the first breaching look.** A compile spike would stop a healthy derive.
  `sustained` (3 looks a minute apart by default) separates a spike from saturation.
- **Kill the processes that saturate a host.** They belong to other sessions, and the owner
  has not allowed it. The offload stops only its own run.
- **Fold this into I4876.** That issue is about the mesh journal's capacity quotas
  (`Journal::ingest` refusing events per node), not a machine's load. The two are related
  and stay separate.

## Consequences

- An offloaded derive no longer lands on a saturated host. When every host is saturated, the
  session is told which host is at which limit and can wait, instead of joining the pile.
- A derive can now end with exit 15. Its worktree is kept on the host, and running it again
  is the remedy.
- A host whose load is legitimately high for its cores, such as a CI runner pool, is given
  its own `pressure` override in the declaration, never a looser default for everyone.
- The probe runs on every queue poll as well, adding a few milliseconds of `awk` per poll.
- The rule `project.a-pressured-host-takes-no-new-work` makes this blocking. Its cases fail
  when the limits are lifted.
