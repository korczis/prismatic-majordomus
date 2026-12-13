+++
title = "Deployment"
description = "how the executable is hosted: the provider and why, the container and the files generated from the one deployment object, the workflow, CI publication and rollback, security, cost, the failures met, and scaling; every value is a field of the object, never retyped"
weight = 30
[extra]
source = "docs/DEPLOYMENT.md"
+++

{% raw %}

How this repository's executable is hosted: what runs where, what it is built from, how a
change reaches it, what proves it arrived, and what to do when it does not. Every value of
the deployment — the port, the region, the resources, the machine count, the health routes,
the provider's application and address, the budgets — lives in one file,
[`.ai/repo/deployments/majordomus.yaml`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/deployments/majordomus.yaml), and this
page names its fields instead of repeating them. A number copied into prose is wrong the
first time the object changes; `test/cases/5330_the_deployment_page_retypes_no_value.sh`
refuses this page when it carries one.

Read the object rather than this page for a value: the file itself, the UI's deployments
screen (`/ui/deployments`), or the `deploy.get` capability (`GET /api/v1/deployment` with the
deployment's `id`, the MCP tool `majordomus_deployment`).

## Architecture and the provider

The deployment is one process: `majordomus serve`, the same executable a developer runs, with
the repository's layer beside it. It answers the HTTP API, MCP over HTTP, the Cockpit and the
UI from the tree it was built at, and it is a rendezvous of the mesh over TLS (ADR 0220).

The provider is named by the object's `provider` block (`provider.name`, `provider.app`,
`provider.stack`, `provider.url`): Gigalixir, by the owner's order of 2026-10-21 and
[ADR 0219](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/adrs/0219-a-deployment-names-its-provider-and-every-provider-file-is-derived.md).
Fly.io was named once, never ran, and is no target. A deployment with no `provider` block is
still a container image published to GHCR and run by nobody; this object names both.

The deployment's `status` is `declared` until an observation says the provider serves the
trunk, and `active` only while one does (ADR 0219, decision 5).

## Container and runtime

Nothing a provider or a container reads is written by hand. `majordomus generate` renders,
from the object:

<div class="overflow-x-auto" tabindex="0">

| generated file | what it carries |
|---|---|
| `deploy/Dockerfile` | the image: the toolchain, the build of `build.package`, and a runtime stage carrying `build.binary` and the files `build.inputs` lists |
| `.dockerignore` | the build context, which is `build.inputs` and nothing else |
| `deploy/gigalixir/Procfile` | the start command: `serve` on the provider's port, falling back to `listen.port`, on the interface `listen.interface` names, advertising `provider.url` |
| `deploy/gigalixir/bin/` | the inline buildpack's hooks, which install the prebuilt executable and compile nothing |

</div>


Each carries a provenance header, and `majordomus generate --check` fails when one is edited
by hand. The base images are the `FROM` lines of the generated Dockerfile; read them there,
not here. The schema of the object is
`share/schemas/majordomus/deployment/deployment.v1.schema.json`; an unknown key is refused.

The platform polls the routes `health.liveness` and `health.readiness` names, with the grace,
interval and timeout of the same block. Both are registered capabilities, so they are in the
OpenAPI document and the smoke suite like every other route.

## Workflow

A change to the deployment is a change to the object:

1. edit `.ai/repo/deployments/majordomus.yaml`;
2. run `majordomus generate`, which rewrites the files above;
3. commit both; `majordomus generate --check` in CI refuses the pair when they disagree.

To see what a provider would receive at the current commit, `majordomus deploy slug`
assembles it into a directory outside the checkout: the object's `build.inputs` at one
commit, the provider's generated files of that commit, and the executable built at that same
commit. The repository itself, its history and its checkout-local half never reach the
provider (ADR 0219, decision 3).

## CI and rollback

Publication follows verification. [`.github/workflows/provider.yml`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.github/workflows/provider.yml)
is an adapter over [`.ai/repo/ci/provider.yaml`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/ci/provider.yaml): after
`validate` concludes success on a push to master, it builds the executable at that commit,
assembles the slug from the object at the same commit, and pushes it to the provider. A
manual dispatch names a commit and is held to the same proof: a successful validate run on a
master push of that commit, or nothing is published. One deployment runs at a time and none
is cancelled, because a half-pushed slug is a provider in an unknown state.

The push is a fast-forward on the provider's own history, never forced, so every deployment
is one commit there. Rolling back is therefore a deployment of an earlier commit: dispatch
the provider workflow with the master commit to restore. It is held to the same proof, and
the executable it builds answers that commit.

What proves a deployment arrived is the deployment itself. Its liveness route answers the
commit it was built from, and `majordomus served observe` reads `provider.url` and judges the
answer against master; `majordomus served show` prints what each deployment was last seen
serving. A green workflow is not that proof.

## Security

- **No credential is a field.** The token that authorises the push is a workflow secret,
  handed to git by a credential helper from the push step's environment: masked, never on a
  command line, in a URL, a generated file, an image layer or a log.
- **The hosted node's key is a secret of the provider.** The mesh node seed is held there as
  the environment variable the Procfile names, and its public key and address are committed
  to the mesh declaration (owner decision of 2026-12-01,
  [the knowledge record](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/knowledge/curated/the-hosted-hub-key-is-provisioned-and-trusted.md)).
- **A remote caller reads; it does not write.** A hosted server reads the repository to any
  caller and changes nothing for one beyond loopback except through signed input
  ([ADR 0126](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/adrs/0126-a-caller-beyond-loopback-reads-and-changes-nothing-it-cannot-authenticate.md));
  what a public caller may read of the mesh is
  [ADR 0220](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/adrs/0220-a-hosted-server-is-a-rendezvous-only-over-tls-with-its-key-held-as-a-secret.md)'s
  decision.

## Cost

No price is recorded in this repository, and none is stated here: a provider's price changes
over time, and a figure on this page would be a guarantee nobody measured. The resources the
deployment asks for are `resources` and `machines`; the provider's current price list is the
provider's to state, read on the day it is needed.

## Troubleshooting

Only failures this deployment has actually met are listed.

- **Every check was green and the deployed stage proved nothing.** On 2026-10-28
  `plan delivery` proved no issue deployed while the site served the trunk: it read a pointer
  no deployment had ever published. The deployed stage now reads the pointer where Pages
  published it ([ADR 0227](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/adrs/0227-the-deployed-stage-reads-the-pointer-where-pages-published-i.md),
  [the lesson](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/knowledge/curated/the-deployed-stage-read-a-path-nobody-published.md)).
  When a stage disagrees with what is served, read what is served (`majordomus served show`)
  before trusting a projection.
- **The provider serves an older commit than master.** The provider workflow runs only after
  master's validate succeeds; a red or cancelled validate publishes nothing. Read the
  provider run of the commit, then the validate run it waited on.
- **A generated file was edited by hand.** `majordomus generate --check` names it; change the
  object and regenerate.

## Scaling

The object's `machines` block (`machines.count`, `machines.min_running`,
`machines.autostart`, `machines.autostop`), its `resources` block and its `region` are the
shape of the deployment, required by `deployment/v1`. Today no generated provider file reads
them: the object says so in its own comments, and a change to them changes the contract's
record, not what the provider runs, until the provider's files render them. Scaling the hosted
process is therefore an act on the provider, recorded back into the object in the same change,
so that the object never claims a shape the provider does not run.
{% endraw %}
