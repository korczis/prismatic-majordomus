+++
title = "mesh.graph"
description = "The mesh as a picture a person reads at a glance (I4938): a header (machines, runtimes, live runtimes, active sessions, digest), the topology with the healthiest link from here to each machine and its round trip, who works where (machine → live runtime → active session with its worker, issue, open review and claims held; expired runtimes counted, not drawn) and the whole fold as bars (sessions and claims by standing, overlaps, open reviews, untaken handovers, runtimes per machine). `form=compact` is one line per machine and one for the fold, the form the entry banner and the session briefing show. `ascii=true` uses ASCII alone; `width` bounds every line. A peer's text never reaches the terminal as a control character. Drawn from the same fold `mesh.peers` and `mesh.state` answer, so equal digests draw equal pictures."
weight = 128
slug = "mesh-graph"
[extra]
id = "mesh.graph"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
