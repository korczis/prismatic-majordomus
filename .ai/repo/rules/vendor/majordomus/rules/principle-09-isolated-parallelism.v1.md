---
id: majordomus.isolated-parallelism
version: 1
kind: rule
title: Parallel work requires isolation
description: Do not start a second task in a checkout that already has one; overlapping claims across worktrees are reported.
statement: Keep one active task per checkout, and treat a scope claimed by another worktree as a boundary to report, not to cross.
status: active
class: advisory
depends_on: []
tags: [principle]
---

# Rationale

Parallelism without isolation is how two patches for the same change came to exist dozens of times over. One task per checkout and visible overlap are the cheapest isolation there is.

# Required behaviour

Keep one active task per checkout, and treat a scope claimed by another worktree as a boundary to report, not to cross.

Machines are shared scope too. Before a runner label, an offload or a fan-out routes work to a host, read that host's load, memory pressure, free disk and co-tenants (other runners, other sessions' builds), and read them again while the work runs. A host that passed at start can fall under its floor midway. A queued job keeps the label it was queued with, so changing a routing applies only to runs started after the change.

Before a fan-out, land the piece every lane shares, together with a written contract: the request verbatim, the interface, and who owns which file. Split any file every lane would append to into one file per lane. Before a fan-out over several repositories, leave out any repository where another session holds an active task, and probe push access to each one. A stopped worker is checked after its last write, not at its report.

# Failure behaviour

Nothing decides this rule directly, so a violation is reported by nobody; it is the rules that depend on it that decide what a machine can decide and stop or warn accordingly.

# Verification

The enforced rules whose `depends_on` names this one carry the validators, the tests and the CI wiring. `majordomus doctrine list` shows them.
