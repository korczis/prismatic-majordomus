+++
title = "TURN"
description = "Traversal Using Relays around NAT: the protocol a host uses to lease a public relay address on a server that will forward traffic for it when no direct path can be opened — the universal fallback that symmetric NAT cannot defeat, and the standard DERP generalises for the supervised overlay."
template = "page.html"
[extra]
lang = "en"
tags = ["TURN", "relay", "NAT", "traversal", "RFC-8656"]
related = ["academy/glossary/health-check-failover/", "academy/glossary/single-point-of-failure/"]
[extra.translations]
cs = "academy/glossary/turn-rele/"
+++
{% raw %}
## Perex

**TURN** (Traversal Using Relays around NAT) is the protocol a host uses to *lease a public relay
address* from a server that then forwards packets on the host's behalf. Where [STUN](@/academy/glossary/stun.md)
only *reports* the address a NAT assigned — a fact that is useless if the NAT will not let return
traffic in — TURN provides a reachable address that is guaranteed to work, because it belongs to the
relay, not to the host behind NAT. It is the **universal fallback** of connectivity: when a direct
path cannot be opened at all, a relay always can, at the cost of a hop. In the edge design the
relayed path is not a failure mode but a co-equal path the overlay chooses deliberately; the
supervised system's relay is [DERP](@/academy/glossary/derp.md), which generalises exactly what TURN
standardises.

## How it works

TURN runs over UDP, TCP or TLS and extends the [STUN](@/academy/glossary/stun.md) message framing
with relay-specific methods. The lifecycle of a relayed path has four steps:

1. **Allocate.** The client sends an `Allocate` request (authenticated — TURN always requires
   credentials, because a relay is a resource somebody pays for). The server reserves a
   **relayed transport address** on its own public interface and returns it. From now on, anything
   sent to that address is forwarded to the client over its existing session.
2. **Permissions.** By default the relay drops inbound packets from peers the client has not
   vouched for. The client installs a **permission** for each peer address it expects to hear from
   (`CreatePermission`), so the relay is not an open forwarder for the whole internet.
3. **Send / Data, or channels.** Traffic can be carried in `Send`/`Data` indications, which wrap
   each datagram with the peer's address, or — to avoid that per-packet overhead — bound to a
   **channel**, a 4-byte handle that stands in for a peer address once negotiated (`ChannelBind`).
4. **Refresh.** An allocation has a lifetime and is dropped if the client stops refreshing it, so a
   crashed client does not hold a relay port forever.

The relay never sees plaintext application data — on the supervised overlay the payload is already
WireGuard-encrypted — it only forwards opaque bytes between two addresses it was told to bridge.

## Allocations, channel-bind, relay-over-TLS, and why it is the universal fallback

This is the material that makes TURN worth a page of its own rather than a line in the STUN entry.

**Why a relay is sometimes the only path.** [Hole punching](@/academy/glossary/hole-punching.md)
opens a direct path by having both peers send outbound at once so each NAT's filtering lets the
other's packets in. It works when the NATs' mapping behaviour is predictable. It does **not** work
against a **symmetric** NAT, which allocates a *different* external port for every distinct
destination: the port a peer learns from a STUN query is not the port that NAT will use toward the
peer, so there is no address to punch toward. When both ends sit behind symmetric NATs, the
probability of guessing the right port pair collapses toward zero. A relay sidesteps the problem
entirely — both peers open an ordinary *outbound* session to a server that already has a public
address, and the server stitches the two sessions together. Neither peer ever accepts an unsolicited
inbound packet, which is the one thing NAT filtering reliably blocks. That is why TURN is the
*universal* fallback: there is no NAT topology it fails to cross, because it asks nothing of the NAT
beyond an outbound flow.

**Permissions and channel-bind are the cost control.** The `CreatePermission` step keeps the relay
from being an open forwarder; `ChannelBind` trades the per-datagram address header (36 bytes of STUN
framing) for a 4-byte channel number, which matters when a path carries many small packets. Both are
about keeping a shared relay cheap and accountable rather than about reachability.

**TURN over TLS on 443 passes restrictive firewalls.** A corporate or captive network often blocks
outbound UDP and all ports but 80 and 443. TURN can run its control and data over TLS on TCP 443,
where the traffic is indistinguishable from an ordinary HTTPS session and almost always permitted.
This is why a relay reaches hosts that even hole punching over UDP cannot: it rides the one egress
every network leaves open. The supervised overlay's [DERP](@/academy/glossary/derp.md) relay follows
the same idea — it speaks HTTPS so it survives hostile middleboxes.

**Relay versus direct is a cost, not a correctness, question.** A relayed path is always correct; it
is only more expensive, because every byte takes an extra hop through the relay. In the edge design
the chooser prefers a direct path when one exists and falls back to the relay otherwise, so a hostile
NAT degrades latency but never connectivity. The two anchors the paper models are about **61 ms** per
round trip direct and about **95 ms** relayed — a difference to account for, not a reason to avoid the
relay.

