+++
title = "Glossary"
description = "Every term the edge paper leans on, each one its own page where it is finished: a perex, a full explanation, a diagram, and links to the terms around it. Security techniques are explained at the level of understanding and detection, never as attack recipes."
sort_by = "title"
template = "academy-index.html"
weight = 20
+++
{% raw %}
Each entry is meant to stand alone: a reader who wants only to understand *WireGuard* or *NAT
traversal* should not have to read the whole paper. A finished entry carries a short perex, a
full explanation written to the standard of the paper, a diagram, its tags, cross-links to the
terms around it, and references. Where a term is a security technique, it is explained at the
level of understanding and detection — what it is, how it is recognised and analysed — and never
as an operational recipe for attacking a system.

The cards above are the entries that are finished. The terms below are named by the paper and
are being written in the same bilingual, paper-quality form; each will become its own page.

## Core networking

- **NAT** — network address translation: how a router lets many private addresses share one
  public address, and why that one-way mapping is the reason a home server cannot be dialled from
  the internet.
- **Hole punching** — the trick two peers behind NAT use to open a direct path: each sends
  outbound first so both routers hold a mapping, coordinated by a third party that can reach both.
- **STUN** — Session Traversal Utilities for NAT: the small request a host makes to learn the
  public address and port its own NAT assigned it, the first fact any traversal needs.
- **ICE** — Interactive Connectivity Establishment: the procedure that gathers every candidate
  path between two peers, tries them in priority order, and keeps the one that works.

## Overlay and relay

- **Relay / TURN** — when no direct path can be opened, traffic is forwarded through a server
  both peers can reach; TURN is the standard form, a relay the supervised path explicitly allows.
- **Overlay / tailnet** — a private network built in software on top of the public internet, so
  two machines address each other by stable overlay identities regardless of where they sit.

## Control, data and process

- **Control plane vs data plane** — the separation between the signalling that decides how a
  connection is set up and the bytes of the connection itself; a core honesty of the edge design.
- **Userspace networking** — running the network stack as an ordinary process rather than in the
  kernel, which is how the overlay runs inside one slug without privileged access.

## Proxy and routing

- **Reverse proxy** — a server that accepts a client's request and forwards it to an origin on
  the client's behalf; the role the exposed slug plays for the home server.
- **Load balancing** — spreading requests across interchangeable backends, and why the paper
  refuses to treat non-interchangeable runtimes as a pool.
- **Routing / routes** — how a request's host and path select which backend serves it, bound to a
  service identity rather than to an address.
- **Split-horizon DNS** — serving a different answer for the same name depending on who asks, so
  an internal client reaches the origin directly and an external one reaches the edge.

## Security and identity

- **Header hygiene** — stripping and rewriting the headers a proxy forwards so that a client
  cannot forge trust the origin would otherwise believe.
- **ACL grants** — the overlay's access-control list: which node may reach which, checked as
  effective policy and with real negative probes, not assumed from presence on the network.
- **Ephemeral auth keys** — short-lived, single-use keys a node uses to join the overlay, so a
  leaked key expires rather than granting lasting access.
- **Scale-to-zero** — a platform stopping a slug that has no traffic, and what the paper's
  home-origin outage budget has to say about the cold start that follows.
- **Health check / failover** — how an edge decides a backend is unhealthy, and why a false
  "healthy" or an unsafe retry can be worse than a plain error.
- **Bearer / mTLS** — a bearer token proves possession; mutual TLS proves identity on both ends.
  Why a bearer accepted at the edge has, for now, no defined authorisation meaning at the origin.
- **Single point of failure** — one component whose loss takes the whole path down, and where the
  edge design concentrates and where it must not.
{% endraw %}
