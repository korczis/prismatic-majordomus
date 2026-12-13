---
id: project.public-ingress-waits-for-the-acceptance-matrix
version: 1
kind: rule
title: The hosted hub stays at zero replicas and no public entry is declared until the public-ingress acceptance matrix holds with lifecycle evidence
description: The owner's review of 2026-12-13 returned the secure-public-ingress design for rework; ADR 0256 decisions 7 to 12 make each of its P0 findings a decision or a stated limit, and this rule keeps every public ingress dark until the twelve requirements of section 11, recorded in .ai/repo/ci/public-ingress.json, are each Verified for one combination of commit, artifact digest, effective configuration and policy revision.
statement: Never scale the hosted hub above zero replicas, declare a public entry, set exposure to verified or published, give a deployment a machine that always runs, or add a workflow, deploy file or script that scales the app or opens a Tailscale Funnel, while any row of .ai/repo/ci/public-ingress.json is short of verified; and never mark a row verified without all nine evidence fields for the same commit, artifact digest, effective configuration and policy revision as every other row.
status: active
class: blocking
depends_on: [project.remote-callers-are-denied-by-default@1]
tags: [security, http, mcp, mesh, deployment, doctrine]

x-majordomus:
  tests: [test/cases/5336_public_ingress_waits_for_the_acceptance_matrix.sh]
---

# Rationale

On 2026-12-12 the provider scaled the hosted hub to zero because anonymous internet callers
were reading it. ADR 0256 closed the boundary by default. The next design, a public edge in
front of a home origin, was reviewed by the owner on 2026-12-13
(`.ai/repo/knowledge/curated/the-owners-review-of-adr-0256.md`): the topology is accepted,
and several of its properties were asserted as if they were proven. An edge token with no
meaning at the origin, weighted routing that can run one mutation twice, discovery that
publishes whatever exists, and a second entry that skips the edge's check are each enough
to open the hub again. A closed issue does not prove what is deployed.

So the gate is the owner's own acceptance set, not an issue id. A public ingress is enabled
only when every requirement has positive and negative evidence about the exact artifact and
policy that would serve it.

# Required behaviour

1. `.ai/repo/ci/public-ingress.json` holds the twelve requirements of section 11 of the
   review, one row each. A row moves through the lifecycle stages of ADR 0256 decision 11:
   dark, candidate, verified, published, withdrawn.
2. The tree is open when it declares `hosted_hub_replicas` above zero, any
   `public_entries`, an `exposure` of `verified` or `published`, a deployment object whose
   `machines.min_running` is above zero, or a file under `.github/workflows`, `deploy` or
   `scripts` that runs `ps:scale` with replicas or `tailscale funnel` on a port.
3. An open tree needs every row at `verified` or `published`, and every row's evidence must
   name `commit` (40 hex), `artifact_digest` (`sha256:` and 64 hex), `effective_config`,
   `policy_revision`, `origin_identity`, `environment`, `time`, `reproduction` and a `result`
   of `pass`. All rows name the same commit, digest, configuration and policy revision,
   because evidence is about one combination, and a change to any of them reopens every row.
4. `candidate` runs the same artifact on a run that is not public (a staging app or a
   tailnet-only process). `dark`, `candidate` and `withdrawn` keep the hub at zero replicas
   and declare no public entry.
5. These do not count as evidence: a 401 at the edge with no correlated origin log, a stub
   origin, a closed issue, or agreement between advisors.

# Proof

- `test/cases/5336_public_ingress_waits_for_the_acceptance_matrix.sh` asks the rule of this
  checkout. It plants each way to open a tree with the matrix short (hub replicas, a public
  entry, a missing evidence field, a deleted row, two commits, a candidate with the hub up, a
  withdrawn exposure that keeps an entry, an always-running machine, a scaling workflow, a
  Funnel script, an unknown stage) and sees each refused for its own reason. It then sees an
  open tree with every row verified for one combination accepted.

# Limits

The repository cannot read the provider's replica count. This rule holds what the tree
declares and what its workflows and scripts may do. The production probe from another host
(I5160) and the lifecycle evidence of the edge design hold what is actually served. If the
edge design adds an `edge:` block to the deployment object with the same lifecycle, the
matrix moves into it, and this rule and its case read it there. Two sources for one stage
would be a defect.

# Exceptions

None. Changing a requirement means amending ADR 0256 with the owner's word, and the case
changes with it.
