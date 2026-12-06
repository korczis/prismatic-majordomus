---
schema: knowledge/v1
id: owner-accepts-the-connectivity-decisions-2026-12-05
kind: knowledge
class: fact
title: "Owner decisions 2026-12-05: ADRs 0202, 0203 and 0204 are accepted; a NAT'd service is published through a Cloudflare Tunnel with Access; the browser WebRTC path is proposed"
description: "When a session asks who accepted the connectivity ADRs (0202-0204), why the public ingress is a Cloudflare Tunnel with Access, where the Cloudflare token lives, or why mesh-connectivity is no longer deferred"
status: verified
epistemics: decided
date: 2026-12-05
tags:
  - decision
  - mesh
  - deployment
  - owner-answer
provenance:
  origin: authored
  derived_from:
    - file:.ai/repo/adrs/0202-the-mesh-routes-work-to-an-identity-never-an-address-and-selects.md
    - file:.ai/repo/adrs/0203-github-pages-is-a-signed-bootstrap-anchor-for-the-mesh-never-its.md
    - file:.ai/repo/adrs/0204-the-hub-is-reached-privately-over-the-tailnet-first-a-public-ing.md
relations:
  - type: relates_to
    target: file:.ai/repo/adrs/0202-the-mesh-routes-work-to-an-identity-never-an-address-and-selects.md
  - type: relates_to
    target: file:.ai/repo/adrs/0203-github-pages-is-a-signed-bootstrap-anchor-for-the-mesh-never-its.md
  - type: relates_to
    target: file:.ai/repo/adrs/0204-the-hub-is-reached-privately-over-the-tailnet-first-a-public-ing.md
  - type: relates_to
    target: file:.ai/repo/project/milestones/mesh-connectivity.yaml
  - type: relates_to
    target: file:.ai/repo/project/milestones/the-hub-is-reached-from-any-device.yaml
---

# Owner decisions 2026-12-05: the connectivity decisions are accepted

The owner wanted a NAT'd, privately run web tool shared with outside researchers, who install
nothing. The owner asked whether the Gigalixir hub could serve STUN or NAT traversal, and how
Gigalixir, Cloudflare, local routing and Tailscale fit together. The owner also asked why the
mesh's cross-NAT work had still not been finished, documented, used or enforced. The answer
found in the records was that ADRs 0202, 0203 and 0204 had been `proposed` since 2026-10-18.
They carried no authority, and Operation Convergence had deferred milestone `mesh-connectivity`
past v1.0.0-alpha.1.

## The findings the questions rested on

- **Gigalixir:** its router takes HTTP(S) only and terminates TLS. Its documentation names no
  raw TCP or UDP port, so STUN or TURN on 3478 cannot run there. WebSockets are supported, the
  bandwidth quota is 1 TB a month, and the terms of service forbid no proxies. Custom domains get
  TLS automatically, but wildcard domains are not self-service. Sources:
  <https://docs.gigalixir.com/concepts>, <https://docs.gigalixir.com/tiers-pricing>,
  <https://docs.gigalixir.com/domain>, <https://gigalixir.com/terms-of-service>.
- **STUN:** STUN helps two programs reach each other directly. It cannot deliver a web page to a
  browser.
- **Cloudflare:** the account holds the zone `majordomus.dev` and no tunnel.

## The answers

The owner and the asker wrote in Czech. The quotes below are verbatim except for the Czech diacritics: those are written in plain ASCII letters (for example, an r with a caron as a plain r), because `project.english-only` admits no Czech letter in a record. The session transcript holds the original spelling. An English gloss of each answer follows its quote.

- **When:** 2026-12-05, between about 20:40Z and 21:10Z.
- **Asker:** session 4e9a5457-0663-4212-a3b2-02c0b1187ea2 (Claude Code, working in the owner's
  `~/dev/v6` checkout), through AskUserQuestion, in two rounds.

### Round 1

1. **Question, verbatim:** "Jak dorucit v6 researcherum zpoza NATu? STUN na Gigalixiru nejde
   (jen HTTP ingress). Cloudflare Tunnel = cloudflared na rpi4, outbound, edge v Praze. Gigalixir
   relay = vlastni WebSocket tunel pres mesh hub v us-central1, free 0.4 instance."
   **Options offered:** "Cloudflare Tunnel (Recommended)"; "Gigalixir relay"; "Oboji".
   **Answer, verbatim:** "Cloudflare Tunnel (Recommended)". (How to deliver v6 to researchers from behind NAT: through a Cloudflare Tunnel.)
2. **Question, verbatim:** "Pod jakym verejnym jmenem ma byt v6? Zona na Cloudflare je jen
   majordomus.dev (verejna znacka produktu)."
   **Options offered:** "v6.majordomus.dev"; "Neutralni subdomena"; "Jina domena".
   **Answer, verbatim:** "v6.majordomus.dev". (The public name.)
