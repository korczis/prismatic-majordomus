+++
title = "devtask.implement"
description = "Take one issue as one request (I4003): a key that already started an execution for it answers that execution (`deduplicated`) and creates nothing; otherwise the issue's readiness as `devtask.issue` derives it (refused `not_ready` with the reason and the blockers), `intents.preflight` (refused `invalid_intent` with its refusal), whether the issue's exclusive mesh claim would be admitted now (refused `claim_conflict` naming each holder), the worker — the attached MCP peer that asked; with none, one execution of `devtask.run` is held `queued` under the key with a diagnostic saying why, no worktree is made and no claim taken, and the answer is `queued` — then `worktree.create` on `feature/<id>-<slug>` and `executions.start` of `devtask.run` for the issue under the key (default `implement-<issue>`), whose execution takes the issue's claim before it runs (I4004). A refusal creates nothing. Requests under one key are answered one at a time, so two sent at once are one execution. The answer is the standing, every step with what it found, the branch, the worktree, the worker and the execution with its links."
weight = 43
slug = "devtask-implement"
[extra]
id = "devtask.implement"
source = "apps/majordomus-cli/src/capability/builtin/devtask.rs"
+++
