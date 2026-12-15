+++
title = "NAT traversal"
description = "How two machines behind network address translation reach each other: STUN to learn one's own public address, hole punching to open a direct path, ICE to choose it — and a relay when the network forbids a direct path. With the four NAT behaviours, why a symmetric NAT defeats simultaneous-open, and the port-prediction and birthday-paradox tricks that sometimes rescue it."
template = "page.html"
[extra]
lang = "en"
tags = ["NAT", "STUN", "ICE", "hole-punching", "traversal", "symmetric-NAT", "EIM", "EDM", "port-prediction"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/derp/", "academy/glossary/wireguard/", "academy/glossary/stun/", "academy/glossary/ice/", "academy/glossary/hole-punching/", "academy/glossary/overlay-tailnet/"]
[extra.translations]
cs = "academy/glossary/pruchod-nat/"
+++
{% raw %}
## Perex

**NAT traversal** is the set of techniques by which two machines that both sit behind network
address translation establish a connection, even though neither has a public address an outside
host could dial. It is the problem the whole edge design starts from: the home origin is behind a
residential NAT, so it cannot be reached directly from the internet. The three moves are
[STUN](@/academy/glossary/stun.md) to learn one's own public address, [hole punching](@/academy/glossary/hole-punching.md)
to open a direct path, and [ICE](@/academy/glossary/ice.md) to choose among the paths — and when the
network forbids a direct path, a relay carries the (still encrypted) traffic. This page covers the
mechanism and then the part that decides whether a direct path is even possible: **the behaviour of
the NATs involved**, why a *symmetric* NAT defeats the naive punch, and the prediction tricks that
sometimes rescue it. Everything here is at the level of understanding and verification, never an
operational recipe for forcing a path a policy denies.

## How it works

A home or office router performs **network address translation (NAT)**. The private network
behind it uses addresses that are not routable on the public internet, so the router rewrites the
source address of every outbound packet to its own single public address, remembering the mapping
so it can rewrite the reply back. The mapping is created *only* when an inside host sends a packet
out. There is no standing entry for an unsolicited inbound packet, so a connection opened from the
internet has nowhere to be delivered. This is why a server at home is, by default, unreachable —
and, usefully, why it has no public attack surface.

Traversal makes two cooperating peers reachable to each other anyway, in three moves:

<pre class="mermaid">
flowchart TB
  subgraph A["Peer A — behind NAT A"]
    a["host A"]
  end
  subgraph B["Peer B — behind NAT B"]
    b["host B"]
  end
  S["STUN helper&lt;br/&gt;(sees public address:port)"]
  Co["Coordinator&lt;br/&gt;(reachable by both)"]
  R(("Relay&lt;br/&gt;(fallback)"))
  a --&gt;|"1 · ask my public address"| S
  b --&gt;|"1 · ask my public address"| S
  a --&gt;|"2 · register candidate"| Co
  b --&gt;|"2 · register candidate"| Co
  a &lt;--&gt;|"3 · direct path (if NAT allows)"| b
  a &lt;--&gt;|"3' · relayed path (if it does not)"| R
  R &lt;--&gt; b
</pre>


1. **STUN — learn your own public address.** Each peer sends a small query to a **STUN** (Session
   Traversal Utilities for NAT) helper that can see it from the outside and reports back the public
   address and port the NAT assigned. A peer cannot otherwise know this about itself.
2. **Hole punching — open the mapping.** A **coordinator** that can reach both peers tells each to
   send an outbound packet toward the other at the same moment. Each router, seeing outbound
   traffic, opens a mapping; the two streams meet in the middle. Neither peer "accepted an inbound
   connection" in the usual sense — both initiated outbound.
3. **ICE — choose the path that works.** **Interactive Connectivity Establishment (ICE)** gathers
   every candidate path (local, reflexive via STUN, relayed), tries them in priority order, and
   keeps the first that succeeds.

## Variants and advanced techniques

Whether move 2 can succeed is decided entirely by *how the two NATs behave*, and this is where the
subject earns its reputation for subtlety. Two vocabularies describe it — the older cone/symmetric
taxonomy and the modern two-axis model — and they must be kept straight.

**The four classic NAT behaviours (RFC 3489).** The original STUN RFC classified a NAT by how it
treats the *second* packet a host sends from one local socket:

- **Full-cone NAT.** One external `address:port` is allocated for the inside socket and reused for
  every destination (endpoint-independent mapping), and *any* external host may send to it
  (endpoint-independent filtering). The easiest case: once the mapping exists, anyone can reach it.
- **(Address-)restricted-cone NAT.** The same external port is reused for every destination, but
  the router admits inbound packets only from an *IP address* the host has already sent to.
- **Port-restricted-cone NAT.** As above, but the admitted inbound source must match both the
  *address and the port* the host sent to. This is the common home-router case.
- **Symmetric NAT.** The router allocates a *new* external port for each distinct destination
  `address:port`, and admits inbound only from that exact destination. The external port a host
  used to reach the STUN server is therefore *not* the port it will present when it sends to a peer.

**The modern two-axis model (RFC 4787 / RFC 5780).** The cone taxonomy conflated two independent
properties, so the behavioural RFCs split them:

- **Mapping behaviour** — how the external port is chosen. **Endpoint-independent mapping (EIM)**
  reuses one external port regardless of destination; **endpoint-dependent mapping (EDM)** —
  address-dependent or address-and-port-dependent — allocates a new one per destination. "Symmetric"
  is simply EDM plus the strictest filtering.
- **Filtering behaviour** — which inbound sources an existing mapping admits: endpoint-independent,
  address-dependent, or address-and-port-dependent.

**Why a symmetric NAT defeats simultaneous-open.** Hole punching rests on an unstated assumption:
that the external port a peer *learned from STUN* is the port it will *present to the other peer*.
Under EIM that holds — the STUN server and the peer are different destinations, but the mapping is
the same. Under EDM/symmetric it fails: when the peer sends toward the *other peer's* address (a new
destination) the router allocates a *fresh, unknown* external port. The address the coordinator
handed over is already stale, so each side is aiming at a port the other will never use, and no
packet lands on a live mapping. The cross-product makes the picture precise: **EIM × EIM** punches
cleanly; **EIM × symmetric** often still works because the EIM side's port is predictable and only
one side's is not; **symmetric × symmetric** generally cannot be punched and goes to a relay.

