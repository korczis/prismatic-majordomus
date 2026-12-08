+++
title = "The monitor"
description = "the monitor: everything that happens around a repository in one stream — mesh sessions, claims, handovers and reviews, the executor's outcomes, GitHub's pull requests and runs — with the noise folded away, what names you first, one cursor across every source, the command, MCP, HTTP and Cockpit surfaces, and `majordomus mesh top`, the whole mesh on one page"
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
4 seconds per `gh` call and shared by every reader for 30 seconds. The session-start briefing
and `majordomus context` read only the local sources.

Executions (`executions.events`) are not a source yet. Their sequences belong to one execution
of one process, and nothing joins them into one feed.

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

## One page of the whole mesh

The stream answers "what happened". A person who keeps a terminal beside their work also
asks "what is the mesh doing now, and is anything wrong?", and wants the answer on one
screen. `majordomus mesh top` draws that screen (I4993). It reads every source at once, each
through the bounded process runner with its argument vector: the installed release's
`mesh peers`, `mesh nodes`, `mesh status`, `mesh state`, `monitor`, `blackboard` and
`decision list`; `gh` for pull requests, runs, the CI queue, the repository's self-hosted
runners, the trunk and the last release (the trunk's head comes from GitHub, because a local
`origin/<trunk>` is only as fresh as somebody's last fetch and the monitor moves no ref);
`git` for the trunk's merges; `tailscale status`; `ps` for the MCP servers running on this
machine; this machine's counters; and a batch-mode `ssh` probe of every machine of the mesh
that the tailnet sees online, plus those `MESHMON_SSH` names.

**Nothing is named by hand.** The trunk is derived, never assumed to be `master`:
`MESHMON_TRUNK` when set, else the remote's `origin/HEAD` (`git symbolic-ref
refs/remotes/origin/HEAD`), else GitHub's default branch, and `master` only when neither
answers. A repository whose trunk is `main` is watched as one: its runs, its head, its age and
its merges are the trunk's. The machines come from the mesh and the tailnet, the runners from
GitHub's list of the repository's self-hosted runners, the MCP servers from the processes
running here; no host, runner or branch name is written into the page. From those it derives one model, the answer of the capability
`mesh.overview` (MCP `majordomus_mesh_overview`, `GET /api/v1/mesh/overview`), which the
`/ui` screen of I4997 draws too, and draws keyed panels around a health verdict. It writes
nothing but its own history and change log in its state directory.

```console
$ majordomus mesh top --watch            # full screen: keys, colours, refresh every 60 s
$ majordomus mesh top                    # one plain page sized to the calling terminal
$ majordomus mesh top --zoom 2           # one panel as the whole page
$ majordomus mesh top --record now.json  # one collection, for MESHMON_REPLAY=now.json
$ just mesh-monitor --watch              # the same command
```

The command line is in [the CLI reference](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/docs/generated/cli.md) (`mesh top`), the skill is
[`mesh-monitor`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/skills/mesh-monitor/SKILL.md), and the landing page and the
README link here.

**Environment.** `MESHMON_REPO` (the repository watched, default the checkout the command
runs in), `MESHMON_MAJORDOMUS` (the executable that answers the mesh reads, default the
installed release in `~/.local/bin`), `MESHMON_STATE` (history and change log, default
`$XDG_STATE_HOME/mesh-monitor`), `MESHMON_SSH` (machines always probed), `MESHMON_REPLAY` (draw a
recorded collection), `MESHMON_PROC` (where Linux counters are read), `MESHMON_ALIASES`
(`long-name=short,…`) and `MESHMON_TRUNK` (the trunk's name, instead of deriving it). Every call to the installed release runs without `MAJORDOMUS_SHARE`.

**What is on the page.** The header holds the verdict, the mesh's state, the time, the
changes of the last ten minutes, the collection's duration, the discovery providers and a
row of counters, most important first: machines, sessions working and idle, claims, signals
addressed to you, CI, pull requests, the trunk (its tile named as it is, `MAIN` or `MASTER`) and its age, the last release and the commits
since, then runtimes, links, reviews, handovers and events per minute, as many as the width
holds. Below it are the panels of the registry, each with its key in its title; a list longer than its
box ends with how many more there are and the key that shows them all:

<div class="overflow-x-auto" tabindex="0">

| key | panel | drawn from |
|---|---|---|
| `n` | now: the critical findings, one line naming the warnings, the newest changes | the findings, the change log |
| `1` | machines: runtimes live/total, versions, round trip, sessions, claims, load per core, memory, free disk, uptime, or why a machine has no numbers (`host key unknown`, `key refused`, `timeout`, `tailnet offline`, `no probe`) | `mesh peers`, `mesh nodes`, `mesh state`, local counters, ssh, a `host-*` session's phase |
| `b` | blackboard: complete or not, checkouts and their standing, workers active, departed, absent and stale, claims that meet, reviews, handovers, records, workers by machine | `blackboard` |
| `2` | health: every finding, critical first | all of the above |
| `3` | network: providers sent and received, trust tallies, refusals | `mesh status` |
| `4` | trends: mesh events and changes a minute, one column a minute with a time axis | the history, the change log |
| `5` | sessions by machine and by client | `mesh peers` |
| `6` | cooperation: sessions, claims, overlaps, open reviews, untaken handovers | `mesh state` |
| `7` | GitHub: open pull requests by merge state, the trunk's last runs, a failed run's id and age, run outcomes | `gh` |
| `a` | automation: the self-hosted runners (online of all, busy, each one's state and its own labels) against the runs queued, the MCP servers running on this machine, the recorded decisions, newest first | `gh api …/actions/runners`, `gh run list --status queued`, `ps`, `decision list` |
| `8` | work in flight: what each session says it does; blocked (`!`) and stalled on claims (`~`) first; idle task sessions folded into one `z` line per machine | `mesh peers` |
| `9` | signals of the last hour, newest first, one line per kind and minute, and one line for repeated runs of one workflow; `»` is addressed to you | `monitor` |
| `0` | sparklines: load and round trip per host, claims, pull requests, linked runtimes | the history |
| `k` | coordination: merges in 24 hours and 7 days, where work waits (conflicts, the CI queue, stalled sessions, reviews, handovers), the coordinator's acts | `git`, `gh`, `coordination.log` |
| `h` | changes: every recorded change, newest first | the change log |

</div>


**Changes.** Each recorded minute is compared with the last (`last.json` in the state
directory) and what differs is appended, dated, to `changes.log`: the trunk moved (named as it is, `main moved to …`), a release, a
machine joined or left, a pull request opened or merged or closed, a CI run passed or
failed, a session started or ended. That is what makes motion visible from one page to the
next.

**Charts.** A trend is a column chart, one column a minute, eight levels a row: a sampled
zero is a dot and a minute with no sample a gap, the newest minute is on the right and the
axis says how far back it reaches. A busy series that never falls near zero starts from a
labelled floor, so its shape shows; counts start at zero.

**Layout.** A page at least 150 columns wide with 28 rows of body is a grid: the NOW strip
across the top, machines beside the blackboard, four columns, and work beside changes,
coordination (when the column has 16 rows), automation (when it has 20), signals and
sparklines. A smaller page stacks the
panels by importance and drops the least important first; a box that overflows keeps at
least two lines. Every line has exactly the page's width in terminal cells, and colour is
added after layout, so it never moves a character: 24-bit where `COLORTERM` says so and the
nearest of 256 colours otherwise, gradients along bars and by height along charts, one
accent a panel title, rounded corners.

**Health.** The verdict is the worst finding:

- `■` critical: a workflow whose newest run on the trunk failed (with its run id and age),
  runs queued while no self-hosted runner is online, a conflicted claim, less than 10 GiB
  free, or a load above 2.5 times the cores.
- `▲` degraded: less than the 35 GiB a builder needs, a load above 1.2 times the cores,
  memory at 90 % or more, a machine with no present runtime (once per machine, with its
  count), a probe that failed, a self-hosted runner that is not online, an incomplete
  blackboard, a blocked session, sessions that
  hold claims with no progress for 30 minutes (a task session is aged from its start when it
  reports none), a source that did not answer, or a trunk that has not moved for 3 hours.
  A repository with no self-hosted runner, or a token that may not list them, says nothing
  of runners.
- `·` information: task sessions opened over a day ago that report no progress, expired
  runtimes still in the journal, superseded runtimes of a node that restarted, present
  runtimes on a release older than the last tag, and suspended claims.

**Keys in watch mode.**

- `1`–`9`, `0`, `k`, `n`, `h`, `b` and `a` zoom a panel; the same key again, `g` or Esc returns
  to the grid.
- `r` refreshes now and `p` pauses.
- `c` turns colour off and on.
- `f` filters work in flight by machine, and `s` sorts it by attention, freshness, machine
  or client.
- `?` shows help, `q` quits, and Ctrl-Z gives the shell its screen back until `fg`.

The keys are a pure state machine (`src/mesh/top/keys.rs`), tested key by key. The terminal
is put in no-echo, unbuffered mode with libc's termios, sized with `TIOCGWINSZ` and drawn on
the alternate screen; it is given back as it was found on every way out — `q`, SIGINT,
SIGTERM, SIGHUP, an error or a panic — and redrawn on SIGWINCH. A collection that fails and
data older than two intervals are said in the header; neither ends the monitor. Text a peer
published is drawn without its control characters, and wide characters are measured in
terminal cells.

**In a transcript.** A chat cannot be cleared, so the one-shot form prints exactly one page.
It finds the terminal of the session that called it through its ancestor processes, and
leaves room for the prompt and the status line. A transcript carries one colour only, a
```` ```diff ```` block's red `-` and green `+` lines, a whole line at a time. So
`--diff-colour` marks only a line that is one box wide: `-` for a critical finding or a
failure, `+` for good news; a row of several panels is never coloured by one of them. The
skill `mesh-monitor` (`.ai/repo/skills/mesh-monitor/SKILL.md`) says how to keep that page
every minute.

**Next.** The panel layout becomes a Rhai script once scripted layouts exist (I4994, after
I1801); the `/ui` screen is I4997.

**Proof.** The unit tests under `src/mesh/top/` hold the exact page size in cells at every
size and zoom, every health rule, colour that moves nothing, diff marks only on one-box
lines, the change log and idle sessions, malformed sources and wide characters.
`tests/mesh_top.rs` runs the executable against stubs that print an invented fixture
(`test/fixtures/mesh-monitor`), including every key, a pause long enough to go stale, Ctrl-Z,
a resize and SIGTERM in a pseudo-terminal. Case `4943_the_mesh_monitor_draws_one_page` holds
the same contract from the shell.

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
