+++
title = "STUN"
description = "Session Traversal Utilities for NAT: the query a host makes to a helper on the public internet to learn the public address and port its own NAT assigned it — the first fact any traversal needs — and how a host infers its NAT's mapping and filtering behaviour from the answers."
template = "page.html"
[extra]
lang = "en"
tags = ["STUN", "NAT", "reflexive-address", "traversal", "RFC-5389"]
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

## What a host cannot know about itself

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
   where the query itself must be confidential or authenticated.

**Worked example (illustrative).** A host's socket is bound to the private tuple
`192.168.1.20:51012`. It sends a Binding request to a STUN server at `203.0.113.9:3478`. The
router rewrites the source to `198.51.100.7:40231` on the way out. The server sees that source,
XORs it with the magic cookie, and returns it. The host un-XORs the attribute and learns:

> server-reflexive address = `198.51.100.7:40231`

It now has a candidate the rest of the world could, in principle, reach — provided the NAT's
filtering lets the return traffic in, which is a separate property discussed next.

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


## Its role in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), neither the home
origin (*proton*) nor the exposed slug has a standing public address the other can dial. STUN is
the first fact each node contributes to the overlay's coordination: it is how a node discovers the
server-reflexive candidate it can advertise. Everything else in [NAT traversal](@/academy/glossary/nat-traversal.md)
— hole punching to open the mapping, [ICE](@/academy/glossary/ice.md) to choose among the
candidates — depends on this one measurement having been taken first. STUN does not decide the
path; it supplies the raw material from which a path is chosen.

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
[Dijkstra vs A* comparison](https://korczis.github.io/algoglyph/#/p/pathfinding-compare), where a
priority-ordered search settles on the best available path through a small graph.

## Use it live

The edge and its overlay are coordinated by the Majordomus control plane, whose capabilities are
reachable as tools and as HTTP. The MCP tools are documented at [the MCP surface](@/docs/mcp.md)
and the registry at [the capability registry](@/docs/api-capabilities.md); the machine-readable
contract is the [OpenAPI document](/openapi.json); and the running delivery for a person is at
[/ui/](/ui/).

## Related work and references

- RFC 5389 — *Session Traversal Utilities for NAT (STUN)*.
- RFC 5780 — *NAT Behavior Discovery Using STUN*.
- RFC 8489 — *Session Traversal Utilities for NAT (STUN)* (the revision that obsoletes 5389).
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*.

See also [NAT traversal](@/academy/glossary/nat-traversal.md), which STUN opens;
[ICE](@/academy/glossary/ice.md), which consumes STUN's candidates;
[hole punching](@/academy/glossary/hole-punching.md), which opens the mapping STUN measured; and
the paper [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
