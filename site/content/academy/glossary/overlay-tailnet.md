+++
title = "Overlay / tailnet"
description = "A private network built in software on top of the public internet, so two machines address each other by stable overlay identities wherever they sit — and the separation of its control plane (who may reach whom, key distribution, traversal coordination) from its data plane (the encrypted bytes between nodes)."
template = "page.html"
[extra]
lang = "en"
tags = ["overlay", "tailnet", "control-plane", "data-plane", "WireGuard"]
related = ["academy/papers/mj-tr-0257/", "academy/glossary/wireguard/", "academy/glossary/derp/", "academy/glossary/nat-traversal/", "academy/glossary/reverse-proxy/"]
[extra.translations]
cs = "academy/glossary/prekryvova-sit/"
+++
{% raw %}
## Perex

An **overlay network** — a *tailnet* in the style this design uses — is a private network built in
software on top of the public internet. Its members address each other by stable overlay identities
regardless of where they physically sit or how their addresses change. The single most important
thing to understand about it is a separation: the **control plane** that decides *who may reach
whom* and arranges the introductions is distinct from the **data plane** that carries the encrypted
bytes. The edge design rests on keeping those two apart, in reasoning and in trust.

## What an overlay is

A node joins the overlay with a key and a policy says which other nodes it may reach. From then on
it has a stable overlay address and can address any permitted peer by identity — the overlay hides
the fact that the peer may be behind NAT, on a different network, or freshly re-deployed. Membership
is by **policy, not by physical location**: a node that moves keeps its overlay identity, and a node
that is replaced can be given the same identity or a fresh one by decision rather than by where it
happens to run. The encrypted transport between any two nodes is [WireGuard](@/academy/glossary/wireguard.md);
the overlay is the machinery that distributes keys, assigns identities and arranges meetings.

## Control plane versus data plane

This is the core distinction, and it is where most loose claims about overlays go wrong.

- The **control plane** is coordination. It authenticates a joining node, distributes and rotates
  keys, assigns overlay identities, holds the access-control policy (which node may reach which),
  and *introduces* two peers to each other — telling each the other's candidate endpoints so they
  can attempt [NAT traversal](@/academy/glossary/nat-traversal.md). It decides reachability; it does
  not carry the traffic.
- The **data plane** is the encrypted packets themselves, flowing node-to-node over WireGuard. That
  flow can take a **direct** path when the networks allow a punch, or a **relayed** path through
  [DERP](@/academy/glossary/derp.md) when they do not. Either way the bytes are end-to-end encrypted
  between the two peers; a relay forwards ciphertext it cannot read.

Why the separation matters: it is the difference between *who is allowed* and *how the bytes travel*,
and the two must be reasoned about independently. A direct path removes a hop from the *data* plane,
but the *control* plane still mediated the introduction. The common error "the overlay makes it one
hop" is true of the data plane between two overlay nodes and false of a client's request to the edge,
which is a separate leg no overlay arrangement removes. The paper makes exactly this point in its
§3.2 — see [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).

## Addressing and identity

Because a node is reached by identity rather than by physical address, the overlay stays stable
under movement. A worked example from the edge design: *proton* (the home origin) and the exposed
PaaS slug are each named nodes of the tailnet. A client never addresses proton's residential IP —
it never has one that is reachable. The slug addresses proton by its overlay identity, and that
address does not change when proton's ISP reassigns its public address or when the slug is rebuilt
on a fresh replica. The control plane keeps the identity-to-node binding; the data plane follows
wherever the node currently is.

## A diagram

<pre class="mermaid">
flowchart TB
  subgraph CP["Control plane — who may reach whom"]
    direction LR
    K["Coordinator / key service&lt;br/&gt;(identity, key distribution)"]
    ACL["Access policy (ACL)&lt;br/&gt;who may reach which"]
    K --- ACL
  end
  subgraph DP["Data plane — encrypted bytes (WireGuard)"]
    direction LR
    N1["Node: edge slug"]
    N2["Node: proton (origin)"]
    REL(("DERP relay"))
    N1 &lt;--&gt;|"direct path (punched)"| N2
    N1 -.-&gt;|"relayed path (strict NAT)"| REL
    REL -.-&gt; N2
  end
  CP --&gt;|"introduces peers, hands out keys"| DP
</pre>


## Its role in the edge design

In the edge design the overlay is the *only* way the exposed slug reaches the hidden origin: proton
has no public address, so without the tailnet the slug has nothing to forward to. The overlay's ACL
is what bounds the blast radius of a compromised slug — it can reach only what the policy grants —
but overlay grants are **additive**, so the effective policy must be checked rather than assumed,
with real negative probes. The control/data separation is also why a `401` at the edge is not proof
that nothing reached the origin: the data plane may have carried the request before the authorisation
decision was made, which is why the paper insists on origin-side correlation. See
[WireGuard](@/academy/glossary/wireguard.md) for the transport, [DERP](@/academy/glossary/derp.md)
for the relayed path, and the [reverse proxy](@/academy/glossary/reverse-proxy.md) for the slug's
client-facing half.

## How it is recognised and analysed

An overlay is auditable because its structure is enumerable: the node list, the key and allowed-IPs
of each node, the ACL, and the per-peer direct-or-relayed state are all inspectable from a node's own
diagnostics. For a security review the useful questions are defensive — is the membership known and
bounded, does a removed node's key no longer appear, does the *effective* reachability match the
policy when probed negatively. A tailnet is a graph (nodes, permitted edges), so reachability and
shortest-path questions over it are ordinary graph algorithms; algoglyph's
[interactive graph view](https://korczis.github.io/algoglyph/#/graph) and its
[pathfinding comparison](https://korczis.github.io/algoglyph/#/p/pathfinding-compare) are a hands-on
way to build intuition for exactly that kind of reachability analysis. The aim is to know and prove
the shape of the overlay, not to circumvent it.

## Use it live

The node list, the ACL-effective reachability and each peer's direct/relay state are exposed by the
running Majordomus surfaces: [the MCP surface](@/docs/mcp.md) for an attached client, the
[capability registry](@/docs/api-capabilities.md) and its [OpenAPI document](/openapi.json) for the
JSON API, the delivery view at [/ui/](/ui/), and the live operating view at [/cockpit/](/cockpit/).

## Related work and references

- J. A. Donenfeld, *WireGuard: Next Generation Kernel Network Tunnel*, NDSS 2017 — the data plane.
- Tailscale architecture documentation — the control/data split and the coordination model.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, the traversal the control plane
  coordinates.
- ADR 0202 (route to identity; addresses as observation) and ADR 0204 (tailnet-first; public via a
  managed tunnel and an access layer), which the paper cites.

See also [WireGuard](@/academy/glossary/wireguard.md), [DERP](@/academy/glossary/derp.md),
[NAT traversal](@/academy/glossary/nat-traversal.md), and the
[reverse proxy](@/academy/glossary/reverse-proxy.md) the edge runs over this overlay.
{% endraw %}
