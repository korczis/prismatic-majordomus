# Shared contract: Majordomus DoD engine (ADR 0252)

Every phase prompt in this pack restates what it needs from this file, so each prompt works on
its own. This file is the long form.

## The decisions you implement and never reopen

The owner decided three things on 2026-12-10, and ADR 0252 builds on them:

1. **Canonical storage is `.ai/repo/dod/`.** A scoped `DOD.md` is an alias: a rendered
   projection, never a source.
2. **Inheritance is monotonic and additive.** A nearer scope may only add obligations, or
   raise an inherited advisory obligation to blocking. Nothing may remove or weaken an
   inherited obligation.
3. **Enforcement is `blocking` or `advisory`.** There is no third class and no waiver.

The ADR adds these points:

- There is one definition of done, held in two tiers: the baseline (`share/completion.yaml`)
  and the repository tier (`.ai/repo/dod/`). It has one judge, `gates.completion`, and two
  enforcers, `check` and `finish`. `dod` commands describe the definition. They never answer
  whether a task is done.
- The kind is `dod`. **No builtin module may be named `dod`**: a declarative kind with the
  same namespace as a builtin module fails the registry build
  (`apps/majordomus-cli/src/capability/registry.rs:346-354`). The capabilities belong to the
  `gates` module (`gates.dod_resolve`, …), and their CLI path is declared with
  `CliExposure { path: ["dod", …] }`.
- Staleness means recomputation over declared inputs (ADR 0030). It is never "the head
  moved".
- With no repository entry, every verdict is exactly what it is today. The baseline
  equivalence cases must pass unedited:
  - `test/cases/131_completion_gates.sh`
  - `578_an_unknown_gate_refuses_completed.sh`
  - `895_a_finished_task_does_not_satisfy_an_intent.sh`
  - `275_publication_is_current.sh`
  - the `gates` unit tests
- Completion never decides whether an intent is satisfied (ADR 0107).

## Easy-to-miss semantics (from the review of ADR 0252)

- **No question refuses today.** `Completion.blocking` holds only required gates whose
  status refuses (`gates/mod.rs:379-383`), and the shell looks each entry up as a gate
  (`lib/gates.sh:299-306`). The policy's questions feed only `stage` and `complete`.
  - The baseline questions are therefore `advisory`.
  - Refusing store obligations go in a new field, `blocking_obligations`.
  - `finishable` is true only when `blocking` is empty, `blocking_obligations` is empty and
    the store resolves.
  - Equivalence is proved with a golden JSON diff of `gates.completion`, not only with the
    four old cases.
- **At-finish gates are never selected**, so they read `Exempt` (`gates/judge.rs:78-79`).
  - They are run live by `publication-currency` (`lib/gates.sh:341-352`).
  - They stay in `gates.yaml`, and the DoD shows them as read-only annex rows.
  - A store obligation on one is refused as `dual-declared`. Finish doctrines are annex rows
    too, and authors cannot write a `doctrine:` source.
- **A file that fails its schema never becomes an object** (`index.rs:254`). Any index
  diagnostic under `.ai/repo/dod/` makes the store unresolved, so a typo can never drop
  obligations silently.
- **A task can edit `.ai/repo/dod/`.** Judge `resolve(task base) ∪ resolve(working tree)`,
  and let the higher enforcement win. A removal binds only after it merges, and across time
  the `dod` gate refuses an effective removal unless a `DoD-Removes:` trailer records it.
- **`DOD.md` is a `majordomus generate` target** (banner at `generate.rs:268`). It is not a
  verb of its own, and `dod validate` reports the alias codes. Its body shows the repository
  tier only. The baseline is referenced, so a tool upgrade does not make every alias stale.
- **One declaration yields every transport** (ADR 0004). `dod resolve`, `dod explain` and
  `dod validate` ship on the CLI, HTTP and MCP in phase 2. Phase 4 adds the explanation rows,
  `dod diff` and the Cockpit page.
- **The doctrine `majordomus.dod-is-monotonic` is `enforced_by: [doctor]` only.** An
  unresolved store already refuses `check` and `finish` through `majordomus.completion-gates`.
- **The validation resource is `majordomus://gates/dod-validation`**, not
  `majordomus://dod/validation`, which would collide with an entry whose id is `validation`.

## What exists (verified at d3c4f7ce; re-verify, because line numbers drift)

