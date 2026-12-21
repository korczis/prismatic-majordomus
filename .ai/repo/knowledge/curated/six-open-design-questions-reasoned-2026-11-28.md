---
schema: knowledge/v1
id: six-open-design-questions-reasoned-2026-11-28
kind: knowledge
class: fact
title: "Six open design questions of 2026-11-28, reasoned through majordomus reasoning before any reached the owner: five settled, three of them with an act for a lane, and one for the owner"
description: "When a session meets one of these questions again: release bump PRs without a person, a dev release and the release-path yield, intent-lifecycle#model-is-gated, slice 5 against github-check, #3210's roadmap moves, #2598 against #2612"
status: verified
epistemics: inferred
date: 2026-11-28
tags:
  - reasoning
  - release
  - intent
  - plan
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/ci/release-path.yaml
    - file:.ai/repo/adrs/0085-the-version-is-authored-once-and-shipped-as-a-projection.md
    - file:.ai/repo/project/intents/intent-lifecycle.yaml
    - file:.ai/repo/project/milestones/intent-lifecycle.yaml
    - file:.ai/repo/evidence/ledger.json
relations:
  - type: relates_to
    target: file:.ai/repo/ci/release-path.yaml
  - type: relates_to
    target: file:.ai/repo/project/intents/intent-lifecycle.yaml
  - type: relates_to
    target: file:.ai/repo/project/milestones/intent-lifecycle.yaml
---

# Six open design questions of 2026-11-28, reasoned through majordomus reasoning before any reached the owner: five settled, three of them with an act for a lane, and one for the owner

The owner's standing rule of 2026-11-28 sends an open question first to the advisors, the git
history and the repository's records, and only what they cannot settle to the owner. The
reasoning lane of the landing seat ran six questions that PRs #3210 and #3212 left open
through `majordomus reasoning`, as ADR 0098 and `docs/REASONING.md` describe. The records are
checkout state (`.ai/local/state/reasoning/`, task `t-20261128104146-919e`) and are not
tracked, so the decisions and the evidence behind them are written down here. The record ids
are named so that `majordomus reasoning explain <id>` finds the chain in that checkout.

## The advisors

- chatgpt answered HTTP 401 and gemini that the account's tier no longer admits it. Both are
  `auth_failed`, and their circuit was open until 11:49Z.
- claude-api is `not_configured`. ollama has no model pulled.
- codex answered four questions. Questions 5 and 6 were material with high confidence, so the
  policy budget was 0 and they were decided after a structured local review.
- The first plan of each question asked for `architecture_review`, which no available advisor
  offers. Each question was therefore assessed again for `independent_reasoning`, and both
  assessments are concluded.

## 1. Bump PRs without a person (#3212, I4811): NEEDS OWNER for who merges; ACT on the vehicle

Assessments `assessment-20261128T104837276Z-6c55ed` and `assessment-20261128T105004766Z-8636fe`;
consultation `consultation-20261128T105051365Z-36f547` (codex); conclusion
`conclusion-20261128T105853126Z-67ba25`.

**Option (c) is rejected.** A stable tag must equal the version its tree declares: release.yml
runs `release-version --check --tag`, and ADR 0085 says the version is authored once and shipped
as a projection. For a dev release, (c) would publish `v<next>-dev.N` from a tree that declares
the version already released. It would also decide the version the contract requires inside a
throwaway checkout, which makes a second writer of a decision ADR 0029 gives to `release bump`.

