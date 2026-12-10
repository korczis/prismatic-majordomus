---
id: dod-engine-phase-02
phase: 2
issue: I5132
depends_on: [dod-engine-phase-01]
goal: the .ai/repo/dod/ store, its resolver and monotonicity, judged by gates.completion, baseline unchanged
---

# Phase 2 (I5132): the `.ai/repo/dod/` store, its resolver and monotonicity

You are working in `prismatic-majordomus` (GitHub `korczis/prismatic-majordomus`, trunk
`master`). The tool supervises itself through its own `.ai/` layer. Read these first:
`AGENTS.md`, `.ai/README.md`, `CONTRIBUTING.md` (steps 4, 6 and 7), ADR 0252
(`.ai/repo/adrs/0252-*.md`, decisions 1 to 4 and 7 to 11) and
`campaigns/majordomus-dod-engine-prompt-pack-20261210/_SHARED_CONTRACT.md`. Read its section
"Easy-to-miss semantics" closely.

## The decisions (fixed; do not reopen)

- The repository tier of the definition of done lives in `.ai/repo/dod/<id>.yaml`.
  `share/completion.yaml` is the baseline tier. The finish doctrines and the at-finish gates
  form a read-only annex. `gates.completion` is the one judge of all three.
- Inheritance is monotonic and additive. A nearer scope adds obligations, or raises an
  inherited advisory one to blocking. Nothing removes, redefines or lowers an obligation.
- Every obligation is `blocking` or `advisory`. There is no waiver.

## Scope

Write only to these paths:

- `.ai/manifest.yaml`
- `.ai/repo/dod/`
- `.ai/repo/knowledge/sources.yaml`
- `.ai/repo/features/`
- `.ai/repo/ci/gates.yaml`
- `share/completion.yaml`
- `share/kinds.yaml`
- `share/schemas/majordomus/dod/`
- `share/allow/`
- `share/standard/majordomus/`
- `.ai/repo/rules/vendor/majordomus/`
- `apps/majordomus-cli/src/gates/`
- `apps/majordomus-cli/src/capability/builtin/gates.rs`
- `lib/gates.sh`
- `lib/dod.sh`
- `test/cases/`
- `test/fixtures/commands/`
- `docs/COMPLETION.md`
- `docs/CONCEPTS.md`
- `docs/CLI.md`
- `docs/generated/`
- this pack's `schemas/` (move the files from here)
- `.ai/repo/project/issues/I5132.yaml`

## What to build

1. **The kind.** Register `dod` in `share/kinds.yaml` (format yaml, schema
   `majordomus.dod/v1`, identity `[id]`).
   - Add the manifest section `dod: repo/dod`.
   - Add a source class `dod` to `.ai/repo/knowledge/sources.yaml`, with the pathspec
     `:(glob).ai/repo/dod/*.yaml`.
   - Move `schemas/dod.v1.schema.json` from this pack to
     `share/schemas/majordomus/dod/dod.v1.schema.json`, and generate the allow-list it names.
   - Add a `.ai/repo/dod/README.md` context document (`schema: context/v1`,
     `composition: extend`), as ADR 0011 requires.
   - Add a feature record under `.ai/repo/features/` that names the kind and its
     capabilities, so that `product.matrix` shows no gap.
2. **The baseline gains an explicit `enforcement`.** Every question of
   `share/completion.yaml` gets `enforcement: advisory`. Today no question refuses through
   the report. Update the header comment, `CompletionPolicy` (`gates/policy.rs:294`) and its
   parser. A missing value is refused, never defaulted silently.
