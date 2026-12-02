---
schema: context/v1
id: ai.repo.benchmarks.memory
kind: context
title: Memory benchmark
description: Majordomus measured on the public xmemory memory datasets, scored the way xmemory scored the systems it published, with the raw runs every reported number is derived from.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
tracks: [scripts/memory-bench.mjs, scripts/lib/memory-bench]
children:
  require_contract: false
---

# Memory benchmark

`methodology.json` pins the dataset (`xmemory-ai/datasets` at one commit), names the
synthesis and judge models, states how a read is scored and aggregated, describes each
adapter, lists what cannot be reproduced, and carries the results xmemory published, each
with its source. `runs/<suite>/` holds one raw record per run as
`scripts/memory-bench.mjs run` wrote it: every read's query, label, the writes retrieval
returned, the synthesised answer, the judge's verdict, latencies, tokens and cost. Nothing
in a run is derived. `report.json` and `report.md` are derived from every run here by
`scripts/memory-bench.mjs report`; `report --check` refuses a report that differs from its
runs, and case 4939 runs that check.

Never type a score into prose here or anywhere else: cite `report.md`. A run made with the
`fake` transport is never reported. Changing the methodology bumps its `version`; runs
recorded under another version are reported apart, never pooled.

`docs/MEMORY-BENCHMARK.md` is the manual: how to reproduce a run, what each adapter is, and
what the numbers do and do not show.
