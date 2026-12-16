+++
title = "DERP (relay)"
description = "Designated Encrypted Relay for Packets: the fallback that forwards an overlay's encrypted traffic when two peers cannot open a direct path. Encrypted relay framing, home-region selection by latency, the relay-first-then-upgrade-to-direct path, and why a relayed connection is a co-equal mode, not a failure. End-to-end encryption is preserved; the relay sees ciphertext, not content."
template = "page.html"
[extra]
lang = "en"
tags = ["DERP", "relay", "TURN", "fallback", "home-region", "control-plane"]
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
network forbids a direct connection — it is a supported, co-equal mode, not a failure.

## How it works

[NAT traversal](@/academy/glossary/nat-traversal.md) opens a direct peer-to-peer path when the NATs
involved allow it. They do not always: symmetric NATs, carrier-grade NAT, and strict firewalls can
defeat [hole punching](@/academy/glossary/hole-punching.md) entirely. Rather than fail, the overlay
routes the encrypted traffic through a relay both peers *can* reach — typically because both opened
the connection outbound, which every NAT permits. This is the same role the TURN standard fills in
the [ICE](@/academy/glossary/ice.md) framework; DERP is the overlay's own form of it.

The relay is trusted only to *forward*, not to *read*. Because encryption is end-to-end between the
two WireGuard peers, the relay handles ciphertext: it learns that two nodes are communicating, how
much and when (metadata), but not the content. This is the **control plane versus data plane**
distinction made concrete: the relay is on the data path, but the data is opaque to it, and the
decision of *who may relay to whom* belongs to the control plane's access policy.

## Framing, regions and the upgrade path

This is the deepening — the mechanics that make a relay fast enough to be co-equal, and the reason a
relayed connection is never treated as a second-class failure.

- **Encrypted relay framing.** A relay does not forward raw packets blindly. A peer connects to the
  relay over an outbound TLS session and speaks a small framed protocol: each frame is addressed to a
  *destination public key*, and the relay's whole job is to deliver that frame to whichever connected
  peer holds the matching key. The relay therefore routes by key, not by IP — it needs no knowledge
  of the overlay's addressing — and because the payload is already WireGuard-encrypted, the frame it
  carries is ciphertext inside the TLS session. The relay sees envelopes (which key is talking to
  which, and how much), never letters.
- **Home-region selection by latency.** Relays are organised into **regions**, and each peer
  measures its round-trip time to the candidate regions and picks the lowest-latency one as its
  **home region** — the region at which it is reachable and which it advertises to the control plane.
  Two peers that must relay meet at a region both can agree on, usually one peer's home. Choosing by
  measured latency, not by a static list, is what keeps a relayed hop from adding more delay than it
  must.
- **Relay first, then upgrade to direct.** When a session starts, a relayed path can be used
  *immediately* — both peers are already connected to their home relays, so there is a working path
  before any hole-punch has succeeded. In the background the peers keep attempting direct
  [NAT traversal](@/academy/glossary/nat-traversal.md); the moment a direct path opens, traffic moves
  onto it and the relay is dropped. The connection is never blocked waiting for a punch, and it never
  stays relayed longer than it must. If the direct path later breaks (a NAT rebinding, a network
  change), the session can fall back onto the relay just as smoothly.
- **Why relay is co-equal, not failure.** Because the bytes are identically encrypted either way and
  the upgrade is automatic, a relayed connection is a correct operating mode, not a degraded one. The
  honest difference is **latency and a dependency on relay capacity**, not security. A supervised
  design therefore states the behaviour *under relay* — a slow client on a forced relay, a relay at
  capacity, the acceptable degradation when only a relayed path exists — rather than treating relay as
  an error to be eliminated. A single relay is a potential **single point of failure**, so production
  overlays run several.

## A worked example

