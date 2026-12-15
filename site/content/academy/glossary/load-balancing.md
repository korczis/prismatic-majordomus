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

## Strategies, briefly

The common strategies differ only in how they pick among backends assumed interchangeable:

- **Round-robin** — each backend in turn; simplest, ignores load.
- **Least-connections** — the backend with the fewest in-flight requests; adapts to uneven request
  cost.
- **Hashing / affinity** — a key (client address, session) is hashed to a fixed backend, so a
  client keeps landing on the same one; trades even spread for locality.
- **Weighted** — backends receive shares proportional to a declared capacity; the general case of
  which round-robin is the equal-weight instance.

None of these is a tutorial concern here; what matters is that each one *presumes* the backends are
equivalent, and each one is wrong the moment they are not.

## Health checks and failover

A balancer must decide which backends are healthy, and this is where the sharp edges are. A
**health check** probes each backend and removes an unhealthy one from rotation. Two failure modes
dominate:

- A **false "healthy"** — a backend that answers the probe but cannot serve real requests — sends
  live traffic into a hole, which is often worse than a backend cleanly marked down.
- An **unsafe retry on failover** — when a backend fails mid-request and the balancer replays the
  request on another — is only correct if the operation is **idempotent**. Replaying a
  non-idempotent *mutation* can execute it twice.

### Worked example — what may and may not be retried

Consider two requests to Majordomus through the edge:

- A **read** — "list the open issues". It has no side effect; if the first backend drops it,
  replaying it on a second backend is safe and the client is none the wiser.
- A **mutation** — "allocate the next ADR number" or "record a decision". It has a side effect; if
  the first backend may have performed it before the connection dropped, replaying it risks a
  *second* allocation or a duplicate record. The correct behaviour is **not** to retry blindly:
  return a true failure, or report an **unknown outcome** and let the client reconcile by id.

The rule the edge keeps is: a balancer may auto-retry only operations proven retry-safe; for
everything else, a clean error or an honest "unknown" beats a silent re-route.

## Why the edge defers it

The paper is explicit (§3.1 and §8): version one fronts **one** origin — the named runtime
*proton* — and backends are *not* interchangeable. Balancing therefore applies only to provably
retry-safe operations, and a true `503` or an `unknown_outcome` is sometimes the only correct
answer rather than a re-route that hides a problem or double-executes a mutation. Deferring load
balancing honestly means: it is named in the design, its semantics are stated, and it is **not**
claimed as delivered. The posture that makes "not yet decided" safe here is the same one that gates
the ingress — [deny-by-default](@/academy/glossary/deny-by-default.md): nothing is balanced,
re-routed or retried unless a decision says it is sound.

## A diagram

<pre class="mermaid">
flowchart TB
  C["Client request"]
  LB{"Load balancer&lt;br/&gt;pick a healthy backend"}
  B1["Backend A&lt;br/&gt;(interchangeable replica)"]
  B2["Backend B&lt;br/&gt;(interchangeable replica)"]
  B3["Backend C&lt;br/&gt;(interchangeable replica)"]
  H["Health probes&lt;br/&gt;remove the unhealthy"]
  NOTE["v1 of the edge: DEFERRED —&lt;br/&gt;a single named origin (proton),&lt;br/&gt;backends are NOT a pool"]
  C --&gt; LB
  LB --&gt;|"round-robin / least-conn / weighted"| B1
  LB --&gt; B2
  LB --&gt;|"failover (retry only if idempotent)"| B3
  H -.-&gt;|"marks down"| LB
  NOTE -.-&gt; LB
</pre>

<p class="fig-cap text-sm text-body-subtle">A load balancer in front of interchangeable backends,
with health probes and a failover arrow — and the note the edge design insists on: in v1 this is
deferred, because the one origin is not a pool. Failover may retry only operations proven
idempotent.</p>

## Its role in the edge design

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
- [The delivery UI](/ui/) — the interface a person opens.

## Related work and references

- HAProxy and Envoy documentation — L4 versus L7 balancing, health checking and outlier detection
  as implemented in production proxies.
- The idempotence and retry literature — why only safe/idempotent methods may be replayed, and the
  notion of an "at-most-once" versus "at-least-once" effect.
- The Model Context Protocol specification — cancellation and outcome semantics, which is what lets
  a client reconcile an unknown outcome by id rather than have it retried under it.

See also [reverse proxy](@/academy/glossary/reverse-proxy.md), the delivered mechanism load
balancing would sit beside; [deny-by-default](@/academy/glossary/deny-by-default.md), the posture;
and the paper [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
