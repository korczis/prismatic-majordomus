+++
title = "Load balancing"
description = "Spreading requests across interchangeable backends — and why the edge design refuses to treat non-interchangeable runtimes as a pool: v1 fronts a single named origin, balancing applies only to provably retry-safe operations, and a true 503 or an unknown outcome is sometimes the only correct answer."
template = "page.html"
[extra]
lang = "en"
tags = ["load-balancing", "health-check", "failover", "idempotence", "deferred"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/reverse-proxy/", "academy/glossary/deny-by-default/"]
[extra.translations]
cs = "academy/glossary/vyvazovani-zateze/"
+++
{% raw %}
## Perex

**Load balancing** spreads requests across several backends so that no one of them carries the
whole load and the failure of one does not take the service down. It is a standard function of a
front-end proxy — and in the edge design it is deliberately **deferred, not delivered**. Version one
fronts a single named origin; it does not treat runtimes as an interchangeable pool, because they
are not. Naming load balancing as deferred, rather than quietly implying it, is part of the paper's
honesty about what the edge is and is not.

## What balancing assumes

Every load balancer rests on one assumption that is easy to leave unstated: **interchangeability**.
A request may be sent to *any* healthy backend and will get an equivalent answer, because the
backends are replicas of one stateless service. When that holds, spreading requests is free
correctness and better throughput. When it does not hold — when backends are distinct runtimes with
distinct state, distinct projects, or distinct effects — "balancing" silently becomes *routing a
request to the wrong place*, and the equivalent-answer promise is broken. The edge design will not
grant interchangeability by default, so it will not balance by default.

## Selection strategies, from round-robin to consistent hashing

The common strategies differ only in how they pick among backends assumed interchangeable, and the
choice trades evenness of spread against locality and tolerance of a changing pool:

- **Round-robin** — each backend in turn; simplest, ignores load, assumes equal cost and capacity.
- **Least-connections** — the backend with the fewest in-flight requests; adapts to uneven request
  cost without having to model it.
- **Weighted** — backends receive shares proportional to a declared capacity; round-robin is its
  equal-weight instance.
- **Hashing / affinity** — a key (client address, session) is hashed to a fixed backend so a client
  keeps landing on the same one; trades even spread for locality and cache warmth.

Plain modulo hashing has a fatal property once the pool can change: adding or removing one backend
remaps almost every key, dumping caches and breaking affinity across the board. The techniques that
repair it are the advanced core of the subject, and all three minimise *disruption* — how many keys
move when membership changes:

- **Consistent hashing** places both backends and keys on one hash ring; a key is served by the next
  backend clockwise, so adding or removing a backend remaps only the keys in its arc — roughly `1/N`
  of them — rather than all of them. Virtual nodes (several ring positions per backend) smooth out
  the otherwise lumpy spread. It is the standard answer to "keep affinity stable while the pool
  changes."
- **Rendezvous (highest-random-weight) hashing** scores every `(key, backend)` pair with a hash and
  picks the highest-scoring backend. It needs no ring, gives the same minimal-disruption property,
  and weights cleanly by capacity — at the cost of scoring every candidate per lookup.
- **Maglev hashing** builds a fixed-size lookup table that is both evenly balanced and nearly
  disruption-free when a backend drops; the trade is a larger precomputed table for `O(1)` lookup,
  which is why it is favoured at very high request rates where per-lookup scoring is too costly.

**Health-aware steering** sits on top of any of these. Rather than treat "in rotation" as a binary,
a mature balancer biases *away* from slow or erratic backends while they recover: *outlier
detection* ejects a backend whose error or latency rate crosses a threshold and re-admits it
tentatively; an *EWMA* of each backend's latency lets the balancer prefer the consistently faster
ones; and *power-of-two-choices* samples two backends at random and sends the request to the less
loaded of the pair — a cheap approximation of least-connections that avoids the herd effect of every
request stampeding onto the single "best" backend at once.

## Health checks and failover

A balancer must decide which backends are healthy, and this is where the sharp edges are. A
**health check** probes each backend and removes an unhealthy one from rotation. Two failure modes
dominate:

- A **false "healthy"** — a backend that answers the probe but cannot serve real requests — sends
  live traffic into a hole, which is often worse than a backend cleanly marked down.
- An **unsafe retry on failover** — when a backend fails mid-request and the balancer replays the
  request on another — is only correct if the operation is **idempotent**. Replaying a
  non-idempotent *mutation* can execute it twice.

Idempotence is therefore not a detail of the retry logic; it is the *precondition* for failover to
be safe at all. A balancer that cannot tell a read from a mutation cannot retry anything without
risking a double effect, which is exactly why the edge reads each call's effect from the registry
before it would ever consider a replay.

## A worked example — what may and may not be retried

Consider two requests to Majordomus through the edge:

- A **read** — "list the open issues". It has no side effect; if the first backend drops it,
  replaying it on a second backend is safe and the client is none the wiser.
- A **mutation** — "allocate the next ADR number" or "record a decision". It has a side effect; if
  the first backend may have performed it before the connection dropped, replaying it risks a
  *second* allocation or a duplicate record. The correct behaviour is **not** to retry blindly:
  return a true failure, or report an **unknown outcome** and let the client reconcile by id.

The rule the edge keeps is: a balancer may auto-retry only operations proven retry-safe; for
everything else, a clean error or an honest "unknown" beats a silent re-route.

## Why the edge defers it — and what would make it built

The paper is explicit (§3.1 and §8): version one fronts **one** origin — the named runtime
*homeserver* — and backends are *not* interchangeable. Balancing therefore applies only to provably
retry-safe operations, and a true `503` or an `unknown_outcome` is sometimes the only correct
answer rather than a re-route that hides a problem or double-executes a mutation. Deferring load
balancing honestly means: it is named in the design, its semantics are stated, and it is **not**
claimed as delivered. The posture that makes "not yet decided" safe here is the same one that gates
the ingress — [deny-by-default](@/academy/glossary/deny-by-default.md): nothing is balanced,
re-routed or retried unless a decision says it is sound.

Deferred is not permanent. Turning balancing from *deferred* to *built* needs four things to become
true and demonstrable, not assumed: (1) a **declared set of equivalent backends** — more than one
runtime that provably returns the same answer for the same request; (2) **per-capability retry
safety** read from the registry's effect (read versus mutation), so the balancer knows what it may
replay; (3) **health checks that catch the false-healthy** backend rather than only the dead one;
and (4) an **outcome protocol** that lets a client reconcile an unknown result by id instead of
having it silently retried. Until those hold, there is nothing honest to balance.

## A diagram

<pre class="mermaid">
flowchart TB
  C["Client request"]
  LB{"Load balancer&lt;br/&gt;pick a healthy backend"}
  B1["Backend A&lt;br/&gt;(interchangeable replica)"]
  B2["Backend B&lt;br/&gt;(interchangeable replica)"]
  B3["Backend C&lt;br/&gt;(interchangeable replica)"]
  H["Health probes&lt;br/&gt;remove the unhealthy"]
  NOTE["v1 of the edge: DEFERRED —&lt;br/&gt;a single named origin (homeserver),&lt;br/&gt;backends are NOT a pool"]
  C --&gt; LB
  LB --&gt;|"round-robin / least-conn / weighted"| B1
  LB --&gt;|"consistent / rendezvous / Maglev hash"| B2
  LB --&gt;|"failover (retry only if idempotent)"| B3
  H -.-&gt;|"marks down / ejects outliers"| LB
  NOTE -.-&gt; LB
</pre>

<p class="fig-cap text-sm text-body-subtle">A load balancer in front of interchangeable backends,
with health probes and a failover arrow — and the note the edge design insists on: in v1 this is
deferred, because the one origin is not a pool. Failover may retry only operations proven
idempotent.</p>

## Its place in the edge design

In the paper's table of edge functions, load balancing is **named but deferred** — one of the
functions the edge is *not* delivering in v1, stated so it is not smuggled in. Deferring it
honestly is itself a design act: it records what interchangeability the edge does not yet have and
what would have to be true (retry-safe operations, declared equivalent backends) before balancing
could be turned on. Seen abstractly, choosing a backend is a **cost-based selection over a weighted
graph** — the same shape as shortest-path search, where each candidate carries a cost and the
cheapest viable one wins. The algorithms that make that selection concrete are explorable in
[algoglyph](https://korczis.github.io/algoglyph/#/p/dijkstra), and the trade-off between a greedy
and an informed search is shown side by side in its
[pathfinding comparison](https://korczis.github.io/algoglyph/#/p/pathfinding-compare).

## How it is recognised and analysed

Balancing is observable at the front end: which backend served a request, which were marked down,
and whether a failover occurred. The security-relevant analysis is defensive and concrete — confirm
that a non-idempotent call is **never** auto-retried, that a false-healthy backend is detected
rather than fed live traffic, and that a true failure is reported as a failure (or an honest
unknown) instead of re-routed into silence. As elsewhere, this is verification of stated behaviour
under stated conditions, not a recipe for inducing misbehaviour.

## Use it live

- [The MCP surface](@/docs/mcp.md) — the tools attached clients call.
- [The capability registry](@/docs/api-capabilities.md) — every capability, with its effect (read
  versus mutation), which is exactly what decides whether a call is retry-safe.
- [The OpenAPI document](/openapi.json) — the contract the JSON API is generated from.
- [The delivery UI](@/docs/ui.md) — the interface a person opens.
- [The algoglyph pathfinding comparison](https://korczis.github.io/algoglyph/#/p/pathfinding-compare)
  — backend selection as a cost-based search, run interactively.

## How it is measured — tests and benchmarks

Because balancing is deferred, most of its numbers are honestly *deferred* too — there is no pool to
measure. What *is* testable today is the safety precondition: a test reads each capability's effect
from the registry and asserts that a non-idempotent (mutation) call is never auto-retried on
failover, and that a backend which answers a probe but fails real work would be drained rather than
fed traffic. The figures that would exist once balancing is *built* — spread evenness (the
coefficient of variation of load across backends), failover latency, and the fraction of keys
remapped on a membership change under consistent versus modulo hashing — are named here as the
intended method, to be measured against a real pool rather than invented. All three remain
*deferred*.

## Related work and references

- HAProxy and Envoy documentation — L4 versus L7 balancing, health checking and outlier detection
  as implemented in production proxies.
- D. Karger et al., *Consistent Hashing and Random Trees* — the ring construction that bounds how
  many keys move when the pool changes.
- D. Thaler & C. Ravishankar, *Using Name-Based Mappings to Increase Hit Rates* — rendezvous
  (highest-random-weight) hashing.
- D. Eisenbud et al., *Maglev: A Fast and Reliable Software Network Load Balancer* — the lookup-table
  scheme for high request rates.
- M. Mitzenmacher, *The Power of Two Choices in Randomized Load Balancing* — why sampling two
  backends avoids the herd effect.
- The idempotence and retry literature — why only safe/idempotent methods may be replayed, and the
  notion of an "at-most-once" versus "at-least-once" effect.
- The Model Context Protocol specification — cancellation and outcome semantics, which is what lets
  a client reconcile an unknown outcome by id rather than have it retried under it.

See also [reverse proxy](@/academy/glossary/reverse-proxy.md), the delivered mechanism load
balancing would sit beside; [deny-by-default](@/academy/glossary/deny-by-default.md), the posture;
and the paper [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
