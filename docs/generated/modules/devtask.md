<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `devtask` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.4.0 -->
# Module `devtask` — Executable development scopes

An issue and a milestone read as work to be done rather than as metadata: what a person authored, where the plan graph puts it, what happened to it locally, where its external projection stands, and whether a worker may start it — with the origin of every value on the value. Nothing here is a second project model: the records are the canonical ones, the status and the graph are `plan`'s, the branches and commits are `trace`'s, the readiness vocabulary refines three canonical statuses without replacing any, and the projection onto GitHub stays `scripts/github-sync`'s. The two readers write nothing, which is what makes a user-authored GitHub value safe from them; `devtask.implement` writes only through the capabilities it composes (`worktree.create`, `executions.start`), and `devtask.run` is the run it starts.

Stability: behaviorally_verified. Capabilities: 6.

## `devtask.deliver` — Open the pull request of a run's pushed branch

The delivery a page offers once a `devtask.run` succeeded with its branch pushed (I4881; ADR 0225 decision 6, done is not delivered): one draft pull request of that branch on the repository's forge, into `base` (the forge's default branch when absent), naming the issue and the validation the run recorded as evidence. The forge is this node's: `MAJORDOMUS_FORGE_API` (GitHub's API when unset), `MAJORDOMUS_FORGE_REPOSITORY` or `origin`'s owner/name, and the credential from `MAJORDOMUS_FORGE_TOKEN`, `GH_TOKEN` or `GITHUB_TOKEN`, which appears in no input, event or answer. Refused `not_delivered` for a run that did not push, `no_credential` without a credential, and with the forge's status when it does not answer 201. Nothing is merged. Reachable only through `executions.start`.

| | |
|---|---|
| kind | command |
| stability | experimental |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::devtask |
| tags | devtask, issue, executions, forge, delivery |

| input | type | required | description |
|---|---|---|---|
| `execution` | string | yes | The `devtask.run` execution that succeeded with its branch pushed. |
| `base` | string or null | no | The branch the pull request asks to merge into; the forge's default branch as the
repository's `origin/HEAD` names it when absent, else `master`. |

Output: `PullRequestDelivery`.

## `devtask.implement` — Implement an issue: readiness, preflight, claim, worktree and one run

Take one issue as one request (I4003): a key that already started an execution for it answers that execution (`deduplicated`) and creates nothing; otherwise the issue's readiness as `devtask.issue` derives it (refused `not_ready` with the reason and the blockers), `intents.preflight` (refused `invalid_intent` with its refusal), whether the issue's exclusive mesh claim would be admitted now (refused `claim_conflict` naming each holder), the worker — the attached MCP peer that asked; with none, one execution of `devtask.run` is held `queued` under the key with a diagnostic saying why, no worktree is made and no claim taken, and the answer is `queued` — then `worktree.create` on `feature/<id>-<slug>` and `executions.start` of `devtask.run` for the issue under the key (default `implement-<issue>`), whose execution takes the issue's claim before it runs (I4004). A refusal creates nothing. Requests under one key are answered one at a time, so two sent at once are one execution. The answer is the standing, every step with what it found, the branch, the worktree, the worker and the execution with its links.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_devtask_implement` |
| HTTP | `POST /api/v1/devtask/implement` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::devtask |
| tags | devtask, issue, executions, worktree, mesh, intent |

| input | type | required | description |
|---|---|---|---|
| `issue` | string | yes | The issue to implement, as the canonical model spells it (`I4003`). |
| `idempotency_key` | string or null | no | What makes a repeated request one execution (I4000): sent again, it is answered the
execution it started, as that execution stands now, and nothing new is created.
Default: `implement-<issue>`, so that a double click is one implementation; send a
new key to start the issue again after its execution ended. |
| `deadline_minutes` | integer or null | no | How many minutes the worker's run may last before it fails on its deadline; 60 when
absent, a day at most. |
| `again` | boolean | no | Implement it again (I4885): with no key, the request starts under the next attempt's,
`implement-<issue>-attempt-<n>`, once the issue's latest run has ended or its outcome
is not known, so that it is a new execution and never the lost one; a latest run that
is still going is the answer, as it is without `again`. Without `again` and without a
key, a request is answered the latest attempt's run. |

Output: `ImplementAnswer`.

## `devtask.issue` — One issue as an executable development task

