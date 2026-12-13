---
id: project.the-cooperation-model-is-the-owners-word
version: 5
kind: rule
title: Work moves through seats held as mesh claims, prs drain lands every green head by a fast-forward, and every checkout is kept current
description: The owner's operating decision of 2026-10-16, relaxed by the owner on 2026-10-20 and amended by the owner on 2026-11-01 (a member's fix may travel inside a train top with attribution) and on 2026-11-30 (under release.allocation: landing, ADR 0134, nobody writes the version by hand: the release seat no longer bumps, a top carries its landing's allocation, and the lander refuses a head that does not), and carrying the owner's decision of 2026-10-22 (I3910: the guarded lander is `majordomus prs drain` and its act is a non-forced fast-forward). A seat (landing, release, repair, worker) is an exclusive mesh claim and nothing else; a worker lands its own green pull request through the guarded lander's queue, the one `majordomus prs drain` works, which fast-forwards master to the head its ci judged, a combined top included, and while master's own required check is red lands only the pull request labelled red-carrier; the landing seat composes combined tops only when heads must ship together, and a member's fix may travel inside a top as its own commit that names the member and is then carried to the member's branch; a stale checkout or branch is preserved in a rescue ref and brought current without asking; the release seat tags on master's own green ci whenever master holds landed work past the last tag, and under release.allocation: landing it records and verifies the version the landings allocated rather than bumping it. At most five builders run on one machine and none starts below 35 GiB free. Every surface that describes the model reads this record or the live claims, never a copy.
statement: Hold a seat only by holding its exclusive mesh claim; land a pull request or a combined top only through `majordomus prs drain`, by a non-forced fast-forward of master to the head whose ci succeeded and which contains the current master, a worker's own green head through the guarded lander's queue, and while master's own required check is red only the pull request labelled red-carrier; put a member's fix inside a top only as its own commit that names the member, and carry it to the member's branch; under release.allocation: landing write no version by hand, carry a top's landing allocation with `release bump --allocate` and its Version-Allocated trailer, and land no head that does not carry its allocation; preserve a stale checkout's work in a rescue ref, then bring it current without asking, and bring a pushed branch current by merging master into it; release whenever master holds landed work past the last tag; start no build beside five others or below 35 GiB free; and describe the model by pointing at this rule or reading the live claims, never by copying it.
status: active
class: blocking
depends_on: [project.integration-follows-the-current-master@3, project.an-expedited-landing-is-the-owners-word@1, project.work-is-claimed-before-it-is-built@1, project.mesh-cooperation-is-authenticated@2, project.an-exclusive-claim-lives-by-its-holders-progress@1]
tags: [process, integration, mesh, release, governance]

x-majordomus:
  tests: [test/cases/3150_the_cooperation_model_is_one_record.sh, test/cases/3824_the_bootstrap_says_what_the_cooperation_rule_says.sh, test/cases/2999_delivery_is_expedited_only_where_the_rule_says.sh, test/cases/720_integration_follows_the_current_master.sh, apps/majordomus-cli/tests/integration_executor.rs]
---

# Rationale

On 2026-10-16 more than a hundred pull requests were open, nine or more sessions worked one
machine, every landing put every other head behind master again, the primary checkout served
plan answers from a tree 779 commits behind master, and releases waited for milestones while
master moved past them. The owner's answer, quoted with its date and an English reading in ADR 0167, was: clear
milestones, issues and waves very fast; deploy, bump and verify often, from now on always;
use the mesh; split the work and cooperate; land combined tops; always update, rebase or
bring forward whatever helps, after preserving it; document it on the site and in the UI; and
make all of it derived, generated, dynamic and enforced.

What makes that safe is not new. Decisions are still taken against the current master and
named heads (`project.integration-follows-the-current-master`), the protection is still spent
only on a judged tree (`project.an-expedited-landing-is-the-owners-word`), and paths are still
claimed before they are built (`project.work-is-claimed-before-it-is-built`). What this rule
adds is who does what, how large a landing may be, and that nobody waits to be asked before
bringing a stale tree current.

## The relaxation of 2026-10-20 (version 2)

Version 1 made every landing the landing seat's: a worker handed its green head over and never
merged, builds waited for the landing seat's slot order (at most three, a load stop, a 50 GiB
floor, one queued derive), and a worker waited for a seat's word before acting. By the evening
of 2026-10-20 those waits were the bottleneck. At about 23:13 UTC the owner wrote, to session d3
and to session 0c in the same words: "hlavne prosim tebe reflektuj zmekceni pravidel, vse
updatuj, vsem dej vedet, updatni nataveni" — "above all, reflect the relaxation of the rules,
update everything, let everyone know, update the settings". Asked by d3 which relaxations he
meant, he chose all four offered: the build and disk limits, landing and merge, the sessions'
permissions, and the coordination formalities. The seats read that on the board (claim
`owner-relaxation-10-21`) as: at most five concurrent builders, a hard floor of 35 GiB free,
ids and claims still bind, and a worker lands its own green pull request through the guarded
lander's queue. That reading is what version 2 records. What did not relax: a landing is still
pinned to a head whose `ci` succeeded and which contains the current master, nothing skips a
check or a hook, and paths and identifiers are still claimed before they are built.

