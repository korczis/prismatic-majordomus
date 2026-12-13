---
schema: context/v1
id: ai.repo.benchmarks.edge
kind: context
title: Edge benchmark runs
description: Recorded runs of the edge's latency, throughput and footprint, direct against through the edge, one file per run.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
tracks: [apps/majordomus-cli/src/edge, apps/majordomus-cli/tests/edge.rs]
---

# Edge benchmark runs

What the edge of ADR 0257 costs, measured rather than modelled (I5182). Each
`run.<host>.<profile>.<date>.json` is one run of the measurement in
`apps/majordomus-cli/tests/edge.rs`, written by the run itself:

```
EDGE_BENCH_OUT=<file> cargo test -p majordomus-cli --test edge -- --ignored
```

It starts a real origin (`majordomus serve`, trusting one edge) and a real edge
(`majordomus serve --edge`) and asks both for the same read, `GET /api/v1/ready`, interleaved
so a slow moment of the host falls on both paths alike: the sequential latency distribution
(p50, p95, p99, max) of each path, the throughput of eight concurrent clients on each, and the
resident memory and CPU time of both processes from `/proc`.

A run names the path it measured. A loopback run has the client, the edge and the origin on one
host: it measures the edge's own cost — authentication, signing, the origin's verification and
journal, and one more connection — and nothing of the tailnet hop. The hop, relayed or direct,
and the Gigalixir tier's own cost are a `candidate` run's to measure, and until one is recorded
no claim about them is made. A record is data a run produced; it is never edited by hand.
