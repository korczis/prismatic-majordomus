+++
title = "Academy"
description = "The technical reports and the glossary behind Majordomus. Long-form design records with interactive, maximizable figures, and a term-by-term reference — each piece bilingual (EN + CS), each claim marked as designed, built or deferred, and every term wired to the live product it describes."
sort_by = "weight"
template = "academy.html"
weight = 6
+++
{% raw %}
The academy is the **peer-reviewed layer of Majordomus**: the place where a design is written down
in full, argued from first principles, and held to evidence. It is built like a small research
programme rather than a manual. A **technical report** makes a thesis, states the threat model it
must survive, derives the design, and reports an evaluation — including, as plainly as the
successes, what is **not yet true**. A **glossary** turns every concept the report leans on into a
self-contained paper of its own, so a single idea can be studied without reading the whole report,
and every paper is reachable from every mark that names it.

Three commitments separate this from an encyclopedia. First, **honesty of status**: each claim is
labelled *designed*, *built*, or *deferred*, and a thing that is built but not yet proven in
production says so. Second, **every claim is wired to the running system** — the term you read links
to the live capability that implements it, its HTTP and MCP surface, and the data that proves it, so
a reader can move from the definition to the evidence in one click (see *Methods* below). Third, an
**ethics of scope**: where a concept is a security technique it is treated as an object of study for
the **defender and the open-source investigator** — what it is, how it is *recognised, measured and
analysed* — and never as an operational recipe for attacking a system.

## The whole system, on one map

The first report describes a **role inversion**: a small, internet-exposed slug on a
Platform-as-a-Service host becomes an authenticated edge in front of a large home server that sits
behind NAT and has no public address, reachable only across an encrypted overlay. Every term in the
glossary is one piece of that picture. The map below is the picture; the figure is maximizable
(press Expand, or <kbd>f</kbd>) and the terms beneath it link to their pages.

