---
schema: feature/v1
id: memory-benchmark
kind: feature
title: Majordomus measured as agent memory, on public data, against published systems
short_title: Memory benchmark
headline: How Majordomus scores on xmemory's public memory datasets, beside independent baselines and the results xmemory published, every figure derived from recorded runs.
summary: scripts/memory-bench.mjs replays the pinned xmemory datasets (end-to-end memory, Splitwise ledger) through Majordomus's knowledge layer and through independent baselines, answers with the published synthesis prompt and scores with the published judge; the report, the interactive page and the memory_benchmark capability (MCP, HTTP, OpenAPI) read only what the recorded runs produced, and published results are carried as published, never as measured.
status: stable
weight: 48
domain: evidence
featured: false
areas: [verification]
modules: [memory_benchmark]
rules: []
docs: [docs/MEMORY-BENCHMARK.md]
adrs: []
claims: [memory-benchmark-reports-only-recorded-runs]
use_cases: []
related: [economics, benchmarks, knowledge]
tags: [benchmark, memory, evidence]
---

## What it does

`scripts/memory-bench.mjs run` replays a pinned xmemory suite through one adapter, in the
published order of writes and reads, and records every read's retrieval, answer, verdict,
latency and cost. `report` derives `report.json` and `report.md` from every record and
`report --check` refuses a report its records do not derive; `page` renders the same report as
one interactive page. `majordomus_memory_benchmark` (MCP) and `/api/v1/memory-benchmark` answer
with the report's figures and, when asked, every failed read with what a replay needs.

## What it does not do

It does not run xmemory itself, the structured extraction dataset or a governance benchmark,
and it computes no score outside the runner: a repository with no recorded report is answered
with `present: false` and the reason, never with a number.
