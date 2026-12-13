+++
title = "WireGuard"
description = "The modern VPN protocol behind the overlay: small, fast, key-based, and able to run entirely in userspace. How cryptokey routing binds a public key to the addresses it may use, and why that makes it the data plane of the edge."
template = "page.html"
[extra]
lang = "en"
tags = ["WireGuard", "overlay", "VPN", "userspace", "cryptokey-routing"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/nat-traversal/", "academy/glossary/derp/", "academy/glossary/overlay-tailnet/"]
[extra.translations]
cs = "academy/glossary/co-je-wireguard/"
+++
{% raw %}
## Perex

**WireGuard** is a modern VPN protocol: a small, fast, encrypted tunnel between two peers, each
identified by a public key. In the edge design it is the **data plane** — the encrypted bytes that
flow between the exposed slug and the home origin — and, crucially, it can run in userspace, so a
constrained platform slug can be an overlay node without privileged kernel access.

## What makes it small

WireGuard is deliberately minimal. It fixes a single modern cipher suite rather than negotiating
one, so there is no downgrade dance and far less code to audit than older VPNs. A peer is just a
**public key** and a list of addresses; there are no accounts, no certificate authority, and no
session state to speak of. Its core idea is **cryptokey routing**: each peer is configured with
the set of IP addresses that are *allowed* to come from (and be sent to) a given public key. An
incoming packet is accepted only if it is both correctly signed for that key and carries a source
address the key is permitted to use. Routing and authentication are the same decision.

<pre class="mermaid">
flowchart LR
  subgraph EDGE["Edge slug (userspace)"]
    ke["key: edge pub"]
  end
  subgraph HOME["Origin: proton"]
    ko["key: origin pub"]
  end
  ke &lt;==&gt;|"encrypted tunnel&lt;br/&gt;(ChaCha20-Poly1305)"| ko
  ke -. "allowed IPs ↔ origin key" .- ko
</pre>


## Overlay, not just a tunnel

A raw WireGuard tunnel connects two peers you configure by hand. An **overlay** (a *tailnet*) adds
a control plane on top: it distributes keys, assigns each node a stable overlay address,
coordinates [NAT traversal](@/academy/glossary/nat-traversal.md) so peers can find each other, and
falls back to a [relay](@/academy/glossary/derp.md) when a direct path cannot be opened. The data
plane stays WireGuard throughout; the overlay only arranges who may talk to whom and how they meet.
This is the separation of **control plane and data plane** the edge paper leans on: a relayed path
changes the data plane's route but not its encryption, and the control plane's introduction is the
same either way.

## Userspace matters here

WireGuard was first a kernel module, but a userspace implementation lets it run as an ordinary
process. That is what allows the PaaS slug — which has no privileged kernel access — to be a full
overlay node inside one process alongside the reverse proxy. The cost is some throughput and CPU;
the benefit is that the exposed, replaceable box needs nothing special from its host.

## How it is recognised and analysed

What matters for a supervised system is key hygiene and node inventory, both of which are
inspectable rather than secret. Each node's public key and its allowed IPs are enumerable, so one
can audit *which* keys may reach the origin and confirm that a removed node's key no longer
appears. Join credentials should be **ephemeral** — short-lived, single-use — so a leaked key
expires rather than granting lasting access; revoking a join key, however, does not by itself
remove nodes that already joined, which is a property to verify, not assume. This is defensive
understanding: knowing and proving the membership of the overlay, not circumventing it.

## Worked example — cryptokey routing

WireGuard decides which peer a packet belongs to by its key, not by a connection — this is
*cryptokey routing*. Each peer configures, per remote peer, a public key and a set of allowed IPs.
The edge slug lists proton's public key against proton's overlay address `100.64.0.12/32`; proton
lists the edge's key against `100.64.0.9/32`. An inbound encrypted packet is accepted only if it
authenticates under the key bound to its source, and an outbound packet to `100.64.0.12` is
encrypted only to proton's key. A packet whose inner source address is not in the sender's allowed
IPs is dropped, so a stolen session cannot claim another overlay address. There is no separate
control channel to spoof: the key *is* the identity.

## Use it live

The overlay's node identities and the effective reachability between them are observable in the
running product: the capability registry over [the JSON API](@/docs/api-capabilities.md) and
[MCP](@/docs/mcp.md), its contract the [OpenAPI document](/openapi.json), and the delivery at
[/ui/](/ui/). The tailnet is a graph; its reachability questions are the
[graph algorithms](https://korczis.github.io/algoglyph/#/graph) a reader can run interactively.

## Related work and references

- J. A. Donenfeld, *WireGuard: Next Generation Kernel Network Tunnel*, NDSS 2017.
- Tailscale, *How NAT traversal works* (2020) and the DERP documentation.
- RFC 8445 — *ICE*, for the traversal the overlay performs over the tunnel.

See the paper [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) for how
the tunnel carries the authenticated ingress, and [DERP](@/academy/glossary/derp.md) for the
relayed path it uses when a direct one is impossible.
{% endraw %}
