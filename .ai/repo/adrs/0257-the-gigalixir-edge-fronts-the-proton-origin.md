---
schema: adr/v1
id: adr-0257
kind: adr
title: The public edge fronts the home origin — Gigalixir becomes a dumb authenticated edge on the tailnet, and proton is the one origin it reverse-proxies to, over a WireGuard path it never has to accept inbound
status: proposed
date: 2026-12-13
tags:
  - deployment
  - mesh
  - mesh-runtime
  - security
  - edge
related:
  - file:.ai/repo/deployments/majordomus.yaml
  - file:.ai/repo/mesh/majordomus.yaml
  - file:apps/majordomus-cli/src/deploy/render.rs
  - file:deploy/gigalixir/Procfile
  - file:docs/EDGE.md
  - file:.ai/repo/project/intents/the-public-edge-fronts-the-home-origin.yaml
  - file:.ai/repo/adrs/0219-a-deployment-names-its-provider-and-every-provider-file-is-derived.md
  - file:.ai/repo/adrs/0220-a-hosted-server-is-a-rendezvous-only-over-tls-with-its-key-held-as-a-secret.md
  - file:.ai/repo/adrs/0234-an-enrolled-machine-is-a-mesh-node-out-of-the-box.md
  - file:.ai/repo/knowledge/curated/the-hosted-hub-key-is-provisioned-and-trusted.md
  - file:.ai/repo/adrs/0202-the-mesh-routes-work-to-an-identity-never-an-address-and-selects.md
  - file:.ai/repo/adrs/0204-the-hub-is-reached-privately-over-the-tailnet-first-a-public-ing.md
  - file:.ai/repo/adrs/0251-a-browser-joins-the-mesh-over-webrtc-signalled-through-a-trusted-hub.md
  - file:.ai/repo/papers/mj-tr-0257-review-1.md
provenance:
  origin: authored
---

# 257. The public edge fronts the home origin

## Context

Two facts set on 2026-12-12 frame this decision.

1. **The hosted app was exposed and scaled to zero.** Gigalixir support scaled
   `prismatic-majordomus` to 0 replicas because anonymous internet callers read `/mcp`,
   `/api/v1/*`, `/ui` and `/cockpit`; the server had no authentication, only a per-capability
   deny-list, and an audit found five ways around it. The key was revoked (case 491), a
   fail-closed token gate was opened as I5155 (case 5202), and the standing order is: **do not
   scale the app up or set a seed until I5155 is on master, deployed and verified from another
   host.** The hosted surface is dark and must stay dark until it can prove it authenticates.

2. **proton is a mothership on the tailnet.** The owner's on-prem Fujitsu RX1330 M3 was
   reinstalled headless as an Ubuntu 24.04 "ultimate mothership" — RAID10, Vault, a Docker
   mirror, Caddy, dnsmasq, a NAT service for `10.19.10.0/24`, and a Tailscale node
   (`100.111.146.102`) that advertises a subnet and an exit node. It has muscle and disk but
   **no public IP**: it sits behind a home router and is reachable from outside only over the
   tailnet.

So the fleet is lopsided. Gigalixir owns a stable public hostname
(`prismatic-majordomus.gigalixirapp.com`) and platform TLS but is a small, metered PaaS slug
with no raw listen ports, no TUN device, and ephemeral egress — and it is the thing that just
got burned for being an open surface. proton owns the compute, the disk and the whole home
fleet (lundra, jetson-tx2, rpi4, all on the tailnet, all reachable direct) but cannot accept an
inbound connection from the internet.

The owner's order (2026-12-13, verbatim): *"pouzij trick a udelej z gigalixir + proton (using
stun/nat traversal + back shell + mothership + you know the game) neco mezi balancer / proxy /
router / dns / nat."* Make, from the two boxes already owned, the layer that a Cloudflare
Tunnel or an ngrok would otherwise be — but self-hosted, from the pieces on hand.

## Decision

**Invert the roles. Gigalixir stops being the application and becomes a dumb authenticated
edge; proton becomes the one origin the edge reverse-proxies to. The two are joined by a WireGuard path that only proton's side ever dials, so the
home NAT is never asked to accept anything inbound.**

1. **Backbone: userspace Tailscale.** The Gigalixir slug runs a userspace `tailscaled`
   (`--tun=userspace-networking`, no TUN device, no `CAP_NET_ADMIN` — which is exactly what a
   PaaS slug can run) and joins the tailnet with an ephemeral, pre-authorized, tagged auth key
   (`tag:edge`). STUN, NAT hole-punching and the DERP relay fallback are **already solved by
   WireGuard/Tailscale** — this is the "stun/nat traversal" the order asks for, not something
   reimplemented. The direct path is used when hole-punching succeeds; DERP relays only when it
   does not. proton needs no port forward on the home router: the tunnel is established by
   outbound WireGuard from both sides to the coordination/relay plane. This is the "back shell +
   mothership": the origin dials out, the edge holds the live channel, the mothership is reached
   without ever opening its front door.

