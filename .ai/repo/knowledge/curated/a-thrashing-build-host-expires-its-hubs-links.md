---
schema: knowledge/v1
id: a-thrashing-build-host-expires-its-hubs-links
kind: knowledge
class: lesson
title: "A hub on a build host that thrashes misses its exchange window: links expire and are re-accepted, which reads as mesh flapping"
description: "When a mesh link to a hub flaps while that host builds."
status: verified
epistemics: observed
date: 2026-11-29
tags:
  - mesh
  - hub
  - build-host
provenance:
  origin: extracted
  derived_from:
    - issue:I2722
    - file:docs/MESH.md
relations:
  - type: documents
    target: file:docs/MESH.md
  - type: relates_to
    target: file:.ai/repo/project/issues/I2722.yaml
---

# A hub on a build host that thrashes misses its exchange window: links expire and are re-accepted, which reads as mesh flapping

On 2026-11-29 a peer reported its link to the cluster's Linux build host flapping between two
and one links, with 1.4.0 at both ends. The hub had never restarted (`NRestarts=0`), but its
journal lagged its own log timestamps by 60-90 s. The host ran four `majordomus_cli` rustc
processes against its gate of at most one other: load 75, swap 17.9 of 18.3 GB, memory pressure
(`/proc/pressure/memory`, full) at 87 %. The links logged "mesh link expired: no exchange within
the expiry" and were re-accepted seconds later. Stopping one build (by its exact pid) took
available memory from 0.9 to 8.8 GB, and the expiries stopped. A second episode the same morning
had memory pressure near 2 % but I/O pressure (full) at 77 % during two train pushes: one expiry,
re-accepted within 10 s.

The hub is an ordinary user process; when its host thrashes it misses the exchange window, and
the far end sees an expiry. Three runtimes of one machine id are three hubs of three
repositories, not a conflict.

When a link flaps, read the host's memory and I/O pressure, its load and its rustc count before
suspecting the mesh (`docs/MESH.md`, Troubleshooting). The product follow-up belongs to the hub's
service units (I2722, rendered by `mesh hub install`): a systemd user unit with
a raised `CPUWeight=` and a `MemoryLow=` reserve, and a launchd job with
`ProcessType=Interactive` instead of `Background`. On that host the user manager delegates only
the cpu, memory and pids controllers, so `IOWeight=` in a user unit does nothing, and builds
started over ssh run in session scopes outside `app.slice`, where a unit's `CPUWeight=` does not
compete with them; the machine half (delegation, where builds run) is the host's, not the
product's.
