---
schema: knowledge/v1
id: the-hosted-hub-was-exposed-and-its-key-revoked
kind: knowledge
class: fact
title: "2026-12-12: Gigalixir scaled the hosted hub to zero because its surface answered unauthenticated internet callers; its mesh key is revoked"
description: "When a session asks why the hosted hub is gone, whether it may be scaled up or redeployed, or how a public deployment must be guarded"
status: verified
epistemics: observed
date: 2026-12-12
tags:
  - security
  - incident
  - mesh
  - deployment
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/mesh/majordomus.yaml
    - file:.ai/repo/deployments/majordomus.yaml
    - file:deploy/gigalixir/Procfile
    - file:SECURITY.md
relations:
  - type: relates_to
    target: file:.ai/repo/knowledge/curated/the-hosted-hub-key-is-provisioned-and-trusted.md
  - type: relates_to
    target: file:.ai/repo/adrs/0220-a-hosted-server-is-a-rendezvous-only-over-tls-with-its-key-held-as-a-secret.md
---

# 2026-12-12: the hosted hub was exposed, and its key is revoked

## What the provider reported

On 2026-12-12 at 12:19Z the owner received a security notice from Gigalixir support about the
application `prismatic-majordomus`. In the notice's words: "unauthenticated requests from the
public internet reaching the app's endpoints, including /mcp, /api/v1/*, /ui and /cockpit.
These requests are getting successful responses with data. Some of this traffic comes from
sources we consider potentially malicious, and some is search-engine crawlers indexing the
app's pages." The notice recommends rotating sensitive values if the read surface can reveal
runtime configuration, and says the application was scaled to 0 replicas as a precaution.

## What was observed

- `gigalixir ps` at 12:56Z: `replicas_desired: 0`, `replicas_running: 0`, no pods. The notice
  matches the provider's state.
- The newest release is version 52, commit `dfd92cec326`, deployed 2026-12-11T09:50Z by
  `.github/workflows/provider.yml`. That workflow pushes a new slug after every green master
  and never scales, so the application stays at zero until somebody scales it.
- The application holds one configuration value, `MAJORDOMUS_MESH_NODE_SEED` (64 characters):
  the seed of the hub's Ed25519 mesh key `99ccc362…ff3e`. Nothing else is configured there.
- The Procfile starts `majordomus serve --host 0.0.0.0` with no authentication. `SECURITY.md`
  already said so: "The surface has no authentication, so a machine that names `0.0.0.0` hands
  every host that reaches it the read surface and the declared writing commands." The hosted
  deployment did exactly that, on the public internet.
- The repository is public on GitHub, so the tracked tree the hub served is not secret. What
  is not public is the seed, the mesh journal the hub folded (sessions, claims, reviews and
  published handover bodies from the owner's machines), and the effect of any writing command
  a stranger could invoke.

## What was done

- The key `99ccc36201fe4e1d039faabe5b8674a88af639ceeaa78bc4198d830a5a78ff3e` is treated as
  compromised. It is removed from `trust.allow`, and
  `https://prismatic-majordomus.gigalixirapp.com` from `rendezvous.endpoints`.
- `test/cases/491_the_mesh_is_on_here.sh` refuses the key and the URL coming back.

## What must hold before a hosted hub returns

1. Do not scale the application up or set a seed on it until the next two points are on master,
   deployed, and verified from another host.
2. A server bound beyond loopback refuses to start unless an authentication secret is
   configured, and every route except liveness and readiness refuses a caller who does not
   present it. Pages are marked `noindex`.
3. A new seed is minted and its key is listed in `trust.allow` in one change. The old key
   never returns.
