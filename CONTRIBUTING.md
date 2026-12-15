# Contributing

Thank you. The shell tool is small on purpose; the Rust executable beside it, `apps/majordomus-cli`, is where the rest lives. The best contribution is often a deletion.

## Working from a checkout

A checkout is a development environment, not an installation. If you only want to *use*
Majordomus, [`docs/INSTALL.md`](docs/INSTALL.md) is one command and this section is not for
you.

```bash
git clone https://github.com/korczis/prismatic-majordomus
cd prismatic-majordomus
git config core.hooksPath .githooks

bin/majordomus doctor            # the shell tool needs no build at all
cargo build --release --manifest-path apps/majordomus-cli/Cargo.toml   # the executable
just                             # every recipe, by group
```

The shell tool runs from `bin/majordomus` with no build step. The Rust executable, which
serves MCP and HTTP, is built by `cargo` or by `bin/majordomus-mcp` on demand; a release
archive ships it prebuilt, which is why an installed copy needs no toolchain.

## Before you start

Read [`AGENTS.md`](AGENTS.md); it is the operating contract for humans too. Read
[`docs/DESIGN.md`](docs/DESIGN.md), then the pattern ledger in
[`docs/EXTRACTION_REPORT.md`](docs/EXTRACTION_REPORT.md) for any decision that seems
arbitrary. Most of them were paid for.

## What is welcome

- a failing test that shows a documented behaviour is not real
- a smaller implementation of an existing command
- a portability fix for the shell tool's bash 3.2 or BSD userland, with the platform named
- a projection adapter for a provider, if it translates and adds no rules
- a correction to a claim in any document, with the reproduce command

## What is not

- new agents, personas, roles, tiers, or registries
- a daemon, database, queue, or background process; the Rust executable's `mcp` (stdio)
  and `serve` (loopback HTTP) are read-only, one shared server per repository owned by the
  clients attached to it, and gone with the last of them
- a check that reports but is described as enforcing
- a number written into prose that a command could compute
- an edit to a generated file instead of to the source it is generated from
- a feature the design's "Intentionally Absent" list already rejects, without a
  pull-request description that answers that list point by point

## Process

0. Once per clone: `git config core.hooksPath .githooks`. The pre-commit hook runs
   `bin/majordomus doctor`; this repository supervises itself.
1. Open an issue describing the failure you observed, with the command that shows it.
2. Branch from `master`. Keep the branch to one concern.
3. Add or change the test in `test/cases/` first. Tests run in a disposable temporary
   repository, never against this checkout.
4. Run `test/run.sh` and `shellcheck` if available (`just test` runs the gates CI would run
   for this working tree, through the same `scripts/ci/run-plan`; `just lint-shell` runs shellcheck at the release `scripts/ci/shell-lint` pins (`SHELLCHECK_PIN`), and warns when yours differs; `MJ_TEST_JOBS=4 bash
   test/run.sh` runs the cases four at a time, which is how CI runs them). `just ci-plan`
   says which gates CI would run for your working tree and why, `just ci-fast` runs them
   with CI's own commands, `just ci-full` runs every gate; [`docs/CI.md`](docs/CI.md) is
   the whole picture. The site cases skip themselves when `zola`, `jq` or `node_modules/`
   are absent, so a CLI-only change needs none of them; the Rust cases
   (`72_rust_mcp.sh`, `76_capabilities_projections.sh`, `77_rust_evidence.sh`,
   `90_mcp_shared_server.sh`, `91_canonical_architecture.sh`,
   `93_rust_provider_projections.sh`) drive the executable `MAJORDOMUS_BIN` names, build
   it once with cargo when it is unset, and skip themselves when there is neither.
   For a change under `apps/majordomus-cli/`, run `scripts/rust-check`: the quality report
   first (the structure job's `rust-quality` gate: an executable example, a behavioural test
   and documentation beyond the signature for every exported item), then format, clippy
   with warnings as errors (a public item without documentation is one), `cargo test`
   including doctests, `cargo doc`, `majordomus generate --check`, `capabilities validate`
   and the coverage threshold; CI runs the same, plus `bench coverage --check` and a
   conservative `bench --profile ci --check`. A change that adds or widens an exported item
   runs `scripts/rust-check --quality` before it is pushed: the report alone, seconds on a
   built crate, with the finding the structure job would print. A capability is declared once, in its
   module's file, and every interface, benchmark target, cache behaviour and generated
   document is derived from it (`project.interfaces-are-projections`,
   `project.rust-canonical-declaration`): change the `capability!` block, the declarative
   file or the schema, never a projection, and run `just derive` so the committed
   files under `docs/generated/`, the allow-lists under `share/allow/`, the site's data
   and the site's registry dataset follow, in the order they depend on each other. A new
   capability's input type implements `BenchmarkCases`, or it does not compile; a request
   that rebuilds canonical state fails `tests/hot_path.rs`; a latency figure in prose
   without a recorded run is refused.
