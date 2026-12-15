+++
title = "Glossary"
description = "Every term the edge paper leans on, each one its own page where it is finished: a perex, a full explanation, a worked example, a maximizable diagram, a link to the live product, and links to the terms around it. Security techniques are explained at the level of understanding and detection, never as attack recipes."
sort_by = "title"
template = "academy-index.html"
weight = 20
+++
{% raw %}
Each entry is meant to stand alone: a reader who wants only to understand *WireGuard* or *NAT
traversal* should not have to read the whole paper. A finished entry carries a short perex, a full
explanation written to the standard of the paper, a worked example, a maximizable diagram, its tags,
a link into the running product, cross-links to the terms around it, and references — in both
languages. Where a term is a security technique, it is explained at the level of understanding and
detection — what it is, how it is recognised and analysed — and never as an operational recipe for
attacking a system.

The cards above are the entries that are finished. Ten terms are now full bilingual pages, grouped by
theme:

- **Reaching a machine behind NAT** — [NAT traversal](@/academy/glossary/nat-traversal.md),
  [STUN](@/academy/glossary/stun.md), [ICE](@/academy/glossary/ice.md) and
  [hole punching](@/academy/glossary/hole-punching.md).
- **The encrypted overlay** — [WireGuard](@/academy/glossary/wireguard.md), the
  [overlay / tailnet](@/academy/glossary/overlay-tailnet.md) it builds, and the
  [DERP relay](@/academy/glossary/derp.md).
- **The edge, the proxy and the gate** — [reverse proxy](@/academy/glossary/reverse-proxy.md),
  [load balancing](@/academy/glossary/load-balancing.md) and
  [deny by default](@/academy/glossary/deny-by-default.md).

## Still being written

The paper names more terms than have their own page yet. Each will become a bilingual, paper-quality
entry in the same form; until then they are defined here, and the issue I5188 tracks them as the
remaining work.

- **TURN** — the standard relay protocol DERP generalises; the fallback path when no direct path can
  be opened. (DERP, the supervised path's relay, has its own page.)
- **Userspace networking** — running the network stack as an ordinary process rather than in the
  kernel, which is how the overlay runs inside one slug without privileged access. (Covered within
  the WireGuard page; a page of its own is planned.)
- **Routing / routes** — how a request's host and path select which backend serves it, bound to a
  service identity rather than to an address.
- **Split-horizon DNS** — serving a different answer for the same name depending on who asks, so an
  internal client reaches the origin directly and an external one reaches the edge. Deferred in v1.
- **Header hygiene** — stripping and rewriting the headers a proxy forwards so a client cannot forge
  trust the origin would otherwise believe. (Covered within the reverse-proxy page.)
- **ACL grants** — the overlay's access-control list: which node may reach which, checked as
  effective policy and with real negative probes, not assumed from presence on the network.
- **Ephemeral auth keys** — short-lived, single-use keys a node uses to join the overlay, so a
  leaked key expires rather than granting lasting access.
- **Scale-to-zero** — a platform stopping a slug that has no traffic, and what the paper's
  home-origin outage budget has to say about the cold start that follows.
- **Health check / failover** — how an edge decides a backend is unhealthy, and why a false
  "healthy" or an unsafe retry can be worse than a plain error. (Covered within the load-balancing
  page.)
- **Bearer / mTLS** — a bearer token proves possession; mutual TLS proves identity on both ends. Why
  a bearer accepted at the edge has, for now, no defined authorisation meaning at the origin.
- **Single point of failure** — one component whose loss takes the whole path down, and where the
  edge design concentrates risk and where it must not.
{% endraw %}
