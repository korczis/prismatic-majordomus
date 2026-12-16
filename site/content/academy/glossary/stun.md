+++
title = "STUN"
description = "Session Traversal Utilities for NAT: the query a host makes to a helper on the public internet to learn the public address and port its own NAT assigned it — the first fact any traversal needs — and how a host infers its NAT's mapping and filtering behaviour, keeps the mapping alive, and reaches a STUN server even when UDP is blocked."
template = "page.html"
[extra]
lang = "en"
tags = ["STUN", "NAT", "reflexive-address", "traversal", "RFC-5389", "RFC-5780", "keepalive", "STUN-over-TLS"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/nat-traversal/", "academy/glossary/ice/", "academy/glossary/hole-punching/"]
[extra.translations]
cs = "academy/glossary/co-je-stun/"
+++
{% raw %}
## Perex

**STUN** (Session Traversal Utilities for NAT) is the small request a host sends to a helper on
the public internet to discover the public address and port that its own network address
translator assigned to a given local socket. A machine behind NAT cannot learn this fact by
introspection — the mapping exists only inside the router — so STUN is the *first move* of every
traversal: without the reflexive address a peer has nothing to offer a coordinator, and no direct
path can even be proposed. In the edge design it is what lets the home origin and the exposed slug
each describe themselves to the overlay's coordination before any packet of real traffic flows.
Beyond that one query, STUN is also a small *framework* — reused by TURN and by [ICE](@/academy/glossary/ice.md)
connectivity checks — that a host can drive to infer its NAT's behaviour, keep a mapping alive, and
survive a firewall that blocks plain UDP.

## How it works — what a host cannot know about itself

A host behind NAT is configured with a private address — `10.x`, `172.16–31.x` or `192.168.x`,
addresses that are not routable on the public internet. When it sends a packet outward, the router
rewrites the source `address:port` to one drawn from its own public address and remembers the
translation so it can reverse it for the reply. The crucial asymmetry is that **the host is never
told the public `address:port` the router chose.** From inside, the socket still reports the
private tuple; the public mapping is a fact held only by the middlebox. A peer that wants to be
reached therefore faces a bootstrapping problem: it must advertise a reachable address it has no
way of observing. STUN resolves exactly this. The host asks a server that *can* see the translated
source — because the request reached it from the public internet — and the server simply reports
back what it saw. That reported tuple is the host's **server-reflexive address**.

## The mechanism, step by step

STUN is a tiny request/response protocol, usually over UDP, that can also run over TCP or TLS.

1. **Binding request.** The host sends a STUN *Binding request* from the very socket whose mapping
   it wants to learn. This matters: NAT mappings are per-flow, so the reflexive address is only
   valid for the socket that sent the request.
2. **Transaction id.** The request carries a 96-bit random transaction id. The response echoes it,
   so a host can match a reply to the request it issued and reject an unsolicited or spoofed
   datagram that does not carry the id it is waiting on.
3. **XOR-MAPPED-ADDRESS.** The server reports the observed source in the `XOR-MAPPED-ADDRESS`
   attribute. The address and port are not sent in the clear: they are XORed with the protocol's
   fixed *magic cookie* (`0x2112A442`) and, for IPv6, with the transaction id. The reason is
   practical rather than cryptographic — some middleboxes "help" by rewriting any payload that
   looks like an IP address, and XORing the value keeps a naive rewriter from corrupting it in
   flight. The host un-XORs the attribute to recover the tuple.
4. **Transport.** Plain STUN over UDP is enough to learn a reflexive address; STUN over TLS is used
   where the query itself must be confidential or authenticated, or where UDP is blocked.

## Reading the NAT's behaviour

One Binding request yields one reflexive address. By issuing *several* requests — to different
server addresses and different server ports — and comparing the answers, a host can infer how its
NAT behaves, in the vocabulary RFC 5780 defines:

- **Mapping behaviour** — does the router reuse the same external `address:port` for packets the
  host sends from one local socket to *different* destinations (*endpoint-independent mapping*), or
  does it allocate a new external port per destination (*address-and-port-dependent mapping*)? If
  two STUN servers report the *same* reflexive port, the mapping is endpoint-independent and a
  direct path is plausible. If they report *different* ports, the NAT is **symmetric**, and the
  port a peer would have to reach is not the port any single STUN query revealed. A symmetric
  mapping is the classic reason a naive direct path cannot be opened at all.
- **Filtering behaviour** — once a mapping exists, which inbound sources is it willing to accept?
  *Endpoint-independent filtering* accepts anyone; *address-dependent* and *address-and-port-
  dependent* filtering accept only sources the host has already sent to. Filtering is what hole
  punching must satisfy, and it is why both peers send outbound first.

This inference is observation, not manipulation: the host is measuring its own environment so that
the connectivity procedure can choose a realistic path.

## Variants and advanced techniques

The single Binding request is the visible tip of a small, reusable protocol. Four extensions of it
matter in practice.

**STUN as a framework (RFC 5389 / RFC 8489).** The *Binding* method is only one STUN method; the
message format — a 20-byte header (type, length, magic cookie, transaction id) followed by
type-length-value attributes — is shared by TURN (`Allocate`, `Refresh`) and by ICE connectivity
checks, which are themselves Binding requests sent *along a candidate pair*. Where a response must be
trusted, STUN carries a credential: the **short-term** mechanism (a per-session password) or the
**long-term** mechanism (a realm and nonce), with a `MESSAGE-INTEGRITY` attribute holding an
HMAC-SHA1 over the message, and an optional `FINGERPRINT` (CRC-32) so a receiver can distinguish a
STUN packet multiplexed on the same port as real media. ICE's connectivity checks rely on exactly
this integrity attribute, which is why a reflexive address learned over anonymous Binding is enough
to *discover* a candidate but not to *authenticate* a check.

**NAT behaviour discovery (RFC 5780).** Plain Binding reveals one mapping; behaviour discovery adds
the attributes needed to probe the NAT deliberately. The server advertises a second address and port
in `OTHER-ADDRESS`, and the client can ask — within policy — for the response to come from a
different address or port via `CHANGE-REQUEST`, reading `MAPPED-ADDRESS`/`RESPONSE-ORIGIN` to
classify mapping and filtering separately. This is the formal procedure behind the "issue several
requests and compare" method above; it replaced the classic cone/symmetric test of the original STUN specification (RFC 3489).

**Keepalives.** A NAT mapping is soft state and expires when idle — UDP mappings often after only
~30 seconds. A connection that must stay reachable therefore sends periodic **STUN Binding
indications** (a request type that expects no reply) as keepalives; ICE recommends roughly a 15-second
interval. The keepalive does nothing but refresh the router's mapping timer, and its absence is a
common, quiet cause of a path that "worked and then stopped".

**STUN over TLS, TCP and port 443.** When a restrictive firewall blocks UDP, or drops traffic to the
default STUN port `3478`, a host can run STUN (and TURN) over TCP, and over **TLS on port 443**,
where it is indistinguishable from ordinary HTTPS to a port-based filter. This is the last-resort
transport that keeps traversal working from hostile networks; it trades the lightness of a UDP query
for reachability, and a relay reached this way is slower but connects.

## A worked example

A host's socket is bound to the private tuple `192.168.1.20:51012`. It sends a Binding request to a
STUN server at `203.0.113.9:3478`. The router rewrites the source to `198.51.100.7:40231` on the way
out. The server sees that source, XORs it with the magic cookie, and returns it. The host un-XORs the
attribute and learns:

> server-reflexive address = `198.51.100.7:40231`

To classify the NAT, the host sends a second Binding request to a *different* server,
`192.0.2.50:3478`. If the reply again reports port `40231`, the mapping is endpoint-independent and a
direct path is plausible. If it reports, say, `40298`, the NAT is symmetric: the port a peer must
reach depends on the destination, and no single query revealed it. The host now has a candidate the
world could in principle reach — provided filtering lets the return traffic in — and a measured
expectation of whether a direct path will open.

## A diagram

<pre class="mermaid">
flowchart LR
  subgraph HOST["Home host — behind NAT"]
    H["host socket&lt;br/&gt;192.168.1.20:51012"]
  end
  subgraph NET["Public internet"]
    S["STUN server&lt;br/&gt;203.0.113.9:3478"]
    CO["Coordinator / ICE&lt;br/&gt;(gathers candidates)"]
  end
  H --&gt;|"1 · Binding request (from the mapped socket)"| S
  S --&gt;|"2 · XOR-MAPPED-ADDRESS = 198.51.100.7:40231"| H
  H --&gt;|"3 · offer server-reflexive candidate"| CO
</pre>


## Its place in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), neither the home
origin (*homeserver*) nor the exposed slug has a standing public address the other can dial. STUN is
the first fact each node contributes to the overlay's coordination: it is how a node discovers the
server-reflexive candidate it can advertise. Everything else in [NAT traversal](@/academy/glossary/nat-traversal.md)
— [hole punching](@/academy/glossary/hole-punching.md) to open the mapping, [ICE](@/academy/glossary/ice.md)
to choose among the candidates — depends on this one measurement having been taken first. STUN does
not decide the path; it supplies the raw material from which a path is chosen.

## How it is recognised and analysed

A node's own diagnostics expose what STUN learned: the reflexive address currently in use, the
inferred mapping and filtering class, and — once connectivity is established — which candidate the
procedure selected and whether it is direct or relayed. For a supervised system the useful analysis
is defensive and about *verification*: the effective reachability between nodes is confirmed with
real negative probes — attempting a path that policy should forbid and recording that it fails —
rather than assumed from the fact that two nodes share an overlay. This is understanding and proof,
not an attack procedure.

The priority-ordered candidate search that [ICE](@/academy/glossary/ice.md) runs over these
reflexive and relayed candidates is, structurally, a best-first / shortest-path selection: each
candidate pair carries a priority, and the first pair that succeeds in priority order is kept. The
same shape of computation can be explored interactively in algoglyph's
[Dijkstra vs A* comparison](https://korczis.github.io/algoglyph/#/p/pathfinding-compare) within the
[graph workbench](https://korczis.github.io/algoglyph/#/graph), where a priority-ordered search
settles on the best available path through a small graph.

## Use it live

The edge and its overlay are coordinated by the Majordomus control plane, whose capabilities are
reachable as tools and as HTTP. The MCP tools are documented at [the MCP surface](@/docs/mcp.md)
and the registry at [the capability registry](@/docs/api-capabilities.md); the machine-readable
contract is the [OpenAPI document](/openapi.json); and the running delivery for a person is at
[`/ui/`](@/docs/ui.md).

## How it is measured — tests and benchmarks

The claims above are measurable with a method rather than asserted. Issue *N* Binding requests from
one socket to *distinct* STUN servers and record whether the reflexive port is stable — a stable port
proves endpoint-independent mapping, a varying one proves symmetric — giving a per-node **NAT-class
measurement**. Time each Binding round trip to report **STUN RTT**, and sweep the keepalive interval
to find the **mapping lifetime** at which a previously open path starts to fail. A reader who wants
the concrete numbers for this deployment should run that harness; the specific RTTs and lifetimes are
*deferred* rather than invented here.

## Related work and references

- RFC 5389 — *Session Traversal Utilities for NAT (STUN)*.
- RFC 8489 — *Session Traversal Utilities for NAT (STUN)* (the revision that obsoletes 5389).
- RFC 5780 — *NAT Behavior Discovery Using STUN*.
- RFC 3489 — *STUN (classic)*, the original cone/symmetric classification test.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, including the keepalive recommendation.
- RFC 8656 — *Traversal Using Relays around NAT (TURN)*, which reuses the STUN message format.

See also [NAT traversal](@/academy/glossary/nat-traversal.md), which STUN opens;
[ICE](@/academy/glossary/ice.md), which consumes STUN's candidates;
[hole punching](@/academy/glossary/hole-punching.md), which opens the mapping STUN measured; and
the paper [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
