+++
title = "ICE"
description = "Interactive Connectivity Establishment: the procedure that gathers every candidate path between two peers, tries them in a deterministic priority order, and keeps the first that works — with the exact priority formula, peer-reflexive candidates, regular vs aggressive nomination, Trickle ICE and ICE restarts."
template = "page.html"
[extra]
lang = "en"
tags = ["ICE", "candidate", "connectivity-check", "priority", "RFC-8445", "trickle-ICE", "nomination", "ICE-restart"]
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
mechanism rather than two separate code paths. This page covers the three candidate sources, then
the machinery that decides and adapts: the exact priority formula, peer-reflexive candidates learned
during checking, how a pair is nominated, and the two refinements — Trickle ICE and ICE restart —
that make it usable on real, changing networks.

## How it works — candidates: host, server-reflexive, peer-reflexive, relayed

A *candidate* is a transport address a peer offers as a possible endpoint. ICE recognises four
kinds, each from a different source:

- **Host candidate** — an address bound directly to one of the peer's own network interfaces.
  Useful when the peers share a network (two machines on the same LAN need no traversal at all).
- **Server-reflexive candidate** — the public `address:port` a [STUN](@/academy/glossary/stun.md)
  Binding request revealed. This is the candidate that makes a direct path across two NATs possible.
- **Peer-reflexive candidate** — an address *discovered during the checks themselves*. When a
  connectivity check arrives from a source the far peer never advertised (because a NAT on the path
  translated it), the receiver learns a new reflexive address and adds it as a candidate. These
  cannot be gathered in advance; they appear only once checking starts, which is one reason ICE keeps
  checking rather than deciding on the initial list alone.
- **Relayed candidate** — an address allocated on a relay (TURN, or in this design
  [DERP](@/academy/glossary/derp.md)) that both peers can reach. It is the fallback that always
  works when a direct path cannot be opened.

Each peer gathers its own candidates and sends them to the other through the coordination channel.

## Variants and advanced techniques

**The priority formula.** ICE is deterministic because every candidate, and every pair, has a number.
A single candidate's priority follows RFC 8445 exactly:

```text
priority = (2^24) × type_preference
         + (2^8)  × local_preference
         + (2^0)  × (256 − component_id)
```

where `type_preference` is conventionally 126 for host, 110 for peer-reflexive, 100 for
server-reflexive and 0 for relayed — so a direct path always outranks a relayed one — `local_preference`
(0–65535) orders a peer's own interfaces, and `component_id` is 1 for the first component (RTP) and 2
for the second (RTCP). A *pair*'s priority then combines the two peers' values, with `G` the
controlling agent's candidate priority and `D` the controlled agent's:

```text
pair_priority = (2^32) × min(G, D) + 2 × max(G, D) + (G > D ? 1 : 0)
```

Both agents compute the identical ordered check list from this, which is what lets them probe in
lock-step without a central scheduler.

**Check list and nomination.** The peers run *connectivity checks* — STUN Binding requests sent
along each candidate pair, carrying `MESSAGE-INTEGRITY` keyed by the session's ICE credentials — in
priority order. One peer is the **controlling** agent and the other **controlled**. In **regular
nomination** (RFC 8445, the only form it defines) the controlling agent lets checks run, picks a pair
that has already succeeded, and sends one more check on it carrying the `USE-CANDIDATE` flag to
nominate it. The older **aggressive nomination** (RFC 5245, now deprecated) set `USE-CANDIDATE` on
*every* check, so the highest-priority pair that happened to succeed was nominated implicitly — faster
to settle but with less control over *which* pair wins, and prone to flapping while higher-priority
checks were still outstanding. Checks continue in the background so a better pair can be adopted if
one appears.

**Trickle ICE (RFC 8838).** Gathering every candidate before sending any — especially a relayed one,
which needs a round trip to the relay — adds seconds of silence before checks can even start.
**Trickle ICE** lets a peer send candidates incrementally as they are gathered and begin checking the
pairs it can already form, signalling *end-of-candidates* when gathering completes. It does not change
the result, only the latency: the first host and reflexive pairs are often checked while the relayed
candidate is still being allocated.

**ICE restart.** A path that was working can break — an interface changes, a NAT mapping is lost, a
network switches from Wi-Fi to cellular. ICE does not tear the session down; it performs an **ICE
restart**: the agent generates a fresh username fragment and password (`ufrag`/`pwd`), re-gathers
candidates, and runs a new check list, while media keeps flowing on the old selected pair until the
new one succeeds. The restart is also how roles are re-decided if both ends somehow believed they
were controlling.

