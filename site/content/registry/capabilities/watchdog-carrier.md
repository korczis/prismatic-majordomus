+++
title = "watchdog.carrier"
description = "Records a release or landing carrier's state, the deadline it declares for that state, its process and its mesh session in this user's state directory, where watchdog.status reads it. Recording the state it is already in keeps the moment it entered it: a beat is not progress, so a carrier that repeats one state past its deadline reads overdue. `done` records its end."
weight = 227
slug = "watchdog-carrier"
[extra]
id = "watchdog.carrier"
source = "apps/majordomus-cli/src/capability/builtin/watchdog.rs"
+++
