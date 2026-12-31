# Convergence baseline of 2026-12-16

Recorded 2026-12-16 between 22:05Z and 22:15Z against origin/master `82623c4056b8`, for the brief
kept verbatim at `campaigns/majordomus-backlog-convergence-20261216/00-BRIEF.md`. This is a
measurement taken once, kept as evidence; it is replaced by measuring again, never edited.

| file | what it holds |
|---|---|
| `pr-inventory.tsv` | every open pull request: head, draft, GitHub's mergeability, last update, labels, the worst state of its check rollup (`failure` > `pending` > `cancelled` > `success`), the issue ids in its title |

## What was measured

| fact | value | source |
|---|---|---|
| open pull requests | 273 (262 open, 11 draft) | `gh pr list --state open --limit 400` |
| mergeable / conflicting | 19 / 254 | same, `mergeable` |
| check rollup | failure 208, success 58, cancelled 5, none 2 | same, `statusCheckRollup` |
| mergeable and green | #3665, #3627 (both `ci:yielded`) | `pr-inventory.tsv` |
| last updated | 2026-10: 1, 2026-11: 51, 2026-12: 221 | same, `updatedAt` |
| READY issues offered by `proceed.plan` | 448 candidates; ACTIVE 5, BLOCKED 524, VERIFY 3 | `majordomus_proceed_plan` |
| open master validate runs | 4, three of them on the superseded head `8ded34f` (49553197892, 49682508850, 49831879720) and one on `82623c405` (49877316988), all queued or partly queued | `gh run list --branch master --workflow validate` |
| self-hosted runners | lundra-1 offline and busy, lundra-3 online and busy, proton-ci online, imac-1 online | `gh api .../actions/runners` |
| integration brief | "232 open, nothing ready, last merge #3614 4 d ago", observed 2026-12-12; GitHub shows merges on 2026-12-16 (#3678, #3696, #3699, #3700) | `majordomus brief` against `gh pr list --state merged` |

## The bottleneck, from those numbers

Integration, not implementation. 254 of 273 open pull requests conflict with master, and the
lundra label had one working runner. That runner was spent on a duplicate validate of a
superseded master head, while the current head's `rust` jobs and train #3592 waited behind it.
Opening more pull requests adds to the queue that is already the constraint. So the first units
of this campaign are of two kinds. One frees capacity: cancel the duplicate validates by mesh
consensus (review `r-27bda5e63a97`). The other stops duplicate work from being handed out.

## A planning defect, observed live

At 22:05Z `proceed.plan` selected I4291 and listed I4669 second, as issues no other worker
holds. I4291 is carried by the open pull request #2983 and by the integration top #3676, and
I4669 is carried by #3676. A worker that followed the selection would have reimplemented
landed-pending work. The fix exists: I4562 ("an issue in flight on a branch or an open pull
request is held"). It was written on 2026-11-08 and stranded on
`refs/rescue/wt/chore-plan-proceed-ignores-in-flight-prs`, and I4859 tracks it. Its revival
onto master is the first atomic unit of this campaign, on branch
`fix/I4562-proceed-holds-in-flight-issues`.

The integration brief's "last merge 4 d ago" is the executor's observation of 2026-12-12 and
not GitHub's merge history. A brief that reads an old observation as the present overstates
the stall.

## What the owner's commentary adds

At about 22:41Z the owner pasted the same brief again with a Czech commentary
(`01-BRIEF-WITH-OWNER-COMMENTARY.md`) and a GitHub review of the same day (`02-GITHUB-REVIEW.md`).
Both are kept verbatim. The commentary adds one blocking invariant:

> Every completed work unit MUST trigger evidence-based backlog reconciliation before another
> work unit is selected. An execution engine that continues using a stale plan after a
> material state transition is non-compliant.

It also makes three decisions:
- No separate `/converge` orchestrator. `/proceed` selects and executes, `/evolve` evaluates
  and improves, `finish` decides what is done, and the integration engine decides what is
  delivered.
- Throughput is measured after integration, not when a PR is opened.
- Five properties are to be machine-tested: one issue has one delivery chain; the plan is
  recomputed after every outcome; evidence is a condition of closing; metadata matches
  delivery; and net debt goes down.

The review sets the order. Consolidate rather than expand. Evidence comes first, P0 by
milestone: revision-bound test evidence (21/39) and revision-bound quality review (0/13).
Mesh end-to-end and delivery from intent to deployment follow it.

These meet what was measured above as follows:

| commentary | what exists | what it means for the next units |
|---|---|---|
| reconcile before selecting | `proceed.plan` reads holds from the board and the mesh. It does not read delivery, so a stale plan hands out issues in flight. | I4562 is the first unit. It is the smallest change that makes selection read the delivery state. |
| one issue, one delivery chain | `plan.delivery` places an issue at `branch` or `pr_open` | the same fix: an issue already in a PR is held, not handed out again |
| throughput after integration | `plan.delivery` stages; the landing seat | no new metric. Units are counted when `plan delivery` reads them merged and served. |
| no `/converge` | `/proceed` (`docs/PROCEED.md`) | the module map below stays a map. No engine is added. |
| evidence first | milestones of revision-bound evidence and quality review | the next implementation unit after integration capacity is drawn from those milestones, not from M002 |

A few minutes later the owner added two more documents, also kept verbatim:
`03-MASTER-METAPROMPT-CONTINUOUS-DELIVERY.md` and `04-EXECUTION-MISSION.md`.

They widen the definition of done:
- a unit counts only when it has been integrated, released, deployed and observed live;
- every relevant surface (UI, UX, DX, tooling, documentation, majordomus.dev) is updated from
  canonical state;
- a recurring failure becomes an enforced invariant.

They also fix the first phase. The mission's "Phase 1: Clear delivery congestion" puts landing
existing work ahead of new work. This matches the bottleneck measured above, so the order holds:
1. integration capacity: the stale trunk validates, the janitor gap, and the 254 conflicting
   pull requests that the integration engine can repair;
2. the planning defect (I4562);
3. evidence milestones.

The global instructions already hold the live-surface obligations: done means merged, served,
verified in a browser and shown to the owner. The fleet packs enforce them. These documents
add no new rule for them; a unit of this campaign is reported against those obligations.

## The brief's modules, mapped onto what exists

The brief asks for sixteen modules. Each one already has a canonical owner, so this campaign
adds no engine of its own. A module's procedure is its owner's procedure.

| module | canonical owner | gap measured today |
|---|---|---|
| 00-bootstrap | `majordomus context`, `context resolve`, `devcontext.compile`, `brief.session` | none |
| 01-inventory | `plan.issues`, `plan.delivery`, `plan.flight`, `majordomus prs` (`integration.queue`), `scripts/github-sync` | the integration observation is 4 days old |
| 02-classify | derived status vocabulary (`lib/project.awk`), `obligations.vocabulary`, `commit.scopes` | none |
| 03-dependencies | `lib/project.awk` waves, BLOCKED and cycle findings; `plan.waves`, `plan.validate` | none |
| 04-prioritize | `plan.next`, `proceed.plan` (ADR 0177), `plan.roadmap` | `proceed.plan` hands out issues in flight (I4562) |
| 05-atomic-execute | `devtask.implement`, `majordomus start` / `check` / `finish`, `plan.transition` | none |
| 06-verify | `gates.completion`, `gates.state`, `obligations.closure`, `evidence.*`, the finish contract | none |
| 07-integrate | `integration.*` (`apps/majordomus-cli/src/integration/`), the landing seat, skills `integrator`, `rebaser` | 254 conflicting heads |
| 08-milestones | milestone status and gate in `lib/project.awk`, `devtask.milestone`, `plan.roadmap` | none |
| 09-debt | shrink-only baselines under `.ai/repo/` checked by `scripts/ci/*-check`, `quality.report` | no single debt summary |
| 10-retag | `scripts/github-sync` label derivation, `pr-meta.yml` | none |
| 11-refine | `plan.drift`, `intents.propose`, `plan.allocate` | an outcome does not revise the plan by itself |
| 12-evolve | skill `evolve`, `knowledge.*` | none |
| 13-report | `brief.session`, `monitor.stream`, skills `progress-report`, `report-verification-state` | none |
| 14-recover | `handover`, `mesh.handover.*`, `continuity.resume`, `recover.orphans` | rescue refs are read, never listed by a capability |
| 15-convergence | `convergence.report`, `proceed.step` (`Implement` / `Wait` / `Done`), `plan.drift`, `obligations.closure` | no single verdict joins plan, queue, drift and holdings |

The loop the brief describes is `/proceed` (`docs/PROCEED.md`): `proceed.step`, then
`peers.announce`, then `devtask.implement`, then a worker per `fan_out` item, repeated by
`/loop` until `done`.