**The vehicle (ACT, I4811 lane).** Bump PRs are rare. Only three ever existed (#1282, #2987,
#3007). The minors 1.1.0, 1.2.0 and 1.3.0 rode train commits 0807fc1b422, 36573caaccd and
cac4b61828c. A stable release's record PR, on the other hand, must always land: #2991, #3011,
#3091, #3106 and #3202. The change:

- The stable record PR also runs `release bump --exact X.(Y+1).0`.
- `release-autotag`'s `owe_bump` counts an open record PR that declares the owed version as
  already proposed.
- `version.yml` then opens a separate `release/bump-*` PR only when the contract requires more
  than the next minor.

Codex accepted the record PR as a vehicle only if the proposal then exists exactly once and the
combined PR passes the release checks. Both conditions are part of the decision and of its
validation: a case 4780 fixture in which `owe_bump` dispatches nothing, and `release-version
--check` run over the combined branch.

**Who merges is the owner's.** Option (b) arms GitHub auto-merge on a PR that is not a train
top. The owner forbade that on 2026-10-23 (auto-merge on train tops only), and (b) also needs
the owner's credential. With no seat running, `release-check --seat` (#3206) reports a record
after 120 minutes, and after 24 hours an unlanded record refuses every push.

## 2. Does a dev release make PR validates yield? SETTLED: no; ACT (I4811 lane, before `publication: automatic`)

Assessments `assessment-20261128T104838209Z-983f48` and `assessment-20261128T105006022Z-daba81`;
consultation `consultation-20261128T105104510Z-73b53a` (codex); conclusion
`conclusion-20261128T105854064Z-1d29bc`.

The yield exists so that the public offer does not lag a release (I2710, v0.26.0 on
2026-10-14). A `-dev.N` release is never that offer:

- it is a pre-release on every surface;
- `latest.json` never names one;
- the installer reaches it only by an exact `--version` (`site/static/install.sh`).

The rule in `.ai/repo/ci/release-path.yaml` has no tag filter, so any release.yml run counts as
busy. That includes the run `release-autotag` dispatches for a dev tag. The cost was measured:

- release.yml took 2h42m for v1.2.0 (run 45005867693) and 2h50m for v1.3.0 (run 46013526093);
- master took 1 to 6 landings a day from 2026-11-14 to 11-27;
- the owner's target is one merged PR per 30 minutes.

With dev releases on the release path, non-train PR validates would yield for most of the day.

**The change.** `scripts/ci/release-path` counts as busy only:

- a release.yml run of a stable tag;
- the verdict run on that tag's record branch;
- the pages deploy that release dispatched.

Alpha, beta and rc releases keep today's priority. Codex agreed that dev runs should not get
stable priority by default, and asked for a measurement of dev starvation first. The validation
plan carries that measurement as one canary dev release under normal PR load. If it shows
starvation, the fallback is an age bound.

## 3. intent-lifecycle#model-is-gated: SETTLED (a); ACT (roadmap lane)

Assessments `assessment-20261128T104839208Z-97030c` and `assessment-20261128T105007233Z-d872d7`;
consultation `consultation-20261128T105041739Z-02b7e6` (codex, supports); conclusion
`conclusion-20261128T105855032Z-70f7a0`.

The criterion makes a wiring claim: "the intent-check gate runs intent validate on a change to
the project model or the intent engine". Under I3255 (#2972), a command criterion is met by a
receipt of exactly its command. A receipt of `majordomus intent validate` shows only that the
model was valid at one revision. CI also runs `bin/majordomus-cli intent validate`, which is not
the ref byte for byte, so no CI run would ever count as the receipt.

Experiment: `scripts/ci-plan --files -` plans intent-check for a change to an intent, to
`apps/majordomus-cli/src/intent.rs` and to an issue record. No case asserts this today.

**The change.**

- The criterion's evidence becomes `test`, with a new case that drives `scripts/ci-plan` over
  those paths and checks the `intent validate` invocation in `.ai/repo/ci/gates.yaml`.
- Separately, milestone command-and-deployment-criteria-are-judged is named by no intent, and
  I3255 serves nothing. That milestone joins intent-lifecycle, with I3255 serving
  `intent-lifecycle#stage-is-derived`.

Making the evidence kind match the criterion's own text does not change what must become true,
so this is not the owner's decision.

## 4. Slice 5 (I4813) against github-check: SETTLED (a), after the ledger is restored; ACT (records lane)

Assessments `assessment-20261128T104840243Z-75d57b` and `assessment-20261128T105008264Z-d399a3`;
consultation `consultation-20261128T105128948Z-61fac2` (codex, opposed the executor);
disagreement `disagreement-20261128T105520214Z-7cebb4`; resolution
`resolution-20261128T105531764Z-eb1a7f`; conclusion `conclusion-20261128T105855970Z-384cb0`.

**The disagreement.** The executor proposed that GitHub follow the plan status and carry the
intent verdict only as a label. Its reason was that 0 of 46 intents read satisfied and that the
tracked ledger's newest execution is dated 2026-09-17. Codex held that this weakens an outcome
the owner declared, because of a defect that can be repaired.

**The experiment** settled it. The ledger held 606 executions at 99667818df0 (2026-10-17, I2795).
The next commit that changed it, ad1dfe7cee0 ("chore(derive): the 0.30.0 top derived after its
coverage merge", 2026-10-18), cut it back to 14. The empty ledger is therefore a regression, not
the design.

**The cost of (a) today.** There are 7 DONE milestones, and all 7 are closed on GitHub. Four of
them are named by an intent, so they would reopen until their evidence is current.

**The change.**

- File the regression that ad1dfe7cee0 truncated the tracked ledger.
- Make I4813 depend on the issue that restores the ledger and keeps it fed (I1954 or a new
  one).
- Before I4813 changes any GitHub state, run a non-mutating comparison that shows github-sync
  and github-check deriving the same wanted state.

## 5. #3210's roadmap moves: SETTLED, keep them

Assessments `assessment-20261128T104841233Z-50332a` and `assessment-20261128T105009598Z-e3dbb7`;
conclusion `conclusion-20261128T105856934Z-aec1ec` (local review, budget 0).

**The issue edges are right.** The edges I1901 -> I1900 and I2000 -> I1902 carry the order the
code needs. The milestone edges they replace held delivered work behind I3258, I4812, I4813 and
I4321, as the blocking critique finding i3258-misplaced-on-the-critical-path says. I4321 changes
only the reason a refusal gives: an invalid critique is still refused.

**The criterion move is right.** 984034fbc2b added the criterion to I2001 on 2026-10-30, after
I2001's work had landed in 4f4136ea60b. I4814 carries it word for word and depends on I2001, and
the milestone row now names I4814. I4814's `serves: []` is valid, because no intent names
a-bounded-task-is-carried-to-accepted-work. On #3210, the rust jobs, which run intent-check,
are green.

## 6. #2598 against #2612: SETTLED, #2598's `scope widen`

Assessments `assessment-20261128T104842252Z-0dcf91` and `assessment-20261128T105010936Z-4b293d`;
conclusion `conclusion-20261128T105857894Z-48b270` (local review, budget 0).

`start` opens a task, so a `--widen` flag on it would overload the verb with a change to an
existing task. `scope widen` records who widened the scope and why, and it re-claims the mesh
scope over the widened set; #2612 does not re-claim.

The duplicates-repair lane closed #2612 at 2026-11-28T10:40Z as covered by #2598, and the
landing seat confirmed that decision on this evidence:

- On #2598, case 2114_a_task_scope_is_widened_in_place proves both of I4260's criteria and
  records who widened the scope.
- Master's I2114 record already gives the widening command to I4260. Its objective and
  non-scope say so.
- Both PRs declare the event `task.scope_widened`, with different fields. Only one of them can
  land.

Whoever lands #2598 also:

- records I4260 done, citing case 2114, because I2114 hands the command to I4260;
- rewords the scope-refusal remedy that #3040 (I4598) adds to `lib/check.sh`, and updates case
  4598 to match.

## Seen on the way

The reasoning writer's secret redaction replaced part of the milestone slug
a-bounded-task-is-carried-to-accepted-work in the recorded text, because `sk-` followed by 20
word characters inside "task-..." matches the openai-key shape. This is the documented
behaviour: the shape table has no word boundaries, and a unit test in
`apps/majordomus-cli/src/redaction.rs` asserts it. A record that quotes this slug is therefore
mangled.
