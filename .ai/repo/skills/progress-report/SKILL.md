---
schema: skill/v1
id: progress-report
version: 1
title: Draw the progress report from live answers
description: Draw the owner's progress report at the terminal's width from capability answers read at the moment of drawing — what production serves and whether it was verified there, the landing queue, the runners, the mesh and the task tree — so that no line is typed from memory and nothing unverified reads as done.
status: active
tags: [reporting, evidence, delivery, terminal]
related: [report-verification-state, integrator, deploy-site]
inputs:
  - the terminal's width in columns, and the repositories and lanes the owner asked to see
  - the capability answers read now — served, deploy.observed, integration.queue, integration.trains, integration.timings, release.currency, mesh.peers, blackboard.snapshot, intent_realization
  - the production checks this session ran, each with its served commit before and after and its exit code
outputs:
  - one report, every line at most the terminal's width, every fact traceable to the answer or check it came from
  - below it, in prose, what changed since the previous report and what waits on whom
---

# Purpose

The owner asks for the state of the work again and again, often every few minutes, and reads
it at a glance in a terminal pane. A report drawn from memory drifts within the hour: an ETA for
a build that never started, a "pending" that is a cancelled run, a feature called live that
production never served. This skill draws the report only from answers read at the moment of
drawing, and draws every step that no answer proves as not done.

It is the interim backend of the delivery screen I5144 plans for `majordomus mesh top`
(ADR 0245). When `mesh top --screen delivery --once --width N` exists, this skill runs it
instead and keeps only its rules.

# When to use

- The owner asks for a progress report, a status, or "where does it stand", in any language.
- A loop re-renders the report on each tick.
- Before a handover, as the snapshot its "Current State" quotes.

# Procedure

1. **Read the width.** Use the columns the owner's pane has (a chat pane beside the Mesh pane is
   about 150; draw at most 146). Never wrap a line: shorten it.
2. **Read every fact now**, each from its source, never from an earlier report:

   | Panel | Read from |
   |---|---|
   | what production serves | `served`, `deploy.observed`, the deployment's own `/api/v1/live` or `revision.txt` |
   | the pipeline to production | the workflow runs of the served-to-be commit (validate, provider, pages) |
   | GitHub's own Pages build | the `pages-build-deployment` run's status, never the Pages builds API |
   | the landing queue | `integration.queue`, `integration.trains`; each pull request's workflow runs |
   | the runners | queued and running runs, the self-hosted runners' state, `integration.timings` |
   | the release | `release.currency`, the tag, the release workflow's run |
   | the mesh | `mesh.peers` (load, memory, disk per machine), `blackboard.snapshot` |
   | the task tree | `intent_realization` for the intents in hand, and this session's production checks |

3. **Draw the panels** in a frame of the width: pipeline, landing queue, each further lane the
   owner named (another repository's trunk against what its production serves), mesh, task tree.
4. **Below the frame, in prose**, say what changed since the previous report, what is blocked and
   on what, and the next thing that will wake the loop.

# Rules

- **A fact is read, never remembered.** A value from an earlier report is redrawn only after it
  is read again.
- **Done means served and verified.** A step is drawn done only when production serves the
  commit and a check ran against it from another host than the server, with the served commit
  equal before and after the check. Merged, green or deployed alone draws as not done.
- **A pull request's state comes from its workflow runs**, not from the check-run rollup, which
  counts only the checks that exist yet and reads SUCCESS while validate is still pending.
- **A queued run is not a building one.** The Pages builds API says "building" for a build
  whose run waits for a runner; draw the run's own status, and no ETA for a run that has not
  started.
- **A cancel is not a failure, and a failure is not a cancel.** Name which jobs failed; a red
  rollup made of cancelled jobs says so.
- **An inference is marked as one.** A cause that is concluded rather than read (for example
  hosted runners throttled for a heavy account) carries "inferred".
- **Another repository's lane** compares its trunk with the revision its production serves and
  names who published it when no workflow did.
- **No secret, token or private path** enters the report; client work is never named.

# Output

```
╭─ PROGRESS 13:20 CET · <lanes> ─────────────────────────────────────────────╮
│ PIPELINE  <commit> → production                                           │
│   served now   <site> <commit>   <app> <commit>   target <commit>        │
├─ LANDING QUEUE ────────────────────────────────────────────────────────────┤
│  #  PR     head      state     what                     proof after it lands│
├─ <OTHER LANE> ─────────────────────────────────────────────────────────────┤
├─ MESH ─────────────────────────────────────────────────────────────────────┤
├─ TASK TREE ────────────────────────────────────────────────────────────────┤
│  ✓ done and verified   ◐ in flight   ◌ not started or not proven          │
╰────────────────────────────────────────────────────────────────────────────╯
```
