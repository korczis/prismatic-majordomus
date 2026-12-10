---
schema: adr/v1
id: adr-0252
kind: adr
title: "The definition of done lives in .ai/repo/dod as monotonic scoped layers, each obligation blocking or advisory"
status: proposed
date: 2026-12-10
tags:
  - completion
  - evidence
  - governance
related:
  - file:share/completion.yaml
  - file:share/obligations.yaml
  - file:.ai/repo/ci/gates.yaml
  - file:.ai/repo/policy.yaml
  - file:.ai/repo/adrs/0011-every-directory-in-the-layer-carries-a-contract.md
  - file:.ai/repo/adrs/0030-a-task-owes-obligations-and-evidence-goes-stale.md
  - file:.ai/repo/adrs/0056-every-object-of-the-layer-has-a-derived-address-both-directi.md
  - file:.ai/repo/adrs/0061-a-gate-s-verdict-is-evidence-and-a-rule-the-repository-enfor.md
  - file:.ai/repo/adrs/0087-evidence-is-indexed-by-subject-and-judged-at-the-presented-revision.md
  - file:.ai/repo/adrs/0107-completion-discharges-obligations-and-never-decides-whether-an-intent-is-satisfied.md
  - file:.ai/repo/adrs/0208-the-product-s-value-is-stated-as-the-false-dones-its-finish-caug.md
  - file:.ai/repo/adrs/0255-a-check-is-composed-in-rhai-proven-in-lean-and-exported-as-facts.md
  - file:.ai/repo/rules/project/completion-never-decides-satisfaction.v2.md
  - file:.ai/repo/rules/project/context-locality.v1.md
  - file:.ai/repo/rules/project/no-new-nouns.v1.md
  - file:.ai/repo/project/intents/the-completion-policy-composes-in-layers.yaml
  - file:.ai/repo/project/critiques/the-completion-policy-composes-in-layers.yaml
  - file:campaigns/majordomus-dod-engine-prompt-pack-20261210/README.md
provenance:
  origin: authored
  derived_from:
    - file:share/completion.yaml
    - file:apps/majordomus-cli/src/capability/builtin/gates.rs
    - file:apps/majordomus-cli/src/capability/builtin/obligations.rs
    - file:lib/finish.sh
    - file:lib/gates.sh
    - file:lib/context_docs.sh
    - file:.ai/repo/project/critiques/the-completion-policy-composes-in-layers.yaml
---

# 252. The definition of done lives in .ai/repo/dod as monotonic scoped layers, each obligation blocking or advisory

## Context

On 2026-12-10 the owner pasted an architecture brief, "Majordomus DoD: Declarative Definition
of Done Engine". It asks for one definition of done that is declarative, hierarchical,
composable and evaluated by machine. No consumer may reinterpret it. Every "done" must answer
four questions: what was required, why, how it was checked, and which evidence confirms it.