## The owner's decision of 2026-11-01 (version 3)

Version 2's clause 2 said a red member is fixed on its own branch, "never inside the top".
Train 13c (#2786, compose commit `af91101cfdd`, 2026-10-31T23:24Z) did not keep it: its compose
commit carries eight of f3's review patches for nine members (#925, #2615, #2610, #2582 with
#2622, #2756, #2603, #2618, #2577), "applied on the top (they travel to their members later)",
in that commit's own words. On 2026-11-01 at 02:45Z the landing seat asked the owner whether
clause 2 should allow a member's fix inside a top, and the owner chose to allow it on condition
that the fix is attributed. Version 3 records exactly that decision: a member's fix may travel
inside a train top as its own commit that names the member, and it is carried to the member's
own branch afterwards.

13c's patches are not in that form. They were made before the decision and folded into the
compose commit, not made as commits of their own that each name a member, so the decision does
not cover them after the fact. Carrying each of them to its member's branch is still owed; no
record yet shows any of the eight carried.

How a top's branch is named, the label its pull request carries and how its pull request lists
the fixes are practice, described in `docs/INTEGRATION.md`, not obligations of this rule.

## The owner's decision of 2026-11-30 (version 4)

ADR 0134 allocates the version at landing: under `release.allocation: landing` the integration
executor's refresh writes the version a landing raises the trunk to, and a combined top, which
lands without the executor, writes the same number with `majordomus release bump --allocate`
and names it in a `Version-Allocated` trailer. Version 3 still said the release seat "bumps"
and that "a release's bump may ride inside a top", which a hand-written version would contradict
once the trunk allocates at landing. On 2026-11-30 at 17:52Z session
4873c434-768a-41e5-b893-858b3beef7a0 asked the owner through AskUserQuestion, in Czech; its
English rendering is: "ADR 0134 (the version is allocated at landing) is built: PRs #3249,
#3250 and #3251 are waiting for a train. Before the landing seat flips release.allocation:
landing (I4844), your rule the-cooperation-model-is-the-owners-word must change: it still says
the release seat 'bumps' and that 'a release's bump may ride inside a top' (and ADR 0167 has the
same sentence). After the flip nobody writes the version by hand: the executor's refresh
allocates it, or on a combined top `release bump --allocate` with a Version-Allocated trailer.
How should I amend the rule?" The owner chose "Amend as proposed (Recommended)", whose text was:
"Release seat: tags, records and verifies, and no longer bumps. Top: carries its landing's
allocation (`release bump --allocate` + trailer), never a hand bump. Lander: additionally
refuses a head that does not carry its allocation (`needs_refresh version_unallocated`). The
same change goes into ADR 0167. The flip lands alone, after C1–C4." The knowledge record
`the-release-seat-allocates-not-bumps` keeps the question and the answer.

Version 4 records exactly that, and is true once the trunk's committed policy sets
`release.allocation: landing` (ADR 0134). This rule does not flip the policy: the flip is
I4844, a change of its own landed after slices C1 to C4. Until it lands the trunk allocates
nothing at landing and the release seat raises the version as version 3 said. The landing seat
lands this version before the flip, or as the first member of the train that carries it, so
that the rule already holds when the flip lands.

