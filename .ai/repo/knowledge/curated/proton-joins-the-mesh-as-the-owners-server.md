---
schema: knowledge/v1
id: proton-joins-the-mesh-as-the-owners-server
kind: knowledge
class: fact
title: "Owner decision 2026-12-12: proton is reinstalled as Ubuntu Server 24.04, joins the mesh as a trusted tailnet hub (320fa1cb), and is the on-premises half of the hosted tandem"
description: "When a session asks what proton is, who decided to reinstall it and trust it, why it is listed by its tailnet address, or how it relates to the hosted hub"
status: verified
epistemics: decided
date: 2026-12-12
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
    target: file:.ai/repo/knowledge/curated/the-hosted-hub-was-exposed-and-its-key-revoked.md
---

# Owner decision 2026-12-12: proton joins the mesh as the owner's server

proton is a Fujitsu PRIMERGY RX1330 M3 (Xeon E3-1220 v6, 4 cores, 46 GiB RAM, four 1 TB
disks) on the owner's LAN, with a Synology NAS cabled directly to its second port. On
2026-12-12 it was reinstalled headless, over the network, and enrolled.

## The answers

Asked in session `d62449c3-8959-480e-b3f8-0fb38e64a9ac` (Claude Code, 2026-12-12, about 19:20
Europe/Prague), the owner answered:

| Question (abridged) | Answer |
|---|---|
| Clean up the existing CentOS Stream 9, or reinstall from scratch (everything on the disks erased)? | Reinstall (Recommended) |
| Which system on proton, working in tandem with lundra (Linux Mint 22.3, Ubuntu 24.04 base)? | Ubuntu Server 24.04 LTS (Recommended) |
| Which disk array is to be connected: the NFS export 10.19.10.24:/volume1/nfs/data, or only the local RAID10? | That NAS (10.19.10.24) |
| Switch the iRMC from its static 192.168.88.40 to DHCP as a safety net? | Yes, switch to DHCP (Recommended) |

The owner's orders in the same session, verbatim: "pridej proton do meshu s lundrou a vubec
do celeho meshe, vsem syncni klice"; "proton by mel byt ultimate - mit veci jako hashicorp
vault, case, proxy, nat, mothership, serious server"; "proste gigalyxir + proton jsou tandem
best of best; na proton vse musis dostat a co nejlepe je zkamaradit/protopojit".

## What follows

- Its key `0e60f3468013c4da59e46c63d917f17982dd05daf59cb1b2a5e03f7fb6303999` (node
  `320fa1cb`) is under `trust.allow`, and its tailnet address `100.111.146.102:8791` under
  `rendezvous.endpoints`, so the hub `majordomus mesh hub install` writes there is a declared
  hub. Like rpi4 and the MacBooks it is listed by its tailnet address alone: its LAN address
  (`192.168.100.117`) is a DHCP lease.
- The tandem with the hosted hub waits for the hosted hub to return: its key was revoked the
  same day ([the hosted hub was exposed](the-hosted-hub-was-exposed-and-its-key-revoked.md)),
  and it comes back only with a new key and a surface that refuses an unauthenticated caller.
  Nothing in this decision scales it up.
- The iRMC took the DHCP setting but obtained no address: its management port is not cabled,
  so proton has no out-of-band console until it is.
- The owner's order of 2026-12-14 (verbatim: "zaroven by mel byt proton gh/gl worker") also
  made proton a CI worker. It runs one capped GitHub runner (`proton-ci`, labels `lundra` and
  `proton`) and the homenet GitLab runner. Both caps keep its own services first, and a
  second GitHub job would not fit (load 13 with none running). What runs there, the caps and
  the measurement are in `docs/MESH.md`, "The self-hosted CI workers".