3. **The model.** It lives in `apps/majordomus-cli/src/gates/dod/`, with these types:
   - `Enforcement`, with `Ord` and `Advisory < Blocking`;
   - `AppliesTo { Subtree, Directory, Paths }`;
   - `LayerRef { Baseline, Annex { declared_in: String }, Entry, Task }`;
   - `DodObligation`, `DodEntry`, `Effective`, `Resolution` and `Violation`.

   `QuestionSource` stays unchanged: there is no `doctrine:` source. The functions are:
   - `load(index)`, which reads the kind and every index diagnostic under `.ai/repo/dod/`.
     It never re-parses per request (`tests/hot_path.rs`).
   - `resolve(baseline, annex, entries, paths)`, which is pure and deterministic.
   - `check_monotonic`.
   - `evaluate(resolution, standing)`, which goes through `done::answer`.
4. **The annex, first part.** Build read-only rows, each with a `declared_in`:
   - Every required gate, from today's `blocking` list, as `blocking`.
   - Every `at-finish: true` gate, as `blocking`. These gates are run live at finish.

   Nothing in the annex is declared anywhere new: the annex is a projection. Phase 5 adds
   the doctrine rows.
5. **Scope semantics.** Fail closed.
   - `subtree: d` covers `d` and everything beneath it. `directory: d` covers only the files
     directly in `d`. `paths` covers the concrete tracked paths its globs match.
   - Coverage is computed on concrete paths. Containment decides only what may be raised.
   - A provably contains B in two cases only:
     - A is a subtree whose directory equals, or is an ancestor of, the directory of B, a
       subtree or directory entry;
     - A is a subtree containing the literal prefix of every glob of B, a paths entry.
   - Every other pair of entries is unrelated.
6. **Refusals.** `dod validate` refuses each with exit 10, and the store becomes unresolved:
   - `duplicate-id`: an obligation id declared twice anywhere (baseline, annex or store),
     identical or not.
   - `duplicate-source`: a store obligation with the source of one it inherits.
   - `raised-unknown`: a raise of an id that is neither in the baseline nor in a provably
     containing entry.
   - `unanswerable-blocking`: an `elsewhere:` source made blocking.
   - `unknown-stage`: a stage the baseline does not have.
   - `dual-declared`: a store obligation on an at-finish gate. Phase 5 adds the full annex
     check.
   - `unresolved`: any index diagnostic under `.ai/repo/dod/`.
   - `schema`.
7. **Evaluation.** `gates.completion` judges the baseline, the annex and every entry covering
   any path of the task's change set.
   - The store is read from the **task's base commit and from the working tree**. Their union
     is taken, and the higher enforcement wins, so a task can never delete the obligation
     that would refuse it.
   - A store `blocking` row is satisfied only by pass. Fail, stale, blocked, queued and
     unknown go to the new field `blocking_obligations`. An obligation on `gate:<id>` makes
     that gate required for the task.
   - An `advisory` row goes to `advisory`, and `check` prints a warning.
   - `finishable` is true only when `blocking` is empty, `blocking_obligations` is empty and
     the store resolves.
   - Teach `mj_validate_completion_gates` (`lib/gates.sh:238`) to report
     `blocking_obligations` and violations. Today it treats every `blocking` entry as a gate
     id (`:299-306`).
8. **Capabilities in the `gates` module.** There must be no builtin module `dod`. Declare
   each capability once and run `just derive`; one declaration gives every transport.
   - `gates.dod_resolve`: CLI `dod resolve <path>...`, `GET /api/v1/dod/resolve`, MCP
     `majordomus_dod_resolve`.
   - `gates.dod_explain`: CLI `dod explain <path>`, `GET /api/v1/dod/explain`, MCP
     `majordomus_dod_explain`.
   - `gates.dod_validate`: CLI `dod validate`, `GET /api/v1/dod/validate`, MCP
     `majordomus_dod_validate`, resource `majordomus://gates/dod-validation`.

   Follow CONTRIBUTING step 7: `share/commands.yaml`, `docs/CLI.md`, a covers case and a
   negative case, and a fixture.
