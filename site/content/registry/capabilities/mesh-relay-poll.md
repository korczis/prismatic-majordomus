+++
title = "mesh.relay.poll"
description = "A runtime nobody can dial asks this node's relay for the frames waiting for it, signed under the relay's poll domain with a fresh timestamp and a single-use nonce, and is answered with them or after a bounded wait with none (I3189). Opens the runtime's mailbox on its first poll within the relay's bounds — a runtime that says it cannot be dialed is served before one that can — and refuses an unlisted key, a bad signature, a stale clock or a replayed nonce. Changes this process's relay only."
weight = 144
slug = "mesh-relay-poll"
[extra]
id = "mesh.relay.poll"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
