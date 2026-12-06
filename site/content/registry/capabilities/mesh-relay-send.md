+++
title = "mesh.relay.send"
description = "A dialer's link message — a hello or a sync round — for a runtime that polls this node's relay, waited on until that runtime replies (I3189). Admitted only from a key the declaration's trust.allow lists, proved by the message's own end-to-end signature; refused, typed, when malformed, mis-signed, from an unlisted key, for a runtime with no mailbox here, past a bound (the bound named, with a time to retry), or unanswered within the wait. The reply is the answerer's, carried unopened: the relay signs nothing and can forge nothing. Changes this process's relay only."
weight = 145
slug = "mesh-relay-send"
[extra]
id = "mesh.relay.send"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
