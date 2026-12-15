---
schema: adr/v1
id: adr-0167
kind: adr
title: Work moves through seats on the mesh, lands in combined tops, and every checkout is kept current
status: proposed
date: 2026-10-16
tags:
  - integration
  - governance
  - mesh
  - release
related:
  - file:.ai/repo/rules/project/the-cooperation-model-is-the-owners-word.v2.md
  - file:.ai/repo/adrs/0101-pull-requests-are-integrated-one-at-a-time-against-the-current-master.md
  - file:.ai/repo/adrs/0129-a-train-of-pull-requests-lands-in-one-run-of-the-required-check.md
  - file:.ai/repo/adrs/0155-an-expedited-landing-is-the-owners-word.md
  - file:.ai/repo/rules/project/integration-follows-the-current-master.v3.md
  - file:.ai/repo/rules/project/an-expedited-landing-is-the-owners-word.v1.md
  - file:.ai/repo/rules/project/work-is-claimed-before-it-is-built.v1.md
  - file:.ai/repo/rules/project/mesh-cooperation-is-authenticated.v2.md
  - file:docs/INTEGRATION.md
  - file:docs/MESH.md
  - file:docs/RELEASE.md
  - file:apps/majordomus-cli/src/ui/mesh.rs
  - test:test/cases/3150_the_cooperation_model_is_one_record.sh
provenance:
  origin: authored
---

# 167. Work moves through seats on the mesh, lands in combined tops, and every checkout is kept current

## Context

ADR 0101 made integration one typed subsystem that lands one pull request per run of the
required check, and listed batches among the alternatives it rejected: "They remain a
person's decision, not the executor's." ADR 0155 recorded the owner spending the branch
protection for a named lander, one landing at a time, pinned to a judged head.

By the morning of 2026-10-16 more than a hundred pull requests were open (107 at 09:10Z),
nine or more sessions worked the repository at once on one machine, and three defects of the
practice were measured rather than argued:

| what happened | what it cost |
|---|---|
| each landing put every other open head behind master again | a merge of master, a derive and a run of about an hour per pull request, so the queue grew faster than one lander could drain it |
| the primary checkout stood 779 commits behind master | its server answered the plan from that tree, and a session cancelled a sweep of fourteen issues after finding thirteen of them already done on master |
| releases waited for milestones | the published site and binaries named a version that master had long passed |

The owner answered the sessions that morning. The words, as written to them, in Czech, with
an English reading beside each:

- "strasne rychle odbavovat milestones/issues/waves, deploy+bump+vv often, from now always,
  use majordomus mesh" (clear milestones, issues and waves very fast; deploy, bump and the
  rest often, from now on always; use the Majordomus mesh).
- "rozdelte si to, spolupracujte a at to odsejpa" (split the work between you, cooperate,
  and make it move).
- Asked whether to land combined tops or one pull request at a time: combined tops; and a
  standing approval for pinned admin merges, each pinned to its head, only when that exact
  head's `ci` concluded success and the head contains the current `origin/master` (no longer a
  way to land since the amendment of 2026-10-22: `majordomus prs drain` fast-forwards).
- "moje rozhodnuti je vzdy vse updatovat, rebasovat, force-forward, whatever helps, document
  it, describe it (gh pages / official pages / ui) a pokracuj s puvodnim planem" (my decision
  is always to update everything, rebase, force forward, whatever helps; document it,
  describe it on the published site and in the UI, and continue with the original plan).
- "vse derived, inferred, generic, generated, dynamic, enforced for future" (everything
  derived, inferred, generic, generated, dynamic, and enforced from now on).

## Decision

The practice in force is rule `project.the-cooperation-model-is-the-owners-word`. It is the
one record of it: the integration, mesh and release documents point at the rule rather than
restating it, the site renders the rule and this decision from these files, and the Mesh
screen of the UI (`/ui/mesh`) draws who holds each seat from the live claims of the mesh,
never from a list of names.

1. **Seats are mesh claims.** A seat is held by holding its exclusive claim on the mesh, and
   nothing else makes a session a seat. The landing seat holds
   `campaign/<campaign>/landing` while it lands; the release seat holds `release/seat`; a
   repair lane holds `refs/heads/<branch>` for each branch it brings current; a worker
   holds the paths of its one issue. Because the seat is the claim, it moves when the claim
   moves, a crashed holder's seat expires with its heartbeat, and the UI reads it from
   `mesh.state` rather than from anybody's memory.
