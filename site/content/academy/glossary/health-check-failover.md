+++
title = "Health check and failover"
description = "How an edge decides a backend is unhealthy and what it does next — why a false 'healthy' and an unsafe retry are each worse than an honest error, and why v1, with one origin, owes a correct 502 rather than a failover it does not have."
template = "page.html"
[extra]
lang = "en"
tags = ["health-check", "failover", "idempotency", "retries", "reliability"]
related = ["academy/glossary/scale-to-zero/", "academy/glossary/single-point-of-failure/", "academy/glossary/turn/"]
[extra.translations]
cs = "academy/glossary/kontrola-zdravi-a-prepnuti/"
+++
{% raw %}
## Perex

A **health check** is how an edge forms a belief about whether a backend can serve, and **failover**
is what it does when that belief turns negative — stop sending traffic to the unhealthy backend and
send it somewhere else. Both are easy to get subtly, dangerously wrong. A health check that reports
*healthy* when the backend cannot actually serve is worse than no check at all, because it routes real
traffic into a hole with confidence. A failover that **retries** a request the backend may have
already acted on can turn one failed write into two completed ones. The honest version of this
machinery knows what it does not know: it treats *healthy* as a claim that must keep being re-earned,
it retries only requests it is safe to retry, and when it has nowhere to fail over to it returns a
clear error rather than pretending.

## Active checks, passive checks, and what each can prove

There are two ways to learn a backend's health, and they prove different things.

- **Active probing** sends a synthetic request on a cadence — a cheap endpoint the backend answers
  only when it is genuinely able to serve. Its virtue is that it is independent of user traffic; its
  trap is that a probe can succeed while real requests fail, because the probe exercises less of the
  system (no auth, no database, a trivial path). A shallow health endpoint that returns `200` from a
  process that cannot reach its own dependencies is the canonical *false healthy*.
- **Passive outlier detection** watches real traffic and ejects a backend that starts erroring or
  slowing. Its virtue is that it measures exactly what users experience; its trap is that it needs
  real failures to notice, so the first wave of users are the detector.

A sound edge uses both: a meaningful active probe (one that touches the dependencies the backend
needs) to gate traffic, and passive detection to catch what the probe is too shallow to see.

## The retry trap: idempotency

Failover usually implies retry — if one backend failed, try another — and retry is only safe for an
**idempotent** request, one whose effect is the same whether it runs once or several times. A `GET`
is idempotent; a `PUT` to a fixed resource usually is; a `POST` that creates a record or moves money
usually is **not**. The dangerous case is the request that *timed out*: the edge does not know whether
the backend completed it before the connection dropped. Retrying it can double a non-idempotent
effect. So the rule is narrow: retry only methods declared idempotent, honour an idempotency key when
the client supplies one, and bound the attempts with a **retry budget** so a struggling backend is not
buried under retries that amplify its load — the mechanism that turns a brief wobble into a retry
storm and takes the whole path down.

## Liveness, readiness, startup — and retries that don't stampede

The single word "health" hides three different questions, and conflating them is a classic fault.

- **Startup probe** — *has it finished booting?* It gates the other two and must tolerate a slow cold
  start, so a backend that is merely still warming is not mistaken for one that is broken.
- **Readiness probe** — *can it serve a request this instant?* Its result gates traffic: a backend
  that fails readiness is taken out of rotation but **not** killed, so a momentary inability (a full
  connection pool, a dependency blip) sheds load and then recovers on its own.
- **Liveness probe** — *is it wedged beyond recovery?* A liveness failure **restarts** the process.
  The danger is a liveness probe that is secretly a readiness probe: it restarts a busy-but-healthy
  backend under load, turning a transient slowdown into a crash loop. A liveness check must test only
  that the process is not deadlocked, nothing deeper.

**Retries must back off and jitter, or they become the outage.** Immediate, fixed-interval retries
from many clients align into a synchronised wave that hits a recovering backend all at once.
**Exponential backoff** spreads each client's own attempts out in time; **jitter** — a random offset
added to each interval — de-synchronises the clients from one another so their waves never align.
Backoff and jitter together, bounded by the retry budget from the previous section, are what keep a
brief wobble from amplifying into a retry storm.

**Split-brain is the failure that failover itself can cause.** If two edges each decide the origin's
health independently they can disagree — one routes to backend A, the other to backend B — or, worse,
both "promote" a standby at once and two origins accept writes. The avoidance is a single
authoritative health view, or a **fencing token** that lets only one decider act on a promotion at a
time. In v1 this is moot — there is one origin and nothing to promote — but it is the precondition any
real failover design must meet before it is safe, which is part of why failover is deferred.

