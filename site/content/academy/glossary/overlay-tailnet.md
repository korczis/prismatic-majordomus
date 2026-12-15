+++
title = "Overlay / tailnet"
description = "A private network built in software on top of the public internet, so two machines address each other by stable overlay identities wherever they sit. The control-plane / data-plane split, the coordination server's role, node keys versus disco keys, the ACL/tag policy model, key expiry and MagicDNS — and why the data plane never passes through the coordinator."
template = "page.html"
[extra]
lang = "en"
tags = ["overlay", "tailnet", "control-plane", "data-plane", "ACL", "WireGuard"]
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
bytes. The edge design rests on keeping those two apart, in reasoning and in trust — and the sharpest
consequence of the split is that **the data plane never passes through the coordinator**.

## How it works

A node joins the overlay with a key, and a policy says which other nodes it may reach. From then on
it has a stable overlay address and can address any permitted peer by identity — the overlay hides
the fact that the peer may be behind NAT, on a different network, or freshly re-deployed. Membership
is by **policy, not by physical location**: a node that moves keeps its overlay identity, and a node
that is replaced can be given the same identity or a fresh one by decision rather than by where it
happens to run. The encrypted transport between any two nodes is [WireGuard](@/academy/glossary/wireguard.md);
the overlay is the machinery that distributes keys, assigns identities and arranges meetings.

- The **control plane** is coordination. It authenticates a joining node, distributes and rotates
  keys, assigns overlay identities, holds the access-control policy (which node may reach which),
  and *introduces* two peers to each other — telling each the other's candidate endpoints so they
  can attempt [NAT traversal](@/academy/glossary/nat-traversal.md). It decides reachability; it does
  not carry the traffic.
- The **data plane** is the encrypted packets themselves, flowing node-to-node over WireGuard. That
  flow can take a **direct** path when the networks allow a punch, or a **relayed** path through
  [DERP](@/academy/glossary/derp.md) when they do not. Either way the bytes are end-to-end encrypted
  between the two peers; a relay forwards ciphertext it cannot read.

The common error "the overlay makes it one hop" is true of the data plane between two overlay nodes
and false of a client's request to the edge, which is a separate leg no overlay arrangement removes.

## Keys, policy and names

This is the deepening: the pieces that make a tailnet more than a pile of hand-made WireGuard
tunnels, and the one invariant that keeps the coordinator off the data path.

- **The coordination server's role — and its limit.** A coordinator (the control plane's server) is
  a rendezvous and policy point: nodes log in to it, publish the endpoints at which they might be
  reachable, fetch the current key and policy for their permitted peers, and learn of changes. It is
  authoritative for *who is in the tailnet and who may reach whom*. It is emphatically **not** on the
  data path: once two peers have each other's keys and endpoints, their WireGuard tunnel runs
  directly (or via a relay), and a coordinator that went offline would stop new joins and policy
  changes while existing tunnels kept carrying traffic. The coordinator never holds the private keys
  that decrypt traffic, so it cannot read what the data plane carries even in principle.
- **Node keys versus disco keys.** A node carries more than one keypair, each with one job. The
  **node key** (its WireGuard identity) is what other nodes authenticate and encrypt to — the
  long-lived identity the policy names. A separate **discovery ("disco") key** is used only for the
  control-plane chatter of NAT traversal: probing candidate paths, exchanging the little messages
  that coordinate hole punching. Splitting them means the identity that *moves bytes* is not the same
  secret used to *find a path*, so path discovery can be reasoned about and rotated without touching
  the data-plane identity.
- **The ACL / tag policy model.** Reachability is expressed as policy, not wired by hand. Nodes carry
  **tags** (roles such as "edge" or "origin"), and an **access-control list** states which tags may
  open connections to which, on which ports. The effective permission between two nodes is the result
  of evaluating that policy — which is why overlay grants are **additive and must be read, not
  assumed**: the question "can the edge reach anything but the origin?" is answered by evaluating the
  ACL and probing negatively, never by trusting the intent behind it.
- **Key expiry and rotation.** Node keys **expire** on a schedule; an expired node must re-authenticate
  to the coordinator to keep its place, which bounds how long a lost or stolen key stays useful.
  Rotation is a control-plane event — a new key is distributed and the old one drops out of peers'
  tables — and it is one of the things a reviewer confirms actually happens, rather than assuming the
  default is in force.
- **MagicDNS.** The control plane can also serve names: each node gets a stable, human-readable name
  that resolves to its overlay address within the tailnet. This is a convenience of the control plane
  (it hands out names and the mapping), not a new capability of the data plane — the bytes still flow
  node-to-node over WireGuard once a name has resolved to an overlay address.

## A worked example

Because a node is reached by identity rather than by physical address, the overlay stays stable under
movement. *homeserver* (the home origin) and the exposed PaaS slug are each named, tagged nodes of the
tailnet. A client never addresses homeserver's residential IP — it never has one that is reachable. The
slug addresses homeserver by its overlay identity (or by its MagicDNS name, which resolves to that
identity), and that address does not change when homeserver's ISP reassigns its public address or when
the slug is rebuilt on a fresh replica.

