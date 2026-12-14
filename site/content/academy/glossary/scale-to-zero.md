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

**Worked example (illustrative).** Suppose a warm request on the direct path takes the paper's
nominal ~101 ms end to end. The same request arriving at a scaled-to-zero slug after an idle window
might add, illustratively: schedule 150 ms, image already cached so pull ≈ 0, boot 400 ms, overlay
warm 650 ms — about **1200 ms** of cold start before the first byte of real work, i.e. roughly
`1200 + 101 ≈ 1300 ms` for that one request, after which every subsequent request is warm again at
~101 ms. These numbers are a **model from stated assumptions, not a measurement**; the point they make
is structural: the cold start dwarfs the steady-state latency, so an average taken across warm and
cold requests is meaningless, and only a distribution that separates the two says anything useful.

## Why the origin must not scale to zero

The paper's reliability argument rests on the home origin (*proton*) being **continuously present**:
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
is the [OpenAPI document](/openapi.json); and the running delivery for a person is at [/ui/](/ui/).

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
