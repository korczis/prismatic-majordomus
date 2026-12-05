---
id: project.the-explorer-is-same-origin
version: 1
kind: rule
title: The Explorer queries the build's own data from the build's own origin, and its tables are the data its pages were built from
description: The site's Explorer (/explore/) runs DuckDB-WASM in the reader's browser over tables scripts/site-build derives from the same files the pages were rendered from. Its engine and its tables are served by the site itself, DuckDB installs and loads no extension by itself, and site-check refuses a build whose tables differ from the data, whose vendored engine is missing or reaches elsewhere, or whose page loads anything from another origin.
statement: Run the site's analytics in the browser over the build's own derived tables, from the build's own origin, with DuckDB's extension auto-install and auto-load off; a table that disagrees with the pages' data, or a request that leaves the origin, refuses the build.
status: active
class: blocking
depends_on: [project.every-link-and-control-is-tested@1, project.derived-once@1]
tags: [site, analytics, projections, security, testing]

x-majordomus:
  tests: [scripts/lib/explore-tables.mjs, scripts/lib/interaction-specs/explore.mjs, test/cases/5060_the_explorer_queries_every_dataset.sh]
---

# Rationale

The site is built from derived datasets that no surface could query: no table on it sorted,
filtered or joined. The owner asked for DuckDB and for everything to be analysed and connected
(2026-12-05). ADR 0248 places the engine in the reader's browser, because the executable's
dependency boundary (ADR 0032) refuses a DuckDB crate and the records refuse a database as a
second account of themselves (ADR 0047).

An engine in the browser has two ways to stop being this repository's projection. Its tables can
drift from the pages beside it, so a count on /explore/ disagrees with the page that shows the same
fact. And DuckDB-WASM fetches by default: its extensions from extensions.duckdb.org the first time a
query needs one, its bundles from a CDN when a page asks for them. A page that quietly reaches
another origin breaks the site's offline promise and hands a third party every reader's queries.

# Required behaviour

- `package.json` pins `@duckdb/duckdb-wasm` to an exact release that is not a development build.
  `scripts/site-build` vendors only its eh build (the wasm, its worker and the browser module, its
  apache-arrow import rewritten to a sibling module built from apache-arrow's own UMD file) under
  `js/duckdb/`. No CDN bundle is selected, and no node_modules file is committed.
- `scripts/site-build` writes `explore/tables/<name>.json` and `manifest.json` with
  `scripts/lib/explore-tables.mjs`, from `site/data/generated` and `docs/generated`, after Zola. The
  `links` table is the site's link resolver (`buildIndex` of `scripts/lib/diagrams.mjs`), holding
  only routes the build wrote.
- `site/explore.js` imports DuckDB from the site on the first query, reads only the tables a query
  names, and sets `autoinstall_known_extensions` and `autoload_known_extensions` to false before any
  query of the reader's. It names no other origin.
- Every id in a result that the resolver knows is a link to its page; the query and the view are kept
  in the address; the panel opens to the full viewport and closes with Escape, returning focus.

# Failure behaviour

`scripts/site-check` (check 8b) exits 10 with one finding per violation when:
- a table of the build differs byte for byte from the one derived again from the data, a table is
  missing or extra, or the issues table's count is not plan.json's
  (`node scripts/lib/explore-tables.mjs check`);
- a vendored DuckDB file is missing, or the vendored module still imports the bare `apache-arrow`;
- `site/explore.js` names an http(s) URL or does not switch both extension settings off;
- the pinned version is not exact, or is a development build.

The site-wide check 8 already refuses a remote script or stylesheet on any page.

# Verification

- `scripts/lib/interaction-specs/explore.mjs`, driven by `scripts/interaction-probe` in a real
  browser over the build. It runs every preset and holds "Every issue" to plan.json's count, runs a
  typed join, follows every id of the issue-to-graph-node join to a page that answers 200, reloads
  from the address and gets the same query and view back, reads both DuckDB settings as false, runs
  a query that needs the json extension and sees it refused, and asserts that no request left the
  origin. It also opens the full window, closes it with Escape and checks focus.
- `test/cases/5060_the_explorer_queries_every_dataset.sh` builds a small public tree with the tables
  and proves the check both ways: a faithful build passes, and an edited table, a missing table, an
  extra table, a remote URL in the script, a missing extension setting and a dev version each fail
  with a finding that names them.
