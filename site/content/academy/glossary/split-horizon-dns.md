+++
title = "Split-horizon DNS"
description = "Serving a different answer for the same name depending on who is asking, so an internal caller reaches the origin directly and an external one reaches the edge — why it is powerful, why it is deferred in v1, and how a passive-DNS observer recognises that two horizons disagree."
template = "page.html"
[extra]
lang = "en"
tags = ["DNS", "split-horizon", "resolver", "routing", "passive-DNS"]
related = ["academy/glossary/routing/", "academy/glossary/dns-fast-flux/"]
[extra.translations]
cs = "academy/glossary/dns-s-delenym-horizontem/"
+++
{% raw %}
## Perex

**Split-horizon DNS** (also *split-view* DNS) is the practice of answering a query for the *same
name* with a *different record* depending on who asked — typically on which network or resolver the
query arrived from. The canonical use is to let an internal client resolve `app.example.org` to the
origin's private overlay address and reach it in one hop, while an external client resolving the
identical name gets the public edge address and is routed through the authenticated slug. One name,
two truths, chosen by the asker's vantage point. In the edge design it is the natural way to avoid
sending internal traffic out to the public edge and back, but it is **deferred in v1**: a name that
means two things is a name that can leak or contradict itself, and that needs its own semantics and
evidence before it is trusted.

## One name, two answers

Ordinary DNS treats a name as a single global fact: whoever asks `app.example.org`, the authoritative
server returns the same address. Split-horizon breaks that assumption deliberately. The resolver (or
the authoritative server behind it) is configured with two or more *views*, each a complete zone, and
a *client-classification* rule — usually the source address of the query, sometimes the resolver
identity or a tag — that selects the view. The internal view answers with the overlay address; the
external view answers with the edge address, or withholds the name entirely.

The appeal is routing economy. Without split-horizon, an internal client that only knows the public
name must send its request to the public edge, be authenticated there, and be forwarded back across
the overlay to an origin that was two hops away on the same tailnet — a hairpin. With split-horizon,
the internal client resolves straight to the origin and the edge is bypassed for traffic that never
needed it. The cost is that the name is no longer a single fact, and the two facts can drift apart.

## The mechanism, step by step

1. **Two zones for one name.** The authoritative configuration carries an *internal* zone and an
   *external* zone, each defining `app.example.org`. The records differ: internal → the overlay
   address; external → the edge address (or `NXDOMAIN`).
2. **A classifier.** Each incoming query is classified — most often by source subnet (`match-clients`
   in BIND, a *view* in Unbound, a tailnet resolver versus the public resolver) — and routed to the
   zone its class owns.
3. **A per-view TTL.** Each answer carries a time-to-live. A short TTL keeps the two views from
   diverging for long in a cache; a long TTL risks a client holding the wrong horizon's answer after
   a cutover.
4. **A default-deny edge.** The external view should answer only the names that are *meant* to be
   public. A name that exists only internally must not be resolvable from outside, or its mere
   existence (and often its address) leaks.

**Worked example (illustrative).** The overlay resolver (reached from `100.64.0.0/10`, the tailnet
range) is asked for `app.example.org` and answers:

> `app.example.org.  A  100.96.0.12   (TTL 30)`  — the origin's overlay address

The public resolver is asked the identical name and answers:

> `app.example.org.  A  203.0.113.50  (TTL 300)`  — the edge slug's public address

An internal client therefore opens a direct overlay connection to `100.96.0.12`; an external client
reaches `203.0.113.50`, is authorised at the edge, and is forwarded on. Nothing in the name told
either client which answer it would get; only its vantage point did.

## How it is recognised and analysed

Split-horizon is, by construction, invisible from any single vantage point — which is exactly why it
is interesting to a defender. A passive-DNS dataset aggregates observed answers for a name across many
resolvers and over time. When the *same* name is observed resolving to two disjoint address sets that
correlate with the *observer's* position — one set only ever seen from inside, another only from
outside — that disagreement is the signature of a split horizon. The analysis is cluster-and-compare:
group observations by answer, then by vantage, and look for a partition that the name itself does not
explain.

For a supervised system the useful posture is *verification*, not surprise: the two horizons are a
declared fact, and the check is that each view answers only what it should. The external view is
probed from outside and must **not** resolve internal-only names (a negative probe — attempting a
resolution that policy forbids and recording that it fails); the internal view is probed from the
overlay and must resolve the origin directly. A horizon leak — an internal name answered on the
external view — is a finding, read the same way the [ACL grants](@/academy/glossary/acl-grants.md)
are read: effective behaviour confirmed by a probe, never assumed from configuration. The structural
question "which clients reach which answer" is a reachability partition over a graph, the kind of
grouping explored interactively at
[algoglyph](https://korczis.github.io/algoglyph/#/graph).

## A diagram

<pre class="mermaid">
flowchart LR
  subgraph IN["Internal vantage — overlay"]
    IC["Internal client"]
    IR["Overlay resolver&lt;br/&gt;(internal view)"]
  end
  subgraph OUT["External vantage — public internet"]
    EC["External client"]
    ER["Public resolver&lt;br/&gt;(external view)"]
  end
  O["Origin&lt;br/&gt;100.96.0.12"]
  E["Edge slug&lt;br/&gt;203.0.113.50"]
  IC --&gt;|"app.example.org?"| IR
  IR --&gt;|"A 100.96.0.12 (TTL 30)"| IC
  IC --&gt;|"direct"| O
  EC --&gt;|"app.example.org?"| ER
  ER --&gt;|"A 203.0.113.50 (TTL 300)"| EC
  EC --&gt;|"authorised"| E
  E --&gt;|"forwarded over overlay"| O
</pre>


## Its role in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), split-horizon DNS is
listed among the edge functions that are **deferred**, not delivered. The reason is exactly its
power: answering a name differently for internal and external callers "needs its own semantics and
evidence." A name that means two things multiplies the ways the system can be wrong — a cache that
carries one horizon's answer into the other, an internal name that leaks to the public view, a
cutover during which the two views disagree — and each of those is a failure mode the paper is not yet
prepared to claim is handled. Until a horizon has a verified default-deny external view and a probe
proving it, the design routes everything through the one named, authorised function at the edge and
accepts the hairpin. The honest position is that split-horizon is desirable and unbuilt, which is why
it is named here rather than smuggled in. It sits next to [routing](@/academy/glossary/routing.md):
both decide *where a request goes*, one by name resolution and one by host and path.

## Use it live

The edge and its overlay are coordinated by the Majordomus control plane, whose capabilities are
reachable as tools and as HTTP. The MCP tools are documented at [the MCP surface](@/docs/mcp.md) and
the registry at [the capability registry](@/docs/api-capabilities.md); the machine-readable contract
is the [OpenAPI document](/openapi.json); and the running delivery for a person is at [/ui/](/ui/).

## Related work and references

- RFC 1034 / RFC 1035 — *Domain Names — Concepts and Facilities / Implementation and Specification*.
- RFC 8499 — *DNS Terminology* (the vocabulary of views, zones and resolvers).
- BIND 9 *views* and Unbound *views* — the two common implementations of client-classified answers.
- RFC 9076 — *DNS Privacy Considerations*, on what a resolver observer can and cannot infer.

See also [routing](@/academy/glossary/routing.md), which decides where a resolved request goes;
[DNS fast-flux](@/academy/glossary/dns-fast-flux.md), the adversarial cousin a passive-DNS observer
studies with the same tools; and the paper
[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), which defers this function.
{% endraw %}
