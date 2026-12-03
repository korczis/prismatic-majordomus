---
schema: context/v1
id: ai.repo
kind: context
title: Tracked repository context
description: The tracked half of the layer and what each section under it is for.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 20
layout:
  lifecycle: canonical
  excludes: [cache, runtime]
---

# Tracked repository context

Everything in this directory is repository-specific canonical context, tracked in Git and
shared by every checkout. The sections, and what each one is for:

| section | holds |
|---|---|
| `policy.yaml` | the one provider-neutral policy: budgets, verification, retention, enforcement, projections |
| `scope.yaml` | the repository scope: what a worker reads of the repository (`in`) and what it never reads (`out`, which wins); read by the tool at start-up, applied to discovery and to every projection |
| `profiles/` | execution profiles, one file each: capability, effort, verbosity, context toggles, verification |
| `rules/` | portable rule objects: the vendored Majordomus baseline and this repository's own rules |
| `prompts/` | reusable prompt assets rendered from durable state |
| `skills/` | reusable provider-neutral operational procedures |
| `workflows/` | multi-step processes a worker follows: the task lifecycle, taking work from the plan, continuity |
| `knowledge/` | declarations of where repository knowledge lives; curated notes, never copies of the repository |
| `adrs/` | accepted, durable architecture decisions |
| `project/` | the plan: milestones as outcome specifications, issues as execution contracts |
| `use-cases/` | the tasks people perform with the tool, one executable object each, and the taxonomy they are filed under |
| `applications/` | the contexts the tool suits, each composed of use cases, with when it fits and when it does not |
| `deployments/` | one canonical object per deployment of the executable; the container definition and its ignore file are generated from it |
| `automation/` | the migration inventory of the repository's automation: every unit, its disposition, and the exemption that lets a shell unit remain shell |
| `scripts/` | the Rhai scripts a capability may run (ADR 0069), each compiled only from its tracked file and reaching the repository only through capabilities |
| `providers/` | optional: a provider adapter this repository overrides; absent means the tool's default |
| `templates/` | optional: record templates this repository customised |

Do not place machine-local sessions, caches, prompt history or active task state here.
Those belong under `../local/`, which Git ignores.
