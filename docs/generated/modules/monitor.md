<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `monitor` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.5.0 -->
# Module `monitor` — The monitor

Everything that happens around this repository, followed in one stream: the mesh journal (sessions on every linked machine, this checkout's board among them, their claims, handovers and reviews), the executor's trail (merges, refreshes, repairs, closures, failures) and GitHub (pull requests opened, merged and closed, finished workflow runs), folded so that a session re-announcing itself unchanged and a step that decided nothing are counted rather than shown, with what is addressed to the reader marked (ADR 0133).

Stability: experimental. Capabilities: 2.

## `monitor.github` — How the monitor reads GitHub

The monitor's GitHub source in this process: the `monitor.github` policy in force (each value with whether policy, the default or the clone set it), every repository's cached answer (age, TTL, stale or not, pull requests and runs), what it did since the process started (cache hits and misses, single-flight waits, gh calls by kind, rate-limited calls, fetches skipped under the budget floor or during a rate-limit backoff, finished runs' jobs kept), and the shared token's core and GraphQL budget as last read, with the last 120 readings. The floor is a local circuit breaker: the numbers are this process's, never the fleet's. Reads only; makes no GitHub call.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_monitor_github` |
| HTTP | `GET /api/v1/monitor/github` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::monitor |
| tags | monitor, github, observability, budget |

Input: none.

Output: `GithubReport`.

## `monitor.stream` — Follow everything in one stream

A page of signals after a cursor, oldest first, or without one the newest of the last `since` seconds: each with its time, source, kind, severity, machine, session, actor, pull request, branch, issue, paths, a one-line summary and whether it is for the reader. Re-projections and undecided steps are counted as `suppressed`; a source that cannot be read is listed with its reason, never answered as empty. The page's `cursor` is the next page's `after`, and nothing on this page comes back. Reads only.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_monitor` |
| HTTP | `GET /api/v1/monitor` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::monitor |
| tags | monitor, mesh, coordination, observability |

| input | type | required | description |
|---|---|---|---|
| `after` | string or null | no | The `cursor` of the previous page; without it, the page is the newest signals of the
last `since` seconds. |
| `limit` | integer or null | no | At most this many signals (default 50, at most 500). |
| `sources` | string or null | no | A comma-separated subset of `mesh`, `executor` and `github` (default: all three). |
| `for` | string or null | no | Comma-separated names of the reader — a worker (`1b`), a role, a login — so that what
is addressed to it is marked `for_you`. An MCP caller is also its own board session. |
| `since` | integer or null | no | How far back a first page reaches, in seconds (default 3600). |

Output: `MonitorPage`.

