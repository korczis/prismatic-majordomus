+++
title = "Onion routing and Tor"
description = "Layered encryption over a multi-hop circuit, in which each relay knows only its neighbours, is what gives Tor its anonymity — and this page explains that mechanism only far enough to show what a defender can legitimately observe: the public relay consensus, published descriptors and relay families, read and clustered from open data, with a hard line drawn at user deanonymisation."
template = "page.html"
[extra]
lang = "en"
tags = ["Tor", "onion-routing", "anonymity", "OSINT", "relay-consensus", "public-data"]
related = ["academy/glossary/dns-fast-flux/"]
[extra.translations]
cs = "academy/glossary/cibulove-smerovani-tor/"
+++
{% raw %}
## Perex

**Onion routing** carries a message through a chain of relays, wrapped in a layer of encryption for
each hop, so that every relay can strip exactly one layer — learning only where to send the result
next — and no single relay sees both who sent the message and what it says. **Tor** is the large,
public deployment of that idea. Its anonymity is a genuine and valuable property, and this page is
emphatic about the ethical line that follows from it: **it is about what a defender can observe from
Tor's own *public* data, never about breaking a user's anonymity.** The mechanism is explained only to
the depth needed to read the public signals; the page's real subject is how an investigator
recognises Tor infrastructure, clusters relays into families from their published descriptors, and
states honestly where legitimate analysis stops.

## How the technique works

A Tor client builds a **circuit**, conventionally three hops long:

1. an **entry (guard) relay**, which sees the client's address but not the destination;
2. a **middle relay**, which sees neither end — only its two neighbours;
3. an **exit relay**, which sees the destination and the (possibly cleartext) traffic, but not the
   client's address.

The client wraps its payload in nested layers — the "onion" — encrypting first for the exit, then the
middle, then the guard. Each relay removes its layer and forwards inward. Because no relay holds both
ends of the association, correlating sender and destination requires observing or controlling both
edges of the circuit at once, which the design makes expensive. **Onion services** (the `.onion`
names, now the v3 scheme) go further: the service never needs an exit, and client and service meet at
a **rendezvous** point, so neither learns the other's network location. The set of relays is not
secret — quite the opposite. A small number of **directory authorities** vote hourly to publish a
signed **consensus**: the list of relays, their keys, their advertised capacity, their flags (Guard,
Exit, Stable), and the self-reported metadata in each relay's **descriptor**. That public document is
the investigator's entire legitimate working surface.

**Worked example (illustrative).** An analyst downloads the current public consensus and filters for
relays carrying the `Exit` flag with an exit policy that permits port 443 — the set of relays that
could have originated a given connection *if* it came from Tor. Reading each relay's descriptor, the
analyst notes self-declared **family** membership (relays an operator groups together so clients do
not pick two of theirs in one circuit), shared **contact** strings, identical **uptime** step
patterns, and reused signing-key provenance. Relays that declare each other as family, or that share a
contact address and appeared in the consensus at the same hour with the same version string, cluster
into one operator's footprint. All of this is read from documents Tor publishes on purpose; none of it
touches a user.

## How an investigator recognises and clusters it

The defensive questions are two, and both are answered from public data.

**Recognition — "is this Tor, and which part?"** A connection's remote address is checked against the
consensus-derived **exit list**: the enumerable set of relays permitted to exit to the given port. This
is a membership test against a published list, refreshed each consensus period; it tells a defender
that traffic *arrived via a Tor exit*, which is operational context, not identity. Guards and middles
never appear as the remote end of ordinary traffic, so their recognition is a different exercise —
reading the consensus to understand capacity and flag distribution, not matching live flows.
High-level circuit *timing* characteristics are sometimes discussed in the research literature; this
page deliberately does not treat timing correlation as an investigative method, because its only use
is deanonymisation, which is out of scope.

**Clustering — "which relays move together?"** The investigator builds a graph whose nodes are relays
and whose edges come entirely from **published descriptor fields**:

- **declared family** edges (mutual `family` entries) — the strongest and most honest link, because the
  operator asserted it;
- **shared contact** and shared operator metadata;
- **key and version provenance** — relays signed under related keys, or appearing together with
  identical software versions and consistent uptime steps;
- **network locality** — ASN and subnet co-residence, which is weak on its own but corroborates.

Over that graph, **connected components** give candidate operator footprints and **community detection**
separates large families into coherent sub-groups; an **overlap score** on descriptor fields ranks how
confident each link is. The same components/communities/shortest-path analysis is interactive in
algoglyph's [graph workbench](https://korczis.github.io/algoglyph/#/graph), a good way to feel how a
confidence threshold reshapes a relay family before relying on one.

**Where honesty stops.** Clustering relays from their public descriptors is legitimate OSINT and is
how the Tor Project itself studies network health and spots misbehaving relay groups. It says which
relays an *operator* runs. It says nothing about which *users* traversed them, and it must never be
extended toward that. Correlating the two ends of a circuit, probing to deanonymise, or treating an
exit address as a user's identity are not investigative refinements — they are the attack the design
exists to prevent, and they fall outside anything described here. The defensible output is always
scoped to infrastructure: "these relays form one declared family," never "this person used Tor."

## A diagram

<pre class="mermaid">
flowchart LR
  subgraph CIRCUIT["A circuit (what the design hides)"]
    direction LR
    C["Client"] --&gt; G["Guard&lt;br/&gt;(sees client, not dest)"]
    G --&gt; M["Middle&lt;br/&gt;(sees neither end)"]
    M --&gt; X["Exit&lt;br/&gt;(sees dest, not client)"]
    X --&gt; D["Destination"]
  end
  subgraph PUBLIC["What a defender may read (public consensus)"]
    direction TB
    CONS["Hourly signed consensus&lt;br/&gt;relays · flags · descriptors"]
    CONS --&gt; FAM["Relay-family graph&lt;br/&gt;(family · contact · keys)"]
    FAM --&gt; CLU["Components + communities&lt;br/&gt;= operator footprints"]
  end
</pre>


## Its place in the edge design

The overlay in [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) shares onion
routing's *vocabulary* — relays, layered encryption, a path chosen among hops — while inverting its
*goal*. Tor maximises anonymity by ensuring no relay holds both ends and no identity is declared; the
supervised edge does the opposite on purpose, with a small set of **authenticated, declared, audited**
nodes whose identities and reachability are proven with real negative probes rather than hidden. Its
fallback [DERP relay](@/academy/glossary/derp.md) forwards encrypted traffic the way a Tor middle does,
but it is one known, policy-bound hop, not an anonymity layer. Studying Tor the defensive way makes the
contrast precise: the edge is legible by design, and legibility is exactly what lets it be verified.
The adversarial-concealment companion to this page is [DNS fast-flux](@/academy/glossary/dns-fast-flux.md).

## Use it live

The relay-family clustering above is a graph computation over public data, and the Majordomus control
plane exposes its capabilities as tools and HTTP so analyses are driven and recorded rather than done
by hand: the MCP tools are at [the MCP surface](@/docs/mcp.md), the registry at
[the capability registry](@/docs/api-capabilities.md), the machine-readable contract is the
[OpenAPI document](/openapi.json), and the running delivery is at [`/ui/`](@/docs/ui.md). The component and
community analyses are runnable and visual in the
[algoglyph graph workbench](https://korczis.github.io/algoglyph/#/graph).

## Related work and references

- D. Goldschlag, M. Reed, P. Syverson — *Hiding Routing Information* (the original onion-routing design).
- R. Dingledine, N. Mathewson, P. Syverson — *Tor: The Second-Generation Onion Router*.
- The Tor Project — the directory-protocol and relay-descriptor specifications, and the published hourly consensus.
- Tor Metrics — the public dataset behind legitimate relay and network-health analysis.

See also [DNS fast-flux](@/academy/glossary/dns-fast-flux.md), a concealment technique studied the same
defensive way; and the design context, [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
