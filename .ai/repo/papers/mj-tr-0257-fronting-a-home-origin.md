---
id: mj-tr-0257-fronting-a-home-origin
title: Fronting a Home Origin from a PaaS Edge
report_id: MJ-TR-0257
status: proposed, revised after review 1, dark, not carrying public traffic
languages: [en, cs]
artifact: https://claude.ai/artifact/XovcF5DQEB9Wz2FahWzjTK
related:
  - adr:0257-the-gigalixir-edge-fronts-the-proton-origin
  - intent:the-public-edge-fronts-the-home-origin
  - milestone:the-edge-is-declared-and-generated
  - doc:docs/EDGE.md
  - review:mj-tr-0257-review-1
---

# Fronting a Home Origin from a PaaS Edge

An authenticated HTTP ingress over an overlay: one exposed hosted slug in front of one home
server, where neither box accepts an inbound connection. Balancing, DNS and NAT are later
contracts, each with its own proof (chapter 8).

## How the published artifact is built from this file

Each `##` chapter below is one page of the artifact, numbered in order. Each `###` entry under
"Glossary" is one page of its own. The artifact carries every page in English and Czech; the
Czech text is a translation of this English source, and a change here is a change owed there.
Figures marked **Model** are interactive simulators in the artifact; this file says what each
lets the reader drive, so the artifact can be rebuilt from it.

Requirements the artifact meets (owner, 2026-12-13, I5176):

- Flowbite Pro shell (navbar, sidebar drawer on narrow screens), compiled at build time and
  inlined; ECharts and p5.js for the models; React Flow (`reactflow` 11, the owner's flow library
  from `progresus-ark-orchest`) for every flowchart, drawn from declarative node and edge data
  with pulsing nodes and packet-carrying edges, each box linking to its page.
- Pages, navigation, backlinks, tag pages and each term's neighbourhood graph are derived from
  the content tables; nothing structural is written twice. Every figure is laid out by ELK
  (layered, orthogonal, crossing-minimised), so no edge overlaps a box or a label.
- Each term page reads as a short paper: perex, tags, what it is, how it works, in this design,
  pitfalls, evidence, its relation graph, backlinks and related terms.
- The sources are English; the Czech copy is a translation memory keyed by the English text in
  `site/i18n/cs/papers/mj-tr-0257.json`, the site's declared Czech edition (ADR 0218).
- One page per chapter and per term, reachable from the sidebar, with previous/next links and
  related-term links; a search box filters the sidebar.
- Body text and headings at 4.5:1 contrast or better in light and dark themes; a measure of
  about 66 characters; hyphenation, balanced headings, tabular figures.
- Mobile first: no horizontal scroll at 390 px; the navigation opens as a drawer.
- ARIA: a skip link, landmarks, `aria-current` on the active page, focus moved to the page
  on navigation, each model a labelled `role="img"` with operable controls.
- No long blocks of text: short paragraphs, cards, lists and callouts.

## 1. The problem

On 2026-12-12 the hosted application was scaled to zero by its platform: anonymous callers
were reading its control surfaces (`/mcp`, `/api`, `/ui`, `/cockpit`). The same week proton,
an on-prem Xeon server, was reinstalled as the mothership: it has the compute and the fleet
but no public address.

The pair is lopsided. The slug has the public name but was burned as an open surface; the home
box has the power but cannot be dialed. The question is what layer the two can form that a
commercial tunnel would otherwise be.

**Thesis.** Invert the roles: the public slug becomes an authenticating edge, the home box the
origin it forwards to over an outbound overlay path. Authorization stays on the origin for every
entry (chapter 8), so the move removes the class of exposure rather than relocating it.

## 2. Why neither box is reachable

A NAT drops an unsolicited inbound packet, so two NATed hosts cannot dial each other. Hole
punching through a STUN rendezvous opens a direct path; strict NATs fall back to a DERP relay.
WireGuard runs over either; UDP makes punching possible, never guaranteed, and a relayed path is
a normal mode. The slug cannot create a TUN device and has about 256 MB of memory,
but it can run the overlay client in userspace, dialing out.

