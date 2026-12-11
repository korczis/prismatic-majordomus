---
schema: knowledge/v1
id: the-hosted-hub-key-is-provisioned-and-trusted
kind: knowledge
class: fact
title: "Owner decision 2026-12-01: the Gigalixir hub's node key is minted, held there as MAJORDOMUS_MESH_NODE_SEED, and its public key and https URL are committed to the mesh declaration"
description: "When a session asks who decided the hosted hub's key, how it was provisioned, or how to rotate it"
status: verified
epistemics: decided
date: 2026-12-01
tags:
  - decision
  - mesh
  - deployment
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/adrs/0220-a-hosted-server-is-a-rendezvous-only-over-tls-with-its-key-held-as-a-secret.md
    - file:.ai/repo/mesh/majordomus.yaml
relations:
  - type: relates_to
    target: file:.ai/repo/adrs/0220-a-hosted-server-is-a-rendezvous-only-over-tls-with-its-key-held-as-a-secret.md
---

# Owner decision 2026-12-01: the hosted hub's key is provisioned and trusted

ADR 0220 decision 6 waits for "the owner's `trust.allow` entry for its key". This is that entry.

## The answer

- **When:** 2026-12-01, about 14:25Z.
- **Asker:** session 9c610518-6835-4583-831b-570ee182640d (Claude Code, the Mothership
  campaign), through AskUserQuestion.
- **Question, verbatim:** "Production check: the Gigalixir hub runs ce920ad on the FREE tier with
  zero config vars. MAJORDOMUS_MESH_NODE_SEED is unset, so its mesh is off (fail-closed, as
  ADR 0220 requires). Code for ADR 0220 decisions 1-5 is on master. To make it the default
  rendezvous (decision 6, I3827), may I: mint a 32-byte seed locally (never printed, deleted
  after use), set it on prismatic-majordomus through the Gigalixir API with the value sent on
  stdin (this restarts the one dyno), then commit the hub's public key to trust.allow and
  https://prismatic-majordomus.gigalixirapp.com to rendezvous.endpoints through a PR?"
- **Options offered:** "Yes, provision (Recommended)"; "Provision, hold endpoint"; "Not now".
- **Answer, verbatim:** "Yes, provision (Recommended)".

## What was done, and what was observed

- The seed was 32 bytes from `openssl rand`, written to a 0600 file in the session's scratchpad
  and never printed, sent to `POST https://api.gigalixir.com/api/apps/prismatic-majordomus/configs`
  in a request body (HTTP 201), and the file was removed. `gigalixir config` then listed
  `MAJORDOMUS_MESH_NODE_SEED` with a 64-character value. No other configuration changed. The
  account stayed on the FREE tier with 0 credit, and no billing was touched.
- The public key, derived locally with OpenSSL 3.6.3 (the pipeline checked against RFC 8032
  test vector 1), is `99ccc36201fe4e1d039faabe5b8674a88af639ceeaa78bc4198d830a5a78ff3e`.
- `GET /api/v1/ready` on the hub named that same key, `closed` because it was not yet in
  `trust.allow`, before and after `gigalixir ps:restart` (pod `27b66` replaced by `bdd4w`).
  One seed gives one key across restarts.

## Before the key is trusted

The audit before this PR found that a session a remote caller opens at `/mcp` was projected into
the journal the hub signs. I4927 closes that, and this change lands after it.

## Rotation

A leaked seed is a key compromise. Rotate it this way:

1. Mint a new seed the same way.
2. Set it on the application.
3. Replace the key in `trust.allow` in one PR.

Until that PR lands, nodes refuse the hub. They keep every other path.