5. If you changed a file the website reads — `README.md`, `docs/*.md`,
   `docs/CLAIMS.yaml`, `share/skeleton/**`, `share/*.yaml`, `bin/majordomus`, `lib/**`,
   or anything in the Rust crate — run `just derive` and commit the regenerated
   `site/data/generated/`, `site/data/registry/`, `docs/generated/`, `docs/SITE_CLAIMS.md`
   and `docs/PLAN_STATUS.md` with its milestone pages under `docs/plan-status/`; `just derive-check` (`scripts/derive-check`) says
   what is stale, and CI and the Pages workflow run the same script and refuse to deploy
   stale derived files. Never hand-edit a generated file;
   [`docs/GITHUB_PAGES_ARCHITECTURE.md`](docs/GITHUB_PAGES_ARCHITECTURE.md) lists which
   they are. Renaming a level-2 heading in `README.md` fails the generator on purpose:
   the homepage renders those sections by heading, so update the generator in the same
   commit. `scripts/site-build` then `scripts/site-check` reproduces what CI does, and
   needs `zola`, `jq` and `npm ci`.
6. **A new rule the tool enforces is a doctrine, not an inline check.** Add an entry to
   the rule package ([`share/standard/majordomus/`](share/standard/majordomus/), which
   `majordomus rules vendor update` copies into `.ai/repo/rules/vendor/majordomus/`)
   as a rule object with an `x-majordomus` block, run `scripts/rules-package write` so
   the package manifest carries the file's hash, and write its `mj_validate_<name>`
   function in `lib/`; no command may select checks by name. `majordomus doctor` refuses
   a doctrine whose validator does not exist, a doctrine declared for a command that does
   not dispatch, a blocking doctrine whose command cannot exit non-zero, a doctrine with
   no test file, a claim id that is not in `docs/CLAIMS.yaml`, and — in the other
   direction — an `mj_validate_*` function that no doctrine declares. Report violations
   with `mj_doctrine_fail`, never `mj_fail`: the doctrine's class decides the level, and
   your validator must always `return 0`, because a non-zero return means the validator
   itself broke. [`docs/DOCTRINE.md`](docs/DOCTRINE.md) is the full contract.
7. **A public command is a declared surface, not a shell function.**
   [`share/commands.yaml`](share/commands.yaml) says what each command means;
   `bin/majordomus` decides what runs; neither derives from the other and `doctor`
   reconciles them. Adding one means, in any order: the dispatch arm and the usage line in
   `bin/majordomus` with `lib/<name>.sh`; the registry entry and a `` ## `majordomus <name>` ``
   section in [`docs/CLI.md`](docs/CLI.md); a case that declares
   `# majordomus-covers: <name>` and one that declares `# majordomus-negative: <name>`; and
   `test/fixtures/commands/<name>.json`, whose scenarios `test/cases/34_command_fixtures.sh`
   executes against the real binary and the site renders as that command's demonstration.
   Miss any of them and you are told which: the registry reconciliation, the coverage
   doctrine and the site generator each refuse separately and name what is absent.

   **A case whose subject is not a command says so in the same header.** Until 2026-09-15
   `# majordomus-covers:` could name only a public command, so every case about a gate, a
   script or a workflow declared `none` — 74 of 215 of them — not out of neglect but because
   there was no word for the subject. Meanwhile the doctrine line reads *"command coverage —
   every public command is exercised and refuted"*, which is true, and which reads like *"the
   tests are linked to what they test"*. Besides a bare command, four prefixed kinds now:

   | form | resolves against |
   |---|---|
   | a bare name | a public command, as before |
   | `gate:<id>` | an entry of `.ai/repo/ci/gates.yaml` |
   | `script:<path>` | an executable under `scripts/`, with no `..` in its path |
   | `workflow:<name>` | a file under `.github/workflows/` |
   | `capability:<id>` | a capability of the Rust executable, in `docs/generated/registry.json` |

   The last one matters more than it looks. `doctor` reports *"command coverage — every public
   command is exercised and refuted"*, which is true **of the shell tool's public commands**.
   The executable carries far more commands across its modules, `rust-command-check` requires
   one running assertion per *module*, and examples are documentation rather than tests.
   `usecase coverage` records the gap as advisory targets, most of them
   `mcp_tool:majordomus_*` (measure with `bin/majordomus doctor`), and advisory means enforced
   by nothing. Until `capability:` existed, a case covering
   `majordomus_plan_transition` had no legal word for its own subject, so that coverage was not
   merely unrecorded: it was **unrecordable**.

   Every name is matched literally, so `gate:.*` names no gate. An unrecognised prefix is
   refused rather than read as a command name. A prefixed name is
   **not** counted as command coverage: every public command must still be named by a bare
   one, so widening the vocabulary cannot discharge the narrower duty. `test/cases/617` holds
   all of it by running both checkers against a fixture suite. The rule is one function,
   `mj_covers_resolve` in [`lib/commands.sh`](lib/commands.sh), called by the doctor check and
   by `test/cases/31_command_coverage.sh` alike.
