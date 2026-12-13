+++
title = "The public edge and the home origin"
description = "the public edge fronting the home origin (ADR 0257): how Gigalixir becomes an authenticating edge on the tailnet and proton the origin it forwards to over WireGuard, the `edge:` declaration and what the generator renders, the five functions and which are staged, the hardening rules and the gate lifecycle, bring-up and rollback, and what review 1 narrowed the first release to"
weight = 68
[extra]
source = "docs/EDGE.md"
+++

{% raw %}

The decision is [ADR 0257](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/adrs/0257-the-gigalixir-edge-fronts-the-proton-origin.md);
the intent is `the-public-edge-fronts-the-home-origin`. This document is the mechanism: how the
edge is declared, generated, brought up and torn down, and the gate it must not cross.

## The shape

Gigalixir is a small PaaS slug behind the platform's router, which terminates public TLS and
forwards to the slug; it has a stable public hostname but no public listen ports, no TUN device and ephemeral egress. proton is the muscle — RAID10, Vault, dnsmasq,
Caddy, a NAT service, the whole home fleet behind it — but has no public IP: it is reachable from
outside only over the tailnet. So the public box becomes a **dumb authenticated edge**, and the
home box becomes the **origin** it forwards to, joined by WireGuard. Neither NAT is ever asked
to accept an inbound connection: Tailscale/WireGuard traverses them where the network allows
(STUN + hole-punching) and relays through DERP otherwise; a relayed path is a normal mode, not a
failure.

**Scope after review 1** (`.ai/repo/papers/mj-tr-0257-review-1.md`, 2026-12-13): the first
release is an authenticated HTTP ingress over the overlay to **one origin**. The origin authorizes
every request from a verified context (I5177); an explicit exposure policy, default deny, decides
what is reachable (I5178); work goes to its owning runtime and an uncertain mutation is never
retried (I5174); every public entry and a captured edge are in the threat model (I5175). The
hats below beyond proxy and router are later contracts, each with its own proof.

<pre class="mermaid">
flowchart LR
  client([Public client]) --&gt;|HTTPS :443| edge
  subgraph PaaS["Gigalixir slug (public, metered, dumb)"]
    edge["majordomus serve --edge&lt;br/&gt;+ userspace tailscaled&lt;br/&gt;auth: MAJORDOMUS_HTTP_TOKEN / mTLS"]
  end
  edge -.-&gt;|"WireGuard over the tailnet&lt;br/&gt;(direct, DERP fallback)"| proton
  subgraph Home["Home fleet (origin, behind NAT)"]
    proton["proton 100.111.146.102&lt;br/&gt;reverse-proxy target · dnsmasq · NAT"]
    proton --&gt; lundra["lundra"]
    proton --&gt; jetson["jetson-tx2"]
    proton --&gt; rpi4["rpi4"]
  end
  classDef dark fill:#1f2937,stroke:#374151,color:#e5e7eb;
  class edge,proton,lundra,jetson,rpi4 dark;
</pre>


The edge serves no capability of its own beyond `/api/v1/live`, `/api/v1/ready` and the signed
mesh routes. Every real surface — `/mcp`, `/api`, `/ui`, `/cockpit` — lives on the origin and is
reached only after the edge has authenticated the caller.

## How the origin decides a request the edge delivered (I5177)

The edge authenticates a caller and mints a signed context for that one request: who it
authenticated (`principal`), which edge says so (its ed25519 key signs the context), which origin
the context is for (`aud`), exactly which request it covers (method, target, body digest, request
id) and when it is valid. The context names no capability. The origin
(`apps/majordomus-cli/src/edge/origin.rs`, configured by the trust file `MAJORDOMUS_EDGE_TRUST`
names) checks the signature, the audience, the validity, the binding to the request and the
replay window. It then derives from the request itself what it reaches, and admits it only when
its principal's grant names every one of those targets.

An admitted request is **the principal's, never this machine's**. It keeps a peer beyond loopback
and carries its grant (`Caller::Granted` in `apps/majordomus-cli/src/capability/handler.rs`). Every
capability it reaches is decided in one place, `Context::admits`, the same check the executor
makes for every call. That holds whether the capability is reached through the route, an MCP
`tools/call` or `resources/read`, `executions.start`, a page, or another capability nested inside
any of them:

<div class="overflow-x-auto" tabindex="0">

| Caller | Reads (`admits_remote`) | What only this machine reads | Changes something |
| --- | --- | --- | --- |
| this machine | yes | yes | yes |
| another host (with or without the access token) | yes | no | no, unless its input is signed |
| a principal an edge delivered | yes | only if its grant names it | only if its grant names it |

</div>


So one capability gets one decision on every projection. The executor keeps a cached answer per
principal and grant, so an answer a wider grant could read never reaches a narrower one. The
edge's own tailnet address, sending without a context, is a stranger to the access gate of ADR
0256 like any other host. The edge's key alone reaches nothing a grant does not name, so the most
a captured edge can do is what the grants in the trust file allow (I5175).

**v1 is the owner only.** The trust file may list more principals, and the tests use a second,
narrower one (`reader`) to prove a limited caller's refusal. In production the trust file grants
the owner alone. This is not a permission model for the mesh.

**MCP: the edge and the origin are one resource server.** The edge is a transparent reverse proxy
to the origin that decides. It never passes the client's credential through: the client's bearer
ends at the edge, and what crosses the tailnet is the edge's signed, single-request context. No
downstream credential is exchanged, so there is no token passthrough in the sense of the MCP
authorization specification.

The proof is
`one_capability_one_decision_on_every_projection_through_an_edge` and
`a_granted_principal_runs_its_grant_and_nothing_else_however_deep_the_call` in
`apps/majordomus-cli/src/http/access/walk.rs`. They run a signed context through the real router,
over REST, MCP and `executions.start`, and run a granted context through the executor, nested
calls and the cache included. The edge process itself (`serve --edge`) and its exposure lifecycle
land in their own change.