## A worked example

Two peers each offer a host, a server-reflexive, and a relayed candidate, and ICE forms the check
list:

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
relayed pair — not as an error, but as the next entry in the priority order. Had a NAT translated one
peer's source during pair 2's check, the far side would have logged a *peer-reflexive* candidate and
added a new, possibly higher-priority pair to try before giving up on a direct path.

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
  N["4 · Nominate the first pair&lt;br/&gt;that answers (USE-CANDIDATE)"]
  DIR(("direct path&lt;br/&gt;(host / srflx pair)"))
  REL(("relayed path&lt;br/&gt;(relay pair — fallback)"))
  HC --&gt; P
  SC --&gt; P
  RC --&gt; P
  P --&gt; CK
  CK --&gt;|"peer-reflexive learned → new pair"| P
  CK --&gt;|"a direct pair answers"| DIR
  CK --&gt;|"no direct pair answers"| REL
  DIR --&gt; N
  REL --&gt; N
</pre>


## Its place in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the honest statement
is that the origin is reachable over **two co-equal paths** — direct and relayed. ICE is what makes
that one mechanism: both paths are candidate pairs on the same check list, and which one carries
traffic is decided by the network's behaviour, not by a branch in the application. A node does not
"try direct, then fall back"; it runs one ordered search in which the relay is simply a lower-
priority pair. This is why the system behaves correctly whether the home origin is reachable
directly or only through [DERP](@/academy/glossary/derp.md), and why [NAT traversal](@/academy/glossary/nat-traversal.md)
describes the whole thing as choosing a path rather than opening one. The reflexive candidates ICE
consumes come from [STUN](@/academy/glossary/stun.md); the direct pair's success depends on
[hole punching](@/academy/glossary/hole-punching.md).

## How it is recognised and analysed

A node's diagnostics show the selected candidate pair, whether it is direct or relayed, and the
checks that were tried and failed — so the chosen path is auditable rather than opaque. For a
supervised system the analysis is defensive: effective reachability is confirmed with real negative
probes (a path policy forbids is attempted and confirmed to fail), not assumed from the fact that
two nodes could pair. Understanding which pairs exist and which do not is the point; this is
verification, not an attack procedure.

Structurally, ICE is a **best-first search** over the space of candidate pairs: each pair has a
priority (its "cost" inverted), the list is explored in priority order, and the search terminates at
the first pair that satisfies the goal — a successful connectivity check. This is the same shape of
computation as shortest-path search over a weighted graph, explored interactively in algoglyph's
[best-first and shortest-path search, compared](https://korczis.github.io/algoglyph/#/p/pathfinding-compare)
and in [Dijkstra](https://korczis.github.io/algoglyph/#/p/dijkstra), within the
[graph workbench](https://korczis.github.io/algoglyph/#/graph), where a priority-ordered frontier
settles on the best available path.

## Use it live

The overlay these candidates describe is coordinated by the Majordomus control plane. Its MCP tools
are documented at [the MCP surface](@/docs/mcp.md) and the registry at
[the capability registry](@/docs/api-capabilities.md); the machine-readable contract is the
[OpenAPI document](/openapi.json); and the running delivery for a person is at [`/ui/`](@/docs/ui.md).

## How it is measured — tests and benchmarks

The procedure's cost is measurable, not asserted. Count the **candidate pairs** gathered per session
and the **time to the first nominated pair** (the setup latency a user feels), and compare it with and
without Trickle ICE to quantify what incremental gathering saves. Record the **fraction of sessions
that nominate a direct pair** versus a relayed one, bucketed by NAT-type pair, as the honest measure
of how often traversal avoids the relay. A reader who wants the concrete figures for this deployment
should run that harness across real peers; the specific pair counts and latencies are *deferred*
rather than invented.

## Related work and references

- RFC 8445 — *Interactive Connectivity Establishment (ICE)*.
- RFC 5245 — *ICE (original)*, including the now-deprecated aggressive nomination.
- RFC 8838 — *Trickle ICE: incremental candidate exchange*.
- RFC 8656 — *Traversal Using Relays around NAT (TURN)*.
- RFC 5389 / RFC 8489 — *Session Traversal Utilities for NAT (STUN)*, the checks' message format.

See also [STUN](@/academy/glossary/stun.md), which supplies ICE's reflexive candidates;
[NAT traversal](@/academy/glossary/nat-traversal.md), the problem ICE solves;
[hole punching](@/academy/glossary/hole-punching.md), the move a direct pair relies on;
[DERP](@/academy/glossary/derp.md), the relay that is ICE's fallback candidate; and the paper
[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
