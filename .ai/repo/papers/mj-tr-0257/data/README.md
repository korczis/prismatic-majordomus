---
schema: context/v1
id: ai.repo.papers.mj-tr-0257.data
kind: context
title: MJ-TR-0257 measurements
description: The measurements the paper's evaluation and home-lab chapters cite, one dated JSON file per run.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# MJ-TR-0257 measurements

Each file here is one measurement run, named by its date. A file is never edited after it is
committed: a new run is a new file. The chapters cite the file they read, and a number in the
paper that no file here carries is a defect.

- `measurements-2026-12-13.json`: round-trip times from the home LAN and the tailnet to each
  machine, and what the home router's NAT does with an outbound mapping. It holds hostnames
  and addresses only, never a credential.
