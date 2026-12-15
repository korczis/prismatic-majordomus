+++
title = "Bearer tokens and mTLS"
description = "Two ways a request proves who it is: a bearer token proves possession — whoever holds the string is treated as the subject — while mutual TLS proves identity on both ends with certificates. The edge accepts one of them; why that is authentication, not yet authorisation at the origin."
template = "page.html"
[extra]
lang = "en"
tags = ["bearer", "mTLS", "authentication", "authorisation", "TLS"]
related = ["academy/glossary/header-hygiene/", "academy/glossary/ephemeral-auth-keys/", "academy/glossary/acl-grants/"]
[extra.translations]
cs = "academy/glossary/bearer-a-mtls/"
+++
{% raw %}
## Perex

A request that wants to be served has to answer one question before anything else: *who is asking?*
There are two common ways to answer it, and they prove very different things. A **bearer token** is
a string the caller presents — `Authorization: Bearer <opaque>` — and the server treats *whoever
holds it* as the subject. **Mutual TLS** (mTLS) is a TLS handshake in which both ends present a
certificate, so the client authenticates the server *and* the server authenticates the client,
against a known certificate authority. The distinction matters to the edge design because the two
answers carry different guarantees, and because answering "who" at the edge is not the same as
deciding "may they" at the origin. Conflating the two is the single most common way an edge looks
secure and is not.

## A bearer token proves possession

A bearer token is a *capability in a string*: its security model is "whoever bears it, may". The
server does not learn anything about the caller except that they hold a value the server once
issued or will accept. That has two consequences, and both are structural rather than incidental.

First, a bearer token is **replayable**: a copy is as good as the original, so a token captured from
a log, a proxy, a browser history or a misconfigured redirect grants the same access to whoever
captured it, for as long as it is valid. It must therefore be protected in transit and at rest the
way a password is — never logged, never placed in a URL, only ever sent over TLS.

Second, a bearer token **says nothing about the channel** it arrived on. The server cannot tell,
from the token alone, whether the connection is the one it was issued for. This is why a bearer that
the edge accepts has, on its own, no binding to the particular node, session or request effect — it
is a pass, not an identity.

## mTLS proves identity on both ends

Mutual TLS moves the proof into the transport. In an ordinary HTTPS handshake only the *server*
presents a certificate; the client checks it against a trusted CA and knows it reached the right
server. In mTLS the *client* also presents a certificate, and the server checks it against a CA it
trusts. When the handshake completes, each end has a cryptographic proof of the other's identity
that is **bound to the connection**: the private key never crosses the wire, so a captured transcript
cannot be replayed as a new authenticated session. Identity here is not a string the caller could
hand to someone else; it is possession of a key, demonstrated live.

The cost is operational: certificates must be issued, distributed, rotated and revoked, and a
revocation has to actually reach the checking end. mTLS answers "who" with far stronger evidence than
a bearer, at the price of a public-key infrastructure that someone has to run.

## Token binding, rotation, and when each is enough

The replay gap of a bare bearer can be narrowed without paying for full mTLS everywhere, and that is
what **token binding** does: the token is cryptographically tied to the channel or to a key the
client holds, so a copy lifted from a log cannot be presented from a different connection. Two public
mechanisms are worth naming. **Certificate-bound access tokens** (RFC 8705) bind the bearer to the
client certificate used in the TLS handshake, so the token is usable only on a connection that proves
the matching key — bearer convenience with an mTLS anchor. **DPoP** (RFC 9449) binds the token to a
key the client proves possession of on each request, which suits clients that cannot run mTLS. Both
turn "whoever holds the string" into "whoever holds the string *and* the key", which is most of the
replay problem solved.

**Rotation is the other half of keeping either credential honest.** A bearer should be short-lived
and refreshed, so a leaked token is valid only briefly; a long-lived bearer is a standing liability.
Certificates must be rotated before they expire, with an **overlap window** in which both the old and
the new are accepted, or a rotation becomes an outage; and whatever issues them must be able to
**revoke** — through a CRL, OCSP, or simply by issuing certificates short-lived enough that expiry
*is* the revocation. The recurring trap is a revocation that never reaches the checking end: a
credential is only as revoked as the slowest verifier believes it to be.

**When is a bearer enough, and when is mTLS required?** A bearer is acceptable when the value at risk
is bounded and the token is short-lived, carried only over TLS, never logged or placed in a URL, and
ideally channel-bound — a human session, a scoped API call, a low-stakes read. mTLS (or a bound token
that approximates it) is required when the identity must be a *machine* that survives capture of its
traffic, when both ends must authenticate each other, or when the effect is a high-value mutation
that a replayed request must not be able to trigger. The edge design accepts a bearer at the ingress
in v1 precisely because the accepted effect there is narrow; widening that effect is what would raise
the bar to a bound or mutual proof.

## A worked example

*Illustrative; the token and certificate values are invented to contrast the two proofs.*

A client calls the edge two ways. In the first,
`Authorization: Bearer k2f9…` is presented over TLS; the edge validates the token (a signature check
or an introspection call) and learns *the token is valid*. If that same string is pasted into a
second client on another machine, the edge accepts it identically — it has no way to tell the two
apart. In the second, the client opens a TLS connection presenting a certificate for
`CN=edge-prober, O=majordomus`; the edge's handshake verifies the chain to its CA and now knows *this
connection is that identity*, and a copy of the public certificate alone proves nothing without the
private key. The first answer is portable; the second is bound.