**Model 1 — NAT traversal and the authenticated path (p5.js).** A client, the edge and proton
behind a NAT boundary. The reader sends a request, switches it between authenticated and
anonymous (anonymous is refused at the edge with 401 and never reaches proton), and switches
the path between direct and DERP relay.

## 3. The role inversion

The platform router terminates TLS; the slug receives the request but holds no surface: it
authenticates, then forwards across the tunnel to the origin, which authorizes and does the work.
A reverse proxy gives HTTP routing and, later, balancing; it does not by itself make a DNS
authority or a NAT gateway, which are separate contracts.

**Model 2 — five hats, one mechanism.** The reader picks proxy, balancer, router, DNS or NAT
and reads how that function is the same reverse proxy configured differently.

## 4. Threat model

The adversary is the open internet and a path observer. The property kept: no control surface
is reachable without authentication, and no secret-bearing service runs on the public box. An
independent review (codex, 2026-12-13) sharpened three rules:

1. Trust is set at the edge and never inferred: client forwarding and auth headers are
   stripped, and the origin never trusts `X-Forwarded-For` or a loopback source.
2. The edge is granted only the origin's proxied port, by an ACL grant, not by tailnet
   membership.
3. The join key is ephemeral, tagged and narrowly scoped, never a reusable broad key.

Review 1 widened the model: a limited token, a stolen credential, a captured edge or node key, an
untrusted tailnet node; a second public entry such as Funnel; and additive grants. Exposure moves
dark, candidate, verified, published, withdrawn, each step with evidence (I5181).

## 5. Implementation

Everything the slug runs is rendered from the deployment object; `generate --check` refuses a
hand edit. An `edge:` block declares the backbone, the auth gate, the origins, the routes and
the gating issue (I5172). The edge is the same binary on its async path beside `tailscaled`
(I5173), with work routed to its owning runtime (I5174), the authorization context at the origin
(I5177), the exposure policy (I5178), every entry in the threat model (I5175), a restartable
identity (I5179), real clients (I5180), the gate lifecycle (I5181) and measurement (I5182).

## 6. Evaluation

The evaluation is a design. One input is a 61 ms tailnet round trip to proton observed in a
session on 2026-12-13, not yet a recorded measurement; one RTT does not determine an HTTP p95, so
the latency model is illustrative until I5182 records distributions. The end-to-end cases stand up a stub origin and assert the HTTP
exchange: deny by default, forward when authenticated, header hygiene, balance, failover and
the exempt routes.

**Model 3 — latency simulator (ECharts).** A stacked bar of the five legs of a request
(client to edge, edge auth and proxy, edge to origin, origin service, return). The reader sets
the edge-to-origin round trip, the origin's service time, direct or relayed path, and the edge
region; the measured term is shown apart from the projected ones, with the p95 estimate.

## 7. System context

The edge leans on four pieces, each a glossary page: the mothership (proton), Majordomus,
discovery, and algoglyph's WebMCP.

## 8. Review and response

Review 1 (2026-12-13, `mj-tr-0257-review-1.md`) accepted the network base and returned the public
entry for rework. Its required boundary, drawn as a React Flow figure: every entry (the edge, a
tailnet client, any other public entry) reaches the same authorization on the origin, which runs
the capability on the named runtime or refuses. The first milestone is: an authorized person or
agent on the internet safely calls a named capability on a named runtime; an unauthorized request
executes nothing; an outage never doubles a mutation; the deployed artifact and its rules have
reproducible evidence. The chapter shows the six P0/P1 findings as cards, the gate lifecycle as a
figure, and the twelve-scenario acceptance matrix as a table.

## 9. Limitations and future work

- The edge is a single point of failure for the public path; owner clients reach the fleet
  directly over the tailnet. A second public entry such as Funnel is not a fallback: it bypasses
  the edge, so it enforces the same authorization or stays off.
- A distant edge region pays a long edge-to-origin leg; a direct client-to-origin path is the
  main deferred optimization.
