+++
title = "machine.slot.status"
description = "The slot directory as it stands: the limits and where they are declared, the free space on the volume measured and the load, every holder by slot with its pid, purpose, age, whether its owner is a typed record or a script's line, and whether it is alive, unverified, dead, stale (another host's, past its heartbeat) or ownerless, with the reason (a pid that runs with another start time is a reused pid, and dead), and every waiter with how long it has waited and what it waits on (`machine.slot: 5 of 5 held`) — the progress a waiting session reports. Reads only: a dead holder is reported here and reclaimed by the next acquisition."
weight = 117
slug = "machine-slot-status"
[extra]
id = "machine.slot.status"
source = "apps/majordomus-cli/src/capability/builtin/machine_slot.rs"
+++
