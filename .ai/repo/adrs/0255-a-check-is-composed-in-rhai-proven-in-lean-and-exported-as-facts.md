---
schema: adr/v1
id: adr-0255
kind: adr
title: "A check is a contract: composed in Rhai over typed capabilities, its predicate modelled and proved in Lean 4, its facts exported Prolog-ready, benchmarked, and projected to every surface"
status: proposed
date: 2026-12-10
tags:
  - automation
  - capabilities
  - verification
  - architecture
related:
  - file:.ai/repo/adrs/0069-a-capability-may-be-scripted.md
  - file:.ai/repo/adrs/0004-canonical-architecture-and-performance-truth.md
  - file:.ai/repo/adrs/0027-a-command-is-declared-once-and-every-surface-is-a-projection.md
  - file:.ai/repo/project/milestones/automation.yaml
  - file:.ai/repo/project/intents/repository-automation-is-typed.yaml
  - file:.ai/repo/knowledge/curated/rhai-is-not-an-os-sandbox.md
  - file:.ai/repo/knowledge/curated/rhai-limits-are-not-a-clock.md
  - file:.ai/repo/project/issues/I1801.yaml
  - file:.ai/repo/project/issues/I5143.yaml
provenance:
  origin: authored
  derived_from:
    - session:32b7c1e9-be52-44e9-b391-9e1ec2f0c040
    - file:.ai/repo/adrs/0069-a-capability-may-be-scripted.md
---

# 255. A check is a contract: composed in Rhai, proved in Lean 4, exported as facts, benchmarked, on every surface

## Context

On 2026-12-10 (session 32b7c1e9-be52-44e9-b391-9e1ec2f0c040, about 01:35Z) the owner wrote:
"cil je vse udelat composeble, composed rhai, lean4 covered, prologready, be chmarkde,
ui/mcp ex[psed. etc". Minutes later the owner added: "vse se jiz v ~/dev/**/.ai/**/*.md
resilo a to mnohokrat". Both quotes are verbatim, and the second says that this ground has
been covered before. This record therefore builds on what exists and invents nothing beside
it.

What exists:

- **Here.** ADR 0069 (proposed) decides that a capability may be scripted. A Rhai script
  inside the executable orchestrates typed capabilities through the one registry, under a
  declared effect ceiling. The engine is delivered: I1800 is DONE, rhai 1.26 is in
  apps/majordomus-cli/Cargo.toml, and apps/majordomus-cli/src/script/mod.rs holds it. The
  kind is not delivered yet: I1801 is READY. Two curated notes bound what Rhai is:
  rhai-is-not-an-os-sandbox and rhai-limits-are-not-a-clock. Criterion benches already time
  commands, projections and routes (apps/majordomus-cli/benches/), and ADRs 0004 and 0027
  make every surface a projection of one declaration.
- **In a sibling adopter, an algorithm collection.** One package
  joins an algorithm.rhai, a Lean 4 proof built by one Lake library under one pinned
  compiler, tests, an independent oracle and a capability contract, and blocking rules
  refuse each part when it is missing or dishonest: an algorithm-package rule, a lean-proofs
  rule, a capability-contract rule, and an ADR for one capability contract shared by the page
  and every caller. The Lean rule's lessons transfer
  unchanged: no sorry, admit, axiom or native_decide; listed open goals that may only
  shrink; a header that says the model is not the script; one compiler version.
- **In a production adopter's curated knowledge** on proving its code through a Lean
  translator. A Lean
  translation of production code proves only what it can translate: plain recursion, no
  NIF, no regex. A model written for the proof is the honest default.
- **In a game-bridge adopter.** There, one decision core takes many channel adapters ("one
  approval core, every channel an adapter"), and every event goes into a queryable store. That is the same split as
  here: one predicate, many surfaces, facts kept for querying.
- **Prolog** appears in the owner's history only as prompts, never as a curated record. So
  "Prolog-ready" asks for an export format, not a Prolog engine.

What is missing: no check in this repository carries all five parts together, no decision
predicate is proved, and no capability exports its facts in a form a logic engine loads. A
check is reimplemented per surface or per shell script, and its correctness rests on its tests
alone.

## Decision

A check whose verdict gates work (admission, completion questions, merge and landing
conditions, mesh trust) is a **contract** with five parts, kept together under one id:

1. **Composed in Rhai.** One tracked script under `.ai/repo/scripts/` composes typed
   capabilities into the verdict and its reasons. It is a scripted capability under ADR 0069,
   with no new engine, no new noun and no second registry. A composition of contracts is
   itself a contract.
2. **Modelled and proved in Lean 4.** The decision predicate is written as a Lean definition
   over plain data, and its stated properties are proved. Typical properties are
   monotonicity, exactness at the bound and the completeness of reasons. One `lean-toolchain`
   pins the compiler. The proof rules of the sibling collection apply, and the model's header
   says it is not the script.
3. **Joined by parity.** A test evaluates the script and the Lean definition on the same
   generated inputs and fails on any disagreement. This is what connects the proof to the
   shipped code, and without it the proof proves nothing about the product.
4. **Exported Prolog-ready.** The capability answers `--format prolog` with ground facts for its
   readings and its verdict, which a stock Prolog loads without warnings. The executable embeds
   no Prolog.
5. **Benchmarked and projected.** A criterion case times the composed check against a budget
   in the benchmark policy, and the one capability declaration projects it to CLI, HTTP,
   OpenAPI, MCP and the UI by `majordomus generate`.

Each part is refused when it is missing or stale: by the Lean gate, the parity test, the bench
budget and the existing projection checks. The contract does not replace a gate's verdict. It
is the gate's verdict, given a proof and a uniform shape.

**Owner decision pending.** Taking Lean 4 (elan, Lake, a pinned toolchain) into this
repository's toolchain and CI is a new build dependency. Holding Prolog to an export format is
a choice too. Both are proposed here and not accepted, and this record stays `proposed` until
the owner accepts them. Rhai is already accepted practice through ADR 0069's engine.

The first slice is I5143: host admission, whose floors come from the policy that the
capacity-guard work in flight declares. The second candidate is the mesh SSH access check (the
mesh-ssh-keys work in flight), once it lands.

## Alternatives rejected

- **A new contract kind or a `contracts/` section.** That would be a second registry beside
  ADR 0069's scripted capability, against rule project.no-new-nouns. The same withdrawal is
  recorded for a "DoD kind" in the completion-policy work of the same day.
- **Translating Rust into Lean automatically.** No maintained translator covers this crate,
  and an adopter's experience shows that translation fails exactly where production code is
  interesting. An explicit model plus parity is checkable today.
- **An embedded Prolog engine.** It would add a runtime and a query surface nobody asked to
  operate, for an export that text gives.
- **Proofs without parity.** A theorem about a definition nothing runs is the defect that the
  sibling collection's lean-proofs rule names first.

## Consequences

- A contract costs a script, a model, a parity test, an export and a bench case. It is
  reserved for checks that gate work, not for every capability.
- CI gains a Lean job when the owner accepts the dependency. Until then I5143's Lean part
  cannot land, and its other four parts can.
- The existence matrix of the owner's checklist (tested, documented, enforced, visible,
  deployed, explained, interactive, API and MCP) gets two more columns per contract, proved and
  benchmarked, read from the same declarations.

## Sources

- ADR 0069 and the automation milestone in this repository.
- The adopters' own `.ai` layers (rules, ADRs and curated knowledge on Rhai packages, Lean
  proofs, capability contracts and adapters around one decision core). They are named here
  only by their role, because this repository is public (the owner's adopter-naming rule).
