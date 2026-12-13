---
schema: knowledge/v1
id: a-loaded-derive-host-times-out-just-dump
kind: knowledge
class: lesson
title: "An offload derive on a loaded host fails in stage C because `just --dump` exceeds its 2-second bound"
description: "When an offload derive fails with `generate editors: the justfile exists and just --dump could not describe it` although `just --dump` works by hand on that host"
status: verified
epistemics: inferred
date: 2026-12-13
tags:
  - derive
  - offload
  - lundra
  - i5189
provenance:
  origin: extracted
  derived_from:
    - file:apps/majordomus-cli/src/environment/workflows.rs
    - file:apps/majordomus-cli/src/editors/mod.rs
relations:
  - type: relates_to
    target: file:.ai/repo/offload/derive.yaml
---

# An offload derive on a loaded host fails in stage C because `just --dump` exceeds its bound

## What happened

On 2026-12-13 an offload derive of `feature/edge-proton-public-face` ran on lundra
(`majordomus offload derive .`, run `dae82a60a0`, executable 1.5.0 at `3332d7b`). The host's load
average was about 35 throughout, and 76 when the failure was examined, with 300 to 635 sessions
logged in. The derive ran for about an hour: the Rust build was cold, and stage B took 857 s.
Then it failed in stage C (`majordomus generate`, the site dataset and the benchmark matrix):

```
majordomus: generate editors: the justfile exists and `just --dump` could not describe it, so
the task list cannot be derived here; install `just` (every CI job that builds the crate has
it, through .github/actions/setup-rust) and run `just --dump` to see why it refuses
majordomus: offload derive: the derive failed on lundra; its worktree is kept there
```

`just` was installed. Run by hand in the kept worktree (`~/dev/prismatic-majordomus-wt/offload-dae82a60a0`),
both copies on lundra's PATH (`~/.cargo/bin/just` 1.59.0 and `~/.local/bin/just` 1.54.0)
exited 0 for `just --dump --dump-format json`. So the failure depends on the runner's
environment, not on the justfile or on a missing tool.

## Why (inferred, not yet reproduced)

`environment::workflows::run` runs `just --justfile <root>/justfile --dump --dump-format json`
under `probe::bounded_output` with `TIMEOUT = 2 s`. If it times out it answers `None`, and
`editors::tracked_workflows` turns that `None` into exactly this diagnostic. At load 76 the
first, cold run on lundra took 1.39 s and the warm runs took 0.00 s. During stage C of a derive
that was also compiling the crate, the cold run can pass 2 s. The message then blames a missing
or refusing `just`, while the real cause is a probe bound made for an idle laptop. A `just`
version or PATH difference is the other candidate. Neither is excluded until the probe reports
which of the three it met: a timeout, a non-zero exit, or a missing executable.

## What to do

- On this failure, read the host's load before you reinstall anything. A re-run on a quieter
  declared host is the workaround.
- The fix belongs in the probe. The diagnostic should say "timed out after 2 s", "exited N" or
  "not found", and the bound for a derive host's batch run should not be the bound for an
  interactive probe.
  Issue I5189 carries the fix, and it lands on its own, outside the edge work that found it.