| piece | where |
|---|---|
| the baseline policy, its source grammar | `share/completion.yaml:1-21`, `stages` `:33`, `questions` `:71` |
| source parser | `apps/majordomus-cli/src/gates/policy.rs:105` (`QuestionSource`), `:294` (`CompletionPolicy`) |
| the judge | `capability/builtin/gates.rs:713-730` (`gates.completion`, MCP `majordomus_completion`, `GET /api/v1/gates/completion`), handler `:470` |
| answers | `gates/done.rs:120` (`answer`) |
| finishable | `gates/mod.rs:438` (`blocking.is_empty()`), doc comment `:266-268` |
| statuses | `gates/judge.rs:63` (`GateStatus`) |
| policy served | `gates.rs:694-711` (`gates.policy`, `majordomus_completion_policy`) |
| obligations | `share/obligations.yaml:34`; `capability/builtin/obligations.rs:606` (`judge`), `:841-878` (MCP `majordomus_obligations`, `majordomus_obligation_closure`) |
| finish contract | `.ai/repo/policy.yaml:17-27`; `lib/finish.sh:113` (dispatch), `:116-120` (unknown key refused), `:229-236` (selection) |
| at-finish gate | `.ai/repo/ci/gates.yaml:854-861` (`pages-live`), `gates/model.rs:134-140` |
| exit codes | `lib/common.sh:7-8`: 0 ok, 10 contract, 12 cannot tell |
| completion doctrine | `lib/gates.sh:238` (`mj_validate_completion_gates`), `:281-297` |
| publication doctrine | `lib/gates.sh:363` (`mj_validate_publication_currency`), `:410-419` |
| scoped resolution precedent | `lib/context_docs.sh:508` (`mj_ctxd_resolve`), `docs/CONTEXT.md:41-62` |
| schema applied-or-refused | `lib/doctor.sh:1788-1846` |
| capability macro | `capability/handler.rs:689`; `get()`/`post()` `capability/builtin/mod.rs:267/273`; writes opt in with `.writes_repository()` (`capability/model.rs:684`) |
| OpenAPI | `http/openapi.rs:83`; `generate.rs:582` writes `docs/generated/openapi.json` |
| MCP resources | `capability/declarative.rs:1-5` (every index object), `model.rs:191` (`uri_for`) |
| Cockpit | `cockpit/mod.rs:234` (`route`); add a page as `docs/COCKPIT.md:575-578` describes |

## How you work in this repository

These are the repository's own rules. Read `AGENTS.md`, `.ai/README.md` and `CONTRIBUTING.md`
first.

- **Fetch first.** Work from fresh `origin/master` in the canonical worktree:
  `majordomus worktree create feature/<issue>-<slug>`, then continue in the path it prints.
  Before creating new paths, run `scripts/collision-check --new <paths>`.
- **Run the lifecycle.** `majordomus start "<task>" --scope <paths> --issue <id>`. Run
  `majordomus check` before you claim progress. Close with
  `majordomus finish --outcome completed --verify-command "<cmd>"`, and report a refusal as
  it is.
- **No ordinary command builds (ADR 0224).** Run a Rust build or test only through
  `majordomus offload`, or on a host the owner designates. Never start a cargo build casually
  on a loaded laptop.
- **Declare a capability once.** Put it in its `capability!` block. Every surface (CLI, HTTP,
  OpenAPI, MCP, docs) is derived from it: run `just derive` and commit the regenerated files.
  Never hand-edit `docs/generated/`, `site/data/generated/` or the text between
  `majordomus:begin` and `majordomus:end`.
- **Add a doctrine as a rule.** It goes in `share/standard/majordomus/` with an
  `x-majordomus` block and a `mj_validate_<name>` function in `lib/`. Run
  `scripts/rules-package write`. The validator always returns 0 and reports through
  `mj_doctrine_fail` (CONTRIBUTING step 6).
- **Make a public command a declared surface.** That means `share/commands.yaml`, a
  `docs/CLI.md` section, a case with `# majordomus-covers:`, a case with
  `# majordomus-negative:`, and `test/fixtures/commands/<name>.json` (CONTRIBUTING step 7).
- **Write the test first.** Put cases in `test/cases/`. A case runs in a disposable
  repository, never against the checkout. Each case must fail with its change reverted, and
  you prove that once by reverting.
- **Keep commits conventional.** Use `type(scope): description`. End every message with the
  co-author line your session's instructions give. Never use `--no-verify`, never amend after
  a hook failure, never force-push.
- **Keep the public repository clean.** It must never name a client, a private repository, a
  private path or a person. Before pushing, grep the diff and the commit messages for
  `/Users/` and for email addresses.
- **Close the records.** Mark the issue done with `majordomus plan done <id>` and its
  evidence, only when master proves it. "Done" means merged, deployed and verified.

## Definition of done for every phase

A phase is done when all of these hold:

1. Its cases pass, including its negative control, and each case fails with its change
   reverted.
2. The baseline equivalence cases pass unedited.
3. `just derive-check`, `majordomus doctor`, `majordomus capabilities validate`,
   `majordomus plan validate` and `majordomus intent validate` are clean.
4. The issue's acceptance criteria are met, and its `serves` criteria are proven or still
   honestly planned.
5. The pull request is merged, the Pages deployment serves the merge commit, and the
   production checks passed on it.