9. **CI and the doctrine.**
   - A gate `dod` in `.ai/repo/ci/gates.yaml` runs `majordomus dod validate`. It is selected
     by changes to `.ai/repo/dod/**`, `share/completion.yaml`, `.ai/repo/ci/gates.yaml`,
     `.ai/repo/policy.yaml`, `.ai/repo/rules/**` and `share/standard/**`.
   - The doctrine `majordomus.dod-is-monotonic` is blocking, `enforced_by: [doctor]` only,
     with validator `mj_validate_dod_monotonic`. Follow CONTRIBUTING step 6.
10. **Vocabulary.** Add a row to `docs/CONCEPTS.md`: "DoD: definition of done; the baseline
    `share/completion.yaml`, the repository tier `.ai/repo/dod/` and the read-only annex".
11. Add no entry to this repository unless a case needs it.

The pack's `examples/` directory holds the fixtures. `root.yaml` and `apps-cli.yaml` are
valid. Every file under `examples/negative/` must be refused for the reason its first line
gives.

## Acceptance criteria (from I5132)

- **Equivalence.** A golden JSON diff of `gates.completion` over the existing fixtures, with
  no `.ai/repo/dod/` and with an empty one, differs only by new empty fields. Cases 131, 578,
  895 and 275 and the gates unit tests pass unedited.
- **Scope.** An entry covering a module adds its obligations only to tasks that touch that
  module.
- **Refusals.** Every negative control below is refused and makes
  `finish --outcome completed` refuse.
- **Monotonicity.** A property test proves it.
- **Enforcement.** Each of these assertions would fail if the change were reverted:
  - An advisory store obligation that fails is listed under `advisory`, `check` prints its
    warning text, and the task is still finishable.
  - Raised to blocking, it is listed under `blocking_obligations`, and the task is not
    finishable.
  - A store blocking obligation whose gate never reported refuses.
- **Surfaces.** `dod resolve` answers identically on the CLI, HTTP and MCP.

## Tests to add

Allocate case numbers with `majordomus mesh allocate --session <task> case`.

- **The golden equivalence diff.** A Rust test plus a case.
- **A scope case.** In a disposable repository, an entry `subtree: apps/x` adds its
  obligation to a task touching `apps/x/a` and not to a task touching `docs/`.
- **Negative-control cases.** Each is its own assertion, exits 10 and names both files:
  - `redefined.yaml` gives `duplicate-id`. It is schema-valid and re-declares the obligation
    as advisory.
  - `duplicate-source.yaml` gives `duplicate-source`.
  - `raised-unproven.yaml` gives `raised-unknown`.
  - `dual-declared.yaml` gives `dual-declared`.
  - `removed.yaml`, `weakened-schema.yaml` and `elsewhere-blocking.yaml` give `schema`.
  - Corrupting one key of a valid entry gives `unresolved`. Its obligations must not vanish.
- **A self-weakening case.** A task deletes a blocking obligation that it fails, in its own
  change set, and `finish --outcome completed` still refuses.
- **A Rust property test.** Use a seeded generator. Over stores that validate, for every path
  and its parent: `effective(path).ids ⊇ effective(parent).ids`, and each enforcement is
  greater than or equal to the parent's.
- **A determinism test.** Resolving twice gives one digest.

## Negative control to prove

A root entry declares `o` blocking, and a nearer entry re-declares `o` advisory, which is
schema-valid. `dod validate` must exit 10 with `duplicate-id` naming both files, and
`finish --outcome completed` must refuse.

Revert the monotonicity check and confirm the case fails. Restore it and confirm the case
passes. Record both runs.

## Constraints

- Run Rust builds only through `majordomus offload` (ADR 0224). Run `scripts/rust-check`,
  with `--quality` for every new exported item.
- Never edit a generated file. Run `just derive`.
- Leave out aliases, `dod diff`, the explanation fields, the Cockpit page and the doctrine rows
  of the annex. They belong to phases 3 to 5.

## Done

The shared contract's "Definition of done for every phase" holds. Close I5132 with
`majordomus plan done I5132` once master proves it.
