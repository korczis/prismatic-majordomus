+++
title = "The public edge and the home origin"
description = "the public edge fronting the home origin (ADR 0257): how Gigalixir becomes an authenticating edge on the tailnet and proton the origin it forwards to over WireGuard, the `edge:` declaration and what the generator renders, the five functions and which are staged, the hardening rules and the gate lifecycle, bring-up and rollback, and what review 1 narrowed the first release to"
weight = 67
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
  subgraph Home["Home (the one origin, behind NAT)"]
    proton["proton 100.111.146.102&lt;br/&gt;majordomus serve, the origin&lt;br/&gt;verifies the edge context (I5177)"]
  end
  classDef dark fill:#1f2937,stroke:#374151,color:#e5e7eb;
  class edge,proton dark;
</pre>


The edge serves nothing of its own beyond its health, `/edge/live` and `/edge/ready`; signed
mesh routes are not published in v1. Every real surface — `/mcp`, `/api`, `/ui`, `/cockpit` — lives on the origin and is
reached only after the edge has authenticated the caller.

## What ships, and what is considered and deferred

The first release is an authenticated HTTP ingress to **one** origin: the edge is the reverse
proxy, the tunnel is its route, and the declared `edge:` routes (deny by default) choose what is
forwarded. Nothing promises "no 5xx": an origin that is down is an honest `503`, and a lost
mutation answer is `504 unknown_outcome`, never a retry (I5174).

The owner's order also names a balancer, DNS and NAT. ADR 0257 considered them and deferred
each one to its own contract and proof:

<div class="overflow-x-auto" tabindex="0">

| Function | Deferred to |
| --- | --- |
| balancer | reads proven interchangeable only; never a mutation, never by `/ready` alone (I5174) |
| DNS | a separate contract: proton's dnsmasq inside, one public name outside (split horizon) |
| NAT | a separate contract: a gateway into **selected** inside services, never the whole LAN |

</div>


## How it is declared and generated

Everything the slug runs is rendered from the deployment object
(`.ai/repo/deployments/majordomus.yaml`, its `edge:` block, schema
`share/schemas/majordomus/deployment/deployment.v1.schema.json`); nothing under
`deploy/gigalixir/` is hand-edited (`majordomus generate --check` refuses it). The block declares:

- `id` and `audience` — the edge's identity, signed into every context it mints, and the origin
  identity the contexts are addressed to;
- `stage` — where exposure stands (`dark`, `candidate`, `verified`, `published`, `withdrawn`);
  every stage from `candidate` up needs a passing `evidence:` entry for the current policy
  revision, so a changed route, principal or origin re-opens verification by itself (I5181);
- `backbone` — `tailscale`, its pinned release and the SHA-256 of the amd64 archive, the
  loopback SOCKS5 port, the node's hostname and tags, and the *name* of the variable holding the
  ephemeral auth key (`TS_AUTHKEY`);
- `origin` — the one origin, `host:port` on the tailnet (I5174: no balancing, no retry
  elsewhere);
- `principals` — who the edge authenticates, each by the name of the variable holding its
  bearer; v1 is the owner alone, and `majordomus deploy check` refuses any other;
- `key_env` — the variable holding the edge's ed25519 signing seed;
- `routes` — the exposure policy (I5178): path (exact, or a prefix ending in `/`), methods and
  effect (`read`, `mutation`, `stream`). What no route names is refused at the edge, so a
  capability or surface added to the registry stays private until a route publishes it;
  `visibility: public` on a web surface is presentation and grants nothing here.

Every credential is the name of a variable in the platform config, never a value; a value that
looks like a key where a name belongs is refused. `majordomus generate deployment` renders from
the block:

<div class="overflow-x-auto" tabindex="0">