2. **The edge is dumb and authenticated.** The edge process terminates the public request,
   enforces the I5155 bearer token (and, where configured, mTLS), and forwards **only
   authenticated traffic** down the tailnet to the origin. It serves no capability of its own
   beyond liveness/readiness and the signed mesh routes. This is why the inversion also *closes*
   the 2026-12-12 exposure instead of reopening it: the surfaces that were anonymously readable
   (`/mcp`, `/api`, `/ui`, `/cockpit`) no longer live on the public box at all — they live on
   proton, reachable only through an authenticated edge over an encrypted tailnet hop.

3. **The first release is an authenticated HTTP ingress to one origin.** The edge is a reverse
   proxy and the tunnel is its route: declared path rules (the `edge:` routes, deny by default,
   I5178) choose what is forwarded, and everything goes to **one** origin, proton. An uncertain
   mutation is never retried and never sent elsewhere: the client gets `503 origin_unavailable`
   when nothing was sent, `502 origin_failed` when a read's answer was lost, and
   `504 unknown_outcome` when a mutation's answer was lost (I5174). Balancing applies later, and
   only to reads proven interchangeable; DNS and NAT are separate, later contracts, each with its
   own proof. Nothing in this ADR promises "no 5xx": an honest `503` is the right answer to an
   origin that is down.

