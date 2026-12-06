---
schema: adr/v1
id: adr-0203
kind: adr
title: "GitHub Pages is a signed bootstrap anchor for the mesh, never its signalling channel"
status: accepted
date: 2026-10-18
tags:
  - mesh-runtime
  - chatgpt-project
related:
  - file:.ai/repo/adrs/0050-mesh-peer-discovery-is-provider-based-observation-with-authe.md
  - file:.ai/repo/adrs/0141-the-ui-is-published-as-a-snapshot-read-at-one-commit.md
  - file:.ai/repo/adrs/0157-the-mesh-offers-a-shared-build-cache.md
  - file:scripts/pages
  - file:.ai/repo/project/issues/I3188.yaml
  - file:.ai/repo/project/milestones/mesh-connectivity.yaml
  - file:.ai/repo/project/milestones/an-authorised-node-connects-from-anywhere.yaml
  - file:.ai/repo/project/intents/an-authorised-node-connects-from-anywhere.yaml
provenance:
  origin: authored
  derived_from:
    - session:4e9a5457-0663-4212-a3b2-02c0b1187ea2
    - file:.ai/repo/knowledge/curated/owner-accepts-the-connectivity-decisions-2026-12-05.md
    - issue:I3100
    - file:.ai/repo/adrs/0050-mesh-peer-discovery-is-provider-based-observation-with-authe.md
    - file:.ai/repo/adrs/0141-the-ui-is-published-as-a-snapshot-read-at-one-commit.md
    - file:.ai/repo/adrs/0157-the-mesh-offers-a-shared-build-cache.md
    - file:scripts/pages
    - file:.ai/repo/project/issues/I3188.yaml
    - file:.ai/repo/project/milestones/mesh-connectivity.yaml
    - file:.ai/repo/project/milestones/an-authorised-node-connects-from-anywhere.yaml
    - file:.ai/repo/project/intents/an-authorised-node-connects-from-anywhere.yaml
---

# 203. GitHub Pages is a signed bootstrap anchor for the mesh, never its signalling channel

## Context

On 2026-10-16 the owner asked whether Pages can serve as serverless discovery. Pages is static and cannot accept writes; the GitHub API is rate limited and unsuited to heartbeats.

## Decision

Pages carries a signed manifest of hub identities and public reachability hints, with the trust root delivered independently, canonical serialisation, a monotonic sequence and an expiry; a node falls back to its last valid copy. Discovery is hierarchical (existing mesh, local cache and multicast, the manifest, rendezvous) tried in parallel with bounded attempts. Once linked a node needs Pages for nothing.

## Alternatives rejected

- Pages plus GitHub API polling as signalling
- A custom rendezvous server as the only path
- A fixed try-one-to-five order

## Consequences

I3188; private addresses never enter the manifest (I3176).

## Sources

Promoted on 2026-10-18 from the owner's ChatGPT project (workspace `chatgpt-majordomus`, issue I3100). Accepted by the owner on 2026-12-05, answering "Prijimate v prismatic-majordomus ADR 0202, 0203 a 0204 ...?" with "Prijmout vsechny tri (Recommended)" (session 4e9a5457-0663-4212-a3b2-02c0b1187ea2; question and answer recorded verbatim in the knowledge record `owner-accepts-the-connectivity-decisions-2026-12-05`). The deferral of milestone mesh-connectivity by Operation Convergence ends with it.

- `chatgpt-majordomus:c282#2`

## Acceptance

Accepted on 2026-12-05. A browser page on Pages that signals is still refused here. The browser WebRTC path the owner asked to have recorded signals over an authenticated hub, not over Pages, and is a separate proposed decision.
