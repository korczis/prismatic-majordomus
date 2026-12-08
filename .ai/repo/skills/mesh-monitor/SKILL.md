---
schema: skill/v1
id: mesh-monitor
version: 3
title: Watch the whole mesh on one page
description: Keep one page in front of a person that shows every machine, runtime, session, claim, pull request and CI run of the mesh, with the self-hosted runners, the CI queue, the MCP servers and the recorded decisions, refreshed every minute, either full screen with keys and colours or as a plain page sized to a transcript.
status: active
tags: [mesh, monitor, read-only, terminal, operators]
related: [report-verification-state, integrator]
inputs:
  - majordomus (the command is `majordomus mesh top`), and the installed release (or MESHMON_MAJORDOMUS), whose server is enrolled in the mesh, to answer the mesh reads
  - gh signed in to the repository, git, and tailscale when machines are named by the tailnet
  - ssh in batch mode to the machines of the mesh, for their load, memory and disk; MESHMON_SSH names more hosts to probe
  - optionally MESHMON_ALIASES (long=short,...) to shorten host names on the page
  - optionally MESHMON_TRUNK to name the trunk; otherwise it is derived from origin/HEAD, else GitHub's default branch
outputs:
  - one page, exactly the size of the terminal less its margins, with keyed panels and a health verdict
  - a minute-by-minute history and change log under the user's state directory, which the trends, NOW and CHANGES draw from
  - in a transcript, the page itself and nothing else, every minute
---

# Purpose

Answer "what is the mesh doing right now, and is anything wrong?" at a glance, for a person
who keeps a terminal or a chat open beside their work. One collection reads every source in
parallel, one model derives every number from it, and the page puts the verdict first and
the details after, in panels a key can zoom. Nothing is written anywhere but the history,
and nothing is asked of any machine but what it already publishes.

# When to use

- The owner asks to watch the mesh, every node, or the fleet, live or every minute.
- Before choosing work, to see which machines are loaded, which seats are held, what is
  landing and what failed, without opening five surfaces.
- While a long landing, release or derive runs elsewhere, to see it move.

It is not a replacement for `majordomus monitor`, which is the stream of events and what
names you; the page draws that stream's newest signals as one of its panels.

# Procedure

## 1. Full screen, in a terminal of its own

```console
$ majordomus mesh top --watch                  # refresh every 60 s, redraw every second
$ MESHMON_SSH=hub-1,hub-2 majordomus mesh top --watch --interval 30
$ just mesh-monitor --watch
```

It opens the terminal's alternate screen, so leaving it gives the shell back unchanged.
A tab bar under the header names the screens (Overview, Machines, Work, GitHub, Signals),
each with a live badge; `Tab`, `Shift-Tab`, `F1`–`F5` or a click change screen, and the
panel keys zoom as before. The keys are on the last line; `?` explains them and the health
rules. The page is redrawn when something changed: a collection every `--interval` seconds
and another within seconds of an event on the mesh's stream. It follows the terminal's size,
and every way out — `q`, Ctrl-C, SIGTERM, SIGHUP, a panic — gives the terminal back as it was
found. How the surface is built, and how to add a panel, is
[`docs/TUI.md`](../../../../docs/TUI.md).

## 2. In a chat transcript, once a minute

Run the one-shot form every minute and reply with its output only, in one `diff` block, so
that critical lines show red and lines of only good news green (a chat shows no other
colour); without `--diff-colour`, use a `text` block:

```console
$ majordomus mesh top --diff-colour            # sized to the terminal above it, less margins
$ majordomus mesh top --width 160 --height 45  # a fixed size
$ majordomus mesh top --zoom 8                 # one panel as the whole page
```

A transcript cannot be cleared, so each reply is exactly one page: the command finds the
terminal of the session that called it and leaves room for the prompt and status lines. A
transcript colours a whole line, so `--diff-colour` marks only lines one box wide (the NOW
strip, a zoomed panel): `-` for a critical finding or a failure, `+` for good news.

## 3. Read the page

- **Header**: the health verdict (`● HEALTHY`, `▲ DEGRADED`, `■ CRITICAL`), the mesh's
  state, the time, the collection's duration, the discovery providers, then one row of
  counters, most important first: machines, sessions, claims, signals for you, active CI
  runs, open pull requests, the trunk's head and age, the last release with the commits since
  it, runtimes, linked runtimes, open reviews, untaken handovers and events per minute.
  `STALE` or `collector …` there means the numbers below are old.
- **Panels** carry their key in the title; that key zooms them:
  `n` now, `1` machines, `b` blackboard, `2` health, `3` network, `4` trends, `5` sessions,
  `6` cooperation, `7` GitHub, `8` work in flight, `9` signals, `0` sparklines,
  `k` coordination, `h` changes, `a` automation (self-hosted runners against the queue, MCP
  servers on this machine, recorded decisions).
- **The trunk** is whatever the repository's is (`main`, `master`, …), derived from
  `origin/HEAD` or GitHub and never assumed; findings and changes name it as it is.
- **NOW** is the line to read first: what is critical, one line naming the warnings, and the
  newest changes (`+` good news, `-` bad news). **CHANGES** keeps every recorded change.
- A host marked `★` is this machine; a disk shown as `!NG` is below the 35 GiB a builder needs.
- A machine without numbers says why: `host key unknown`, `key refused`, `timeout`,
  `tailnet offline`, `no probe`.
- In work in flight, `!` is a blocked session and `~` one that holds claims with no progress
  for 30 minutes; they sort first. `z` folds a machine's task sessions that have been idle
  for a day. In signals, `»` is addressed to you.
- `… N more · key K shows all` closes a list longer than its box.

## 4. Act on what it shows, elsewhere

The page only reads. A red run on the trunk is followed with `majordomus monitor` and the
integrator skill; a loaded machine is left alone by new builds; a conflicted claim is
settled with the sessions that hold it. Record nothing from the page in the repository but
what a person decides from it. A queue with no runner online is the runners' host to look
at, not the pull requests waiting in it.

The same model is the capability `mesh.overview` (MCP `majordomus_mesh_overview`,
`GET /api/v1/mesh/overview`), so a screen or an agent can read it without the page. The
manual is [`docs/MONITOR.md`](../../../../docs/MONITOR.md), "One page of the whole mesh"; the
flags are in [the CLI reference](../../../../docs/generated/cli.md), `mesh top`; the
landing page and `README.md` link the command.

# Output

One page per refresh: the header and the keyed panels, every line the same width, with
no text before or after it in a transcript. In watch mode the same page with colours and a
key line, until `q`.
