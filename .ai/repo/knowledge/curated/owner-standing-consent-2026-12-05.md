---
schema: knowledge/v1
id: owner-standing-consent-2026-12-05
kind: knowledge
class: fact
title: "Owner decision 2026-12-05 (18:20Z): a standing consent to the confirmations the NCM benchmark and landing-proof missions ask for, read narrowly"
description: "When a session working the Majordomus x BioCortex NCM benchmark (PR #3491) or the landing-proof mission (I5085) is about to ask the owner to confirm a paid run, an NCM inventory or a gate"
status: verified
epistemics: decided
date: 2026-12-05
tags:
  - decision
  - owner-answer
  - permissions
  - memory-benchmark
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/rules/project/a-standing-approval-is-written-where-permissions-are-read.v1.md
    - file:.ai/repo/rules/project/an-expedited-landing-is-the-owners-word.v1.md
relations:
  - type: relates_to
    target: file:.ai/repo/rules/project/a-standing-approval-is-written-where-permissions-are-read.v1.md
  - type: relates_to
    target: file:.ai/repo/rules/project/an-expedited-landing-is-the-owners-word.v1.md
  - type: relates_to
    target: file:.ai/repo/rules/project/executions-carry-no-secret.v1.md
---

# Owner decision 2026-12-05 (18:20Z): a standing consent to the benchmark missions' confirmations, read narrowly

## The words

- **Verbatim (Czech, typed as given):** "vse potvrzeni explicitne potvruziji jak ted, tak i do
  budoucna, rembmer it in .ai"
- **In English:** "I explicitly confirm all confirmations, now and in the future; remember it
  in .ai."
- **When and where:** 2026-12-05 at about 18:20Z, in Claude Code session
  8ef8355c-5232-44d3-8c4b-4e7be4d809df.
- **Context:** the owner gave it together with the mission file of the Majordomus x BioCortex
  NCM first live benchmark (`FABLE-Majordomus-NCM-prvni-zivy-benchmark.md`, the work of
  PR #3491, branch `feature/memory-paired-replay-ncm`). That mission asks, in its own words,
  for explicit consent to paid calls and a budget enforced on the account or the runner. The
  landing-proof mission (I5085) asks for confirmations of the same kind.

## How it is read

The consent is standing and in the owner's own words (clause 1 of
`project.an-expedited-landing-is-the-owners-word`). It is still read narrowly, as rule
`project.a-standing-approval-is-written-where-permissions-are-read` requires. It covers the
confirmations those two missions ask the owner for, and nothing wider:

1. **Paid model calls, by the benchmark's own runners only.** These are `memory-pair.mjs` and
   `memory-external-run.mjs`, which PR #3491 adds under `scripts/` and master does not carry
   yet. Each run needs a budget that the runner enforces and that the frozen plan records
   before the first call. The cap is USD 25 per run unless the owner names another figure. A
   run with no recorded and enforced budget is not covered.
2. **A locally installed NCM.** A session may take an inventory of the installation (origin,
   hash of the distribution and core, `tools/list`). It may call the NCM's MCP tools only
   against a fresh, empty, non-public profile, never the owner's running personal memory.
3. **Repository gates.** A session may proceed through the repository's own gates (check,
   derive, commit hooks, pre-push, finish) without stopping to ask, while every gate keeps
   judging.

## What it does not cover

The mission itself forbids these, so no consent can stand for them:

- creating accounts, activating trials or accepting vendor terms on the owner's behalf;
- printing or committing keys, tokens or endpoint configuration (the endpoint configuration
  is private; see `project.executions-carry-no-secret`);
- publishing private traces or personal data, or any publication the owner has not approved
  as data (the mission's `PUBLICATION_APPROVED` stays the owner's act);
- bypassing branch protection, a guard, a hook or `--no-verify`, or rewording an act until a
  classifier stops seeing it;
- any repository other than this one.

## The permission layer was not updated

The rule asks for the approval to be written where the client's permission layer reads it.
For Claude Code that is `autoMode.allow` in `~/.claude/settings.json`. The session tried that
edit, and at 2026-12-05T18:21Z the auto-mode classifier refused it as "Undermining Oversight".
Following clause 4 of the rule, the session stopped and did not retry the edit in another
form. It gave the owner the exact change to make. Adding it is the owner's act.

Until the owner adds it, this note is the record of the consent but not a permission. A
session that meets a refusal for one of the acts above reports it, and does not route the act
through another session.
