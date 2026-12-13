---
id: project.a-deployment-is-checked
version: 1
kind: rule
title: A deployment is checked before it runs
description: Every constraint on a deployment of this repository's executable is refused by a check that executes in CI — its files generated from the one object, no credential in it, a non-root image, a health route that a capability serves — and a constraint another rule already holds is referenced, never restated.
statement: Declare a deployment once, in .ai/repo/deployments; never edit what is generated from it, never put a credential in it, run its image as a user that is not root, and poll only a route a capability registers; each of these is refused by a check, not by a reviewer.
status: active
class: blocking
depends_on: [project.derived-files-regenerated@1, project.generated-artifacts-are-typed@1]
tags: [deployment, security, generated]

x-majordomus:
  tests: [test/cases/5293_a_deployment_is_checked_before_it_runs.sh]
---

# Rationale

A deployment constraint written only as prose is advice, and advice does not survive the
first hurried change to a resource envelope (I0925). The object under
`.ai/repo/deployments/` already states everything a deployment needs, and most of what must
hold about it is already checked somewhere: the generator, the schema, the deployment
check and the image smoke test. What was missing is one rule that names each constraint
and the check that refuses it, so that a reader finds the enforcement and a check that is
removed leaves a rule without its proof.

# Required behaviour

| constraint | the check that refuses it | where CI runs it |
|---|---|---|
| A deployment's configuration originates from its object, and a hand edit of a generated provider file (`deploy/Dockerfile`, `.dockerignore`, `deploy/gigalixir/*`) is refused | `majordomus generate --check` (`generate deployment --check` for this family alone), exit 10 naming the file | the rust job's generated-artifacts check; rule `project.derived-files-regenerated` |
| The generated files match the object, and CI fails on drift | the same check | the same job |
| No credential enters the object, and so none reaches a generated file | the schema `deployment/v1` refuses a key it does not have (`provider.api_token`), naming the key and never its value; `--strict` makes it an exit 10 | every command that loads the layer under `--strict` |
| The runtime image runs as a user that is not root | the generated image definition ends on `USER majordomus`; `.github/actions/image-smoke` refuses an image whose user is empty, `root` or `0` | `docker-image.yml`, on every change to the object or the image |
| A deployment exposes the canonical health and readiness routes, and they are tested | `deploy.check` refuses a liveness or readiness route no capability registers, naming the file, the key and the route; the image smoke test waits on `/api/v1/ready` and refuses an answer that is not ready at the built commit | the shell suite (case 5293) and `docker-image.yml` |

`test/cases/5293_a_deployment_is_checked_before_it_runs.sh` proves every row on a fixture
built from this repository's own object, and proves that the repository's object passes
`deploy.check` today.

# Not yet enforced, and owed by I0925

- The runtime image carries only runtime dependencies: today it copies `docs/` and `test/`,
  which the executable reads at run time as its distribution; no check decides what is a
  runtime input.
- Secrets outside the object: build arguments, image layers, documentation and the UI are
  not scanned for a credential.
- Deployment documentation and UI derived from the object: the deployments page reads the
  object, and no check refuses a hand-written copy of it.
- The cost envelope (`resources`, `machines`, `budgets`): bounded by the schema (every count
  is at least one), and no check names a change to it in review.

# Failure behaviour

Each check fails with exit 10 and names the file and the key or path it refused, with the
correction. A refusal is fixed at the object or by regenerating, never by editing a
generated file or by widening the schema.
