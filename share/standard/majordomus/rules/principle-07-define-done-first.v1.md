---
id: majordomus.define-done-first
version: 1
kind: rule
title: Define done before executing
description: The finish contract is evaluated line by line, and nothing else counts as done.
statement: Know the contract a task must meet before starting it, and let the contract, not the worker's word, decide whether it is finished.
status: active
class: advisory
depends_on: []
tags: [principle]
---

# Rationale

When done means the worker said so, every task is done. A contract written first is what makes a refusal possible, and a refusal is the whole point of supervision.

A contract that ends at the merge describes an intention, not a delivery. The owner of this standard put it in one sentence: "co neni live and tested, green ci/cd, tak neexistuje a neni hotovo" (what is not live, tested and green in CI/CD does not exist and is not done). A branch, a green pull request, a local preview and a deploy that is still queued all fall short of done.

# Required behaviour

Know the contract a task must meet before starting it, and let the contract, not the worker's word, decide whether it is finished.

For work that reaches users, the contract names four facts, each read from its source and never from a report:

- the task's head is on the trunk (`git merge-base --is-ancestor <head> <trunk>`);
- production serves that commit, read from production itself (a served revision, a deployment's sha, a health endpoint's commit);
- CI and the production checks passed on that build, every job of the run read, not the run's summary;
- tests run the lines the task changed.

Where a repository publishes, it marks the gate that measures its deployment `at-finish: true` and selects `publication_current` in `verification.finish_requires`, so `finish --outcome completed` refuses anything less (rule `majordomus.publication-currency`). Where it publishes nothing, a decision record says so.

A criterion that names a check is met only when that check exists, passes, and was shown to fail before the change; an ad-hoc probe outside a declared gate is a lead, not that check. A criterion that a review overtook is restated with its reason, never left describing an older design.

The tested build is the deployed build. One pin per toolchain is read by every CI job, every deploy and every local build, and the quality gates are `needs` of the deploy job, never a parallel workflow whose failure deploys anyway.

Every process that delivers is a production: a daemon, a bridge, a scheduled job or a worker. It names the commit it runs and is judged against the trunk like the URL is.

# Failure behaviour

Nothing decides this rule directly, so a violation is reported by nobody; it is the rules that depend on it that decide what a machine can decide and stop or warn accordingly.

# Verification

The enforced rules whose `depends_on` names this one carry the validators, the tests and the CI wiring. `majordomus doctrine list` shows them.
