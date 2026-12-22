+++
title = "intents.criterion"
description = "Add one satisfaction criterion to an existing intent. Its text determines its id. The verification name must be declared in the default profile's `verification.commands`. This operation records the reference without running the command. An unknown intent, duplicate criterion id or unresolved verification leaves the record unchanged. The answer names the intent, criterion, verification and file."
weight = 102
slug = "intents-criterion"
[extra]
id = "intents.criterion"
source = "apps/majordomus-cli/src/capability/builtin/intents.rs"
+++
