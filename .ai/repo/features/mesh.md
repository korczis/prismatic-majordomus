---
schema: feature/v1
id: mesh
kind: feature
title: Sessions on several machines work one repository without colliding
short_title: Mesh
headline: Majordomus runtimes of one repository — on one machine or several — discover each other, link through a signed handshake, and share sessions, claims, handovers and reviews through one replicated journal that survives disconnects, crashes and partitions.
summary: Each runtime is a key-authenticated participant; discovery (multicast, broadcast, rendezvous, seeds) only finds candidates, and a signed handshake admits a link only for the same repository, a compatible protocol and a trusted key. Linked runtimes replicate one signed event journal every heartbeat and fold it into the same state everywhere, so an exclusive claim on one machine refuses an overlapping claim on another, a handover published on one is consumed on another, and a runtime that crashes expires everywhere on its own. The CLI, HTTP, OpenAPI, MCP and the Cockpit render the same state, and every guarantee is held by tests over real processes and a container lab on a real network. SSH between the machines is declared once in the repository: push a public key or a node's host file to the trunk and every node puts it in force within the hour.
status: stable
weight: 45
domain: coordination
featured: true
areas: [coordination]
modules: [mesh]
kinds: [mesh-declaration]
rules: [project.mesh-is-observation-not-authority, project.mesh-cooperation-is-authenticated, project.mesh-ssh-access-is-declared-once]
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

## SSH between the machines, from the repository

