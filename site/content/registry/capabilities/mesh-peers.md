+++
title = "mesh.peers"
description = "Machine → runtime → session → claim: every runtime this one is linked to or has heard through the journal, grouped by machine, local first; each runtime with its liveness, the milliseconds since its beat rose, its link and its newest live claim. The default `summary` view lists only the active sessions, each with its live claims counted and its intent cut; `view=full` lists every session with every claim. `session` and `runtime` narrow either, the machines listed with the sessions; a `runtime` naming no runtime or machine is refused with the machines known here, and a narrowed answer says in `filter` what it kept. Remote and local runtimes share one shape, and the whole fold's digest closes the answer: equal digests, equal state."
weight = 135
slug = "mesh-peers"
[extra]
id = "mesh.peers"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
