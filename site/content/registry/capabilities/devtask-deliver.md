+++
title = "devtask.deliver"
description = "The delivery a page offers once a `devtask.run` succeeded with its branch pushed (I4881; ADR 0225 decision 6, done is not delivered): one draft pull request of that branch on the repository's forge, into `base` (the forge's default branch when absent), naming the issue and the validation the run recorded as evidence. The forge is this node's: `MAJORDOMUS_FORGE_API` (GitHub's API when unset), `MAJORDOMUS_FORGE_REPOSITORY` or `origin`'s owner/name, and the credential from `MAJORDOMUS_FORGE_TOKEN`, `GH_TOKEN` or `GITHUB_TOKEN`, which appears in no input, event or answer. Refused `not_delivered` for a run that did not push, `no_credential` without a credential, and with the forge's status when it does not answer 201. Nothing is merged. Reachable only through `executions.start`."
weight = 43
slug = "devtask-deliver"
[extra]
id = "devtask.deliver"
source = "apps/majordomus-cli/src/capability/builtin/devtask.rs"
+++
