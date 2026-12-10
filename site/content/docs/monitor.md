+++
title = "The monitor"
description = "the monitor: everything that happens around a repository in one stream — mesh sessions, claims, handovers and reviews, the executor's outcomes, GitHub's pull requests and runs — with the noise folded away, what names you first, one cursor across every source, and the command, MCP, HTTP and Cockpit surfaces"
weight = 68
[extra]
source = "docs/MONITOR.md"
+++

{% raw %}

`majordomus monitor` is everything that happens around a repository, in one stream: sessions,
claims, handovers and reviews on every linked machine, the executor's merges and failures, and
GitHub's pull requests and workflow runs. What names you comes first, and the noise is folded
away and counted. The decision is ADR 0133
(`.ai/repo/adrs/0133-everything-is-followed-in-one-stream.md`).

## Why it exists

A worker that wanted to know what was happening read several surfaces, each with its own
cursor:

- the mesh journal (`majordomus mesh events`);
- this checkout's board (`majordomus_peers`);
- the executor's trail (`majordomus prs events`);
- GitHub, through `gh pr list` and `gh run list`.

Most of the journal is noise. The server re-projects every attached board peer as a mesh session
on each heartbeat: in a sample of 1000 events on 2026-10-10, 954 were a session saying again
what it had already said. Nothing said which events were addressed to the reader. Sessions missed
reviews and handovers asked of them for hours, and each one hand-rolled the same `jq` loop.

## Quick start

<!-- majordomus:unrun they follow a running server's stream, and --follow does not end on its own; cases 1050 and 1051 run these commands against a server with a declared mesh -->
```sh
majordomus monitor                         # the newest signals of the last hour
majordomus monitor --for 1b,cd             # ... with what names 1b or cd listed first
majordomus monitor --follow                # keep printing what is new
majordomus monitor --follow --match '#885' --until merged --timeout 1h
                                           # wait for one pull request to merge, then go on
```

Set `MAJORDOMUS_MONITOR_FOR` once instead of passing `--for` every time. The session-start
briefing and `majordomus context` use the same variable for their monitor lines.

The stream lives in the shared server, because the mesh journal does, so the command asks this
checkout's running server. With no server, the command prints the reason and exits 0;
`majordomus serve ensure` starts one.

## What a signal is

<div class="overflow-x-auto" tabindex="0">

| field | meaning |
|---|---|
| `at` | when it happened, in Unix seconds, on the clock of whoever recorded it |
| `source` | `mesh`, `executor` or `github` |
| `kind` | what happened (below) |
| `severity` | `info`; `attention` when something failed or waits; `action` when it waits for you |
| `machine`, `session`, `actor` | where and by whom; a machine by its mesh display name when known |
| `pr`, `branch`, `issue`, `paths` | what it is about |
| `summary` | one line, at most 200 characters |
| `for_you` | whether it names the reader |
| `link` | where to read more, when there is a page for it |

</div>


Kinds, by source:

- **mesh**: `session_joined`, `session_changed`, `session_left`, `claimed`, `released`,
  `handover`, `handover_taken`, `review_requested`, `review_answered`, `review_withdrawn`,
  `record` (a typed coordination record written or revised, I4665; a blocker, decision or
  handoff asks for attention).
- **executor**: `merged`, `merge_failed`, `verification_failed`, `refreshed`,
  `refresh_failed`, `closed`, `close_failed`, `repaired`, `repair_refused`, `lane_taken`,
  `lane_released`, `observe_failed`.
- **github**: `pr_opened`, `pr_merged`, `pr_closed`; `run_failed`, `run_cancelled` and
  `run_succeeded`, or `deploy_*` and `release_*` when the workflow's name says so. A cancelled
  run is shown, never folded: on the trunk it asks for attention, on a branch it is news. A
  failed deploy run whose `deploy` job succeeded is `deploy_needs_help`, naming the jobs that
  failed: the site went out, and something around it asks for a person.

## The fold: what is not shown

The fold is the feature. A stream that shows everything is as unread as six streams that each
show their own. Every record is read; a record that is not news is counted in `suppressed`.

- **A session** is shown when it first says what it does, and again only when its worker,
  intent, task, issue, milestone, branch or client changes. A head that moves is not news.
- **A connection that never says what it does** is not news. Its arrival and its departure are
  both suppressed. This covers a client that reconnects every minute with no intent.
- **A claim** is not news when its session already holds the same claim (same scope, intent
  and mode).
- **A release** of a claim nobody saw taken is not news.
- **An executor step that decided nothing** is not news: an observation, a selection, an
  attempt before its outcome, an idle tick.
