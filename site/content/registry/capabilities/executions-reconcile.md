+++
title = "executions.reconcile"
description = "The one way out of `unknown_outcome` (I4885): read what the run left behind and say what was found, never run it again. For a `devtask.run` the evidence is its kept events (its validation and push steps), the commit `origin` holds on its branch (`git ls-remote`) and any delivery of it held here; each finding is said on the execution as an `execution.diagnostic` `reconciled`, and when they decide it the execution ends `succeeded` (origin holds its branch and its push or validation was kept passing; a delivery then opens it like any other run's) or `failed` (`validation_failed`, or `not_delivered` when origin holds no such branch and no push was kept). Evidence that decides nothing leaves it of unknown outcome with the findings said. Refused `not_unknown` for an execution whose outcome is known, and `no_evidence` for a capability that names no evidence. Changes this process's memory and its journal only."
weight = 80
slug = "executions-reconcile"
[extra]
id = "executions.reconcile"
source = "apps/majordomus-cli/src/capability/builtin/executions.rs"
+++
