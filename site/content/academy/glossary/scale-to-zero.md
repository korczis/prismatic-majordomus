+++
title = "Scale-to-zero"
description = "A platform stopping a workload that has no traffic and starting it again on the next request — the saving it buys, the cold start it costs, and why the edge design accepts that cost for the exposed slug but refuses it for the home origin."
template = "page.html"
[extra]
lang = "en"
tags = ["scale-to-zero", "cold-start", "latency", "availability", "PaaS"]
related = ["academy/glossary/health-check-failover/", "academy/glossary/single-point-of-failure/", "academy/glossary/userspace-networking/"]
[extra.translations]
cs = "academy/glossary/skalovani-na-nulu/"
+++
{% raw %}
## Perex

**Scale-to-zero** is a platform behaviour: a workload that has received no traffic for some idle
window is **stopped** entirely — zero running replicas, zero compute billed — and is **started again**
when the next request arrives. The saving is real and sometimes dramatic: an endpoint that is used a
few times a day costs nothing in between. The cost is equally real and is paid by whoever sends the
first request after an idle period — the **cold start**, the time to schedule, pull, boot and warm the
workload before it can answer. Scale-to-zero is therefore not free availability; it is a trade of
steady-state cost against first-request latency, and the edge design makes that trade differently for
its two halves: the exposed slug may scale to zero, the home origin must not.

## What actually happens on a cold start

A warm workload answers from a process that is already running: the request meets an open socket and
a loaded application. A cold workload does not exist when the request arrives, so the request waits
while the platform does, in order:

1. **Schedule** — place the workload on a host with capacity.
2. **Pull** — fetch the image if it is not cached on that host.
3. **Boot** — start the container and the runtime.
4. **Warm** — run the application's own start-up: open the overlay client, redeem an
   [ephemeral auth key](@/academy/glossary/ephemeral-auth-keys.md), establish the path to the origin,
   fill caches and pools.

Only after the fourth step can the slug authorise and forward. For a slug whose network stack runs in
[userspace](@/academy/glossary/userspace-networking.md), step four includes bringing up `tailscaled`
and re-establishing overlay connectivity, which is not instantaneous. Each step is a distribution, not
a constant, and the tail is what hurts: a p99 cold start can be several times the median.

## Coalescing, keep-warm, and the probe problem

Three facts decide whether scale-to-zero is survivable in practice, and each is a design choice, not
a platform given.

**Request coalescing (queue-on-wake).** When a workload is at zero and several requests arrive at
once, a naive platform starts a cold copy for each — a self-inflicted thundering herd that multiplies
the very cost it was trying to save. A correct platform **coalesces**: the first request triggers one
boot, the rest are *queued on wake* and released to the single new instance when it signals ready.
The property to want is "N concurrent first requests cause one cold start, not N", and it is worth
confirming rather than assuming.

**Keep-warm strategies trade money back for tail latency.** The options form a spectrum. A minimum of
one always-on instance removes the cold start entirely and also removes the saving — it is no longer
scale-to-*zero*. A scheduled warmer (a periodic request, or provisioned/pre-warmed concurrency) keeps
an instance alive across the idle windows that matter while still scaling down overnight. Predictive
pre-warming boots ahead of expected traffic. Each buys a shorter tail with steady-state spend, and an
honest design states which point on the spectrum it chose and why.

**The probe problem is why a health check and scale-to-zero interact badly.** A health probe is
traffic. If an external prober hits a scaled-to-zero origin it either **wakes it on every probe** —
defeating the saving, because the thing is never allowed to sleep — or it must be answered without
waking the workload, in which case the probe is testing the platform's front door, not the
application. Worse, a *liveness* probe cannot distinguish "asleep (healthy, scaled to zero)" from
"dead (unhealthy)". This is the concrete reason the edge design forbids the origin to scale to zero:
a component that must be continuously probed for liveness cannot also be allowed to vanish for lack
of traffic. The interaction is examined from the checker's side in
[health check and failover](@/academy/glossary/health-check-failover.md).

## A worked example

*Illustrative; the timings are a model from stated assumptions, not a measurement.*

Suppose a warm request on the direct path takes the paper's
nominal ~101 ms end to end. The same request arriving at a scaled-to-zero slug after an idle window
might add, illustratively: schedule 150 ms, image already cached so pull ≈ 0, boot 400 ms, overlay
warm 650 ms — about **1200 ms** of cold start before the first byte of real work, i.e. roughly
`1200 + 101 ≈ 1300 ms` for that one request, after which every subsequent request is warm again at
~101 ms. These numbers are a **model from stated assumptions, not a measurement**; the point they make
is structural: the cold start dwarfs the steady-state latency, so an average taken across warm and
cold requests is meaningless, and only a distribution that separates the two says anything useful.

