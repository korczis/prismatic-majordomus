+++
title = "Academy"
description = "The technical reports and the glossary behind Majordomus. Long-form design records with interactive, maximizable figures, and a term-by-term reference — each piece bilingual (EN + CS), each claim marked as designed, built or deferred, and every term wired to the live product it describes."
sort_by = "weight"
template = "academy.html"
weight = 6
+++
{% raw %}
The academy is where a design is written down in full and kept honest. A technical report states
what was decided, why, and — as plainly — what is **not yet true**; a glossary gives every term the
report leans on its own page, so a reader can follow one idea without reading the whole paper.
Nothing here is a brochure. A claim that is only designed says so; a claim that is built but not yet
proven in production says that too. Where a term is a security technique it is explained at the level
of **understanding and detection** — what it is, how it is recognised and analysed — and never as an
operational recipe for attacking a system.

## The whole system, on one map

The first report describes a **role inversion**: a small, internet-exposed slug on a
Platform-as-a-Service host becomes an authenticated edge in front of a large home server that sits
behind NAT and has no public address, reachable only across an encrypted overlay. Every term in the
glossary is one piece of that picture. The map below is the picture; the figure is maximizable
(press Expand, or <kbd>f</kbd>) and the terms beneath it link to their pages.

<pre class="mermaid">
flowchart LR
  subgraph NET["Public internet"]
    direction TB
    C["Client&lt;br/&gt;browser · curl · MCP client"]
  end

  subgraph EDGE["PaaS edge — the exposed slug"]
    direction TB
    RP["Reverse proxy&lt;br/&gt;(one axum process)"]
    GATE{"Authorise&lt;br/&gt;deny by default"}
    RP --&gt; GATE
  end

  subgraph OV["Encrypted overlay — WireGuard tailnet"]
    direction TB
    subgraph CP["Control plane"]
      direction TB
      TRAV["NAT traversal:&lt;br/&gt;STUN · ICE · hole punching"]
    end
    subgraph DP["Data plane"]
      direction TB
      DIRECT(["Direct path&lt;br/&gt;(when NAT allows)"])
      RELAY(["DERP relay&lt;br/&gt;(when it does not)"])
    end
    TRAV -. chooses .-&gt; DIRECT
    TRAV -. chooses .-&gt; RELAY
  end

  subgraph HOME["Home — origin (proton), behind NAT"]
    direction TB
    O["Majordomus control plane"]
  end

  C --&gt;|"HTTPS request / response"| RP
  GATE --&gt;|"authorised, over WireGuard"| DP
  DIRECT --&gt; O
  RELAY --&gt; O
</pre>


The figures throughout the academy are laid out as **directed, layered graphs**, so their edges are
oriented and do not cross; the same layered ordering and the shortest-path selection that ICE and a
relay chooser rely on are interactive, as runnable algorithms, at
[algoglyph](https://korczis.github.io/algoglyph/#/graph).

## Start here — a reading path

Read in this order and each page rests on the one before it.

1. **[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md)**, §1–§2 — why neither
   box is reachable, and the inversion that answers it.
2. **[NAT traversal](@/academy/glossary/nat-traversal.md)** — the problem the whole design starts from.
3. **[STUN](@/academy/glossary/stun.md) → [ICE](@/academy/glossary/ice.md) →
   [hole punching](@/academy/glossary/hole-punching.md)** — the three moves that open a direct path,
   and why one of them sometimes cannot.
4. **[WireGuard](@/academy/glossary/wireguard.md)** and the
   **[overlay / tailnet](@/academy/glossary/overlay-tailnet.md)** it builds — the encrypted transport
   and the control-plane/data-plane split that keeps the design honest.
5. **[DERP](@/academy/glossary/derp.md)** — the relay that makes the relayed path co-equal, not a
   failure.
6. **[Reverse proxy](@/academy/glossary/reverse-proxy.md)** and the
   **[deny-by-default](@/academy/glossary/deny-by-default.md)** gate — what the edge actually does,
   and why the gate, not the proxy, is the security boundary.
7. The rest of **[the paper](@/academy/papers/mj-tr-0257.md)** — threat model, implementation,
   evaluation, and the limitations it refuses to hide.

## The glossary, by theme

Each entry stands alone: a perex, a rigorous explanation of the real mechanism, a worked example and
a maximizable figure, a "how it is recognised and analysed" section, its role in the edge design,
cross-links, and references — in both languages.

**Reaching a machine behind NAT**
&middot; [NAT traversal](@/academy/glossary/nat-traversal.md) `NAT` `traversal`
&middot; [STUN](@/academy/glossary/stun.md) `reflexive-address` `RFC-5389`
&middot; [ICE](@/academy/glossary/ice.md) `candidate` `priority`
&middot; [hole punching](@/academy/glossary/hole-punching.md) `simultaneous-open`

**The encrypted overlay**
&middot; [WireGuard](@/academy/glossary/wireguard.md) `cryptokey-routing` `userspace`
&middot; [overlay / tailnet](@/academy/glossary/overlay-tailnet.md) `control-plane` `data-plane`
&middot; [DERP (relay)](@/academy/glossary/derp.md) `relay` `fallback`

**The edge, the proxy and the gate**
&middot; [reverse proxy](@/academy/glossary/reverse-proxy.md) `ingress` `header-hygiene`
&middot; [load balancing](@/academy/glossary/load-balancing.md) `deferred` `idempotence`
&middot; [deny by default](@/academy/glossary/deny-by-default.md) `authorization` `blast-radius`

The glossary index lists every term the paper leans on, including the ones still being written into
their own pages — relay/TURN variants, userspace networking, routing, split-horizon DNS, header
hygiene, ACL grants, ephemeral auth keys, scale-to-zero, health checks and failover, bearer/mTLS and
the single point of failure. See the full **[glossary](@/academy/glossary/_index.md)**.
{% endraw %}
