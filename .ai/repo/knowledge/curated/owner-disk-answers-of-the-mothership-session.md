---
schema: knowledge/v1
id: owner-disk-answers-of-the-mothership-session
kind: knowledge
class: fact
title: "Owner answers 2026-12-01: reclaim idle worktree build output, and a one-off incremental build of the hub hardening below the 35 GiB floor"
description: "When a session asks whether a build may start below the floor, or what build output may be reclaimed"
status: verified
epistemics: decided
date: 2026-12-01
tags:
  - decision
  - disk
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/adrs/0055-disk-is-the-fifth-quantity-reclaimed-by-predicate-and-bounded-before-a-build.md
relations:
  - type: relates_to
    target: file:.ai/repo/adrs/0055-disk-is-the-fifth-quantity-reclaimed-by-predicate-and-bounded-before-a-build.md
---

# Owner answers 2026-12-01: build output reclaimed, and one build allowed below the floor

Both answers were given to session 9c610518-6835-4583-831b-570ee182640d (the Mothership
campaign) through AskUserQuestion. They are one-off decisions, not new floors.

## 1. Reclaim idle build output (about 14:35Z)

- **Question, verbatim:** "The I4927 security fix (a public hub never signs a remote stranger's
  MCP session into the replicated journal, and remote sessions are capped at 64) is written and
  rustfmt-clean, but cannot be committed. ADR 0224's commit hook needs an executable built from
  this tree, and this Mac has 33 GiB free, under the 45 GiB local-build floor. Ten idle worktree
  target/ dirs (none touched in 24 h, none open) are reclaimable, but the auto-mode classifier
  refused my rm. How should I proceed?"
- **Answer, verbatim:** "Reclaim idle outputs (Recommended)". The option read: "Approve deleting
  idle (>24 h, nothing open) worktree target/ dirs under prismatic-majordomus-wt and, if still
  short, a 6 h-idle prune of the shared build dir via the repo's sweep; report df before and
  after; then build and commit locally."
- **Done:**
  - 49 worktree `target/` directories were removed, each untouched for 24 h at depth 3 and
    with nothing open (`lsof`).
  - Free space went from 33 to 43 GiB.
  - The shared build directory held 1 GB and was left alone.

## 2. One-off build at 32 GiB (about 18:15Z)

- **Question, verbatim:** "The I4927 hub-hardening fix (keeps remote strangers out of the hub's
  signed journal; must land before #3344 trusts the hub key) has review fixes staged but needs
  one incremental rebuild of majordomus-cli in its existing worktree target so the commit hook
  passes. Free disk has hovered at 19-32 GiB for 3 hours (now 32; swap holds ~17 GB), under the
  35 GiB build floor. How should I proceed?"
- **Answer, verbatim:** "One-off build at 32 GiB (Recommended)". The option read: "Allow this
  single incremental `just build` in the I4927 worktree below the floor (it reuses its ~10 GiB
  target; adds roughly 1-2 GiB), then derive, commit, push and open the PR. No tests run
  locally; CI judges."
- **What it does not change:** the floor of rule
  `project.the-cooperation-model-is-the-owners-word` stays 35 GiB for every other build.

## The lesson

On this machine, swap can hold 17-25 GB of the disk for hours (`sysctl vm.swapusage`). A
session that only waits for the floor to return can wait for an afternoon. Measure swap first,
and ask the owner early.