A first draft of this decision proposed a `dod/v1` kind, a `DOD.md` anywhere in the tree and a
`majordomus dod` namespace. Its adversarial critique (the intent's critique record) found it
would build a second engine beside the one that exists. A second draft withdrew `.ai/repo/dod/`
and `DOD.md` and added audited waivers. The same evening the owner decided three points, which
this revision follows and does not reopen:

1. **Canonical storage is `.ai/repo/dod/`.** A scoped `DOD.md` in a directory is an alias: a
   Markdown projection of the canonical store and an entry point into it, never a second
   source.
2. **Inheritance is monotonic and additive.** A nearer scope may add obligations. It may never
   remove or weaken one it inherits.
3. **Enforcement is `blocking` or `advisory`** for every obligation.

### What already decides done (verified at d3c4f7ce)

Each piece below was read in the tree, not taken from prose.

- **The completion policy.** `share/completion.yaml:1-8` calls itself "the one definition of
  done". It has `stages` (`:33`) and `questions` (`:71`). Each question names one source in
  the grammar documented at `:13-21`: `obligation:<token>`, `gates`, `gate:<id>`,
  `change:test-path`, `convergence`, `closing:*` or `elsewhere:<command>`. The source is
  parsed as `QuestionSource` (`apps/majordomus-cli/src/gates/policy.rs:105`), inside
  `CompletionPolicy` (`:294`).
- **The judge.** The judge is the capability `gates.completion`
  (`apps/majordomus-cli/src/capability/builtin/gates.rs:713-730`). It is served as MCP
  `majordomus_completion` and as `GET /api/v1/gates/completion`.
  - `gates::done::answer` (`gates/done.rs:120`) answers every question from its source.
  - `Completion.finishable` is `blocking.is_empty()` (`gates/mod.rs:438`). Its doc comment
    (`:266-268`) says a missing verdict never makes it false.
  - `blocking` holds only **required gates** whose status refuses (`gates/mod.rs:379-383`,
    documented as gate ids at `:269-270`). The answers to the policy's questions feed only
    `stage` and `complete`, so no question refuses `finish` by itself. The shell looks each
    `blocking` entry up as a gate (`lib/gates.sh:299-306`).
  - The statuses are `GateStatus` (`gates/judge.rs:63`): pass, fail, stale, blocked, queued,
    exempt and unknown.
  - `gates.policy` (`gates.rs:694-711`, MCP `majordomus_completion_policy`,
    `GET /api/v1/gates/policy`) serves the policy file.
  - `gates::implied` (`gates/mod.rs:148`) computes the obligations a change set implies.
- **Obligations.**
  - The vocabulary is `share/obligations.yaml:34`. Each token says how it is discharged and
    which inputs its evidence is hashed over.
  - The closure is `judge` (`obligations.rs:606`). It re-hashes each tree-bound token over
    its inputs (`:479`, `:669-700`): ADR 0030's staleness by recomputation.
  - Two capabilities serve them: `obligations.vocabulary` (`obligations.rs:841-858`, MCP
    `majordomus_obligations`, `GET /api/v1/obligations`) and `obligations.closure`
    (`:861-878`, MCP `majordomus_obligation_closure`, `GET /api/v1/obligations/closure`).
    Both declare `cli: None`, so no `majordomus obligations` command exists.
  - A task declares its tokens with `start --requires`, validated at `lib/start.sh:85-96`.
- **The finish contract.**
  - `.ai/repo/policy.yaml:17-27` lists `verification.finish_requires`.
  - `lib/finish.sh:113` dispatches every doctrine whose `enforced_by` includes `finish`.
  - `lib/finish.sh:116-120` refuses a key that no doctrine defines.
  - `mj_finish_selected` (`:229-236`) applies a doctrine that has a `policy_key` only when
    the key is listed. A doctrine without a key always applies.
  - The outcomes are `completed|partial|blocked|no_match|failed` (`:83-85`).
- **Gates and the at-finish gate.**
  - The model is `.ai/repo/ci/gates.yaml`. Its only at-finish gate is `pages-live`
    (`:854-861`, `at-finish: true` at `:857`), typed at `gates/model.rs:134-140`.
  - No plan ever selects an at-finish gate, and a gate the plan does not select is `Exempt`
    (`gates/judge.rs:78-79`, `:335-337`). Its verdict is run live, not recorded
    (`lib/gates.sh:341-352`).
  - The exit codes are `MJ_EX_OK=0`, `MJ_EX_CONTRACT=10` and `MJ_EX_MISSING=12`
    (`lib/common.sh:7-8`).
  - Rule `majordomus.publication-currency`
    (`.ai/repo/rules/vendor/majordomus/rules/publication-currency.v1.md`) has the validator
    `mj_validate_publication_currency` (`lib/gates.sh:363`). It runs each at-finish gate live
    and refuses on exit 10 or any other non-zero code (`:410-419`).
  - Rule `majordomus.completion-gates` runs `mj_validate_completion_gates`
    (`lib/gates.sh:238`). It reads `gates.completion` and refuses on `finishable: false`
    (`:281-297`).
  - The CI runner is `scripts/ci/run-plan`.
- **Fleet rules.** `fleet.done-means-deployed-and-verified` and
  `fleet.capability-exists-on-every-surface` are **not in this tree**. They belong to the
  owner's fleet pack, which `lib/fleet.sh:4-34` installs from outside any repository into an
  adopter's `rules/vendor/fleet/`. This repository vendors only `majordomus/`.
- **Product and existence matrix.** `product.matrix`
  (`capability/builtin/product.rs:614-625`, MCP `majordomus_product_matrix`) maps features
  against the command line, HTTP, MCP, the Cockpit and the docs. No existence matrix is
  implemented. It appears only as prose in ADR 0255.
- **The precedent for scoped resolution.**
  - `majordomus context resolve` is shell: `lib/context.sh:44` and `mj_ctxd_resolve` at
    `lib/context_docs.sh:508`.
  - It reads `context.documents` (`.ai/manifest.yaml:37-38`, `lib/context_docs.sh:45`) and
    admits a document by `scope` and `tracks` (`:519-538`).
  - A `replace` drops what it supersedes (`:557-570`), and a `final` document cannot be
    superseded (`:303-311`).
  - The Rust side projects the same rule at `capability/builtin/directories.rs:385` and
    `devcontext/select.rs:1025-1080`. ADR 0011 and `docs/CONTEXT.md:41-62` state it.
- **Cockpit.**
  - The server-rendered `/cockpit` (ADR 0012) dispatches at
    `apps/majordomus-cli/src/cockpit/mod.rs:234`.
  - It has no completion or obligations page. The continuity page has a "Blockers" card
    (`cockpit/pages.rs:2605-2616`).
  - Adding a page takes a `page(ctx)` function, one route arm and a nav entry
    (`docs/COCKPIT.md:575-578`).
- **Registry constraint.** A declarative kind whose namespace equals the id of a builtin
  module fails the registry build (`capability/registry.rs:346-354`).
- **The index.** A file that fails its kind's schema becomes a diagnostic, not an object
  (`apps/majordomus-cli/src/index.rs:254`, `:380-390`). A reader of the index never sees
  it.
- **Generated Markdown.** `majordomus generate` writes derived documents with a banner
  (`generate.rs:268`), and `scripts/derive-check` refuses a stale one.

Done is therefore already decided in five places:

- the completion questions;
- the obligation tokens;
- the finish doctrines;
- the at-finish gates;
- the task's own `requires`.

What is missing is narrower than a new engine:

- A repository cannot add obligations for one area of the tree.
- No answer says which scope declared it or how hard it binds.
- Nothing guarantees that an area's definition of done can only tighten.
- The verdict is not shown beside the code it governs or on the Cockpit.

## Decision

### 1. One definition of done in two tiers, judged by one judge

The definition of done is the union of two tiers:

- **The baseline** is `share/completion.yaml`, which the tool ships to every adopter. It
  stays in place.
- **The repository's layers** are the entries under `.ai/repo/dod/`, the canonical store.

`gates.completion` stays the only judge, and `check` and `finish` stay its only enforcers.
Two kinds of fact already decide done at finish and stay where they are: the finish
doctrines and the at-finish gates. The DoD shows them as a read-only **annex**, each with the
file that declares it, and never declares them a second time (decision 6). No other file
declares what done requires, and a `DOD.md` declares nothing (decision 5).

"DoD" abbreviates "definition of done", the words `share/completion.yaml` already uses for
itself. It names an existing concept, not a new one (`project.no-new-nouns`).
`docs/CONCEPTS.md` gains the abbreviation in the phase where the tool first uses it, because
`test/cases/28_no_hardcoded_values.sh` refuses a vocabulary term the tool does not use.

### 2. The DoD entry (`majordomus.dod/v1`)

Each entry is one YAML file, `.ai/repo/dod/<id>.yaml`. It carries:

- **`id`**, which survives a move.
- **`applies_to`**, exactly one of:
  - `subtree: <dir>`: the directory and everything beneath it. `subtree: "."` is the
    repository root.
  - `directory: <dir>`: only the files directly in the directory.
  - `paths: [<glob>]`: the concrete tracked paths the globs match.

  These scopes are the context resolver's, attached from inside `.ai/` the way
  `project.context-locality` attaches a document to an outside path.
- **`alias`**: whether a `DOD.md` is generated (decision 5).
- **`obligations`**, each with:
  - `id`, unique across the baseline and the whole store;
  - `stage`, one of the baseline's stages;
  - `question`: what was required;
  - `source`: how it is checked, in the completion policy's grammar: `obligation:<token>`,
    `gates`, `gate:<id>`, `change:test-path`, `convergence`, `closing:*` or
    `elsewhere:<command>`;
  - `enforcement`: `blocking` or `advisory`;
  - `why`;
  - `remediation`.
- **`raises`**: inherited ids, each with a `why`. A raise carries no enforcement value.
  Raising to blocking is the only move a raise can make, so lowering cannot even be written.

An obligation carries no inputs of its own. Its source already declares them, in
`share/obligations.yaml` or `.ai/repo/ci/gates.yaml`, so staleness stays recomputation over
the source's declared inputs (ADR 0030).

The JSON Schema is `share/schemas/majordomus/dod/dod.v1.schema.json`. The kind `dod` applies
it once I5132 registers the kind in `share/kinds.yaml`, the manifest and
`.ai/repo/knowledge/sources.yaml`. Until then the schema stays with the prompt pack, because
`majordomus doctor` refuses a schema that nothing applies (`lib/doctor.sh:1838-1841`).

Unknown keys are refused. So are `remove:`, `disable:`, `override:` and `waive:` keys, and
an enforcement inside a raise. An `elsewhere:` source that is `blocking` is refused as well.

The kind is `dod`, and **no builtin module is called `dod`**. The capabilities belong to the
existing `gates` module, and their command-line path is declared separately
(`CliExposure { path: ["dod", …] }`). This avoids the registry collision at
`registry.rs:346-354`.

### 3. Monotonic, additive inheritance

For a path *p*, the effective definition of done is:

```text
baseline ∪ annex ∪ { every entry whose applies_to covers p } ∪ { task:<id> requires, when a task is judged }
```

A task's path set is its change set, and its definition of done is the union over every path
in that set.

**Coverage** is computed on concrete paths. **Containment** decides only what an entry may
raise, and it is decided only where it can be proved. Entry A provably contains entry B only
in two cases:

- A is a `subtree` whose directory equals or is an ancestor of B's directory, and B is a
  `subtree` or a `directory`.
- A is a `subtree` that contains the literal prefix of every glob of B, and B is `paths`.

Every other pair is unrelated (fail closed).

The resolver refuses each of the following with its own code:

| code | what is refused |
|---|---|
| `duplicate-id` | an obligation id declared twice anywhere (baseline, annex or store), identical or not; a schema-valid re-declaration as advisory is the main case |
| `duplicate-source` | a store obligation whose `source` equals the source of one it inherits; tighten by raising the existing one |
| `raised-unknown` | a raise of an id that neither the baseline nor a provably containing entry declares |
| `unanswerable-blocking` | an `elsewhere:` source made blocking, by declaration or by raise |
| `unknown-stage` | a stage the baseline does not have |
| `dual-declared` | a store obligation on a gate that is `at-finish`: that is an annex fact and stays on the gate (and would read `Exempt`, because no plan selects it) |
| `unresolved` | any index diagnostic under `.ai/repo/dod/`, because a file that fails its schema never becomes an object (`index.rs:254`), and a typo must never drop the obligations in it |
| `schema` | any key the schema lacks |

A set that does not resolve is never applied partially. `gates.completion` reports
`finishable: false` with the violations, and `finish --outcome completed` refuses. This is
the same rule `.ai/README.md` states for rules.

**Inside a task**, the store is judged as `resolve(task base) ∪ resolve(working tree)`, with
the higher enforcement winning. A task can tighten its own definition of done at once, but a
removal or a lowering binds only after it has merged. A task cannot delete the obligation
that would refuse it and then finish `completed`.

**Across time**, removing an obligation at the scope that declared it, or narrowing that
scope's `applies_to`, is a reviewed change, not inheritance. `majordomus dod diff --base
<ref>` reports every effective removal and lowering, path by path. The CI gate `dod` refuses
a removal or lowering unless one of the change's commits carries a trailer:

```text
DoD-Removes: <id> <path or scope>: <reason>
```

That makes the exception a record in git that its reviewers see.

Only two moves exist: add an element, or raise along the lattice `advisory < blocking`. So,
inside the store, the effective set for any path is a superset of its parent's, and every
enforcement is at least the parent's.

### 4. Enforcement: `blocking` or `advisory`

Every obligation carries one of the two words, and no third value exists.

| tier | enforcement | refuses `finish --outcome completed` when the answer is | otherwise |
|---|---|---|---|
| baseline question | `advisory` (today none refuses through the report: `gates/mod.rs:379-383`) | never; a repository may raise one for its scope, except an `elsewhere:` one | shapes `stage` and `complete` as today |
| annex: required gate | `blocking` (today's `blocking` list) | fail, stale, blocked | queued or unknown is unverified, as today |
| annex: finish doctrine | `blocking` (today's dispatch, `lib/finish.sh:113`) | its validator fails | decided at finish by the shell, shown with `decided_at: finish` |
| annex: at-finish gate | `blocking` (`publication-currency`) | 10, 12 or any non-zero exit of the live run | run live at finish only |
| store, or raised | `blocking` | anything but pass: fail, stale, blocked, queued, unknown | pass satisfies; an obligation on `gate:<id>` makes that gate required for the task, so path classes cannot make it exempt |
| store | `advisory` | never | listed under `advisory`; `check` prints a warning |

`Completion` gains `blocking_obligations` beside `blocking`, which stays gate ids, as
`lib/gates.sh:299-306` reads it. `finishable` is true only when both lists are empty and the
store resolves. `mj_validate_completion_gates` reports both lists.

With no store, `blocking_obligations` is always empty, so every verdict is today's. A golden
JSON diff of `gates.completion` over the existing fixtures proves it (§14).

### 5. `DOD.md` is an alias, generated and checked

An entry with `alias: true` and a `subtree` or `directory` scope owns `<dir>/DOD.md`. `alias`
on a `paths` entry is refused. The alias is a **`majordomus generate` target**: it is written
with the generator's banner (`generate.rs:268`), and `generate --check`, run by
`scripts/derive-check` in CI, refuses a stale one. No `dod render` verb exists.

The file has three parts:

1. Front matter under `share/schemas/majordomus/dod/dod-alias.v1.schema.json`: `schema`,
   `entry`, `scope`, `digest` and `resolve`. `resolve` is the command that gives the
   authoritative answer.
2. The banner.
3. A body showing the repository tier for that directory: inherited entries' rows with where
   they come from, what the entry adds and raises, and each row's enforcement, why and how it
   is checked. The body refers to the baseline and the annex instead of copying them, so a
   tool upgrade that changes `share/completion.yaml` does not make every alias stale.

`digest` is the sha256 of the repository-tier resolution the body was generated from. The
alias schema is applied by the validator that names it, which `doctor` accepts
(`lib/doctor.sh:1828`).

`dod validate` refuses four cases:

| code | case |
|---|---|
| `alias-diverged` | the bytes differ from a fresh generation, for example a hand edit |
| `alias-stale` | the digest no longer matches |
| `alias-orphan` | a tracked file named exactly `DOD.md` that no entry owns |
| `alias-missing` | an `alias: true` entry whose file is absent |

A violation on an alias that the task's change set touches makes the store unresolved for
that task, so `check` and `finish` refuse it locally, before CI does.

`DOD.md` is not added to `context.documents`, and `context resolve` is unchanged. This keeps
`project.context-locality`: canonical context stays inside `.ai/`, and the file beside the
code is a projection, as provider files are.

### 6. Migration without duplicates: one source per fact

A fact lives where its kind lives:

- How a fact is established stays where it is: the command, its inputs, its exit codes.
- Whether done requires the fact, where, and how hard, is DoD.
- A fact some existing mechanism already enforces at finish stays with that mechanism. The
  DoD shows it as an annex row with `declared_in`.

| fact | source today | after this decision | phase |
|---|---|---|---|
| the tool's questions of done | `share/completion.yaml` | stays, as the baseline tier; each question gains an explicit `enforcement` (advisory) | I5132 |
| how a token is discharged, and its inputs | `share/obligations.yaml` | stays; referenced as `obligation:<token>` | none |
| how a gate runs, selects and exits | `.ai/repo/ci/gates.yaml` | stays; referenced as `gate:<id>` | none |
| a task's extra tokens | the task's `requires` | stays; shown as the innermost layer `task:<id>` | I5133 shows it |
| which doctrines finish runs | `.ai/repo/policy.yaml:17-27` and each rule's `enforced_by` | stay; shown as annex rows, `blocking`, `declared_in` the policy key or rule file. The fleet pack keys on the policy key, and the provider bootstraps are generated from it | I5152 |
| "gate X runs live at finish" | `at-finish: true` (`gates.yaml:857`) | stays; shown as an annex row, `blocking`. A store obligation on that gate is `dual-declared` | I5132 |
| the fleet's done requirements | the fleet pack's rules (outside this tree) | stay rules. A fleet rule may assert that `dod resolve .` contains a blocking row; it never declares one | I5152 documents |
| the existence and product matrix | `product.matrix`; ADR 0255 prose | not DoD facts. A store obligation may reference one through a gate once that gate exists | none |
| a new done fact for one area | nowhere | `.ai/repo/dod/` only; `duplicate-source` and `dual-declared` refuse a second declaration | I5132 |

Nothing moves. Every existing fact keeps its one file, every new fact has exactly one place,
and the two refusals keep it so. I5131 generates the map that proves this table and checks it
for drift.

### 7. The Rust model

The model lives in `apps/majordomus-cli/src/gates/dod/`, beside the judge it feeds, not in a
new module:

```rust
pub enum Enforcement { Advisory, Blocking }            // Ord: Advisory < Blocking
pub enum AppliesTo { Subtree(RelPath), Directory(RelPath), Paths(Vec<Glob>) }
pub enum LayerRef { Baseline, Annex { declared_in: String }, Entry(DodId), Task(TaskId) }
pub struct DodObligation {
    id: ObligationId, stage: StageId, question: String,
    source: QuestionSource,            // gates/policy.rs:105, unchanged grammar
    enforcement: Enforcement, why: String, remediation: String,
}
pub struct DodEntry { id: DodId, applies_to: AppliesTo, alias: bool,
                      obligations: Vec<DodObligation>, raises: Vec<Raise>, file: RelPath }
pub struct Effective { obligation: DodObligation, declared_by: LayerRef,
                       raised_by: Option<LayerRef>, chain: Vec<LayerRef> }
pub struct Resolution { path_set: Vec<RelPath>, effective: Vec<Effective>,
                        violations: Vec<Violation>, digest: Sha256 }
pub enum Violation { DuplicateId{..}, DuplicateSource{..}, RaisedUnknown{..},
                     UnanswerableBlocking{..}, UnknownStage{..}, DualDeclared{..},
                     Unresolved{..}, AliasDiverged{..}, AliasStale{..},
                     AliasOrphan{..}, AliasMissing{..}, AliasOnPaths{..} }
```

- **`dod::load(index)`** reads the `dod` kind and every index diagnostic under
  `.ai/repo/dod/` from the index the registry already built. Nothing is re-parsed per request
  (`tests/hot_path.rs`).
- **`dod::resolve(baseline, annex, entries, paths)`** is pure and deterministic. It orders
  rows by the baseline's stages, then the baseline's questions, then entries from the
  outermost in, with ids sorted.
- **`dod::check_monotonic(entries, baseline, annex)`** produces the violations of §3.
- **`dod::evaluate(resolution, standing)`** reuses `done::answer` for every source. Each row
  gains `enforcement`, `declared_by`, `raised_by` and `chain`, and rows fold into
  `blocking_obligations`, `unverified` and `advisory`. The existing fields keep their
  meaning.
- **`dod::diff(base, head)`** is the per-path comparison behind §3's ratchet.
- **`dod::alias(resolution, entry)`** is the generate target, and **`dod::alias_check(tree)`**
  produces the four alias codes.

### 8. Command line

The verbs are declared once, in the capability declarations, and every surface is generated
from them (ADR 0004):

```text
majordomus dod resolve <path>...                 the effective obligations for the paths, with their layers
majordomus dod explain <path>                    the same, with why each entry is in or out (cf. context explain)
majordomus dod validate                          the whole store: §3 and §5 violations; exit 10 on any
majordomus dod diff [--base <ref>] [--refuse-removals]
                                                 additions, raises, removals and lowerings per path; with
                                                 --refuse-removals, exit 10 on one no DoD-Removes trailer names
```

The verdict stays `gates.completion`, read by `check` and `finish`. `dod` never answers
whether a task is done, so the command line gains no second answer. Exit codes follow
`lib/common.sh:7-8`: 0 for ok, 10 for a violation, 12 when the store cannot be read. Aliases
are written by `majordomus generate`, so no `dod` verb writes anything.

### 9. CI and hooks

- **A gate `dod`** in `.ai/repo/ci/gates.yaml` runs `majordomus dod validate` and
  `majordomus dod diff --base <merge-base> --refuse-removals`. These changes select it:
  - `.ai/repo/dod/**`
  - `**/DOD.md`
  - `share/completion.yaml`
  - `.ai/repo/ci/gates.yaml`
  - `.ai/repo/policy.yaml`
  - `.ai/repo/rules/**`
  - `share/standard/**`
- **`scripts/derive-check`** already runs `generate --check`, so it covers aliases with no
  edit.
- **The vendored doctrine `majordomus.dod-is-monotonic`** (blocking, validator
  `mj_validate_dod_monotonic`, under CONTRIBUTING step 6) is `enforced_by: [doctor]` only.
  It puts the finding on the pre-commit path. An unresolved store already refuses `check` and
  `finish` through `majordomus.completion-gates`, so a second refusal there would enforce one
  fact twice.

### 10. HTTP API and OpenAPI

Every route is a read, generated into `docs/generated/openapi.json` by `majordomus generate`:

```text
GET /api/v1/dod/resolve?path=<p>[&path=<q>]    effective obligations (gates.dod_resolve)
GET /api/v1/dod/explain?path=<p>               in/out with reasons (gates.dod_explain)
GET /api/v1/dod/validate                       violations; empty when the store resolves (gates.dod_validate)
GET /api/v1/dod/diff?base=<ref>                additions, raises, removals and lowerings (gates.dod_diff)
GET /api/v1/gates/completion                   path unchanged; gains blocking_obligations, advisory and the row fields
GET /api/v1/entity?kind=dod&id=<id>            every entry, by ADR 0056 addressing, with no route written
```

### 11. MCP

- **Tools:** `majordomus_dod_resolve`, `majordomus_dod_explain`, `majordomus_dod_validate`
  and `majordomus_dod_diff`. `majordomus_completion` gains the new fields.
- **Resources:** `majordomus://dod/<id>` for every entry, from the declarative kind
  (`capability/declarative.rs`, `model.rs:191`), and `majordomus://gates/dod-validation` for
  the validation answer. That second URI sits beside the existing `majordomus://gates/*`
  URIs (`gates.rs:73-127`), so it cannot collide with an entry whose id is `validation`.

None of them writes.

### 12. Cockpit

`/cockpit/dod` is a new page. It is a module `cockpit/dod.rs`, declared in `cockpit/mod.rs`
like `cockpit/reasoning.rs`, with one arm in `route` (`cockpit/mod.rs:234`) and an entry in
the hand-written area list of `cockpit/nav.rs`. The page has three regions:

- **Left:** the scope tree. The baseline and annex come first, then the entries nested by
  provable containment, then `paths` entries listed apart. Each alias is marked current,
  diverged, stale, orphan or missing.
- **Right:** the effective table for the selected path (`?path=` deep link). Its columns are
  id, stage, question, source, an enforcement badge, declared by, inherited through and
  raised by. When a task is active, it adds the verdict and its evidence.
- **Above both:** a validation banner listing every violation with both provenances.

The page is a projection of `gates.dod_resolve`, `gates.dod_validate` and `gates.completion`
(ADR 0012). Each entry also has `/cockpit/objects/dod/<id>` by ADR 0056, with no code.

The generated provider bootstraps gain one sentence: before claiming completion, read the
completion report and report its verdict.

### 13. Subjects

The first version judges the task, as `finish` does. An obligation may read the intent
engine's derived state. It never decides whether an intent is satisfied (ADR 0107, rule
`project.completion-never-decides-satisfaction`). Release readiness stays with I3208.

### 14. Tests, with negative controls

Each case fails with its change reverted, and that is proved once by reverting.

- **Baseline equivalence (I5132).**
  - A golden JSON diff of `gates.completion` over the existing fixtures, with no
    `.ai/repo/dod/` and with an empty one, must be empty apart from the new fields, which
    are empty lists.
  - `test/cases/131_completion_gates.sh`, `578_an_unknown_gate_refuses_completed.sh`,
    `895_a_finished_task_does_not_satisfy_an_intent.sh`, `275_publication_is_current.sh`
    and the `gates` unit tests must pass unedited.
- **Scope (I5132).** An entry `subtree: apps/x` adds its obligation to a task whose change
  set touches `apps/x/…`, and to no other task.
- **Negative controls: weakening refused (I5132).** Each refusal exits 10 from `dod validate`
  and names both files, and each makes `finish --outcome completed` refuse:
  - A root entry declares `o` blocking, and a nearer entry re-declares `o` advisory, which is
    schema-valid: `duplicate-id`.
  - The same source under a new id: `duplicate-source`.
  - A `paths` entry raising what it cannot prove it inherits: `raised-unknown`.
  - `remove`, `disable`, `override` or `waive`, or an enforcement inside a raise: `schema`.
  - One corrupted key in an entry: `unresolved`. Its obligations do not silently vanish.
- **Negative control: a task cannot weaken its own DoD (I5132).** A task that deletes the
  blocking obligation it fails is still refused, because the base's obligation binds until
  merge.
- **Property (I5132).** Over generated stores that `dod validate` admits, for every path and
  its parent, the effective ids are a superset and every enforcement is at least the
  parent's.
- **Enforcement (I5132).** These assertions do not pass when the change is reverted:
  - An advisory store obligation that fails appears under `advisory`, `check` prints its
    warning text, and `finishable` stays true.
  - Raised to blocking, it appears under `blocking_obligations`, and `finishable` is false.
  - A store blocking obligation on a gate that never reported refuses.
- **Negative control: alias divergence refused (I5151).** Generate, then hand-edit one byte
  of `apps/x/DOD.md`:
  - `dod validate` exits 10 with `alias-diverged`;
  - `generate --check` fails;
  - `finish` refuses for a task touching the file.

  Editing the entry without regenerating gives `alias-stale`. A `DOD.md` no entry owns gives
  `alias-orphan`. A deleted alias gives `alias-missing`.
- **Negative control: a silent narrowing refused (I5133).** The head narrows `applies_to` so
  that `o` leaves paths it covered at the base. The `dod` gate exits 10 naming `o` and the
  paths, and accepts the change once a `DoD-Removes` trailer names it.
- **Negative control: dual declaration (I5152).** A store obligation on `gate:pages-live`,
  which is at-finish, gives `dual-declared`.
- **Every surface (I5132 for resolve, I5133 for the rows).** One blocking obligation added in
  an entry appears, with no surface edited, in:
  - `dod resolve`
  - `GET /api/v1/dod/resolve`
  - `majordomus_dod_resolve`
  - `gates.completion` on every transport
  - `/cockpit/dod`, proved in the repository's browser job
- **Determinism and cost.** Two resolutions of one tree give one digest, and an alias
  generated on macOS and on Linux is byte-identical. A request that rebuilds canonical state
  fails `tests/hot_path.rs`.

### 15. Phases, each shippable alone

| phase | issue | ships | needs |
|---|---|---|---|
| 0 | this record set | ADR, intent, milestone, critique, issues, prompt pack | none |
| 1 | I5131 | the generated map of where done is decided, with its drift check | none |
| 2 | I5132 | the `dod` kind, schema, store, resolver, monotonicity and every §3 refusal; the annex rows of required and at-finish gates; `blocking_obligations`; the baseline's explicit `enforcement`; `gates.dod_resolve/explain/validate` on every transport (one declaration gives them all, ADR 0004); a feature record naming the kind, so `product.matrix` shows no gap; the `dod` gate with `validate`; the doctor doctrine | I5131 |
| 3 | I5151 | `DOD.md` as a generate target, its schema and the four alias refusals | I5132 |
| 4 | I5133 | explanation rows on `gates.completion` (`declared_by`, `raised_by`, `chain`, `task:<id>`), `dod diff` with the removal ratchet, `/cockpit/dod`, the bootstrap sentence | I5132 |
| 5 | I5152 | the annex's doctrine rows: every doctrine `finish` dispatches, with its `policy_key` or rule file as `declared_in` and, where the doctrine reads one, the source it reads (`gates` for `completion-gates`), so that `duplicate-source` refuses a store restatement; the fleet note | I5132 |

Phases 3, 4 and 5 do not depend on one another. The prompt pack
`campaigns/majordomus-dod-engine-prompt-pack-20261210/` holds one self-contained prompt per
phase.

## Alternatives rejected

- **Audited waivers** (the second draft's decision 5 and I5133's first scope). A waiver turns
  a refusing answer to a blocking obligation into `waived` for a task or a scope.
  - It weakens an inherited obligation, which owner decision 2 forbids.
  - It is a third outcome beside the two enforcements that decision 3 allows.

  The conflict is resolved in favour of the owner's decisions: waivers are removed from this
  ADR, from the intent and from I5133. An honest exception already has two recorded forms:
  - `finish --outcome partial|blocked`, which never claims completed;
  - a reviewed change at the declaring scope, carried by a `DoD-Removes` trailer.

  Open question 1 asks the owner whether a later decision should add waivers anyway.
- **No `.ai/repo/dod/`, with the layers as context documents** (the second draft). The owner
  chose `.ai/repo/dod/`. The critique's real objection was a second definition of done beside
  `share/completion.yaml`. Decision 1 meets it: the two are tiers of one definition under one
  judge.
- **`DOD.md` as an authored source** (the first draft). It would need two sources kept in
  agreement by hand. As an alias it is generated, and a divergence is refused.
- **Layered override (`composition: replace` or `final`, as for context documents).**
  Replacing is exactly the weakening decision 2 forbids. DoD has only `extend`.
- **Moving `at-finish` into the store as a `gate:` obligation** (this ADR's first revision).
  No plan selects an at-finish gate, so its status would be `Exempt` and the obligation would
  always pass (`judge.rs:78-79`). The live run of `publication-currency` would disappear
  with it. The fact stays on the gate and is shown as an annex row.
- **An authored `doctrine:` source** (this ADR's first revision). No record of doctrine
  verdicts exists for the report to read, so `done::answer` would always say unknown. An
  entry naming a doctrine would not make `finish` run it, because selection is `enforced_by`
  plus `policy_key`. That would make the entry a second source for "which doctrines run".
  `doctrine:majordomus.completion-gates` would even refer to itself. Doctrines are shown as
  annex rows instead.
- **Per-obligation `inputs`.** They would duplicate the inputs that `share/obligations.yaml`
  and `gates.yaml` already declare.
- **A `dod render` verb.** `majordomus generate` already writes derived Markdown with a
  banner, and derive-check already refuses a stale file.
- **Baseline questions as `blocking`.** Today no question refuses through the report
  (`gates/mod.rs:379-383`), so making them blocking would change today's verdicts. A
  `convergence` or `closing:*` failure would start refusing `finish`.
- **A third enforcement class** (warn-then-block, or blocking after a date). Decision 3
  allows two. A deadline is a reviewed raise.
- **A builtin module `dod`.** It collides with the kind (`registry.rs:346-354`).
- **Commit-bound staleness.** Every docs-only commit would make all evidence stale (ADR 0030,
  ADR 0087).
- **Moving `verification.finish_requires` now.** It is generated into every provider
  bootstrap and the fleet pack keys on it. It stays and is shown in the annex. Open question
  2 asks about moving it.

## Consequences

- One definition of done stays one, in two tiers plus a read-only annex. An obligation added
  in an entry reaches every surface with no surface edited, and no second list grows.
- An area can only tighten its definition of done:
  - inside the store, by construction;
  - inside a task, by judging the base together with the working tree;
  - across time, because a removal needs a recorded trailer.

  A reader of `apps/x/DOD.md` sees the repository tier that `gates.completion` will apply
  there, and a divergence fails locally and in CI.
- The baseline equivalence is a golden diff. An adopter with no `.ai/repo/dod/` gets today's
  verdicts unchanged.
- No waiver exists. A task that cannot meet a blocking obligation finishes `partial` or
  `blocked`.
- The fleet pack's rules keep their keys. A fleet rule may later read `dod resolve .`, as
  I5152 documents.
- The cost is one kind, a pair of schemas, one capability family in `gates`, one generate
  target, one Cockpit page, one gate and one doctor doctrine. It adds no daemon, no database
  and no new noun.
- The review of this revision is recorded in the critique record. The advisor consultations
  are in the task's reasoning records.

## Open questions for the owner

1. **Waivers.** Should a later decision admit time-boxed waivers at all? Recommended: no.
   Every exception already has a recorded path, and a waiver is the weakening that decision 2
   forbids.
2. **`finish_requires`.** Should it move into `.ai/repo/dod/` once the fleet pack's rules
   read `dod resolve`? Recommended: not until a doctrine verdict is a recorded fact that the
   report can read. Until then the annex shows it, and moving it would create the second
   source the annex avoids.
3. **Blocking in the repository tier.** Should a store obligation that is `blocking` refuse on
   a queued or unknown answer, as decided here, unlike the baseline? Recommended: yes. "No
   evidence" is not done, and the baseline keeps today's semantics for every adopter. It
   follows that an `elsewhere:` source can never be blocking.
