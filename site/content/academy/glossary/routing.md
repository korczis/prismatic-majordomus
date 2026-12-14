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

## Routing by identity, not by address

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

**Worked example (illustrative).** The edge holds this route table:

> `Host: app.example` + path `/ui/*`  → service `majordomus-ui`  → overlay identity `proton` → dial `100.64.0.12:443`
> `Host: app.example` + path `/mcp`    → service `majordomus-mcp` → overlay identity `proton` → dial `100.64.0.12:443`
> anything else                         → `404`, before any dial

A request `GET https://app.example/ui/sessions` matches the first rule, resolves to the service
`majordomus-ui`, whose identity is `proton`, and is dialed over the overlay to `100.64.0.12:443`. The
address appears only at the last step and only as the current endpoint of a named identity; change
where `proton` lives and the first three columns do not move.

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
  SVC["service identity&lt;br/&gt;proton"]
  DIAL(["dial over overlay&lt;br/&gt;100.64.0.12:443"])
  REQ --&gt; RT
  R1 --&gt; SVC
  R2 --&gt; SVC
  SVC --&gt; DIAL
</pre>


## How it is recognised and analysed

Routing is recognised by *tracing resolution*: given a request, which rule matched, which service it
named, which identity that service resolved to, and which endpoint was dialed. A supervised system
exposes this so an operator can confirm that a path resolves where policy says it should — and,
crucially, that a path policy forbids resolves to a refusal *before* any dial. The useful check is a
negative one: a request that matches no route must `404` at the edge and reach no origin, verified by
probe rather than assumed from the absence of a rule. Reading the resolution trace is also how a
latency question is localised — a slow response is attributed to the dial, the origin, or the match
itself. This is inspection of one's own routing table, not an attack technique.

## Its role in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the edge's one delivered
function is an authenticated ingress: terminate the client, authorise it, and forward it to the
origin. Routing is the "forward it to the origin" half, and binding it to identity is what keeps the
forward honest — the proxy dials a named service over the overlay, never a raw address a client could
influence. It sits beside [header hygiene](@/academy/glossary/header-hygiene.md) (what the proxy may
pass on), [split-horizon DNS](@/academy/glossary/split-horizon-dns.md) (how a name resolves differently
inside and out), and the [reverse proxy](@/academy/glossary/reverse-proxy.md) that carries it. The
longest-prefix and priority matching that a route table performs is the same layered, ordered
selection explored interactively at [algoglyph](https://korczis.github.io/algoglyph/#/graph).

## Use it live

The services the edge routes to are the Majordomus surfaces themselves: the MCP tools at
[the MCP surface](@/docs/mcp.md), the [capability registry](@/docs/api-capabilities.md), the
[OpenAPI document](/openapi.json) that enumerates every routable operation, and the running delivery
at [/ui/](/ui/).

## Related work and references

- RFC 7230 — *HTTP/1.1 Message Syntax and Routing*, on host- and path-based request routing.
- WireGuard — *Next Generation Kernel Network Tunnel* (Donenfeld), §2, on cryptokey routing.
- RFC 4271 — *A Border Gateway Protocol (BGP-4)*, for the address-based routing this design does not
  do.

See also the [reverse proxy](@/academy/glossary/reverse-proxy.md) that evaluates routes;
[userspace networking](@/academy/glossary/userspace-networking.md), which performs the dial a route
resolves to; and [WireGuard](@/academy/glossary/wireguard.md), whose cryptokey routing binds an
overlay address to a key.
{% endraw %}
