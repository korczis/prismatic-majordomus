+++
title = "mesh.claim"
description = "Claim repository paths for a session. An exclusive claim that meets a live exclusive claim of another session — on this runtime or any runtime this one has heard — is refused as `claim_conflict` with the claims it meets; an advisory claim is recorded and its overlaps reported. A claim lives while its session is open and its runtime beats: a crashed holder's claim expires everywhere on its own; and an exclusive claim of a session that beats is suspended — refusing nobody — while its holder makes no progress within its ttl. An exclusive claim is admitted under a fencing `epoch`, one above every claim known over its scope, and the higher epoch holds: a holder another session was admitted over reads superseded and never holds that claim again. Writes this runtime's journal only."
weight = 122
slug = "mesh-claim"
[extra]
id = "mesh.claim"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
