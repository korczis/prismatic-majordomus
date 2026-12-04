---
schema: knowledge/v1
id: the-mesh-is-read-on-one-page
kind: knowledge
class: fact
title: "The whole mesh fits on one page drawn from what the mesh already publishes"
description: "When building or changing a view of every machine, runtime, session and claim, or when a machine's name, load or disk is needed without a new protocol."
status: verified
epistemics: observed
date: 2026-12-03
tags:
  - mesh
  - monitor
  - operators
provenance:
  origin: extracted
  derived_from:
    - file:apps/majordomus-cli/src/mesh/top/mod.rs
    - file:docs/MONITOR.md
relations:
  - type: relates_to
    target: file:.ai/repo/skills/mesh-monitor/SKILL.md
  - type: relates_to
    target: file:.ai/repo/knowledge/curated/a-dashboard-is-cheap-continuity-is-not.md
---

# The whole mesh fits on one page drawn from what the mesh already publishes

On 2026-12-03 a session built a page that shows every machine of the mesh, first as a
Python script and, from 2026-12-04, as `majordomus mesh top` (I4993), whose model is the
capability `mesh.overview`. It used no new endpoint and no new record. Five things made that possible, and a later
view can reuse them:

- **The installed release answers every mesh read.** `mesh peers`, `nodes`, `status`,
  `state` and `monitor` need no executable of the checkout's own generation. A view that calls
  the installed release keeps working while the checkout's build is stale.
- **A machine's name is derived, not configured.** `mesh nodes` gives each node's endpoints
  and the addresses its multicast arrived from. `tailscale status` maps those addresses
  (tailnet and the LAN address of a direct peer) to host names. Name only from that mapping:
  a view that records a node id where a name belongs keeps the id in its history for good.
- **A hub's load, memory and disk are already on the mesh.** A `host-*` session states
  them in its phase (`load L mem used/totalMiB free NG`). Batch-mode ssh is needed only for
  more precision, and a host whose key is not known must be left alone.
- **A transcript cannot be cleared.** In a chat, "one clean page" means a page sized to the
  calling terminal less the prompt and status lines. That terminal is found through the
  process's ancestors, because the program's own stdout is a pipe.
- **Two writers sample one history.** A full-screen watcher and a minute tick both append
  to it. A guard that skips a sample within 50 s of the last one keeps one row per minute.

The case that proved the Python version found one more trap: a version manager's `python3`
shim reads its pin from `HOME`, so a test that replaces `HOME` must call the interpreter by
its real path. The Rust port added one: a transcript colours a whole line, so only a line
one box wide may carry a `-` or `+` mark.
