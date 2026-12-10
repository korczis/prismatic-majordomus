---
id: dod-engine-phase-01
phase: 1
issue: I5131
depends_on: []
goal: a generated map of every place done is decided, each fact with its one source
---

# Phase 1 (I5131): a generated map of where done is decided

You are working in `prismatic-majordomus` (GitHub `korczis/prismatic-majordomus`, trunk
`master`). This repository is a supervisory tool that supervises itself through its own `.ai/`
layer. Read `AGENTS.md`, `.ai/README.md`, `CONTRIBUTING.md`, ADR 0252
(`.ai/repo/adrs/0252-*.md`) and `campaigns/majordomus-dod-engine-prompt-pack-20261210/_SHARED_CONTRACT.md`
before you change anything.

## Why

Done is decided today in five places. Before the repository tier `.ai/repo/dod/` exists
(phase 2), one generated document must list every one of them. Each row names the code that
answers it and the one file that declares it, so that phase 2 builds on what exists and the
migration table of ADR 0252 (decision 6) is a checked fact rather than prose. The map must be
generated, never hand-written: a hand-written list would be the second definition of done
that `share/completion.yaml:5-8` forbids.

## Scope

Write only to these paths:

- `apps/majordomus-cli/src/gates/`
- `apps/majordomus-cli/src/generate.rs`
- `share/schemas/generated/`
- `docs/generated/`
- `docs/COMPLETION.md` (new)
- `test/cases/`
- `.ai/repo/project/issues/I5131.yaml`

Start with:

```text
majordomus worktree create feature/I5131-where-done-is-decided-is-mapped
majordomus start "I5131 the map of where done is decided" --issue I5131 --scope <the paths above>
```

## What to build

1. A generated document `docs/generated/completion-map.{json,md}` with a contract in
   `share/schemas/generated/completion-map.schema.json`. `generate.rs` applies every contract
   in that directory, and `test/cases/52_generated_artifact_typing.sh` requires one. It is
   generated from capabilities, never from file greps.
   - every rule whose `enforced_by` includes `check` or `finish`, from `doctrine list` and the
     rule files: id, `policy_key` (or "always"), validator function, `file:line` of the
     validator;
   - every question of `share/completion.yaml`, from `gates.policy`: id, stage, source;
   - every obligation token, from `obligations.vocabulary`: `discharged_by`, `inputs`,
     `established_by`;
   - every gate that is `at-finish` or selected by a change, from the gates model;
   - the keys of `verification.finish_requires`, with the doctrine each selects;
   - for each row: `declared_in` (the one file and key that declares it), `answered_by` (the
     code), and `dod_tier` (where ADR 0252 decision 6 places it: `baseline`, `referenced`
     by a source, or `annex`, shown read-only; nothing moves).
2. A `duplicates` section listing every fact declared in more than one place, for example a
   gate that is both at-finish and the source of a completion question. Today's known
   baseline-internal pair (`generated` and `openapi` both read `obligation:generated`) is
   listed as such. It is an answer, not an error.
3. `majordomus generate` writes the map, and `majordomus generate --check` (run by
   `scripts/derive-check` in CI) refuses a stale one.
4. `docs/COMPLETION.md`: a short page that explains the map and links ADR 0252. It carries no
   copied list.

## Acceptance criteria (from I5131)

- The map is generated from `doctrine list`, `gates.policy`, `obligations.vocabulary` and the
  gates model. It lists each entry once, with the code that answers it and the file that
  declares it.
- A question planted in `share/completion.yaml` appears in the regenerated map, and a stale
  map fails the drift check.
- A fact planted in two declaring files is listed under `duplicates`.

## Tests to add

- `test/cases/<n>_the_completion_map_is_generated.sh`, with `# majordomus-covers:
  capability:<the map's capability>` or `gate:` as appropriate. It covers three cases:
  - Plant a question in a disposable repository: the regenerated map contains it.
  - Leave the committed map stale: `generate --check` exits non-zero.
  - Plant a gate that is both `at-finish: true` and named by a question: it appears under
    `duplicates`.
- A Rust unit test proves the map's ordering is deterministic: two generations are
  byte-identical.

Allocate case numbers through the mesh (`majordomus mesh allocate --session <task> case`), and
announce them.

## Negative control to prove

Revert the generator change, keeping the test, and run the case: it must fail. Then restore
the change and run it again: it must pass. Record both runs in the pull request.

## Constraints

- Run Rust builds and tests through `majordomus offload` only (ADR 0224).
- Change no doctrine, question, obligation or gate. This phase only maps.
- Before pushing, run `just derive`, commit what it regenerates, and confirm that
  `just derive-check` is clean.

## Done

Done means the shared contract's "Definition of done for every phase" holds: merged, deployed
and verified. Close the issue with `majordomus plan done I5131` once master proves it.
