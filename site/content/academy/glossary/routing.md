+++
title = "Routing and routes"
description = "How a request's host and path select which backend serves it — a decision bound to a service identity rather than to an IP address — contrasted with the address-based routing of IP and the cryptographic routing WireGuard does by public key."
template = "page.html"
[extra]
lang = "en"
tags = ["routing", "routes", "reverse-proxy", "service-identity", "cryptokey-routing"]
related = ["academy/glossary/userspace-networking/", "academy/glossary/split-horizon-dns/", "academy/glossary/header-hygiene/"]
[extra.translations]
cs = "academy/glossary/smerovani/"
+++
{% raw %}
## Perex

**A route** is a rule that maps an incoming request to the backend that should serve it, and
**routing** is the act of evaluating those rules. In the edge design the interesting routing is not
the network's — not "which wire does this packet take" — but the proxy's: *which origin, which
service, which path* a request belongs to, decided from its **host** and **path** and bound to a
**service identity** rather than to an address. That binding is the whole point. An address can be
reassigned, spoofed or reused; a service identity is a stable name the authorisation decision can
also refer to, so routing and authorising a request are two readings of the same identity rather
than two unrelated lookups.

## How it works

Three layers all call their work "routing", and conflating them produces the muddled claims the
paper warns against:

- **IP routing** moves a packet toward an address by longest-prefix match in a routing table. It
  knows nothing about services; it knows subnets and next hops.
- **Cryptokey routing** is [WireGuard](@/academy/glossary/wireguard.md)'s rule that an overlay IP is
  bound to a peer's **public key**: a packet for `100.64.0.12` is encrypted to the key that owns that
  address, and a packet arriving decrypts under that key or is dropped. Identity, not address, is the
  deciding fact — the address is just an index into the key table.
- **Request routing** is what the edge's reverse proxy does: it reads the request's host and path and
  picks the backend. In v1 there is one origin, so the table is small, but the *shape* is what
  matters — a route names a service, and the service names an overlay identity the proxy dials.

The design deliberately keeps request routing bound to identity so that the same identity drives the
[authorisation](@/academy/glossary/deny-by-default.md) and the dial. A route that resolved to a bare IP
would re-introduce exactly the address-trust the overlay exists to remove.

## Node identity, the published route table, and AllowedIPs as the routing + ACL point

This is the deepening: *why* the stable unit of routing on the overlay is an identity, and where that
identity is enforced.

**A node is its key, not its address.** Every node on the overlay is named by a public key, and its
overlay IP (`100.64.0.0/10`-range) is merely the current index that key answers to. The address can
change — a node can move networks, get a new endpoint, even be re-homed — and nothing that refers to
it by *identity* has to move. This is why identity, not address, is the stable unit: the facts you
want to be durable (who may reach whom, which service lives where) are written against keys, and the
address is derived.

**The control plane publishes the route table; nodes do not invent it.** Each node learns, from the
coordination plane, the map of which overlay IP belongs to which peer key and which routes each peer
advertises. A node does not discover peers by scanning or trust an address it merely saw on the wire;
it uses the published map. That central, signed map is what makes the overlay *enumerable* — every
path is a published fact, not an emergent one.

**Advertised routes take effect only on approval.** A node may *advertise* that it carries a subnet or
acts as an exit; the route is inert until the control plane **approves** it. Advertising is a request;
approval is the decision — the same posture as [deny-by-default](@/academy/glossary/deny-by-default.md).
This keeps a node from inserting itself into paths it was never granted.

**`AllowedIPs` is the single point where routing and access control meet.** In WireGuard, each peer
entry carries an `AllowedIPs` list, and it does **two** jobs at once: *outbound*, it decides which
destination addresses are encrypted to that peer's key (the routing decision); *inbound*, it decides
which source addresses are accepted as legitimately coming from that peer (the access-control
decision). A packet whose inner source address is not in the sending peer's `AllowedIPs` is dropped.
Because the same list governs both directions, routing and a basic ACL are not two systems that can
drift apart — they are one list, read twice. That is the mechanism behind "routing and authorising
are two readings of the same identity".

## A worked example

The edge holds this route table, published by the control plane:

