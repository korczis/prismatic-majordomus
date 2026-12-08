---
schema: adr/v1
id: adr-0248
kind: adr
title: Analytics run in the reader's browser over the site's derived data, and DuckDB is a projection, never a store
status: accepted
date: 2026-12-05
tags:
  - site
  - analytics
  - projections
  - dependencies
related:
  - file:.ai/repo/adrs/0032-an-external-workspace-is-not-a-provider-the-term-the-depende.md
  - file:.ai/repo/adrs/0047-the-session-domain-is-typed-and-its-identities-are-not-interchangeable.md
  - file:.ai/repo/rules/project/the-explorer-is-same-origin.v1.md
  - file:.ai/repo/project/issues/I5078.yaml
  - file:site/explore.js
  - file:scripts/lib/explore-tables.mjs
  - test:test/cases/5065_the_explorer_queries_every_dataset.sh
provenance:
  origin: authored
---

# 248. Analytics run in the reader's browser over the site's derived data, and DuckDB is a projection, never a store

## Context

On 2026-12-05 the owner asked for the site to become far more interactive, analyse everything and
connect everything, and named DuckDB ("Pridej duckdb / udelej superinteraktivni / analyzuj vse /
propoj vse"). The site is built from about fifty derived JSON files (the plan alone holds every
issue, milestone, edge, wave and validation finding; the object graph every node and edge). None
of them could be queried on any surface, and no table on the site sorted, filtered or joined.

Two decisions already bound where a query engine may live. ADR 0032 keeps the Rust executable's
dependencies small: a DuckDB crate brings a C++ build, tens of megabytes and a musl C++ toolchain,
and the crate-boundary gate refuses it. ADR 0047 refuses a database as a second account of the
records: the records under `.ai/` are the truth, and every other form of them is derived.

## Decision

Analytics run in the reader's browser. DuckDB-WASM is a dependency of the site build only, pinned
to an exact release in `package.json`, and its eh build (the wasm, its worker, the browser module
with apache-arrow wrapped beside it) is vendored by `scripts/site-build` into the published site.
The Explorer page `/explore/` fetches it from the site's own origin on the first query and never
before.

DuckDB is a projection, never a store. The tables it reads are files of the same build:
`scripts/lib/explore-tables.mjs` flattens the files the pages were rendered from
(`site/data/generated/*.json` and the `docs/generated/*.json` the site uses) into one table per
dataset and a manifest, and adds the site's link resolver as a table, so every id in a result links
to its page. Nothing is written back, nothing outlives the page, and a reload reads the build
again. `scripts/site-check` derives the tables a second time and refuses a build whose Explorer
differs from its pages' data.

No request leaves the origin. DuckDB runs with `autoinstall_known_extensions` and
`autoload_known_extensions` off, so a query that needs an extension fails with DuckDB's message
instead of fetching it from extensions.duckdb.org; the JSON tables are read through the engine's
built-in reader, not the json extension. The rule `project.the-explorer-is-same-origin` holds all
of this, enforced by `scripts/site-check` and exercised in a real browser by the `explore`
interaction spec.

## Consequences

- The executable stays inside ADR 0032's boundary: no DuckDB, Arrow or Parquet crate, and no C++
  toolchain. A query engine in the executable remains a separate decision.
- ADR 0047 holds: the records stay the one account, and the Explorer's tables are as current as
  the build that wrote them, with the same counts as the pages beside them.
- The published site carries a large wasm file, fetched only by a reader who runs a query.
- `/ui` does not yet carry the Explorer; it follows once the site's page proves the layer (I4542).