2. **Combined tops.** The landing seat may land many pull requests in one run of the
   required check: master plus the heads of pull requests that conflict with nothing in
   authored paths (decided by a chain of `git merge-tree`), derived files regenerated once
   after the merge commit, one validation run judging every member, a red member dropped and
   fixed on its own branch, and one pinned landing of the top (since the amendment of
   2026-10-22, a non-forced fast-forward by `majordomus prs drain`), after which the forge marks
   every contained pull request merged. While the trunk allocates nothing at landing, a
   release's bump may ride inside a top; under `release.allocation: landing` (ADR 0134) a top
   carries its landing's allocation instead, never a hand bump (amendment of 2026-11-30).
3. **Always current.** A stale checkout or branch is brought current without asking anyone,
   after what it holds is preserved: `git stash create` and `git update-ref
   refs/rescue/<name>` for uncommitted work, a patch under `<repository>-rescue/` for
   anything else. A checkout or a branch nobody else has fetched may be reset, rebased or
   fast-forwarded; a pushed branch is brought current by merging master into it and pushing
   a fast-forward.
4. **Release often.** The release seat cuts a release whenever master holds landed work
   past the last tag, not once per milestone, and verifies what the site serves afterwards.

### What this amends

ADR 0101's executor is unchanged: `majordomus prs drain` still lands one ready pull request
at a time, never passes `--admin`, and holds its lease while it acts. What changes is the
lander's own act. ADR 0101 left batches to a person; the owner has made that decision, so a
combined top is no longer a hand-built exception but the landing seat's ordinary unit of
work. ADR 0155's clause "one landing at a time" now reads: one landing seat at a time, and a
landing may carry a whole top.

### What still holds

- Every decision is taken against the current `origin/master` and the head SHAs it names,
  and is acted on only while they still hold; `--match-head-commit` refuses a head that
  moved.
- No landing passes `--admin`: since the amendment of 2026-10-22 the lander is
  `majordomus prs drain` and its act is a non-forced fast-forward of master to a head whose
  `ci` concluded success and which contains the current master.
- No check, hook or gate is disabled, skipped or edited to land; `--no-verify` is never used.
- A release is never expedited: a tag is pushed only on a commit whose `ci` succeeded
  (`scripts/ci/release-verdict`).
- No pushed branch is force-pushed. The owner's "force-forward" is read as "bring it
  forward by whatever helps"; on a branch other sessions and the forge read, what helps is a
  merge, because a rewritten remote head cannot be recovered by the rescue ref of the
  session that rewrote it.
- Evidence is recorded for each decision: the master and head a top was built from, its
  members, the run that judged it, and the commit production serves after it.

## Consequences

Throughput is no longer bounded by one pull request per run: a top of twenty members costs one
run. A top's red is attributed by its jobs to a member, which is dropped and fixed on its own
branch, so the attribution ADR 0101 protected survives at the cost of one more run per red
member.

Combined tops are still assembled by the landing seat's own procedure, not by a capability of
the executor; the typed `prs compose` that would record a top's members as a manifest never
landed. Until it does, the record of a top is its pull request: its body names the members
and their heads, and since the amendment of 2026-10-22 master becomes the top's head itself.

Three enforcement points are carried by other workers and are named by the rule as they land:
a new worktree starts from the remote trunk rather than a stale local master; `start` makes
sure the checkout's server runs before a task begins; and a checkout that has fallen behind is
detected and brought current.

## Alternatives rejected

- **Keep one pull request per run.** Measured on 2026-10-15 and 16: the queue outgrew it.
- **Name the seats in a document.** A list of sessions is stale the moment one reconnects;
  the claim is already the fact, so the UI reads the claim.
- **Force-push stale branches.** It is fast for the session that does it and destroys work
  another session pushed in the meantime; a merge of master costs one commit.

## Amendment, 2026-10-20: a worker lands its own green head

At about 23:13 UTC on 2026-10-20 the owner relaxed the model: "hlavne prosim tebe reflektuj
zmekceni pravidel, vse updatuj, vsem dej vedet" ("above all, reflect the relaxation of the
rules, update everything, let everyone know"), choosing every relaxation offered (build and disk
limits, landing and merge, the sessions' permissions, coordination formalities). The seats read
it as: a worker lands its own green pull request through the guarded lander's queue, pinned
exactly as a top is pinned; at most five builders on one machine and none below 35 GiB free;
cleanup that loses nothing is done without asking and announced; ids, paths and seats are still
claimed first. Rule `project.the-cooperation-model-is-the-owners-word` version 2 records it
(I3824); the landing seat keeps combined tops for heads that must ship together. What may reach
master is unchanged: a head whose `ci` succeeded and which contains the current master.

