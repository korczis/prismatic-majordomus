+++
title = "A host over its declared pressure limits takes no new work, and a derive whose host stays over them yields"
description = "A host over its declared pressure limits takes no new work, and a derive whose host stays over them yields"
weight = 73
[extra]
kind = "rule"
slug = "project-a-pressured-host-takes-no-new-work-1"
identity = "project.a-pressured-host-takes-no-new-work@1"
status = "active"
source = ".ai/repo/rules/project/a-pressured-host-takes-no-new-work.v1.md"
+++
{% raw %}

## Rationale

On 2026-12-10 lundra (8 cores, 15 GB) ran at load 40-50 with swap at 14-15.5 of 17-18 GB
and about 14 processes blocked on IO. An offloaded derive was sent there anyway, because the
offload judged only free space and queue length. The same night a `cargo test` checked the
disk floor when it started and ran on while the disk fell from 34 to 25 GiB. A machine that
is saturated must stop taking work, and a check made only at the start of a run does not
guard it ([`lundra-saturated-2026-12-10`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/knowledge/curated/lundra-saturated-2026-12-10.md),
ADR 0253).

## Required behaviour

- A host's cores, 1-minute load, memory available, swap in use and the age of its held derive
  lock are measured in the same round trip as its free space and queue, on Linux and on
  macOS. A figure a host cannot give is never a breach.
- The limits `max_load_per_core`, `max_swap_used_pct`, `min_mem_available_mib` and
  `max_job_minutes`, and the watch's `watch_seconds` and `sustained`, are read from the
  declaration's `pressure:` block, with each host's own overrides and defaults for what is
  not declared.
- A host over any limit is `pressured`: it is never chosen, and its reason names each limit
  with its figure. A host named with `--host` is measured and refused the same way.
- When no host can take the derive, the refusal (exit 12) names every host and the limit it
  is at.
- After the queue wait and before the derive starts, the host is measured again. A host that
  went over a limit does not start the derive (exit 15).
- While the derive runs, the host is measured every `watch_seconds`. After `sustained`
  breaching looks in a row, the derive is stopped through the `offload stop` path as
  `pressure-guard`, and the offload exits 15 naming the host and the limit.
- `majordomus mesh doctor --pressure` fails while this machine is over a limit, naming each.
  `offload probe --format json` carries each host's `pressure` and `breaches`.

## Failure behaviour

- A declared limit that could never hold (a load limit of 0 or below, swap above 100 %, a
  watch, job budget or `sustained` of 0) is refused at validation, naming where it is
  declared.
- A stop the watch cannot make yet, because the run has not written its record, is tried
  again at the next breaching look.
- Nothing signals a process the offload did not start. A pressured host's own work is
  reported, never killed.

## Verification

- Unit tests in `offload/pressure.rs` cover the judge, the probe on this machine and on a
  stand-in `/proc`, and a reading that passes at admission and fails later, which yields only
  once the breach is sustained. Unit tests in `offload/host.rs` cover a pressured host
  skipped and named, a stalled lock, and the ordering. Unit tests in `offload/run.rs` cover
  the watch and the refusal naming every host. Unit tests in `offload/declaration.rs` cover
  the limits' validation, and `mesh/doctor.rs` covers the doctor's check.
- `apps/majordomus-cli/tests/offload.rs` drives the command end to end against fake hosts
  whose `/proc` the test writes. A pressured host is refused, every host pressured names each,
  `--host` is refused, and a derive whose host saturates while it runs yields with exit 15.
- `test/cases/5077` refuses a saturated fake host through `offload probe`. As a negative
  control, it shows that the same host with its limits lifted is chosen and that the case's
  own refusal check then fails. `test/cases/5078` proves `mesh doctor --pressure` against a
  calm, a saturated and a declared-limits machine.
{% endraw %}
