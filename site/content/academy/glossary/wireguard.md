+++
title = "WireGuard"
description = "The modern VPN protocol behind the overlay: small, fast, key-based, and able to run entirely in userspace. How the Noise_IK handshake, cryptokey routing, the cookie-reply DoS mitigation and endpoint roaming make it the silent, authenticated data plane of the edge."
template = "page.html"
[extra]
lang = "en"
tags = ["WireGuard", "overlay", "VPN", "userspace", "cryptokey-routing", "Noise-protocol"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/nat-traversal/", "academy/glossary/derp/", "academy/glossary/overlay-tailnet/"]
[extra.translations]
cs = "academy/glossary/co-je-wireguard/"
+++
{% raw %}
## Perex

**WireGuard** is a modern VPN protocol: a small, fast, encrypted tunnel between two peers, each
identified by a public key. In the edge design it is the **data plane** — the encrypted bytes that
flow between the exposed slug and the home origin — and, crucially, it can run in userspace, so a
constrained platform slug can be an overlay node without privileged kernel access. This page is
written for the **defender and the reviewer**: it explains the protocol far enough to make its
*observable* properties legible — how membership is authenticated, why an unauthenticated stranger
gets no reply at all, and how a peer survives changing its address — and it treats all of that as
something to *know and prove about your own overlay*, never as a procedure for defeating one.

## How it works

WireGuard is deliberately minimal. It fixes a single modern cipher suite — ChaCha20-Poly1305 for
data, Curve25519 for key agreement, BLAKE2s for hashing — rather than negotiating one, so there is
no downgrade dance and far less code to audit than older VPNs. A peer is just a **public key** and a
list of addresses; there are no accounts, no certificate authority, and no session state to speak of.

Its core idea is **cryptokey routing**: each peer is configured with the set of IP addresses that
are *allowed* to come from (and be sent to) a given public key. An incoming packet is accepted only
if it is both correctly authenticated for that key and carries a source address the key is permitted
to use. Routing and authentication are the same decision — there is no separate control channel to
spoof, because the key *is* the identity. A legitimate tunnel is therefore a short, enumerable table:
peer public key → allowed IPs → (optionally) a current endpoint. That table is the whole of the
overlay's membership, and it is the thing a reviewer reads.

## The handshake, roaming and silence

This is where the protocol earns its reputation, and the part most worth understanding for a
supervised system.

- **The Noise_IK handshake (1-RTT).** WireGuard's handshake is an instantiation of the Noise
  protocol framework's `IK` pattern: the *I*nitiator already *K*nows the responder's static public
  key before it speaks. Each side mixes its **static** key (long-lived identity) with a fresh
  **ephemeral** key generated per handshake, so every session derives new symmetric keys and past
  traffic stays secret if a static key later leaks (forward secrecy). The exchange is **one
  round-trip**: an initiation message and a response, after which data flows. There is no
  certificate parsing, no cipher negotiation, and no multi-step state machine to wedge.
- **Silence to the unauthenticated.** A handshake initiation that is not authenticated under a
  configured peer key is dropped **without any reply** — no error, no reset, nothing. To an
  unauthenticated scanner the port is indistinguishable from one with nothing listening. This is a
  deliberate property: it removes the protocol's own fingerprint and denies a prober the signal it
  needs. For a defender it means the *absence* of a reply is the expected, correct behaviour, and a
  reply to an unauthenticated probe would itself be the anomaly worth investigating.
- **The cookie-reply DoS mitigation.** Validating a handshake costs an expensive asymmetric
  operation, so a flood of forged initiations could exhaust CPU. Under load a responder can instead
  return a **cookie** — a keyed token tied to the sender's observed source address — and require the
  next initiation to echo it. A sender that cannot receive at the address it claims cannot produce a
  valid cookie, so the expensive work is spent only on senders that have proven they hold their
  address. The cookie is itself encrypted, so it leaks nothing about load to a passive observer.
- **Roaming by latest authenticated source address.** A peer is pinned by its *key*, not by its
  address. When an **authenticated** data packet arrives from a new source address, WireGuard
  updates that peer's endpoint to the new address. This is what lets homeserver move networks, or a
  mobile node change from Wi-Fi to cellular, without re-establishing anything — the tunnel follows
  the key. The safety hinge is the word *authenticated*: only a packet that already decrypts and
  verifies under the peer's session keys can move the endpoint, so an off-path spoofer cannot
  redirect a peer by forging a source address.
- **Rekey timers.** Sessions are refreshed on a schedule — a new handshake after a key has been in
  use for a couple of minutes, and a re-initiation if a response does not arrive — so key material
  is continuously rotated without the operator doing anything. A tunnel that has gone quiet simply
  stops sending; it holds no heavyweight session to time out noisily.

For a supervised system these properties are **inspectable, not secret**: each node's public key
and allowed IPs are enumerable, so one can audit *which* keys may reach the origin and confirm that a
removed node's key no longer appears. Join credentials should be [ephemeral](@/academy/glossary/ephemeral-auth-keys.md)
— short-lived, single-use — so a leaked key expires rather than granting lasting access; revoking a
join key, however, does not by itself remove nodes that already joined, which is a property to
verify, not assume. The aim is to know and prove the membership of the overlay, not to circumvent it.

## A worked example

WireGuard decides which peer a packet belongs to by its key, not by a connection — this is
*cryptokey routing*. Each peer configures, per remote peer, a public key and a set of allowed IPs.
The edge slug lists homeserver's public key against homeserver's overlay address `100.64.0.12/32`; homeserver
lists the edge's key against `100.64.0.9/32`. An inbound encrypted packet is accepted only if it
authenticates under the key bound to its source, and an outbound packet to `100.64.0.12` is
encrypted only to homeserver's key. A packet whose inner source address is not in the sender's allowed
IPs is dropped, so a stolen session cannot claim another overlay address.

Now suppose homeserver's ISP reassigns its public address mid-session. The first data packet from the
new address still authenticates under homeserver's existing session keys, so the edge slug updates
homeserver's endpoint to the new address and the tunnel continues — no new handshake, no dropped
connection. A packet that claimed the new address but did *not* authenticate would be discarded and
would change nothing. Roaming and authentication are, again, the same decision.

## A diagram

<pre class="mermaid">
flowchart LR
  subgraph EDGE["Edge slug (userspace)"]
    ke["key: edge pub&lt;br/&gt;allowed IPs: 100.64.0.12/32"]
  end
  subgraph HOME["Origin: homeserver"]
    ko["key: origin pub&lt;br/&gt;allowed IPs: 100.64.0.9/32"]
  end
  ke &lt;==&gt;|"Noise_IK · 1-RTT handshake&lt;br/&gt;then ChaCha20-Poly1305 data"| ko
  X["unauthenticated probe"] -. "no reply (silent)" .-x ke
</pre>

<p class="fig-cap text-sm text-body-subtle">The tunnel is a pair of keyed peers, each bound to the
addresses the other may use. An unauthenticated packet gets no answer at all — the silence is the
designed behaviour, and a reply to it would be the anomaly.</p>

## Its place in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) WireGuard is the data
plane and nothing more: it carries the bytes between the exposed slug and the hidden origin, while
the [overlay/tailnet](@/academy/glossary/overlay-tailnet.md) control plane decides *who may reach
whom* and arranges the introductions. A relayed path through [DERP](@/academy/glossary/derp.md)
changes the data plane's route but not its encryption — the relay forwards ciphertext it cannot
read — and [NAT traversal](@/academy/glossary/nat-traversal.md) is how two peers try for a direct
path first. Userspace operation is what lets the PaaS slug be a full overlay node in one process
alongside the [reverse proxy](@/academy/glossary/reverse-proxy.md), with no privileged kernel
access. The paper leans on exactly the control/data separation this protocol makes clean: WireGuard
proves *who*, and the overlay policy bounds *what* that who may reach.

## Use it live

The overlay's node identities and the effective reachability between them are observable in the
running product rather than asserted: the capability registry over [the JSON API](@/docs/api-capabilities.md)
and [the MCP surface](@/docs/mcp.md), its machine-readable contract the [OpenAPI document](/openapi.json),
and the delivery view at [`/ui/`](@/docs/ui.md). The tailnet is a graph of keyed peers and permitted edges, so
its reachability and shortest-path questions are ordinary graph algorithms a reader can run
interactively in the [algoglyph graph workbench](https://korczis.github.io/algoglyph/#/graph).

## How it is measured — tests and benchmarks

The membership and silence properties are checked by observation, not asserted. Node-inventory tests
join a peer and assert that its public key and allowed IPs appear in the peer table, and that a
removed key no longer appears. A negative probe confirms the *silence* property: an unauthenticated
handshake initiation draws no reply (the correct outcome), and any reply would fail the check. The
roaming property is exercised by moving a peer's source address and asserting the tunnel continues
only for an authenticated packet. The userspace data path's **throughput and CPU cost** through the
slug are a benchmark (sustained transfer, bytes/s and CPU measured on the actual slug size); concrete
figures are *deferred* until run on the deployed hardware and are not invented here.

## Related work and references

- J. A. Donenfeld, *WireGuard: Next Generation Kernel Network Tunnel*, NDSS 2017 — the protocol,
  including the Noise_IK handshake, cookie reply and cryptokey routing.
- T. Perrin, *The Noise Protocol Framework* — the handshake pattern WireGuard instantiates.
- Tailscale, *How NAT traversal works* (2020) and the DERP documentation.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, for the traversal the overlay performs
  over the tunnel.

See the paper [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) for how the
tunnel carries the authenticated ingress, the [overlay/tailnet](@/academy/glossary/overlay-tailnet.md)
for the control plane above it, and [DERP](@/academy/glossary/derp.md) for the relayed path it uses
when a direct one is impossible.
{% endraw %}
