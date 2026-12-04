+++
title = "watchdog.act"
description = "Reads as watchdog.status does, then acts: reruns the failed jobs of a trunk check run whose first attempt failed, once (GitHub's attempt counter and this machine's ledger both bound it; a release or deploy run is never rerun), and escalates every overdue, orphaned or failed finding not escalated before in the same state — one comment on the open issue labelled `watchdog` (opened when there is none) with a marker per finding, the `stalled` label on that issue while anything is stalled and off it once nothing is, and a review request into the mesh when this process holds it. `dry_run` says what it would do and does nothing."
weight = 226
slug = "watchdog-act"
[extra]
id = "watchdog.act"
source = "apps/majordomus-cli/src/capability/builtin/watchdog.rs"
+++