<figure id="academy-concept" data-academy-graph="concept" class="not-format my-8">
  <div class="overflow-hidden rounded-base border border-default bg-neutral-primary-soft">
    <div class="flex flex-wrap items-center gap-2 border-b border-default px-4 py-3">
      <span class="font-mono text-xs uppercase tracking-wide text-body-subtle">The role inversion, as a layered graph</span>
      <div class="ms-auto flex flex-wrap items-center gap-2">
        <div class="inline-flex" role="group" aria-label="Zoom">
          <button type="button" data-academy-graph-zoom="out" hidden aria-label="Zoom out" title="Zoom out" class="rounded-s-base border border-default bg-neutral-primary-soft px-2.5 py-1 text-xs font-medium text-body hover:bg-neutral-secondary-medium hover:text-heading focus:z-10 focus:outline-none focus:ring-2 focus:ring-brand">&minus;</button>
          <button type="button" data-academy-graph-zoom="in" hidden aria-label="Zoom in" title="Zoom in" class="-ms-px border border-default bg-neutral-primary-soft px-2.5 py-1 text-xs font-medium text-body hover:bg-neutral-secondary-medium hover:text-heading focus:z-10 focus:outline-none focus:ring-2 focus:ring-brand">+</button>
          <button type="button" data-academy-graph-fit hidden title="Fit the whole graph" class="-ms-px rounded-e-base border border-default bg-neutral-primary-soft px-2.5 py-1 text-xs font-medium text-body hover:bg-neutral-secondary-medium hover:text-heading focus:z-10 focus:outline-none focus:ring-2 focus:ring-brand">Fit</button>
        </div>
        <button type="button" data-academy-graph-expand hidden aria-pressed="false" class="rounded-base border border-default px-2.5 py-1 text-xs font-medium text-body hover:bg-neutral-secondary-medium hover:text-heading focus:outline-none focus:ring-2 focus:ring-brand">Expand</button>
      </div>
    </div>
    <div class="relative min-w-0"><div class="h-80 min-w-0 sm:h-96 lg:h-[32rem]" data-academy-graph-canvas aria-hidden="true"></div></div>
    <p class="border-t border-default px-4 py-2 text-xs text-body-subtle" data-academy-graph-note>Loading the interactive layered graph; the text map below is the same picture.</p>
  </div>
  <figcaption class="mt-3 text-sm text-body-subtle">The role inversion as a directed, layered graph, drawn with Cytoscape and laid out by ELK: a request flows client &rarr; edge &rarr; overlay &rarr; origin, and the overlay chooses a direct or a DERP-relayed path. Oriented, non-crossing and theme-aware; press <kbd>Expand</kbd> (or <kbd>f</kbd>) to maximise. Each box links to its glossary term.</figcaption>
  <details class="mt-4 rounded-base border border-default bg-neutral-primary-soft"><summary class="cursor-pointer px-4 py-3 text-sm font-medium text-heading">The same map as text — 7 nodes, 7 edges</summary><ul class="divide-y divide-default border-t border-default text-sm"><li class="px-4 py-3"><strong class="text-heading">Client</strong> (public internet) — HTTPS &rarr; Reverse proxy</li><li class="px-4 py-3"><strong class="text-heading">Reverse proxy</strong> (PaaS edge) &rarr; Authorise</li><li class="px-4 py-3"><strong class="text-heading">Authorise — deny by default</strong> (PaaS edge) — authorised, over WireGuard &rarr; NAT traversal</li><li class="px-4 py-3"><strong class="text-heading">NAT traversal</strong> (overlay) — chooses &rarr; Direct path; chooses &rarr; DERP relay</li><li class="px-4 py-3"><strong class="text-heading">Direct path</strong> (overlay) &rarr; Majordomus control plane</li><li class="px-4 py-3"><strong class="text-heading">DERP relay</strong> (overlay) &rarr; Majordomus control plane</li><li class="px-4 py-3"><strong class="text-heading">Majordomus control plane</strong> (home origin, behind NAT)</li></ul></details>
  <script type="application/json" class="academy-graph-data">{"direction":"RIGHT","nodes":[{"id":"net","label":"Public internet","kind":"group"},{"id":"edge","label":"PaaS edge — the exposed slug","kind":"group"},{"id":"overlay","label":"Encrypted overlay — WireGuard tailnet","kind":"group"},{"id":"home","label":"Home — origin (homeserver), behind NAT","kind":"group"},{"id":"client","parent":"net","label":"Client — browser · curl · MCP client"},{"id":"rp","parent":"edge","label":"Reverse proxy (one axum process)","route":"/academy/glossary/reverse-proxy/"},{"id":"gate","parent":"edge","label":"Authorise — deny by default","route":"/academy/glossary/deny-by-default/"},{"id":"trav","parent":"overlay","label":"NAT traversal — STUN · ICE · hole punching","route":"/academy/glossary/nat-traversal/"},{"id":"direct","parent":"overlay","label":"Direct path (when NAT allows)"},{"id":"relay","parent":"overlay","label":"DERP relay (when it does not)","route":"/academy/glossary/derp/"},{"id":"origin","parent":"home","label":"Majordomus control plane","route":"/docs/ui/"}],"edges":[{"source":"client","target":"rp","label":"HTTPS"},{"source":"rp","target":"gate","label":""},{"source":"gate","target":"trav","label":"authorised, over WireGuard"},{"source":"trav","target":"direct","label":"chooses"},{"source":"trav","target":"relay","label":"chooses"},{"source":"direct","target":"origin","label":""},{"source":"relay","target":"origin","label":""}]}</script>
</figure>