## Why the origin must not scale to zero

The paper's reliability argument rests on the home origin (*homeserver*) being **continuously present**:
it holds the control plane, the durable state and the long-lived overlay identity. If the origin
could be stopped for lack of traffic, every first request would pay a cold start measured not in
hundreds of milliseconds but in whatever it takes a stateful home server to recover — and, worse, the
origin going absent is a path outage, not a slow request. So the design is asymmetric on purpose. The
**edge slug** is disposable and may scale to zero: losing it costs a cold start, and a cold start is a
latency event, not a correctness event. The **origin** is not disposable and does not scale to zero:
its absence is an outage, and the design budgets for its availability directly rather than hiding the
cost in a first-request tax.

## A diagram

<pre class="mermaid">
flowchart LR
  REQ["First request&lt;br/&gt;after idle"] --&gt; SCHED["Schedule"]
  SCHED --&gt; PULL["Pull image&lt;br/&gt;(cached ≈ 0)"]
  PULL --&gt; BOOT["Boot runtime"]
  BOOT --&gt; WARM["Warm: overlay up,&lt;br/&gt;pools, caches"]
  WARM --&gt; ANSWER["Answer&lt;br/&gt;(now warm)"]
  ANSWER -.-&gt;|"subsequent requests"| ANSWER
</pre>


## How it is recognised and analysed

Scale-to-zero is recognised in the **shape** of the latency distribution, not its mean. A workload
that scales to zero shows a bimodal distribution: a tight warm mode and a long cold tail whose mass
tracks the idle windows. The useful analysis separates the two — tag each request as warm or cold
(the platform usually exposes a cold-start signal, or it can be inferred from a gap in the request
log) and report the modes independently. For a supervised system the honest statement is a pair of
numbers (warm p95, cold p95) and the rate of cold requests, never a single blended figure. A false
summary here is a classic way a system looks fast on a dashboard and feels slow to a user who happens
to send the request that pays for everyone else's idleness.

## Its role in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) the latency chart is an
*illustrative model* precisely because effects like cold start are not yet measured; this page is why
the model must distinguish warm from cold at all. Scale-to-zero is the reason the edge can be cheap
and the reason its first-request latency can be bad, and it is a contributor to the system's
[single points of failure](@/academy/glossary/single-point-of-failure.md): a slug that is at zero when
a request arrives is, for that request, momentarily absent. The design accepts this for the edge and
refuses it for the origin, and says which it is doing.

## Use it live

The edge and its overlay are coordinated by the Majordomus control plane, whose capabilities are
reachable as tools and as HTTP. The MCP tools are documented at [the MCP surface](@/docs/mcp.md) and
the registry at [the capability registry](@/docs/api-capabilities.md); the machine-readable contract
is the [OpenAPI document](/openapi.json); and the running delivery for a person is at [`/ui/`](@/docs/ui.md).

## How it is measured — tests and benchmarks

Scale-to-zero is measured in the *shape* of the latency distribution, never in a single mean. The
method tags each request as warm or cold — from the platform's cold-start signal, or inferred from a
gap in the request log — and reports the two modes independently: warm p95, cold p95, and the rate of
cold requests. A blended average across warm and cold requests is meaningless and is refused. A
coalescing test fires N concurrent requests at a cold workload and asserts exactly one cold start
occurred, not N. The figures in the paper's latency chart are an **illustrative model from stated
assumptions, not a measurement**; the real warm/cold distribution on the deployed slug, and the
steady-state-cost-against-cold-rate curve of each keep-warm strategy, are **not yet measured and
*deferred*.**

## Related work and references

- Knative, AWS Lambda, Fly.io Machines and Cloud Run — platforms whose scale-to-zero and cold-start
  behaviour this page generalises.
- The latency reasoning extends the paper's model in
  [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), §6.

See also [health check and failover](@/academy/glossary/health-check-failover.md), which decides when
an absent or slow backend should be routed around; [single point of failure](@/academy/glossary/single-point-of-failure.md),
which a scaled-to-zero component can briefly become; and
[userspace networking](@/academy/glossary/userspace-networking.md), whose warm-up is part of the cold
start.
{% endraw %}
