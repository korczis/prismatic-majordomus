<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `watchdog` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.6.0 -->
# Module `watchdog` — The watchdog

Which waiting work is stalled, on what evidence, and the bounded response to it: a deadline for each kind of wait (a queued or running run on master, a release or landing carrier in a named state, an exclusive mesh claim, landed work waiting for a release), progress rather than a heartbeat as the proof of life, one rerun of a failed trunk check that publishes nothing, and an escalation once per state on a GitHub issue and into the mesh, off the host the work runs on (I3182, I4009).

Stability: experimental. Capabilities: 3.

## `watchdog.act` — Recover what is safe to repeat, escalate the rest

Reads as watchdog.status does, then acts: reruns the failed jobs of a trunk check run whose first attempt failed, once (GitHub's attempt counter and this machine's ledger both bound it; a release or deploy run is never rerun), and escalates every overdue, orphaned or failed finding not escalated before in the same state — one comment on the open issue labelled `watchdog` (opened when there is none) with a marker per finding, the `stalled` label on that issue while anything is stalled and off it once nothing is, and a review request into the mesh when this process holds it. `dry_run` says what it would do and does nothing.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_watchdog_act` |
| HTTP | `POST /api/v1/watchdog/act` |
| CLI | `majordomus watchdog act` |
| cache | — |
| benchmark | waived (destructive) |
| provenance | builtin majordomus_cli::capability::builtin::watchdog |
| tags | watchdog, liveness, recovery |

| input | type | required | description |
|---|---|---|---|
| `dry_run` | boolean | no | Say what would be done and do nothing. |
| `mention` | string or null | no | The GitHub login an escalation names, so that its owner is notified (default: the
repository's owner). |
| `observed` | string or null | no | Act on this snapshot instead of the sources; only with `dry_run`. |

Output: `WatchdogReport`.

## `watchdog.carrier` — Record the state a carrier is in

Records a release or landing carrier's state, the deadline it declares for that state, its process and its mesh session in this user's state directory, where watchdog.status reads it. Recording the state it is already in keeps the moment it entered it: a beat is not progress, so a carrier that repeats one state past its deadline reads overdue. `done` records its end.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_watchdog_carrier` |
| HTTP | `POST /api/v1/watchdog/carrier` |
| CLI | `majordomus watchdog carrier` |
| cache | — |
| benchmark | waived (destructive) |
| provenance | builtin majordomus_cli::capability::builtin::watchdog |
| tags | watchdog, liveness, release |

| input | type | required | description |
|---|---|---|---|
| `name` | string | yes | The carrier's name: `release-v1.5.0`, `landing-3430`. Letters, digits, `.`, `-`, `_`. |
| `state` | string or null | no | The state it is entering or is in, one line. Absent with `done`. |
| `deadline` | string or null | no | How long it may stay in that state: seconds, or `90m`, `4h`. Default 3h. |
| `pid` | integer or null | no | The process that carries it (default: none recorded). |
| `session` | string or null | no | The mesh session it beats and claims under. |
| `done` | boolean | no | The carrier has finished; its record stays, read as done. |

Output: `WatchdogCarrierRecorded`.

## `watchdog.status` — Which waiting work is stalled

Every queued or running workflow run on master, every failed one whose workflow has not since passed, every carrier record of this machine, every exclusive mesh claim and the release currency, each judged against the deadline of its own kind and state: waiting, failed, orphaned (its process is gone and it never recorded its end) or overdue, with its age, deadline, evidence, the command that shows it again and what `watchdog.act` would do. A source that cannot be read is listed with its reason, never answered as quiet. Reads only; `observed` replays a snapshot.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_watchdog_status` |
| HTTP | `GET /api/v1/watchdog` |
| CLI | `majordomus watchdog status` |
| cache | — |
| benchmark | waived (external_dependency) |
| provenance | builtin majordomus_cli::capability::builtin::watchdog |
| tags | watchdog, monitor, liveness, observability |

| input | type | required | description |
|---|---|---|---|
| `observed` | string or null | no | Judge this snapshot (a file inside the repository) instead of reading the sources:
what a fixture replays. |

Output: `WatchdogReport`.