The file keeps its name, `the-cooperation-model-is-the-owners-word.v2.md`. The rule's identity
is the `id` and `version` above, and the file name is a convenience (`README.md` of this
directory); the Mesh screen's unit test (`apps/majordomus-cli/src/ui/mesh.rs`) and cases 3150
and 3824 read this file by that path, and renaming it would change the crate for a word.

## The owner's decision of 2026-10-22 (version 5)

On 2026-10-22 the guarded lander was a 60-second loop inside one session, reading a queue file
beside the checkouts; a machine restart ended it, #1838 sat green and unlanded for hours, and
the owner fast-forwarded master by hand. Asked that day how the autonomous lander moves master,
the owner decided that landing is a non-forced fast-forward of master to the judged head,
because only a fast-forward is a compare-and-swap the forge enforces with protection
`strict: false`: a pinned merge pins the head and not master, so two landers could each land
one, the second with a tree nobody judged. Intent `landing-survives-any-session` records the
decision and I3910 carries it; `92946d3e059` made `majordomus prs drain` land that way.

Versions 1 to 4 still named a pinned admin merge as the way a top lands and a queue file as the
way a worker lands. Version 5 records the decision: `majordomus prs drain` is the one guarded
lander, a combined top lands through it like any pull request, by the fast-forward, and while a
required check of master's own commit is red it lands only the pull request labelled
`red-carrier` (I2709; the integrator names the carrier, clause 8 of
`project.an-expedited-landing-is-the-owners-word`). A master that moved since the decision
refuses the fast-forward, and the drain observes again and decides from the new master.

# Required behaviour

1. **A seat is an exclusive mesh claim.** A session holds a seat by holding its claim through
   `mesh.claim`, releases it when it stops, and loses it when its heartbeat stops — and,
   while its server beats on, a seat whose holder waits on a dialog, hangs or crashes is
   suspended within `cooperation.session_ttl_seconds` and no longer refuses the next
   session; a holder that waits on something outside itself says so with `mesh beat
   --phase` (I3990, `project.an-exclusive-claim-lives-by-its-holders-progress`). Nothing else
   makes a session a seat: not a name on the board, not a sentence in a handover. The seats and
   the scope each one claims:

   | seat | claims | does |
   |---|---|---|
   | landing seat | `campaign/*/landing` | composes combined tops when heads must ship together and lands them through the guarded lander, `majordomus prs drain`, by a fast-forward to the head CI judged; runs the guarded lander's queue |
   | release seat | `release/seat` | tags on master's own green ci, records and verifies the site after landings, whenever master holds landed work past the last tag; under `release.allocation: landing` (ADR 0134) it no longer bumps, because the landing allocates the version, and while the trunk allocates nothing at landing it bumps as before |
   | repair lane | `refs/heads/*` | merges master into a pull request that conflicts, on that pull request's own branch, one claim per branch |
   | worker | the paths of its one issue | one issue, one pull request: announces on the board, claims on the mesh, asks for a mesh review, lands its own green head through the guarded lander's queue |

   The Mesh screen of the UI (`/ui/mesh`) reads these scopes from the live claims of
   `mesh.state` and draws who holds each seat now; its seat table and this table name the same
   scopes, and case 3150 and the screen's own test hold the two to each other.
2. **A combined top is the landing seat's unit of work.** Its members are pull requests whose
   heads conflict with nothing in authored paths, decided by a chain of `git merge-tree` from
   the current master. The derived files are regenerated once, after the merge commit. One
   validation run judges every member. A red member is dropped from the top and fixed on its
   own branch, or its fix travels inside the top as its own commit that names the member, and
   is carried to the member's branch afterwards. The top lands like any pull request, through
   `majordomus prs drain`, by one non-forced fast-forward of master to the top's head, and
   only when that head's `ci` concluded success and the head contains the current `origin/master`;
   no landing passes `--admin`. A member the top carries is held by the label
   `hold` until the top lands, and is then `redundant` (the forge marks it merged); the drain
   closes nothing. Under
   `release.allocation: landing` (ADR 0134) a top carries its landing's allocation, written by
   `majordomus release bump --allocate` and named by the commit's `Version-Allocated` trailer,
   and never a hand bump; while the trunk allocates nothing at landing, a release's bump may
   still ride inside a top. The pull request of a top names its members and their heads.
