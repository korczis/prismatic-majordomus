---
schema: knowledge/v1
id: owner-order-what-is-not-on-master-deployed-and-verified-does-not-exist
kind: knowledge
class: fact
title: "Owner order 2026-12-03: work that is not integrated on master, deployed to the web and verified there with Playwright and tests does not exist"
description: "When a session asks when a piece of work counts as done, or whether a merged but undeployed or unprobed change may be reported as delivered"
status: verified
epistemics: decided
date: 2026-12-03
tags:
  - decision
  - delivery
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/project/issues/I4530.yaml
    - file:.ai/repo/project/issues/I4546.yaml
relations:
  - type: relates_to
    target: file:.ai/repo/project/issues/I4530.yaml
  - type: relates_to
    target: file:.ai/repo/project/issues/I4546.yaml
---

# Owner order 2026-12-03: not on master, deployed and verified means it does not exist

## The order

- **When:** 2026-12-03, about 15:20Z.
- **Where:** in the owner's own message to session 9c610518-6835-4583-831b-570ee182640d (Claude
  Code, the Mothership campaign), given together with an order to compile Tailwind rather than
  load it at runtime, and with /evolve.
- **Verbatim:** "co neni integrated na main/master deployed na web, verified using playwright a
  testy, tak neexistuje"
- **In English:** what is not integrated on main/master, deployed to the web and verified with
  Playwright and tests does not exist.

## What it means for a report

A change is reported as delivered only when all three hold, each with its evidence:

1. its commits are on master (a merge commit, not an open or green pull request);
2. the deployment that serves it answers with that commit (for majordomus.dev the Pages run of
   that commit, for the Gigalixir hub `/api/v1/ready`'s `commit`);
3. a real browser has probed the deployed copy (Playwright), and the repository's tests pass.

Merged but not deployed, or deployed but not probed, is reported as exactly that, never as
done. This is the same bar issue I4530 ("The live site is probed in a real browser after every
deploy and release") and I4546 (the published copy is probed after the deploy) set for the
site, stated by the owner for every change.

## How the Mothership campaign met it

On 2026-12-03 its three pull requests (#3347, #3343, #3344) were on master. A Playwright probe of
production passed ten checks: the hub's readiness, 403 on the three mesh read routes for a
remote caller, the hub's home page, and the hosted-hub sections of majordomus.dev's
/features/mesh/ and /docs/mesh/. The trust entry from #3344 was still not served, because
master's validate run had failed on a runner checkout timeout. So the mesh opening was reported
as not yet existing.
