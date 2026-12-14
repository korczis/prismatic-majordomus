---
schema: knowledge/v1
id: the-imac-is-a-declared-hub
kind: knowledge
class: fact
title: "Owner order 2026-12-14: the owner's iMac (aaba18ea) is a declared tailnet hub, installed by `mesh hub install` instead of a hand-written agent"
description: "When a session asks why the iMac is under rendezvous.endpoints, why its hub was reinstalled, or why it is listed by its tailnet address"
status: verified
epistemics: decided
date: 2026-12-14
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

# Owner order 2026-12-14: the iMac is a declared hub

## The order

In session `49fc1503-f819-4c55-91d9-affa9fee9587` (Claude Code, 2026-12-14, Europe/Prague),
after proton's hub came up, the owner ordered, verbatim: "přeinstaluj hub na imac-4"
(reinstall the hub on imac-4).

## What was there

The iMac (node `aaba18ea`, Darwin x86_64, tailnet `100.122.86.48`) ran a hub on port 8791
from a launchd agent `dev.majordomus.hub` that no installer wrote: it served a checkout
named `prismatic-majordomus-hub-v1.0.2` and had no hourly update agent. The iMac was
trusted but was not under `rendezvous.endpoints`, so `majordomus mesh hub install` refused
it ("this machine is not a declared hub"), and no server registered with it across the
tailnet. Started before #3628 moved the trunk, it also kept the old trust and refused proton
`untrusted` until it was restarted.

## What follows

- Its tailnet address `100.122.86.48:8791` is under `rendezvous.endpoints`. Like rpi4, proton
  and the MacBooks it is listed by its tailnet address alone: its LAN address
  (`192.168.100.50`) is a DHCP lease.
- Once this is on the trunk, the hub is installed with `majordomus mesh hub install --apply`
  from a dedicated clean checkout, which replaces the hand-written agent and adds the hourly
  update.
