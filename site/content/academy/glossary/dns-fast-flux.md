+++
title = "DNS fast-flux"
description = "A resilience-and-concealment technique that answers one domain name from a large, fast-rotating set of addresses behind very low TTLs — and, far more usefully here, how an investigator recognises that rotation in passive DNS, clusters the domains that share it, and reasons honestly about what the shared infrastructure does and does not prove."
template = "page.html"
[extra]
lang = "en"
tags = ["fast-flux", "DNS", "passive-DNS", "OSINT", "clustering", "attribution"]
related = ["academy/glossary/split-horizon-dns/", "academy/glossary/onion-routing-tor/"]
[extra.translations]
cs = "academy/glossary/rychla-rotace-dns/"
+++
{% raw %}
## Perex

**DNS fast-flux** is a way of answering a single domain name from a large pool of IP addresses that
changes within minutes, hidden behind deliberately tiny time-to-live (TTL) values so that every
resolver is forced to ask again almost immediately. Its original purpose is resilience and
concealment: no single address stays authoritative long enough to be blocked, and the machine a
client actually talks to is rarely the one that holds the content. This page is written for the
**defender and the open-source investigator**, not the operator. It explains the mechanism only far
enough to make the *signals* legible, and spends its length on the thing that matters to a
supervised system: **how fast-flux is recognised in passive DNS, how the artefacts around it are
clustered, and how far the resulting picture can honestly be pushed toward attribution.** Nothing
here is an operational recipe; everything here is observation and proof.

## How the technique works

A normal domain publishes a small, stable set of `A` (or `AAAA`) records with a TTL measured in
hours. Fast-flux inverts both properties. The authoritative answer carries a TTL of seconds to a
couple of minutes, and the record set is drawn from a rotating membership of many hosts — classically
compromised residential or small-business machines that act as throwaway reverse proxies, forwarding
the client's request to a hidden back-end and returning the reply. Because the TTL is tiny, a
resolver that asked thirty seconds ago must ask again, and the next answer names different hosts. Two
degrees of the technique are usually distinguished:

- **Single-flux** rotates only the `A` records — the addresses the name resolves to — while the
  name servers stay put.
- **Double-flux** additionally rotates the `NS` records, so even the *authority* that answers for the
  zone moves, removing the last fixed point an investigator could pin. Double-flux is costlier to run
  and correspondingly rarer, which itself is a signal when it appears.

The property that makes the technique work is also what betrays it: to keep the name reachable while
individual hosts churn, the operator must publish an *unusually low TTL* and an *unusually large and
geographically scattered* address set. Those two measurements are what a passive-DNS observer sees
long before anyone knows who is behind the name.

**Worked example (illustrative).** Suppose an observer's passive-DNS feed records, for one name,
answers with `TTL = 120`. Over a single hour the name resolves to roughly thirty distinct addresses;
across a day, several hundred. The addresses are spread over twelve autonomous systems on four
continents, most of them in consumer broadband ranges rather than hosting providers, and few recur
more than once or twice. A sibling name in the same feed shows a near-identical hourly turnover and
shares nine of its addresses with the first. Neither fact alone is proof of anything — a large CDN
also answers from many addresses — but the *combination* (tiny TTL, residential address space, high
churn, cross-ASN spread, and address overlap between two otherwise unrelated names) is the shape that
separates flux from legitimate load distribution.

## How an investigator recognises and clusters it

This is the part that earns the page. An investigator never sees the operator's infrastructure
directly; they see its **shadow in the DNS**, recorded over time, and they reason about it with a
graph.

**The primary source is passive DNS (pDNS).** A pDNS sensor records the resolutions that actually
happened — *name → address, first seen, last seen, count* — rather than probing a name itself (which
would tip off the operator and would only ever show the current answer). The investigator queries the
history of a name and reads four measurable signals:

1. **TTL anomaly.** A TTL of a few seconds to two minutes on an `A` record whose name is not a known
   CDN or anycast endpoint. The measurement is just the published TTL, read from the pDNS record.
2. **Address-set size and churn.** The count of distinct addresses a name resolved to per unit time,
   and the rate at which membership turns over. Flux shows a large set with low recurrence; a CDN
   shows a large set with *high* recurrence (the same few hundred edge nodes reappear).
3. **Infrastructure dispersion.** Mapping each address to its autonomous system (ASN) and its network
   type. Flux favours many ASNs and residential/mobile ranges; legitimate scale favours a handful of
   hosting ASNs the organisation actually controls.
4. **Authority movement.** Whether the `NS` records themselves rotate (double-flux), read the same way
   from pDNS history.

**Clustering turns single names into an actor footprint.** The investigator builds a **bipartite
graph**: one set of nodes for domain names, one set for the addresses (or ASNs, or name servers) they
resolved to, with an edge for every observed resolution. Over this graph the standard analyses apply
directly:

- **Connected components** group every name that is reachable from another through shared addresses.
  A component is a candidate footprint: names that, whatever their registration data claims, lean on
  the same pool of hosts.
- **Community detection** (modularity-based clustering) separates a large component into the
  sub-structures that share infrastructure most densely, which often maps to distinct campaigns run on
  one substrate.
- **Overlap scoring** — the Jaccard index of two names' address sets, or a time-weighted variant that
  discounts addresses seen long apart — ranks how strongly two names are tied, so an analyst can set a
  threshold rather than eyeball it.

The same shape of computation — components, communities and shortest paths over a node/edge graph —
can be explored interactively in algoglyph's [graph workbench](https://korczis.github.io/algoglyph/#/graph),
which is a useful way to build intuition for what a clustering threshold actually does to a footprint
before trusting one in an investigation.

**Attribution is where honesty is mandatory.** A cluster proves that names *share infrastructure*; it
does not prove they share an *owner*. Shared hosting, a common bulletproof provider, a reused but
sublet proxy network, or simple coincidence in a residential range will all link names that belong to
different actors. Infrastructure is evidence, not identity. The defensible claim is always scoped —
"these names resolved into the same host pool over this window, with this overlap" — and attribution
to a person or group needs corroboration from outside the DNS (registration patterns, TLS
certificate reuse, content fingerprints, and ultimately non-public records). The graph narrows the
field and orders the leads; it does not close the case.

## A diagram

<pre class="mermaid">
flowchart LR
  subgraph OBS["What the sensor records (passive DNS)"]
    direction TB
    N1["name A&lt;br/&gt;TTL 120 s"]
    N2["name B&lt;br/&gt;TTL 90 s"]
  end
  subgraph POOL["Observed address pool (high churn, many ASNs)"]
    direction TB
    H1["host · ASN 1 · residential"]
    H2["host · ASN 2 · residential"]
    H3["host · ASN 3 · mobile"]
    H4["host · ASN 4 · residential"]
  end
  N1 --&gt; H1
  N1 --&gt; H2
  N1 --&gt; H3
  N2 --&gt; H2
  N2 --&gt; H3
  N2 --&gt; H4
  POOL -. "connected component&lt;br/&gt;= candidate footprint" .-&gt; CL["Cluster + overlap score&lt;br/&gt;(Jaccard, community detection)"]
</pre>


## Its place in the edge design

A supervised overlay like the one in [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md)
uses several mechanisms that *rhyme* with fast-flux and are entirely benign: a
[DERP relay](@/academy/glossary/derp.md) forwards traffic on the operator's behalf, and
[ephemeral keys](@/academy/glossary/ephemeral-auth-keys.md) rotate credentials deliberately. The value
of studying the adversarial form is that it sharpens the defender's eye for the *difference*: the
edge's relaying is a small, declared, authenticated set of nodes with stable identities and audited
grants, whereas flux is an undeclared, high-churn pool whose whole purpose is to have no fixed point.
Recognising the shape of concealment is also what lets a defender prove their own infrastructure is
*not* that shape — a stable, enumerable, policy-checked overlay — which is exactly the kind of claim
the paper insists be demonstrated rather than asserted. The DNS-horizon question is treated separately
in [split-horizon DNS](@/academy/glossary/split-horizon-dns.md).

## Use it live

The clustering reasoning above is a graph computation, and the Majordomus control plane that
coordinates the overlay exposes its own capabilities as tools and as HTTP so that analyses can be
driven and recorded rather than done by hand: the MCP tools are documented at
[the MCP surface](@/docs/mcp.md), the registry at [the capability registry](@/docs/api-capabilities.md),
the machine-readable contract is the [OpenAPI document](/openapi.json), and the running delivery is at
[`/ui/`](@/docs/ui.md). The component, community and shortest-path analyses themselves are runnable and
visual in the [algoglyph graph workbench](https://korczis.github.io/algoglyph/#/graph).

## Related work and references

- P. Holz et al. — *Measuring and Detecting Fast-Flux Service Networks* (the canonical detection study).
- The Honeynet Project — *Know Your Enemy: Fast-Flux Service Networks*.
- Passive DNS as a discipline — F. Weimer, *Passive DNS Replication* (the technique the recognition rests on).
- SIE / pDNS feeds and the general literature on bipartite domain–IP clustering and community detection.

See also [split-horizon DNS](@/academy/glossary/split-horizon-dns.md), the benign case of answering a
name differently by asker; and [onion routing and Tor](@/academy/glossary/onion-routing-tor.md), a
different concealment technique studied the same defensive way. The design context is the paper
[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
