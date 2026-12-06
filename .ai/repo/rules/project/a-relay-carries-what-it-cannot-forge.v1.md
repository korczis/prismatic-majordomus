---
id: project.a-relay-carries-what-it-cannot-forge
version: 1
kind: rule
title: A relay carries link frames it cannot forge, for trusted keys only, within declared bounds, and every surface says a link took it
description: Two runtimes with no direct path link through a hub's relay (I3189, ADR 0202); the relay carries the end-to-end signed link messages unopened, admits only keys its own trust.allow lists, holds bounded state that refuses typed beyond its bounds, and every surface reports which path a link took.
statement: mesh::hub_relay carries a dialer's signed Hello or sync round and the answerer's signed reply without signing either — the only signature it produces is a poll or an answer under its own relay domains — so the answerer's and the dialer's verification is the one a direct link makes; it admits a sender, a poller and an answerer only when the key is in the hub's trust.allow, refusing `untrusted` before any mailbox opens or any frame is queued; every quantity it holds (mailboxes, frames, bytes, waiting senders, metered links, nonces) is bounded by mesh::hub_relay::Limits and refused `bound` with the bound named and a time to retry; and a peer's link on every surface carries `path` (direct or relay) and the relay it took.
status: active
class: blocking
depends_on: [project.mesh-cooperation-is-authenticated@2]
tags: [mesh, security, cooperation, relay]

x-majordomus:
  tests: [scripts/ci/mesh-check, apps/majordomus-cli/tests/mesh_relay.rs]
---

# Rationale

A hub on an HTTP-only platform — Gigalixir's free tier, the hosted hub of ADR 0220 — can be
reached by every machine, while those machines often cannot reach each other. Relaying through
it is the only path they have, and it is a path through a host that runs on someone else's
infrastructure. If the relay signed, rewrote or invented anything, a compromised hub could
speak for any machine; if it admitted any key, it would be a free mailbox service for
strangers on a 0.4 instance; if its queues were unbounded, one busy link would take the hub
down for everybody; and if the surfaces did not say a link was relayed, a person could not
tell why a link is slow or which host it depends on.

# Required behaviour

1. A frame is the link message itself (`HELLO_PATH` under `Domain::Hello`, `SYNC_PATH` under
   `Domain::SyncRequest`), verified by the relay against the sender's key before it is queued
   and verified again by the answerer as any link message is; a reply is the answerer's own
   signed `LinkReply`, carried unopened. The relay's only signatures are `sign_relay` under
   `RelayDomain::Poll` and `RelayDomain::Answer`, whose prefixes no link domain shares.
2. A send, a poll and an answer are refused `untrusted` unless the key is in the hub's
   declaration's `trust.allow`; a poll is refused `stale` outside the skew window and `replay`
   when its nonce was seen; nothing is queued and no mailbox opens for a refused request.
3. Every quantity the relay holds is a field of `Limits`; beyond it the request is refused
   `bound`, the detail naming the bound and `retry_after_ms` saying when to return, and the
   client does not ask that relay again before then.
4. `PeerView` carries `path` and `relay`; `mesh peers`, `mesh peer`, `mesh.cooperation` and
   the `relay` check of `mesh doctor` render them, and `GET /api/v1/mesh` carries the hub's
   `relay` status.

# Failure behaviour

`scripts/ci/mesh-check` exits 10 when `mesh/hub_relay.rs`, outside its tests and comments,
calls the link module's `sign` or signs anything except inside `sign_relay`. What a grep cannot
see is held by `apps/majordomus-cli/tests/mesh_relay.rs` (two undialable runtimes linked
through a relay hub, an unlisted key refused as sender and poller, a bound refused and named,
skew and nonce under a polling delay, the routes of a real server over HTTP) and by the unit
tests of `mesh::hub_relay`.

# Verification

`cargo test --manifest-path apps/majordomus-cli/Cargo.toml --test mesh_relay`,
`cargo test --manifest-path apps/majordomus-cli/Cargo.toml --lib hub_relay`, and
`scripts/ci/mesh-check`.