| File | What it does |
|---|---|
| `deploy/gigalixir/Procfile` | `web: ./edge/start` — the provider runs the edge and nothing else |
| `deploy/gigalixir/bin/compile` | also fetches the pinned Tailscale archive, refuses it unless its SHA-256 is the declared one, and unpacks `tailscale` and `tailscaled` into `.majordomus/tailscale/` |
| `deploy/gigalixir/edge/start` | starts `tailscaled --tun=userspace-networking --socks5-server=127.0.0.1:<port> --state=mem:`, hands the auth key to `tailscale up` through a file only the process can read (removed once used, the variable unset), then `exec serve --edge` |
| `deploy/gigalixir/edge/policy.json` | the runtime policy `serve --edge` reads: the block without backbone and evidence, the SOCKS5 address, and its revision |

</div>


The container image (`Dockerfile`) stays the origin: the edge is a Gigalixir process, and the
origin is what the image runs on a host of the fleet.

## What the edge does with a request

`majordomus serve --edge <policy.json>` is the same executable with no repository: its policy
file and its environment are all it reads, and a missing or weak credential (a bearer under 32
bytes, a seed that is not 64 hex) stops the start. Each request goes through, in this order:

1. `GET /edge/live` and `GET /edge/ready` are answered by the edge itself (role `edge`, its id,
   stage, revision, version and commit; `ready` is `503` when withdrawn). They carry no data of
   the origin, and sit under a prefix of their own so that the origin's `/api/v1/ready` stays
   reachable through a route that publishes it.
2. The bearer: `Authorization: Bearer <token>`, compared in constant time against every
   principal's. None, a wrong one or another scheme is `401` with `WWW-Authenticate`; the
   caller learns nothing else, not even whether the path exists.
3. The stage: a withdrawn edge refuses everything (`503 withdrawn`).
4. The path grammar: printable ASCII, no fragment, no backslash, no dot or empty segment, and a
   percent escape that decodes to a delimiter, a dot, a control or a non-ASCII byte is refused
   (`400 invalid_target`), so `/api/%2e%2e/mcp` cannot reach what `/mcp` does not.
5. The routes: an unpublished path is `404 not_exposed`, a published path with another method
   `405`.
6. The body, up to 1 MiB (`413` above it).
7. The context: `X-Majordomus-Edge-Context: v1.<hex json>.<hex ed25519 signature>`, the
   signature over the domain tag `majordomus-edge-context/v1\n` and the JSON. It names the edge,
   the audience, the principal, the method, the exact target (normalised by the router's own
   parser, so the origin rebuilds the same string), the body's SHA-256, the request id (also the
   nonce), and when it was issued and expires (30 s by default).
8. The headers: `Authorization`, `Cookie`, `Forwarded`, `X-Forwarded-*`, `X-Real-IP`,
   `X-Request-Id`, every `X-Majordomus-*` and the hop-by-hop headers are never forwarded; the edge
   writes `X-Forwarded-For` (the address its socket saw), `X-Request-Id` and the context. `Host`
   and `Origin` pass unchanged, so the origin's own-origin check on its live channel judges what
   the browser sent.
9. One dial, through the SOCKS5 port when the policy names one, and one send. **Nothing is ever
   retried**:
   - the origin could not be reached: `503 origin_unavailable` — nothing was sent;
   - sent, and the answer lost, for a read: `502 origin_failed`;
   - sent, and the answer lost, for a mutation: `504 unknown_outcome` with the request id — it
     may have run; the client looks it up, or asks again under its idempotency key, which
     `executions.start` deduplicates.

Every answer carries `X-Request-Id`; it is the key the origin's journal holds the request under.

## The origin's half (I5177)

The origin is an ordinary `majordomus serve` started with `MAJORDOMUS_EDGE_TRUST=<file>`
(schema `majordomus/edge-trust/v1`): the audience it answers to, each trusted edge by id and
public key, the capabilities each principal is granted through an edge, the journal it writes,
and the clock skew it allows. A trust file it cannot read stops the start. With it, before any
surface sees a request:

- a request with a context is admitted only when the signature is a trusted edge's, the
  audience is this origin, it was issued after this process started (a context minted before a
  restart is refused, so the replay set needs no persistence), it is valid now within the skew
  and its validity is at most 5 minutes, it covers exactly this method, target, body and request
  id, the request id was never seen, and **every capability the request reaches is granted to its
  principal**;
