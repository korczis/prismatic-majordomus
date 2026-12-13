+++
title = "ICE"
description = "Interactive Connectivity Establishment: the procedure that gathers every candidate path between two peers, tries them in a deterministic priority order, and keeps the first that works — the control-plane negotiation that turns STUN facts and a relay into one chosen path."
template = "page.html"
[extra]
lang = "en"
tags = ["ICE", "candidate", "connectivity-check", "priority", "RFC-8445"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/nat-traversal/", "academy/glossary/stun/", "academy/glossary/hole-punching/", "academy/glossary/derp/"]
[extra.translations]
cs = "academy/glossary/ice-sestaveni-spojeni/"
+++
{% raw %}
## Perex

**ICE** (Interactive Connectivity Establishment) is the procedure that takes the raw facts two
peers have gathered about themselves — their local addresses, their [STUN](@/academy/glossary/stun.md)
reflexive addresses, and any relay they were allocated — and turns them into a single working path.
It does so without guessing: it enumerates every candidate pair, assigns each a deterministic
priority, probes them in that order, and keeps the first pair that succeeds. ICE is the control-
plane negotiation that makes "direct when the network allows it, relayed when it does not" a single
mechanism rather than two separate code paths.

## Candidates: host, server-reflexive, relayed

A *candidate* is a transport address a peer offers as a possible endpoint. ICE recognises three
kinds, each from a different source:

- **Host candidate** — an address bound directly to one of the peer's own network interfaces.
  Useful when the peers share a network (two machines on the same LAN need no traversal at all).
- **Server-reflexive candidate** — the public `address:port` a [STUN](@/academy/glossary/stun.md)
  Binding request revealed. This is the candidate that makes a direct path across two NATs possible.
- **Relayed candidate** — an address allocated on a relay (TURN, or in this design
  [DERP](@/academy/glossary/derp.md)) that both peers can reach. It is the fallback that always
  works when a direct path cannot be opened.

Each peer gathers its own candidates and sends them to the other through the coordination channel.

## The priority formula and checklist

ICE pairs each of a peer's candidates with each of the remote peer's candidates, forming a *check
list*. Every pair is given a priority computed from three things: a **type preference** (host is
preferred over server-reflexive, which is preferred over relayed, because a direct path is cheaper
than a relayed one), a **local preference** (to order a peer's own interfaces), and the
**component** of the data stream. The pairs are sorted by priority, and the peers run
*connectivity checks* — STUN Binding requests sent *along the candidate pair itself* — in that
order. One peer is the **controlling** agent and the other **controlled**; the controlling agent
*nominates* a pair that has succeeded, and once both agree, that pair carries the media. Checks
continue in the background so a better pair can be adopted if one appears.

**Worked example (illustrative).** Two peers each offer a host, a server-reflexive, and a relayed
candidate:

<div class="overflow-x-auto" tabindex="0">

| Pair | Local kind | Remote kind | Priority (illustrative) | Tried |
|------|-----------|-------------|-------------------------|-------|
| 1 | host | host | highest | first — fails (different networks) |
| 2 | srflx | srflx | high | second — succeeds if NATs permit |
| 3 | srflx | relay | medium | third — only if pair 2 fails |
| 4 | relay | relay | lowest | last — always reachable |

</div>


The ordered list is tried top to bottom; the first pair that answers its connectivity check is
kept. In this example a symmetric NAT on either side fails pairs 1 and 2, and the peers settle on a
relayed pair — not as an error, but as the next entry in the priority order.

## Why this is a best-first search

Structurally, ICE is a **best-first search** over the space of candidate pairs: each pair has a
priority (its "cost" inverted), the list is explored in priority order, and the search terminates at
the first pair that satisfies the goal — a successful connectivity check. The relay sits at the
bottom of the order precisely because it is the most expensive but most reliable edge. This is the
same shape of computation as shortest-path search over a weighted graph, and it can be explored
interactively in algoglyph's
[best-first and shortest-path search, compared](https://korczis.github.io/algoglyph/#/p/pathfinding-compare)
and in [Dijkstra](https://korczis.github.io/algoglyph/#/p/dijkstra), where a priority-ordered
frontier settles on the best available path.

## A diagram

<pre class="mermaid">
flowchart TB
  subgraph GATHER["1 · Gather candidates (each peer)"]
    HC["host candidate&lt;br/&gt;(local interface)"]
    SC["server-reflexive&lt;br/&gt;(via STUN)"]
    RC["relayed&lt;br/&gt;(via DERP / TURN)"]
  end
  P["2 · Pair &amp; prioritise&lt;br/&gt;(type · local · component)"]
  CK["3 · Ordered connectivity checks&lt;br/&gt;(STUN along each pair)"]
  N["4 · Nominate the first pair&lt;br/&gt;that answers"]
  DIR(("direct path&lt;br/&gt;(host / srflx pair)"))
  REL(("relayed path&lt;br/&gt;(relay pair — fallback)"))
  HC --&gt; P
  SC --&gt; P
  RC --&gt; P
  P --&gt; CK
  CK --&gt;|"a direct pair answers"| DIR
  CK --&gt;|"no direct pair answers"| REL
  DIR --&gt; N
  REL --&gt; N
</pre>


## Its role in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the honest statement
is that the origin is reachable over **two co-equal paths** — direct and relayed. ICE is what makes
that one mechanism: both paths are candidate pairs on the same check list, and which one carries
traffic is decided by the network's behaviour, not by a branch in the application. A node does not
"try direct, then fall back"; it runs one ordered search in which the relay is simply a lower-
priority pair. This is why the system behaves correctly whether the home origin is reachable
directly or only through [DERP](@/academy/glossary/derp.md), and why [NAT traversal](@/academy/glossary/nat-traversal.md)
describes the whole thing as choosing a path rather than opening one.

## How it is recognised and analysed

A node's diagnostics show the selected candidate pair, whether it is direct or relayed, and the
checks that were tried and failed — so the chosen path is auditable rather than opaque. For a
supervised system the analysis is defensive: effective reachability is confirmed with real negative
probes (a path policy forbids is attempted and confirmed to fail), not assumed from the fact that
two nodes could pair. Understanding which pairs exist and which do not is the point; this is
verification, not an attack procedure.

## Use it live

The overlay these candidates describe is coordinated by the Majordomus control plane. Its MCP tools
are documented at [the MCP surface](@/docs/mcp.md) and the registry at
[the capability registry](@/docs/api-capabilities.md); the machine-readable contract is the
[OpenAPI document](/openapi.json); and the running delivery for a person is at [/ui/](/ui/).

## Related work and references

- RFC 8445 — *Interactive Connectivity Establishment (ICE)*.
- RFC 8838 — *Trickle ICE: incremental candidate exchange*.
- RFC 8656 — *Traversal Using Relays around NAT (TURN)*.
- RFC 5389 — *Session Traversal Utilities for NAT (STUN)*.

See also [STUN](@/academy/glossary/stun.md), which supplies ICE's reflexive candidates;
[NAT traversal](@/academy/glossary/nat-traversal.md), the problem ICE solves;
[hole punching](@/academy/glossary/hole-punching.md), the move a direct pair relies on;
[DERP](@/academy/glossary/derp.md), the relay that is ICE's fallback candidate; and the paper
[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