4. **It is generated, never hand-written.** A new `edge:` block on the deployment object
   (`.ai/repo/deployments/majordomus.yaml`) declares the backbone (`tailscale`), the one origin
   (proton's tailnet name and port), the routes, the principals and their grants, and the auth gate it
   depends on (I5155). The deployment renderer
   (`apps/majordomus-cli/src/deploy/render.rs`) emits the userspace-`tailscaled` bootstrap and
   the `serve` edge flags into the Procfile, the buildpack hooks and the image — so
   `majordomus generate --check` keeps the slug and the Dockerfile in step, and no Procfile is
   edited by hand (the drift this kind exists to prevent).

5. **It ships dark, and the gate is explicit.** The whole build lands with the app at **0
   replicas** and the edge inert. The public flip — scaling the edge up and pointing the public
   hostname through it — is forbidden until **I5155 is on master, deployed and verified from
   another host**, a new seed and a new trusted key are set, and `TS_AUTHKEY` and
   `MAJORDOMUS_HTTP_TOKEN` are in the platform config. The dark build is what proves the shape;
   the gate is what the 2026-12-12 record requires.

## Consequences

- **The exposure is closed by construction, not by a deny-list.** The public box holds no
  readable surface; authentication is a precondition of reaching any origin capability. I5156
  (defense-in-depth) narrows, but the edge model removes the class.
- **proton becomes publicly reachable — for the services the edge routes, and only those.** The
  `edge:` routes are the allow-list; nothing the block does not name is forwarded.
- **A new runtime dependency and a new secret.** The slug carries a static `tailscaled`/
  `tailscale` (fetched at compile, pinned by version and checksum) and reads `TS_AUTHKEY`
  (ephemeral, tagged, pre-authorized) from the platform config. The key authorizes a node; it
  is never a field in the repository.
- **The edge is a single point of failure for the public path.** Mitigation: the origin is
  reachable directly over the tailnet for every owner-operated client (the mesh never needed the
  edge). No second public entry is declared: Tailscale Funnel would bypass the edge, so it stays
  off unless it is held to the same authorization (I5175). The edge carries no state.
- **Latency: one tailnet hop, direct where hole-punching succeeds.** Bulk/interactive traffic
  can be kept off the metered PaaS by brokering a direct client→proton path and relaying through
  the edge only as fallback; the first build relays through the edge for simplicity and measures
  before optimizing.
- **Independently reviewed (2026-12-13).** An advisor consultation (reasoning assessment
  `assessment-20261213T015313956Z`) confirmed the userspace-`tailscaled` backbone and the
  single-process `serve --edge` over a Caddy sidecar, and fixed three edge rules now in
  `docs/EDGE.md` "Hardening": trust is set at the edge and never inferred from a forwarded
  header or a loopback source (the `MAJORDOMUS_HTTP_BEHIND_PROXY` footgun); the `tag:edge` node
  is granted only proton's proxied port by ACL, not whole-tailnet membership; and `TS_AUTHKEY`
  is ephemeral, tagged and narrowly scoped, never reusable or broad.
- **Fly.io stays disconnected** (owner order 2026-10-12); the edge is Gigalixir, the origin is
  proton on the tailnet, and "deploy" remains release binaries + the GHCR image + Pages.

## Considered, deferred

The owner's order names five functions: proxy, router, balancer, DNS and NAT. Only the first two
ship here, and they ship from the reverse proxy. The other three were considered and deferred,
each to its own contract and proof:

- **balancer**: one public URL spreading over proton and lundra, jetson-tx2 and rpi4. It is
  deferred to reads proven interchangeable (I5174); `/ready = 200` is not suitability, and a
  mutation is never balanced.
- **DNS**: proton's dnsmasq as the internal authority behind one public name (split horizon). A
  reverse proxy does not make an authoritative DNS server, so this is a separate contract.
- **NAT**: proton already masquerades `10.19.10.0/24` and advertises tailnet subnet routes. A
  public gateway into selected inside services would be a separate contract, never the whole LAN.

## Review 1 (2026-12-13) and what it changed

An independent review (ChatGPT, pasted by the owner on 2026-12-13, read against `3332d7b`;
recorded in `.ai/repo/papers/mj-tr-0257-review-1.md`) accepted the network base and returned the
public-entry design for rework. This ADR stays **proposed**, and its first milestone narrows to:

> An authorized person or agent on the internet safely calls a named capability on a named
> runtime; an unauthorized request executes nothing; an outage never doubles a mutation; the
> deployed artifact and its rules have reproducible evidence.

What the review changed, each with the issue that carries it:

- **Authorization belongs to the origin, for every entry** (I5177). A token checked at the edge
  has no meaning at the origin by itself; the shared executor receives a verified context (caller,
  edge service, resource and project, capability and effect, data scope, validity and revocation),
  and one capability gets one decision over REST, MCP and `executions.start`. It builds on ADR 0256
  of I5159 (PR #3625: a caller on another host is denied by default; credentials follow the MCP
  authorization specification and OIDC). v1 supports the owner only, and says so.
- **One origin first; work goes to its owning runtime** (I5174). Readiness is not suitability, an
  execution's idempotence is per server, and an uncertain mutation is never retried elsewhere: the
  answer is `503` or `unknown_outcome`. Balancing comes later, only for reads proven interchangeable.
  Routing to an identity, not an address, is ADR 0202's rule, which this edge keeps.
- **Discovery never grants exposure** (I5178). `visibility: public` on a web surface is
  presentation, not internet exposure; an explicit exposure policy, default deny, decides what is
  reachable and by whom, and the route matcher and path normalisation are defined.
- **Every entry and a captured edge are in the threat model** (I5175). A second public entry such
  as Funnel bypasses the edge and is therefore off or held to the same authorization; Tailscale
  grants are additive, so the effective policy is checked with negative probes from the edge; a
  signed mesh message is another authentication with replay protection, not an exemption; the
  blast radius of a captured edge is stated.
- **The identity survives a restart** (I5179): a spent single-use key, overlapping replicas,
  per-instance identity, re-issue, real node removal, and a declared outage window for the origin.
- **Real clients** (I5180): TLS ends at the Gigalixir router, not in the slug; the Cockpit's
  WebSocket keeps its Origin check; SSE, cancellation, backpressure and draining are defined; the
  supported MCP revisions are listed (2026-07-28 removed transport sessions); browser login never
  puts a token in a URL.
- **Evidence, not an issue id** (I5181): exposure moves dark → candidate → verified → published →
  withdrawn, each claim carrying commit, artifact digest, effective configuration, policy revision,
  origin identity, environment, time, command and result. A `401` does not prove nothing was
  forwarded (the origin's correlated log does), and a stub origin does not prove the integration.
- **Measured, not modelled** (I5182): RSS and CPU of the app plus `tailscaled`, direct and relayed
  latency distributions, and the cost under the actual Gigalixir tier; one RTT is not a p95.
- **Claims withdrawn**: the five functions from one mechanism (the first release is an
  authenticated HTTP ingress; DNS and NAT are separate contracts), "UDP therefore punchable"
  (relay is a normal mode), "one process", and "no 5xx".

**Relation to ADR 0204.** ADR 0204 reaches the hub privately over the tailnet first and names a
Cloudflare Tunnel with Access, gated by I3196, as the public ingress. This ADR proposes the
Gigalixir edge as an alternative public ingress; it neither supersedes nor amends 0204 until the
first milestone is verified, and until then 0204 stands. ADR 0251 (a browser joins the mesh over
WebRTC) is the only browser direct path this design would use, under its own acceptance contract.

