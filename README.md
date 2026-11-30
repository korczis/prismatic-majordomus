<p align="center">
  <a href="https://majordomus.dev"><img src="share/design/brand/logo.svg" alt="Prismatic Majordomus" width="420"></a>
</p>

<p align="center">
  <a href="https://github.com/korczis/prismatic-majordomus/actions/workflows/validate.yml"><img alt="validate on master" src="https://github.com/korczis/prismatic-majordomus/actions/workflows/validate.yml/badge.svg?branch=master"></a>
  <a href="https://github.com/korczis/prismatic-majordomus/releases"><img alt="newest release, pre-releases included" src="https://img.shields.io/github/v/release/korczis/prismatic-majordomus?include_prereleases&amp;sort=semver&amp;label=newest%20release"></a>
  <br>
  <a href="https://github.com/korczis/prismatic-majordomus/releases">releases</a> ·
  <a href="https://majordomus.dev/changelog/">changelog</a> ·
  <a href="https://majordomus.dev/roadmap/">roadmap</a>
</p>

<!-- majordomus:begin region=glance generator=glance content=91ed0db62367c77f (generated; edit the policy, then run majordomus update) -->

<p align="center">
  <a href="https://majordomus.dev/changelog/"><img alt="release, live" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmajordomus.dev%2Fbadges%2Frelease.json"></a>
  <a href="https://majordomus.dev/registry/"><img alt="capabilities, live" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmajordomus.dev%2Fbadges%2Fcapabilities.json"></a>
  <a href="https://majordomus.dev/rules/"><img alt="rules, live" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmajordomus.dev%2Fbadges%2Frules.json"></a>
  <a href="https://majordomus.dev/adrs/"><img alt="decisions, live" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmajordomus.dev%2Fbadges%2Fadrs.json"></a>
  <a href="https://majordomus.dev/skills/"><img alt="skills, live" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmajordomus.dev%2Fbadges%2Fskills.json"></a>
  <a href="https://majordomus.dev/plan/"><img alt="issues done, live" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmajordomus.dev%2Fbadges%2Fissues-done.json"></a>
  <a href="https://majordomus.dev/plan/"><img alt="issues open, live" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmajordomus.dev%2Fbadges%2Fissues-open.json"></a>
  <a href="https://majordomus.dev/evidence/"><img alt="test cases, live" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fmajordomus.dev%2Fbadges%2Fcases.json"></a>
</p>

<!-- majordomus:end region=glance -->

# Prismatic Majordomus

**Your AI agents say the work is done. Majordomus makes them prove it.**

