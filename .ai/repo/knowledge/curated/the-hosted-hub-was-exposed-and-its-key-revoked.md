---
schema: knowledge/v1
id: the-hosted-hub-was-exposed-and-its-key-revoked
kind: knowledge
class: fact
title: "Incident 2026-12-12: the remote HTTP and MCP surface had no authentication and the hosted Gigalixir hub served it to the internet, so the provider scaled the app to zero and the hub's node key was revoked"
description: "When a session asks what happened on 2026-12-12, why the remote surface denies by default, why the hosted hub is at zero replicas, or why ADR 0256 and the I5155/I5156/I5159 work exist"
status: verified
epistemics: observed
date: 2026-12-12
tags:
  - incident
  - security
  - mesh
  - deployment
  - remote-callers
relations:
  - type: relates_to
    target: file:.ai/repo/adrs/0256-remote-callers-are-denied-by-default-at-the-boundary.md
  - type: relates_to
    target: file:SECURITY.md
  - type: relates_to
    target: file:docs/MCP.md
provenance:
  origin: extracted
  derived_from:
    - file:SECURITY.md
    - file:docs/MCP.md
    - file:.ai/repo/adrs/0256-remote-callers-are-denied-by-default-at-the-boundary.md
    - file:.ai/repo/mesh/majordomus.yaml
    - file:deploy/gigalixir/Procfile
    - file:.github/workflows/provider.yml
---

# Incident 2026-12-12: the hosted hub was exposed and its key revoked

This is the event that `SECURITY.md` and `docs/MCP.md` name when they say the remote surface
had no authentication "until 2026-12-12".

## What happened

- Until **2026-12-12** the server's remote HTTP surface — `/mcp`, the JSON API, the UI and the
  Cockpit — carried **no authentication**. An anonymous caller from the internet reached the
  control surfaces and read them.
- The **hosted Gigalixir hub** (the committed rendezvous of the mesh declaration) served that
  open surface to the public internet. It was reachable because the app was running public
  replicas, not because any decision had made the surface safe.
- The exposure ended when the **provider scaled the app to zero replicas** on 2026-12-12,
  taking the public surface dark. That is a removal of exposure, not a fix of the surface.

## What was done in response

- **The hub's node key was revoked** (the key `99ccc362…` listed in the mesh declaration's
  `trust.allow`), so a leaked key could no longer join the mesh (PR #3619).
- **A fail-closed authentication gate** was added so the remote surface denies by default: the
  server answers `401` to every remote caller except the liveness and readiness probes and the
  signed mesh routes, and a token is honoured only where `.ai/repo/policy.yaml` declares
  `remote_callers.reads: token` with a reason, and never behind an ingress (I5155, PR #3621;
  cases `test/cases/992_the_local_bind_is_the_machines_to_name.sh` and
  `test/cases/5202_a_remote_caller_without_the_token_reaches_nothing.sh`).
- **The boundary policy itself** — remote callers are denied by default at the HTTP boundary,
  with the capability check as defence in depth — is recorded in
  `.ai/repo/adrs/0256-remote-callers-are-denied-by-default-at-the-boundary.md` and delivered by
  this work (I5159), with the per-capability defence-in-depth check tracked as I5156.

## The standing posture

The hosted hub **stays at zero replicas** until the secure-public-ingress design is not only
decided but proven: the owner's review of ADR 0256 added an acceptance matrix and the blocking
rule `project.public-ingress-waits-for-the-acceptance-matrix`, so no public ingress is
published until that matrix holds on the actually-deployed artifact. The lesson is that
`visibility: public` and a running replica are presentation and operational facts, not an
authorisation decision; the surface is safe only when an unauthenticated request provably
reaches nothing at the origin.

## What the provider reported and what was observed

- On 2026-12-12 at 12:19Z Gigalixir support notified the owner that unauthenticated requests
  from the public internet were reaching `/mcp`, `/api/v1/*`, `/ui` and `/cockpit` of the app
  `prismatic-majordomus` and getting data back, some of them from sources the provider considers
  potentially malicious and some from search-engine crawlers. The notice recommended rotating
  sensitive values if the read surface could reveal runtime configuration.
- `gigalixir ps` at 12:56Z: `replicas_desired: 0`, `replicas_running: 0`, no pods.
- The newest release was version 52, commit `dfd92cec326`, deployed 2026-12-11T09:50Z by
  `.github/workflows/provider.yml`. That workflow pushes a new slug after every green master and
  never scales, so the app stays at zero until somebody scales it.
- The app held one configuration value, `MAJORDOMUS_MESH_NODE_SEED`: the seed of the hub's
  Ed25519 mesh key `99ccc36201fe4e1d039faabe5b8674a88af639ceeaa78bc4198d830a5a78ff3e`. The key
  is treated as compromised: it left `trust.allow`, the hosted URL left `rendezvous.endpoints`,
  and `test/cases/491_the_mesh_is_on_here.sh` refuses either coming back.
- The Procfile started `majordomus serve --host 0.0.0.0` with no authentication. The repository
  is public, so the tree the hub served is not secret; the seed, the mesh journal the hub folded
  (sessions, claims, reviews, published handover bodies) and the effect of any writing command a
  stranger could invoke are.

## What must hold before a hosted hub returns

1. Nobody scales the app up or sets a seed on it until I5155 is on master, deployed and verified
   from another host, and the acceptance matrix above holds on the deployed artifact.
2. A new seed is minted and its key is listed in `trust.allow` in one change. The old key never
   returns.