## A worked example

A home origin behind a symmetric NAT cannot be reached directly. It authenticates to a TURN server at
`203.0.113.40:3478` and sends `Allocate`. The server leases it the relayed transport address
`203.0.113.40:49302` and returns it. The origin advertises *that* address as a candidate. The edge
slug, told to reach `203.0.113.40:49302`, sends its forwarded request there; the relay, which holds a
permission for the slug's address, forwards it down the origin's session. The reply retraces the path.
The two legs are:

> edge → `203.0.113.40:49302` (relay) → origin, and the response back the same way.

Had the firewall in front of the origin blocked outbound UDP as well, the origin would have made its
`Allocate` and all subsequent traffic over **TLS on TCP 443**, and nothing above would change except
the transport under it. The relay still forwards only opaque WireGuard-encrypted bytes.

## A diagram

<pre class="mermaid">
flowchart LR
  subgraph HOME["Home origin — behind symmetric NAT"]
    O["origin&lt;br/&gt;no reachable address"]
  end
  subgraph NET["Public internet"]
    T["TURN / DERP relay&lt;br/&gt;203.0.113.40:49302"]
  end
  subgraph EDGE["PaaS edge"]
    E["exposed slug"]
  end
  O --&gt;|"1 · Allocate (authenticated)"| T
  T --&gt;|"2 · relayed address 203.0.113.40:49302"| O
  E --&gt;|"3 · forward to relayed address"| T
  T --&gt;|"4 · forward down origin's session"| O
</pre>

<p class="fig-cap text-sm text-body-subtle">The relayed path: the origin leases an address on the
relay and advertises it; the edge reaches that address, and the relay bridges the two outbound
sessions. Neither end accepts an unsolicited inbound packet.</p>

## Its place in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the home origin
(*homeserver*) may sit behind a NAT that defeats a direct path. TURN — in its supervised form,
[DERP](@/academy/glossary/derp.md) — is what makes the design robust rather than best-effort: there
is always *a* path, so a hostile NAT degrades latency but never connectivity. The relay is also a
point where the design must be honest about [single points of failure](@/academy/glossary/single-point-of-failure.md)
and [failover](@/academy/glossary/health-check-failover.md): a relay that is down takes the relayed
path with it, so the overlay keeps more than one relay and the chooser prefers the nearest healthy
one. The priority-ordered selection among direct and relayed candidates is, structurally, a
shortest-path choice, explorable at algoglyph's
[Dijkstra vs A* comparison](https://korczis.github.io/algoglyph/#/p/pathfinding-compare). It sits
beside [STUN](@/academy/glossary/stun.md), [hole punching](@/academy/glossary/hole-punching.md) and
[NAT traversal](@/academy/glossary/nat-traversal.md), the procedure a relay completes.

## Use it live

The overlay and its relays are coordinated by the Majordomus control plane, reachable as tools and
as HTTP. The MCP tools are documented at [the MCP surface](@/docs/mcp.md) and the registry at
[the capability registry](@/docs/api-capabilities.md); the machine-readable contract is the
[OpenAPI document](/openapi.json); and the running delivery is at [`/ui/`](@/docs/ui.md). The priority-ordered
choice between a direct and a relayed candidate is a shortest-path computation you can run and watch
in the [algoglyph graph workbench](https://korczis.github.io/algoglyph/#/graph).

## How it is measured — tests and benchmarks

The path actually in use is read from a node's own diagnostics: a selected candidate of type `relay`
means traffic is crossing TURN/DERP, where `host` or `srflx` would mean a direct path. The honest
method is to confirm reachability with real negative probes — a silent fall-back to relay when a
direct path was possible is a latency regression worth catching — rather than assuming a path.
The relay-versus-direct latency anchors (≈61 ms direct, ≈95 ms relayed) are a **model**, not a
measurement: real round-trip distributions, the relayed-path overhead under load, and relay failover
time are *deferred* — not yet recorded.

## Related work and references

- RFC 8656 — *Traversal Using Relays around NAT (TURN)* (obsoletes RFC 5766).
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, which chooses between direct and relayed
  candidates.
- RFC 5389 / RFC 8489 — *Session Traversal Utilities for NAT (STUN)*, whose framing TURN extends.
- RFC 7350 — *DTLS as Transport for STUN*, and TURN over TLS/DTLS, the transport that passes
  UDP-blocking firewalls.

See also [STUN](@/academy/glossary/stun.md), which only reports an address; [hole punching](@/academy/glossary/hole-punching.md),
which TURN is the fallback for; [DERP](@/academy/glossary/derp.md), the supervised overlay's relay;
and [NAT traversal](@/academy/glossary/nat-traversal.md), the whole procedure a relay completes.
{% endraw %}
