---
schema: knowledge/v1
id: machine-slots-are-mkdir-directories-every-caller-shares
kind: knowledge
class: fact
title: "Owner decisions 2026-11-25 and the design they ordered: a machine slot is a mkdir directory every caller shares, owned by a majordomus-owner/v1 record, reclaimed only when its holder is proven gone, and released only by its holder"
description: "When a session asks why machine.slot keeps its slots as directories plain scripts also mkdir, what majordomus-owner/v1 holds, when a slot is reclaimed or released, why a script's owner line is judged by a ten-minute rule, which options were rejected and what the advisors said, or where the owner ordered the session lessons to become generic Majordomus work"
status: verified
epistemics: decided
date: 2026-11-25
tags:
  - decision
  - owner-answer
  - machine-slot
  - coordination
provenance:
  origin: extracted
  derived_from:
    - file:apps/majordomus-cli/src/machine_slot.rs
    - file:apps/majordomus-cli/src/owner.rs
    - file:.ai/repo/project/issues/I4006.yaml
    - file:.ai/repo/project/issues/I4670.yaml
relations:
  - type: relates_to
    target: file:.ai/repo/rules/project/the-cooperation-model-is-the-owners-word.v2.md
  - type: relates_to
    target: file:lib/machine_lock.sh
---

# Owner decisions 2026-11-25: turn one session's lessons into generic Majordomus work

## The owner's answers, verbatim

Both answers were given in session 7709ab47-7786-494d-bbcc-679b293569a7 (Claude Code), a
multi-session run on one shared workstation.

**First answer**, through AskUserQuestion, at about 06:50 CET. The question, translated from
Czech:

