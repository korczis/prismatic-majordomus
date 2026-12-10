---
id: dod-engine-phase-03
phase: 3
issue: I5151
depends_on: [dod-engine-phase-02]
goal: DOD.md beside the code is a generated alias; divergence, staleness, orphans and absence are refused
---

# Phase 3 (I5151): `DOD.md` is a generated alias

You are working in `prismatic-majordomus` (GitHub `korczis/prismatic-majordomus`, trunk
`master`). Before you start, read:

- `AGENTS.md`
- `.ai/README.md`
- `CONTRIBUTING.md`
- ADR 0252, decision 5
- this pack's `_SHARED_CONTRACT.md`

Phase 2 (I5132) has landed. On master, confirm that the `dod` kind, `.ai/repo/dod/`, the
resolver, `gates.dod_resolve` and `gates.dod_validate` exist.

## The decision (fixed)

A scoped `DOD.md` is an alias: a Markdown projection of the canonical store `.ai/repo/dod/`
and an entry point into it. It is never a second source of truth. It declares nothing, and
nothing reads it to decide anything.

## Scope

You may write to these paths:

- `apps/majordomus-cli/src/gates/dod/`
- `apps/majordomus-cli/src/generate.rs`
- `apps/majordomus-cli/src/capability/builtin/gates.rs`
- `share/schemas/majordomus/dod/` (move `schemas/dod-alias.v1.schema.json` from this pack)
- `.ai/repo/ci/gates.yaml`
- `lib/`
- `test/cases/`
- `docs/COMPLETION.md`
- `docs/generated/`
- `.ai/repo/project/issues/I5151.yaml`

## What to build

1. **Ownership.** An entry with `alias: true` and a `subtree` or `directory` scope owns
   `<dir>/DOD.md`. `alias: true` on a `paths` entry is refused as `alias-on-paths`.
2. **The generate target.** The alias is a **`majordomus generate` target**: `generate.rs`
   gains it next to its other targets. No `dod render` verb exists. `just derive` writes the
   alias, and `generate --check` (run by `scripts/derive-check`) refuses a stale one with no
   new script. The file has three parts:
   - Front matter under the alias schema: `schema`, `entry`, `scope`, `digest` and
     `resolve: majordomus dod resolve <dir>`.
   - The generator's banner (`markdown_banner`, `generate.rs:268`), naming the entry and
     saying "do not edit".
   - The body: the **repository tier** for that directory. It lists the inherited entries'
     rows with "declared by" and "raised by", then the rows this entry adds. Each row gives
     its enforcement, why, how it is checked, and its remediation. The body refers to the
     baseline and the annex instead of copying them, so a tool upgrade that changes
     `share/completion.yaml` does not make every alias stale.
   - `examples/DOD.md.example` in this pack shows the shape.
3. **The digest.** It is the sha256 of the repository-tier resolution for the directory:
   every covering entry's bytes, in resolution order. Output is byte-deterministic: LF line
   endings, UTF-8, no timestamp, and no locale-dependent order.
4. **The refusals.** `gates.dod_validate` (`dod validate`, exit 10) gains four codes:
   - `alias-diverged`: the bytes differ from a fresh generation.
   - `alias-stale`: the digest differs from the current one.
   - `alias-orphan`: a tracked file named exactly `DOD.md` that no entry owns. Files such as
     `DOD.md.example` do not count.
   - `alias-missing`: an `alias: true` entry has no file.

   A violation on an alias that the task's change set touches makes the store unresolved for
   that task. `check` and `finish` then refuse through `majordomus.completion-gates`, as for
   any unresolved store.
5. **CI selection.** The `dod` gate is also selected by `**/DOD.md`.
6. **Schema.** The alias schema is applied by the validator that names
   `majordomus.dod-alias/v1`. `doctor` accepts that.
7. **No context change.** `DOD.md` is not added to `context.documents`, and
   `context resolve` does not change.

## Acceptance criteria (from I5151)

- One tree generates byte-identical aliases on macOS and Linux, and two generations give one
  digest.
- One hand-edited byte gives `alias-diverged` from `dod validate`. `generate --check` fails.
  `check` and `finish` refuse when the change touches the file. The `dod` gate fails.
- An entry edited without regenerating gives `alias-stale`. A `DOD.md` with no owning entry
  gives `alias-orphan`. A missing file gives `alias-missing`. `alias: true` on `paths` is
  refused.
- Moving an entry's directory moves the alias on the next generation, and the old file
  becomes an orphan.
- Changing `share/completion.yaml` leaves every alias current.

## Tests to add

Allocate case numbers through the mesh.

- **A positive case.** In a disposable repository, an entry with `alias: true` generates a
  file that validates against the alias schema, and `dod validate` exits 0.
- **Negative-control cases.** Give each its own assertion, with exit 10 and the code named:
  - edit one byte;
  - edit the entry without regenerating;
  - add `docs/DOD.md` with no owning entry;
  - delete the alias;
  - set `alias: true` on a `paths` entry.
- **A baseline-change case.** Plant a question in `share/completion.yaml`; no alias goes
  stale.
- **A cross-platform check.** The macOS job and the Linux job generate the same fixture and
  compare digests.

## Negative control to prove

Generate the alias, hand-edit one byte of `apps/x/DOD.md`, and run `majordomus dod
validate`. It must exit 10 with `alias-diverged`, naming the file and its entry.
`majordomus finish --outcome completed` must refuse on a task touching that file. Revert the
check and confirm the case fails; restore it and confirm it passes.

## Constraints

- Run Rust builds through `majordomus offload` only. Never hand-edit a generated file. Run
  `just derive`.
- Commit no `DOD.md` to this repository unless a real entry owns it.

## Done

The shared contract's "Definition of done for every phase" holds. Close I5151 with
`majordomus plan done I5151` once master proves it.
