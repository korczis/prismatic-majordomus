---
schema: adr/v1
id: adr-0204
kind: adr
title: "The hub is reached privately over the tailnet first; a public ingress is a deployment target, never an application change"
status: accepted
date: 2026-10-18
tags:
  - mesh-runtime
  - chatgpt-project
related:
  - file:.ai/repo/adrs/0126-a-caller-beyond-loopback-reads-and-changes-nothing-it-cannot-authenticate.md
  - file:.ai/repo/deployments/majordomus.yaml
  - file:.ai/repo/project/issues/I3195.yaml
  - file:.ai/repo/project/issues/I3196.yaml
  - file:.ai/repo/project/milestones/the-hub-is-reached-from-any-device.yaml
  - file:.ai/repo/project/intents/the-mesh-is-operated-from-any-device.yaml
  - file:.ai/repo/knowledge/curated/lundra-is-the-always-on-hub.md
provenance:
  origin: authored
  derived_from:
    - session:4e9a5457-0663-4212-a3b2-02c0b1187ea2
    - file:.ai/repo/knowledge/curated/owner-accepts-the-connectivity-decisions-2026-12-05.md
    - issue:I3100
    - file:.ai/repo/adrs/0126-a-caller-beyond-loopback-reads-and-changes-nothing-it-cannot-authenticate.md
    - file:.ai/repo/deployments/majordomus.yaml
    - file:.ai/repo/project/issues/I3195.yaml
    - file:.ai/repo/project/issues/I3196.yaml
    - file:.ai/repo/project/milestones/the-hub-is-reached-from-any-device.yaml
    - file:.ai/repo/project/intents/the-mesh-is-operated-from-any-device.yaml
    - file:.ai/repo/knowledge/curated/lundra-is-the-always-on-hub.md
---

# 204. The hub is reached privately over the tailnet first; a public ingress is a deployment target, never an application change

## Context

2026-09-11: the owner rejected free PaaS hosting, named Lundra (behind NAT) and a Cloudflare account, and asked to use a Tailscale name now and majordomus.dev later. The control surface can run commands on a workstation.

## Decision

Lundra is the persistent hub. Phase 1 serves it tailnet-only over HTTPS on its ts.net name (no Funnel); phase 2 adds a Cloudflare Tunnel with access in front over the same origin, which listens on loopback. Both may coexist; switching is deployment configuration. Network privacy is not authorisation: edge identity plus application authorisation (ADR 0126, web-sign-in).

## Alternatives rejected

- Free PaaS tiers
- Router port-forwarding
- Tailscale Funnel by default
- An anonymous public Cockpit

## Consequences

the-hub-is-reached-from-any-device (I3195..I3197).

## Sources

Promoted on 2026-10-18 from the owner's ChatGPT project (workspace `chatgpt-majordomus`, issue I3100). The owner's earlier acceptance is at `chatgpt-majordomus:c118#6`. Accepted by the owner on 2026-12-05, answering "Přijímáte v prismatic-majordomus ADR 0202, 0203 a 0204 ...?" with "Přijmout všechny tři (Recommended)" (session 4e9a5457-0663-4212-a3b2-02c0b1187ea2; question and answer recorded verbatim in the knowledge record `owner-accepts-the-connectivity-decisions-2026-12-05`).

- `chatgpt-majordomus:c118#5`
- `chatgpt-majordomus:c118#9`

## Acceptance

Accepted on 2026-12-05. Phase 2 is the chosen public ingress: a Cloudflare Tunnel (`cloudflared`, outbound only, so a host behind NAT needs no port forwarding) with Cloudflare Access in front, named under the zone `majordomus.dev`. The first service published that way is the owner's private research tool at `v6.majordomus.dev`, served from rpi4, with Access (a one-time code by e-mail) and the tool's own sign-in. A deployment provider for it is planned under milestone `the-hub-is-reached-from-any-device`.

Majordomus's own server is not exposed through any ingress until I3196 lands. `cloudflared` and `tailscale serve` both connect from 127.0.0.1, and without I3196 an ingress-proxied caller would count as loopback, which reopens the signing-oracle hole that ADR 0126 closed. A Cloudflare MCP portal in front of Majordomus waits for the same issue.