- **A green run** on a branch other than `master` is not news; a pull request's CI passing is
  the expected outcome. A failed run is always news, and so is a green run on `master`
  (master's checks, a deploy, a release).

## For you

A signal is `for_you` when any of these holds:

- a review names you as a word in its subject or body, or is addressed to this runtime;
- a review you were asked for or answered is withdrawn;
- an answer replies to a review you asked for;
- a handover's body or branch names you;
- a claim's intent names you;
- an executor event's detail names you;
- a pull request's title or branch names you;
- a failed run is on a branch that names you.

Names are matched as whole words, case-insensitively: `1b` matches "ask 1b" and
`fix/1b-hello`, but not `p1b`.

An MCP caller is also its own board session (`board-<peer>`). A text page lists the signals for
you first, under `For you (N)`.

## The cursor

Every page ends with a `cursor`. Asking again with `after` set to it returns only what came
after, and nothing on the previous page comes back. The cursor carries each source's own
position:

- for the mesh, the full causal key (Lamport stamp, stream, sequence), so that events sharing
  a stamp are never split by a page boundary;
- for the executor, how many lines of its trail were read;
- for GitHub, the last second read. Signals of one second are never split across pages.

A cursor that cannot be read is refused with exit 10; it never restarts the stream silently.
`--cursor-file FILE` keeps the cursor on disk: the command starts after the cursor the file
holds and replaces it whole after every page, so a watcher that is restarted repeats nothing.
Without a cursor, a page holds the newest `limit` signals of the last `since` seconds, and its
cursor stands after everything read.

## Sources and their states

Every page lists every source with its state:

- `ok`;
- `absent`, with a reason: the mesh is not running, the executor has recorded nothing, `gh`
  could not be started;
- `error`, with a reason: `gh` failed or took longer than its budget;
- `skipped`: not asked for in `sources`.

**An absent source is an answer, never an empty list.** Silence must mean that nothing
happened, not that nothing was asked.

GitHub is the network. One fetch reads the 40 newest pull requests and runs. It is bounded to
4 seconds per `gh` call and shared by every reader of the same root for 30 seconds. One server
answers for every worktree of its repository, so each root keeps its own entry; a single entry
let two roots evict each other, and every read went to the network. A failed deploy run is
asked for its jobs once and the answer is kept, because a completed run never changes. On
2026-12-10 those two re-reads cost about 28 `gh run view` calls a minute from one server and
emptied the shared token's 5000 requests an hour in about 40 minutes (I5123). The
session-start briefing and `majordomus context` read only the local sources.

Executions (`executions.events`) are not a source yet. Their sequences belong to one execution
of one process, and nothing joins them into one feed.

## The GitHub source and the shared budget

Every machine of the fleet reads GitHub with one token: 5000 REST requests an hour, plus a
separate GraphQL budget that `gh pr list` spends. On 2026-12-09/10 one server's re-reads
emptied it in about 40 minutes, every hour, and every `gh` caller went blind for the rest of
it (I5123). The GitHub source is therefore read by declared rules and watches the budget.

**Policy.** `monitor.github` in `.ai/repo/policy.yaml` declares what it reads by. The
executable clamps every value to its bounds, so a typo cannot bring the drain back:

<div class="overflow-x-auto" tabindex="0">

| Key | Default | Bounds | What it does |
| --- | --- | --- | --- |
| `ttl_seconds` | 30 | 10-600 | How long one fetch is shared by every reader of the same repository |
| `call_budget_seconds` | 4 | 1-30 | How long one `gh` call may take |
| `window` | 40 | 1-100 | How many pull requests and runs one fetch reads |
| `budget_floor_percent` | 20 | 0-90 | Under this share of the limit, no call is made |
| `backoff` | below 50 %: × 4 | ≤ 10 bands, factor 1-20 | Multiplies the TTL while the budget is under a band; the lowest band that matches wins |
| `families` | release, pages/deploy | ≤ 50 rules | How a workflow's signals are named: the first `match` its lower-cased name contains wins, else `run` |

</div>


The trunk, whose green runs are news, is read from the clone's `origin/HEAD`, never declared.
The policy is read once per cache miss, never once per call.

**The budget.** `gh api rate_limit` does not count against the limit. The source reads it at
most once per TTL, one caller at a time, and the lower of the core and GraphQL shares decides:
- under the floor, no call is made;
- under a backoff band, the answer is shared for the TTL × the band's factor;
- with no reading (the read failed), the answer is shared four times as long;
- a call GitHub refused for its rate limit backs every reader off until the core reset, or
  for a minute when no reading names one.

The floor is a **local circuit breaker, not fleet protection**: every other process spends
the same token, and between two readings any of them can cross it. A per-machine poller that
protects the fleet is I5123's next step.

**Last good.** A fetch that fails, or that the floor or a backoff skipped, answers with the
repository's last good fetch, marked stale. The page's GitHub source carries `freshness`
(`fetched_at`, `age_seconds`, `stale`, and the budget as `remaining/limit`), so a stale answer
never looks current.

**Seeing it.** The read-only capability `monitor.github` (MCP `majordomus_monitor_github`,
`GET /api/v1/monitor/github`, `majordomus run monitor.github`) shows:
- the policy in force, each value with where it came from (`policy`, `default`, `repository`);
- every repository's cached answer, with its age, TTL and stale flag;
- the counters since the process started: hits, misses, single-flight waits, `gh` calls by
  kind, rate-limited calls, calls skipped by the floor or a backoff, and finished runs' jobs
  kept;
- the budget, with the last 120 readings.

The numbers are this process's (`scope: process`), never the fleet's. Once the script runner
lands (#3399, #3403), a Rhai script reads it like any read capability:
`cap("monitor.github", #{})`.

**Runbook: who is draining the token.**
1. Read the budget twice, a minute apart: `gh api rate_limit --jq .resources.core` (free).
   More than about 80 a minute empties it within the hour.
2. Sample the process table at 10 Hz for a minute, and attribute every `gh` call to its
   parent:

   ```sh
   end=$((SECONDS+60)); while [ $SECONDS -lt $end ]; do
     ps -Ao pid=,ppid=,command= | grep -E '(^| )[g]h (api|run|pr) '; sleep 0.1
   done | sort -u -k1,1 | while read pid ppid rest; do
     echo "$(ps -o command= -p $ppid | cut -c1-80) || ${rest:0:50}"; done | sort | uniq -c | sort -rn
   ```

3. A `majordomus serve` at the top is the monitor. Read `monitor.github`'s counters on that
   server. On 2026-12-10 the top was `gh run view <id> --json jobs`, 28 times a minute for
   eight finished runs, from one server. The other consumer was a dashboard refreshed every
   ~8 s.

## The command

```
majordomus monitor [--follow] [--for NAMES] [--sources mesh,executor,github] [--since 30m]
                   [--limit N] [--after CURSOR] [--cursor-file FILE] [--match TEXT]
                   [--count N] [--until KIND]
                   [--timeout 1h] [--interval SECONDS] [--format text|json]
```

- `--follow` asks again every `--interval` seconds (default 2) with the last cursor and prints
  only what is new. A missing or restarted server is reported once, and the follow goes on.
- `--cursor-file FILE` starts after the cursor the file holds (unless `--after` is given) and
  writes each page's cursor back. A refused cursor names the file it came from.
- `--count N` ends a follow after N signals.
- `--until KIND` ends a follow at the first signal of that kind.
- `--timeout` gives up with exit 10.
- `--match` keeps only the signals whose summary contains a text.
- `--format json` prints the page as the capability answered it. While following, it prints
  one signal per line (NDJSON).
- Durations are seconds, or a number with `s`, `m`, `h` or `d`.
- Exit codes: 0 when answered, or when a follow ends by `--count` or `--until`; 10 when the
  input is refused (a bad cursor, an unknown source) or a follow reaches `--timeout`.

## Other surfaces

- MCP: `majordomus_monitor`, with the same input (`after`, `limit`, `sources`, `for`,
  `since`). An agent's own board session counts as one of its names.
- HTTP: `GET /api/v1/monitor?after=&limit=&sources=&for=&since=`. The OpenAPI document
  describes `MonitorPage` and `MonitorSignal`.
- Cockpit: `/cockpit/monitor[?for=NAMES]` shows the newest signals and, while visible, adds
  what is new on top every five seconds. The overview and the mesh page link it.
- Session start: the briefing prints a `Monitor:` line under `Mesh:`, giving the count of the
  last hour, the signals for you, and those that ask for attention.
- `majordomus context`: the `WHAT HAPPENED` section carries the same lines.

## What it is not

- It writes nothing and keeps no store. Every signal is derived from a record that already
  exists.
- It is observation, not authority. A merge, a claim or an answer stays with the capability
  that owns the act.
- It is not a notifier. Slack, mail or push would later subscribe to this stream rather than
  add a seventh loop.

## Proof

- Unit tests:
  - `src/monitor` covers the cursor, the merge across sources, the fold of each source and
    for-you;
  - `src/commands/monitor.rs` covers rendering and the request target;
  - `src/cockpit/monitor.rs` covers the row.
- Cases:
  - `1050_the_monitor_folds_the_noise`: one server, the fold, for-you, refusals and resuming;
  - `1051_a_followed_stream_can_be_waited_on`: `--count`, `--until`, `--match`, `--timeout`
    and NDJSON;
  - `1052_an_absent_source_is_reported`: GitHub through a fixture `gh`.
{% endraw %}
