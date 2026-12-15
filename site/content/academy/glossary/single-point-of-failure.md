+++
title = "Single point of failure"
description = "A component whose loss takes the whole path down. Where the edge design concentrates risk — the single exposed slug, the relay on the relayed path, the one origin — and where it deliberately does not; and how a single point of failure is found rather than assumed."
template = "page.html"
[extra]
lang = "en"
tags = ["SPOF", "availability", "reliability", "failure-modes", "resilience"]
related = ["academy/glossary/scale-to-zero/", "academy/glossary/health-check-failover/", "academy/glossary/turn/"]
[extra.translations]
cs = "academy/glossary/jediny-bod-selhani/"
+++
{% raw %}
## Perex

A **single point of failure** (SPOF) is one component whose loss takes down the whole path that
depends on it: when it stops, everything downstream stops, no matter how healthy everything else is.
Naming the SPOFs of a design is not pessimism — it is the only honest way to state what the design's
availability actually rests on. The edge pattern in this academy deliberately *introduces* some
single points of failure in exchange for other properties, and refuses to introduce others. The
value of the term is that it turns "is this reliable?" into a concrete, checkable question: *list the
components on the path, and for each one ask what its loss costs.*

## A SPOF is a property of a path, not of a box

Reliability is not a number you can attach to a server; it is a property of the *path* a request
takes. A component is a SPOF **for a given path** if that path has no alternative that avoids it.
The same box can be a SPOF on one path and not on another: a relay is a SPOF for the relayed path and
irrelevant to the direct one. So the method is always: fix the path, enumerate its hops, and for each
hop ask whether the path survives its loss. A design with no SPOF on a path has, somewhere, a second
way to make every hop — which costs money and coordination, so it is a choice, not a default.

## Where the edge concentrates risk

The edge pattern makes some deliberate concentrations of risk, and the paper is explicit that they
are there:

<div class="overflow-x-auto rounded-base border border-default my-6" tabindex="0" role="region" aria-label="Edge components and whether each is a single point of failure in v1">
<table class="w-full min-w-[40rem] text-left text-sm">
<thead class="bg-neutral-secondary-soft font-mono text-xs uppercase tracking-wide text-body-subtle"><tr><th scope="col" class="px-4 py-3">Component</th><th scope="col" class="px-4 py-3">What its loss costs</th><th scope="col" class="px-4 py-3">SPOF in v1?</th></tr></thead>
<tbody class="divide-y divide-default">
<tr class="align-top"><td class="px-4 py-3 text-heading">The exposed slug (edge)</td><td class="px-4 py-3 text-body">No ingress at all; the origin is unreachable from the internet.</td><td class="px-4 py-3 font-mono text-xs">yes</td></tr>
<tr class="align-top"><td class="px-4 py-3 text-heading">The single origin</td><td class="px-4 py-3 text-body">Nothing to serve; the edge has nowhere to forward.</td><td class="px-4 py-3 font-mono text-xs">yes</td></tr>
<tr class="align-top"><td class="px-4 py-3 text-heading">The DERP relay</td><td class="px-4 py-3 text-body">Only the <em>relayed</em> path breaks; a direct path is unaffected.</td><td class="px-4 py-3 font-mono text-xs">path-only</td></tr>
<tr class="align-top"><td class="px-4 py-3 text-heading">The control plane</td><td class="px-4 py-3 text-body">No new introductions; established data-plane sessions continue.</td><td class="px-4 py-3 font-mono text-xs">partial</td></tr>
</tbody>
</table>
</div>

Two of these are accepted SPOFs in version one: a single slug and a single origin. That is a
deliberate scoping decision, not an oversight — balancing only ever applies to provably
interchangeable backends, and v1 has one of each. The relay is only a SPOF for the relayed path,
which is why a working *direct* path is a resilience property and not merely a latency one.

## Scale-to-zero and a single origin add risk, honestly

Two choices elsewhere in the design *increase* the availability risk, and the accounting has to admit
it. [Scale-to-zero](@/academy/glossary/scale-to-zero.md) means the edge may be stopped when idle, so the
first request after idle pays a cold start and, briefly, the edge is effectively unavailable while it
wakes. A single origin means there is no second backend to
[fail over](@/academy/glossary/health-check-failover.md) to; an unhealthy origin is an outage, not a
degraded mode. Neither is wrong — both buy real things — but a design that claimed high availability
while resting on a scaled-to-zero slug in front of a single origin would be claiming something it has
not built.

## Blast radius and the redundancy patterns that retire a SPOF

A SPOF is the start of the question, not the end; the next question is **blast radius** — how far the
failure spreads once the single point goes. Two components can each be a SPOF and yet differ wildly in
blast radius: losing the slug fails one path, while losing a credential, a shared host, a region or
the control plane can fail *many* paths at once because they are **shared fate**. Narrowing blast
radius is the work of **bulkheads** — isolating components so one failure cannot cascade into its
neighbours — and it is why the table above records not just *is it a SPOF* but *what its loss costs*.

Retiring a SPOF means adding a second way to make its hop, and the standard patterns differ in cost
and in what they demand:

- **Active–passive.** A standby takes over when the primary fails. Cheap to reason about, but the
  failover itself costs *detection + promotion* time, and the standby's readiness must be proven, not
  assumed.
