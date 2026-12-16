+++
title = "Hole punching"
description = "The coordinated trick two peers behind NAT use to open a direct path: each sends an outbound packet toward the other at the same moment so both routers create a mapping, and the two streams meet in the middle — UDP versus TCP simultaneous open, the timing it needs, port prediction for symmetric NAT, and why some combinations cannot and must fall back to a relay."
template = "page.html"
[extra]
lang = "en"
tags = ["hole-punching", "NAT", "coordinator", "simultaneous-open", "traversal", "TCP-hole-punching", "port-prediction"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/nat-traversal/", "academy/glossary/stun/", "academy/glossary/ice/", "academy/glossary/derp/"]
[extra.translations]
cs = "academy/glossary/probijeni-der/"
+++
{% raw %}
## Perex

**Hole punching** is the coordinated manoeuvre by which two hosts, each behind its own network
address translator, open a *direct* path to one another even though neither can accept an
unsolicited inbound connection. The idea is counter-intuitive: rather than one side dialling the
other, both sides send outbound at the same moment, each router opens a mapping for the traffic it
believes it originated, and the two streams meet in the middle. It is the move that gives the edge
design its direct data-plane path to the home origin — when the networks involved allow it. This
page covers the simultaneous-open mechanism, the difference between the UDP and TCP forms, the
timing the race depends on, the port-prediction tricks for symmetric NATs, and the honest limit:
some combinations cannot be punched and must use a relay.

## How it works — why no one can simply dial in

A NAT keeps state only for connections an inside host starts. When a machine behind the router
sends a packet out, the router rewrites the source to its own public address and port and remembers
the mapping so it can rewrite the reply back. There is no entry for an unsolicited inbound packet,
so a connection opened from the outside arrives at the router with nowhere to go and is dropped.
The asymmetry is the whole problem: *outbound creates reachability, inbound finds none.* Two peers
that are each behind such a router therefore cannot connect by one of them "calling" the other —
there is no standing door on either side for the call to arrive at. The full mechanism is in
[NAT traversal](@/academy/glossary/nat-traversal.md).

## Simultaneous open, step by step

Hole punching turns that asymmetry into a tool. It depends on two facts established first: each
peer has already learned, via a [STUN](@/academy/glossary/stun.md) query, the public address and
port its own NAT assigned it (its *reflexive* endpoint), and a **coordinator** that both peers can
reach — both opened the connection to it outbound, which every NAT permits — has each peer's
reflexive endpoint and can relay a go signal.

1. **Exchange candidates.** Peer A and Peer B each tell the coordinator their reflexive endpoints.
   The coordinator passes A's to B and B's to A.
2. **Fire outbound at the same moment.** On the coordinator's signal, A sends a packet to B's
   reflexive endpoint and B sends a packet to A's reflexive endpoint. Each router, seeing a packet
   leaving for that destination, opens a mapping — exactly as if its own host had started the
   conversation.
3. **The streams cross.** A's packet reaches B's router *after* B's router has opened its mapping
   (and vice versa), so it is delivered rather than dropped. Neither peer "accepted an inbound
   connection"; both initiated outbound, and the two initiations met.

## Variants and advanced techniques

**UDP versus TCP simultaneous open.** UDP hole punching is the simple case: UDP is connectionless,
so a router's mapping is just a source-rewrite entry, and the two outbound datagrams need only cross
after both mappings exist. TCP is harder, because a TCP connection has a *handshake* and the NAT (and
both kernels) must agree on its state. **TCP simultaneous open** is the standardised case where both
ends send a `SYN` at once; a correct stack answers each `SYN` with a `SYN-ACK` and the connection
opens with no listening side. The trouble is that many NATs and some stacks handle simultaneous open
poorly — a router may expect a `SYN-ACK` to follow an *outbound* `SYN` and drop the peer's inbound
`SYN`. Practical TCP hole punching therefore often resends `SYN`s and relies on the sequence of
events rather than the addresses; it succeeds less often than UDP, which is one reason overlays
prefer a UDP data plane and treat TCP as the fallback transport.

**Timing and synchronisation.** Because the two sends race the two mapping-creations, the procedure
is inherently timing-sensitive. The coordinator estimates each peer's round-trip time and issues the
go signal so the outbound packets are in flight at roughly the same moment; the first packets often
arrive a shade too early — before the far mapping exists — and are dropped, so each side *retransmits*
until a packet lands after the far mapping is live. The window is small but forgiving: a few round
trips usually suffice, and the retries, not perfect clock alignment, are what make it work.

**Port prediction for symmetric NAT.** A symmetric NAT allocates a *new* external port per
destination, so the port STUN revealed (used toward the STUN server) is not the port the peer will
present (toward the other peer). When the allocation is *sequential*, a peer can observe two
successive mappings, infer the stride, and predict the next external port — handing the predicted
port to the coordinator so the far side aims correctly. When allocation is *random*, the **birthday
paradox** gives a probabilistic route: each side opens many candidate ports and the other sprays a
matching range, so a collision becomes likely after roughly the square root of the port space rather
than all of it. Both techniques are unreliable, defeated by high-entropy per-connection randomisation,
and treated strictly as a last resort before the relay. They are described here to explain *why* a
few symmetric cases still connect — not as a method to run against a network.

**Why it sometimes cannot be done.** Endpoint-independent mapping on both sides punches cleanly;
symmetric mapping on either side usually does not, and symmetric-on-both almost never does.
Carrier-grade NAT (many subscribers behind one shared public address), deliberately restrictive
firewalls, short mapping lifetimes, and outright-blocked UDP add further failure modes. The honest
summary is analytical: the system must have an answer that is not "it should have worked" — and that
answer is the relay.

## When it cannot be done — the relay

For the NAT combinations that defeat punching, the overlay does not fail — it forwards the (still
encrypted) traffic through a relay both peers can reach. In this design the relay is
[DERP](@/academy/glossary/derp.md), and it is a **co-equal, supported path**, not a degraded one.
The origin is reachable over two paths — direct when the networks allow it, relayed when they do
not — and the system is correct on either. Claiming the direct path as the normal case and the
relay as an exception is exactly the shortcut the paper refuses.

## A worked example

With illustrative endpoints: A's NAT presents `203.0.113.7:51820`, B's NAT presents
`198.51.100.4:51820`. On the coordinator's signal A sends to `198.51.100.4:51820`, opening A's
mapping; B sends to `203.0.113.7:51820`, opening B's. A's first packet reaches B's router before B's
mapping is live and is dropped; both sides retransmit, and within a few round trips a packet from
each arrives after the other's mapping exists, and the path holds. Now suppose NAT A is symmetric and
allocates sequentially: toward the STUN server it used `51820`, so toward B it is predicted to use
`51821`. A tells the coordinator `51821`; if the prediction holds, B aims there and the punch still
succeeds. If NAT A randomises its ports, the prediction fails, the birthday-paradox spray is the only
remaining direct option, and when that too fails the peers settle on the [DERP](@/academy/glossary/derp.md)
relay. The numbers are illustrative — the sequence, not the addresses, is the point.

## A diagram

<pre class="mermaid">
flowchart TB
  Co["Coordinator&lt;br/&gt;(reachable by both, out-of-band)"]
  subgraph NA["NAT A"]
    A["Peer A"]
  end
  subgraph NB["NAT B"]
    B["Peer B"]
  end
  R(("DERP relay&lt;br/&gt;(fallback, reachable by both)"))
  Co --&gt;|"1 · B's reflexive endpoint"| A
  Co --&gt;|"1 · A's reflexive endpoint"| B
  A --&gt;|"2 · outbound → opens mapping A"| NB
  B --&gt;|"2 · outbound → opens mapping B"| NA
  A &lt;--&gt;|"3 · direct path holds (endpoint-independent mapping)"| B
  A -.-&gt;|"3' · symmetric NAT → relayed"| R
  R -.-&gt; B
</pre>


## Its place in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the exposed slug and
the hidden origin (*homeserver*) are two overlay nodes that must reach each other across the internet.
Hole punching is what gives their link a **direct data-plane path** when the home NAT permits it:
no relay hop, lower latency, one fewer party on the path. It is coordinated by the overlay's control
plane (the introduction) and carried by its data plane (the encrypted packets). When the home
network forbids a direct path, the same control plane arranges the relay instead — which is why the
paper draws both and measures neither as "the" path. The reflexive endpoints each peer punches
toward come from [STUN](@/academy/glossary/stun.md); the punch itself is scheduled by
[ICE](@/academy/glossary/ice.md).

## How it is recognised and analysed

Hole punching is observable, which is what makes it auditable rather than magical. A node's own
connection diagnostics report, for each peer, whether the selected path is **direct** (a mapping was
punched) or **relayed**, and through which relay. For a supervised system the useful analysis is
defensive: the *effective* reachability between nodes is checked with real negative probes —
attempting a path the policy should forbid and confirming it fails — rather than inferred from the
fact that two nodes share the overlay. Deciding which crossings are even possible is a
reachability question over a graph of candidate endpoints; the same shape of problem is explored
interactively in algoglyph's [reachability search](https://korczis.github.io/algoglyph/#/p/depth-first-search)
and its [pathfinding comparison](https://korczis.github.io/algoglyph/#/p/pathfinding-compare), within
the [graph workbench](https://korczis.github.io/algoglyph/#/graph), where a best path is chosen among
candidates by cost. The point throughout is to *know and prove* which paths exist — understanding and
verification, never a procedure for forcing a path a policy denies.

## Use it live

The overlay's per-peer direct/relay state and the ACL that governs it are inspectable through the
running Majordomus surfaces: [the MCP surface](@/docs/mcp.md) for an attached client, the
[capability registry](@/docs/api-capabilities.md) and its [OpenAPI document](/openapi.json) for the
JSON API, and the delivery view at [`/ui/`](@/docs/ui.md).

## How it is measured — tests and benchmarks

Whether punching works is measurable with a method, not an assumption. Build a **success-rate matrix
over NAT-type pairs** — direct-punch success by (mapping, filtering) class on each side — which should
read near-total for endpoint-independent × endpoint-independent and near-zero for symmetric ×
symmetric. Alongside it, record the **number of retransmits to the first crossing**, the **time to a
direct path**, and the **fraction of sessions forced to the relay**. Concrete rates for this
deployment are *deferred* until the matrix is measured across real NAT pairs; the method is the claim,
not an invented percentage.

## Related work and references

- B. Ford, P. Srisuresh, D. Kegel, *Peer-to-Peer Communication Across Network Address Translators*,
  USENIX ATC, 2005 — the canonical description of UDP and TCP hole punching, and port prediction.
- RFC 5128 — *State of Peer-to-Peer (P2P) Communication across NATs*.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, which schedules the punch among
  prioritised candidates.
- RFC 4787 — *NAT Behavioral Requirements for Unicast UDP*, which names the mapping and filtering
  behaviours above.
- RFC 5382 — *NAT Behavioral Requirements for TCP*, which governs TCP simultaneous open.
- Tailscale, *How NAT traversal works* (2020).

See also [NAT traversal](@/academy/glossary/nat-traversal.md) for the surrounding procedure,
[STUN](@/academy/glossary/stun.md) for how each peer learns its reflexive endpoint,
[ICE](@/academy/glossary/ice.md) for how the punch is scheduled, and
[DERP](@/academy/glossary/derp.md) for the path taken when a punch is impossible.
{% endraw %}