## The five hats (proxy and router first; the rest are later contracts)

<div class="overflow-x-auto" tabindex="0">

| Hat | Where it lives |
| --- | --- |
| proxy / router | the edge is the reverse proxy; the tunnel is the route; host/path rules pick the origin service |
| balancer (later) | only for reads proven interchangeable; never a mutation, never by `/ready` alone (I5174) |
| DNS (later, own contract) | proton's dnsmasq is the internal authority; Gigalixir is the only public CNAME (split-horizon) |
| NAT (later, own contract) | proton masquerades `10.19.10.0/24` and advertises tailnet subnet routes; the edge is a public gateway into **selected** inside services only |

</div>


## How it is declared and generated

Everything the slug runs is rendered from the deployment object; nothing under `deploy/gigalixir/`
is hand-edited (`majordomus generate --check` refuses it). The new `edge:` block declares:

- `backbone: tailscale` — the slug runs `tailscaled --tun=userspace-networking` and
  `tailscale up` with an ephemeral, tagged, pre-authorized key from `TS_AUTHKEY`;
- `auth` — the gate the edge enforces before forwarding (`token` → I5155's
  `MAJORDOMUS_HTTP_TOKEN`; `mtls` where configured);
- `origin` — the primary upstream (proton's tailnet name) and the fleet members, each with a
  health path and a weight;
- `routes` — the host/path rules that map a public request to an origin service; a request no
  route names is refused, not forwarded;
- `gate: I5155` — the issue that must be on master, deployed and verified before the edge may
  carry public traffic.

`majordomus generate deployment` then emits the userspace-`tailscaled` bootstrap and the
`serve --edge …` flags into the Procfile, the buildpack `compile`/`release` hooks and the
Dockerfile. `majordomus generate --check` keeps them in step.

## Bring-up (only after the gate is green)

The build **ships dark**: the app stays at 0 replicas and the edge is inert. Do **not** run
these steps until I5155 is on master, deployed and verified from another host, and a new seed and
trusted key are set.

1. Mint an ephemeral, pre-authorized, `tag:edge` Tailscale auth key; put it in the platform
   config as `TS_AUTHKEY` (never in the repository). Store the long-lived minting credential in
   the Keychain, not in a file.
2. Put `MAJORDOMUS_HTTP_TOKEN` (bearer, ≥32 bytes) in the platform config, matching I5155.
3. Approve the `tag:edge` node and its routes in the Tailscale admin.
4. `gigalixir ps:scale --replicas 1` for `prismatic-majordomus`.
5. Verify **from another host** (not loopback, not the tailnet): the public URL answers only
   with a valid token; an anonymous call to `/mcp`, `/api`, `/ui`, `/cockpit` gets 401; an
   authenticated call reaches proton and returns proton's `version`/`commit`.

## Rollback

`gigalixir ps:scale --replicas 0` returns the public box to dark; the origin fleet stays
reachable over the tailnet for every owner-operated client. Tailscale Funnel on proton is **not**
a fallback: it is a second public entry that bypasses the edge, so it stays off unless it
enforces the same origin-side authorization (I5175). The edge holds no state, so scaling it to
zero loses nothing.

## Hardening (advisor-reviewed)

Reviewed on 2026-12-13 against an independent model (reasoning assessment
`assessment-20261213T015313956Z`; the API advisors were down and are recorded as such, codex
answered). The review confirmed the backbone (userspace `tailscaled --tun=userspace-networking`
+ SOCKS5 is Tailscale's supported no-TUN mode) and the edge as the same binary (`serve --edge` on
the axum path, not a second Caddy process); the slug still runs two processes, the application and
`tailscaled`, and 256 MB stays a hypothesis until I5182 measures the whole runtime. It sharpened
three rules the edge must keep, which review 1 then widened (grants are additive, so the effective
policy is probed; a signed mesh message is an authentication with replay protection, not an
exemption; the key's second boot and real node removal are I5179):

1. **Trust is set at the edge, never inferred.** The edge strips every client-supplied
   forwarding and auth header (`X-Forwarded-*`, `Forwarded`, `Authorization` after it is
   checked) and sets trusted values itself. The origin never reads trust from `X-Forwarded-For`
   or from a loopback source — the exact footgun I5155 names with
   `MAJORDOMUS_HTTP_BEHIND_PROXY`: a forwarded request must not count as loopback-trusted.
2. **The edge is granted only proton's required port.** A Tailscale ACL grant (not plain tailnet
   membership) limits the `tag:edge` node to the origin service port(s) it proxies, and no more;
   DERP is a relay that can see metadata and affect availability, so the route list is the
   allow-list and relay fallback is planned for, not assumed.
3. **The auth key is ephemeral, tagged and narrowly scoped.** `TS_AUTHKEY` is a protected,
   ephemeral, pre-authorized key bound to `tag:edge` with the smallest grant; never a reusable,
   broadly privileged key sitting in the slug's environment.

## The gate, restated

The 2026-12-12 record is binding: the public edge does not carry traffic until it can prove it
authenticates. A closed issue is not evidence of the deployed state, so exposure moves through a
lifecycle (I5181): **dark** (artifact and local proof), **candidate** (the same artifact on the real
ingress, limited verification traffic), **verified** (positive and negative evidence for the
target configuration), **published** (the allowed scope), **withdrawn** (pulled when an
assumption breaks). Each claim carries commit, artifact digest, effective configuration, policy
revision, origin identity, environment, time, command and result; a `401` alone does not prove
nothing was forwarded, and a stub origin does not prove the integration.
{% endraw %}