8. Commit in conventional format, `type(scope): description`, small commits that each
   leave the tree consistent. A pull request's title is a conventional commit too, and it
   names the issue ids it serves, `(I3970)`: its labels, milestone, assignee and the
   `Refs #<n>` links in its body are projected from those records
   (`scripts/github-sync --prs`, `docs/PLANNING.md`). Never write a closing keyword
   (`Closes`, `Fixes` or `Resolves` followed by an issue number) in a title, body or commit
   message: GitHub would close the issue ahead of its canonical record. Link with `Refs #<n>`.
8. Before marking the pull request ready, compare every capability sentence you touched
   in `README.md` or `docs/` against the tests. Wording that outruns the tests is
   downgraded or removed in the same pull request. A new capability sentence also needs
   a row in `docs/CLAIMS.yaml` with its status, implementation and test.
9. A change made for speed carries its measurement: `MJ_TIMING=1 bin/majordomus <command>`
   before and after, both numbers in the commit message, and `majordomus bench <command>`
   when the change is accepted. The baseline under `.ai/repo/benchmarks/` changes only
   through `majordomus bench --write-baseline`, in its own commit; `majordomus bench --check`
   is the regression gate. The mechanism and the rules are in
   [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md).

## Language

English throughout: code, comments, commits, documents.

## The site

The public site is a projection of the files above, not a second copy of them. It needs
[Zola](https://www.getzola.org/) and Node; the CLI needs neither.

### When `node` or `python3` is a version manager's shim

A version manager's shim is on `PATH` whether or not it can start anything: asdf answers
`No version is set for command node` in every directory with no pinned version, and the case
fixtures live in such directories. Nothing here asks only whether a tool is on `PATH`
(`lib/runnable.sh`: `mj_runs` starts it, `mj_runs_why` says why it did not). The entry points
(`test/run.sh`, `scripts/ci/run-plan`, and the scripts that drive node) call `mj_node_env`: with
no version set and none chosen, it exports the newest version asdf has installed for that run and
says so on stderr. Choose another with `ASDF_NODEJS_VERSION=<version>` (see `asdf list nodejs`);
a choice you made is never overridden, even a broken one. With nothing installed, the cases that
need node skip with the reason, or, where node is required, fail naming it, instead of failing in
the middle of their work. Case 3180 holds this, and keeps new checks from gating on presence
alone.

```bash
npm ci
scripts/site-build      # generate canonical data, build with Zola, compile Tailwind
scripts/site-check      # the checks CI runs
scripts/site-serve      # build, then serve the built pages at http://127.0.0.1:1111/
```

`site/data/generated/`, `site/content/` and `public/` are rewritten on every build and are
gitignored. Change the canonical file instead — a policy field, a profile, a claim in
`docs/CLAIMS.yaml`, a row of the README table — and the site follows.
`docs/GITHUB_PAGES_ARCHITECTURE.md` explains the pipeline and what must never be edited
by hand.
