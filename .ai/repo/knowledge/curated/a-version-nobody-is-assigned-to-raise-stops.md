---
schema: knowledge/v1
id: a-version-nobody-is-assigned-to-raise-stops
kind: knowledge
class: lesson
title: "A version nobody is assigned to raise stops: an adopting site's tags ended the day a person stopped making them, and every surface stayed green"
description: "What a supervised GitHub Pages site and a count over 30 supervised repositories showed on 2026-12-30: how a version is allocated, stamped, tagged and refused where the tag is the only authority, and the two readings of release.currency and release.next that do not fit such a repository."
status: verified
epistemics: observed
date: 2026-12-30
tags:
  - adopter
  - release
  - version
  - pages
  - enforcement
provenance:
  origin: authored
relations:
  - type: relates_to
    target: file:.ai/repo/project/issues/I3070.yaml
  - type: relates_to
    target: file:.ai/repo/project/intents/a-version-follows-every-session.yaml
---

# A version nobody is assigned to raise stops

## What was observed

A supervised site had ten annotated tags, all made by hand, because the order to tag stood as one
sentence in an ADR. The last was made on 2026-12-25. Fifteen landings went to production after it.
No workflow made a tag, no gate refused its absence and no page showed a version. `release.currency`
said "overdue" in every brief, and a warning nobody is refused by was read past for four days.

The same day 30 supervised repositories on one workstation were counted with git alone: 18 have no
version tag, 9 of the 12 tagged ones hold unreleased commits (from 7 to 734), and 5 have a workflow
that makes a tag or a release.

## What holds where the tag is the only authority

1. **The pipeline that deploys also tags.** The version is the highest tag on the line of the commit,
   raised by the commits since. No file states it, so no branch conflicts on it (ADR 0134) and there
   is no second authority (ADR 0085). `package.json` said 1.0.0 all along.
2. **Stamp before the build that the gates read.** A stamp added after them publishes bytes no gate saw.
3. **Tag when production serves the commit, not when its checks pass.** A build that is served and then
   fails them has used its number; a tag that waits gives the next build the same one. "Verified" stays
   a verdict of its own, and finish asks for both.
4. **Refuse a commit that does not contain the newest release, before it builds.** Otherwise an old run
   started again takes the site back.
5. **Name what raises nothing.** 13 of the 15 landings were refreshes of measured data. A tag for each
   would bury the releases, so the page shows the version and the commit.
6. **Read every commit, not the first parent.** The subject of a merge commit is `Merge pull request`, so
   a first-parent count misses the feature inside.
7. **Finish asks production.** The page, the machine-readable version and the tag on the remote are
   compared as a reader sees them. A daily check alone reports a day late.

`curl -f` answers 22 to a 404 over HTTP/1.1 and 56 over HTTP/2, where 56 also means a lost connection.
A check that tells "not there" from "no answer" by that code names the protocol.

## What the tool does not yet fit

- `release.next` reads `apps/majordomus-cli/Cargo.toml`, this repository's own manifest, and answers
  `not found` in any repository that has none.
- `release.currency` leaves out `chore(release)` and nothing else. Landings a policy exempts
  (`release.exempt`) still count, so a repository that refreshes data several times a day is overdue
  again six hours after each release. It also says "its record not landed yet" where no record will come.

Both decide by this repository's layout, which the intent
`a-downstream-adopter-is-told-the-truth-and-keeps-its-proofs` rules out.
