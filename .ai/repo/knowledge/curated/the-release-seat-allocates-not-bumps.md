---
schema: knowledge/v1
id: the-release-seat-allocates-not-bumps
kind: knowledge
class: fact
title: "Owner decision 2026-11-30 (17:52Z): under release.allocation: landing nobody writes the version by hand; the release seat tags, records and verifies, a top carries its landing's allocation, and the lander refuses a head without it"
description: "When a session reads or amends what the release seat, a combined top or the guarded lander does with the version once the trunk allocates it at landing (ADR 0134, I4844)"
status: verified
epistemics: decided
date: 2026-11-30
tags:
  - decision
  - release
  - integration
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/rules/project/the-cooperation-model-is-the-owners-word.v2.md
    - file:.ai/repo/adrs/0167-work-moves-through-seats-on-the-mesh-and-lands-in-combined-tops.md
    - file:.ai/repo/adrs/0134-the-version-is-allocated-at-landing.md
relations:
  - type: relates_to
    target: file:.ai/repo/rules/project/the-cooperation-model-is-the-owners-word.v2.md
  - type: relates_to
    target: file:.ai/repo/adrs/0167-work-moves-through-seats-on-the-mesh-and-lands-in-combined-tops.md
---

# Owner decision 2026-11-30 (17:52Z): under release.allocation: landing nobody writes the version by hand; the release seat tags, records and verifies, a top carries its landing's allocation, and the lander refuses a head without it

Under `release.allocation: landing` (ADR 0134) the version is written only by a landing: the
integration executor's refresh allocates it, and a combined top, which lands without the
executor, writes the same number with `majordomus release bump --allocate` and names it in a
`Version-Allocated` trailer. The owner amended rule
`project.the-cooperation-model-is-the-owners-word` to match: the release seat tags, records and
verifies and no longer bumps; a top carries its landing's allocation and never a hand bump; the
guarded lander also refuses a head that does not carry its allocation
(`needs_refresh` with `version_unallocated:VERSION`). ADR 0167 changes the same way. The flip of
the policy itself (I4844) lands alone, after slices C1 to C4. Rule version 4 records the
amendment and words every clause as holding under `release.allocation: landing`, so that it
claims nothing before the flip lands.

# Evidence

- When: 2026-11-30, 17:52Z.
- Asker: session 4873c434-768a-41e5-b893-858b3beef7a0, through AskUserQuestion.
- The question was asked in Czech. Its English rendering, verbatim as the asking session gave it:
  "ADR 0134 (the version is allocated at landing) is built: PRs #3249, #3250 and #3251 are
  waiting for a train. Before the landing seat flips release.allocation: landing (I4844), your
  rule the-cooperation-model-is-the-owners-word must change: it still says the release seat
  'bumps' and that 'a release's bump may ride inside a top' (and ADR 0167 has the same
  sentence). After the flip nobody writes the version by hand: the executor's refresh allocates
  it, or on a combined top `release bump --allocate` with a Version-Allocated trailer. How should
  I amend the rule?"
- Chosen option, verbatim, label then text: "Amend as proposed (Recommended)": "Release seat:
  tags, records and verifies, and no longer bumps. Top: carries its landing's allocation
  (`release bump --allocate` + trailer), never a hand bump. Lander: additionally refuses a head
  that does not carry its allocation (`needs_refresh version_unallocated`). The same change goes
  into ADR 0167. The flip lands alone, after C1–C4."
- Recorded on branch `plan/the-release-seat-allocates-not-bumps`, from origin/master
  54fcf798031, as rule version 4 and ADR 0167's amendment of 2026-11-30; the decision ledger of
  that worktree (`majordomus decision`) is local state and not durable, so this note is the
  durable record.