## A worked example

*Illustrative; the endpoint, interval and status codes stand in for the real policy, not a
measurement.*

An edge probes the origin every 5 s on `/__health` (which itself
checks the origin's database). Three consecutive failures (≈15 s) flip the belief to *unhealthy*. A
client's in-flight `GET /report/42` that fails is safe to retry — but with one origin there is nowhere
to retry *to*, so the edge returns `502 Bad Gateway`. A client's `POST /transfer` that timed out is
**not** retried, idempotency key or not, because its effect at the origin is unknown; the edge returns
`504 Gateway Timeout` and lets the client decide. Fifteen seconds of honest `502`s is a better outcome
than one silently duplicated transfer.

## A diagram

<pre class="mermaid">
flowchart TD
  PROBE["Active probe&lt;br/&gt;every 5 s"] --&gt; OK{"3 in a row&lt;br/&gt;failed?"}
  OK --&gt;|"no"| HEALTHY["Route traffic&lt;br/&gt;to origin"]
  OK --&gt;|"yes"| UNHEALTHY["Mark unhealthy"]
  UNHEALTHY --&gt; ALT{"Another healthy&lt;br/&gt;backend?"}
  ALT --&gt;|"yes (idempotent)"| FAILOVER["Fail over + retry"]
  ALT --&gt;|"no"| ERROR["Honest 502 / 504"]
</pre>


## How it is recognised and analysed

The thing to verify is that the check is **meaningful** and the retry policy is **safe**. A health
endpoint is analysed by asking what it actually exercises: does `/__health` fail when a dependency the
backend needs is down, or does it return `200` from an empty handler? The retry policy is analysed by
request method: which methods may be retried, is a client idempotency key honoured, and is there a
budget that caps amplification? For a supervised system the decisive evidence is a **fault-injection
probe** — deliberately make the backend unhealthy and confirm the edge stops routing to it and returns
the correct status, and deliberately time out a non-idempotent request and confirm the edge does
**not** retry it. This proves the safety property rather than assuming it, the same negative-evidence
discipline used throughout the design.

## Its role in the edge design

[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) is explicit that v1 has a
**single origin**, so there is nothing to fail *over to*: health checking still matters (it decides
whether to return a fast, honest error instead of hanging), but true failover is deferred until there
is more than one provably interchangeable backend — the same precondition that
[load balancing](@/academy/glossary/load-balancing.md) requires. Until then the edge's job is to detect
an unhealthy origin quickly and fail **cleanly**, not to invent redundancy it does not have. A path
that must fall back to the [DERP relay](@/academy/glossary/derp.md) or the
[TURN](@/academy/glossary/turn.md) relay when the direct path breaks is a related form of failover at
the transport layer, with the same requirement that the fallback be real, not assumed.

## Use it live

The edge and its overlay are coordinated by the Majordomus control plane, whose capabilities are
reachable as tools and as HTTP. The MCP tools are documented at [the MCP surface](@/docs/mcp.md) and
the registry at [the capability registry](@/docs/api-capabilities.md); the machine-readable contract
is the [OpenAPI document](/openapi.json); and the running delivery for a person is at [`/ui/`](@/docs/ui.md).

## How it is measured — tests and benchmarks

The properties under test are that the check is *meaningful* and the retry policy is *safe*, proven
by **fault injection** rather than assumed. One test takes down a dependency the backend needs and
asserts `/__health` fails (not a `200` from an empty handler); another makes the backend unhealthy
and asserts the edge stops routing to it and returns the correct status within the detection window.
A retry test times out a non-idempotent request and asserts the edge does **not** retry it, and that
a client idempotency key is honoured where it is supplied. A backoff test asserts successive retry
intervals grow and carry jitter, and that the retry budget caps total attempts. Detection latency is
a direct function of probe interval times the failure threshold and is measurable; true failover
correctness and split-brain behaviour are **not exercised in v1 — single origin, nothing to fail over
to — and are *deferred*.**

## Related work and references

- Envoy / HAProxy health checking and outlier detection — the active/passive model this page
  generalises.
- RFC 7231 — HTTP method safety and idempotency, the basis of the retry rule.
- The single-origin scoping is stated in
  [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), §3 and §8.

See also [scale-to-zero](@/academy/glossary/scale-to-zero.md), whose cold start a health check must
not mistake for a failure; [single point of failure](@/academy/glossary/single-point-of-failure.md),
which the single origin is; and [TURN](@/academy/glossary/turn.md), the transport-layer fallback.
{% endraw %}