- **Active–active.** Two or more members serve at once. It removes the failover delay but demands
  **provably interchangeable** members and a defence against
  [split-brain](@/academy/glossary/health-check-failover.md).
- **N+1 / N+k.** Enough spare capacity to absorb one (or k) losses without the survivors overloading
  — redundancy sized to the load, not merely to the count.
- **Quorum.** An odd-sized set that stays correct as long as a majority survives, the pattern for
  state that must not split.

Every one of these needs members that are genuinely interchangeable, which is exactly the
precondition v1 does not yet meet — and so the single-slug and single-origin SPOFs are **named and
their mitigation marked *deferred*** rather than quietly papered over. That honesty is the point: a
named SPOF with a deferred mitigation is a truthful design a reader can plan around; an *unnamed* one
is a latent outage waiting to surprise someone. The table on this page is that honesty made legible.

## A worked example

*Illustrative; the hops and their SPOF status are read from the v1 topology, not from a measurement
of uptime.*

Trace one request and mark each hop that is a SPOF for it. A
client reaches the slug over HTTPS (the slug is a SPOF — no slug, no ingress); the slug authenticates
and forwards over the overlay; if the direct path is open, the origin is the next and only other SPOF;
if the direct path is blocked and the request goes via the relay, the relay joins the list for *this*
request. So the relayed path has three SPOFs (slug, relay, origin) and the direct path has two (slug,
origin). The honest headline availability is bounded by the *product* of the per-hop availabilities on
whichever path is in use — which is why removing the relay from the common case, by keeping a direct
path healthy, is worth as much to availability as to latency.

## A diagram

<pre class="mermaid">
flowchart LR
  C["Client"]
  S["Edge slug&lt;br/&gt;(SPOF)"]
  R(["DERP relay&lt;br/&gt;(SPOF for relayed path)"])
  O["Origin (homeserver)&lt;br/&gt;(SPOF)"]
  C --&gt; S
  S --&gt;|"direct path"| O
  S -. "relayed path (adds a SPOF)" .-&gt; R
  R -.-&gt; O
</pre>


## How it is recognised and analysed

A SPOF is found, not guessed, by two complementary methods. **Dependency analysis** walks the path
statically: list every component a request touches, and for each one ask whether an alternative
exists — the answer is read from the topology, not from optimism. **Fault injection** proves it
dynamically: a *negative probe* removes or blocks a component on purpose and records what breaks and
how far the blast radius reaches. The negative probe is the honest test, because a design is only
known to tolerate a loss once the loss has been simulated and the system observed to degrade the way
the design claimed — the same discipline the overlay uses for reachability, where a forbidden path is
proven to fail rather than assumed to. For a supervised system this is understanding and proof of
resilience, never an invitation to cause an outage in production.

## Its role in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the SPOF accounting is
part of what keeps the design from over-claiming. The relay, [TURN](@/academy/glossary/turn.md) and the
generalised [DERP relay](@/academy/glossary/derp.md) exist precisely so that the loss of a *direct* path
is not the loss of connectivity — the relayed path is the design's answer to one failure mode even as
it introduces another SPOF of its own.
[Load balancing](@/academy/glossary/load-balancing.md) is the mechanism that would retire the
single-origin SPOF, and it is deferred until there is a provably interchangeable second origin to
balance across. The design states which SPOFs it accepts and why, rather than claiming it has none.

## Use it live

The control plane that coordinates the edge and its overlay is reachable as tools and as HTTP. The
MCP tools are at [the MCP surface](@/docs/mcp.md) and the registry at
[the capability registry](@/docs/api-capabilities.md); the machine-readable contract is the
[OpenAPI document](/openapi.json); and the running delivery for a person is at [`/ui/`](@/docs/ui.md). The
dependency walk this page describes is itself a graph — components as nodes, "depends on" as edges —
and the path and reachability reasoning over it can be explored interactively in the
[algoglyph graph workbench](https://korczis.github.io/algoglyph/#/graph).

## How it is measured — tests and benchmarks

A SPOF is found by two complementary methods and then checked, not asserted. **Dependency analysis**
walks the path statically — list every component a request touches and, for each, read from the
topology whether an alternative exists — which yields the candidate SPOFs and their blast radius.
**Fault injection** proves the list dynamically: a negative probe removes or blocks one component on
purpose and records what breaks and how far the damage reaches, confirming the design degrades the
way it claimed. The honest availability headline is bounded by the **product** of the per-hop
availabilities on the path in use, so the method measures each hop rather than asserting the product.
Per-hop availability and mean-time-to-recover figures for the deployed slug, relay and origin are
**not yet measured and *deferred***; the accounting here is structural and its numbers illustrative.

## Related work and references

- *Patterns for Fault Tolerant Software* — the standard vocabulary for redundancy, failover and
  bulkheading that SPOF analysis draws on.
- RFC 2119 — the "MUST/SHOULD" language in which availability requirements are usually stated.
- The reachability discipline of the paper's threat model (§4), where a forbidden path is proven to
  fail with a negative probe — the same method applied to resilience.

See also [scale-to-zero](@/academy/glossary/scale-to-zero.md) and
[health check and failover](@/academy/glossary/health-check-failover.md), the two design choices whose
availability cost this page accounts for; and the paper
[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
