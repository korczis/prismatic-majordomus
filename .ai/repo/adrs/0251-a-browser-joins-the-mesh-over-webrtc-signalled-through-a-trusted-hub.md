---
schema: adr/v1
id: adr-0251
kind: adr
title: "A browser joins the mesh over WebRTC, signalled through a trusted hub; Pages only serves the page"
status: proposed
date: 2026-12-05
tags:
  - mesh
  - mesh-runtime
  - browser
related:
  - file:.ai/repo/adrs/0202-the-mesh-routes-work-to-an-identity-never-an-address-and-selects.md
  - file:.ai/repo/adrs/0203-github-pages-is-a-signed-bootstrap-anchor-for-the-mesh-never-its.md
  - file:.ai/repo/adrs/0204-the-hub-is-reached-privately-over-the-tailnet-first-a-public-ing.md
  - file:.ai/repo/adrs/0126-a-caller-beyond-loopback-reads-and-changes-nothing-it-cannot-authenticate.md
  - file:.ai/repo/project/issues/I5097.yaml
  - file:.ai/repo/project/milestones/mesh-connectivity.yaml
  - file:.ai/repo/knowledge/curated/owner-accepts-the-connectivity-decisions-2026-12-05.md
provenance:
  origin: authored
  derived_from:
    - session:4e9a5457-0663-4212-a3b2-02c0b1187ea2
    - file:.ai/repo/knowledge/curated/owner-accepts-the-connectivity-decisions-2026-12-05.md
---

# 251. A browser joins the mesh over WebRTC, signalled through a trusted hub; Pages only serves the page

## Context

On 2026-12-05 the owner asked to "pohackovat wasm na github majordomus.dev pages pro stun /
discovery". The idea is a page on majordomus.dev that finds the owner's nodes behind NAT and
talks to them, with nothing installed. In the same session the owner accepted ADRs 0202, 0203
and 0204 and asked for this path to be recorded as a proposed decision with its issue.

The constraints are these:

- **Pages:** it is static, so it can serve the page and a signed bootstrap manifest but it
  cannot signal (ADR 0203).
- **Gigalixir:** the hub there takes HTTP(S) and WebSockets only. It has no UDP, so STUN and
  TURN cannot run on it.
- **The browser:** it already ships a complete, proven ICE stack in WebRTC. ADR 0202 refuses an
  ICE that Majordomus implements itself, not this one.
- **Cloudflare Realtime:** it offers STUN, and TURN with short-lived credentials.

## Decision

Proposed:

1. **The page.** A static page served by Pages under majordomus.dev holds the browser client,
   in JavaScript or WebAssembly. It reads the signed bootstrap manifest that ADR 0203 describes
   to learn the hubs.
2. **Signalling.** The page signals through a trusted hub over its `https://` WebSocket. The
   Gigalixir hub (ADR 0220) and every declared hub qualify. Signalling never passes through
   Pages or the GitHub API. The hub forwards only the SDP offer, the answer and the ICE
   candidates between a browser and a node that both authenticated to it. It forwards no
   application frame.
3. **Transport.** It is the browser's WebRTC data channel. STUN and TURN come from Cloudflare
   Realtime, and each TURN credential is minted short-lived by a node or hub that holds the
   account token. The token never reaches the page.
4. **The node side.** It uses a maintained WebRTC implementation, for example `webrtc-rs`, behind
   the transport contract of ADR 0202. Candidates are expiring observations, and the link names
   its path: `direct`, or `relayed` through TURN.
5. **Identity.** Finding a node authorises nothing. A browser is a caller beyond loopback (ADR
   0126) and reads or changes only what it authenticates for, so web sign-in decides what a
   browser may do over the channel.
6. **Scope.** The path serves mesh discovery and the Cockpit in a browser. It does not serve
   ordinary web applications. A NAT'd web service is published through a Cloudflare Tunnel
   with Access (ADR 0204, phase 2).

## Alternatives rejected

- **Signalling over Pages, GitHub issues or the GitHub API.** ADR 0203 refuses it, and it would
  be slow, rate-limited and public.
- **STUN or TURN on the Gigalixir hub.** Its router passes no UDP.
- **A service worker that tunnels a whole web application over the data channel.** Service
  workers cannot intercept WebSockets, and cookies and origins break. A tunnel does this
  properly.
- **An ICE stack written by Majordomus.** ADR 0202 refuses it.

## Consequences

- I5097 carries the work under milestone `mesh-connectivity`.
- It waits for the owner's acceptance of this decision, for web sign-in to decide what a browser
  may do, and for the signed manifest of I3188.
- A TURN relay carries bytes on the Cloudflare account, so the credential minting must be
  bounded per caller and per hour.

## Sources

Proposed on 2026-12-05 in session 4e9a5457-0663-4212-a3b2-02c0b1187ea2. The owner answered
"Zapsat jako navrzene ADR + issue (Recommended)", recorded verbatim in the knowledge record
`owner-accepts-the-connectivity-decisions-2026-12-05`. The owner has not accepted it; it is
proposed for the owner's decision.