**Port prediction and the birthday paradox.** For the EDM cases there is a probabilistic rescue,
worth understanding precisely so its limits are clear. If a symmetric NAT allocates external ports
*sequentially*, a peer can observe two successive STUN mappings, infer the stride, and *predict* the
port the next outbound flow will use — then hand that predicted port to the coordinator instead of
the stale one. If allocation is *random* over a 16-bit port space, prediction of a single port is
hopeless, but the **birthday paradox** applies: if each side opens many candidate ports at once and
the other side sprays packets across a matching range, a collision becomes likely after roughly the
square root of the space rather than the whole of it — a few hundred probes per side rather than
tens of thousands. In practice this is noisy, slow, blocked outright by high-entropy or
per-connection-randomised allocators, and considered a last resort before falling back to a relay.
It is described here to explain *why* some symmetric cases still connect and most do not — not as a
method to deploy against anyone's network.

## A worked example

Take homeserver behind NAT P and the edge slug behind NAT E (illustrative addresses). Homeserver's private
address is `10.0.0.12:41641`. A STUN query returns its server-reflexive address `203.0.113.7:51820`
— the mapping NAT P opened for that outbound query. The edge learns its own reflexive address
`198.51.100.9:51820` the same way. The coordinator hands each peer the other's reflexive candidate.
If both NATs keep the same external port for new destinations (endpoint-independent mapping), the
simultaneous outbound packets land on the open mappings and a direct path forms. If NAT P assigns a
*new* external port per destination (address-and-port-dependent, "symmetric"), the port the edge was
told — `51820` — is already stale by the time it sends: NAT P has opened, say, `203.0.113.7:52004`
for the flow toward the edge, which nobody told the edge about. The direct attempt fails, and ICE
keeps the relayed candidate instead. Both outcomes are correct; only the path differs.

