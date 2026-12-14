+++
title = "ACL grants"
description = "The overlay's access-control list: which node may reach which, on which ports, bound to a service identity rather than an address — and why the edge design confirms reachability with real negative probes, never assuming it from presence on the tailnet."
template = "page.html"
[extra]
lang = "en"
tags = ["ACL", "access-control", "least-privilege", "overlay", "negative-probe"]
related = ["academy/glossary/header-hygiene/", "academy/glossary/bearer-mtls/", "academy/glossary/ephemeral-auth-keys/"]
[extra.translations]
cs = "academy/glossary/acl-opravneni/"
+++
{% raw %}
## Perex

**ACL grants** are the rules of the overlay's access-control list: statements of the form *this
identity may reach that identity, on these ports*, evaluated for every connection the overlay
carries. The important word is **grant** — the list is default-deny, so a connection is refused
unless some rule allows it, and each rule is a positive, least-privilege permission bound to a
*service identity* (a tag or a node name) rather than to an address that can change or be borrowed. In
the edge design the ACL is what makes "the slug is on the tailnet" not the same as "the slug can reach
everything": being a node of the overlay grants nothing by itself. And because a configured rule is
only a claim about behaviour, the design confirms the ACL with **real negative probes** — attempting
a path that policy should forbid and recording that it fails — rather than trusting the configuration
to mean what it says.

## Identity, not address

An ordinary firewall rule names addresses: allow `10.0.0.5` to reach `10.0.0.9:443`. Addresses are a
poor basis for trust on an overlay, where they are assigned by the coordinator, can be reused, and say
nothing about *what* a node is. Overlay ACLs instead name **identities**: tags such as `tag:edge` and
`tag:origin`, or node names, assigned when a node joins and authenticated cryptographically. A grant
then reads `tag:edge → tag:origin:443` — the edge slug may reach the origin on 443, and that is the
whole of what it may do. If the edge is compromised, the blast radius is bounded by its grants, not by
its position on the network: it can reach `tag:origin:443` and nothing else, because nothing else was
granted.

## The mechanism, step by step

1. **Tags assigned at join.** When a node joins the overlay it is issued one or more tags, bound to
   its key by the coordinator. The slug carries `tag:edge`; the home server carries `tag:origin`.
2. **Grants, default-deny.** The ACL is a list of allow rules over `(source identity, destination
   identity, ports)`. Anything no rule allows is denied; there is no implicit "same network, therefore
   reachable."
3. **Evaluated on connection.** Every connection attempt is checked against the grants. The decision
   is made by the overlay, not left to the destination's own firewall, so a node cannot be reached by
   a peer the ACL did not permit even to open the socket.
4. **Least privilege.** A grant names the narrowest ports that the function needs. The edge needs the
   origin's HTTPS port; it does not need the origin's SSH port, so no grant mentions it.

**Worked example (illustrative).** The ACL grants exactly one edge-to-origin path:

> `grant: src = tag:edge, dst = tag:origin, ports = [443]`

A positive probe from the edge opens `tag:origin:443` and succeeds — the authorised path works. A
**negative probe** from the same edge attempts `tag:origin:22` (SSH) and is **refused at the overlay**,
before the origin's own `sshd` is ever involved:

> `tag:edge → tag:origin:22  →  DENIED (no grant)`

The negative probe is the evidence. It does not demonstrate an attack; it demonstrates that a path the
policy forbids genuinely cannot be opened — the ACL is effective, not merely written down.

## How it is recognised and analysed

The failure mode an ACL analysis hunts is the *gap between configuration and effect*: a rule that
reads correctly but does not bind (a tag never assigned, a port range wider than intended, a stale
grant for a node long gone). The method is to treat the grants as a directed graph — identities are
nodes, grants are edges labelled with ports — and to compare the graph the configuration *declares*
against the graph the probes *observe*. Every declared edge owes a positive probe that it works;
every non-edge that matters owes a negative probe that it fails. A reachable destination with no
granting edge is a leak; a granted edge no probe confirmed is an untested claim. This reachability
analysis over a labelled graph is the same shape of computation explored interactively at
[algoglyph](https://korczis.github.io/algoglyph/#/graph), where paths through a graph are searched and
compared. The posture is verification and least privilege — understanding what is reachable and
proving what is not — never a procedure for finding a way through someone else's ACL.

## A diagram

<pre class="mermaid">
flowchart LR
  E["tag:edge&lt;br/&gt;(exposed slug)"]
  O["tag:origin&lt;br/&gt;(home server)"]
  X["tag:origin:22&lt;br/&gt;(SSH — not granted)"]
  E --&gt;|"grant: 443 ✓ (probed, works)"| O
  E -.-&gt;|"no grant: 22 ✗ (probed, DENIED)"| X
</pre>


## Its role in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the ACL is what gives
the claim "a compromised edge has a bounded blast radius" its teeth. The paper insists that effective
reachability between nodes be *confirmed with real negative probes* rather than assumed from the fact
that two nodes share an overlay — the ACL grants are precisely where that insistence lives. Presence on
the [overlay / tailnet](@/academy/glossary/overlay-tailnet.md) is necessary but not sufficient; the
grant is what turns presence into permission, and the probe is what turns permission into evidence. It
is [deny by default](@/academy/glossary/deny-by-default.md) applied to the data plane: the overlay
refuses every path no grant allows, and the design proves it by trying one and watching it fail.

## Use it live

The edge and its overlay are coordinated by the Majordomus control plane, whose capabilities are
reachable as tools and as HTTP. The MCP tools are documented at [the MCP surface](@/docs/mcp.md) and
the registry at [the capability registry](@/docs/api-capabilities.md); the machine-readable contract
is the [OpenAPI document](/openapi.json); and the running delivery for a person is at [/ui/](/ui/).

## Related work and references

- Tailscale ACL / *grants* model — tag-based, default-deny access policy over a WireGuard overlay.
- *Zero Trust Architecture* (NIST SP 800-207) — identity-bound access and "never trust, always verify".
- The *principle of least privilege* (Saltzer & Schroeder, 1975).

See also [deny by default](@/academy/glossary/deny-by-default.md), which the ACL applies to the data
plane; [header hygiene](@/academy/glossary/header-hygiene.md), the same refusal to trust an inbound
claim at the HTTP layer; [ephemeral auth keys](@/academy/glossary/ephemeral-auth-keys.md), how a node
earns a tag; [bearer tokens and mTLS](@/academy/glossary/bearer-mtls.md); and the paper
[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md).
{% endraw %}
