+++
title = "Hole punching"
description = "The coordinated trick two peers behind NAT use to open a direct path: each sends an outbound packet toward the other at the same moment so both routers create a mapping, and the two streams meet in the middle — why it needs a coordinator, and why some NAT combinations defeat it."
template = "page.html"
[extra]
lang = "en"
tags = ["hole-punching", "NAT", "coordinator", "simultaneous-open", "traversal"]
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
design its direct data-plane path to the home origin — when the networks involved allow it.

## Why no one can simply dial in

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

Because the two sends race the two mapping-creations, the procedure is inherently timing-sensitive
and is *retried*: the first packets often arrive a shade too early and are dropped, and the peers
keep sending until a packet lands after the far mapping exists. A worked illustration, with
illustrative endpoints: A's NAT presents `203.0.113.7:51820`, B's NAT presents `198.51.100.4:51820`.
A sends to `198.51.100.4:51820`, opening A's mapping; B sends to `203.0.113.7:51820`, opening B's;
within a few round trips a packet from each arrives after the other's mapping is live, and the path
holds. The numbers are illustrative — the sequence, not the addresses, is the point.

## Mapping and filtering behaviour

Whether the trick works is decided by two independent behaviours of each NAT, and conflating them
is the usual source of the false claim that "UDP is always punchable".

- **Mapping** — how the router chooses the external port for an outbound flow. With
  *endpoint-independent mapping*, the same inside host:port is given the *same* external port
  regardless of where it sends. This is what hole punching needs: the port STUN learned is the port
  the peer must reach. With *address- or port-dependent mapping* (a **symmetric NAT**), the router
  picks a *new* external port per destination, so the port the peer was told no longer matches the
  one it must send to, and the assumption behind step 2 breaks.
- **Filtering** — which inbound packets the router admits for an open mapping. Endpoint-independent
  filtering admits any source; address/port-dependent filtering admits only the exact peer the
  mapping was opened toward. Stricter filtering narrows what counts as a successful crossing.

Carrier-grade NAT (many subscribers behind one shared public address) and deliberately restrictive
firewalls add further failure modes — shared port pools, short mapping lifetimes, blocked UDP.
The honest summary is analytical: endpoint-independent mapping on both sides punches cleanly;
symmetric mapping on either side usually does not, and the system must have an answer that is not
"it should have worked".

## When it cannot be done — the relay

For the NAT combinations that defeat punching, the overlay does not fail — it forwards the (still
encrypted) traffic through a relay both peers can reach. In this design the relay is
[DERP](@/academy/glossary/derp.md), and it is a **co-equal, supported path**, not a degraded one.
The origin is reachable over two paths — direct when the networks allow it, relayed when they do
not — and the system is correct on either. Claiming the direct path as the normal case and the
relay as an exception is exactly the shortcut the paper refuses.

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


## Its role in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the exposed slug and
the hidden origin (*proton*) are two overlay nodes that must reach each other across the internet.
Hole punching is what gives their link a **direct data-plane path** when the home NAT permits it:
no relay hop, lower latency, one fewer party on the path. It is coordinated by the overlay's control
plane (the introduction) and carried by its data plane (the encrypted packets). When the home
network forbids a direct path, the same control plane arranges the relay instead — which is why the
paper draws both and measures neither as "the" path.

## How it is recognised and analysed

Hole punching is observable, which is what makes it auditable rather than magical. A node's own
connection diagnostics report, for each peer, whether the selected path is **direct** (a mapping was
punched) or **relayed**, and through which relay. For a supervised system the useful analysis is
defensive: the *effective* reachability between nodes is checked with real negative probes —
attempting a path the policy should forbid and confirming it fails — rather than inferred from the
fact that two nodes share the overlay. Deciding which crossings are even possible is a
reachability question over a graph of candidate endpoints; the same shape of problem is explored
interactively in algoglyph's [reachability search](https://korczis.github.io/algoglyph/#/p/depth-first-search)
and in its [pathfinding comparison](https://korczis.github.io/algoglyph/#/p/pathfinding-compare),
where a best path is chosen among candidates by cost. The point throughout is to *know and prove*
which paths exist — understanding and verification, never a procedure for forcing a path a policy
denies.

## Use it live

The overlay's per-peer direct/relay state and the ACL that governs it are inspectable through the
running Majordomus surfaces: [the MCP surface](@/docs/mcp.md) for an attached client, the
[capability registry](@/docs/api-capabilities.md) and its [OpenAPI document](/openapi.json) for the
JSON API, and the delivery view at [/ui/](/ui/).

## Related work and references

- B. Ford, P. Srisuresh, D. Kegel, *Peer-to-Peer Communication Across Network Address Translators*,
  USENIX ATC, 2005 — the canonical description of UDP hole punching.
- RFC 5128 — *State of Peer-to-Peer (P2P) Communication across NATs*.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, which schedules the punch among
  prioritised candidates.
- RFC 4787 — *NAT Behavioral Requirements for Unicast UDP*, which names the mapping and filtering
  behaviours above.
- Tailscale, *How NAT traversal works* (2020).

See also [NAT traversal](@/academy/glossary/nat-traversal.md) for the surrounding procedure,
[STUN](@/academy/glossary/stun.md) for how each peer learns its reflexive endpoint,
[ICE](@/academy/glossary/ice.md) for how the punch is scheduled, and
[DERP](@/academy/glossary/derp.md) for the path taken when a punch is impossible.
{% endraw %}
