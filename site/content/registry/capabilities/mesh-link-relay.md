+++
title = "mesh.link.relay"
description = "What a trusted runtime of this repository posts to follow one execution this runtime holds, for a person watching it on another computer through that runtime (I4884, ADR 0244): a request signed by the requesting node's key under its own domain, naming its card, the runtime it asks, the execution and the last sequence it holds. Admitted only when the card is well-formed, the signature is its key's, the timestamp is within the skew, the request is addressed to this runtime, the repository is this one, the key is trusted here and a slot is free among the 8 relays one run admits; the first check that fails decides the refusal, by the link protocol's typed codes, counted and listed with the other refused link messages. Answered, signed, with the execution's snapshot and its events after the cursor, read from the same store and through the same replay as this node's own live channel, held open up to 3 s when there is none yet. It reads: nothing in it starts, cancels or confirms anything, and the only state it changes is the relay's slot."
weight = 135
slug = "mesh-link-relay"
[extra]
id = "mesh.link.relay"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
