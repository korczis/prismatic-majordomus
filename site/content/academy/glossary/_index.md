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

The cards above are the entries, and every one of them is now a full bilingual page — a perex, a
rigorous mechanism, a worked example, a maximizable diagram, a detection section and references, in
both English and Czech. They are grouped here by theme so a reader can follow one thread of the
design rather than the alphabet:

- **Reaching a machine behind NAT** — [NAT traversal](@/academy/glossary/nat-traversal.md),
  [STUN](@/academy/glossary/stun.md), [ICE](@/academy/glossary/ice.md),
  [hole punching](@/academy/glossary/hole-punching.md) and, when no direct path can be opened,
  [TURN](@/academy/glossary/turn.md).
- **The encrypted overlay** — [WireGuard](@/academy/glossary/wireguard.md),
  [userspace networking](@/academy/glossary/userspace-networking.md) (how it runs unprivileged in one
  slug), the [overlay / tailnet](@/academy/glossary/overlay-tailnet.md) it builds, and the
  [DERP relay](@/academy/glossary/derp.md).
- **The edge, the proxy and the gate** — [reverse proxy](@/academy/glossary/reverse-proxy.md),
  [routing and routes](@/academy/glossary/routing.md),
  [header hygiene](@/academy/glossary/header-hygiene.md),
  [load balancing](@/academy/glossary/load-balancing.md) and
  [deny by default](@/academy/glossary/deny-by-default.md).
- **Identity, keys and access** — [ACL grants](@/academy/glossary/acl-grants.md),
  [ephemeral auth keys](@/academy/glossary/ephemeral-auth-keys.md) and
  [bearer tokens and mTLS](@/academy/glossary/bearer-mtls.md).
- **Availability and failure** — [scale-to-zero](@/academy/glossary/scale-to-zero.md),
  [health check and failover](@/academy/glossary/health-check-failover.md) and the
  [single point of failure](@/academy/glossary/single-point-of-failure.md) the design must not create.
- **Names and horizons** — [split-horizon DNS](@/academy/glossary/split-horizon-dns.md), the benign
  case of answering a name differently depending on who asks.
- **Studied the way a defender studies an adversary** — two concealment techniques explained for the
  open-source investigator, at the level of recognition, clustering and honest attribution, never as
  attack recipes: [DNS fast-flux](@/academy/glossary/dns-fast-flux.md) and
  [onion routing and Tor](@/academy/glossary/onion-routing-tor.md).

Every term the paper leans on now has its own finished page; the issue **I5188** tracked them from
first draft to this depth.
{% endraw %}