> `Host: app.example` + path `/ui/*`  → service `majordomus-ui`  → overlay identity `homeserver` → dial `100.64.0.12:443`
> `Host: app.example` + path `/mcp`    → service `majordomus-mcp` → overlay identity `homeserver` → dial `100.64.0.12:443`
> anything else                         → `404`, before any dial

A request `GET https://app.example/ui/sessions` matches the first rule, resolves to the service
`majordomus-ui`, whose identity is `homeserver`, and is dialed over the overlay to `100.64.0.12:443`. The
address appears only at the last step and only as the current endpoint of a named identity; change
where `homeserver` lives and the first three columns do not move. On the wire, the packet to
`100.64.0.12` is encrypted to `homeserver`'s key because `100.64.0.12` is in `homeserver`'s `AllowedIPs`, and
the reply is accepted only because its source is in that same list — the route and the ACL are the
one decision.

## A diagram

<pre class="mermaid">
flowchart LR
  REQ["request&lt;br/&gt;Host + path"]
  subgraph RT["Route table (edge proxy)"]
    direction TB
    R1["/ui/* → majordomus-ui"]
    R2["/mcp → majordomus-mcp"]
    R3["else → 404"]
  end
  SVC["service identity&lt;br/&gt;homeserver (public key)"]
  DIAL(["dial over overlay&lt;br/&gt;AllowedIPs ∋ 100.64.0.12:443"])
  REQ --&gt; RT
  R1 --&gt; SVC
  R2 --&gt; SVC
  SVC --&gt; DIAL
</pre>

<p class="fig-cap text-sm text-body-subtle">Host and path select a service, the service names a
key-identity, and only the last step is an address — and that address is an entry in the peer's
<code>AllowedIPs</code>, where routing and the inbound ACL are one decision.</p>

## Its place in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the edge's one delivered
function is an authenticated ingress: terminate the client, authorise it, and forward it to the
origin. Routing is the "forward it to the origin" half, and binding it to identity is what keeps the
forward honest — the proxy dials a named service over the overlay, never a raw address a client could
influence. It sits beside [header hygiene](@/academy/glossary/header-hygiene.md) (what the proxy may
pass on), [split-horizon DNS](@/academy/glossary/split-horizon-dns.md) (how a name resolves differently
inside and out), [userspace networking](@/academy/glossary/userspace-networking.md) (which performs the
per-process dial a route resolves to), and the [reverse proxy](@/academy/glossary/reverse-proxy.md)
that carries it. The longest-prefix and priority matching that a route table performs is the same
layered, ordered selection explored interactively at
[algoglyph](https://korczis.github.io/algoglyph/#/graph).

## Use it live

The services the edge routes to are the Majordomus surfaces themselves: the MCP tools at
[the MCP surface](@/docs/mcp.md), the [capability registry](@/docs/api-capabilities.md), the
[OpenAPI document](/openapi.json) that enumerates every routable operation, and the running delivery
at [`/ui/`](@/docs/ui.md). The published route map is a node/edge graph — identities and the addresses each
carries — you can lay out and explore in the
[algoglyph graph workbench](https://korczis.github.io/algoglyph/#/graph).

## How it is measured — tests and benchmarks

Routing is checked by *tracing resolution*: for a given request, which rule matched, which service it
named, which identity that service resolved to, and which endpoint was dialed. The decisive test is a
**negative probe** — a request that matches no route must `404` at the edge and reach no origin,
verified by probe rather than assumed from the absence of a rule. In the supervised design the route
table and its test matrix are *generated from the policy*, and a `generate --check` step refuses a
drifted projection, so the routes that are tested are the routes that are served. Per-rule match
latency and resolution-trace timings under load are *deferred* — not yet recorded.

## Related work and references

- RFC 7230 — *HTTP/1.1 Message Syntax and Routing*, on host- and path-based request routing.
- WireGuard — *Next Generation Kernel Network Tunnel* (Donenfeld), §2, on cryptokey routing and
  `AllowedIPs`.
- RFC 4271 — *A Border Gateway Protocol (BGP-4)*, for the address-based routing this design does not
  do.

See also the [reverse proxy](@/academy/glossary/reverse-proxy.md) that evaluates routes;
[userspace networking](@/academy/glossary/userspace-networking.md), which performs the dial a route
resolves to; and [WireGuard](@/academy/glossary/wireguard.md), whose cryptokey routing binds an
overlay address to a key.
{% endraw %}
