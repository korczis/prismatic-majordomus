+++
title = "NAT traversal"
description = "How two machines behind network address translation reach each other: STUN to learn one's own public address, hole punching to open a direct path, ICE to choose it — and a relay when the network forbids a direct path."
template = "page.html"
[extra]
lang = "en"
tags = ["NAT", "STUN", "ICE", "hole-punching", "traversal"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/derp/", "academy/glossary/wireguard/", "academy/glossary/stun/", "academy/glossary/ice/", "academy/glossary/hole-punching/", "academy/glossary/overlay-tailnet/"]
[extra.translations]
cs = "academy/glossary/pruchod-nat/"
+++
{% raw %}
## Perex

**NAT traversal** is the set of techniques by which two machines that both sit behind network
address translation establish a connection, even though neither has a public address an outside
host could dial. It is the problem the whole edge design starts from: the home origin is behind a
residential NAT, so it cannot be reached directly from the internet.

## What network address translation does

A home or office router performs **network address translation (NAT)**. The private network
behind it uses addresses that are not routable on the public internet, so the router rewrites the
source address of every outbound packet to its own single public address, remembering the mapping
so it can rewrite the reply back. The mapping is created *only* when an inside host sends a packet
out. There is no standing entry for an unsolicited inbound packet, so a connection opened from the
internet has nowhere to be delivered. This is why a server at home is, by default, unreachable —
and, usefully, why it has no public attack surface.

## The three moves of traversal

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

## Why a direct path is not guaranteed — and the relay that follows

A common shortcut says "it uses UDP, so it is always punchable." That is false. Whether a direct
path can be opened depends on the *behaviour* of the NATs involved. A symmetric NAT assigns a
different external port per destination, so the port learned via STUN does not match the one the
peer must reach; carrier-grade NAT and restrictive firewalls defeat punching in other ways. For
those cases a **relay** forwards the (still encrypted) traffic between peers. In the edge design
the relay is [DERP](@/academy/glossary/derp.md), and it is a supported, first-class path — not a
failure. The honest model is two co-equal paths: direct when the network allows it, relayed when
it does not.

## How it is recognised and analysed

Traversal is observable, which is what makes it auditable rather than magical. From a node's own
diagnostics one can see which candidate path ICE selected, whether it is direct or relayed, and
the STUN-reflexive address in use. For a supervised system the useful analysis is defensive: the
effective reachability between nodes is checked with real negative probes — attempting a connection
that policy should forbid and confirming it fails — rather than assumed from the fact that two
nodes are on the same overlay. This is understanding and verification, not an attack procedure:
the point is to know, and to be able to prove, which paths exist and which do not.

## Worked example

Take proton behind NAT P and the edge slug behind NAT E (illustrative addresses). Proton's private
address is `10.0.0.12:41641`. A STUN query returns its server-reflexive address `203.0.113.7:51820`
— the mapping NAT P opened for that outbound query. The edge learns its own reflexive address
`198.51.100.9:51820` the same way. The coordinator hands each peer the other's reflexive candidate.
If both NATs keep the same external port for new destinations (endpoint-independent mapping), the
simultaneous outbound packets land on the open mappings and a direct path forms. If NAT P assigns a
*new* external port per destination (address-and-port-dependent, "symmetric"), the port the edge was
told is already stale by the time it sends, the direct attempt fails, and ICE keeps the relayed
candidate instead. Both outcomes are correct; only the path differs.

## Use it live

The overlay a node joins, the candidate path it selected and whether it is direct or relayed are
observable through the running product: the capability registry over
[the JSON API](@/docs/api-capabilities.md) and [MCP](@/docs/mcp.md), its contract the
[OpenAPI document](/openapi.json), and the delivery at [/ui/](/ui/). The priority-ordered candidate
search is a best-first search over a small graph — run
[Dijkstra and A* side by side](https://korczis.github.io/algoglyph/#/p/pathfinding-compare) to see
why the first succeeding candidate is the one kept.

## Related work and references

- RFC 5389 — *STUN: Session Traversal Utilities for NAT*.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*.
- RFC 8656 — *Traversal Using Relays around NAT (TURN)*.
- RFC 3022 — *Traditional IP Network Address Translator*.
- Tailscale, *How NAT traversal works* (2020).

See also the paper [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md),
which depends on traversal for the edge-to-origin path, and [WireGuard](@/academy/glossary/wireguard.md),
the protocol whose encrypted tunnel traversal carries.
{% endraw %}
