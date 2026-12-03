---
schema: skill/v1
id: mesh-monitor
version: 1
title: Watch the whole mesh on one page
description: Keep one page in front of a person that shows every machine, runtime, session, claim, pull request and CI run of the mesh, refreshed every minute, either full screen with keys and colours or as a plain page sized to a transcript.
status: active
tags: [mesh, monitor, read-only, terminal, operators]
related: [report-verification-state, integrator]
inputs:
  - the installed majordomus release on PATH (or MESHMON_MAJORDOMUS), whose server is enrolled in the mesh
  - gh signed in to the repository, git, and tailscale when machines are named by the tailnet
  - optionally MESHMON_SSH, a comma-separated list of hosts that answer ssh in batch mode, for their load, memory and disk
  - optionally MESHMON_ALIASES (long=short,...) to shorten host names on the page
outputs:
  - one page, exactly the size of the terminal less its margins, with numbered panels and a health verdict
  - a minute-by-minute history under the user's state directory, which the trends and sparklines draw from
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
$ scripts/mesh-monitor --watch                  # refresh every 60 s, redraw every second
$ MESHMON_SSH=hub-1,hub-2 scripts/mesh-monitor --watch --interval 30
$ just mesh-monitor --watch
```

It opens the terminal's alternate screen, so leaving it gives the shell back unchanged.
The keys are on the last line; `?` explains them and the health rules. The page follows the
terminal's size on every redraw, and when the program file changes on disk the running
monitor restarts itself into the new version.

## 2. In a chat transcript, once a minute

Run the one-shot form every minute and reply with its output only, in one `diff` block, so
that critical lines show red and lines of only good news green (a chat shows no other
colour); without `--diff-colour`, use a `text` block:

```console
$ scripts/mesh-monitor --diff-colour            # sized to the terminal above it, less margins
$ scripts/mesh-monitor --width 160 --height 45  # a fixed size
$ scripts/mesh-monitor --zoom 8                 # one panel as the whole page
```

A transcript cannot be cleared, so each reply is exactly one page: the program finds the
terminal of the session that called it and leaves room for the prompt and status lines.

## 3. Read the page

- **Header**: the health verdict (`● HEALTHY`, `▲ DEGRADED`, `■ CRITICAL`), the mesh's
  state, the time, the collection's duration, the discovery providers, then one row of
  counters, most important first: machines, sessions, claims, signals for you, active CI
  runs, open pull requests, master's head and age, the last release with the commits since
  it, runtimes, linked runtimes, open reviews, untaken handovers and events per minute.
  `STALE` or `collector …` there means the numbers below are old.
- **Panels** carry their number in the title; that number zooms them:
  `1` machines, `2` health, `3` network, `4` trends, `5` sessions, `6` cooperation,
  `7` GitHub, `8` work in flight, `9` signals, `0` sparklines.
- A host marked `★` is this machine; a disk shown as `!NG` is below the 35 GiB a builder needs.
- In work in flight, `!` is a blocked session and `~` one that holds claims with no progress
  for 30 minutes; they sort first. In signals, `»` is addressed to you.
- `… N more · key K shows all` closes a list longer than its box.

## 4. Act on what it shows, elsewhere

The page only reads. A red master run is followed with `majordomus monitor` and the
integrator skill; a loaded machine is left alone by new builds; a conflicted claim is
settled with the sessions that hold it. Record nothing from the page in the repository but
what a person decides from it.

# Output

One page per refresh: the header and the numbered panels, every line the same width, with
no text before or after it in a transcript. In watch mode the same page with colours and a
key line, until `q`.
