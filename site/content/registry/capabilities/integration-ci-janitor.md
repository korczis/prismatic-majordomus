+++
title = "integration.ci_janitor"
description = "Over one snapshot of the forge's unfinished workflow runs and open pull requests, written by `scripts/ci/release-path janitor` on the release path's schedule with the policy of .ai/repo/ci/release-path.yaml: every pull-request run of a governed workflow (validate, pr-meta) whose commit is no longer its pull request's head is cancelled as superseded; of two runs of one workflow on one commit the one furthest along is kept and the other cancelled as a duplicate; and when the trunk's validate has waited for a runner longer than the policy's minutes, every pull-request validate that holds no runner yields (cancelled, labelled ci:yielded, re-run by `release-path resume` once the trunk is no longer starved). Never acted on: a run whose event is not a pull request's (the trunk, the schedule, a dispatch), the release workflow, a record branch, the caller, and every run of a train top's current head. Each unfinished run of a governed workflow is answered as an act or as kept, with why. A pure decision: it reads the one file and reaches no network; the adapter carries the acts out."
weight = 90
slug = "integration-ci-janitor"
[extra]
id = "integration.ci_janitor"
source = "apps/majordomus-cli/src/capability/builtin/integration.rs"
+++