Trace one change: homeserver's ISP gives it a new public address. homeserver tells the coordinator its new
candidate endpoints; the coordinator relays them to the slug (the only peer the policy lets reach
homeserver); the slug's existing WireGuard session to homeserver's *key* simply follows to the new endpoint.
No traffic touched the coordinator — it only re-introduced the endpoints. The ACL still says the slug
may reach homeserver and nothing else, so the blast radius of a compromised slug is bounded by policy,
not by the accident of where homeserver now sits.

## A diagram

<pre class="mermaid">
flowchart TB
  subgraph CP["Control plane — who may reach whom (never on the data path)"]
    direction LR
    K["Coordinator&lt;br/&gt;(login, endpoints, key distribution,&lt;br/&gt;MagicDNS names)"]
    ACL["ACL / tag policy&lt;br/&gt;which tag may reach which"]
    K --- ACL
  end
  subgraph DP["Data plane — encrypted bytes (WireGuard)"]
    direction LR
    N1["Node: edge slug&lt;br/&gt;tag:edge"]
    N2["Node: homeserver (origin)&lt;br/&gt;tag:origin"]
    REL(("DERP relay"))
    N1 &lt;--&gt;|"direct path (punched)"| N2
    N1 -.-&gt;|"relayed path (strict NAT)"| REL
    REL -.-&gt; N2
  end
  CP --&gt;|"introduces peers, hands out keys &amp; names"| DP
</pre>

<p class="fig-cap text-sm text-body-subtle">The coordinator decides membership, policy and names and
introduces peers; it never carries or can read the traffic. The bytes flow node-to-node, direct or
relayed, under keys the coordinator never holds.</p>

## Its place in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) the overlay is the
*only* way the exposed slug reaches the hidden origin: homeserver has no public address, so without the
tailnet the slug has nothing to forward to. The overlay's ACL is what bounds the blast radius of a
compromised slug — it can reach only what the policy grants — but because grants are additive, the
effective policy must be checked with real negative probes rather than assumed. The control/data
separation is also why a `401` at the [reverse proxy](@/academy/glossary/reverse-proxy.md) is not
proof that nothing reached the origin: the data plane may have carried the request before the
authorisation decision was made, which is why the paper's §3.2 insists on origin-side correlation.
See [WireGuard](@/academy/glossary/wireguard.md) for the transport and [DERP](@/academy/glossary/derp.md)
for the relayed path.

## How it is recognised and analysed

An overlay is auditable because its structure is enumerable: the node list, the key and allowed-IPs
of each node, the ACL and its tags, and the per-peer direct-or-relayed state are all inspectable from
a node's own diagnostics. For a security review the useful questions are defensive — is the
membership known and bounded, does a removed node's key no longer appear, has each key actually
expired and rotated on schedule, and does the *effective* reachability match the policy when probed
negatively. A tailnet is a graph (nodes, permitted edges), so reachability and shortest-path
questions over it are ordinary graph algorithms; algoglyph's
[interactive graph view](https://korczis.github.io/algoglyph/#/graph) and its
[pathfinding comparison](https://korczis.github.io/algoglyph/#/p/pathfinding-compare) are a hands-on
way to build intuition for exactly that kind of reachability analysis. The aim is to know and prove
the shape of the overlay, not to circumvent it.

## Use it live

The node list, the ACL-effective reachability and each peer's direct/relay state are exposed by the
running Majordomus surfaces: [the MCP surface](@/docs/mcp.md) for an attached client, the
[capability registry](@/docs/api-capabilities.md) and its [OpenAPI document](/openapi.json) for the
JSON API, the delivery view at [`/ui/`](@/docs/ui.md), and the live operating view at [`/cockpit/`](@/docs/cockpit.md).
The effective-reachability question is a graph computation you can run in the
[algoglyph graph workbench](https://korczis.github.io/algoglyph/#/graph).

## How it is measured — tests and benchmarks

The overlay's safety claims are checked by enumeration and negative probing, not by assertion.
Membership tests read the node list and assert that only the tagged nodes the policy expects are
present and that a removed node's key is gone. An **ACL test** is a matrix of positive and negative
reachability probes: it asserts the slug can open the one connection the policy grants and *fails* if
any other connection succeeds. A key-lifecycle test confirms a node key expires and rotates on
schedule. The direct-versus-relay path for each peer is read from node diagnostics and asserted
against the policy's permitted relays. Latency and throughput differences between a direct and a
relayed path are a benchmark; concrete figures are *deferred* until measured on the deployed nodes.

## Related work and references

- J. A. Donenfeld, *WireGuard: Next Generation Kernel Network Tunnel*, NDSS 2017 — the data plane.
- Tailscale architecture documentation — the control/data split, the coordination model, node vs
  disco keys, the ACL/tag policy model, and MagicDNS.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, the traversal the control plane
  coordinates.
- ADR 0202 (route to identity; addresses as observation) and ADR 0204 (tailnet-first; public via a
  managed tunnel and an access layer), which the paper cites.

See also [WireGuard](@/academy/glossary/wireguard.md), [DERP](@/academy/glossary/derp.md),
[NAT traversal](@/academy/glossary/nat-traversal.md), and the
[reverse proxy](@/academy/glossary/reverse-proxy.md) the edge runs over this overlay.
{% endraw %}
