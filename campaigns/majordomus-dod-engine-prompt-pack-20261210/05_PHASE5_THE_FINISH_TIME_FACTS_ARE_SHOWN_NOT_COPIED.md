---
id: dod-engine-phase-05
phase: 5
issue: I5152
depends_on: [dod-engine-phase-02]
goal: the finish doctrines appear in the DoD as read-only annex rows with their one declaring file, and a store restatement is refused
---

# Phase 5 (I5152): the finish-time facts are shown, not copied

You are working in `prismatic-majordomus` (GitHub `korczis/prismatic-majordomus`, trunk
`master`). Read `AGENTS.md`, `.ai/README.md`, `CONTRIBUTING.md`, ADR 0252 decision 6 (the
migration table) and the decision's "Alternatives rejected", and this pack's
`_SHARED_CONTRACT.md`.

Phase 2 (I5132) must have landed on master: the `dod` kind, the resolver, and the annex rows
for required and at-finish gates. Phases 3 and 4 are not needed.

## The principle (fixed)

How a fact is established stays where it is: the command, its inputs, its exit codes.
Whether done requires the fact, where, and how hard, is DoD. A fact that an existing
mechanism already enforces at finish stays with that mechanism, and the DoD shows it as an
annex row with `declared_in`. It is never copied. Two existing mechanisms decide done at
finish:

- the doctrines `finish` dispatches (`lib/finish.sh:113`, selected by `policy_key` at
  `:229-236` against `.ai/repo/policy.yaml:17-27`);
- the at-finish gates (`.ai/repo/ci/gates.yaml:857`, run live by `publication-currency`,
  `lib/gates.sh:363-419`).

Phase 2 showed the gates. This phase shows the doctrines.

Moving either of them into `.ai/repo/dod/` was rejected for two reasons:

- An at-finish gate is never selected, so it reads `Exempt` (`gates/judge.rs:78-79`). A store
  obligation on it would always pass, and the live run would be lost.
- A doctrine verdict is not a recorded fact the report can read. Naming a doctrine in an
  entry would not make `finish` run it.

## Scope

Write only to these paths:

- `apps/majordomus-cli/src/gates/`
- `apps/majordomus-cli/src/capability/builtin/gates.rs`
- `lib/gates.sh`
- `test/cases/`
- `docs/COMPLETION.md`
- `docs/CI.md`
- `docs/generated/`
- `.ai/repo/project/issues/I5152.yaml`

## What to build

1. **Doctrine annex rows.** Add one row for every rule whose `enforced_by` contains `finish`,
   read from the rule files and the policy, never from a list kept here. Each row carries:
   - `enforcement: blocking`;
   - `decided_at: finish`;
   - `declared_in`: the policy key (`.ai/repo/policy.yaml#verification.finish_requires/<key>`)
     for a doctrine with a `policy_key`, or the rule file for one that always applies;
   - `selected`: true or false, from the policy;
   - where the doctrine reads one fixed completion source, that `source`. For example,
     `majordomus.completion-gates` reads `gates`. A doctrine that reads what each task
     declares, such as `majordomus.obligation-closure`, names no source.
2. **Refuse restatements.** A store obligation whose source equals an annex row's source is
   refused as `duplicate-source`, and one on an at-finish gate as `dual-declared`. `dod
   validate`, the `dod` gate and `finish` all refuse it through the unresolved store.
3. **Read-only reads.** `dod resolve` and `dod explain` show the annex. In `gates.completion`
   a doctrine row's verdict is `unknown` with `decided_at: finish`, because the read never
   runs doctrines. Leave `finish` itself unchanged.
4. **Document the fleet pack's place.** In `docs/COMPLETION.md`, write that the owner's fleet
   pack (installed under `rules/vendor/fleet/` by `lib/fleet.sh`) asserts and never declares.
   A fleet rule such as "done means deployed and verified" checks that `dod resolve .`
   contains the blocking annex row for publication currency, or, until it can read that,
   that the policy key is present. Do not edit the fleet pack; it lives outside every
   repository.
5. **Leave the policy alone.** Do not move `verification.finish_requires`. That is ADR 0252's
   open question 2.

## Acceptance criteria (from I5152)

- `dod explain .` lists every doctrine `finish` dispatches, each with its one declaring file
  and whether it is selected.
- Negative control: a store obligation with source `gates`, the source
  `majordomus.completion-gates` reads, is refused as `duplicate-source`, naming the doctrine
  row.
- `test/cases/275_publication_is_current.sh` and the finish cases pass unedited.

## Tests to add

Allocate case numbers through the mesh.

- In a disposable repository, the annex lists a doctrine with a `policy_key` as selected
  exactly when the key is in the policy, and a doctrine without one as always selected.
- Two negative controls, each exiting 10:
  - a store obligation on `gates`, refused as `duplicate-source`;
  - a store obligation on an at-finish gate, refused as `dual-declared`.
- A drift case: plant a new doctrine with `enforced_by: [finish]` and confirm it appears in
  the annex with no other edit.

## Negative control to prove

Add an entry with an obligation whose source is `gates`. `majordomus dod validate` must exit
10 with `duplicate-source`, naming the annex row of `majordomus.completion-gates`, and
`finish --outcome completed` must refuse. Revert the check and confirm the case fails.
Restore it and confirm the case passes.

## Constraints

- Run Rust builds through `majordomus offload` only. Run `just derive`, and never edit a
  generated file.
- `finish`'s behaviour must not change. This phase only shows facts and refuses copies.

## Done

The shared contract's "Definition of done for every phase" holds. Close I5152 with
`majordomus plan done I5152` once master proves it.