3. **Always current, preserved first.** A checkout or branch found behind master is brought
   current by whoever finds it, without asking. Before anything is moved, what it holds is
   preserved: uncommitted work as `git stash create` recorded under `refs/rescue/<name>` by
   `git update-ref`, anything else as a patch under `<repository>-rescue/`, the primary
   checkout's sibling. A checkout, or a branch no other session or forge reads, may then be reset,
   rebased or fast-forwarded. A pushed branch is brought current by merging master into it and
   pushing a fast-forward; it is never force-pushed.
4. **Release often.** The release seat cuts a release whenever master holds landed work past
   the last tag, not once per milestone. A tag is still pushed only on a commit whose `ci`
   succeeded (`scripts/ci/release-verdict`), and the site is verified after it.
5. **One record, read everywhere.** The integration, mesh and release documents point at this
   rule and ADR 0167 rather than restating the seats; the site renders both from these files;
   the UI reads the seats from the mesh. A copy of the seat table anywhere else is a defect.
6. **A worker lands its own green head.** A worker whose pull request is green leaves it in the
   guarded lander's queue, the one `majordomus prs status` shows and `majordomus prs drain`
   works (no file names what lands), and does not wait for a seat. The lander fast-forwards
   master only when the newest `ci` check run on the pull request's head concluded success,
   that head is still the pull request's head, and it contains `origin/master`; while a required
   check of master's own commit is red it lands only a ready pull request labelled
   `red-carrier`, and with none ready it lands nothing and says why. Under `release.allocation: landing` (ADR 0134) it also refuses a
   head that does not carry its landing's allocation, as `needs_refresh` with
   `version_unallocated:VERSION`. Anything else stays queued and is named. A head that must ship
   with others still goes to the landing seat as a member of a combined top (clause 2).
7. **Builds are bounded by the machine, not by a slot order.** At most five builders run at
   once on one machine, and none starts while less than 35 GiB is free. Within those limits a
   session builds when it needs to, and says so on the board; it does not ask for a slot.
   Identifiers, paths and seats are still claimed on the mesh before they are used, and after
   every completed step a session tells the peers it affects.
8. **Cleanup that loses nothing is done without asking, and announced.** A worktree whose
   branch is merged, whose tree is clean and in which no process works is removed with
   `git worktree remove`, never `--force`; Docker's build cache, anonymous volumes and dangling
   images are pruned. Each removal is announced on the mesh. Anything that holds unlanded or
   uncommitted work is preserved first (clause 3) and is not cleanup.

Two things this rule does not grant. The Claude Code permission rules of the machine
(`autoMode.allow` and the settings files) are the owner's to write: a session hands the owner
the text to paste and never edits them, so no document claims more autonomy than the settings
give. And the local pre-commit and pre-push gates are judged by their own issue in the CI
critical path, not by this rule.

# What it amends, and what still holds

Version 5 changes the act of landing, as the owner decided on 2026-10-22: clause 2's top and
clause 6's worker both land through `majordomus prs drain` by a non-forced fast-forward, the
landing seat's row says so, and the lander gains one hold, master's red, which only its named
carrier passes. The pinned admin merge and the queue file are no longer ways to land. Nothing
about what may reach master is looser: the head still has a green `ci` and contains the current
master, and a fast-forward is refused by the forge when master moved. The expedited landing past
the required check stays the owner's own exception, under
`project.an-expedited-landing-is-the-owners-word` and ADR 0155, and is not the lander's act.

Version 4 changes three sentences, each true once `release.allocation: landing` is set (ADR
0134; the flip is I4844), as the owner decided on 2026-11-30: the release seat's row no longer bumps, clause 2's
"a release's bump may ride inside a top" becomes a top that carries its landing's allocation,
and clause 6's lander also refuses a head that does not carry its allocation. Nothing about
what may reach master is looser: every pin of version 3 holds, and the lander gains a refusal.

