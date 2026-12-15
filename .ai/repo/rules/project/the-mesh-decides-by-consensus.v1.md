---
id: project.the-mesh-decides-by-consensus
version: 1
kind: rule
title: The mesh carries out the owner's order and decides by consensus, never by asking the owner again
description: The owner's order of 2026-12-05 (ADR 0246, amending ADR 0167). An order the owner gave, quoted verbatim where the work lives, is carried out by the mesh without asking the owner again. A peer that cannot proceed puts its blocker on the board or the mesh for the coordinator to route, never to the owner. Peers decide between themselves by one mesh review to all, where the inspected expiry of a 10-minute consent window with no objection is consent among peers only, recorded as its own outcome and never the owner's approval, a permission or a review verdict; an objection names the change it asks for. A seat whose claim is suspended for lack of progress, or that answered no direct ask within 15 minutes, is superseded for that work by the coordinator's nomination, and its exclusive claims stay its own. The owner is asked only for what no rule, record or standing order allows.
statement: Carry out an order the owner gave, once its words are quoted verbatim on record, without asking the owner again; put a blocker on the board or the mesh for the coordinator to route, never to the owner; decide between peers by one mesh review to all, in which the inspected expiry of the 10-minute consent window with no objection is consent among peers only, recorded as its own outcome and never taken for the owner's approval, a permission or a review verdict, and in which an objection names the change it asks for; supersede for that one piece of work a seat whose exclusive claim is suspended for lack of progress or that answered no direct ask within 15 minutes, by the coordinator's nomination, leaving its exclusive claims its own; and ask the owner only for what no rule, record or standing order allows — a credential, money, a hard limit such as a release on a red check, or a decision a rule reserves for the owner.
status: active
class: blocking
depends_on: [project.the-cooperation-model-is-the-owners-word@5, project.an-expedited-landing-is-the-owners-word@1, project.mesh-cooperation-is-authenticated@2, project.an-exclusive-claim-lives-by-its-holders-progress@1, project.a-session-joins-the-cluster-before-it-works@1, project.mesh-is-observation-not-authority@1, project.a-standing-approval-is-written-where-permissions-are-read@1, project.review-is-recorded-not-claimed@1, project.every-wait-is-bounded@2, majordomus.externalise-decisions@1]
tags: [process, mesh, governance, coordination]

x-majordomus:
  tests: [test/cases/5055_the_mesh_decides_by_consensus.sh]
---

# Rationale

On 2026-12-05 the owner had to repeat one order three times. At 03:07Z, at 04:01Z and again
at 04:06Z the owner wrote "pokracuj, landuj #3441 a #3448 asap" (go on, land #3441 and #3448
as soon as possible). The work was ready: both heads contained master, and #3441 changed only
the mesh declaration and its documentation. It waited because the one session that could
merge, the landing seat, answered none of four mesh reviews for an hour while it worked on
its own branch. Every other session followed `project.the-cooperation-model-is-the-owners-word`
and did not merge in its place, so the only way forward ran back through the owner.

The owner answered with these words, at 04:09Z, ~04:15Z and ~04:20Z:

- "s mou autorizaci to udelej za me" (with my authorisation, do it for me);
- "vse mergni integruj, dostan na master, updatni vse, asap, over" (merge and integrate
  everything, get it to master, update everything, as soon as possible, verify);
- "udelej oboji za me, mas me svoleni, pokracujte autonomne v mesh, minimalizujte need for
  human in loop, radeji dojdete jako ai/llm/nodes/mesh ke consensus" (do both for me, you have
  my consent; continue autonomously in the mesh, minimise the need for a human in the loop,
  and reach consensus as AI/nodes/mesh instead);
- and then: "udelej z toho .ai rule policy doctrine enforce it always propae through mesh"
  (make it a rule of the layer, enforced always, propagated through the mesh).

What followed is the procedure this rule makes the default, each step measured that night:

