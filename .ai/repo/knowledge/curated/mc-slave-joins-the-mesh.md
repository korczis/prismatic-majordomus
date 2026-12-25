---
schema: knowledge/v1
id: mc-slave-joins-the-mesh
kind: knowledge
class: fact
title: "Owner decision 2026-12-25: mc-slave, the owner's Mac (Darwin x86_64), is trusted on the mesh (9da25e2c) and is not a hub"
description: "When a session asks what mc-slave is, why its key is in trust.allow, why it has no rendezvous endpoint, or why proceed answered a provisional wait there before it was listed"
status: verified
epistemics: decided
date: 2026-12-25
tags:
  - decision
  - mesh
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/mesh/majordomus.yaml
    - file:docs/MESH.md
relations:
  - type: relates_to
    target: file:.ai/repo/knowledge/curated/proton-joins-the-mesh-as-the-owners-server.md
---

# Owner decision 2026-12-25: mc-slave joins the mesh

mc-slave is the owner's Mac (Darwin x86_64, tailnet address `100.120.250.44`). Its mesh
identity (node `9da25e2c`) was created on 2026-12-24 at 22:56:43Z, when the repository's
shared server first ran there; it was not a regenerated key of an enrolled machine but a
machine the declaration had never listed.

## Why it was enrolled

On 2026-12-24 and 2026-12-25 `majordomus proceed step` on mc-slave answered the same order,
`step-c18e865de5cdf146`, eight times: `wait`, "I4291 would be ordered, but the decision is
provisional, decided without all of: mesh". The mesh source read "closed: this machine's key
`499fe141…9b87f` is not in trust.allow of the majordomus declaration". A provisional
decision orders nothing, so no work could start there, however often the step was repeated.

The session reported the blocker and asked; the owner's order, verbatim, was "zapoj se do
mesh, zacni pomahat" (join the mesh, start helping).

## What follows

- Its key `499fe141d3c2157de133c5bc2f9579939c5c5b1e6cc9f941f1b1c51f5139b87f` (node
  `9da25e2c`) is under `trust.allow`. It has no entry under `rendezvous.endpoints`: it is a
  worker, not a hub, and it reaches the declared hubs over the tailnet like the other Macs.
- With the key listed, the shared server on mc-slave announces and dials, `proceed.step`
  reads the mesh, and the order it answers is no longer provisional.