The people and tools that operate the mesh reach a machine with `ssh`. The keys that may log
in to every node (`.ai/repo/mesh/ssh/keys/*.pub`) and each node's names, addresses and host
keys (`.ai/repo/mesh/ssh/hosts/*.yaml`) live in the repository. `majordomus mesh ssh` reads
them from the trunk alone and says whether this machine's `~/.ssh` holds them; `mesh ssh
apply` writes managed blocks of `authorized_keys` and `known_hosts`, a generated client
configuration and its `Include`, and touches nothing else. The hub's hourly update runs it,
so pushing a public key is all it takes; `mesh ssh enrol` declares a new machine. The Mesh
screen draws the keys and nodes as a graph and a matrix you can drill into.

## Which situation is yours?

You open Claude Code on another machine. What connects by itself, and how do you know it
reached the right node? Pick the case that is yours. Each one says what happens without you,
what it needs, one command that checks it, how a failure reads, where the procedure is, and
which test holds it. A test link points at the file at a fixed commit; it shows what is
tested, not that a run passed.

- [An enrolled machine with a session open](#an-enrolled-machine-with-a-session-open): the
  machine's key is listed and you are working on it now.
- [A machine nobody has enrolled yet](#a-machine-nobody-has-enrolled-yet): a new machine, or
  a clone whose key is not listed.
- [A machine that must answer with no session open](#a-machine-that-must-answer-with-no-session-open):
  others must reach it while nobody works on it.

### An enrolled machine with a session open

**What happens by itself.** The session's server binds every interface without a flag
(ADR 0234), announces itself over multicast, to every hub and over the tailnet, and links
through a signed handshake to every runtime of the same repository whose key it trusts.
Sessions, claims, handovers and reviews then replicate both ways.

**What it needs.** The machine's key is in `trust.allow` of `.ai/repo/mesh/majordomus.yaml`
on the local trunk. A line on a branch you checked out, or an uncommitted edit, does not count.

**The check.** `majordomus mesh verify` exits 0 and its last line reads
`verdict    cooperation verified`. Each peer line reads `ok  peer <8 hex>…-<runtime> connected …`.
The peer is the right node when those eight hex digits match the comment above its key in
`trust.allow` and the start of the `node` that `majordomus mesh identity` prints on that
machine. An address or a port is never the identity, and `majordomus mesh status` shows only
what was discovered, not a link.

**When it fails.** A peer line that reads `expired` or `NOT converged` is a link that stopped
beating or has not caught up; `connecting … refused` is a peer whose server listens on
loopback only; `untrusted` or `repository_mismatch` is a key that is not listed or a server
of another repository.

Procedure: [Out of the box](../../../docs/MESH.md#out-of-the-box).
Tests (not a passing run):
[case 4654](https://github.com/korczis/prismatic-majordomus/blob/ee6581a1e02b11011d2f6f7e400c110eef6a09ae/test/cases/4654_an_enrolled_machine_binds_the_mesh_facing_interface.sh),
[two runtimes link and share sessions, claims, reviews and a handover](https://github.com/korczis/prismatic-majordomus/blob/ee6581a1e02b11011d2f6f7e400c110eef6a09ae/apps/majordomus-cli/tests/mesh_cooperation.rs#L178).

### A machine nobody has enrolled yet

**What happens by itself.** Nothing. The mesh stays closed: no multicast, no hub, no dial,
and the server stays on loopback. Being discovered by others authorises nothing.

**What it needs.** Run `majordomus mesh enrol` on that machine, then commit the line it adds
to the trunk. The mesh opens with the server's next read of the declaration, with no restart.

**The check.** `majordomus mesh doctor` exits 10, its `trust` check fails naming the key to
list, and the session's briefing says `Mesh: CLOSED`. Once the line is on the trunk, the
same command passes its `trust` check.

**When it fails.** `trust` passes but `runtime` reads `stale`: the server has not read the
change yet, and `majordomus serve stop && majordomus serve ensure` restarts it. `trust-root`
fails: the local trunk is behind the remote one, and a fast-forward brings the line in.

Procedure: [Trust](../../../docs/MESH.md#trust).
Tests (not a passing run):
[a reachable but untrusted key is refused](https://github.com/korczis/prismatic-majordomus/blob/ee6581a1e02b11011d2f6f7e400c110eef6a09ae/apps/majordomus-cli/tests/mesh_cooperation.rs#L476),
[an unlisted machine keeps the mesh closed and starts no provider](https://github.com/korczis/prismatic-majordomus/blob/ee6581a1e02b11011d2f6f7e400c110eef6a09ae/apps/majordomus-cli/src/mesh/manager.rs#L1318).

### A machine that must answer with no session open

**What happens by itself.** Only a hub run as a service keeps answering; a session's server
ends with its last client. `majordomus mesh hub install --apply` writes a launchd agent
(`KeepAlive`) or a systemd unit (`Restart=always`) that runs
`serve --host 0.0.0.0 --port 8791 --idle 0`, and an hourly `mesh hub update --apply` that
follows the release.

**What it needs.** A dedicated checkout detached at a release tag, the machine named as a hub
in the declaration, and a host that starts it unattended: `loginctl enable-linger` on Linux,
automatic login on macOS, and `sudo majordomus mesh firewall apply` so that others can
register with it.

**The check.** `majordomus mesh hub` exits 0 with every check passing, among them `manager`,
`answering`, `current` and `update`.

**When it fails.** Exit 10 names the check: a unit missing or drifted, a hub that does not
answer, an older release, or no update in two hours. A hub others register with that lists
nobody is a firewall that drops port 8791.

Procedure: [This repository's mesh](../../../docs/MESH.md#this-repository-s-mesh).
Tests (not a passing run):
[install on launchd writes, loads, and a second install does nothing](https://github.com/korczis/prismatic-majordomus/blob/ee6581a1e02b11011d2f6f7e400c110eef6a09ae/apps/majordomus-cli/src/mesh/hub_service/tests.rs#L269),
[status checks units, hub versions, update and fleet](https://github.com/korczis/prismatic-majordomus/blob/ee6581a1e02b11011d2f6f7e400c110eef6a09ae/apps/majordomus-cli/src/mesh/hub_service/tests.rs#L948),
[case 4783](https://github.com/korczis/prismatic-majordomus/blob/ee6581a1e02b11011d2f6f7e400c110eef6a09ae/test/cases/4783_the_hub_service_is_written_by_a_capability.sh).

**Known limits at v1.5.0.** Releases up to v1.5.0 refuse the hosted hub's `https`
advertisement (the fix, I5017, is open as pull request 3455), and the hub hardening of
I4935 and I4933 (pull requests 3423 and 3424) is not merged.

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
