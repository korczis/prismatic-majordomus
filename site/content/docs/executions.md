+++
title = "Executions"
description = "the execution plane: running a capability as work that can be watched — the model, the lifecycle, the typed event protocol, the live channel and its guarantees, what each interface offers, the limits and what happens at each, and what it deliberately does not do"
weight = 52
[extra]
source = "docs/EXECUTIONS.md"
+++

{% raw %}

How the Rust executable under [`apps/majordomus-cli/`](https://github.com/korczis/prismatic-majordomus/tree/@source-ref@/apps/majordomus-cli) runs a
capability as work that can be watched: the model, the lifecycle, the typed event protocol,
the live channel, what each interface offers, and what it deliberately does not do.
Behaviour as implemented and tested; where this document and the executable disagree, the
document is wrong and changes in the same commit. The decision is
[ADR 22](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/adrs/0033-an-execution-is-a-watched-capability-call-not-a-second-registry.md);
the rules are [`project.execution-events-are-typed`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/rules/project/execution-events-are-typed.v1.md)
and [`project.executions-carry-no-secret`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/rules/project/executions-carry-no-secret.v1.md);
the registry it runs on is [`CAPABILITIES.md`](@/docs/capabilities.md).

<pre class="mermaid">
flowchart TD
  declaration["ONE CANONICAL DECLARATION&lt;br/&gt;&lt;small&gt;capability! { … handler: verify }.cancellable()&lt;/small&gt;"]
  registry["CAPABILITY REGISTRY&lt;br/&gt;&lt;small&gt;the same registry MCP, HTTP, OpenAPI, the CLI and the Cockpit read&lt;/small&gt;"]
  engine["EXECUTION ENGINE&lt;br/&gt;&lt;small&gt;validate · create · queue · run on a worker · catch · complete&lt;/small&gt;"]
  store["EXECUTION STORE&lt;br/&gt;&lt;small&gt;the snapshot, the retained events, the subscribers, all bounded&lt;/small&gt;"]
  declaration --&gt; registry --&gt; engine --&gt; store
  subgraph projections["DERIVED PROJECTIONS"]
    channel["the live channel&lt;br/&gt;&lt;small&gt;WebSocket&lt;/small&gt;"]
    get["executions.get"]
    events["executions.events"]
    pages["the Cockpit's Executions pages"]
    run["majordomus run"]
    tools["MCP tools"]
  end
  store --&gt; projections
</pre>


There is no action registry, no action definition and no second implementation of anything.
An execution is a capability call a process gave an identity to — and, since
[I1501](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/project/issues/I1501.yaml), one execution plane per checkout rather than
one per process: [`majordomus run` reports to the server](#one-plane-per-checkout-majordomus-run-and-the-server)
serving the checkout, so the history a surface shows is the history a person made.

## The model

<div class="overflow-x-auto" tabindex="0">

| | |
|---|---|
| **Execution** | one call of one capability, with an id, a lifecycle, an input as it was stored, an output or an error, its steps, its progress, its diagnostics, who asked for it and which repository it ran against |
| **Execution event** | one typed fact about an execution, in an envelope with a protocol version and a dense sequence number |
| **Execution policy** | what running a capability means: its effect and whether two may overlap, classified from the kind; and whether cancelling it achieves anything, which only its handler can say |
| **Progress** | the handle every context carries; silent outside an execution, so a handler is written once for every caller |

</div>


### The lifecycle

<pre class="mermaid">
stateDiagram-v2
  authorizing --&gt; queued
  authorizing --&gt; refused
  authorizing --&gt; failed
  authorizing --&gt; cancelled
  queued --&gt; running
  queued --&gt; claimed
  queued --&gt; refused
  queued --&gt; failed
  queued --&gt; cancelled
  claimed --&gt; running
  claimed --&gt; queued: released before anything ran
  claimed --&gt; refused: authorised again on claim
  claimed --&gt; failed
  claimed --&gt; cancelling
  claimed --&gt; unknown_outcome
  running --&gt; verifying
  running --&gt; succeeded
  running --&gt; failed
  running --&gt; cancelling
  running --&gt; unknown_outcome
  verifying --&gt; succeeded
  verifying --&gt; failed
  verifying --&gt; cancelling
  verifying --&gt; unknown_outcome
  cancelling --&gt; cancelled
  cancelling --&gt; succeeded: it finished before it noticed
  cancelling --&gt; failed
  cancelling --&gt; unknown_outcome
  unknown_outcome --&gt; verifying: reconciled
  unknown_outcome --&gt; succeeded: reconciled
  unknown_outcome --&gt; failed: reconciled
  unknown_outcome --&gt; cancelled: reconciled
</pre>


<div class="overflow-x-auto" tabindex="0">

| state | means | final |
|---|---|---|
| `authorizing` | accepted; a policy decision on whether it may run is not taken yet | no |
| `queued` | waiting for a worker | no |
| `claimed` | a worker holds it and has not entered the handler | no |
| `running` | the handler is running | no |
| `verifying` | the handler returned, and what it produced is being checked | no |
| `cancelling` | a stop was asked for and the handler has not stopped | no |
| `unknown_outcome` | whether the work happened is not known; only a reconciliation moves it | no |
| `succeeded` | the handler returned an output | yes |
| `failed` | the handler returned an error, or the worker could not run it | yes |
| `cancelled` | it stopped because it was asked to | yes |
| `refused` | a policy refused it before it ran | yes |

</div>


`ExecutionState::EDGES` is the whole contract, `ExecutionState::may_move_to` reads it, and
the store refuses every other move, so a client that reads a final state never sees it move
again. `executions.protocol` answers the same table under `states`, so a client never
restates it. The in-process engine moves `queued` straight to `running`: it claims an
execution and enters its handler in the same instant, and nothing of it would be visible
in `claimed` — except for an execution started for an issue, which passes through
`claimed` while it holds the issue's mesh claim ([below](#an-execution-for-an-issue-holds-its-claim)). `authorizing`, `claimed`, `verifying` and `refused` are entered by a worker
that decides, holds or checks an execution in its own time (Mission Control B3); the store
offers `create_authorizing` for an execution that waits for a policy decision, and the
events below for every move after it. `unknown_outcome` is the state of a run whose outcome
cannot be read. It never moves back to `running` by itself: a reconciliation reads the
evidence first and moves it to `verifying` or straight to the outcome it found, and a stop
asked of it answers `outcome_unknown` and changes nothing.

### Across a restart: the journal

A server keeps a journal of what it accepted (I4480, `execution::durable`), so that an
execution outlives the process that accepted it as a **record**, never as work that runs
again. The server of a checkout opens it before its first request; a command run alone keeps
none.

- **Where.** `.ai/local/state/executions/<id>.jsonl` of the checkout: checkout state like
  `.ai/local/state/served/`, never tracked, never replicated.
- **What.** One JSON object a line, `journal: 1`, with either `snapshot` (the execution as it
  stood, written at acceptance, when its input was placed, at its outcome and at the head of
  a compacted file, with `accepted`, the nanosecond it was accepted, to order executions a
  second apart) or `event` (one event exactly as the stream carried it). A reader takes the
  last snapshot and folds the events after its `last_sequence` into it, as the store builds
  a snapshot, so the record a restart answers is the one the stream described.
- **How much.** The store's own `Limits`. A file holds at most `max_journal_events` event
  lines (10 000, never fewer than memory's `max_events`), per execution, so one long run cannot
  push another's events out: the append that reaches the bound writes the file again with its
  newest three quarters behind a fresh snapshot, so a long run costs a constant amount of disk
  and its history reads `truncated` from the first sequence it no longer holds. An operator
  sets both bounds with `MAJORDOMUS_EXECUTION_MAX_EVENTS` and
  `MAJORDOMUS_EXECUTION_JOURNAL_EVENTS`. The number of files is the number
  of executions the store remembers: a record the bound forgets is removed from disk in the
  same step.
- **At start.** Every execution the journal holds is read back. One that had finished is
  answered unchanged — its output, its times, its events. One found `queued`, `claimed`,
  `running`, `verifying` or `cancelling` moves to `unknown_outcome` with an
  `execution.unknown_outcome` event whose error (`unavailable`) says the server process that
  accepted it ended and in which state; a queued one is said `claimed` first, as a silent
  reporter's is, since the process that held it may have entered the handler. One found
  `authorizing` was never let run and fails saying so. No separate interrupted state exists.
- **Settled.** What a restart read back is final here: the store refuses every event about
  it except a reconciliation's (below), a stop is answered `outcome_unknown`, it holds no
  running slot and keeps no server from going idle, and the bound forgets it as it forgets a
  finished one. Nothing runs it again by itself.
- **Cursors.** Sequences are kept: `executions.events?after=<n>` with a cursor read before
  the restart answers what follows it — the restart's own `unknown_outcome` — and nothing it
  had seen.
- **Keys.** An idempotency key is read back with its execution. The digest of the input is
  kept on the snapshot lines (`digest`) when nothing of the input was redacted (I4885), so it
  says nothing the file does not: a start repeated with the key and the same input after a
  restart is answered `200` with the execution it started, `deduplicated`, as before the
  restart, and one with another input is refused `409 conflict` naming it. A key whose input
  had a redacted value keeps no digest on disk, and a start repeated with it after a restart
  is refused `409 conflict` naming the execution it started. Either way nothing a key started
  runs a second time.
- **Damage.** A line that does not parse — the torn last line of a killed process — is
  counted and passed over, never fatal: every complete line before it counts, and the file
  is written again whole. A file with no snapshot is removed and counted.
- **Secrets.** An input reaches the store already redacted by its schema, the worker scrubs
  what it prints before a line is an event, and every string of every journal line passes
  `redaction::redact_secrets` on its way to disk.
- **Failures.** A write that fails is counted and logged, never fatal to the execution, and
  never silent (I4885): the first write that fails for an execution is said on it, an
  `execution.diagnostic` `journal_write_failed` naming the sequence the journal could not keep
  and why, in its snapshot's `diagnostics`, on its stream and so on the page that follows it.
  Later failures for the same execution are counted (`write_failures`), not said again.
- **Durability (I4885).** A line written is in the operating system's cache until it is
  synced. The journal syncs (`fdatasync`) every snapshot line, every event that moves the
  execution's state (created, queued, claimed, started, verifying, cancelling, and each
  outcome) and the first line written `SYNC_INTERVAL` (one second) or more after the last
  sync; a file created or replaced (acceptance, compaction) is followed by an `fsync` of the
  directory, so its name survives too. Output lines between two syncs are not synced one by
  one: a sync per line is paid under the store's lock, by every execution of the server, so a
  power loss takes at most the output of the last second and never a transition. The cost is
  measured, not assumed: `execution::durable`'s test `the_cost_of_a_sync_per_line_is_measured`
  appends the same 2 000 event lines with no sync, with a sync each and under this policy, and
  prints the microseconds per line of each and the number of syncs the policy made, on whatever
  machine runs the suite (the CI job's log carries the figures of its runner). Measured on an
  Apple-silicon MacBook (APFS, its internal SSD, other builds running): no sync 76 µs a line, a
  sync per line 3 624 µs a line (48 times as much), this policy 65 µs a line with one sync in
  2 000 lines. On macOS the standard library's sync asks `F_FULLFSYNC`, which is the cost.
- **Workers left behind (I4885).** A run that spawns a worker (a worker adapter's run of
  `devtask.run`) names it beside its journal file, in `<id>.worker.pid`: the pid of the
  process group's leader, the boot it ran in and its start time as `ps -o lstart= -p <pid>`
  prints it, removed once the run is over. A server that is killed leaves that group running
  with nobody reading its output, so nothing it does afterwards can be seen. The next server
  reads the file of every execution it finds unfinished and stops the group (`SIGTERM`, then
  `SIGKILL` after two seconds) only when that exact pid still runs in the same boot, still
  leads its own process group and started when the file says; otherwise it leaves the pid
  alone, since it may have been handed to another process. It never looks a process up by a
  pattern. What it found is said on the run before its `unknown_outcome`: an
  `execution.diagnostic` `worker_stopped`, `worker_gone` (nothing runs under the pid, or the
  machine restarted) or `worker_unconfirmed` (the pid names another process, with why). It
  stops the worker rather than adopting it: the pipes its output came through ended with the
  server that read them.
- **Losing the lease (I4885).** A server whose checkout lease another process took over is no
  longer the checkout's server: the successor read the journal when it started and answers
  for it. The old one stops writing the journal at once (`ExecutionStore::close_journal`,
  from the server's own reader, the tick that notices the lease is gone), names no worker in
  it, and says on every run it still holds, with an `execution.diagnostic` `journal_closed`,
  that what that run says from then on is kept in its memory only. `journal.closed` says why.
- **Out of `unknown_outcome` (I4885).** `executions.reconcile` (`POST
  /api/v1/executions/reconcile`, the MCP tool `majordomus_execution_reconcile`) is the one way
  out: it reads what the run left behind, says each finding on it as an
  `execution.diagnostic` `reconciled`, and then ends it from that evidence, or leaves it
  unknown with the findings said. Nothing is run again. For a `devtask.run` the evidence is its
  kept events (its `validation` and `push` steps), the commit `origin` holds on its branch
  (`git ls-remote`) and any `devtask.deliver` of it held here:

  | found | outcome |
  |---|---|
  | its validation kept failing | `failed`, `validation_failed` |
  | origin holds its branch, and its push or its validation was kept passing | `succeeded`, its output a run report with `pushed` at the commit origin holds, which `devtask.deliver` opens like any other run's |
  | origin holds no such branch, and no push was kept | `failed`, `not_delivered`: its worktree keeps whatever it did |
  | anything else (origin cannot be asked, or holds a branch nothing of the run vouches for) | no outcome: it stays `unknown_outcome`, with the findings said |

  An execution whose outcome is known is refused `not_unknown`, and one of a capability that
  names no evidence `no_evidence`. Which capability's evidence is read is one function
  (`evidence_of` in `capability/builtin/executions.rs`), until a capability can declare it.

- **Replay past memory (I4883).** A cursor older than what memory holds is answered from the
  journal: `executions.events?after=<n>` and the live channel's replay read the file's events
  after the cursor, densely, page by page, and continue from memory where it begins, so a
  reload, a late viewer or a viewer after a restart reads a long run from its first kept event,
  then follows it live, with no gap and no event twice at the seam (the channel subscribes
  before it replays and skips what the replay wrote). What neither holds is named by its
  sequences: `dropped: {"from", "to"}` on the history page, and
  `dropped: [{"execution_id", "from", "to"}]` on `stream.ready`.

`executions.list` answers what the journal said at start under `journal`: `path`,
`recovered`, `unknown_outcome`, `damaged_lines`, `unreadable_files`, `write_failures`, and,
once this server stopped writing it, `closed` with why.

### What is not here

There is no durable queue, no retry and no schedule: an execution read back from the journal
is a record, and nothing runs it again. Every limit is typed on `execution::store::Limits` —
how many executions are remembered, how many events each, how long a log line may be, how
many run at once, how far a subscriber may fall behind — and each has a defined behaviour at
the bound rather than an unwritten one.

## Running one

Any executable capability of the registry can be started as an execution. There is no
second list of what may be run: `capabilities.list` already answers it, and the descriptor's
own `execution` policy says what running it means.

```bash
majordomus run health.report                       # run it here, follow it to the end, and
                                                    # report it to the server serving this checkout
majordomus run objects.verify --input '{"limit":50}' --format json
majordomus executions list                          # what the server serving this repository ran
                                                    # or was told about by a run
majordomus executions show   <id>
majordomus executions events <id> --after 42
majordomus executions cancel <id>
majordomus executions protocol                      # the live channel's contract
```

```http
POST /api/v1/executions/start        { "capability": "objects.verify", "input": { … } }
GET  /api/v1/executions              ?state=running&capability=objects.verify&limit=50
GET  /api/v1/executions/get          ?id=x-…
GET  /api/v1/executions/events       ?id=x-…&after=42&limit=500
POST /api/v1/executions/cancel       { "id": "x-…" }
POST /api/v1/executions/reconcile    { "id": "x-…" }   an outcome that is not known, from evidence
GET  /api/v1/executions/protocol
GET  /api/v1/executions/demonstrate  ?steps=3&delay_ms=200
GET  /api/v1/objects/verify          ?kind=rule&limit=50
POST /api/v1/executions/report       { "id": "x-…", "pid": 4242, "events": [ … ], … }  what `run` sends
```

Over MCP the same capabilities are the tools `majordomus_execution_start`,
`majordomus_executions`, `majordomus_execution`, `majordomus_execution_events`,
`majordomus_execution_cancel`, `majordomus_execution_reconcile` and
`majordomus_execution_protocol`, with
`majordomus://executions` and `majordomus://executions/protocol` as resources. An agent
therefore discovers, starts, follows and reads an execution without parsing anything a
person was meant to look at. `executions.report` has no MCP tool and no command of its own:
it is what a run sends to a server, not something an agent or a person asks for.

`start` answers at once with the execution and the links to follow it; nothing waits for the
handler. The state in that first answer is `queued`, which is what it is: this server
answers `200` with the truth rather than `202` with a promise.

A start may carry an `idempotency_key` (I4000; `majordomus run --idempotency-key`): 1 to 128
characters of `A-Z a-z 0-9 . _ : -`, scoped to this repository and the capability started.
Sent again with the same input — a double click, a retry after an answer that never
arrived — it is answered `200` with the execution it already started, as that execution
stands now, and `"deduplicated": true`; nothing new is queued. Sent again with a different
input it is refused `409` `conflict`, and the message names the execution the key started.
Every answer of `start` carries `deduplicated`, `false` for an execution the start began.
The key is looked up and the execution recorded under one hold of the store's lock, so two
starts sent at the same instant with one key are one execution. A key is held exactly as
long as the store holds the execution it started — the bound below forgets the oldest
finished one, and the server's memory ends with the server — and since `majordomus run`
executes in its own process, a key given to it is held there. The guarantee is therefore
one server's retention and no longer: a key sent again after its execution was forgotten
starts a new execution. Across a restart the journal reads the key back, with its digest when
nothing of the input was redacted, so a key sent again then with the same input is answered
the execution it started, and otherwise refused `409 conflict` naming it (above); what
refuses a second run of one issue is also that issue's exclusive mesh claim (I4004, below),
for as long as the first run's claim stands. The input is matched by the digest of its canonical
JSON, so the order a client wrote the keys in does not matter; the digest never leaves the
store. Without a key every start starts an execution, as before.

### An execution for an issue holds its claim

A start may name the `issue` it works for (I4004; `I4004`, `#184`: 1 to 64 characters of
`A-Z a-z 0-9 # . _ -`). Two workers that start one issue at once must not both run it, and
the mesh already decides that question for sessions, so the execution asks it the same way:
the worker that picks it up takes an **exclusive** mesh claim through `Cooperation::claim`,
the function `mesh.claim` calls, as the mesh session `execution-<id>`, for the issue record's
`scope` — or the pseudo-path `issue/<id>` when the record declares none or is not in this
checkout — before the handler is entered. Held, the execution moves
`queued → claimed → running`, with the session as the `holder`. A live exclusive claim of
another session on that scope, on this runtime or any it has heard, refuses it: `refused`,
policy `mesh.claim`, a message that starts `claim_conflict:` and names the holding session
(`execution-<id>` for another execution) and its claim key, and nothing runs. The claim is
given back — released and its session closed — before the final event is published, for
every final state, and by the worker's guard when the worker unwinds instead. An
`unknown_outcome` keeps it: whether the work happened is still to be read, and the scope is
not free until it has been. A kept claim, or the claim of a process that died, ends when its
runtime stops beating, as every mesh claim does; a holder that returns after its
claim expired and was taken by another is refused by the claim's epoch
([`MESH.md`](@/docs/mesh.md), Fencing), not by this. With no mesh cooperation in the serving process the
execution runs without a claim and says so, never failing for it. Each step is the event
`execution.issue_claim`, carrying `issue`, `standing` (`wanted` at the start, then `held`,
`unclaimed` or `refused`, then `released` or `kept`), `scope`, `key`, `session` and a
`detail`, and the snapshot's `issue_claim` is the latest of them. The issue is part of what
an idempotency key is matched against. `majordomus run` takes no issue: it runs in its own
process, where no mesh runs.

### Implementing an issue: `devtask.implement`

Taking an issue was a sequence a session ran by hand — is it ready, does it serve an intent,
is anybody on it, make the worktree, start — and two sessions could run it at once (I4003,
Mission Control B4). `devtask.implement` (`POST /api/v1/devtask/implement`, the MCP tool
`majordomus_devtask_implement`) is that sequence as one request. Every step is a capability
that already exists, called in-process through the registry, and each runs only when every
step before it passed:

<div class="overflow-x-auto" tabindex="0">

| step | what it asks | when it does not pass |
|---|---|---|
| key and issue | did this `idempotency_key` (default: the key of the issue's latest attempt, `implement-<issue>` for the first; with `again`, the next attempt's) already start a run of this issue, or is a run of this issue active under another key (an issue has one run at a time; with `again`, a run whose outcome is not known is passed over)? | answered that execution, `deduplicated`, with the key it runs under, and nothing else runs; a key that started one for another issue is refused `409 conflict`. A run still held queued is not an answer: the request goes on through every step and places that run |
| readiness | `devtask.issue`'s verdict | refused `not_ready: <issue>: <reason>; blocked by …` |
| preflight | `intents.preflight` for the issue | refused `invalid_intent: <issue>: <the preflight's refusal>` |
| claim | would the issue's exclusive mesh claim be admitted now? asked through the same admission `Cooperation::claim` applies, and not taken | refused `claim_conflict: <issue> is claimed on the mesh: session … holds …` |
| placement | [where the run goes](#placement-this-node-or-a-peer-that-asked): the attached MCP peer whose call this is, then this node's worker adapter, then the mesh's nodes, each under the disk floor, the builder limit, the memory gate and the issue's claim | **`queued`**, with the reason in `pending` (the field this answer has always carried; the standing `pending`, which created nothing, is no longer answered): one execution of `devtask.run` is held `queued` under the key, with an `execution.diagnostic` (`not_placed`) saying why — no worker attached, this node has not asked for work, or each candidate's refusal naming the node and the limit it is at; no worktree is made and no claim taken until it is placed. The same request asked again places that execution when a candidate has room |
| worker | the chosen candidate: the peer, or `adapter:<id>` on this node | — |
| worktree | `worktree.create` on `feature/<id>-<slug>` | its own refusal |
| execution | for the peer, `executions.start` of `devtask.run` for the issue under the key; for an adapter, the held execution moved forward by `ExecutionEngine::place` (`execution.diagnostic` `placed`) | its own refusal |

</div>


A refusal at any of the first four steps creates nothing: no worktree, no execution, no
claim. Requests under one key are answered one at a time, from the key's lookup to the
execution they record, so two sent at once (a double click, two tabs) are one execution and
never a second worktree or run (I4880; I4878 planned the race). The answer carries the
standing (`started`, `deduplicated` or `queued`), every step
with what it found, the branch, the worktree, the worker and the execution with its links.
The claim itself is taken by the execution, as [above](#an-execution-for-an-issue-holds-its-claim),
before `devtask.run` enters its handler; a claim taken by somebody else between the question
and the start refuses the execution there, with the holder named.

`devtask.run` is the worker's run, and it is reachable only through `executions.start`: it
declares no route, tool or command of its own. It is handed to the attached peer that asked
— work is never pushed to a peer that did not ask for it, which is why a request over plain
HTTP or `majordomus run` is held `queued` — and lasts while that peer stays attached: the
same position id, attached at the same instant, because a position id is reused by the next
client to connect. It ends `succeeded` when the worker detaches (`DELETE /mcp`, a closed
session), `cancelled` when asked to stop, and `failed` on its deadline (`deadline_minutes`,
60 by default, a day at most); started for a worker that is no longer attached it is refused
`no_worker`. What the worker did is in the worktree, and is verified by what verifies a
branch, never by the run.

#### Placement: this node or a peer that asked

A run is placed (I4881) by one pure function, `execution::placement::place`, over the
candidates and the limits; the answer's `placement` says which candidate was chosen, or every
candidate's refusal in the form `<node> is at its <limit>: <observed> against <bound>
(<source>)`. The candidates, in the order they are asked:

1. the attached MCP peer whose call this is, on this node;
2. this node, when it asked for work by naming a worker adapter in
   `MAJORDOMUS_WORKER_ADAPTER`: an adapter id `share/providers.yaml` declares beside its
   provider (`worker:`, today `claude-code`), or a path to a program that speaks the same
   `stream-json` output (what a test's fixture worker is). An adapter that cannot run here
   (`claude` not on `PATH`) leaves this node no candidate, and says so;
3. the mesh's nodes, from `mesh.nodes` (liveness and version), which never asked for work
   and report no room yet, so none is chosen (placement on a node that did not ask is I4891;
   a node's room arrives with I4817's outcome records).

A candidate is passed over when it did not ask, is absent, runs another version, meets a live
exclusive claim on the issue's scope, cannot report its room, or is under a bound: free disk
under the floor, builds running at the limit, available memory under the gate. A figure it
cannot report while its bound asks for it refuses it. The bounds are read through one accessor,
`Limits::read`, never compiled into the decision: `MAJORDOMUS_MIN_FREE_MB`,
`MAJORDOMUS_MAX_BUILDERS` and `MAJORDOMUS_MIN_AVAILABLE_MEM_GIB` from the node's environment,
else `MJ_MIN_FREE_MB_DEFAULT` and `MJ_MAX_BUILDERS_DEFAULT` of `lib/rust_bin.sh` (the source the
local build obeys until I3825 and I4006 move them into policy data) and I4829's
`min_available_mem_gib` of `.ai/repo/offload/derive.yaml`, else the same numbers compiled in.
This node's room is measured when the request is answered: `statvfs` of the repository's
volume, the cargo builds in the process table as `mj_rust_builders` counts them, and
`vm_stat` or `/proc/meminfo`.

#### An adapter's run: bounds, evidence, push

Placed on an adapter, `devtask.run` starts it headless in the issue's worktree, with the
issue's objective, criteria and validation as its prompt, as the leader of a process group of
its own, and streams every line it writes into the execution's events. It reads the usage the
adapter reports on its declared seam (`stream-json`: each assistant message's `usage`, the
final result's `usage` and `total_cost_usd`) and stops the whole group when the tokens or the
cost reach the run's bounds, failing `bound: the worker reached its tokens bound (<used> of
<bound>)`. The bounds are policy data (`worker:` of `.ai/repo/policy.yaml`: per run and per
fan-out, each run of a fan-out of `n` held to the smaller of its own and the fan-out's divided
by `n`), carried in the run's input and shown by `devtask.start`'s preview (`bounds`) before
anything starts. When the adapter exits 0 the run executes the issue's `validation` commands in
the worktree, records each as evidence (an `execution.diagnostic` `evidence` naming the command,
its exit and the commit, and the run's `evidence` with the SHA-256 of its output), and only when
every one passed pushes the branch to `origin`, fast-forward; its answer carries the usage, the
evidence and `pushed`. A failing check fails the run, naming the command, and pushes nothing.

The provider's and the forge's credentials stay in the environment of the node that runs the
work: the adapter inherits it, and nothing copies a value of it into an input, an event or an
answer; every line the adapter, a check or `git push` writes is scrubbed of the values of the
node's credential variables (names holding `TOKEN`, `SECRET`, `PASSWORD`, `CREDENTIAL`,
`API_KEY`, `AUTH`, or ending `_KEY`) before it becomes an event.

#### Delivering: `devtask.deliver`

Done is not delivered (ADR 0225 decision 6): opening the pull request is a separate execution,
`devtask.deliver`, reachable through `executions.start` with `{"execution": "<run>"}`. It opens
one draft pull request of a run that succeeded with its branch pushed, on this node's forge
(`MAJORDOMUS_FORGE_API`, GitHub's API when unset; `MAJORDOMUS_FORGE_REPOSITORY`, else
`origin`'s owner/name; the credential from `MAJORDOMUS_FORGE_TOKEN`, `GH_TOKEN` or
`GITHUB_TOKEN`), into `base` or the forge's default branch, naming the issue and the evidence.
It is refused `not_delivered` for a run that did not push and `no_credential` without a
credential, and merges nothing.

#### Implementing again: attempt keys

A run that ended, or whose outcome is not known, is not answered again by asking to implement
the same issue under a new name: the default key would answer it for as long as the server
holds it (I4885). Each attempt at an issue has a key of its own, derived and never chosen:
`implement-<issue>` for the first, `implement-<issue>-attempt-<n>` for the n-th. A request that
names no key is answered the latest attempt's run (a reload, a double click and a second tab
are one run, as before). One with `again: true` (`devtask.implement`, `devtask.start`) starts
under the next attempt's key once the latest attempt's run has ended or its outcome is not
known; while it is still going, it is the answer. The run before it is left exactly as it was:
nothing re-runs it, and its record, its events and its key stay its own.

### Implementing from a page: `devtask.start`

The issue, milestone and intent inspectors of `/ui` (`/ui/prs?issue=`, `/ui/roadmap?milestone=`,
`/ui/roadmap?intent=`) carry one Implement action (I4880). It asks `devtask.start`
(`POST /api/v1/devtask/start`, the MCP tool `majordomus_devtask_start`) and never a browser
dialog: the confirmation is the server's.

<div class="overflow-x-auto" tabindex="0">

| request | answer |
|---|---|
| `{"kind":"issue","id":"I1"}` | a preview, `standing: preview`: the issues it admits now (one issue when its readiness allows; for a milestone the first set of its waves that may run at once, as `devtask.milestone` partitions them; for an intent that, milestone by milestone, with no two admitted issues sharing a scope path), each with the key it would start under (`implement-<issue>`, or the issue request's `idempotency_key`), every issue it leaves with why, the effect, and `confirmation.token`, standing five minutes. Nothing starts |
| the same with `"confirmation": <token>` | `standing: started`: `devtask.implement`'s answer for each admitted issue, one execution each |
| a token this server did not issue, that expired, or that was issued for another subject, issue or key | refused `422` `unconfirmed: <why>; nothing was started` |
| from another host, another origin or a rebound domain | refused `403` by the router before anything runs (ADR 0126) |

</div>


A confirmation is not spent by its use: it is bound to the keys, so a repeated confirmed start
(a double click, a second tab confirming its own preview) is answered the executions the keys
already started. The confirmations are held in the server's memory and end with it
(`execution::confirmation`).

#### The run streams to the page, and Cancel stops it

Once a start is answered, the same panel follows each execution it names live (I4882): one
channel per execution on the one [live channel](#the-live-channel), at the address the
execution's own `links.websocket` names, through the Cockpit's one client (`socket.js`). The
channel replays the execution's retained history and then goes live; when it drops, the client
reconnects with its bounded backoff and asks `after=<the last sequence it saw>`, so the server
replays only the gap. Nothing polls the execution while the channel is open: the page asks
nothing of `/api/v1/executions` over HTTP.

Every typed event is rendered as it arrives, through `textContent`:

<div class="overflow-x-auto" tabindex="0">

| event | on the panel |
|---|---|
| `execution.log` | a line of the run's output, `stderr` marked, already bounded (`max_log_chars`, 2000 characters, the cut marked `…`) and scrubbed of the node's credentials by the worker before it was an event |
| `execution.step.started`, `execution.step.completed` | a timeline item per step (`work`, `validation`, `push`, `deliver`), marked done or not done with what it said |
| `execution.queued`, `started`, `cancelling`, `completed`, `failed`, `cancelled`, `refused`, `unknown_outcome` | the run's state badge, and a timeline item |
| every other event (`execution.diagnostic` `not_placed`, `placed`, `evidence`; `execution.issue_claim`; `execution.progress`; one this build does not know) | a timeline item with the fields a reader looks for: its code, its standing, its summary, its detail |

</div>


The live panel offers what the run's state allows, each answer the server's:

- **Cancel** while the run has not ended: `POST` of `{"id": <run>}` to the execution's own
  `links.cancel` (`executions.cancel`). The worker adapter's run stops the worker's whole
  process group (the group the run spawned, never a pattern), the run ends `cancelled`, and
  the issue's claim is settled `released` before the last event; the panel says so. A cancel
  from another origin or host is refused `403` by the router, like every state-changing
  request (ADR 0126).
- **Retry placement** while the run is held `queued`: the same confirmed start again, which
  places the held run if a candidate has room now.
- **Deliver** once a run succeeded: `executions.start` of `devtask.deliver` with
  `{"execution": <run>}`, followed in the same panel. Its route and capability are rendered
  into the panel from `capabilities.describe` (`data-mj-implement-run`,
  `data-mj-implement-deliver`); an executable without them offers no Deliver.
- **Reconcile** while the run's outcome is not known (I4885): `POST` of `{"id": <run>}` to the
  route of `executions.reconcile`, rendered into the panel from `capabilities.describe`
  (`data-mj-implement-reconcile`). What was found is said on the run's block, and the findings
  and the outcome arrive on its channel as its events.
- **Implement again** once the run ended or its outcome is not known (I4885): the same
  server-confirmed preview, for the run's issue with `again: true`, naming the next attempt's
  key; confirmed, the new attempt is followed in a block of its own, and the run before it is
  left as it was. Each block's head names the key its run is under.
- **Close**, which stops following one run (the run goes on; its Cockpit page follows it) and,
  with the last one closed, hands the panel back to the screen's refresh.

The events are held in the server's memory, within its retention, and in its journal: after a
restart the run reads `unknown_outcome` with every event the journal kept (I4480). The panel
also shows the runs this server already holds for its issues (`data-mj-implement-known`): one
started in another tab, on an earlier visit or before a restart is followed as one this tab
started, and its channel replays it from its first kept event — past the memory bound, from
the journal — before it goes live; a range the bound dropped is said on the run's block by its
sequences (`data-mj-run-dropped`) (I4883).

#### Another computer follows the run through its own node

A person on another computer watches a run through their own node, a trusted runtime of the
same repository (I4884, [ADR 0244](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/adrs/0244-a-trusted-node-reads-another-node-s-executions-through-a-sig.md)).
The browser there never reaches the node that runs the work — that node's `/events` and
executions reads answer only a caller on its own machine — and reads its own node instead:

1. The viewer's node is asked to follow the run: `executions.follow` (`POST
   /api/v1/executions/follow`, MCP `majordomus_execution_follow`) with the execution's id and
   the runtime that runs it, its runtime key as `mesh.cooperation` lists it (or its node id when
   that node has one runtime linked). The answer names that runtime and carries this node's own
   links to the run.
2. The viewer's node relays the run over the mesh's signed relay (`mesh.link.relay`,
   [docs/MESH.md](@/docs/mesh.md#a-run-followed-from-another-computer)): round after round, from the
   last sequence it holds, believing only what the origin signed, and keeps a mirror of it —
   the origin's events, unchanged: the same ids, sequences and timestamps.
3. The viewer's node serves the mirror read-only: `executions.get`, `executions.events`,
   `executions.list` (as `relayed`, beside this node's own) and its loopback `/events`, which
   answers a subscription to a relayed run from the mirror over the same protocol, replay and
   live alike. Its Implement panel on `/ui` renders the relayed runs of its issues with the role
   `relay` (`data-mj-run-role="relay"`), names the runtime that runs each
   (`data-mj-run-relayed`, and `links.origin`), and offers no Cancel, Retry or Deliver.

The links of a relayed run name the node serving it (`links.origin`) and carry an empty
`cancel`: a stop is asked on the node that runs the run. `executions.cancel` of a relayed run
on the viewer's node is refused `403` `forbidden`, naming that runtime; no relay request starts,
cancels or confirms anything (ADR 0244 decision 3). A follower that loses the origin — killed,
restarting — retries, finds the origin where its new card says, and resumes from its cursor
through the origin's own replay (I4883): a run the restart answered `unknown_outcome` reads so
on the viewer's page too, with every event before it. One run admits at most eight relays at
the origin, and a node follows at most 32 runs on others; a further one is refused, naming the
bound.

Nothing of a run is lost silently on the page either (I4885). Every event rendered carries its
sequence (`data-mj-run-seq`); when the channel drops, the run's channel badge says
`reconnecting` and the client asks `after=<the last sequence it rendered>`, so the page holds
each event of the run once, with no gap. A worker killed by a signal the run did not send ends
the run `failed` with an error that starts `interrupted:` and every line it wrote kept, and the
issue's claim is released before the last event; a server killed mid-run is answered by the
next as `unknown_outcome`, with every kept event and what it did with the worker it was left.
A viewer that falls behind is resynchronised by the server (`stream.resynced`, below), and a
range the bound dropped is named by its sequences.

## One plane per checkout: `majordomus run` and the server

`majordomus run` executes in its own process — the cost and the failure modes of a run are
the same with and without a server — and asks one question first: does a server already
serve this checkout (its lease names a URL, and the server there answers for this root)?

- **A server answers.** The run reports itself to it with `executions.report`: its
  description, the pid of the process, and its events after the last sequence the server
  took, at the latest every two seconds and soon after anything happens. The server holds
  it in the same store as its own, so `executions list`, `/cockpit/executions`, the
  execution's own page, `executions.events` and the live channel show it as they show
  anything the server ran, with `actor: {"kind": "cli", "pid": …}`. Each event is applied
  once and in order, and the answer says how far the server got (`through`), so a report
  that was lost, cut short or sent twice is put right by the next. A stop asked of the
  server (`executions.cancel`, the Cockpit's button) comes back in the next answer and the
  run cancels its own execution; cancellation stays cooperative. An output or input over
  the live channel's frame bound travels as `{"withheld": "too_large", …}` and stays in
  the run's process, which prints it.
- **No server answers.** The run runs as before and says so, once, on stderr: *no server
  is serving this repository, so this execution is visible to this process only*. Nothing
  is started for it: a run never starts a server.
- **The server stops answering mid-run.** The first failed report, or three in a row after
  one succeeded, make the run say on stderr that it is visible to this process only from
  then on, and it carries on. The server, hearing nothing for 30 seconds, moves the
  execution to `unknown_outcome` with `unavailable` and a message naming the process,
  rather than showing it running for ever or claiming it failed: a run that was killed is
  never a phantom in the list, and never reported as completed. A run that comes back
  reconciles it with the outcome it reports; a `started` from it is passed over.

What this does not change: the work runs where the run is, never in the server. The server
journals a reported execution as it journals its own, so after a restart it reads
`unknown_outcome` like any other that had not finished.

## The event protocol

One envelope, a closed set of payloads, a version. `type` and `data` are the only two
members that vary, so a client switches on one string.

```json
{
  "schema_version": "1",
  "event_id": "x-20260908T010203Z-0a1b2c3d#17",
  "execution_id": "x-20260908T010203Z-0a1b2c3d",
  "sequence": 17,
  "timestamp": "2026-09-08T01:02:07Z",
  "correlation_id": "x-20260908T010203Z-0a1b2c3d",
  "type": "execution.progress",
  "data": { "current": 17, "total": 42, "message": "137 file(s) read" }
}
```

<div class="overflow-x-auto" tabindex="0">

| type | when |
|---|---|
| `execution.created` | it exists; carries the capability and the input as it was stored |
| `execution.authorizing` | a policy decision on whether it may run is being taken |
| `execution.queued` | it is waiting for a worker, and how many are ahead of it |
| `execution.claimed` | a worker holds it, named in `holder`, and has not entered the handler |
| `execution.issue_claim` | where the mesh claim of an execution started for an issue stands: wanted, held, unclaimed, refused, released, kept |
| `execution.started` | the handler was entered |
| `execution.verifying` | the handler returned, and what it produced is being checked |
| `execution.progress` | how far along, with a total when the handler knows one |
| `execution.step.started`, `execution.step.completed` | a named phase was entered, and how it went |
| `execution.log` | a line of output, from the handler or from a process it ran |
| `execution.diagnostic` | a structured finding, distinct from the outcome |
| `execution.cancelling`, `execution.cancelled` | it was asked to stop; it stopped |
| `execution.completed` | it finished, with what the handler returned |
| `execution.failed` | it finished, with a typed error and a correlation id |
| `execution.refused` | a policy refused it before it ran, with a typed error and, when one can be named, the `policy` |
| `execution.unknown_outcome` | whether the work happened is not known, with what is known about why; a reconciliation follows |

</div>


The output travels on `execution.completed` rather than on an event of its own, so no client
can read "succeeded" and find no result. `sequence` is dense and starts at 1 within an
execution: a client that has seen `n` knows it missed something when the next it reads is
not `n + 1`, and asks for the gap by cursor rather than reloading the world.

The schema is derived from the Rust enum by `schemars`, exactly as every capability's input
and output schemas are, and is served — with the whole contract — by
`executions.protocol`. Nothing is written down twice.

**A client must ignore a `type` it does not know.** That is what lets a variant be added
without a version change; `schema_version` moves only for a change a version-1 client could
not ignore safely. The five states of Mission Control B3 and their events, and the envelope's
`correlation_id` (the execution id, under the name a log reader expects), were added that
way: version 1 still. A reader of this executable refuses an event of a newer version by
name — `an execution event of schema version 2 is newer than version 1, the newest this
executable reads` — rather than misreading it, whatever transport brought it; an event an
older writer produced without `correlation_id` is still read.

## The live channel

```text
GET /events                                  every execution of this process, live
GET /events?execution=<id>                   one execution: its retained history, then live
GET /events?execution=<id>&after=<sequence>   the same, from a cursor — what a reconnect sends
GET /events?execution=<a>&execution=<b>       several executions: each one's history, then live
```

A native WebSocket (RFC 6455), upgraded on the same socket the rest of the surface is served
on: one process, one port, one startup path, no second daemon and no Socket.IO. The
subscription is the request target, so there is nothing to send and nothing to acknowledge.

The server writes one JSON document per text frame: either an execution event, or one of
the control messages — `stream.ready` (the first frame: what was subscribed to, how much
was replayed, whether the history before it had already been dropped, the heartbeat
interval), `stream.heartbeat` (the channel is quiet and alive), `stream.lagged` (this client,
following every execution, fell behind and events were dropped rather than buffered; read the
snapshot and the history again from the last sequence seen), `stream.resynced` (this client
fell behind and the server wrote what it missed again, I4885) and `stream.closing`.

**Order and gaps.** A connection subscribes first and replays second, and skips in the live
stream anything the replay already wrote. The replay is read in pages of 1000 until it is
caught up, so a cursor further behind than one page still receives every retained event
after it. There is therefore no gap between the history and the stream, and nothing is
written twice. The Cockpit's client (`share/cockpit/socket.js`) checks both on its side:
an event at or below the last sequence it saw is dropped, and on a channel that follows one
execution an event beyond the next one makes it reconnect with `after=<last seen>`, so the
server replays what was missed; the same gap twice is read from the history over HTTP
instead.

**Several executions, one cursor each.** `sequence` is dense per execution, so a connection
that names several executions keeps a cursor for each, and deduplicates each execution's
events against its own. The one `after` starts every cursor: each execution named is
replayed, page by page until it is caught up, from the events after it, and an execution
named twice is followed once. `stream.ready` counts the whole replay in `replayed`, and
`truncated` is true when the history of any execution followed had already been dropped. A
client reconnecting to several executions sends no cursor and drops, per execution, what it
already holds; the Cockpit's `share/cockpit/socket.js` does exactly that. A
single-execution connection sends the sequence it last saw, as it always has.

**Heartbeat and disconnection.** The server pings a quiet connection every twenty seconds
and never reads: `tiny_http` hands over one `Read + Write` value on upgrade that cannot be
split, so a reader thread would hold the lock the writer needs. A client that goes away is
noticed when the next write fails, which the heartbeat guarantees happens; what a client
sends is ignored. A close is therefore observed within one heartbeat rather than instantly.
A ping is a control frame a browser never shows to a page, so the same interval also writes
a `stream.heartbeat` text frame; the Cockpit's client retires a channel that has said
nothing for two and a half heartbeats and reconnects from its cursor, rather than showing a
half-open connection as live.

**A value too large for a frame.** One frame is at most 256 KiB. An event whose frame would
be larger — a completed execution's `output`, a created one's `input` — is written with that
value replaced by a reference, `{"withheld": "too_large", "bytes": n, "limit": 262144,
"self": "/api/v1/executions/get?id=…"}`, and the channel stays open; the snapshot it names
carries the whole value.

**Backpressure.** A subscriber that falls behind its queue is never waited for: events are
dropped for that client alone, and the execution is not slowed by anyone watching it. A
connection that follows named executions is then resynchronised by the server (I4885): it
reads again, from each execution's cursor, every event the client missed — from memory, or
from the journal past it — writes them in order, and says so with `stream.resynced`
(`dropped`, `rewritten`, a `message` a page shows, and `missing`: the ranges, by sequence, the
bound had dropped before they could be read again). A lag is then a pause, not a hole, and
nothing is to be read again over HTTP. A connection that follows every execution has no cursor
to read again from, and is told `stream.lagged`, as before. A subscriber whose reader has gone
is forgotten at the next event.

**Refusals.** A plain `GET /events` answers `426` and says where the same events are
readable over HTTP. A request from another origin is refused `403` before the handshake — a
page elsewhere can open a WebSocket to a loopback server, and the same-origin policy does
not stop it. So is an upgrade from this machine addressed to a host name that is neither an
address nor `localhost`: that is a page whose domain was made to resolve here (DNS
rebinding), refused before the upgrade as every other route refuses it. An `execution`
parameter that is not an execution id is `400`, refused by shape before anything is looked
up.

## In the Cockpit

`/cockpit/executions` lists what this server has run and what `majordomus run` reported to
it, with the counts beside it;
`/cockpit/executions/<id>` is one execution, at a stable URL a person can reload, share
locally or open several of in tabs.

Both pages are complete HTML before any script runs — the state, the steps, the progress,
the diagnostics, the log, the output and the input are what the server rendered — and the
scripts add that they stop being a photograph. `socket.js` is the only place in the browser
that opens a socket: it reconnects with exponential backoff, a cap and jitter, resubscribes
from the sequence the page was rendered at, and shows the connection as a word and a shape
rather than as a colour alone. Every URL it uses was rendered into the markup by the server;
no path is written down in the browser.

On a capability's own page, **Run as an execution** sits beside the direct runner. Both use
the same generated form, and the button asks for confirmation when — and only when — the
descriptor's effect says something changes. What a page does with an event it does not
recognise is show it, not drop it.

A log line reaches the page through `textContent`, never `innerHTML`, and the server has
already removed control characters and terminal escape sequences from it. The log scrolls
inside its own box and is bounded in the browser as well as on the server, so a long path
in a line wraps rather than widening the page.

## Adding a capability that can be watched

Nothing extra. Write the `capability!` block as [`CAPABILITIES.md`](@/docs/capabilities.md)
describes, and it can be started as an execution the moment it exists. Two optional things
make it a better one:

1. **Report.** `ctx.progress` carries `step`, `step_done`, `progress`, `log`, `stream` and
   `diagnostic`. All are free to call outside an execution, so a handler reports
   unconditionally and is written once for every caller.
2. **Declare it cancellable** — `.cancellable()` after the `capability!` block — when the
   handler checks `ctx.progress.cancelled()` and stops. The Cockpit then offers a Cancel
   button that does something, `executions.cancel` says so in its answer, and a handler that
   ignores its flag never produces a control that lies.

```rust
fn verify(ctx: &Context, input: VerifyInput) -> Result<Report, CapabilityError> {
    let p = &ctx.progress;
    p.step("read", "Reading the layer");
    for (n, file) in files.iter().enumerate() {
        if p.cancelled() {
            return Err(p.cancellation());
        }
        p.progress(n as u64 + 1, Some(total), format!("read {}", file.path));
    }
    p.step_done("read", true, None);
    Ok(report)
}
```

**A cached capability run as an execution runs.** The cache makes one answer
indistinguishable from another, which is right for an answer and wrong for a record of
work: an execution answered from a cache would report no steps and claim to have succeeded
at something that did not happen. `Context::execute_observed` is the path the engine takes,
and it steps over the cache in both directions.

## Safety

**Only registered capabilities run.** The plane takes a capability id and an input; there is
no endpoint that takes a command, and the input a client may send is two fields whose schema
is in the OpenAPI document. A capability that one day runs a process would be a
`capability!` block with an allow-list of its own, reviewed like any other.

**Repository isolation.** A process serves the repository it read at start-up, and every
execution is stamped with it. Nothing can run a capability against another checkout, and
nothing a client sends names a directory.

**Secrets.** A value the input schema marks sensitive — `format: "password"`, `writeOnly`,
or `x-majordomus-sensitive` — is replaced once, in the engine, before the input is stored,
so no snapshot, event, history, page, listing or generated document can carry it. A field's
name never decides this: `password_policy` may be a document, and a name-matching redactor
destroys it while missing the next field spelled differently.

**Failures.** A panicking handler is caught: the execution fails with `internal`, the
correlation id and a suggestion, and the panic itself goes to this process's log where the
operator can read it. No backtrace and no path inside this crate reaches a client.

**Origin.** The live channel and every state-changing route refuse a request from another
origin. The Cockpit's content-security policy allows connections to this origin only.

**Another host.** The live channel and the executions reads answer only a caller on this
machine (ADR 0220 decision 4, I3842), and every writer refuses a caller beyond loopback (ADR
0126). A person on another computer reads a run through their own trusted node, which relays it
read-only over the mesh's signed relay (ADR 0244): nothing starts, cancels or confirms through a
relay, and a key the trust policy does not list reads nothing.

## Limits, and what happens at each

<div class="overflow-x-auto" tabindex="0">

| limit | default | at the bound |
|---|---|---|
| executions remembered | 200 | the oldest **finished** one (or one read back from the journal) is forgotten, with its journal file; a running one never is |
| events retained per execution | 2000 | the oldest are dropped, and the snapshot and every history page say `truncated` |
| event lines in one journal file | 10000 (`max_journal_events`, never below `max_events`) | the file is written again with its newest 7500 behind a fresh snapshot; a replay names the range it dropped |
| log line | 2000 characters | cut, with a marker |
| executions running at once | 4 | further ones wait `queued`, and `execution.queued` says how many are ahead |
| a subscriber's queue | 512 | events are dropped for that client, which is told `stream.lagged` |
| live channels | 64 | a further connection is refused `503` with the reason |
| relays of one run, at the node that runs it | 8, each holding its slot while it asks (30 s) | a further relay is refused `capacity`, naming the bound |
| runs one node follows on others | 32 | a further `executions.follow` is refused, naming the bound |
| events of one followed run in the mirror | 2000 | the oldest are dropped, and a replay names the range |
| one frame of the live channel | 256 KiB | an output or input over it is written as a reference to the snapshot |
| a serial capability (a command) | one at a time | a second execution of it waits for the first |
| events in one report from a run | 500, and three quarters of the 1 MiB body bound | refused above 500; the run sends the rest in the next report |
| silence of a reported execution | 30 s (the run's heartbeat is 2 s) | the server moves it to `unknown_outcome` (`unavailable`); the run itself is not touched |

</div>


The defaults are for a development server a person is watching, and `executions.protocol`
answers the ones this process is running with.

## When something fails

<div class="overflow-x-auto" tabindex="0">

| message | meaning | remedy |
|---|---|---|
| `no capability 'x'; the executable ones are listed by capabilities.list` | the id is not in the registry | check `majordomus capabilities list` |
| `not executable: 'x' is a resource: it is read, never executed` | a declarative object was named | read it with `objects.get` |
| `invalid input: /steps: "many" is not of type "integer"` | the input does not satisfy the capability's own schema | the schema is in the OpenAPI document and on the capability's Cockpit page |
| `409 conflict: the idempotency key 'k' already started x-… of … with a different input` | a start reused a key with another input | send the same input to be answered that execution, or a new key to start another |
| `no execution x-… here` | it never ran here, or it has been forgotten | a server holds what it and the servers of this checkout before it accepted, within the bound; `executions.list` says what is remembered |
| `unavailable: the server process that accepted this execution ended while it was running…` | the server was stopped or killed while the execution had not finished; it is `unknown_outcome` and is not run again | read what the capability leaves behind (a worktree, a branch, a pull request) and start it again if the work did not happen |
| `majordomus run: no server is serving this repository, so this execution is visible to this process only…` | `run` found no server answering for this checkout | start `majordomus serve` before the run to see it there; a run never starts one |
| `majordomus run: the server at … did not take this run's report (…)` | the server refused or did not answer; an older server has no `executions.report` | the run carries on; the reason in parentheses is the server's |
| `unavailable: process N, which ran this execution and reported it here, has not reported for … s` | the run was killed, or lost its way to the server, for 30 s; the execution is `unknown_outcome` | the terminal that ran it has the outcome; a run that reports again reconciles it |
| `an execution event of schema version N is newer than version 1, the newest this executable reads` | a newer writer reported to an older server | upgrade the server |
| `426 … /events is a WebSocket` | it was opened with a plain `GET` | open it with a WebSocket client, or read `executions.events` |
| `403 … a WebSocket from origin '…' is refused` | a page on another origin tried to follow this server | open the Cockpit from this server's own address |
| `stream.lagged` | this client could not keep up | read the snapshot and the history again from the last sequence seen |
| an execution that reports no steps | the capability does not report any | that is a fact about the capability, not about the plane; `executions.demonstrate` shows what one that does looks like |

</div>


## Stability

<div class="overflow-x-auto" tabindex="0">

| | status |
|---|---|
| the state machine, its transitions and the refusal of an invalid one | behaviourally verified, every pair of states (`execution::model`, `execution::store`) |
| the transition table through the public surface: listed by `executions.protocol` and the OpenAPI document, a legal and an illegal move reported, a stop of an unknown outcome, a reconciliation, a newer schema refused | behaviourally verified (`test/cases/4001_the_execution_state_machine_names_authorizing_to_unknown_outcome.sh`) |
| a worker that authorises, claims or verifies an execution | not implemented here; the states and events exist for it |
| `devtask.implement`: one run held queued, saying why, with nobody attached, `invalid_intent` and `claim_conflict` creating nothing, one run holding the issue's claim in a new worktree, the same request answered the same run, two sent at once answered one run, the run ending with its worker | behaviourally verified (`devtask`, `execution::claim`, `test/cases/4003_devtask_implement_claims_creates_and_starts_once.sh`) |
| `devtask.start`: a preview starts nothing, only the server's own confirmation starts, another machine or origin is refused, a double click and two tabs answer one execution, a milestone starts what its waves admit | experimental (`devtask`, `execution::confirmation`, `apps/majordomus-cli/tests/ui_implement_action.rs`, `test/cases/4873_the_ui_implement_walk_reads_an_issue.sh` (steps 20 and 30 of `test/fixtures/ui-implement`)) |
| placement and an adapter's run: never a candidate below the floor, under the memory gate, at the builder limit or meeting a claim; the bounds read from their one source; a confirmed Implement run by the fixture adapter in the issue's worktree under its claim, stopped at its token bound, ending with its validation as evidence and its branch pushed; the delivery opening the pull request and merging nothing; a planted credential in no input, event or answer | experimental (`execution::placement`, `worker`, `devtask`, `apps/majordomus-cli/tests/dispatch_place.rs`, `test/fixtures/forge`) |
| the store's bounds and the behaviour at each: eviction, truncation, lag, a gone subscriber | behaviourally verified (`execution::store`) |
| redaction from the schema, through references, arrays and maps | behaviourally verified (`execution::redact`) |
| the handshake, the framing and SHA-1 against the published vectors | behaviourally verified (`http::ws`) |
| start, follow, reload, reconnect with a cursor, cancel, fail — over a real socket with a real WebSocket client | behaviourally verified (`tests/executions.rs`) |
| an existing capability observable with no second implementation | behaviourally verified (`tests/executions.rs`) |
| an execution never answered from the cache | behaviourally verified (`tests/executions.rs`) |
| the whole path from outside the executable | behaviourally verified (`test/cases/100_execution_plane.sh`) |
| a run reported to the server: applied once and in order, resumed after a gap, a stop handed back, a silent reporter's outcome unknown and reconciled by its return | behaviourally verified (`execution::store`) |
| a run listed by the server while in flight, the same outcome after it, a stop asked of the server reaching the run, the plain line with no server | behaviourally verified, by polling the server (`test/cases/3024_a_run_is_seen_by_the_server.sh`) |
| the journal: three executions read back after a kill, a finished one unchanged and two `unknown_outcome` with every kept event, a cursor's meaning kept, nothing run again; the bound filled past and held; a torn last line counted; a write failure never fatal; no credential in the file | behaviourally verified (`execution::durable`, `execution::store`, `tests/executions.rs`, `tests/execution_output_stream.rs`) |
| replay past the memory bound: a late viewer reading a live run from its first event with no seam, a dropped range named on the socket and the history, one long run keeping its own bound, a restart's channel replaying the kept events before the unknown outcome; the panel following a run started before the page loaded, on a reload, to a late viewer and after a restart | behaviourally verified (`execution::store`, `ui::implement`, `tests/execution_event_journal.rs`, `test/cases/4873_the_ui_implement_walk_reads_an_issue.sh` (step 50 of `test/fixtures/ui-implement`)) |
| retry, scheduling, running an execution again after a restart | not implemented: a restart answers a record, and a caller decides |
| a capability backed by a process, with its output as `stdout`/`stderr` log events | not implemented; the event model carries the streams for it |
| reading the client's frames, and therefore an immediate close | not implemented; the reason is in `http::ws` |

</div>

{% endraw %}
