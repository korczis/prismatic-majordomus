+++
title = "Reverse proxy"
description = "A server that accepts a client's request and forwards it to an origin on the client's behalf — the role the exposed PaaS slug plays for the hidden home server — and what a correct one must preserve: TLS termination, header hygiene, WebSocket upgrade, SSE, cancellation and the Host/Origin/redirect handling real clients need."
template = "page.html"
[extra]
lang = "en"
tags = ["reverse-proxy", "ingress", "header-hygiene", "websocket", "edge"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/load-balancing/", "academy/glossary/deny-by-default/", "academy/glossary/overlay-tailnet/"]
[extra.translations]
cs = "academy/glossary/reverzni-proxy/"
+++
{% raw %}
## Perex

A **reverse proxy** is a server that accepts a client's request and forwards it to an *origin*
on the client's behalf, then returns the origin's response as if it had produced it. In the edge
design it is the single internet-facing process on the PaaS slug: it terminates the public
connection, authorises it, and relays it across the encrypted overlay to the home origin
(*homeserver*), which is never reachable directly. The origin stays hidden and keeps all state; the
proxy holds almost nothing and can be rebuilt from a declaration in minutes.

## Forward proxy versus reverse proxy

The two are mirror images, and conflating them is the first mistake to avoid. A **forward proxy**
acts for the *client*: a browser or a corporate gateway routes a user's outbound requests through
it, and the servers on the far side see the proxy, not the user. A **reverse proxy** acts for the
*server*: it sits in front of one or more origins, and the clients on the near side see the proxy,
not the origin behind it. The edge slug is unambiguously a reverse proxy — it fronts *homeserver*, it
is addressed by the public hostname, and clients never learn the origin's overlay address. The
distinction matters because the trust and authorisation questions are entirely different: a reverse
proxy is a thing the *origin's* operator deploys to control who reaches the origin, which is exactly
what the edge design needs.

## What a correct reverse proxy must preserve

A proxy that merely copies bytes is easy; a proxy that preserves the *semantics* real clients
depend on is the engineering. Each of the following is load-bearing, and dropping any one of them
silently breaks a real client of Majordomus:

- **TLS termination at the platform router.** The public TLS connection ends at the platform's
  edge router; the slug receives a decrypted request and is responsible for everything after. This
  is where the public attack surface is, and why the slug — not the origin — is the exposed box.
- **Header hygiene.** The proxy must strip or rewrite the headers a client could forge to
  manufacture trust the origin would otherwise believe: inbound `X-Forwarded-For`,
  `X-Forwarded-Proto` and `X-Forwarded-Host` are replaced with values the proxy itself asserts, and
  `Host`/`Origin` are rewritten to what the origin expects. A client that sends
  `X-Forwarded-For: 10.0.0.1` must not thereby appear to the origin as an internal caller.
- **WebSocket upgrade.** Cockpit's live channel is a WebSocket. The proxy must honour the
  `Upgrade: websocket` handshake and then relay frames in both directions for the life of the
  connection — and it must keep *origin control*, validating the `Origin` header rather than
  stripping it, because stripping it would disable the browser's own cross-origin protection.
- **Server-Sent Events.** The execution live channel streams events over SSE. The proxy must flush
  each event promptly and not buffer the stream to "complete" it, and it must respect idle
  behaviour so a long-lived stream is not reaped as a dead connection.
- **Request cancellation and result lookup.** When a client cancels, the cancellation must reach
  the origin so work stops; and because a dropped connection is not the same as a finished request,
  the result of an in-flight execution must remain retrievable by its id.
- **Correct Host/Origin/redirect handling.** A `3xx` from the origin that names an internal
  address must be rewritten to the public one, or the client follows it to nowhere.

### Worked example — one request, before and after hygiene

A client on the internet sends, among others:

```console
Host: edge.example.dev
Origin: https://edge.example.dev
X-Forwarded-For: 10.0.0.1          ← forged: the client is NOT internal
Authorization: Bearer <token>
```

After the proxy's hygiene, what crosses the overlay to the origin is:

```console
Host: origin.example              ← rewritten to what the origin serves
Origin: https://edge.example.dev   ← validated, preserved for cross-origin checks
X-Forwarded-For: 203.0.113.9       ← replaced with the real client address the proxy observed
Authorization: Bearer <token>      ← forwarded, but see "the gate is not the proxy" below
```

The forged `X-Forwarded-For` is overwritten, not trusted; the `Host` is normalised; the `Origin`
is kept so the origin can make its own cross-origin decision.

## The gate is not the proxy

A reverse proxy forwarding a request is **not** an authorisation model, and it is important to say
so plainly. Setting a flag such as `BEHIND_PROXY=true` tells the application that a proxy sits in
front of it — a fact about topology — and nothing more. The security boundary is the
**authorisation gate**, which must bind caller identity, the capability invoked, its effect (read
versus mutation), the target project and runtime, and validity with revocation, and must give the
*same* decision whether the request arrives over REST, over MCP, or through the execution wrapper.
That gate (issue I5155) is design-accepted but **not yet proven in production**, which is why the
public path is built dark: a bearer token the proxy forwards proves possession, not authorisation,
and until the gate exists it is "just bytes". The posture that makes a missing decision safe is
[deny-by-default](@/academy/glossary/deny-by-default.md); the whole argument is in the paper's
threat model.

## A diagram

<pre class="mermaid">
flowchart LR
  subgraph NET["Internet"]
    C["Client&lt;br/&gt;browser · curl · MCP client"]
  end
  subgraph EDGE["Reverse proxy — exposed slug"]
    direction TB
    T["TLS terminated&lt;br/&gt;(platform router)"]
    AUTH{"Authorise?&lt;br/&gt;identity · capability&lt;br/&gt;effect · project"}
    HY["Header hygiene&lt;br/&gt;+ Host / Origin rewrite"]
    T --&gt; AUTH
    AUTH --&gt;|"no / unknown"| DENY["401 — stops here"]
    AUTH --&gt;|"yes (owner, read in v1)"| HY
  end
  subgraph HOME["Home origin (homeserver), over the overlay"]
    O["Majordomus control plane"]
  end
  C --&gt;|"HTTPS request"| T
  HY --&gt;|"forwarded over WireGuard"| O
  O --&gt;|"response (upgrades/SSE preserved)"| C
</pre>

<p class="fig-cap text-sm text-body-subtle">The request path through the reverse proxy. The
authorise step is where an unauthorised request stops; everything past it preserves the upgrade,
the stream and the headers a real client needs. A <code>401</code> here is not by itself proof that
nothing reached the origin — see below.</p>

## Its role in the edge design

Of the functions the edge is sometimes said to collapse into one process, exactly **one** is
delivered in version one as an authenticated, authorised function: an **authenticated HTTP
ingress**. The reverse proxy is the *mechanism* of that ingress — it is how the one named function
is carried out — while the overlay transport underneath it is incidental and split-horizon DNS,
a NAT gateway and load balancing are explicitly deferred. The paper's §3.1 table states this
scoping precisely, so that the deferred functions are named rather than smuggled in. In short: the
reverse proxy is real and delivered; what makes it *safe* is the gate, which is not.

## How it is recognised and analysed

A reverse proxy is auditable by observation, which is what distinguishes a correct one from a lossy
one. The useful checks are behavioural and defensive: that a WebSocket upgrade survives the proxy
(the live channel stays open and bidirectional), that an SSE stream is flushed event by event and
not buffered, that a cancellation propagates and an in-flight result stays retrievable, and that no
forwarded header leaks a trust the client could forge. The decisive security observation is that a
`401` at the edge is **necessary but not sufficient**: it must be corroborated at the origin that
nothing executed, because a refusal that still reached the origin is a different fact from one that
did not. This is verification — proving the proxy preserves what it must and refuses what it must —
not a procedure for defeating anything.

## Use it live

The ingress the paper describes is the public face of the same Majordomus surfaces you can reach
directly: the MCP tools, the capability registry over HTTP, its OpenAPI contract, and the delivery
and operating interfaces.

- [The MCP surface](@/docs/mcp.md) — the tools attached clients call.
- [The capability registry](@/docs/api-capabilities.md) — every capability and the surfaces it
  reaches.
- [The OpenAPI document](/openapi.json) — the contract the JSON API and Swagger UI are generated
  from.
- [The delivery UI](@/docs/ui.md) and [the Cockpit](@/docs/cockpit.md) — the interfaces a person opens.

## Related work and references

- nginx, Envoy and HAProxy documentation — reverse-proxy behaviour, upgrade handling and header
  rewriting as implemented in widely deployed proxies.
- Cloudflare *Tunnel* and *Access* — a managed reverse proxy with an identity-aware access layer;
  the closest analogue to the edge, and the model for "auth at the edge".
- RFC 6455, *The WebSocket Protocol* — the upgrade a correct proxy must preserve.
- RFC 7230–7235, *HTTP/1.1 semantics* — message framing, forwarded headers and redirects.
- The Model Context Protocol specification — a proxy must speak MCP as a client does, carrying its
  session id, at a revision the origin supports.

See also [load balancing](@/academy/glossary/load-balancing.md), the deferred function the proxy is
*not*; [deny-by-default](@/academy/glossary/deny-by-default.md), the posture the gate rests on;
[the overlay/tailnet](@/academy/glossary/overlay-tailnet.md) the forwarded request crosses; and the
paper [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
