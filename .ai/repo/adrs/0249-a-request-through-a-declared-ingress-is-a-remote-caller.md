---
schema: adr/v1
id: adr-0249
kind: adr
title: A request through a declared ingress is a remote caller
status: proposed
date: 2026-12-05
tags:
  - security
  - http
  - mcp
  - deployment
  - mesh-runtime
provenance:
  origin: authored
  derived_from:
    - issue:I3196
    - file:.ai/repo/adrs/0126-a-caller-beyond-loopback-reads-and-changes-nothing-it-cannot-authenticate.md
    - file:.ai/repo/adrs/0204-the-hub-is-reached-privately-over-the-tailnet-first-a-public-ing.md
    - file:.ai/repo/project/critiques/the-mesh-is-operated-from-any-device.yaml
related:
  - file:.ai/repo/adrs/0126-a-caller-beyond-loopback-reads-and-changes-nothing-it-cannot-authenticate.md
  - file:.ai/repo/adrs/0204-the-hub-is-reached-privately-over-the-tailnet-first-a-public-ing.md
  - file:.ai/repo/project/issues/I3196.yaml
  - file:apps/majordomus-cli/src/deploy/ingress.rs
  - file:apps/majordomus-cli/src/http/ingress.rs
  - test:apps/majordomus-cli/tests/remote_callers.rs
  - test:test/cases/1086_a_remote_caller_cannot_write.sh
---

# 249. A request through a declared ingress is a remote caller

## Context

ADR 0126 judges a caller by the address its request came from: loopback is this machine and
may change the repository; any other address reads, and runs nothing but a capability whose
input is a signed message. The judgement is asked in one place,
`ExecutionPolicy::admits_remote`, by the HTTP router for every route and by the MCP endpoint
for every message.

ADR 0204 puts the hub behind an ingress: `tailscale serve` on the tailnet first, then a
Cloudflare Tunnel with Access in front of the same origin. Both proxies run on the hub's own
machine and connect to the origin from `127.0.0.1`. Judged by its peer address alone, every
caller they carry — a phone on the tailnet, a browser behind Access — would be this machine,
and could reach `executions.start`, `plan.transition` and the mesh writers whose events the
node signs with its own key: the signing oracle ADR 0126 closed. The critique of the plan that
serves `the-mesh-is-operated-from-any-device` found this (finding
`a-proxied-caller-is-judged-loopback`) and required this amendment before any ingress target
(I3195) lands.

Headers do not settle it. A proxy adds `X-Forwarded-For` or `Cf-Connecting-Ip` when it is
configured to, a caller on another host can send the same headers, and a judgement that
trusts their presence or absence fails open the day a proxy is configured differently.

## Decision

1. **An ingress is a declared fact of the deployment.** `deployment/v1` gains
   `listen.ingress`: for each ingress its name, its provider (`tailscale_serve`,
   `cloudflare_tunnel`), its external URL (`https://`, a host, nothing after it), its
   visibility (`tailnet`, `public`), what the edge proves (`auth`: `none`,
   `tailnet_identity`, `cloudflare_access`) and `origin_port`, the loopback port its proxy
   connects to. No host name of any deployment is written in source.
2. **The door decides, not a header.** `origin_port` differs from `listen.port`. A server
   started from the deployment binds `127.0.0.1:<origin_port>` beside its listen address, and
   every request accepted there is stamped with the ingress. Such a request is a remote
   caller in the sense of ADR 0126 although its peer address is loopback, with the proxy's
   forwarded headers or without them: a proxy cannot forget to make its callers remote.
   Every transport that asks ADR 0126's question asks it of the same `Request::is_remote`,
   so the HTTP router, the live channel, the pages local to this machine and every MCP
   message follow without a second list.
3. **A loopback request that carries a forwarded header is remote too.** A proxy pointed at
   the listen port instead of its door says what it is by the headers it adds
   (`Forwarded`, `Via`, `X-Forwarded-*`, `X-Real-IP`, `Cf-Connecting-Ip`,
   `Cf-Access-Jwt-Assertion`, `True-Client-Ip`, `Tailscale-User-*`). Those headers can make
   a request remote and never make one local. This holds on every server, with an ingress
   declared or not.
4. **Forwarded host and scheme are honoured from the declared proxy only.** On an ingress door
   `Host` must be the external URL's, or this machine's loopback when the proxy rewrote it and
   forwards the external host; `X-Forwarded-Host`, when present, must be the external URL's
   too, and never stands in for a foreign `Host`; a forwarded scheme must be `https`. Anything
   else is refused `forbidden` before any surface answers, reads included. A state-changing request from a browser is accepted only
   from the external URL's origin, so the `Origin` check stays on behind the proxy. On the
   listen address forwarded headers decide no host, no scheme and no origin.
5. **No edge identity authenticates a write.** `auth` says what the edge proves, and the
   origin admits nothing on it: a request through any ingress is an unauthenticated remote
   caller, which reads and runs the signed mesh routes and nothing else. Which identity may
   let a remote caller write — the web sign-in session, an identity asserted by a declared
   ingress, or a device key — and how a mesh event names its human author apart from the
   relaying node is decided by the ADR I3192 owes, not here.

## Consequences

- The tailnet and the tunnel can be put in front of the hub without reopening the signing
  oracle.
- A server with no ingress declared changes in one way: a loopback request that carries a
  forwarded header was local and is now remote. A local reverse proxy that adds such a header
  and was used to write stops writing.
- A local caller on the hub keeps writing through the listen port. A raw TCP proxy, or one that
  rewrites `Host` to loopback and adds no forwarded header, pointed at that port cannot be told
  from a local caller, and its callers have this machine's rights. Nothing in the server closes
  that; pointing the proxy at the door does. `serve --deployment` refuses to start from an
  object whose ingress is incoherent, an `origin_port` equal to `listen.port` included.
- Only `serve --deployment` binds a door. The hub `majordomus mesh hub install` writes runs
  `serve --host 0.0.0.0 --port <port>` with no deployment, so the installed hub cannot have one
  yet; putting an ingress in front of it needs that first (I3195).
- `deploy.list` and `deploy.get` carry the ingress on the CLI, the REST API and MCP, and
  `/ui/deployments` draws it from the same answer.
- A public ingress with `auth: none` and a public `tailscale_serve` (Funnel) are refused by
  the object, as ADR 0204 rejects an anonymous public Cockpit and Funnel by default.
- `tests/remote_callers.rs` sends writes through a real loopback relay to the door and to
  the listen port; case 1086 does the same against the executable started from a deployment
  that declares an ingress.

## Alternatives rejected

- **Judge by forwarded headers on the one listener.** Fails open: a proxy configured to send
  none, or to rewrite `Host` to `127.0.0.1`, makes every caller it carries this machine.
- **Trust a list of proxy addresses.** Both proxies connect from `127.0.0.1`, the address
  every local caller has; the list would name loopback and decide nothing.
- **Treat every loopback request as remote once an ingress is declared.** Takes the right to
  write away from the hub's own operator for no gain the door does not already give.
- **Admit the edge's identity now.** The identity question is ADR 0126's open next step and
  I3192's to decide; admitting it here would decide it by accident.