- what a request reaches is derived by the router, from the request, the same way for every
  entry: the route's capability for REST, the tool's or resource's capability for MCP
  `tools/call` and `resources/read` (`mcp:<method>` for the protocol's own methods), and for
  `executions.start` — over REST or MCP — the capability it would start as well. An MCP batch is
  refused; an unknown inner capability is `unknown:<name>` and so never granted;
- an admitted request is answered as this machine's own caller, bounded by the grant; the edge's
  key alone reaches nothing the grant does not name;
- a request without a context that arrives on loopback with a proxy header is judged as a caller
  on another host: a proxy on this machine never lends its callers this machine's authority.

The journal is JSON Lines: `received` (request id, edge, principal, method, path, forwarded-for,
targets) before dispatch, `answered` (status) after, `refused` (status, reason) instead. A request
id the journal does not hold never reached the origin; one received without an answer is the
outcome the edge called `unknown_outcome`. That is what proves an unauthorized request did
nothing — the origin's journal and its execution store, not the edge's `401`
(`apps/majordomus-cli/tests/edge.rs`).

v1 serves the owner only, and says so: one principal, `owner`, in the deployment object, and
grants named one by one in the trust file. The credentials an MCP client presents follow ADR
0256 (I5159, PR #3625) once it lands; until then the edge is the resource server's gate and the
origin is the authority.

## Bring-up (only after the gate is green)

The build **ships dark**: the app stays at 0 replicas and the edge is inert. Do **not** run
these steps until I5155 is on master, deployed and verified from another host, and a new seed and
trusted key are set.

1. Mint an ephemeral, pre-authorized, `tag:edge` Tailscale auth key; put it in the platform
   config as `TS_AUTHKEY` (never in the repository). Store the long-lived minting credential in
   the Keychain, not in a file.
2. Generate the edge's signing seed and the owner's bearer (each from a CSPRNG, the bearer at
   least 32 bytes) into the Keychain; put them in the platform config as `MAJORDOMUS_EDGE_KEY`
   and `MAJORDOMUS_EDGE_OWNER_TOKEN`, and the seed's public key into proton's trust file
   (`MAJORDOMUS_EDGE_TRUST`, with the owner's grants) before the origin is restarted.
3. Approve the `tag:edge` node and its routes in the Tailscale admin.
4. `gigalixir ps:scale --replicas 1` for `prismatic-majordomus`.
5. Verify **from another host** (not loopback, not the tailnet): the public URL answers only
   with a valid token; an anonymous call to `/mcp`, `/api`, `/ui`, `/cockpit` gets 401; an
   authenticated call reaches proton and returns proton's `version`/`commit`.

## Rollback

`gigalixir ps:scale --replicas 0` returns the public box to dark; the origin stays
reachable over the tailnet for every owner-operated client. Tailscale Funnel on proton is **not**
a fallback: it is a second public entry that bypasses the edge, so it stays off unless it
enforces the same origin-side authorization (I5175). The edge holds no state, so scaling it to
zero loses nothing.

## Hardening (advisor-reviewed)

Reviewed on 2026-12-13 against an independent model (reasoning assessment
`assessment-20261213T015313956Z`; the API advisors were down and are recorded as such, codex
answered). The review confirmed the backbone (userspace `tailscaled --tun=userspace-networking`
+ SOCKS5 is Tailscale's supported no-TUN mode) and the edge as the same binary (`serve --edge`,
not a second Caddy process); the slug still runs two processes, the application and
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

## Threat model (I5175)

<div class="overflow-x-auto" tabindex="0">

| Who | What they hold | What they reach |
|---|---|---|
| Anyone on the internet | the public hostname | the edge's `/edge/live` and `/edge/ready`; every other request is `401` before a byte goes to the origin |
| A caller with a stolen bearer | the owner's token | the published routes, each capped by the origin's grant; revoked by rotating `MAJORDOMUS_EDGE_OWNER_TOKEN` |
| A captured edge (the dyno, its config) | the bearer, the signing seed, the auth key | what the grant names for the principals the edge may sign for, on the one origin, through the one ACL-granted port; not the LAN, not the other fleet hosts, not a capability outside the grant. Contain it by removing the edge's key from the origin's trust file (the next request is refused) and the node from the tailnet |
| A tailnet member that is not the edge | tailnet reachability of the origin's port | the origin as a caller on another host (reads, no mutation), never the edge's authority: a context needs the edge's key |
| A process on the origin's host | loopback | a forged context is refused like any other; a proxy header from loopback demotes the caller to another host |
| A replayer | a captured request on the wire inside the tailnet | nothing: the request id is single-use, the context expires, and a restart refuses every context minted before it |

</div>


A second public entry bypasses all of this, so Tailscale Funnel on proton stays off unless it
enforces the same origin-side authorization. Tailscale grants are additive: the effective
`tag:edge` policy is proved with negative probes from the edge (another port, another host), not
read from the ACL file. A signed mesh message is another authentication with replay protection,
never an exemption from the grant.

## Identity across restarts (I5179)

The tailnet node keeps its state in memory (`--state=mem:`), so every boot is a new node that
joins with `TS_AUTHKEY`: the key must be **reusable, ephemeral, pre-authorized and tagged** —
a single-use key is spent by the first boot and the second boot fails to join (it exits, and the
dyno restarts into the same failure, which is the outage window to plan for). Ephemeral nodes are
removed by the coordination server when they go offline, so overlapping replicas during a deploy
are two nodes with the same tag and different addresses, and the ACL addresses the tag, not the
node. The edge's own identity is the signing seed in `MAJORDOMUS_EDGE_KEY`, stable across boots
and replicas; re-issuing it is a new public key in the origin's trust file and a new seed in the
platform config, in that order. The origin's identity is its audience and its tailnet name; the
origin's restart refuses every in-flight context (issued before it started), and the edge
answers them `502`/`504` without retrying.

## Real clients (I5180)

TLS ends at the Gigalixir router; the slug speaks HTTP on `$PORT`. MCP over HTTP passes through
unchanged — `Mcp-Session-Id` both ways, one JSON-RPC message per request (a batch is refused at
the origin). Server-sent events on a `stream` route are relayed chunk by chunk as they arrive,
and the WebSocket live channel is upgraded through the edge with the origin's `101` and accept
value; the origin keeps its own-origin check. v1 relays the live channel from the origin to the
client only — it carries the server's frames, which is what the protocol sends; a client frame
is not forwarded, and the connection ends when either side closes. A client's cancellation of a
plain request closes the edge's socket and the origin sees the request answered into a closed
connection; cancelling an execution is `executions.cancel`, a route of its own. At most 64
requests are forwarded at once; past that the edge answers `503 busy` rather than queue. A
browser login never puts a token in a URL.

## Lifecycle and evidence (I5181)

`stage` in the deployment object is the lifecycle, and `majordomus deploy check` holds it: a
stage from `candidate` up must carry an `evidence:` entry with `result: pass` whose
`policy_revision` is the current revision (the SHA-256 of the revised policy body: identity,
audience, origin, dial path, principals, key and routes — not the stage), with the commit, the
artifact digest, the origin, the environment, the time and the command that produced it. The
local proof for `dark` is the end-to-end suite: a real edge in front of a real origin, driven
over HTTP, MCP and the WebSocket, with the unauthorized cases proven at the origin's journal and
execution store and an outage mid-mutation proven not to double it.

## Measured (I5182)

`.ai/repo/benchmarks/edge/` holds the recorded runs: the latency distribution (p50, p95, p99,
max) and throughput of the same read asked of the origin directly and through the edge, with the
resident memory and CPU time of both processes, produced by
`EDGE_BENCH_OUT=<file> cargo test --test edge -- --ignored`. The first runs are on one host over
loopback, so they measure the edge's own cost (authentication, signing, journal, one extra
connection) and not the tailnet hop; the hop and the Gigalixir tier are measured at `candidate`.
{% endraw %}
