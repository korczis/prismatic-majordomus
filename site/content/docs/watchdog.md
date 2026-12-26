+++
title = "The watchdog"
description = "the watchdog: which waiting work is stalled — a run on master, a release or landing carrier, a mesh claim, an unreleased landing — each against its own deadline, the one safe retry, escalation to the owner off the watched host, the carrier helper, and where it runs durably"
weight = 69
[extra]
source = "docs/WATCHDOG.md"
+++

{% raw %}

`majordomus watchdog` says which waiting work is stalled, on what evidence, and does the one
bounded thing about it: a single retry of a step that is safe to repeat, then an escalation to
the owner on a channel that does not share a host with what it watches. It is the core of
I3182 (one read of which work is stalled) and I4009 (`/watchdog`).

## Why it exists

Every mechanism that acted before it was limited to its own surface. A mesh claim lapses
without progress (I3990), a lease follows queue progress (I3991), a test case or a job times
out. Nothing turned a long silence into an alert, and `majordomus monitor` dropped every run
that had not finished. Three stalls of 2026-12-03 and 2026-12-04 were each found by a person:

- master's `validate` run waited about twenty hours in GitHub's queue;
- the v1.5.0 release carrier, a detached script under `~/.cache/majordomus-seat-*/`, sat
  eighteen hours in `waiting for master ci`. Its stage timeouts were 4 to 12 hours, it only
  died into a local log, beat nobody and held no claim;
- the release currency's `OVERDUE` line showed only when somebody ran `majordomus brief`.

`test/fixtures/watchdog/stalls-20261203.json` replays them, and case 4009 holds the watchdog
to finding all three.

## The model

One rule per system, never one lease for everything (the codex advisor's review, reasoning
record `consultation-20261204T122744844Z-aba895`). Each kind of waiting work has its own done
signal and its own deadline per state:

<div class="overflow-x-auto" tabindex="0">

| kind | state | deadline | done when |
|---|---|---|---|
| `trunk_run` | queued (any workflow) | 2 h | GitHub reports the run completed |
| `trunk_run` | running, a check (`validate`, ...) | 4 h | same |
| `trunk_run` | running, a release | 6 h | same |
| `trunk_run` | running, a deploy (`pages`) | 2 h | same |
| `carrier` | the state it declares | its declared deadline, else 3 h | it records its end |
| `claim` | suspended | the mesh's own ttl (I3990) | it is released |
| `release` | landed, unreleased | 6 h, the release currency's bound | a release is tagged |

</div>


`majordomus watchdog status` prints this table with every answer, from the same declaration
the judgement uses (`apps/majordomus-cli/src/watchdog/model.rs`).

Progress proves liveness, a heartbeat does not. A run's state begins when it is created
(queued) or started (running), never when GitHub touches its `updated_at`. A carrier that
records the state it is already in keeps the moment it entered it, so one that beats every
minute in `waiting for master ci` for a day is overdue.

The deadlines are generous on purpose. A deadline starts an escalation and, for a step that
is safe to repeat, one retry; it never kills anything. The slowest healthy shard seen ran two
hours on a slow runner, so a running check gets four.

Each finding is `waiting`, `failed`, `orphaned` (its process is gone and it never recorded
its end) or `overdue`, with its age, its deadline, the evidence that decided it, the command
that shows it again and what `act` would do. A source that cannot be read — `gh` missing, no
mesh in this process — is listed with its reason, never answered as quiet.

## What it does

`majordomus watchdog act` reads as `status` does and then:

1. **Recovers, once.** A failed run on master whose workflow has not passed since, which is a
   check (not a release, not a deploy) and whose first attempt it is, gets one
   `rerun-failed-jobs`. GitHub's attempt counter and this machine's ledger
   (`<state dir>/watchdog/ledger.json`) both bound it to one. A release or a deploy is never
   rerun: a second publish is worse than a stall.
2. **Escalates the rest, once per state.** Every overdue, orphaned or failed finding not
   escalated before goes into one comment on the open issue labelled `watchdog` (opened when
   there is none), naming the repository's owner (or `--mention`), with a hidden marker per
   finding. The `stalled` label is on that issue while anything is stalled and comes off once
   nothing is. When the process holds the mesh — the command asks the checkout's server when
   one serves it — each escalation is also a review request in the mesh journal, which every
   linked machine's `majordomus monitor` shows.

A finding's key changes when the work changes state, so a run that moves from queued to
running and stalls again is escalated again; one that stays stalled is said once, whether
the next run is on this machine (the ledger) or on a fresh runner (the markers).

`--dry-run` says what it would do and touches nothing.

## Carriers

A release or landing carrier runs each of its states under the watchdog:

<!-- majordomus:unrun a carrier's states wait on master's CI and a release; case 4009 runs `carry` with a short command and deadline -->
```sh
majordomus watchdog carry --name release-v1.6.0 --state "waiting for master ci" \
  --deadline 4h --claim CHANGELOG.md -- scripts/wait-for-master-ci
majordomus watchdog carry --name release-v1.6.0 --state "tagging" --deadline 30m \
  --last -- scripts/release-tag
```

`carry` records the state with its deadline and its process, claims the paths exclusively on
the mesh under the session `carrier-<name>` (and stops with exit 75 when somebody else holds
them), beats `majordomus mesh beat` every minute while the command runs, and when the command
outlasts its deadline escalates exactly as `act` would — it does not kill it unless
`--kill-after` says so. A command that fails is escalated with its exit code, and `carry`
exits with that code. `--last` records the carrier done and releases the claim when the last
state succeeds. `majordomus watchdog carrier` records a state without running anything, for a
carrier that runs its own steps.

The record lives in this user's state directory (`<state dir>/carriers/<name>.json`). Another
machine cannot read it, which is why the carrier also claims and beats: if the carrier's
machine dies, its exclusive claim reads suspended on every linked machine (I3990), and their
watchdogs escalate that.

## Where it runs

Durably, never in a chat session:

- **GitHub's schedule.** `.github/workflows/watchdog.yml` runs `watchdog act` four times an
  hour (model `.ai/repo/ci/watchdog.yaml`). It sees failed and slow runs, the release
  currency and stalls reported by carriers, and escalates from GitHub.
- **The hub, off GitHub.** The scheduled job waits in the same queue it would watch, so a
  starving queue starves it too. The hub runs the same command as a service:
  `apps/majordomus-cli/assets/watchdog/majordomus-watchdog.service` and `.timer` for systemd
  (`systemctl --user enable --now majordomus-watchdog.timer` after copying both to
  `~/.config/systemd/user/`), or `cz.majordomus.watchdog.plist` for launchd. Each watcher
  watches the other's host.

The monitor reads the same deadlines: an unfinished run past its deadline is a `run_overdue`
signal in `majordomus monitor` (`docs/MONITOR.md`).

## What it is not

- It never cancels, kills (except a `carry --kill-after`), merges or publishes.
- It adds no clock of its own to a mesh claim: suspension is the mesh's judgement (I3990).
- It does not yet wake a holder, hand its work over or reap what it left: those are the rest of
  I4009, which waits on ADR 0200 and I4005.

## Proof

- Unit tests: `src/watchdog` (the model, the sources, the act with a recorded channel, the
  carrier record), `src/capability/builtin/watchdog.rs` (the December stalls through the
  capability, and every durable runner runs `act`), `src/monitor/github.rs` (an unfinished run
  past its deadline).
- Case `test/cases/4950_the_watchdog_finds_the_stalls_of_december.sh`: the fixture through the
  command line, and a carrier whose command outlasts its deadline.
{% endraw %}
