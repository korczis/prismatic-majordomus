---
schema: adr/v1
id: adr-0252
kind: adr
title: "The completion policy composes in scoped layers inside .ai and admits audited waivers"
status: proposed
date: 2026-12-10
tags:
  - completion
  - evidence
  - governance
related:
  - file:share/completion.yaml
  - file:.ai/repo/adrs/0030-a-task-owes-obligations-and-evidence-goes-stale.md
  - file:.ai/repo/adrs/0061-a-gate-s-verdict-is-evidence-and-a-rule-the-repository-enfor.md
  - file:.ai/repo/adrs/0107-completion-discharges-obligations-and-never-decides-whether-an-intent-is-satisfied.md
  - file:.ai/repo/adrs/0208-the-product-s-value-is-stated-as-the-false-dones-its-finish-caug.md
  - file:.ai/repo/rules/project/completion-never-decides-satisfaction.v2.md
  - file:.ai/repo/rules/project/context-locality.v1.md
  - file:.ai/repo/project/intents/the-completion-policy-composes-in-layers.yaml
  - file:.ai/repo/project/critiques/the-completion-policy-composes-in-layers.yaml
provenance:
  origin: authored
  derived_from:
    - file:share/completion.yaml
    - file:apps/majordomus-cli/src/capability/builtin/gates.rs
    - file:.ai/repo/project/critiques/the-completion-policy-composes-in-layers.yaml
---

# 252. The completion policy composes in scoped layers inside .ai and admits audited waivers

## Context

On 2026-12-10 the owner pasted an architecture brief, "Majordomus DoD: Declarative Definition
of Done Engine". It asks for one declarative, hierarchical, composable and machine-evaluated
definition of done, which no consumer may reinterpret and which answers four questions for
every "done": what was required, why, how it was checked, and which evidence confirms it.

The repository already has the core of this. `share/completion.yaml` calls itself "the one
definition of done". It lists the questions a task must answer before anybody may call it
finished, each with the source that answers it: an obligation, a gate, the change set,
convergence, a closing reading or `elsewhere:`. Its judge is `gates.completion`, read by
`check` and `finish` (`lib/gates.sh`) and served at `/api/v1/gates/completion` and as the MCP
tool `majordomus_completion`. `gates.policy` serves the policy itself. Its states are pass,
fail, stale, blocked, queued, exempt and unknown. Path-based implication already exists as
`gates::implied`. `finish` evaluates the finish contract (`verification.finish_requires`),
which is a doctrine bundle, and unknown keys are refused.

A first draft of this decision proposed a new `dod/v1` kind, a `.ai/repo/dod/` section, a
`DOD.md` alias anywhere in the tree and a `majordomus dod` namespace. Its adversarial
critique (`.ai/repo/project/critiques/the-completion-policy-composes-in-layers.yaml`) showed
that this would be a second definition of done beside `share/completion.yaml`, a new noun for
an existing concept, a document outside `.ai/` against the context model, a registry
collision between a kind and a builtin module of the same name, and a reversal of ADR
0030's input-based staleness. That draft is withdrawn.

What the brief asks that the policy lacks is narrower:

- **Scoped layers.** The policy is one file. A module, a profile or an environment cannot
  add questions of its own.
- **Audited waivers.** A question whose answer is refused cannot be waived on the record.
- **Row-by-row explanation.** Each answer should name the layer that declared its question,
  how it was inherited, its source, its evidence and its verdict.
- **Visibility.** The verdict should be visible on the Cockpit and in the provider
  bootstraps, not only on the command line, the API and MCP.

## Decision

1. **One definition of done, extended in place.** `share/completion.yaml` stays the one
   definition of done, and `gates.completion` stays its one judge. Nothing here adds a
   kind, a section, a namespace or a second command-line answer. The words are the ones
   `docs/CONCEPTS.md` already defines: the completion policy and the finish contract.
2. **Layers live inside `.ai/`.** A repository adds questions in layers under `.ai/repo/`.
   Each layer is scoped by the context resolver's `paths` and `tracks` and composed by that
   resolver's rules (ADR on context resolution; rule `project.context-locality`), so no
   document outside `.ai/` declares completion. Composition is additive. A layer adds
   questions and never removes or weakens one it inherits, and a contradiction is
   reported with the provenance of both.
3. **Today's verdicts are the baseline.** The distributed policy is the baseline layer, and
   with no repository layer every task gets exactly the verdict it gets today: queued
   answers are reported as unverified and do not refuse; fail, stale and blocked refuse as
   they do now. The existing GateStatus words stay, and `waived` is added.
4. **Staleness is recomputation (ADR 0030).** Evidence is stale when the inputs it declares
   changed since the commit it was recorded at. A head that moved by a commit outside those
   inputs leaves it current. No commit-based rule replaces this.
5. **Waivers are records.** A waiver names the question, the task or scope, its author, its
   reason and its expiry. It turns a refusing answer into `waived`. An expired waiver
   refuses. A baseline question the policy marks unwaivable refuses every waiver.
6. **Subjects.** The first version judges the task, which is what `finish` judges. A layer
   question may read the intent engine's derived state but never decides an intent's
   satisfaction (ADR 0107, rule `project.completion-never-decides-satisfaction`). Release
   readiness stays with I3208.
7. **Explanation and visibility.** `gates.completion` answers, for each question, the layer
   that declared it, its inheritance chain, its source, its evidence and its verdict. Every
   surface projects that answer from the capability declaration, the Cockpit included. The
   generated provider bootstraps gain one sentence: before claiming completion, read the
   completion report and report its verdict.

## Consequences

- One definition of done stays one: a question added in a layer appears on every surface
  with no surface edited, and no second list grows.
- The equivalence of the baseline is a test: the cases that judge completion today (131,
  578, 895, 275) and the `gates` unit tests pass unedited.
- Waivers give the owner's exceptions a record with an expiry, instead of an edit to the
  policy or a bypass.

## Alternatives considered

- A new `dod/v1` kind with a `majordomus dod` namespace: rejected by the critique. It
  would be a second definition of done, a new noun, and a kind whose module collides with
  a builtin.
- A `DOD.md` anywhere in the tree: rejected, because completion is declared inside `.ai/`
  like every other layer document.
- Commit-bound staleness: rejected, because every docs-only or recording commit would make
  all evidence stale (ADR 0030, ADR 0087).
