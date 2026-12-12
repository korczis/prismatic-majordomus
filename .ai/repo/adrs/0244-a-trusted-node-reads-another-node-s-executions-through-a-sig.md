---
schema: adr/v1
id: adr-0244
kind: adr
title: A trusted node reads another node's executions through a signed, read-only relay, and a person on another computer follows a run through their own node
status: proposed
date: 2026-12-01
tags:
  - mesh
  - security
  - executions
  - http
related:
  - file:.ai/repo/adrs/0126-a-caller-beyond-loopback-reads-and-changes-nothing-it-cannot-authenticate.md
  - file:.ai/repo/adrs/0220-a-hosted-server-is-a-rendezvous-only-over-tls-with-its-key-held-as-a-secret.md
  - file:.ai/repo/adrs/0067-mesh-cooperation-is-authenticated-links-and-one-replicated-journal.md
  - file:.ai/repo/project/issues/I4884.yaml
  - rule:project.mesh-cooperation-is-authenticated
  - file:apps/majordomus-cli/src/mesh/relay.rs
  - file:apps/majordomus-cli/src/mesh/link.rs
  - file:apps/majordomus-cli/src/http/router.rs
  - file:apps/majordomus-cli/src/http/events.rs
  - file:apps/majordomus-cli/src/capability/builtin/executions.rs
  - file:docs/MESH.md
  - file:docs/EXECUTIONS.md
  - test:apps/majordomus-cli/tests/execution_remote_viewers.rs
  - test:apps/majordomus-cli/tests/remote_callers.rs
  - test:test/cases/4873_the_ui_implement_walk_reads_an_issue.sh
provenance:
  origin: authored
---

# 244. A trusted node reads another node's executions through a signed, read-only relay, and a person on another computer follows a run through their own node

## Context

The owner asked (milestone `the-ui-implements-through-the-mesh`, issue I4884) to watch a run
started from `/ui` on several computers, live, over the WebSocket. Three facts stood in the way:

- The execution journal is a checkout's and is not replicated (I4480, I4883): a run exists in the
  store of the server that accepted it, and nowhere else.
- The live channel and the executions reads answer only a caller on the machine (ADR 0220
  decision 4, I3842; `http/router.rs`, `.reads_only_locally()` in
  `capability/builtin/executions.rs`): an execution of a local-only read must not leak through
  the channel that reports it.
- A browser on another computer holds nothing the server could authenticate: ADR 0126 has no
  accounts and no tokens, and browser sign-in (I1205) is planned and not built.

ADR 0220 decision 4 already names the path for a person until I1205 lands: "a person reads the
hub's mesh through their own trusted node". This decision applies that path to executions and
records what it admits, before the code admits it.

## Decision

1. **A trusted node may read one execution of another runtime, and nothing else is admitted.**
   A runtime answers a relay request (`mesh.link.relay`, `POST /api/v1/mesh/link/relay`) from a
   caller on any host when, in this order, the request has the shape of one and a well-formed
   card, is signed by the key its card names under its own signing domain
   (`majordomus-mesh-link-relay-request/v1`), carries a timestamp within the link skew, is
   addressed to this runtime, comes from this repository, its key is trusted by the trust policy
   in force, and a slot is free for it. The first check that fails decides the refusal, by the
   link protocol's typed codes (`malformed`, `signature`, `stale`, `misaddressed`,
   `repository_mismatch`, `untrusted`, `capacity`), counted and listed with every other refused
   link message. The answer is signed by the answering runtime under its own domain
   (`majordomus-mesh-link-relay-answer/v1`) and carries the execution's snapshot and its events
   after the reader's cursor, from the same store and the same replay as the local live channel.
   This is a fourth capability declaring `signed_input` (ADR 0126 named three); like them it is
   a command whose effect is `process_state`, and the only state it changes is its own relay
   slot.
2. **The router's default stays.** `/events`, `executions.list`, `executions.get` and
   `executions.events` keep answering a caller beyond loopback 403 `forbidden` with the reason
   they give today. Nothing here makes a browser on another machine a reader: it reads its own
   node, on its own loopback.
3. **A relay reads; it never writes.** A relay request names no verb: nothing in it starts,
   cancels or confirms anything, and every writer — `executions.start`, `executions.cancel`,
   `devtask.start`, `devtask.deliver` — stays refused to a caller beyond loopback. On the node
   that follows a run, `executions.cancel` of a relayed execution is refused 403 `forbidden`
   naming the runtime that runs it, and the links of a relayed execution carry no `cancel`.
   **Remote cancel is not admitted**: a person stops a run on the node that runs it, or reaches
   that node's loopback through a tunnel (ADR 0126's route for a remote write). Admitting it
   later needs an authorisation of the person, not only of their node, and is I1205's.
4. **One run fans out to a bounded number of readers.** One run admits at most eight relays at
   once, each holding its slot while it keeps asking (30 s); the ninth is refused `capacity`
   naming the bound. The local live channels keep their own bound (64), and a node follows at
   most 32 runs on others.
5. **The follower believes only the origin.** A node follows a run on a linked runtime when asked
   (`executions.follow`), resolves it among its linked peers, asks it round after round from the
   last sequence it holds, applies an answer only when the origin's signature verifies and its
   nonce is the request's, and serves what it holds — the origin's events, unchanged — on its own
   loopback `/events`, reads and run panel. A transport failure is retried with the origin's
   address read again from the peer table, so a restarted origin is followed through its replay
   (I4883) from the cursor.
6. **Credentials never travel.** The events and snapshot a relay carries are what the origin's
   store holds, already scrubbed (`execution::redact`); a value too large for one answer is
   withheld and named, never cut silently; a node's key signs and never leaves its machine.

## Consequences

- Two people on two computers, each on their own trusted node, and the person at the node that
  runs the work, watch one run and read the same events in the same order.
- A caller that is neither on the machine nor a trusted node reads no execution: refused by the
  router's named reason on the live channel and the reads, and `untrusted` on the relay.
- The relay is read-only by construction; the trust list is the only list of who may read.
- `tests/remote_callers.rs` lists four signed-input capabilities; ADR 0126's "exactly three"
  reads "and `mesh.link.relay`" from here on.
- What is observable on the network is what ADR 0220 already says: confidentiality is TLS's for an
  `https://` endpoint and the network's otherwise.

## Alternatives rejected

- **Admit a remote browser on `/events`.** It holds no credential the server can check (ADR
  0126); admitting it would publish every run to whoever can reach the port.
- **Replicate executions through the mesh journal.** Every node would hold every run of every
  other, unbounded and unasked; the journal is for cooperation state, and a run is read only by
  whoever follows it.
- **Admit a remote cancel from a trusted node.** A node's key proves which machine asked, not
  which person; a stop is a write and waits for I1205.