## Authentication at the edge is not authorisation at the origin

This is the honest open question the paper names, and the reason this page exists. A request that
authenticates at the edge has proved *who* it is to the edge. It has **not** thereby acquired any
authorisation at the origin. In version one the origin does not yet derive, from the edge's
accepted bearer, a decision about which capabilities that caller may invoke, on which project, with
which effect. The edge forwarding an authenticated request is not the origin authorising it.

Setting a flag such as `BEHIND_PROXY=true` does not close this gap: it only tells the origin a proxy
is in front of it. A real decision must **bind** caller identity to the capability being invoked, to
that capability's effect (does it read or does it write?), and to the project it touches — and it
must be made, or at least checked, where the effect actually happens. Until the origin makes that
binding, "authenticated at the edge" is a true statement about a narrower thing than it sounds.

## A diagram

<pre class="mermaid">
flowchart LR
  C["Client"]
  subgraph EDGE["PaaS edge"]
    V{"authenticate:&lt;br/&gt;bearer valid?&lt;br/&gt;or mTLS identity?"}
  end
  subgraph ORIGIN["Origin (homeserver)"]
    Z{"authorise:&lt;br/&gt;identity × capability&lt;br/&gt;× effect × project"}
    A["effect happens here"]
  end
  C --&gt;|"Authorization: Bearer … / client cert"| V
  V --&gt;|"authenticated (who)"| Z
  Z --&gt;|"authorised (may)"| A
  V -. "a 401 here ≠ proof nothing reached the origin" .-&gt; C
</pre>


## How it is recognised and analysed

The useful analysis is verification, not forgery. For a supervised system the questions are: *did
mutual authentication actually occur, or was it assumed?* For mTLS that means reading the negotiated
peer certificate chain from the connection and confirming it verified to the expected CA — not
trusting a header that *claims* a client cert was seen. For a bearer it means confirming the token
was validated (signature or introspection) and recording *what the validation proved* — validity is
not identity, and validity is not authorisation. The strongest check is a **negative probe**: a
request with no credential, or a tampered one, must be refused, and the refusal recorded, so that the
gate is shown to be load-bearing rather than presumed. A `401` at the edge is evidence the edge
stopped a request; it is not evidence the origin was never reached, which is why the gate's proof
needs origin-side correlation.

## Its role in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the edge terminates
the client connection, authenticates it, and forwards it to the origin over the overlay. Bearer and
mTLS are the two shapes that authentication can take at that boundary. The design keeps the claim
narrow on purpose: the edge proves *who*, [deny by default](@/academy/glossary/deny-by-default.md)
ensures an unproven caller gets nothing, [header hygiene](@/academy/glossary/header-hygiene.md)
stops a client forging the trust signals the origin might read, and
[ephemeral auth keys](@/academy/glossary/ephemeral-auth-keys.md) bound how long a *node's* own join
credential lives. What is still owed is the origin-side binding from an authenticated identity to an
authorised effect; naming that gap is part of keeping the design honest.

## Use it live

The control plane that mediates the edge is reachable as tools and as HTTP. The MCP tools are
documented at [the MCP surface](@/docs/mcp.md) and the registry at
[the capability registry](@/docs/api-capabilities.md); the machine-readable contract is the
[OpenAPI document](/openapi.json); and the running delivery for a person is at [`/ui/`](@/docs/ui.md).

## How it is measured — tests and benchmarks

The checks are verifications, never forgeries. The decisive one is a **negative probe**: a request
with no credential, and a request with a tampered one, must each be refused and the refusal recorded,
so the gate is shown to be load-bearing rather than presumed. For mTLS a test reads the *negotiated*
peer certificate chain from the connection and asserts it verified to the expected CA — never
trusting a header that merely claims a client certificate was seen. A replay test captures an
accepted bearer and replays it from a second client: a bare bearer is accepted identically
(demonstrating the gap this page describes), while a certificate-bound token is refused off its bound
connection. A rotation test asserts the old credential is refused after cutover and the overlap
window is honoured. The handshake cost of mTLS against bearer validation, and its contribution to the
cold start, are **not yet measured and *deferred*.**

## Related work and references

- RFC 6750 — *The OAuth 2.0 Authorization Framework: Bearer Token Usage*.
- RFC 8446 — *The Transport Layer Security (TLS) Protocol Version 1.3*, which specifies client
  authentication.
- RFC 7235 — *Hypertext Transfer Protocol (HTTP/1.1): Authentication*.
- RFC 8705 — *OAuth 2.0 Mutual-TLS Client Authentication and Certificate-Bound Access Tokens*, which
  binds a bearer to the TLS identity and so narrows the replay gap described above.
- RFC 9449 — *OAuth 2.0 Demonstrating Proof of Possession (DPoP)*, a per-request key binding for
  clients that cannot present a TLS client certificate.

See also [header hygiene](@/academy/glossary/header-hygiene.md), which stops a forged trust header;
[ACL grants](@/academy/glossary/acl-grants.md), the overlay's own who-may-reach-whom; and the paper
[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