Identity, title, intent, status, milestone, acceptance criteria, dependencies, blockers, the commits its own evidence names and the commits git found, its branches, the sessions that worked on it, its readiness and everything wrong with its records — each field carrying whether a person authored it (`explicit`), a machine worked it out by a rule that cannot be wrong (`derived`), a machine worked it out by a rule that can (`inferred`, with the rule stated), or it is not available at all (`unknown`, with the reason). A key the record does not carry is `unknown`, never an empty string: `objective: ""` and a record with no objective are the same string and different facts. An id the model does not declare is answered, not refused. `git: false` answers from the records alone, which is what a comparison across machines wants.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_devtask` |
| HTTP | `GET /api/v1/devtask/issue` |
| CLI | `majordomus devtask issue` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::devtask |
| tags | devtask, plan, issue, provenance, readiness, git |

| input | type | required | description |
|---|---|---|---|
| `issue` | string | yes | The issue id, as the canonical model spells it (`I0901`). An id the model does not
declare is answered with `declared: false` and every canonical field `unknown`,
never refused and never answered with empty strings that read as authored. |
| `git` | boolean or null | no | Consult git for the branches and commits that realised it. Default: yes. Set it to
false for a deterministic answer that depends on the records alone — which is what a
generated document or a comparison across machines wants. |

Output: `DevTask`.

## `devtask.milestone` — One milestone as an executable dependency graph

Every issue of the milestone as a node with its readiness, its wave and what waits on it; every dependency edge with at least one end inside, the crossing ones marked; the issues partitioned into ready, blocked, waiting, active, review, completion-blocked, complete and cancelled; the critical blockers ordered by how much unfinished work each holds back; the startable work partitioned into subsets that may genuinely run at the same time — same wave, each parallel-safe, no two sharing a scope path — with each serialisation naming the path that caused it; every dependency cycle as its strongly connected component; and every finding about the milestone or its issues. A pure function of the canonical records: no git, no clock, no network, every list in canonical order, so two runs on two machines produce the same bytes. A work surface reading this derives nothing itself.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_devtask_milestone` |
| HTTP | `GET /api/v1/devtask/milestone` |
| CLI | `majordomus devtask milestone` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::devtask |
| tags | devtask, plan, milestone, graph, readiness, provenance |

| input | type | required | description |
|---|---|---|---|
| `milestone` | string | yes | The milestone id, as the canonical model spells it. An id the model does not declare
is answered with an empty graph and every field `unknown`, not refused. |

Output: `MilestoneGraph`.

## `devtask.run` — A worker's run on an issue's worktree

The execution `devtask.implement` starts, and nothing else: the run handed to the attached peer that asked, in the issue's worktree, under the issue's mesh claim. It lasts while that peer stays attached — the same position id, attached at the same instant — and ends `succeeded` when it detaches, `cancelled` when asked to stop, and `failed` on its deadline; refused when the worker is not attached when it starts. What the worker did is in the worktree and is verified by what verifies a branch, never by this. Reachable only through `executions.start`: it declares no route, tool or command of its own.

| | |
|---|---|
| kind | command |
| stability | experimental |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::devtask |
| tags | devtask, issue, executions, worker |

| input | type | required | description |
|---|---|---|---|
| `issue` | string | yes | The issue. |
| `branch` | string | yes | The branch the work is on. |
| `worktree` | string | yes | The worktree the worker works in. |
| `worker` | string | yes | The worker: the board's id of the attached peer the run was handed to (`p3`). |
| `worker_attached_at` | string | yes | When that peer attached, RFC 3339: with the id, which peer it is, since a position id
is reused by the next client to connect after it. |
| `deadline_minutes` | integer | yes | The run's deadline, in minutes. |
| `adapter` | string or null | no | The worker adapter that runs headless on this node (I4881): an id `share/providers.yaml`
declares, or a path to a program. Absent, the run is the attached peer's. |
| `node` | string or null | no | The node it was placed on. |
| `bounds` | object | no | The token and cost bounds the adapter's run is held to. |

Output: `RunReport`.

## `devtask.start` — Implement an issue, a milestone or an intent: a preview, the server's confirmation, then one execution each

What a page's Implement action asks (I4880). Without `confirmation` the answer is a preview and nothing starts: the issues the work admits now — one issue when its readiness allows it; for a milestone the first set of its waves that may run at once, as `devtask.milestone` partitions them; for an intent that, milestone by milestone, with no two admitted issues sharing a scope path — each under the idempotency key it would start with (`implement-<issue>` unless an issue's request names one), every issue it leaves with why, the effect, and a confirmation this server issued for exactly that subject, those issues and those keys, standing five minutes. Only a request carrying that confirmation starts, through `devtask.implement` for each admitted issue, one execution each; a confirmation this server did not issue, that expired, or that was issued for another subject, issue or key is refused `unconfirmed` with the reason, and nothing starts. A repeated confirmed start, a double click or a second tab, is answered the executions the keys already started. A start writes the repository: no remote caller and no other origin is admitted (ADR 0126).

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_devtask_start` |
| HTTP | `POST /api/v1/devtask/start` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::devtask |
| tags | devtask, issue, milestone, intent, executions, ui |

| input | type | required | description |
|---|---|---|---|
| `kind` | WorkKind | yes | `issue`, `milestone` or `intent`. |
| `id` | string | yes | Its id, as the canonical model spells it. |
| `idempotency_key` | string or null | no | The key an issue starts under; `implement-<issue>`, `devtask.implement`'s own default,
when absent, so that a double click and a second tab are one execution. Only an issue
takes one: a milestone's and an intent's issues each start under their own default. |
| `confirmation` | string or null | no | The confirmation a preview of exactly this work handed out. Absent, the answer is the
preview and nothing starts; present, it must be one this server issued for this
subject, these issues and these keys, or nothing starts and the reason is given. |
| `again` | boolean | no | Implement it again (I4885): each admitted issue whose latest run has ended, or whose
outcome is not known, is previewed and started under its next attempt's key
(`implement-<issue>-attempt-<n>`), never the key of the run before it. |

Output: `WorkStartAnswer`.