Suppose the direct attempt between the edge and homeserver fails (a symmetric NAT on homeserver's side). Both
peers already hold a list of DERP regions, each with a round-trip estimate: region `fra` at 18 ms,
`ams` at 24 ms, `lhr` at 29 ms (illustrative). Each peer picks its lowest-latency region as its home
region and advertises it; the relayed path runs through a region both can agree on. Traffic flows
*at once* over that relayed path — the session is not blocked. The bytes stay end-to-end encrypted
under the peers' WireGuard keys, so the relay forwards ciphertext it cannot read. Meanwhile the peers
keep probing for a direct path; if a punch succeeds, the flow silently moves to the direct path and
the relay is released. If instead the chosen region degrades, the chooser fails over to the
next-best region — the same cost-ordered selection a shortest-path search makes.

## A diagram

<pre class="mermaid">
flowchart LR
  subgraph EDGE["Edge slug"]
    e["tailscaled"]
  end
  subgraph HOME["Origin: homeserver (strict NAT)"]
    o["tailscaled"]
  end
  D(("DERP relay · home region&lt;br/&gt;(routes by destination key)"))
  e --&gt;|"TLS · framed, encrypted packets out"| D
  D --&gt;|"forwarded ciphertext"| o
  o --&gt;|"encrypted reply out"| D
  D --&gt;|"forwarded ciphertext"| e
  e -. "keep probing — upgrade to direct when a punch succeeds" .-&gt; o
</pre>

<p class="fig-cap text-sm text-body-subtle">Both peers reach the relay outbound; it routes each
frame to the key that owns it, carrying ciphertext it cannot read. In the background the peers keep
trying for a direct path and move onto it the moment a hole-punch succeeds.</p>

## Its place in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) the relayed path is the
guarantee that the exposed slug can always reach the hidden origin, even when homeserver sits behind a
NAT that forbids a direct punch. The relay changes the data plane's *route*, never its encryption,
which is exactly the [control-plane / data-plane](@/academy/glossary/overlay-tailnet.md) separation
the paper leans on — the relay is on the data path but the data is opaque to it, and *who may relay to
whom* is still a control-plane decision. The upgrade-to-direct path is why the design can accept a
relayed start without accepting relayed latency forever. See [WireGuard](@/academy/glossary/wireguard.md)
for the encryption the relay never pierces and [NAT traversal](@/academy/glossary/nat-traversal.md)
for the direct path it falls back from and upgrades to.

## How it is recognised and analysed

Whether a connection is direct or relayed is visible in a node's own connection diagnostics, which
makes it auditable: one can confirm that a given flow is relayed, through which region, and that the
relay is one the policy permits. For a security review the useful questions are defensive — does the
relay see only ciphertext (it should), is the set of relays known and bounded, does an unexpected
relay appear, and does a flow upgrade to direct when a direct path becomes available. All of these
are answered by observation, not by probing the relay for weaknesses. Region selection is a
cost-ordered choice over a weighted graph of round-trip estimates, which is the same shape of
computation as a shortest-path search.

## Use it live

Whether a peer's path is direct or relayed, and which region a relay chose, are observable through
the running product: the capability registry over [the JSON API](@/docs/api-capabilities.md) and
[the MCP surface](@/docs/mcp.md), its contract the [OpenAPI document](/openapi.json), and the delivery
at [`/ui/`](@/docs/ui.md). Region selection is a cost-based choice over a weighted graph — explore it in
[Dijkstra and A* compared](https://korczis.github.io/algoglyph/#/p/pathfinding-compare) in the
algoglyph workbench.

## How it is measured — tests and benchmarks

The relay's claims are checked by observation of the diagnostics, not by assertion. A path test reads
a peer's connection state and asserts it is relayed through a *permitted* region, and that an
unexpected relay would fail the check. An upgrade test forces a relayed start, then asserts the flow
moves to a direct path once a punch succeeds (and falls back cleanly if the direct path is broken). A
confidentiality check confirms the relay handles only ciphertext — the payload never decrypts at the
relay. The **added latency of a relayed versus a direct path**, and the throughput a single relay
sustains under load, are benchmarks; concrete figures are *deferred* until measured against the
deployed relays and are not invented here.

## Related work and references

- RFC 8656 — *Traversal Using Relays around NAT (TURN)*, the standard relay DERP parallels.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, which ranks relayed candidates below
  direct ones.
- Tailscale, *DERP* documentation, and *How NAT traversal works* (2020).

See the paper [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) for the
relayed edge-to-origin path, the [overlay/tailnet](@/academy/glossary/overlay-tailnet.md) for the
control plane that chooses relays, and [NAT traversal](@/academy/glossary/nat-traversal.md) for why a
direct path is not always available.
{% endraw %}
