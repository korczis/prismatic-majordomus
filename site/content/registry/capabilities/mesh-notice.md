+++
title = "mesh.notice"
description = "Publish one notice of what a session did and to what — a worktree cleanup run, a disk prune run with its bytes — signed and replicated to every linked runtime, and shown by mesh.state with kind notices and by the monitor. It decides nothing and is no part of the folded state or its digest. A session publishes at most one a minute, and a notice stays in the journal for its stream's life: one per run, not one per item. Writes this runtime's journal only."
weight = 139
slug = "mesh-notice"
[extra]
id = "mesh.notice"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
