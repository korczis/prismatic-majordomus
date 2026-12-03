---
schema: context/v1
id: ai.repo.scripts
kind: context
title: Tracked scripts
description: The Rhai scripts a capability may run, each compiled only from its tracked file here and reaching the repository only through capabilities.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# Tracked scripts

ADR 0069 lets a capability be scripted. The scripts live here, one `<name>.rhai` file each,
and this directory is the only place the runtime (`apps/majordomus-cli/src/script/`)
compiles one from: a name is resolved to `.ai/repo/scripts/<name>.rhai`, and an absolute
path, a `..` component, another extension, a link leaving this directory and a file git
does not track are each refused with the reason. Nothing is ever compiled from a string a
caller supplied, and Rhai's own `eval` does not exist.

A script sees its input as the constant `input` and answers with its last expression; both
cross the boundary as JSON. It has no file, process, network or clock access of its own and
reaches the repository through one host function:

```text
cap(id, input_map) -> #{ ok: bool, value: <output> or (), error: () or string }
```

`cap` calls the capability through the same execution path HTTP and MCP use, so schema
validation, caching, counters and redaction apply. It never throws: an unknown id, an id
beginning `script.`, and a capability whose effect is above the run's grant (read only by
default) are answered with `ok: false` and a named error. The run is bounded by operation,
depth and size limits, a wall-clock deadline and its execution's cancellation; an error
names the file, line and column.

| script | does |
|---|---|
| `scoring.rhai` | the xmemory-compatible scorer: per-read precision, recall and exact match, and the micro aggregate over the reads without an error |
| `repository-probe.rhai` | the smallest script that reaches the repository: one read through `cap`, and one call above its grant, refused |

A script added here is reviewed like code, and the test that runs it lives beside the
runtime.