- p3 posted the order verbatim on the pull request and told the seat on the mesh before
  acting, then landed #3441 at 04:09Z as merge `d4aeafdd2ec`, expedited under
  `project.an-expedited-landing-is-the-owners-word`. rpi4 joined the mesh minutes later.
- p3 put a proposal to every session as one mesh review (`r-22bf976c142c`): release only on
  master's green required check, and land the remaining heads one at a time with their merged
  trees judged locally. Ten minutes of silence would count as consent.
- p5, the coordinator, consented and nominated p3 as the single lander while the seat stayed
  silent. The seat's exclusive claims (I5025, I4321, I4848, I4851 and others) stayed its own.

Nothing in it asked the owner a second time, and nothing in it widened a hard limit. The
release still waits for a green check, because every enrolled node installs the stable
release by itself (ADR 0161, ADR 0235), and a release cut on a red check reaches the whole
fleet.

This rule completes the owner's standing rule of 2026-11-28. The curated note
`six-open-design-questions-reasoned-2026-11-28.md` records that rule: it "sends an open
question first to the advisors, the git history and the repository's records, and only what
they cannot settle to the owner". This rule adds what peers do with a question those sources
cannot settle: they settle it among themselves.

# What the rule changes

- **An order on record is carried out, not re-asked.** A peer that heard the owner's order
  records it verbatim where the work lives (the pull request, the mesh review, the issue;
  I4669) and acts on it. Another peer may act on that relay only once the owner's words are on
  record, as `project.an-expedited-landing-is-the-owners-word` requires.
- **A blocker goes to the board.** A peer that cannot proceed announces the blocker on the
  board or as a mesh review, and the coordinator routes it
  (`project.a-session-joins-the-cluster-before-it-works`). The owner is not the escalation
  path. An escalation that opens a forge issue for the owner goes to the mesh or the board
  first. Pull request 3438, the stall watchdog of I4009, is the first such escalation.
- **Consensus is one mesh review to all.** A decision between peers is proposed as one mesh
  review with no named reviewer, saying what will be done and when.
  - Consent is the inspected expiry of the 10-minute window with no objection. Quiet alone
    never counts as progress (`project.every-wait-is-bounded`).
  - The consent is recorded as its own outcome. It is never a review verdict
    (`project.review-is-recorded-not-claimed`).
  - It is consent among peers only. It is never the owner's approval and never a permission or
    a standing approval (`project.a-standing-approval-is-written-where-permissions-are-read`).
  - It travels as signed mesh events and grants no trust
    (`project.mesh-cooperation-is-authenticated`, `project.mesh-is-observation-not-authority`).
  - An objection names the change it asks for. An objection that names none is a question; it
    is answered, not counted.
- **A silent seat is superseded for the work, not dispossessed.** Evidence of silence is
  either of two things: the seat's exclusive claim is suspended for lack of progress
  (`project.an-exclusive-claim-lives-by-its-holders-progress`), or the seat answered no direct
  ask within 15 minutes.
  - Such a seat is superseded for that one piece of work by the coordinator's nomination. The
    nominee does what the seat would have done, under the same rules.
  - The seat's exclusive claims, and every other piece of its work, stay its own.
  - Which seats exist, and what each claims, stays `project.the-cooperation-model-is-the-owners-word`'s
    alone.
- **The owner is asked only for what nothing else allows**: a credential, money, a hard
  limit (a release on a red check, a force push, deleting what cannot be restored), or a
  decision a rule reserves for the owner.

The two windows live in this statement and in `docs/MESH.md` ("Consensus, not the owner").
No code reads them yet. Putting them in `.ai/repo/policy.yaml` is refused while no reader
exists, because the layer allows no policy value that the code does not read.

# Enforcement

`test/cases/5055_the_mesh_decides_by_consensus.sh` holds three things. This rule is active
and states both windows. The three provider templates, and every bootstrap generated from
them, carry the one paragraph that names this rule, so every worker of every provider reads
it before it reads any rule. `docs/MESH.md` has the section that names the rule and both
windows. The case fails when any of them is reverted.