- DNS and NAT functions are staged after proxy, router and balancer.
- Built is not done: done is served on master and verified from an external host.

## Glossary

### NAT
Network address translation: outbound flows are rewritten and remembered so many devices share
one public address; an unsolicited inbound packet has no mapping and is dropped.

### STUN
A protocol a peer uses to learn its public address and port as seen from outside its NAT, so
two peers can start hole punching.

### Hole punching
Both peers send to each other at once; each NAT takes the other's probe as a reply and keeps
the mapping open, so a direct path forms with no port forwarding.

### WireGuard
A small, fast UDP tunnel; because it is UDP it can be hole-punched.

### Tailnet
The private WireGuard mesh across the owner's machines; each node has a stable address.

### DERP
The encrypted relay used when hole punching fails; it sees metadata, not content, and adds
latency.

### Userspace tailscaled
The overlay client run with `--tun=userspace-networking` and a local SOCKS5 proxy, which needs
no TUN device and no `CAP_NET_ADMIN`; it is what makes the edge possible on a slug.

### The slug (Gigalixir)
The metered PaaS container with a stable public hostname and platform TLS, no raw ports, no
tunnel device, ephemeral egress and about 256 MB of memory.

### The edge
The slug in its new role: it authenticates, strips client trust headers, and forwards only
authenticated traffic a declared route names. It serves nothing of its own beyond liveness,
readiness and signed mesh routes.

### The origin (proton)
The home server behind the tunnel that does the work and holds every surface, reachable only
over the tailnet; it fans requests across the fleet.

### The mothership
proton as the always-on home anchor: mirrored disk, a secrets vault, an internal resolver, a
NAT service, the fleet behind it (lundra, jetson, rpi4), and a mesh hub.

### Majordomus
The supervisory layer and its Rust executable: one shared server per checkout serving the
layer over HTTP, MCP and the command line from one capability registry. The edge is declared
on its deployment object and rendered by its generator.

### Discovery
How machines find each other (ADR 0050): multicast, broadcast and tailnet rendezvous produce
candidates verified against a signed trust list. Discovery creates awareness, not authority.

### algoglyph WebMCP
A sibling project exposing classic algorithms (Dijkstra, A*, sorting, mazes, the sieve,
Knuth-Morris-Pratt) as Model Context Protocol tools, computed locally by WebAssembly on a static
site; its ordinary computation never needs the home origin.

### The five hats
Proxy, balancer, router, DNS and NAT: the first two from the reverse proxy, the last two separate
contracts with their own proofs, staged after the first release.

### Authorization context
The verified context the origin decides from: caller, edge service, project, capability and
effect, data scope, validity and revocation; one decision over REST, MCP and executions (I5177).

### Exposure policy
Discovery finds what exists; an explicit policy, default deny, publishes what is reachable and by
whom (I5178).

### Gate lifecycle
Dark, candidate, verified, published, withdrawn, each claim with commit, artifact digest, effective
configuration and policy revision (I5181).

### Unknown outcome
A sent mutation whose answer is lost is reported as unknown, never retried on another runtime
(I5174).

### The auth gate (I5155)
A fail-closed rule: a caller from another host without a valid token gets 401, except
liveness, readiness and signed mesh routes. The public flip waits on it.

### The exposure (2026-12-12)
The incident that scaled the hosted app to zero; the key was revoked and I5155 opened.

### Latency path
The five legs a request crosses; one is measured, the rest depend on the edge's region.

## References

1. Hosted-hub exposure, 2026-12-12; I5155.
2. RFC 3022, Traditional IP Network Address Translator.
3. RFC 8489 (STUN); RFC 8445 (ICE).
4. Tailscale, DERP relay servers.
5. J. A. Donenfeld, WireGuard: Next Generation Kernel Network Tunnel, NDSS 2017.
6. Tailscale, How NAT traversal works; userspace networking, auth keys, ACL grants.
7. Independent advisor review, 2026-12-13 (codex).
8. Cloudflare Tunnel, ngrok, inlets, frp, rathole, Tailscale Funnel.
