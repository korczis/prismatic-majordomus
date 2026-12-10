---
id: dod-engine-phase-04
phase: 4
issue: I5133
depends_on: [dod-engine-phase-02]
goal: every completion answer explained on CLI, HTTP/OpenAPI, MCP and the Cockpit; a removal against the base needs a recorded reason
---

# Phase 4 (I5133): every answer explained, on every surface

You are working in `prismatic-majordomus` (GitHub `korczis/prismatic-majordomus`, trunk
`master`). Before you change anything, read:

- `AGENTS.md`
- `.ai/README.md`
- `CONTRIBUTING.md`
- `docs/COCKPIT.md`
- ADR 0012, "the Cockpit is a projection"
- ADR 0252, decisions 3, 4 and 8 to 12
- this pack's `_SHARED_CONTRACT.md`

This phase needs phase 2 (I5132) and does not need phase 3. Check that phase 2 has landed on
master: the `dod` kind, the resolver, `blocking_obligations`, and `gates.dod_resolve`,
`gates.dod_explain` and `gates.dod_validate` served on every transport.

## The decisions (fixed)

- Every "done" answers what was required, why, how it was checked, and which evidence
  confirms it.
- Every obligation is blocking or advisory. There are no waivers; they were removed from this
  issue because a waiver weakens an inherited obligation.
- No surface decides what done means. Each surface projects the one capability declaration.

## Scope

You may write to these paths:

- `apps/majordomus-cli/src/gates/`
- `apps/majordomus-cli/src/capability/builtin/gates.rs`
- `apps/majordomus-cli/src/cockpit/`
- `.ai/repo/ci/gates.yaml`
- `.githooks/commit-msg`
- `.ai/repo/policy.yaml`
- `.ai/repo/providers/`
- `share/providers/`
- the generated provider bootstraps, through `majordomus update` only
- `test/cases/`
- `docs/COMPLETION.md`
- `docs/COCKPIT.md`
- `docs/generated/`
- `.ai/repo/project/issues/I5133.yaml`

## What to build

1. **Explanation rows.** Every answer row of `gates.completion` gains these fields:
   - `enforcement`;
   - `declared_by` (a `LayerRef`: baseline, annex with `declared_in`, entry, or task);
   - `raised_by`;
   - `chain`: the baseline, then the annex, then the entries from the outermost in, then
     `task:<id>` for the task's `requires`;
   - `source`;
   - `evidence`: what was read, and its freshness;
   - `verdict`.

   Add the fields additively. Every existing field keeps its meaning. Regenerate the OpenAPI
   document; do not edit it.
2. **`gates.dod_diff`.** Declare it once. It is exposed as CLI
   `dod diff [--base <ref>] [--refuse-removals]`, `GET /api/v1/dod/diff?base=` and MCP
   `majordomus_dod_diff`.
   - For every path tracked at the base or at the head, compare the effective repository
     tier. Report additions, raises, removals and lowerings, each with its entry and path.
   - A scope-only narrowing counts as a removal for the paths it no longer covers.
   - Moving or renaming an entry with an identical resolution counts as nothing.
3. **The removal ratchet.** The `dod` gate also runs
   `majordomus dod diff --base <merge-base> --refuse-removals`. It exits 10 for each
   effective removal or lowering, unless a commit in the range carries this trailer:

   ```text
   DoD-Removes: <obligation id> <path or scope>: <reason>
   ```

   Make the commit lint (`.githooks/commit-msg` and the commit policy it reads) accept the
   trailer.
4. **The Cockpit page `/cockpit/dod`.** It is a module `cockpit/dod.rs` with
   `pub fn page(ctx)`, declared in `cockpit/mod.rs` like `cockpit/reasoning.rs`, with one arm
   in `route` (`cockpit/mod.rs:234`) and an entry in the hand-written area list of
   `cockpit/nav.rs`. The page has three regions:
   - **Left:** the scope tree. The baseline and the annex come first, then the entries nested
     by provable containment, then the `paths` entries apart. Mark each alias current,
     diverged, stale, orphan or missing, or "n/a" until phase 3 lands.
   - **Right:** the effective table for `?path=`, with these columns: id, stage, question,
     source, an enforcement badge, declared by, inherited through, and raised by. When a task
     is active, add its verdict and evidence.
   - **Above both:** a banner that lists every violation with both provenances.

   The page projects `gates.dod_resolve`, `gates.dod_validate` and `gates.completion`, holds
   no logic of its own, and follows the Cockpit's existing component layer. Do not link it
   from the continuity page's "Blockers" card. That card lists continuity resume blockers,
   not completion rows.
5. **The bootstrap sentence.** Add one sentence to the generated provider bootstraps, through
   the provider templates followed by `majordomus update`: "Before claiming completion, read
   the completion report (`majordomus check`, MCP `majordomus_completion`) and report its
   verdict." Add nothing else.

## Acceptance criteria (from I5133)

- A blocking obligation added in an entry appears in `gates.completion` on the CLI, in
  `GET /api/v1/gates/completion`, in `majordomus_completion` and on `/cockpit/dod`, with no
  surface edited. It refuses `finish` until it is answered. The Cockpit part runs in the
  repository's browser job.
- Each row names its declaring and raising layer, its chain, enforcement, source, evidence
  and verdict.
- Narrowing `applies_to` so that an obligation leaves a path it covered at the base is
  refused by the `dod` gate, and accepted with a `DoD-Removes` trailer that names it.
- The bootstraps carry exactly one new sentence.

## Tests to add

Allocate case numbers through the mesh.

- **A surface case.** Add an entry in a disposable repository, then read the same row from
  the CLI, from HTTP (the shared server) and from MCP (stdio). The fields must be equal.
- **A Cockpit check in the browser job.** Load `/cockpit/dod?path=apps/x` and assert the row,
  its badge and an empty banner. Plant a violation and assert the banner lists it. Follow the
  repository's existing Cockpit probe and UI-integrity conventions.
- **Negative-control cases:**
  - Narrow a scope with no trailer: the gate exits 10 and names the obligation and the
    paths.
  - Narrow it with the trailer: the gate exits 0.
  - Delete a raise with no trailer, which lowers an obligation: the gate exits 10.
- **A row-field case.** Assert all seven fields on a raised, inherited row.

## Negative control to prove

In a disposable repository, the base has an entry `subtree: apps` that declares a blocking
obligation `o`, and the head changes it to `subtree: apps/x`. The `dod` gate must exit 10 and
name `o` and the paths it left. Revert the ratchet and confirm that the case fails; restore
it and confirm that it passes.

## Constraints

- Run Rust builds through `majordomus offload` only. Declare every surface once, then run
  `just derive`.
- Add no waiver, no third enforcement class, and no write over HTTP or MCP.

## Done

Done means the shared contract's "Definition of done for every phase" holds, and the
production Cockpit probe sees `/cockpit/dod` on the deployed build. Once master proves it,
close I5133 with `majordomus plan done I5133`.
