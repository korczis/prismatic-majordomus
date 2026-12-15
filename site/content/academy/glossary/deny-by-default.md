+++
title = "Deny by default"
description = "The security posture at the heart of the edge: nothing is reachable unless a decision says so, and a missing decision refuses. Authorization versus authentication, fail-closed behaviour, capability binding, blast-radius reasoning, and why the gate — not the proxy — is the boundary."
template = "page.html"
[extra]
lang = "en"
tags = ["deny-by-default", "authorization", "authentication", "fail-closed", "blast-radius"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/reverse-proxy/", "academy/glossary/load-balancing/"]
[extra.translations]
cs = "academy/glossary/vychozi-odepreni/"
+++
{% raw %}
## Perex

**Deny by default** is the posture that nothing is allowed unless an explicit decision allows it,
and — just as important — that the *absence* of a decision is a refusal, not a gap to be filled
permissively. It is the rule the edge's authorisation gate is built on, and the reason the public
path stays dark until that gate is proven: with deny-by-default, "not yet decided" is safe.

## The rule, stated precisely

A deny-by-default system answers every request by asking "is there a decision that permits exactly
this?" If there is, it allows; otherwise it refuses. The failure mode it is designed against is
the opposite default — allow-by-default — where anything not explicitly forbidden gets through, and
every new capability or surface silently enlarges what an attacker can reach.

<pre class="mermaid">
flowchart TB
  req["Request reaches the edge"]
  q{"Is there a decision&lt;br/&gt;that permits exactly this&lt;br/&gt;(identity · capability · effect · project)?"}
  allow["Forward to origin"]
  deny["Refuse (default)"]
  req --&gt; q
  q --&gt;|"yes, explicit allow"| allow
  q --&gt;|"no / unknown / not yet decided"| deny
</pre>

<p class="fig-cap text-sm text-body-subtle">Every request meets the same question; only an explicit,
exactly-matching allow passes. "Unknown" and "not yet decided" fall to the default, which is refusal.</p>

## Authorization, not authentication — fail-closed and capability binding

Deny-by-default only means something once two ideas it depends on are kept apart.
**Authentication** answers *who is calling* — it binds a request to an identity. **Authorization**
answers *whether that identity may do exactly this* — it binds the identity to a capability, an
effect, and a target. A request can be perfectly authenticated and still be refused; proving
possession of a valid token is not the same as being permitted the action. Conflating the two is
the classic way an "authenticated" surface quietly becomes an *authorised* one it never meant to be,
and it is exactly the line the edge paper draws between a forwarded bearer token (possession) and a
decision (permission).

**Fail-closed** is the behaviour that makes the default real under stress. When the thing that would
make the decision is unreachable — the policy store is down, the identity cannot be verified, the
rule is missing — a fail-closed system **refuses**, where a fail-open one would let the request
through "to avoid an outage". The edge's whole "dark until proven" stance is fail-closed: an error
anywhere in the authorisation path is a denial, never a pass-through, so an outage can cost
availability but never containment.

**Capability binding** is what keeps the decision precise rather than coarse. Rather than grant a
caller blanket access to a surface, the decision binds the *specific capability* invoked, its effect
(read versus mutation), and its target project and runtime — so a token that may read one project's
plan cannot thereby mutate another's. A request, in effect, carries *what it may do*, and the gate
checks that claim against policy rather than against mere presence on the wire. This precision is
what gives the blast-radius argument below its force.

## Where it bites in the edge design

**Discovery must not auto-grant exposure.** Finding that a surface or capability exists is not a
decision to expose it to the internet. A declaration marked merely "public" is a presentation
property — how a page describes itself — not an internet-exposure classification. Under
deny-by-default, exposure is decided by an explicit publication policy, and a capability added
without one does not enlarge the public surface. The acceptance test is concrete: adding a new
capability or a surface declaration, with no exposure policy, must not make anything newly
reachable.

**The gate, not the proxy, is the boundary.** A proxy that forwards everything it receives is not a
security boundary; it is a pipe. The boundary is the authorisation decision, which must bind
caller identity, the capability, its effect (read versus mutation), and the target project, and
must give the *same* answer across every projection of a capability — REST, MCP, and the execution
wrapper. Version one may permit only the owner, and only reads; that is a stated limit, not a
general permission model.

**Blast radius follows from it.** Because the default is refusal and every path is bound this
narrowly, a compromised edge cannot reach what no decision permits. The design states the maximum a
compromised edge can do — an authenticated proxy to one origin, within one owner's rights — and
deny-by-default is what makes that bound hold rather than hope.

## A worked example — four requests at the gate

An authorisation decision binds caller identity, the capability, its effect, and the target project
and runtime. In v1 the edge authorises only the owner, and only reads. Four illustrative requests:

<div class="overflow-x-auto" tabindex="0">

| Caller | Capability | Effect | Decision |
| --- | --- | --- | --- |
| owner | `plan status` | read | allow |
| owner | `plan transition` | mutation | refuse — v1 grants reads only |
| limited client | `plan status` of another project | read | refuse — not its project |
| anonymous | any | any | refuse — a missing decision denies |

</div>


The same capability must get the same decision whether it arrives over REST, over MCP, or through
the execution wrapper; a `401` at the edge is not evidence that nothing reached the origin, which is
why the gate's proof needs origin-side correlation.

## How it is recognised and analysed

Deny-by-default is verified, not asserted. The decisive evidence is the **negative probe**: attempt
an action that policy should refuse and confirm it is refused — an anonymous request to a sensitive
operation, a valid-but-limited token attempting a mutation, a request for another project — across
every projection of the same capability. A `401` at the edge is necessary but not sufficient: it
must be corroborated at the origin that nothing was executed, because a refusal that still reached
the origin is a different fact from one that did not. Analysis here is about proving the refusals
hold under the stated threats, which is understanding and testing — never a recipe for defeating
them.

## Use it live

The decision the gate makes is the registry's, and the registry is open in the running product: the
capability registry over [the JSON API](@/docs/api-capabilities.md) and [MCP](@/docs/mcp.md), its
contract the [OpenAPI document](/openapi.json), and the delivery rendered for a person at
[`/ui/`](@/docs/ui.md) and [`/cockpit/`](@/docs/cockpit.md). Each capability carries its effect (read versus mutation),
which is precisely the field a binding authorisation decision tests.

## How it is measured — tests and benchmarks

The honest measure of a deny-by-default system is a **negative-probe suite**: for each sensitive
capability, a test issues the requests policy should refuse — anonymous, wrong-project, and a
read-scoped token attempting a mutation — across REST, MCP and the execution wrapper, and asserts a
refusal each time, corroborated origin-side that nothing executed. A second, countable figure is
*exposure coverage*: the fraction of declared capabilities that carry an explicit exposure policy
versus those relying on the default, which should trend toward complete. The latency a binding
decision adds per request is a benchmark that belongs to the gate once it is in production, and is
*deferred* until then.

## Related work and references

- Saltzer & Schroeder, *The Protection of Information in Computer Systems* (1975) — "fail-safe
  defaults", the origin of the principle.
- NIST SP 800-207, *Zero Trust Architecture* — deny-by-default as a posture for networked systems.
- OWASP *Application Security Verification Standard* — access-control verification, including the
  distinction between authentication and authorization.
- The Model Context Protocol specification, for authorising the same capability across transports.

See the paper [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), whose
authorisation gate (I5155) is built on this posture and which stays dark until the gate is proven
in production; and [reverse proxy](@/academy/glossary/reverse-proxy.md) and
[ACL grants](@/academy/glossary/acl-grants.md), where the same refusal-by-default is applied at the
HTTP and the overlay layers.
{% endraw %}