## Its place in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) the home origin
(*homeserver*) sits behind a residential NAT and the exposed slug reaches it over an encrypted overlay.
NAT traversal is the mechanism that makes that edge-to-origin link possible without opening any port
at home. The paper's honest claim is two co-equal paths — direct when the NATs permit it, relayed
through [DERP](@/academy/glossary/derp.md) when they do not — and this page explains exactly which
NAT combinations fall on which side of that line. The encrypted tunnel traversal carries is
[WireGuard](@/academy/glossary/wireguard.md); the individual moves are [STUN](@/academy/glossary/stun.md),
[hole punching](@/academy/glossary/hole-punching.md) and [ICE](@/academy/glossary/ice.md); the whole
thing runs on the [overlay/tailnet](@/academy/glossary/overlay-tailnet.md).

## How it is recognised and analysed

Traversal is observable, which is what makes it auditable rather than magical. From a node's own
diagnostics one can see which candidate path ICE selected, whether it is direct or relayed, and
the STUN-reflexive address in use. For a supervised system the useful analysis is defensive: the
effective reachability between nodes is checked with real negative probes — attempting a connection
that policy should forbid and confirming it fails — rather than assumed from the fact that two
nodes are on the same overlay. This is understanding and verification, not an attack procedure:
the point is to know, and to be able to prove, which paths exist and which do not.

## Use it live

The overlay a node joins, the candidate path it selected and whether it is direct or relayed are
observable through the running product: the capability registry over
[the JSON API](@/docs/api-capabilities.md) and [MCP](@/docs/mcp.md), its contract the
[OpenAPI document](/openapi.json), and the delivery at [`/ui/`](@/docs/ui.md). The priority-ordered candidate
search is a best-first search over a small graph — run
[Dijkstra and A* side by side](https://korczis.github.io/algoglyph/#/p/pathfinding-compare) in the
[algoglyph graph workbench](https://korczis.github.io/algoglyph/#/graph) to see why the first
succeeding candidate is the one kept.

## How it is measured — tests and benchmarks

A reader need not take the claims on faith; they are measurable with a method. Classify each node's
NAT with STUN behaviour discovery (EIM vs EDM, and the filtering class), then build a matrix of
**direct-connection success rate by NAT-type pair** — the single most informative number, because it
should be near-total for EIM × EIM and near-zero for symmetric × symmetric. Alongside it, measure
the **time to the first working path** (handshake RTT, direct vs relayed) and the **fraction of
sessions forced to relay**. Concrete rates for this deployment are *deferred* until the probe harness
is run across real NAT pairs; the method, not an invented percentage, is the claim.

## Related work and references

- RFC 5389 — *STUN: Session Traversal Utilities for NAT*.
- RFC 3489 — *STUN (classic)*, the source of the full-cone / restricted / symmetric taxonomy.
- RFC 4787 — *NAT Behavioral Requirements for Unicast UDP*, the EIM/EDM and filtering vocabulary.
- RFC 5780 — *NAT Behavior Discovery Using STUN*.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*.
- RFC 8656 — *Traversal Using Relays around NAT (TURN)*.
- RFC 3022 — *Traditional IP Network Address Translator*.
- B. Ford, P. Srisuresh, D. Kegel, *Peer-to-Peer Communication Across Network Address Translators*,
  USENIX ATC, 2005 — including the port-prediction observations.
- Tailscale, *How NAT traversal works* (2020).

See also [STUN](@/academy/glossary/stun.md), which supplies the reflexive address;
[hole punching](@/academy/glossary/hole-punching.md), the move that opens the mapping;
[ICE](@/academy/glossary/ice.md), which chooses the path; [DERP](@/academy/glossary/derp.md), the
relay that follows when no direct path exists; [WireGuard](@/academy/glossary/wireguard.md), the
tunnel traversal carries; and the paper
[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), which depends on traversal
for the edge-to-origin path.
{% endraw %}
