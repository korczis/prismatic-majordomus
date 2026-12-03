<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `memory_benchmark` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.5.0 -->
# Module `memory_benchmark` — Memory benchmark

How Majordomus scores on the public xmemory memory datasets (end-to-end memory, Splitwise ledger), beside independent baselines and the results xmemory published: every figure read from the report scripts/memory-bench.mjs derives from its recorded runs, none computed here, and published results carried as published, never as measured.

Stability: behaviorally_verified. Capabilities: 1.

## `memory_benchmark.report` — The memory benchmark

Every measured adapter on every suite with its compatible micro F1 (mean and deviation over runs), accuracy, strict accuracy, hallucination rate, read latency p50 and p95, cost per correct answer and failure classes; the dataset and runner commits; the results xmemory published, labelled as such; and, when asked, every failed read with its question, label, answer and the writes retrieval handed over. A repository with no recorded report is answered with `present: false` and the reason.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_memory_benchmark` |
| MCP resource | `majordomus://memory-benchmark` |
| HTTP | `GET /api/v1/memory-benchmark` |
| cache | process, 8 entries, 5s |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::memory_benchmark |
| tags | benchmark, evidence, memory |

| input | type | required | description |
|---|---|---|---|
| `suite` | string or null | no | Only this suite (`end_to_end`, `splitwise`). |
| `adapter` | string or null | no | Only this adapter (`majordomus-terms`, `bm25`, `full-history`, ...). |
| `failures` | boolean | no | Include every failed read of the selected results. |

Output: `MemoryBenchmarkReport`.

