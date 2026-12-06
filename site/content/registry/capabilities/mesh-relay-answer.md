+++
title = "mesh.relay.answer"
description = "The polling runtime's reply to a relayed frame — its signed welcome or sync answer, or its refusal — signed under the relay's answer domain and handed to the sender waiting on it (I3189). Refused when the key is unlisted, the signature or clock does not hold, the reply exceeds the link bound or the relay's budget, or the relay waits on no such frame for that runtime. Changes this process's relay only."
weight = 143
slug = "mesh-relay-answer"
[extra]
id = "mesh.relay.answer"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