3. **Question, verbatim:** "Mam presunout Cloudflare API token z plaintextu
   ~/dev/prismatic-majordomus/.envrc.local (a ~150 kopii ve worktrees) do macOS Keychainu a
   kopie smazat?"
   **Options offered:** "Ano, do Keychainu (Recommended)"; "Zatim ne".
   **Answer, verbatim:** "Ano, do Keychainu (Recommended)". (Yes, move the token into the keychain.)

### Round 2

1. **Question, verbatim:** "Prijimate v prismatic-majordomus ADR 0202 (mesh smeruje na identitu a
   vybira mezi overenymi transporty a relay, zadne vlastni ICE), 0203 (GitHub Pages = podepsana
   bootstrap kotva pro discovery, ne signalizace) a 0204 (tailnet prvni, verejny ingress =
   Cloudflare Tunnel s Access, konfigurace a ne zmena aplikace)? Ted jsou 'proposed', a proto je
   nic nevynucuje."
   **Options offered:** "Prijmout vsechny tri (Recommended)"; "Jen 0204 ted"; "Upravit".
   **Answer, verbatim:** "Prijmout vsechny tri (Recommended)". (Accept all three.)
2. **Question, verbatim:** "Ma pred v6.majordomus.dev stat Cloudflare Access (researcher zada
   e-mail, dostane jednorazovy kod, nic neinstaluje), navic k prihlaseni do v6?"
   **Options offered:** "Ano, Access + v6 ucet (Recommended)"; "Ne, jen v6 ucet".
   **Answer, verbatim:** "Ano, Access + v6 ucet (Recommended)". (Yes: Access and a v6 account.)
3. **Question, verbatim:** "Prohlizecova WASM/WebRTC cesta na majordomus.dev (Pages): stranka s
   Cloudflare STUN/TURN, signalizace pres Gigalixir hub, P2P datovy kanal k nodu za NATem. Jak s
   ni nalozit?"
   **Options offered:** "Zapsat jako navrzene ADR + issue (Recommended)"; "Implementovat hned";
   "Zahodit".
   **Answer, verbatim:** "Zapsat jako navrzene ADR + issue (Recommended)". (Record it as a proposed ADR and an issue.)

The owner's follow-up orders in the same session, verbatim: "vse over v browseru", "vse pokryj
testy" and "dotahni vse z teto sessioin".

## What was done, and what was observed

- **The token.** The Cloudflare credential was `CLOUDFLARE_API_KEY` in the primary checkout's
  operator-local `.envrc.local`. It is a scoped API token that authenticates as `Bearer`; it is
  not the Global API Key the file's comment claimed, and `GET /user/tokens/verify` answered
  `active`. It now lives in the login keychain only, as service
  `korczis.prismatic-majordomus.cloudflare-api-token`, written through `security -i` on stdin so
  that the value never reached a command line. It was read back equal. `.envrc.local` resolves
  it at load time as `CLOUDFLARE_API_TOKEN`, and `CLOUDFLARE_API_KEY` remains as the legacy
  name. All 161 copies in the worktrees were symlinks to that one file, so there was nothing to
  delete. No value is recorded anywhere.
- **The token's permissions.** It can read the zone, its DNS records, the tunnels, the Access
  applications and the identity providers. Creating a tunnel answered `Authentication error`, as
  did reading the Access groups and the Zero Trust organization. The owner was asked to add
  Cloudflare Tunnel Edit, Access Apps and Policies Edit, Access Organizations, Identity Providers
  and Groups Edit, and DNS Edit with Zone Read on `majordomus.dev`. Until then nothing can be
  published.
- **The decisions.** ADRs 0202, 0203 and 0204 move to `accepted` in the change that adds this
  record. Milestones `mesh-connectivity` and `an-authorised-node-connects-from-anywhere` are no
  longer deferred. The browser WebRTC path is a new proposed ADR with its issue, and the
  Cloudflare Tunnel deployment provider is a new issue under
  `the-hub-is-reached-from-any-device`.

## What follows from it

- **The public ingress** for a service on a NAT'd host is a Cloudflare Tunnel with Access in
  front (ADR 0204, phase 2). It is a deployment target, never an application change.
- **Gigalixir** stays the mesh's public rendezvous hub (ADR 0220). It carries signalling and
  never a service's traffic.
- **Tailscale** stays the private plane between the owner's machines. The local segment stays
  discovery and the direct path.
- **Majordomus's own server** is not exposed through a tunnel until I3196 has landed. Both
  `cloudflared` and `tailscale serve` connect from 127.0.0.1, so without I3196 an
  ingress-proxied caller would count as loopback. That reopens the signing-oracle hole that ADR
  0126 closed. A Cloudflare MCP portal in front of Majordomus waits for the same issue.