The figures throughout the academy are laid out as **directed, layered graphs**, so their edges are
oriented and do not cross; the same layered ordering, the shortest-path selection that ICE and a
relay chooser rely on, and the community detection a fast-flux investigator applies are **runnable
algorithms**, not pictures, in the [algoglyph graph workbench](https://korczis.github.io/algoglyph/#/graph) —
change the input and watch the layout and the path change. The control plane each box in the map
belongs to is the **live Majordomus product**: its capabilities are callable as
[MCP tools](@/docs/mcp.md) and over HTTP from the [capability registry](@/docs/api-capabilities.md),
the machine-readable contract is the [OpenAPI document](/openapi.json) with Swagger UI beside it, and
the running delivery is at [`/ui/`](@/docs/ui.md). Every glossary paper closes with a **"Use it live"** section
that names the exact tool, route and dataset for the concept it defines.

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

## How the academy is kept honest — methods, tests and benchmarks

An academic claim is only as good as the evidence a reader can check, so every page here is held to
the same standard the product is.

- **Every figure is reproducible, not decorative.** The concept map and the architecture figure are
  generated from the system's own model and laid out deterministically (Cytoscape + ELK); the
  request-path animation (p5.js) and the latency chart (ECharts) are driven by declared data, not
  hand-drawn. The algorithms behind the layouts and path choices are the runnable ones in
  [algoglyph](https://korczis.github.io/algoglyph/#/graph).
- **Every claim is marked and traceable.** *Designed / built / deferred* is not a mood but a status
  the repository can prove; a *built* claim names the capability and the test that exercises it, and
  a reader can follow the link to the live tool and the OpenAPI contract.
- **The pages are tested.** The academy ships end-to-end checks that each figure renders and each
  interactive control works (the academy-graph and request-path interaction specs, cases 5338 and
  5342), and the whole site is walked — every internal link must resolve — before it is allowed to
  deploy. A page whose figure or cross-link breaks fails the build; it does not ship.
- **Numbers are benchmarked, never asserted.** Where a page gives a latency, a cold-start time or a
  path-selection cost, that number comes from a recorded measurement with its method stated, so it
  can be re-run and contested rather than believed. Claims the system cannot yet measure are marked
  *deferred* instead of guessed.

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

**The relay and the transport**
&middot; [TURN](@/academy/glossary/turn.md) `relay` `fallback`
&middot; [userspace networking](@/academy/glossary/userspace-networking.md) `tailscaled` `netstack`
&middot; [routing and routes](@/academy/glossary/routing.md) `identity` `route-table`

**Names, headers and the gate's trust**
&middot; [split-horizon DNS](@/academy/glossary/split-horizon-dns.md) `horizon` `deferred`
&middot; [header hygiene](@/academy/glossary/header-hygiene.md) `X-Forwarded-For` `spoofing`
&middot; [ACL grants](@/academy/glossary/acl-grants.md) `least-privilege` `negative-probe`

**Keys, tokens and identity**
&middot; [ephemeral auth keys](@/academy/glossary/ephemeral-auth-keys.md) `single-use` `TTL`
&middot; [bearer / mTLS](@/academy/glossary/bearer-mtls.md) `possession` `identity`

**Availability and failure**
&middot; [scale-to-zero](@/academy/glossary/scale-to-zero.md) `cold-start` `cost`
&middot; [health check / failover](@/academy/glossary/health-check-failover.md) `idempotence` `retry`
&middot; [single point of failure](@/academy/glossary/single-point-of-failure.md) `SPOF` `blast-radius`

**Studied as a defender — OSINT and detection**
&middot; [DNS fast-flux](@/academy/glossary/dns-fast-flux.md) `passive-DNS` `clustering`
&middot; [onion routing / Tor](@/academy/glossary/onion-routing-tor.md) `circuits` `attribution`

Every term the paper leans on now has its own bilingual, paper-quality page. The two OSINT entries —
fast-flux and onion routing — are explained strictly at the level of understanding and detection: how
the technique works, and how an investigator **recognises, clusters and attributes** it, never as an
operational recipe. See the full **[glossary](@/academy/glossary/_index.md)**.
{% endraw %}
