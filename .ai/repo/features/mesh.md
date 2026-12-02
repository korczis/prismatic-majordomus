---
schema: feature/v1
id: mesh
kind: feature
title: Sessions on several machines work one repository without colliding
short_title: Mesh
headline: Majordomus runtimes of one repository — on one machine or several — discover each other, link through a signed handshake, and share sessions, claims, handovers and reviews through one replicated journal that survives disconnects, crashes and partitions.
summary: Each runtime is a key-authenticated participant; discovery (multicast, broadcast, rendezvous, seeds) only finds candidates, and a signed handshake admits a link only for the same repository, a compatible protocol and a trusted key. Linked runtimes replicate one signed event journal every heartbeat and fold it into the same state everywhere, so an exclusive claim on one machine refuses an overlapping claim on another, a handover published on one is consumed on another, and a runtime that crashes expires everywhere on its own. The CLI, HTTP, OpenAPI, MCP and the Cockpit render the same state, and every guarantee is held by tests over real processes and a container lab on a real network.
status: stable
weight: 45
domain: coordination
featured: true
areas: [coordination]
modules: [mesh]
kinds: [mesh-declaration]
rules: [project.mesh-is-observation-not-authority, project.mesh-cooperation-is-authenticated]
docs: [docs/MESH.md]
adrs: [adr-0050, adr-0067]
claims: [mesh-cooperation-links, mesh-claims-cross-runtime, mesh-repository-isolation, mesh-liveness-expiry, mesh-three-runtime-convergence, mesh-network-acceptance, mesh-observation-not-authority, mesh-one-registry, mesh-off-by-default]
use_cases: []
cockpit: [mesh]
related: [coordination]
tags: [mesh, discovery, cooperation, network, security, distributed]
---

## What it does

Several AI coding sessions — two terminals on a laptop, a desktop, a build machine — work
one repository. With an enabled `mesh` declaration each checkout's server is a runtime of
the mesh: it announces itself (signed, over multicast, a broadcast fallback, a rendezvous,
or declared seeds), and when it finds a runtime of the **same repository** whose key it
**trusts**, the two open a link through a signed handshake. From then on, every heartbeat,
they exchange what the other lacks of one journal of signed events:

- **sessions** — who is working, with which client, on which issue, branch and head;
  the peer board's announcements are projected in automatically;
- **claims** — an exclusive claim made on one machine refuses an overlapping claim on every
  linked machine, `claim_conflict` naming the claim it meets;
- **handovers** — `mesh handover publish` on one machine, `mesh handover consume` on
  another, and the record lands where `majordomus handover --resolve` finds it;
- **reviews** — ask a named runtime for a review and see its answer on your machine.

Every linked runtime folds the same events into the same state and prints the same digest.
A runtime that stops beating — killed, crashed, cut off — expires on its peers within the
declared expiry, its claims stop excluding, and when it comes back it reconnects as the same
runtime. `majordomus mesh peers`, `mesh state`, `mesh verify`, `/api/v1/mesh/*`, the MCP
tools and the Cockpit's Mesh page show machines, runtimes, sessions, claims, links and why
anything was refused.

## What it does not do

It does not trust the network: discovery finds candidates and grants nothing, a link needs
the same repository, a compatible protocol and a trusted key, and nothing a peer sends
executes anything. It is not a strongly consistent lock service — during a partition both
sides may claim the same scope, and the conflict is named with one winner after healing.
It encrypts only what goes to an `https://` endpoint: a hub or seed declared that way is
reached over TLS with its certificate verified, and cleartext to a public address is
refused, so every other link belongs on a private network or an overlay such as a tailnet.
It does not traverse NAT by itself and does not copy source files — git owns the code; the
mesh carries what people and agents say about their work. And it sends nothing until a
person commits `enabled: true` and lists the keys to trust.

## The hosted hub

One hub is public: `https://prismatic-majordomus.gigalixirapp.com`, a server of this
repository on one free Gigalixir instance (ADR 0220). Its node key comes from a platform
secret, so it is the same key across restarts and deploys, and the mesh declaration lists
that key and that URL. A node that can reach nothing else on another network registers
with it and links to it over TLS. Linked runtimes relay the signed journal, so two machines
with no path between them see each other's sessions and claims through the hub. The hub
cannot forge or alter those events, because each one is signed by the machine that wrote it.

It is optional and never a dependency. It is one instance on a free tier that can restart
it, so a node that cannot reach it backs off as from any hub and keeps every other path. A
caller the mesh does not trust reads the hub's liveness and its repository, never the mesh.
An MCP session such a caller opens is never signed into the journal. Its remaining limits
(connection caps, a hub-only role, no dials to private or metadata addresses, a journal
byte budget) are tracked work, not guarantees.
