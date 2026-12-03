+++
title = "The memory benchmark publishes no number a recorded run did not produce — its report is derived from the raw runs on the public xmemory datasets, a run made without a model is never counted, and a dataset not at the pinned commit is refused"
description = "Every score in .ai/repo/benchmarks/memory/report.md and report.json was computed from the"
weight = 259
[extra]
claim_id = "memory-benchmark-reports-only-recorded-runs"
status = "guaranteed"
source = "docs/claims/memory-benchmark-reports-only-recorded-runs.md"
+++
{% raw %}

## What it means

Every score in `.ai/repo/benchmarks/memory/report.md` and `report.json` was computed from the
raw run records beside it. Each record holds every read's query, label, the writes retrieval
returned, the synthesised answer, the judge's verdict, latencies, tokens and cost. Nothing in
the report is typed in by hand, and published results of other systems are shown as
published, with their source, never as measured here.

## How it works

`scripts/memory-bench.mjs run` replays the pinned xmemory dataset through one adapter, in the
published order of writes and reads, and writes one record per run. `report` derives the
report from every record, and `page` the interactive page from the same records; `report --check` refuses a report that differs from what its records
derive. A run made with the `fake` transport is marked and left out. `run` refuses a dataset
that is not a clean checkout of the commit `methodology.json` pins. The importer, scoring,
retrieval and report are in `scripts/lib/memory-bench/` and are held to fixtures by
`memory-bench.test.mjs`.

## How to see it

```
node --test scripts/lib/memory-bench/memory-bench.test.mjs
scripts/memory-bench.mjs report --check
```

`test/cases/4939_the_memory_benchmark_reports_only_recorded_runs.sh` runs both, then refuses an
edited report, a directory that is not the dataset and an edited dataset, shows a fake run
excluded, and drives the derived page in a real browser.
`test/cases/4940_the_memory_benchmark_answers_over_mcp_from_its_report.sh` asks
`majordomus_memory_benchmark` over MCP and holds its figures to the committed report.

## What it does not cover

It does not prove the scores are right in any absolute sense: the judge is a model, and the
judge model behind the bundles' `BEDROCK_ANTHROPIC_MINI` is not published. It does not run
xmemory itself, nor the structured extraction dataset. It does not re-run a model in CI; the
runs are recorded where a model was available and checked for consistency, not repeated.

## Why it exists

A benchmark number nobody can trace to a run is a claim, not a measurement. Deriving every
number from recorded runs, and refusing a report that drifts from them, is what lets an
independent developer repeat the experiment and get the same report from the same records.
{% endraw %}