> "Yes. From this session I've distilled these generic lessons for prismatic-majordomus (nothing
> OpenTTD-specific). Which should I implement there? (Each one first as a design for review,
> then implementation with tests in that repo's own workflow.)"

The options were "Build slots and locks", "Owner answers in the repo", "Plan ↔ merged PRs" and
"Baseline-relative gates". The owner selected all four and added free text, verbatim:

> "porad se s ostatnimi ai/llm, na vice pruchodu a vymslete nejlepsi reseni"

That means "consult the other AIs/LLMs, in several passes, and work out the best solution".

**Second answer**, at about 07:40 CET, verbatim:

> "muzes na zaklade vseho z teto sesion, z lessons learned, obecne / dynamicky zlepsi
> ~/dev/prismatic-majordomus /evolve it? proste pouzit to co jsme se naucili zde, v tomto
> projektu pouzit ke zlepseni generickeho majordomus?"

That means "Based on everything from this session and its lessons learned, can you generically and
dynamically improve prismatic-majordomus, evolve it? Simply use what we learned here, in this
project, to improve the generic Majordomus."

This record carries the first lesson, build slots and locks. The resource governor of the second
answer is part of the same lesson: load and disk thresholds, a wait for capacity, and an
inventory of reclaimable build outputs. The other lessons are recorded by their own changes.

## The owner's earlier reclaim rule, also 2026-11-25

A session asked through AskUserQuestion in session 9ae82e7a-b0e4-44c0-a305-9c69cd1acf6a, and the
owner answered "Remove it + auto-reclaim fix (Recommended)". The workspace's coordination rule
records it. Anyone may remove a slot when all three of these hold:

- its owner line names a pid;
- no process has that pid;
- the owner file is more than ten minutes old.

The reclaim is logged first. A slot whose line names no pid, or whose pid lives, stays its
owner's. `owner::judge_legacy` is that rule in code, and `legacy_reclaim_after_seconds` (600)
is its number.

## What happened (anonymised)

In one day on one workstation, three build slots were found dead or without an owner, and each
blocked every build:

- a script crashed after its `mkdir` and before its owner line;
- a holder's pid died and its slot and lock stayed;
- a derive waited 80 minutes at 0% CPU behind a dead slot.

Peers kept asking each other whether a slot was theirs. A session polling every 30 s lost the
slot three times to faster pollers. A peer reclaimed a slot whose holder was alive, and the
holder's exit trap then removed the reclaimer's owner file. An allocation call failed after 22 s
with "os error 35". That is a socket read timeout on macOS, and the error named neither the
bound nor a holder.

## The design, and how it was reached

Three options were written down:

- **A.** Count holders in a separate flock-guarded store, and count the script directories
  read-only. #2397 did this as built.
- **B.** Make the `mkdir` directory the slot for every caller.
- **C.** Keep the slots in a daemon's memory.

They were reviewed in two rounds by three reviewers:

- codex (CLI, read-only sandbox);
- the peer session that mapped the lessons onto the plan;
- a fresh-context Claude reviewer.

The repository's advisor plan also selected chatgpt and gemini. Both consultations failed: HTTP
401, and a client that is no longer supported. Both failures are recorded with
`majordomus reasoning`.

**Every reviewer chose B.**

- A double-admits: a script never takes the flock, so the tool and a script can both see
  "1 of 2" and both start.
- C contradicts ADR 0224, and nobody can build while the server is down.

**Taken from the critique:**

- **Admission by rename that never replaces.** The tool writes both owner files into a staging
  directory and renames it into place (`renamex_np(RENAME_EXCL)`, `renameat2(RENAME_NOREPLACE)`).
  A plain rename replaces an empty directory, which is a script's slot between `mkdir` and
  `echo`. A filesystem without the call falls back to `mkdir`, writes the line first, and says so
  in `taken_by`.
- **A random token in the record**, and release by compare-and-delete in place. Release does not
  rename the slot aside: that would leave a moment in which a script's `mkdir` could take it.
- **Death proven by pid, start time and boot.**
  - A script's line whose pid started after the line was written names a reused pid.
  - A pid that is alive is never reclaimed for its age.
  - A holder of another host is judged by its heartbeat alone, and is never reclaimed by this
    change.
- **Reclaim under the flock, logged whole before the removal**, one `O_APPEND` line per reclaim.
  The owner files are re-read just before removal, and a slot that changed, or holds any other
  file, is left and logged as `left`.
- **A flock with a deadline.** The holder writes its pid into the lock file, so a timeout names
  who is inside. The same applies to "os error 35": a wait answers its bound and its holders, not
  a raw error.
- **Slot numbers taken from N downwards**, so that a script convention's low numbers stay free
  longest. Directories numbered above N count as held until they are released.
- **The disk floor refuses at once**, because disk does not free itself. Load is reported in
  status and is not an admission veto yet: load average lags and is mostly the agents
  themselves.
- **The scope.** This change lands the primitive, the shared record, the log and status.
  - Unifying the derive lock, the offload host queue and the worktree lock is a follow-up. It
    depends on I4006 and I4712.
  - The derive lock's shell reclaim already compares the owner line before it removes the lock.

**Rejected, and why:**

- **The reclaim journal of intent and outcome, with rename-aside and restore** (pass 1 of this
  design). The rename window lets a script take the name, and a failed restore would leave two
  holders on one slot. An in-place compare-and-delete under the flock leaves a race only with a
  person reclaiming by hand.
- **Cutting the optional owner fields** (codex). The service record of the liveness work (I4742)
  builds on `resource`, `stop`, `pgid` and the launcher fields, so they ship now rather than as a
  second type later.
- **One shared prefix with N from the policy.** The workspace's script slots promise two heavy
  builds, while the policy allows five builders. One class has one N. So the tool's slots are
  `.machine-slot-<k>` by default, and `status --prefix .build-slot-` reads the script slots.

## Open for the owner

- **Ownerless slots.** A slot directory with no owner file at all is kept and reported. Should it
  be reclaimed after a declared age? The rule above covers only a line that names a pid.
- **The disk floor (answered 2026-11-28).** The owner chose "35 GiB lokálně hned": the policy's
  `machine.heavy_work.min_free_gib` is 35 on the local machine now. A CI runner keeps
  `MAJORDOMUS_MIN_FREE_MB`, and a declared offload host is admitted by its own queue and its
  `min_free_gib`, so its derive runs with `MAJORDOMUS_MACHINE_SLOT=off`.