Version 3 widens one sentence of clause 2, "never inside the top": a member's fix may travel
inside the top as its own commit that names the member, and is carried to the member's branch
afterwards, as the owner decided on 2026-11-01. It adds nothing else. Nothing about what may
reach master is looser: the top still lands only pinned to a head whose `ci` succeeded and
which contains the current master.

Version 2 lifts two words of version 1's worker row, "never merges": a worker's own green head
is landed through the guarded lander's queue, under exactly the pin the landing seat lands
under, so nothing about what may reach master is looser. It replaces the landing seat's slot
order with the two machine limits of clause 7. Everything below holds as in version 1.

ADR 0101 left batches to a person, and this is the owner taking that decision: a combined top
is the landing seat's ordinary unit, not an exception. The integration executor is the lander:
`majordomus prs drain` lands one ready pull request at a time, a top being one pull request,
and never passes `--admin`, as `project.integration-follows-the-current-master` requires of
integration code. ADR 0155's
"one landing at a time" now reads "one landing seat at a time"; a landing may carry a whole
top. Every other clause of both rules holds: decisions name the master and heads they were
taken against, no check, hook or gate is skipped, `--no-verify` is never used, a release is
never expedited, and every decision leaves its evidence.

# Enforcement points

- `test/cases/3150_the_cooperation_model_is_one_record.sh`: the seat scopes this rule names
  are the ones the Mesh screen classifies, the landing it documents is `majordomus prs drain`'s
  fast-forward to a judged head that contains master, neither this rule nor ADR 0167 names an
  admin merge or a queue file as a way to land, and the integration, mesh and release documents
  point at this rule and ADR 0167 without copying the seat table.
- `apps/majordomus-cli/tests/integration_executor.rs`: a green train is fast-forwarded and
  verified (`a_green_train_is_fast_forwarded_and_verified`), a fast-forward onto a master that
  moved is refused and decided again, and while master is red only its carrier lands
  (`while_master_is_red_the_drain_lands_only_its_carrier`) and with no carrier named master's
  verdict is not read (`without_a_named_carrier_the_drain_does_not_read_masters_verdict`).
- `apps/majordomus-cli/src/ui/mesh.rs`, its unit test `every_seat_is_named_by_the_rule`: the
  converse, every seat the screen draws is a scope this rule names.
- `test/cases/2999_delivery_is_expedited_only_where_the_rule_says.sh` and
  `test/cases/720_integration_follows_the_current_master.sh`: the executor still never names
  `--admin`, and a release still waits for its verdict.
- Carried by other workers on 2026-10-16, each its own pull request, and named here so that
  clause 3 has a starter: a new worktree starts from the remote trunk rather than a stale local
  master (`majordomus worktree create`, pull request #1291, case 3131); `majordomus start`
  makes sure the checkout's server runs before its task claims its scope on the mesh (pull
  request #1288, case 3151); and a checkout reports how far it stands behind the remote trunk
  wherever it is read (rule `project.a-checkout-serves-the-current-trunk`, branch
  `feature/a-checkout-serves-the-current-trunk`, case 3176). When they land, their cases join
  this rule's tests.

- `test/cases/3824_the_bootstrap_says_what_the_cooperation_rule_says.sh`: the bootstrap
  paragraph every provider's instruction file carries says what clauses 6 and 7 say (a worker
  lands its own green head through the guarded queue; five builders, 35 GiB) and no longer says
  "never merges", each provider template carries the same paragraph, and it names this rule.

Clauses 2, 3 and 6 are also acts of a session, and are decided by the record: the landing claim
on the mesh, the members and the judged head named in the top's pull request, the queued pull
request and the head the lander pinned, and the rescue refs left before a move. Clause 7's two
limits are held in code by the build guard in `lib/rust_bin.sh` (I3825): it refuses a local
build beside five running builders (`mj_rust_builders_check`) and below 35 GiB free
(`mj_rust_min_free_default`, the machine floor), naming the limit, the measured value and the
override. A CI runner and an offload run keep the 5 GiB build floor: a runner's volume is its
job's alone, and an offload host is admitted by the `min_free_gib` its declaration states.

# Verification

`bash test/run.sh 3150_the_cooperation_model_is_one_record`, the same for cases 2999, 720 and
3824, `cargo test --lib ui::mesh`, and `cargo test --test integration_executor`.
