+++
title = "Header hygiene"
description = "Stripping and rewriting the headers a reverse proxy forwards so a client cannot forge the trust the origin would otherwise believe — which headers are dangerous, the trusted-proxy chain and why appending is not the same as overwriting, host-header attacks, and how an operator proves the origin received only what the proxy set."
template = "page.html"
[extra]
lang = "en"
tags = ["headers", "reverse-proxy", "X-Forwarded-For", "spoofing", "trust-boundary"]
related = ["academy/glossary/routing/", "academy/glossary/bearer-mtls/", "academy/glossary/acl-grants/"]
[extra.translations]
cs = "academy/glossary/hygiena-hlavicek/"
+++
{% raw %}
## Perex

**Header hygiene** is the discipline a reverse proxy applies to the HTTP headers it forwards: it
**strips** the trust-bearing headers a client might have sent, **sets** its own from facts it alone
knows, and never lets a value a client typed reach the origin wearing the authority of a value the
proxy vouches for. The headers that say "this request came from address *X*", "this request is
already TLS", or "this caller is already authenticated" are exactly the headers a malicious client
will forge. If the proxy forwards them unmodified — or, worse, *appends* its own to the client's — the
origin reads the client's lie as the proxy's testimony. Header hygiene is the small, unglamorous
mechanism on which the edge's whole trust boundary rests.

## Why a forwarded header is a trust claim

An origin behind a proxy cannot see the real client directly; the connection it accepts is the
proxy's. So the origin learns facts about the client only from what the proxy *tells* it, and it tells
it through headers: `X-Forwarded-For` (the client's address), `X-Forwarded-Proto` (was the outer
connection HTTPS), `Forwarded` (the standardised combination, RFC 7239), and whatever application
header the origin uses to mean "already authorised". Each is a claim the origin is invited to trust.

The danger is that these are ordinary headers in an ordinary request, so a client can send them too. A
client that sets `X-Forwarded-For: 10.0.0.1` is asserting it is an internal machine; a client that
sets the app's trust header is asserting it is already authenticated. The origin has no way to tell a
value the proxy set from a value the client set — unless the proxy guarantees that the only such
values the origin ever sees are the ones the proxy wrote. That guarantee is header hygiene.

## The mechanism, step by step

1. **Strip on ingress.** Before routing, the proxy removes every trust-bearing header from the
   inbound request: `X-Forwarded-For`, `X-Real-IP`, `X-Forwarded-Proto`, `X-Forwarded-Host`,
   `Forwarded`, and any application header that carries authorisation meaning. A client-supplied copy
   is deleted, not kept.
2. **Set from proxy-known facts.** The proxy then sets those headers from facts it alone holds: the
   real peer address of the connection it accepted, the real scheme it terminated, the identity it
   authenticated. These are observations, not repetitions of the client's input.
3. **Overwrite, never append.** `X-Forwarded-For` is defined as a list so intermediaries can append.
   That is precisely the trap: appending preserves the client's forged first element, and a naive
   origin that reads "the first XFF entry" reads the forgery. At the trust boundary the proxy
   *overwrites* the header with a single value it vouches for, rather than appending to the client's.
4. **Hop-by-hop headers removed.** `Connection`, `Keep-Alive`, `Transfer-Encoding`, `Upgrade` and the
   headers `Connection` names are connection-scoped and must not be blindly forwarded — mishandling
   them is the root of request-smuggling classes of bug.

## The trusted-proxy chain and host-header attacks

Two refinements separate a merely correct strip rule from a hygienic edge.

**How many hops to trust.** `X-Forwarded-For` is a list precisely because a request can legitimately
cross several proxies, each appending the peer it saw. The real client address is then *the entry
added by the last untrusted hop* — which means the origin must know exactly how many trusted proxies
sit in front of it and count inward from the right, ignoring everything a client could have placed on
the left. Trusting the leftmost entry trusts the client; trusting a fixed offset from the right trusts
only the infrastructure the operator controls. On the edge the chain is short and known — the platform
router, then the slug — so the hygienic rule is the simplest of all: the first hop the operator
controls **overwrites** the header with the one address it observed, and nothing a client sent
survives.

**The Host header is a trust input too.** `Host` (and its forwarded cousin `X-Forwarded-Host`) decides
which site the request is for, which absolute URLs the application builds, and often which key a
response is cached under. If the origin echoes an attacker-chosen `Host` into a generated link — a
password-reset URL, say — or a cache stores a response under a poisoned key, the forged header has
reached past the proxy into application logic. At detection level the signature is the same shape as
every other hygiene failure: a value the client chose surviving into a place that should only ever
hold a value the operator fixed. The hygienic edge pins `Host` to what the origin expects rather than
forwarding whatever arrived, so the application never has to decide whether to trust it.

## A worked example

A client opens a plain request to the edge and includes a forged header:

> `X-Forwarded-For: 10.0.0.1`

intending the origin to believe the request originated on the internal network `10.0.0.0/8`. A
hygienic proxy, having accepted the TCP connection from public peer `203.0.113.77`, deletes the
client's header and sets its own:

> `X-Forwarded-For: 203.0.113.77`

The origin now reads the true public address. A proxy that *appended* instead would forward
`X-Forwarded-For: 10.0.0.1, 203.0.113.77`, and an origin trusting the leftmost entry would be fooled —
the client's lie survived. The difference between a secure edge and a spoofable one is the single word
*overwrite*.

## How it is recognised and analysed

Header hygiene is verified from the *origin's* seat, not the proxy's configuration. The test is to
send, from an external client, a request carrying a battery of forged trust headers, and to record at
the origin exactly which headers arrived and with what values. A hygienic edge shows the origin only
the proxy's own values; a leak shows a client-supplied value surviving. This is a positive-and-negative
pair: the legitimate value must arrive (the origin needs the real client address), and the forged
value must not. Because the only authoritative observation is what the origin received, the check
belongs at the origin, where the request finally lands.

The same reasoning extends to the authorisation header: a bearer token or an app trust header accepted
at the edge has, for now, no defined authorisation meaning at the origin
([bearer tokens and mTLS](@/academy/glossary/bearer-mtls.md) draws that line), so the hygienic default
is to strip any inbound copy and let the origin treat the leg as unauthenticated until a real identity
is bound. Understanding and verification, never an evasion recipe: the finding is a header that should
not have survived, and the fix is a strip rule.

## A diagram

<pre class="mermaid">
flowchart LR
  C["Client&lt;br/&gt;forges X-Forwarded-For: 10.0.0.1"]
  subgraph P["Reverse proxy — trust boundary"]
    S["Strip inbound trust headers&lt;br/&gt;(XFF, Proto, Host, Forwarded, auth)"]
    W["Set X-Forwarded-For: 203.0.113.77&lt;br/&gt;pin Host (overwrite, not append)"]
    S --&gt; W
  end
  O["Origin&lt;br/&gt;reads only the proxy's values"]
  C --&gt;|"request + forged headers"| S
  W --&gt;|"forwarded over overlay"| O
</pre>

<p class="fig-cap text-sm text-body-subtle">The strip-then-set boundary. Every trust-bearing header a
client sent is deleted and replaced with one the proxy observed; the single word that makes the edge
unspoofable is <em>overwrite</em>.</p>

## Its place in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the reverse proxy is a
*delivered* function, and header hygiene is named as part of what "reverse proxy" means in v1 —
alongside preserving WebSocket upgrade, SSE and cancellation. It is the mechanism that keeps the
proxy from becoming a *laundering* service for client-forged trust. The paper is careful that the
**gate**, not the proxy, is the security boundary: setting a flag like `BEHIND_PROXY=true` only tells
the app a proxy is in front of it; it adds no authorisation. Header hygiene is the other half of that
honesty — the proxy must not hand the gate, or the origin, a fact the client manufactured. It is a
direct application of the edge's [reverse proxy](@/academy/glossary/reverse-proxy.md) role and of
[deny by default](@/academy/glossary/deny-by-default.md): trust nothing inbound that the proxy did not
itself establish.

## Use it live

The edge and its overlay are coordinated by the Majordomus control plane, whose capabilities are
reachable as tools and as HTTP. The MCP tools are documented at [the MCP surface](@/docs/mcp.md) and
the registry at [the capability registry](@/docs/api-capabilities.md); the machine-readable contract
is the [OpenAPI document](/openapi.json); and the running delivery for a person is at [`/ui/`](@/docs/ui.md).

## How it is measured — tests and benchmarks

Header hygiene is measured from the origin's seat with a **forged-header battery**: an external client
sends a request carrying `X-Forwarded-For`, `X-Forwarded-Proto`, `X-Forwarded-Host`, `Forwarded`, a
chosen `Host`, and an app trust header, all set to attacker-chosen values, and the test records the
exact header set the origin received. The assertion is a positive-and-negative pair — the legitimate
value the proxy observed must arrive, and every forged value must be absent — so the measurable figure
is a leak count that must be zero across the battery. A companion request-smuggling differential
(front-end and back-end parsing the same bytes identically) belongs here too. The per-request cost of
stripping and setting headers is negligible and is *deferred* as a benchmark until there is a reason
to track it.

## Related work and references

- RFC 7239 — *Forwarded HTTP Extension* (the standard the `X-Forwarded-*` headers predate).
- RFC 9110 — *HTTP Semantics*, on hop-by-hop versus end-to-end headers.
- RFC 7230 §6.1 — connection-scoped header handling, the root of request-smuggling classes.
- OWASP — *HTTP Request Smuggling* and *Host header injection* (cache poisoning and password-reset
  poisoning), as threat background.

See also [reverse proxy](@/academy/glossary/reverse-proxy.md), whose boundary this enforces;
[bearer tokens and mTLS](@/academy/glossary/bearer-mtls.md), the identity the stripped headers must
not forge; [ACL grants](@/academy/glossary/acl-grants.md); and the paper
[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
