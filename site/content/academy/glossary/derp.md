+++
title = "DERP (relay)"
description = "Designated Encrypted Relay for Packets: the fallback that forwards an overlay's encrypted traffic when two peers cannot open a direct path. End-to-end encryption is preserved; the relay sees ciphertext, not content."
template = "page.html"
[extra]
lang = "en"
tags = ["DERP", "relay", "TURN", "fallback", "control-plane"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/nat-traversal/", "academy/glossary/wireguard/", "academy/glossary/ice/", "academy/glossary/hole-punching/", "academy/glossary/overlay-tailnet/"]
[extra.translations]
cs = "academy/glossary/derp-rele/"
+++
{% raw %}
## Perex

**DERP** — Designated Encrypted Relay for Packets — is the relay an overlay uses when two peers
cannot open a direct path. It forwards their traffic through a server both can reach. The traffic
stays end-to-end encrypted by [WireGuard](@/academy/glossary/wireguard.md); the relay moves
ciphertext and cannot read it. DERP is why the edge design can promise reachability even when the
network forbids a direct connection — it is a supported mode, not a failure.

## Why a relay is sometimes the only path

[NAT traversal](@/academy/glossary/nat-traversal.md) opens a direct peer-to-peer path when the
NATs involved allow it. They do not always: symmetric NATs, carrier-grade NAT, and strict
firewalls can defeat hole punching entirely. Rather than fail, the overlay routes the encrypted
traffic through a relay both peers *can* reach — typically because both opened the connection
outbound, which every NAT permits. This is the same role the TURN standard fills in the ICE
framework; DERP is the overlay's own form of it.

<pre class="mermaid">
flowchart LR
  subgraph EDGE["Edge slug"]
    e["tailscaled"]
  end
  subgraph HOME["Origin: proton (strict NAT)"]
    o["tailscaled"]
  end
  D(("DERP relay&lt;br/&gt;(public, reachable by both)"))
  e --&gt;|"encrypted packets out"| D
  D --&gt;|"forwarded ciphertext"| o
  o --&gt;|"encrypted reply out"| D
  D --&gt;|"forwarded ciphertext"| e
</pre>


## What the relay can and cannot see

The relay is trusted only to *forward*, not to *read*. Because encryption is end-to-end between
the two WireGuard peers, the relay handles ciphertext: it learns that two nodes are communicating,
how much and when (metadata), but not the content. This is the **control plane versus data plane**
distinction made concrete: the relay is on the data path, but the data is opaque to it, and the
decision of *who may relay to whom* belongs to the control plane's access policy.

## Cost and behaviour

A relayed path adds latency and a dependency on the relay's capacity. An overlay therefore keeps
trying to upgrade to a direct path in the background and uses the relay only as long as it must. A
supervised design must still define behaviour under a relay: a slow client on a forced relay, a
relay at its capacity, and the acceptable degradation when only a relayed path exists. A relay is
also a potential **single point of failure** if there is only one, so production overlays run
several.

## How it is recognised and analysed

Whether a connection is direct or relayed is visible in a node's own connection diagnostics, which
makes it auditable: one can confirm that a given flow is relayed, through which relay, and that the
relay is one the policy permits. For a security review the useful questions are defensive — does
the relay see only ciphertext (it should), is the set of relays known and bounded, and does an
unexpected relay appear — all of which are answered by observation, not by probing the relay for
weaknesses.

## Worked example — region selection and fallback

Suppose the direct attempt between the edge and proton fails (a symmetric NAT on proton's side).
Both peers already hold a list of DERP regions, each with a round-trip estimate: region `fra` at
18 ms, `ams` at 24 ms, `lhr` at 29 ms (illustrative). Each peer picks its lowest-latency region as
its home region and advertises it; the relayed path runs through a region both can agree on. The
bytes stay end-to-end encrypted under the peers' WireGuard keys, so the relay forwards ciphertext it
cannot read. If the chosen region degrades, the chooser fails over to the next-best region — the
same cost-ordered selection a shortest-path search makes.

## Use it live

Whether a peer's path is direct or relayed, and which region a relay chose, are observable through
the running product: the capability registry over [the JSON API](@/docs/api-capabilities.md) and
[MCP](@/docs/mcp.md), its contract the [OpenAPI document](/openapi.json), and the delivery at
[/ui/](/ui/). Region selection is a cost-based choice over a weighted graph — see
[Dijkstra and A* compared](https://korczis.github.io/algoglyph/#/p/pathfinding-compare).

## Related work and references

- RFC 8656 — *Traversal Using Relays around NAT (TURN)*, the standard relay DERP parallels.
- RFC 8445 — *ICE*, which ranks relayed candidates below direct ones.
- Tailscale, *DERP* documentation, and *How NAT traversal works* (2020).

See the paper [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) for the
relayed edge-to-origin path, and [NAT traversal](@/academy/glossary/nat-traversal.md) for why a
direct path is not always available.
{% endraw %}