## Amendment, 2026-11-01: a member's fix may travel inside a top

At 02:45 UTC on 2026-11-01 the landing seat asked the owner whether clause 2 should allow a
member's fix inside a combined top, after train 13c (#2786, compose commit `af91101cfdd`) had
folded eight review patches for its members into its compose commit. The owner chose to allow
it on condition that the fix is attributed. Rule `project.the-cooperation-model-is-the-owners-word`
version 3 records exactly that: a member's fix may travel inside a train top as its own commit
that names the member, and it is carried to the member's branch afterwards. Decision 2's "a red
member dropped and fixed on its own branch" and the Consequences' "dropped and fixed on its own
branch" now read with that second remedy beside them. 13c's patches predate the decision and are
not in its form; carrying them to their members' branches is owed. How a top's branch is named,
the label its pull request carries and how it lists its fixes are practice in
`docs/INTEGRATION.md`, not part of the decision. What may reach master is unchanged: a head
whose `ci` succeeded and which contains the current master.

## Amendment, 2026-11-30: under landing allocation nobody bumps by hand

ADR 0134 allocates the version at landing: under `release.allocation: landing` the integration
executor's refresh writes the version a landing raises the trunk to, and a combined top writes
the same number with `majordomus release bump --allocate` and a `Version-Allocated` trailer. At
17:52Z on 2026-11-30 session 4873c434-768a-41e5-b893-858b3beef7a0 asked the owner through
AskUserQuestion, in Czech, how to amend the cooperation rule, whose release seat still "bumps"
and whose clause 2, like decision 2 here, said "a release's bump may ride inside a top". The
owner chose "Amend as proposed (Recommended)", whose text was: "Release seat: tags, records and
verifies, and no longer bumps. Top: carries its landing's allocation (`release bump --allocate`
+ trailer), never a hand bump. Lander: additionally refuses a head that does not carry its
allocation (`needs_refresh version_unallocated`). The same change goes into ADR 0167. The flip
lands alone, after C1–C4." Rule `project.the-cooperation-model-is-the-owners-word` version 4
records it, and decision 2 above now reads with it. Both hold under `release.allocation:
landing`; the flip itself is I4844's, landed alone, and until it lands the trunk allocates
nothing at landing and a release's bump may still ride inside a top. Decision 4's release seat
under landing tags, records and verifies the version the landings allocated. What may reach
master is unchanged, and the lander gains one refusal: a head that does not carry its
allocation stays queued.

## Amendment, 2026-10-22: `prs drain` lands, by a fast-forward

Recorded on 2026-12-05 (I3910). On 2026-10-22 the guarded lander was a 60-second loop inside
one session, reading a queue file beside the checkouts; a machine restart ended it, #1838 sat
green and unlanded for hours, and the owner fast-forwarded master by hand. Asked that day how
the autonomous lander moves master, the owner decided that landing is a fast-forward, because
only a fast-forward is a compare-and-swap the forge enforces with protection `strict: false`
(intent `landing-survives-any-session`). A pinned merge pins the head and not master, so two
landers could each land one, the second with a tree nobody judged.

So `majordomus prs drain` is the one lander, and its act is a non-forced fast-forward of master
to the head whose `ci` succeeded and which contains the current master
(`docs/INTEGRATION.md`, *One merge at a time*). A master that moved since the decision refuses
the update, and the drain observes again and decides from the new master. A combined top lands
like any pull request; a member a train carries is held by the label `hold` until the train
lands and is then `redundant`, and the drain closes nothing. While a pull request is labelled
`red-carrier` and a required check of master's own commit is red, the drain lands only that
carrier (I2709). Decision 2's pinned merge, the context's standing approval for pinned admin
merges and the queue file are no longer ways to land. Rule
`project.the-cooperation-model-is-the-owners-word` version 5 carries the same amendment. The
expedited landing past the required check stays the owner's own exception, under rule
`project.an-expedited-landing-is-the-owners-word` and ADR 0155, and is not the lander's act.