[Website](https://majordomus.dev) ·
**[The challenge: watch it refuse an agent](https://majordomus.dev/challenge/)** ·
[The film](https://korczis.github.io/majordomus-reel/) ·
[CLI reference](docs/CLI.md) ·
[File schemas](docs/SCHEMAS.md) ·
[What is guaranteed, advisory, planned, or rejected](docs/SITE_CLAIMS.md) ·
[Why it exists](docs/EXTRACTION_REPORT.md)

AI coding agents do the work. Majordomus decides whether it is done. It holds one
canonical policy for how AI workers operate in a repository and generates the instruction
file each tool reads from it; it keeps the task, the paths it may touch and its handover in
the repository instead of a conversation; it reports when two workers are about to collide;
and it refuses to call work finished until a contract is met. It runs entirely on your own
machines: a small, portable shell tool answers the task cycle, and the Rust executable it ships
answers everything else — the server, MCP, the Cockpit, the mesh, the plan and the integration
queue. It never invokes a model.

A recorded run from [the challenge](https://majordomus.dev/challenge/), redacted and
otherwise untouched: the scope is clean now, but the repository's own test still fails, so a
worker's claim that it is done is refused.

```console
$ majordomus finish --outcome completed --verify-command 'sh test/parse.sh'
OK   blockers    t-<id> — none open
OK   note        t-<id> — <time>--main--<head>--<hash>.md
OK   scope       t-<id> — 1 touched file(s), all within scope
OK   state       t-<id> — exact (head <head>)
FAIL verification t-<id> — sh test/parse.sh — exit 1, <s>s  [reproduce: sh test/parse.sh]
finish: refused, 1 unmet
```

```bash
curl -fsSL https://majordomus.dev/install.sh | sh
```

## Live now

Everything below is published from this repository at every deployment of master; the badges
above are read from the same publication each time this page is opened.

| Open | What you get |
|---|---|
| [The challenge](https://majordomus.dev/challenge/) | an agent strays, claims it is done and comes back; watch the contract refuse it |
| [The plan](https://majordomus.dev/plan/) · [roadmap](https://majordomus.dev/roadmap/) · [status](docs/PLAN_STATUS.md) | every milestone and issue with its derived state, the dependency graph and what may run next |
| [Changelog](https://majordomus.dev/changelog/) · [releases](https://github.com/korczis/prismatic-majordomus/releases) | every release with the work it carried, composed from the layer's own records |
| [Evidence](https://majordomus.dev/evidence/) · [claims](docs/SITE_CLAIMS.md) | every claim wired to the document, the code and the test behind it |
| [Registry](https://majordomus.dev/registry/) · [commands](https://majordomus.dev/commands/) | every capability, its MCP tool, HTTP route and command, generated from one declaration |
| [The UI](https://majordomus.dev/docs/majordomus-ui/) · [the Cockpit](https://majordomus.dev/docs/cockpit/) | what `majordomus ui` and `/cockpit` show on your machine, screen by screen |
| [Mesh](https://majordomus.dev/docs/mesh/) · [monitor](https://majordomus.dev/docs/monitor/) | many machines on one journal of signed sessions, claims and handovers, followed in one stream |
| [Coverage and CI cost](https://majordomus.dev/trends/) · [token economics](https://majordomus.dev/economics/) | what each master run measured and cost, and what a session consumes with and without the tool |

## See it

One task, held to its contract. The worker never decides that it is done; the repository
does, from git and from the contract the policy declares:

```mermaid
sequenceDiagram
  autonumber
  actor P as Person
  participant W as AI worker
  participant M as Majordomus
  participant G as Git and the repository
  P->>M: majordomus start "task" --scope paths --profile
  M->>G: task record, scope claim, branch and head computed from git
  M-->>W: generated instructions: the policy, the rules, the profile
  W->>G: edits inside the scope
  W->>M: majordomus check
  M->>G: scope, state, drift, overlap with other workers
  M-->>W: OK, or findings each with the command that reproduces it
  W->>M: majordomus finish --outcome completed --verify-command
  M->>G: every line of the finish contract, verification run for real
  alt a line fails
    M-->>W: refused, naming the unmet line, and nothing is written
  else every line holds
    M->>G: outcome, handover and evidence recorded
    M-->>P: accepted, with the evidence
  end
```

Everything the repository knows is also drawn, live, on [majordomus.dev](https://majordomus.dev),
generated from this repository at every publication:

| View | What it shows | Drawn with |
|---|---|---|
| [Evidence graph](https://majordomus.dev/evidence/) | every claim this project makes, wired to the document that defines it, the file that implements it and the test that proves it | Cytoscape.js |
| [Features](https://majordomus.dev/features/) | every capability as one object: what it is made of, the interfaces it is exposed through, the rules and guarantees behind it | Cytoscape.js |
| [Program map](https://majordomus.dev/map/) | every module of the CLI and every file it reads and writes, scanned from the sources rather than drawn by hand | Cytoscape.js |
| [The method](https://majordomus.dev/method/) | doctrine → policy → rule → enforcement, this repository's own governance | Cytoscape.js, Mermaid |
| [The plan](https://majordomus.dev/plan/) and [roadmap](https://majordomus.dev/roadmap/) | milestones as outcome specifications, issues as execution contracts, and the dependency graph that decides what may run next | Apache ECharts, Mermaid, Cytoscape.js |
| [Token economics](https://majordomus.dev/economics/) | what a session consumes with Majordomus and without it, from matched runs judged by the same hidden tests | Apache ECharts |
| [Coverage and CI cost](https://majordomus.dev/trends/) | the coverage each master run measured and what each run cost, read from the runs themselves | Apache ECharts |
| [How the site is derived](https://majordomus.dev/architecture/) | the website as a projection of the repository | Mermaid |
| [Why you need this](https://majordomus.dev/why/) | the operational failure modes AI-heavy teams meet, and what Majordomus does and does not do about each | Cytoscape.js |
| [The challenge](https://majordomus.dev/challenge/) | an agent strays, claims it is done and comes back; watch it being refused | recorded run |
| [The film](https://korczis.github.io/majordomus-reel/) | every feature in one vertical film, narration, frames and sound rendered from code, its facts derived from the release | p5.js, Cytoscape.js, Apache ECharts |

Three of them, rendered with Apache ECharts from the data of the last publication; each
image opens the interactive chart it is drawn from, where every bar and point is a link:

<p align="center">
  <a href="https://majordomus.dev/plan/#chart-milestones"><img src="https://majordomus.dev/charts/plan-milestones.svg" alt="Issues of the largest milestones by derived state, drawn with Apache ECharts from the published plan; opens the interactive chart on majordomus.dev/plan" width="860"></a>
</p>
<p align="center">
  <a href="https://majordomus.dev/trends/#chart-trends-coverage"><img src="https://majordomus.dev/charts/trends-coverage.svg" alt="Coverage of master over time (lines, functions, regions), drawn with Apache ECharts; opens the interactive chart on majordomus.dev/trends" width="860"></a>
</p>
<p align="center">
  <a href="https://majordomus.dev/economics/#chart-context-history"><img src="https://majordomus.dev/charts/context-history.svg" alt="The context reduction ratio at each recorded run, drawn with Apache ECharts; opens the interactive chart on majordomus.dev/economics" width="860"></a>
</p>

On your own machine, `majordomus ui` serves how the delivery stands, every tile naming the
capability it read ([below](#interfaces)), and the server's Cockpit adds live views of the
same model: the graphs the layer implies and the trains of stacked pull requests
(Cytoscape.js), and the runtime activity plot sampled while the page is open (p5.js). The
Cockpit's stylesheet is compiled from Tailwind CSS and Flowbite components, and its controls run
on Alpine.js (the CSP build), all served from the executable's own files in
[`share/cockpit/`](share/cockpit/) ([the Cockpit](docs/COCKPIT.md)):

<p align="center">
  <img src="site/static/images/ui/ui-dashboard-1440.png" alt="majordomus ui: health, releases, the plan and the mesh, each citing its source" width="860">
</p>
<p align="center">
  <img src="site/static/images/ui/ui-mesh-inspector-1440.png" alt="majordomus ui: the mesh inspector, machines, runtimes, sessions and claims" width="420">
  <img src="site/static/images/ui/ui-dashboard-375.png" alt="majordomus ui on a phone" width="180">
</p>

## The problem

Most AI-assisted work fails for boring reasons. Too much context. The wrong rules for
the tool that happens to be open. Reasoning at maximum by default. Sessions that never
end. Two agents editing the same file. No definition of done, so "done" means the
worker said so.

These are operational-control problems, and the environments this tool was distilled
from had them at scale:

- instruction files for two AI tools in the same repository sharing **0–9 %** of their
  content: not duplicates, disjoint rule sets
- an always-loaded operating contract oscillating between **0 and about 1,100 lines**
  across roughly 200 hand edits, until a hard budget with a failing check pinned it
- **seventeen** independent cases of a check documented as blocking, present on disk,
  executable, and invoked by nothing
- full worktree isolation still producing about **3,200** concurrently modified files
  and **67** duplicated patches across forty worktrees, with nine ever merged
- **10 GB** of session notes standing in for a database, recovered by a hand-written
  runbook

Better prompts do not fix any of this.

## What it does

| | |
|---|---|
| **Layer** | one portable `.ai/` directory, readable without the tool: `.ai/repo/` is tracked and canonical, `.ai/local/` is this checkout's own and ignored; `doctor` proves the manifest resolves, every section it names exists, and nothing under `local/` is tracked |
| **Policy** | one provider-neutral `policy.yaml`; unknown keys are errors |
| **Projection** | `update` generates `CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, or any target you name, deterministically, and stamps each with the policy hash and the hash of its own content; a hand edit is detected and never silently overwritten |
| **State** | one active task per checkout in `current.yaml`, with `branch`, `head`, and `working_tree` computed from git, never authored |
| **Scope** | `start` takes the paths a task may touch; `check` and `finish` fail on files outside them; other worktrees' overlapping claims are reported |
| **Profiles** | one bundle per task class, each setting capability class, reasoning effort, verbosity, presentation, context toggles, verification, and checkpoint interval independently |
| **Handover** | append-only records with computed front matter and required sections, created atomically, never staged; `--resolve` finds the right one for this worktree and branch and labels how far git has moved since |
| **Finish** | a typed outcome and a contract evaluated line by line; nothing written when any line fails |
| **Doctor** | proves the installation is real: policy parses, every declared enforcement is actually invoked by the hook it names without a swallowed exit code, every projection matches its own stamp, the always-loaded file is under budget |
| **Watch** | reports drift between policy, projections, state, scope, and git, each finding with the command that reproduces it |
| **Plan** | milestones are outcome specifications and issues are execution contracts; status, execution waves and the next ready issue are derived from the dependency graph, never stored |

Every row above is backed by a case in [`test/cases/`](test/cases/). The README is not
allowed to say more than the tests do. The layer is the repository's, not the tool's:
Majordomus is the reference implementation that validates, projects and enforces it.

**Scoped context.** Context is a tree, not one file. Every `README.md` under `.ai/` is a
context document: front matter gives it an identity that survives a move, a scope (its
directory, its subtree, or listed paths), the providers it addresses, and how it composes
with its ancestors. `majordomus context resolve <path>` prints the documents that apply to
a path, least specific first; the nearest one adds to the chain and never silently
replaces it, and sibling directories never see each other's. `context validate` refuses a
tree with a missing contract, a duplicate id, a broken or cyclic override, or an override
of a document marked `final`; `context affected` names the documents a change set touches,
including the ones that track the code that changed; `context check-sync` is the one
command a hook runs. The model is in [`docs/CONTEXT.md`](docs/CONTEXT.md).

## Quick start

```bash
curl -fsSL https://majordomus.dev/install.sh | sh
```

Then, in the repository you want supervised:

```bash
majordomus init            # .ai/: policy, four profiles, prompts, the vendored rule baseline, workflows
majordomus update          # CLAUDE.md, AGENTS.md, GEMINI.md generated from the policy
majordomus doctor          # names the two hook lines you still need to add
```

The installer needs no git, no Rust, no Node, no Python and no root; it downloads one
archive for your machine, verifies its SHA-256 against the release metadata before
unpacking anything, and installs atomically. Pinning a version, choosing where it goes,
upgrading, uninstalling, the supported platforms and the security model are in
[`docs/INSTALL.md`](docs/INSTALL.md); building from a checkout is for contributors and is
in [`CONTRIBUTING.md`](CONTRIBUTING.md).

## Per task

Add the hook lines, run `doctor` again, commit `.ai/repo/` and the generated files.
`.ai/local/` is this checkout's own state and is ignored; it never travels through git.
Then, per task:

```bash
majordomus start "fix OAuth callback" --scope lib/auth --profile debugging
# ... the AI worker reads the generated instructions and works ...
majordomus check
majordomus finish --outcome completed --verify-command "make test"
```

The shell tool, `bin/majordomus`, is small and portable: bash 3.2 or newer, git, and
`sha256sum` or `openssl` run it on a stock macOS or Linux. It answers `init`, `start`,
`check`, `finish` and the other commands of the task cycle itself. Every command it does not
know it hands to the Rust executable it ships prebuilt as `libexec/majordomus-cli`, so
`mcp`, `serve`, `generate` and `worktree` exist only there.
Nothing is installed into your project except `.ai/` and the files the policy names. A
repository set up before the `.ai/` layer, with its data under `.majordomus/`, is moved
by `majordomus migrate` (preview with `--dry-run`); every other command refuses that
layout and names it.

## Mental model

```mermaid
flowchart TD
    H[Human / Organisation]
    M["Majordomus<br/><small>policy · state · verification</small>"]
    W1[Claude Code]
    W2[Codex]
    W3[Gemini · Cursor · local]
    V[Verified, accepted outcomes]
    H --> M
    M --> W1
    M --> W2
    M --> W3
    W1 --> V
    W2 --> V
    W3 --> V
```

An orchestrator runs any of the workers; the agent stays the worker, and Majordomus stays
the one that decides whether its work is done.

Two principles run through everything. **Git is the authority; everything else is an
aid.** Identity fields on any record are computed from git, and a body that tries to
set them is rejected. **Numbers in prose are computed or forbidden.** `doctor` fails on
a hardcoded count in the always-loaded file.

## Philosophy

Simple things should be trivial. Complex things should be possible. Weird things should
be hackable. Majordomus is opinionated by default, programmable by design, and hackable
at the edges: complexity is optional, not ambient.

- Defaults work out of the box: `init`, `update`, `doctor`, `start`, `check`, `finish`,
  and nothing about schemas.
- The repository's policy, profiles, rules, prompts and workflows are inspectable and
  customisable, declaratively, under `.ai/repo/`.
- The internals stay open: validators, provider templates, projections and the rule
  package are there to read and to extend.
- Majordomus is not a universal agent framework; its extensibility lives inside its domain.

The rule is `.ai/repo/rules/project/optional-complexity.v1.md`.

## Core principles

- Sessions are workers, not memory.
- Load minimum sufficient context.
- Externalise decisions and durable state.
- One worker, one clear scope.
- Escalate capability and reasoning only when justified, and record it.
- Execution depth is not output verbosity.
- Define done before executing.
- Verify outcomes, not activity.
- Parallelism requires isolation.
- Handovers transfer state, not transcripts.

Each is a rule object in the vendored baseline under `.ai/repo/rules/vendor/majordomus/`,
one file each, and every enforced rule names the principle it rests on; every worker
reads the same ten sentences from the same place, whichever tool it is.

## Doctrine

<details>
<summary><strong>How a principle becomes a check a machine decides, and how doctor proves the wiring</strong></summary>

A principle is a sentence a worker reads. A **doctrine** is the part of a principle a
machine can decide, and it names the code that decides it. Every rule Majordomus
enforces is a portable rule object — one Markdown file with YAML front matter — in the
package the tool ships under [`share/standard/majordomus/`](share/standard/majordomus/)
and vendors into every repository under `.ai/repo/rules/vendor/majordomus/`; the ten
principles are rule objects too, and every enforced rule names the principle it rests on
in `depends_on`. No command selects checks by hand: `check`, `finish`, `doctor` and
`watch` each ask the resolved rule set what applies to them, so a rule added to the
package is enforced from the moment it is vendored, and a repository's own rules under
`.ai/repo/rules/project/` join the same set.

A doctrine is either **blocking** (a violation stops the command with a non-zero exit)
or **advisory** (reported, and the command still succeeds). There is no third class, no
severity ladder, no baseline, and no override. The class is read at dispatch time and is
what routes the finding, so changing one word in a rule file changes whether
`majordomus check` exits 0 — and a test asserts exactly that.

The point of declaring rules is being able to check the declaration. `majordomus doctor`
walks the chain for each one, reading the source rather than the rule's description
of itself:

```
declared → validator exists → the commands it names dispatch → a blocking rule can
exit non-zero → a test proves it → CI runs that test without swallowing it
```

and in the other direction, a validator that no doctrine declares is enforcement running
under no rule, and fails. That check is itself mutation-tested: `18_doctrine_wiring.sh`
breaks each link in a throwaway copy and fails unless `doctor` goes red, because a
verifier that survives broken wiring proves nothing.

```bash
majordomus rules list          # the effective set, resolved: vendored baseline plus project rules
majordomus doctrine status     # declared, blocking, advisory, missing validators — all derived
majordomus doctrine list       # id, class, validator, the commands that enforce it
majordomus doctrine show <id>  # one rule, with its claims, its tests and the file it lives in
majordomus check --rule <id>   # run one rule
```

Full model, and what was deliberately left out: [`docs/DOCTRINE.md`](docs/DOCTRINE.md).

</details>

## Execution profiles

<!-- majordomus:begin region=profiles generator=profiles content=2899cce4b0388f29 (generated; edit the policy, then run majordomus update) -->

| profile | for | capability | effort | verbosity | context | verification | checkpoint |
|---|---|---|---|---|---|---|---|
| [`debugging`](https://majordomus.dev/profiles/) | reproduce, isolate, fix, and prove a defect fixed | strong | high → xhigh | concise | task, current state, decisions, relevant files, failing output, knowledge | verify command required, regression test required | 15m |
| [`deep-work`](https://majordomus.dev/profiles/) | design, architecture, cross-cutting change, or a problem with no known shape | strongest | high → xhigh | detailed | task, current state, decisions, relevant files, architecture notes, knowledge | verify command required, decision record required | 30m |
| [`implementation`](https://majordomus.dev/profiles/) | build a described feature or change within a known design | standard | medium | concise | task, current state, decisions, relevant files, knowledge | verify command required | 15m |
| [`routine`](https://majordomus.dev/profiles/) | small, well-understood changes; rename, bump, wording, one-line fixes | fast | low | terse | task, current state | - | 30m |

<!-- majordomus:end region=profiles -->

Capability classes are not vendor model names; the projection tells the worker to pick
the closest its environment offers. Each axis is a separate field. Add a profile by
adding a file. Full schema: [`docs/SCHEMAS.md`](docs/SCHEMAS.md).

## Example workflow

<details>
<summary><strong>One task from start to handover, with real output</strong></summary>

```
$ majordomus start "fix OAuth callback" --scope lib/auth --profile debugging
started t-20260903193012-a4f1  profile=debugging  scope=lib/auth
INFO overlap     wt-bob — claims lib/auth/oauth — contained by your lib/auth  [reproduce: majordomus check --overlap]
next: worker reads the projected instructions; checkpoint every 15m; majordomus check

$ majordomus check
OK   state       t-20260903193012-a4f1 — advanced (head 3f2a9c1)
FAIL scope       config/secrets.example — outside claimed scope (lib/auth)  [reproduce: git status --porcelain; git diff --name-only 3f2a9c1 HEAD]
OK   checkpoint  t-20260903193012-a4f1 — 7m ago, interval 15m
OK   blockers    t-20260903193012-a4f1 — none open
check: 4 finding(s), 1 failing

$ printf '# Objective\n…\n# Current State\n…\n# Next Action\n…\n' | majordomus handover
.ai/local/state/handovers/20260903T201455Z--main--9b1e2d4--c0ffee1234567890.md

$ majordomus handover --resolve      # next session, same branch
Handover: .ai/local/state/handovers/20260903T201455Z--main--9b1e2d4--c0ffee1234567890.md
Match: same_worktree_same_branch
Git state: advanced
---
# Objective
…
```

A walk-through with real output is in [`examples/minimal/`](examples/minimal/).

</details>

## Provider adapters

```mermaid
flowchart LR
    P[".ai/repo/policy.yaml<br/>+ profiles/"] -->|majordomus update| C[CLAUDE.md]
    P -->|majordomus update| A[AGENTS.md]
    P -->|majordomus update| G[GEMINI.md]
    P -->|majordomus update| T["any target the policy names"]
    L[".ai/repo/ layer<br/>plan · profiles · records"] -->|"majordomus update<br/>(documents.regions)"| D["named regions of README.md<br/>and other documents"]
    R[".ai/repo/rules/<br/>the rules themselves"]
    C -.->|read by the worker, never copied| R
    A -.-> R
    G -.-> R
    T -.-> R
```

Adapters are thin bootstraps. Each generated file tells the worker where the
repository's context lives — `README.md`, then `.ai/README.md` and its discovery
protocol — and carries no rule of its own, so a rule that exists for one provider and
not another cannot happen. `doctor` fails a generated file that carries a rule corpus of its own — a profile
table, rule bullets, a rules or lifecycle or finish-contract heading — and a
`README.md` that does not name `AGENTS.md`. The templates ship with the tool under
`share/providers/`; a repository that needs a different adapter puts its own at
`.ai/repo/providers/<provider>.tmpl`, and the rules stay where they are.

The same projection reaches the documents people write. A Markdown file the policy's
`documents.regions` names holds generated regions between two markers, each written by a
named generator out of the layer, and the rest of the file stays its author's; the glance,
the profiles, the commands and the plan's status on this page are such regions. How to add
one: [`docs/claims/document-regions.md`](docs/claims/document-regions.md).

## Commands

Every public command of the shell tool, generated from [`share/commands.yaml`](share/commands.yaml);
each name opens its page, and the full reference is [`docs/CLI.md`](docs/CLI.md). Everything
else is the Rust executable's: `majordomus <command> --help`, or the
[registry](https://majordomus.dev/registry/).

<!-- majordomus:begin region=commands generator=commands content=5ee967713bb0b30a (generated; edit the policy, then run majordomus update) -->

| command | answers | class | exit |
|---|---|---|---|
| [`init`](https://majordomus.dev/commands/init/) | Create the .ai/ layer in this repository, and refuse to overwrite an existing one. | generated-output-mutating | 0 / 2 / 10 / 13 / 15 |
| [`update`](https://majordomus.dev/commands/update/) | Regenerate every provider instruction file from the one policy, deterministically. | generated-output-mutating | 0 / 2 / 10 / 12 / 13 / 15 |
| [`doctor`](https://majordomus.dev/commands/doctor/) | It checks governance only: is Majordomus itself healthy, and is every enforcement it declares actually wired here? | read-only | 0 / 2 / 10 / 12 |
| [`watch`](https://majordomus.dev/commands/watch/) | What has drifted since the last update — policy, projections, state, retention. | read-only | 0 / 2 / 10 / 11 |
| [`start`](https://majordomus.dev/commands/start/) | Begin one scoped task under a profile, and refuse while another is active. | state-mutating | 0 / 2 / 10 / 12 / 15 |
| [`context`](https://majordomus.dev/commands/context/) | What the next worker needs to know now, in authority order and within a budget. | read-only | 0 / 2 / 10 / 11 / 12 |
| [`checkpoint`](https://majordomus.dev/commands/checkpoint/) | Record compact progress inside the active task, so the next worker does not start over. | state-mutating | 0 / 2 / 10 / 12 / 13 / 15 |
| [`handover`](https://majordomus.dev/commands/handover/) | Write an append-only continuation record, and resolve the most relevant prior one. | state-mutating | 0 / 2 / 10 / 12 / 13 |
| [`check`](https://majordomus.dev/commands/check/) | Is the current task still consistent with its policy, its scope and this checkout? | read-only | 0 / 2 / 10 / 12 / 13 |
| [`finish`](https://majordomus.dev/commands/finish/) | Evaluate the finish contract and refuse the outcome if any line of it is unmet. | state-mutating | 0 / 2 / 10 / 12 / 13 / 15 |
| [`history`](https://majordomus.dev/commands/history/) | Read the append-only ledger back, filtered by task, event or time. | read-only | 0 / 2 / 10 / 13 / 15 |
| [`decision`](https://majordomus.dev/commands/decision/) | Record a decision that was made between real alternatives, with its reason, and read them back. | state-mutating | 0 / 2 / 12 |
| [`question`](https://majordomus.dev/commands/question/) | Open a question that blocks acceptance, resolve it, and list what is still open. | state-mutating | 0 / 2 / 12 |
| [`prompt`](https://majordomus.dev/commands/prompt/) | List, show and render the repository's own prompt assets, substituting known tokens only. | read-only | 0 / 2 / 10 / 12 |
| [`evidence`](https://majordomus.dev/commands/evidence/) | Record evidence against the active task: one obligation it declared, discharged, or one validation gate of the CI model that has reported — each as a ledger line carrying the hash of the files it was taken over. | state-mutating | 0 / 2 / 12 / 13 / 15 |
| [`skills`](https://majordomus.dev/commands/skills/) | The repository's skills — provider-neutral procedures under the skills section — listed, shown and checked from the one catalogue every surface reads. | read-only | 0 / 2 / 10 / 12 / 13 |
| [`capture`](https://majordomus.dev/commands/capture/) | Record the person's raw prompts from a provider hook as a record with its renderings, draw the episode boundary from the provider's own lifecycle hooks, install those hooks, reconcile and prune the archive, and report what each provider actually does here. | generated-output-mutating | 0 / 2 / 10 / 12 / 13 / 15 |
| [`search`](https://majordomus.dev/commands/search/) | Find a durable record without reading all of them, in authority order. | read-only | 0 / 2 / 12 |
| [`doctrine`](https://majordomus.dev/commands/doctrine/) | What rules are enforced, by what, and whether each one is actually wired. | read-only | 0 / 2 / 10 / 12 / 13 |
| [`plan`](https://majordomus.dev/commands/plan/) | The milestone and issue model — validate it, read it, and move one issue through it. | state-mutating | 0 / 2 / 10 / 12 / 13 / 15 |
| [`version`](https://majordomus.dev/commands/version/) | Print the version, without needing a repository or an installation. | read-only | 0 |
| [`session`](https://majordomus.dev/commands/session/) | Open, inspect and close one execution episode. | state-mutating | 0 / 2 / 10 / 12 / 13 / 15 |
| [`knowledge`](https://majordomus.dev/commands/knowledge/) | The compiled index over what this repository states, and the candidate records it derives from what an episode did. | state-mutating | 0 / 2 / 10 / 12 / 13 |
| [`adr`](https://majordomus.dev/commands/adr/) | The repository's architecture decisions as objects: list, show, ask for the next free identity, propose one with provenance, and validate the whole set against this tree and every other ref. | state-mutating | 0 / 2 / 10 / 12 / 13 / 15 |
| [`usecase`](https://majordomus.dev/commands/usecase/) | The executable use cases: list, show, validate, run against the real tool, coverage, impact, scaffold. | state-mutating | 0 / 2 / 10 / 12 / 13 |
| [`rules`](https://majordomus.dev/commands/rules/) | The effective rule set, vendored baseline plus project rules. | generated-output-mutating | 0 / 2 / 10 / 11 / 12 / 13 / 15 |
| [`migrate`](https://majordomus.dev/commands/migrate/) | Move pre-.ai project data from .majordomus/ into .ai/, explicitly and backed up. | generated-output-mutating | 0 / 2 / 10 / 12 / 13 / 15 |
| [`recover`](https://majordomus.dev/commands/recover/) | Close episodes nobody ended, fold duplicate records, classify the stores' stray files. | state-mutating | 0 / 2 / 10 / 12 |
| [`bench`](https://majordomus.dev/commands/bench/) | Time every public command of the registry, cold and warm, and compare with the baseline. | generated-output-mutating | 0 / 2 / 10 / 12 / 13 / 15 |
| [`archive`](https://majordomus.dev/commands/archive/) | Take a snapshot of the tracked tree that can be read, or checked, somewhere else. | generated-output-mutating | 0 / 2 / 10 / 12 / 13 / 15 |

Exit codes are a contract: `0` ok, `2` usage, `10` contract unmet, `11` drift found, `12` missing artifact, `13` internal error, `15` refused. There is no "warn and continue".

<!-- majordomus:end region=commands -->

Every command reports where its time went with `MJ_TIMING=1`, and `bench` holds the
accepted state in a tracked baseline; how that works, and the rules behind it, is
[`docs/PERFORMANCE.md`](docs/PERFORMANCE.md).

## Mesh and models

<details>
<summary><strong>Several machines on one repository: identities, links, one signed journal, and the model catalogue</strong></summary>

Sessions on several machines can work one repository without colliding. Each machine holds
one Ed25519 node identity; each checkout's server is a runtime of the mesh. Runtimes find
each other over UDP multicast, a broadcast fallback, rendezvous endpoints or declared
seeds, and discovery grants nothing: a **link** is admitted only by a signed handshake
that checks the peer's key is trusted, its repository is the same one (by root commits or
a declared identity — never a path) and its protocol is compatible. Linked runtimes
replicate one journal of signed events — sessions, claims, handovers, reviews — every
heartbeat and fold it into the same state, so a claim taken on one machine is seen on every
other, a handover published on one is consumed on another, and the claims of a runtime
that stops beating expire everywhere. Exclusivity is admission on the runtime that takes the
claim plus a deterministic naming of the winner when two claims meet, not a lock across
machines: there is no fencing yet, and an expired claim can return when its runtime beats
again (milestone `mesh-journal-converges`). The whole subsystem is **off until the
repository commits an enabled `mesh` declaration** with the keys to trust, so the default
posture — nothing leaves the machine — holds until a person decides otherwise.

```mermaid
flowchart LR
  subgraph A["Machine A · one Ed25519 node identity"]
    RA["runtime: this checkout's server"]
    SA["sessions · claims · handovers · reviews"]
    SA --- RA
  end
  subgraph B["Machine B · one Ed25519 node identity"]
    RB["runtime: its checkout's server"]
    SB["sessions · claims · handovers · reviews"]
    SB --- RB
  end
  RA <-->|"signed handshake: trusted key, same repository, compatible protocol"| RB
  RA <-->|"one journal of signed events, replicated every heartbeat"| RB
```

```sh
majordomus mesh doctor      # every prerequisite on this machine, with impact and remedy
majordomus mesh identity    # this machine's node id and public key (for allowlists)
majordomus mesh peers       # machines → runtimes → sessions → claims, and each link's state
majordomus mesh claim apps --session s1 --issue '#184'   # exits 10 when a claim elsewhere holds it
majordomus mesh verify      # a live round with every peer, and whether the state converged
```

The guarantees and their tests — separate processes over TCP, and a container lab that
partitions and kills nodes on a real network — are in `docs/MESH.md`.

To follow all of it, and the executor's merges and GitHub's runs beside it, in one stream,
use `majordomus monitor`. It folds away the heartbeat noise, puts what names you first, and
resumes from one cursor across every source:

<!-- majordomus:unrun they follow a running server's stream, and --follow does not end on its own; cases 1050 and 1051 run these commands against a server with a declared mesh -->
```sh
majordomus monitor --for 1b                # the last hour, what names 1b first
majordomus monitor --follow                # keep printing what is new
majordomus monitor --follow --match '#885' --until merged --timeout 1h   # wait for one merge
```

The same stream is `majordomus_monitor` over MCP, `GET /api/v1/monitor`, and the Cockpit's
`/cockpit/monitor`. Every session-start briefing prints a line of it. `docs/MONITOR.md` is
the manual, and ADR 0133 is the decision.

Beside it, `share/models.yaml` declares the AI models this tool's world can name —
vendors, canonical ids, capabilities, context windows, provenance stated and pricing
deliberately absent — and `majordomus models route` answers which model a stated need
selects, with the reason, the fallback chain and the first failing check for every
excluded candidate. Both are ordinary capability modules: the CLI, `/api/v1/mesh*` and
`/api/v1/models*`, the MCP tools and the Cockpit's Mesh and Models pages render the
same state. `docs/MESH.md` (threat model included) and `docs/MODELS.md` are the deep
ends; ADR 0050, ADR 0067 and ADR 0049 are the decisions.

</details>

## Worktrees

<details>
<summary><strong>Where every checkout of a branch lives, derived from git rather than chosen</strong></summary>

Several sessions on one repository need several checkouts, and git has no opinion about
where they go — so every caller has one, and the answers accumulate. Majordomus derives
the answer instead, from git's own identity and the branch name, and every surface derives
it the same way:

```text
~/dev/prismatic-majordomus                  the primary checkout — hosts the trunk, never moves
~/dev/prismatic-majordomus-wt/              the container: the checkout's sibling, name + "-wt"
~/dev/prismatic-majordomus-wt/feature/x     the one worktree of branch feature/x, hierarchy kept
```

```bash
majordomus worktree create feature/improve-cli    # you choose the branch, not the path
cd "$(majordomus worktree path feature/improve-cli)"
majordomus worktree                               # where am I, and is that where I belong
majordomus worktree migrate --plan                # what is out of place, and what would move
```

Nothing registers a path: git is the registry, and adding a branch edits nothing. A
worktree somewhere else is a typed diagnostic on every surface — the command line, MCP,
`/api/v1/worktrees`, the Cockpit — and `worktree migrate` brings it home with its
uncommitted work, fingerprinted before and after. The pre-commit hook refuses a feature
branch committed from anywhere but its canonical worktree. Details:
[`docs/WORKTREES.md`](docs/WORKTREES.md); the decision: ADR 21.

</details>

## From a pull request to master

<details>
<summary><strong>How one engine takes every open pull request to master</strong></summary>

Implemented is not delivered. One engine, `majordomus prs` (ADR 0101), takes every open pull
request from the forge to master, and every surface reads its one assessment:

```mermaid
flowchart LR
  F["Forge observation<br/>prs refresh"] --> R["Relation to master<br/>git merge-tree, with the derived-merge driver"]
  R --> C["One disposition per pull request<br/>ready · needs_refresh · conflicting · waiting · held"]
  C --> Q["Ranked queue<br/>prs status · prs explain · prs plan"]
  Q --> D{"prs drain<br/>under the integration lease"}
  D -->|"observe again, decide again,<br/>land by a non-forced fast-forward"| M["master"]
  D -->|"master moved since the decision"| F
  C -->|"behind, conflicts only on derived files"| P["prs repair: master merged in,<br/>derived, pushed as a fast-forward"]
  P --> F
  M --> V["master's own verdict, then release and deploy"]
```

A merge is never forced and never decided on a master nobody judged: the drain re-observes
before it acts and lands by a compare-and-swap the forge enforces. Related pull requests travel
as one train whose top is validated once, and only one session at a time holds the landing seat.
[`docs/INTEGRATION.md`](docs/INTEGRATION.md) is the manual; `majordomus prs status` and
`majordomus prs explain <number>` say where each pull request stands and why.

</details>

## Customisation

- **Rules workers read:** rule objects under `.ai/repo/rules/project/`, one Markdown
  file each; the vendored baseline changes only through `rules vendor update`.
- **Which files are generated:** the `projections` list in the policy.
- **Which parts of a document are generated:** `documents.regions` in the policy, one entry
  per region and a generator from the list in [`docs/SCHEMAS.md`](docs/SCHEMAS.md#document-regions).
- **What "done" means:** `verification.finish_requires` in the policy, plus per-profile
  `verification.*` fields.
- **Budget for the always-loaded file:** `context.always_loaded_budget_lines`.
- **What must be wired:** the `enforcement` list; `doctor` reconciles it.
- **A new task class:** a new file in `.ai/repo/profiles/`.

Unknown keys anywhere are errors, so a typo fails loudly.

## What this is not

- not a model, and it never invokes one
- not an agent framework, orchestrator, or runtime
- not a prompt library or a memory system
- not a daemon, database, queue, or hosted service; the Rust executable's `mcp` and
  `serve` are processes a client or a person starts and owns, one shared server per
  repository on the loopback interface that ends when its last client leaves. The host's
  inventory of those servers (`majordomus runtimes --host`) needs no process of its own: it
  is read from each checkout's lease, found through a disposable cache of checkout roots and
  the process table, by whoever asks. Most of what
  they serve reads; the capabilities whose registry effect is `repository_mutation` write
  the repository, and the `initialize` instructions every client reads name them
  ([`docs/MCP.md`](docs/MCP.md))
- not a slice of any other platform; there is no shared code

## Limitations

- Majordomus is invoked by a person, a git hook, a worker following its instructions, or
  the worker's own session hooks. Those hooks run only at session and prompt boundaries,
  to record the session and hand it its briefing, and always let the worker continue:
  nothing inspects or refuses a tool call. Only Claude Code's hooks are wired; Codex and
  Gemini have hooks this tool has no adapter for yet.
- It measures tokens only in matched runs with and without it, and states a saving only
  once its publication rule is met. It measures no money: cost is the harness's own
  projection, not a bill. [`docs/ECONOMICS.md`](docs/ECONOMICS.md) says what else is not
  measured.
- Scope overlap between worktrees is reported, never blocked. Where a repository opts
  into the mesh, an exclusive claim refuses an overlapping one on every linked machine;
  that is a lease, not a lock, and during a network split both sides can claim.
- Where a profile requires a regression test, `finish` checks only whether a test-shaped
  path was touched (a `test` or `spec` directory, a `_test.` or `.spec.` file name), not
  what the test proves.
- The YAML subset is deliberately small: maps, lists, lists of maps, inline lists,
  quotes, comments. Tabs and odd indentation are refused; the Rust reader also refuses
  anchors, aliases and block scalars, which the shell reader takes as text. A flow map is
  not parsed as a map.

## Roadmap

The roadmap is not written here. Milestones are canonical records under
`.ai/repo/project/milestones/`, ordered by the dependency graph between them, and every
view of them is derived from that graph:

```
majordomus plan roadmap        # the sequence, with what is current and what is next
majordomus plan rgraph         # the same graph, as a diagram
```

Rendered at [the roadmap](https://majordomus.dev/roadmap/), with the
current state as a document in [`docs/PLAN_STATUS.md`](docs/PLAN_STATUS.md), one page per milestone.
Where it stands now, generated from the same records:

<!-- majordomus:begin region=plan-status generator=plan-status content=7d6e573ca7327cb4 (generated; edit the policy, then run majordomus update) -->

**Active milestone:** [A durable record names the worker that wrote it](https://majordomus.dev/plan/m002/) (`M002`): A durable record either names the worker that produced it or is refused, and a record written from one session can never arrive attributed to another session's task.

| milestones | count |
|---|---|
| PLANNED | [28](https://majordomus.dev/plan/) |
| BLOCKED | [32](https://majordomus.dev/plan/) |
| ACTIVE | [53](https://majordomus.dev/plan/) |
| DONE | [7](https://majordomus.dev/plan/) |

<!-- majordomus:end region=plan-status -->

Each step is gated by the previous one being real, and that is an invariant rather than a
promise: a milestone whose dependencies are not accepted is blocked, and finishing every
issue inside it does not release it. [`docs/ROADMAP.md`](docs/ROADMAP.md) explains how the
ordering, the gate and the claim linkage are derived.

## Interfaces

<details>
<summary><strong>One capability registry projected to MCP, HTTP, OpenAPI, the Cockpit, the command line and the site</strong></summary>

The Rust executable under [`apps/majordomus-cli/`](apps/majordomus-cli/) exposes the same
`.ai/` layer to programs through several interfaces that are all derived from
one capability registry: a capability is defined once, in a typed descriptor or in a
declarative file with its JSON Schema, and MCP, HTTP, OpenAPI, Swagger UI, the Cockpit, the
command line and the generated reference are projections of it, so nothing is maintained
twice.

```mermaid
flowchart TD
  D["One declaration<br/>capability! descriptor or declarative file + JSON Schema"] --> X["One executor: Context::execute"]
  X --> CLI["Command line"]
  X --> MCP["MCP tools and resources"]
  X --> HTTP["HTTP under /api/v1"]
  HTTP --> OA["OpenAPI 3.1 → Swagger UI"]
  X --> CK["Cockpit and majordomus ui"]
  X --> GEN["docs/generated and the site's data"]
  GEN --> SITE["majordomus.dev"]
```

The whole picture, with discovery, the object index and how drift is refused, is in
[`docs/HOW_IT_WORKS.md`](docs/HOW_IT_WORKS.md).

Every generated file in the repository comes out of the same executable: `majordomus
generate` writes `docs/generated/`, `share/allow/`, the provider bootstraps `AGENTS.md`
and `CLAUDE.md` (from the policy and the templates), the generated regions of this README
and of [`docs/SCHEMAS.md`](docs/SCHEMAS.md), and the site's registry and product
datasets under `site/data/registry/`; `majordomus generate --check` says which of them is
stale, and CI refuses a merge or a deploy from a stale one. The website's own generator
consumes two of those files and nothing else of the crate, so `just derive` regenerates
every derived file of the repository in dependency order and `just derive-check` names
every stale one, whichever generator owns it. The owners of every truth and the direction
of generation are in
[ADR 5](.ai/repo/adrs/0005-one-projection-plan-canonical-owners-and-the-site-as-registry-view.md)
and the graph is drawn in [`docs/GITHUB_PAGES_ARCHITECTURE.md`](docs/GITHUB_PAGES_ARCHITECTURE.md);
the site's [Executable section](https://majordomus.dev/registry/) —
the registry, every module and capability, the command line, the MCP surface, the HTTP API
and the benchmarks — is rendered from that dataset and from nothing typed by hand.

The website's front door is the same kind of projection. What the product does is stated
once, as one file per feature under `.ai/repo/features/`, holding the references that name
what the feature is made of and the editorial decisions nothing can infer; the interfaces
it is exposed through, the counts behind it, the operational moments it answers and its
route are derived from those references and refused as keys in the file. The homepage, the
[feature pages](https://majordomus.dev/features/) and the
[capability matrix](https://majordomus.dev/features/matrix/) name
no feature, module, command, provider or count of their own, and a stale product dataset
fails the build before it can be deployed. The contract is
[`docs/PRODUCT.md`](docs/PRODUCT.md) and the decision is
[ADR 23](.ai/repo/adrs/0023-product-features-are-objects-of-the-layer-and-the-landing-page-is-a-projection.md).

```bash
just build                      # cargo build of apps/majordomus-cli (or: cargo build --manifest-path apps/majordomus-cli/Cargo.toml)
just mcp                        # MCP on stdio for the client that spawned it; the first one in a repository is the shared server
just serve                      # the shared server alone: the home page at /, the UI at /ui, the docs at /docs/, the Cockpit at /cockpit, Swagger UI at /swagger, /openapi.json, /mcp
just home                       # open the running server's home page: every surface it serves
just cockpit                    # open the running server's Cockpit in a browser
just site-docs                  # build the documentation for the running server's /docs/ mount
just cockpit-assets             # build the Cockpit's stylesheet and vendor its pinned libraries (needs npm ci)
just capabilities               # every capability and its projections
just derive                     # every derived file of the repository, in dependency order
just derive-check               # every committed derived file is current; exit 10 naming the stale ones
just bench-coverage             # every operation is a benchmark target; the denominator is the registry's
just bench-run                  # time every operation: directly, over MCP (a real child), over HTTP (a real socket)
```

**Declare once, derive everything.** A capability is one `capability!` block in its
module's file; modules compose capabilities with `module!`, the root composes modules
with `compose_modules!`, and MCP, HTTP, OpenAPI, Swagger UI, the Cockpit, the command line,
the benchmark targets, the cache behaviour and the generated reference are derived from the
registry those blocks build. Adding a capability is: define the typed input and output
(with the input's benchmark cases), write the handler, add the block to its module, run
`just derive` and `just validate`. There is no step that edits an MCP registry, an
HTTP router, an OpenAPI document, Swagger, a benchmark inventory, a documentation table or
a page of the website, because none of those is written by hand: the capability's page,
its rows on the module, MCP, API and benchmark pages and its links come out of the same run. Every externally callable operation is
benchmarked through the real transports and every claim about speed is a recorded
measurement ([`docs/CAPABILITIES.md`](docs/CAPABILITIES.md), ADR 4).

**The delivery, for a person.** `majordomus ui` at `/ui` is the surface a person is sent to
first: how the delivery stands — health, the release live and the one the commits imply, the
roadmap and its milestones, the issues and the pull-request drain, the mesh, CI/CD and
deployments, the evidence and the rules — on screens composed only of what
capabilities answered. Every tile and panel names the capability it read, the route, command
and MCP tool that serve the same answer, and its technical view in the Cockpit; a value a
source does not carry reads `none` or `not answered`, never zero. Slow sources, such as the
pull-request queue, are panels on routes of their own, so a screen paints in the time of its
fastest sources ([`docs/MAJORDOMUS_UI.md`](docs/MAJORDOMUS_UI.md),
[ADR 135](.ai/repo/adrs/0135-majordomus-ui-is-the-primary-surface.md)).

![The UI's dashboard: health, releases, the plan and the mesh, each citing its source](site/static/images/ui/ui-dashboard-1440.png)

**A control plane for a person.** Beneath the UI, the same server renders the registry as pages at
`/cockpit`: what this repository holds, which capabilities exist and where each came from,
a form generated from every capability's own input schema that calls its real route, the
graphs the layer already implies (rule dependencies, decisions and what they put in force,
the shape of `.ai/`), and one health report whose every check names the engine that decided
it. It is a projection, not a second application: adding a capability adds its page, its
navigation entry, its search entry and its benchmark target with no edit to the Cockpit
([`docs/COCKPIT.md`](docs/COCKPIT.md),
[ADR 12](.ai/repo/adrs/0012-the-cockpit-is-a-projection-not-an-application.md)).

**Work you can watch.** A capability that reads every file of the layer takes longer than a
request should be held open for, so it can be run as an *execution*: it gets an id, a
lifecycle and a stream of typed events, and a browser, an agent or a terminal follows it
while it happens. `majordomus run objects.verify` prints each step as the handler reports
it; the Cockpit's Executions page shows the same run live over a WebSocket at `/events` and
restores it from the server on a reload; `executions.*` answer the same facts over HTTP and
MCP. There is no action registry and no second implementation: an execution runs a
capability of the one registry, through the one executor, and what a client may offer —
whether to ask before running it, whether a Cancel button will do anything — is read from
that capability's own descriptor
([`docs/EXECUTIONS.md`](docs/EXECUTIONS.md),
[ADR 22](.ai/repo/adrs/0033-an-execution-is-a-watched-capability-call-not-a-second-registry.md)).

**One server per repository.** The first `majordomus mcp` binds the loopback HTTP
projection beside its stdio session and logs the URL and every surface it serves (the home
page at `/`, the UI at `/ui`, the documentation at `/docs/`, the Cockpit at `/cockpit`, Swagger UI at
`/swagger`, the OpenAPI document, MCP over HTTP at `/mcp`); every later `majordomus mcp` in the same repository
attaches to it instead of starting another, and the server ends when its last client
leaves. It writes one file, a lease under `.ai/local/state/mcp/`, and nothing under the
tracked tree. Loopback is the default and no tracked file can move it; a machine that
should be reachable from another exports `MAJORDOMUS_HTTP_HOST=0.0.0.0` in its own
environment, and every server started there binds it
([`docs/MCP.md`](docs/MCP.md#the-machine-names-the-interface)).

**One web surface, discovered from its producer.** What the server serves is not a list
anybody keeps. A *surface* — the home page, the UI, the documentation, the Cockpit, Swagger UI, the
OpenAPI document, the capability routes, MCP over HTTP, a generated test or benchmark
report — is discovered from the thing that produces it: the executable's own declarations,
the site's configuration, or a `surface.json` a producer writes beside its output. One
resolution then feeds the router, the home page at `/`, the `web.surfaces` capability, the
validator, the publication and the generated reference; a surface that appears tomorrow
appears in all of them with no registration anywhere.

```text
/               the home page: every surface this process serves, grouped and linked
/docs/          this repository's documentation, the same Zola source GitHub Pages renders
/swagger        Swagger UI over the OpenAPI document
/openapi.json   the OpenAPI document, generated from the registry
/api/v1/        the capability routes; /api/v1/web/surfaces is this topology as JSON
/ui             majordomus ui: the delivery, for a person (the primary surface)
/cockpit        the registry rendered for a person: the technical layer beneath the UI
/mcp            MCP over HTTP for a second client
```

`/docs` is the documentation and `/swagger` is Swagger UI; neither name may be repurposed
for the other, which `project.web-surface-declared-once` states and `majordomus web
validate` enforces. `majordomus web list` and `web explain` say what exists and where every
value came from: [`docs/WEB.md`](docs/WEB.md),
[ADR 13](.ai/repo/adrs/0013-every-web-surface-is-discovered-from-its-producer-resolved-o.md).

**Clients start it themselves.** [`.mcp.json`](.mcp.json) (Claude Code),
[`.gemini/settings.json`](.gemini/settings.json) (Gemini CLI) and
[`.codex/config.toml`](.codex/config.toml) (Codex) name [`bin/majordomus-mcp`](bin/majordomus-mcp),
which runs `majordomus mcp` from the tree's executable and never builds it (`just build` does;
a release of the tree's generation stands in, ADR 0224). Open the repository in
any of them and the server is there; open it in two and they share one. Which tools the
distribution has an adapter for, what each reads and where each keeps its scratch
checkouts is one generated table, [`docs/generated/providers.md`](docs/generated/providers.md),
never a list written here.

**Peers see each other.** Every attached client is a peer, named by what it said in
`initialize`; `majordomus_peers` lists them and `majordomus_announce` tells the others what
a client is working on and which paths it expects to touch, so several clients in one
checkout can avoid colliding, out of the box.

**Every use case is executed, not described.** What a person does with the tool is one
file under `.ai/repo/use-cases/`, naming the commands, rules and claims it relies on and
carrying a scenario the tool runs against itself; the page it becomes shows that
execution, its maturity is observed from the evidence, and a public command no use case
runs is a gap `doctor` reports and `finish` refuses. `majordomus usecase` lists, runs,
tallies, traces and scaffolds them: [`docs/USE_CASES.md`](docs/USE_CASES.md).

**It reads what the repository declares it may.** What a worker reads of the repository is
declared once in `.ai/repo/scope.yaml` (in: the sources, the tests, the layer; out, which
wins: version control, the local half, dependencies, build outputs, secrets, generated
assets, archives, images, video, PDF, database dumps, fixtures over a limit, binary
content), and the executable discovers, indexes and serves nothing outside it. Any path can
be asked about: `majordomus scope <path>` answers in or out and names the rule. The
declaration, the judgement and its gates: [`docs/SCOPE.md`](docs/SCOPE.md).

What is canonical, how a repository adds a kind with its schema without a code change, and
how the pieces fail: [`docs/CAPABILITIES.md`](docs/CAPABILITIES.md); the MCP surface, the
shared server's lifecycle and the client configurations:
[`docs/MCP.md`](docs/MCP.md). The kinds and their schemas are read at run time from
[`share/kinds.yaml`](share/kinds.yaml) and [`share/schemas/`](share/schemas/), and the shell
tool's allow-lists under `share/allow/` are generated from those schemas.

</details>

## Contributing

Read [`CONTRIBUTING.md`](CONTRIBUTING.md) and the generated [`AGENTS.md`](AGENTS.md).
The best contribution is often a deletion. Run `bash test/run.sh` (`just test` runs it with
the Rust gate and the site data check); every behaviour has a success and a failure case.
The [`justfile`](justfile) lists what a person runs here, routed to the Rust executable
wherever it can do the job and to the shell tool for the lifecycle; `just` alone lists the
recipes. This repository supervises itself: `bin/majordomus doctor` runs in its own
pre-commit hook and in CI.

The website is a projection of this repository rather than a second copy of it: every
page is generated from `README.md`, `docs/`, the policy skeleton and `docs/CLAIMS.yaml`,
and CI refuses to deploy a tree whose derived files are stale. Editing a generated file
is never the fix. See
[`docs/GITHUB_PAGES_ARCHITECTURE.md`](docs/GITHUB_PAGES_ARCHITECTURE.md).

## Origin and licence

Majordomus distils operational patterns learned while building **Prismatic**, a much
broader cognitive and epistemic platform. The relationship is one-way; no code or
vocabulary flows back. The evidence is in
[`docs/EXTRACTION_REPORT.md`](docs/EXTRACTION_REPORT.md). MIT licence.
