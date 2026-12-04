---
schema: feature/v1
id: landing
kind: feature
title: A change lands on the master it was judged against, or it does not land
short_title: Landing
headline: Git decides how each pull request relates to the current master, the executor decides twice and lands by a compare-and-swap the forge enforces, a train of stacked heads pays one run of the checks, and a merge that would prove more than its head is refused before it lands.
summary: The integration executor observes the forge, decides each pull request's relation to master with git rather than the forge's mergeable flag, and lands one ready head at a time by a non-forced fast-forward, verifying the landing afterwards; stacked pull requests are a typed train the command line, HTTP, MCP and the Cockpit show; the merge-delivery gate reads a pull request's merge before it exists and refuses one that would move the committed delivery; and the GitHub projection of the plan is applied by the landing itself.
status: draft
weight: 35
domain: coordination
featured: false
areas: [coordination]
modules: [integration]
rules: [project.integration-follows-the-current-master, project.the-cooperation-model-is-the-owners-word, project.a-push-runs-what-ci-would-find-first, project.the-projection-is-applied-at-landing]
docs: [docs/INTEGRATION.md, docs/PLANNING.md]
adrs: [adr-0101, adr-0129, adr-0138, adr-0167]
related: [coordination, planning, ci]
tags: [integration, landing, trains, pull-requests]
---

## What it does

`majordomus prs status`, `prs explain` and `prs trains` read the queue of open pull requests
from one recorded observation of the forge, each with its disposition, the reasons and evidence
for it, its relation to master as git decides it, and, for a train, its position, its depth and
what it stands on. `prs drain` lands the first ready pull request by a non-forced fast-forward
of master after deciding twice on the same master and head, verifies that the forge shows it
merged and that master is what was decided, and records the landing. The landing seat's
combined tops are judged on the merged tree before they are pushed, the gate `merge-delivery`
refuses a pull request whose merge would prove a delivery the committed projection does not
say, and every push to master applies the GitHub projection of the plan.

## What it does not do

It does not pass `--admin`, force, squash or rebase. The executor does not build a train or a
combined top itself: whoever brings the heads up to date prepares a train, and a combined top
is the landing seat's act, recorded only by its pull request. `prs drain --continuous` stays
refused until five verified merges are recorded. ADR 0101, 0129, 0138 and 0167 are proposed;
the feature stays a draft until they are decided.
