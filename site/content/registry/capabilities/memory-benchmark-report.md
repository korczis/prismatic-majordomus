+++
title = "memory_benchmark.report"
description = "Every measured adapter on every suite with its compatible micro F1 (mean and deviation over runs), accuracy, strict accuracy, hallucination rate, read latency p50 and p95, cost per correct answer and failure classes; the dataset and runner commits; the results xmemory published, labelled as such; and, when asked, every failed read with its question, label, answer and the writes retrieval handed over. A repository with no recorded report is answered with `present: false` and the reason."
weight = 116
slug = "memory-benchmark-report"
[extra]
id = "memory_benchmark.report"
source = "apps/majordomus-cli/src/capability/builtin/memory_benchmark.rs"
+++
