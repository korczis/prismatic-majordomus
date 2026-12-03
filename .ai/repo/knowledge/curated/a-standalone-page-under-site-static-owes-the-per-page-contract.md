---
schema: knowledge/v1
id: a-standalone-page-under-site-static-owes-the-per-page-contract
kind: knowledge
class: constraint
title: "A page that scripts/site-build writes into site/static is judged by site-check's per-page contract and by the same-origin check, like every page the site serves"
description: "When a generated, standalone HTML page (a report, a benchmark, a dashboard) is published on majordomus.dev without going through Zola templates or the composed mounts."
status: verified
epistemics: observed
date: 2026-12-03
tags:
  - site
  - pages
  - memory-benchmark
provenance:
  origin: extracted
  derived_from:
    - file:scripts/lib/site-pages.awk
    - file:scripts/site-check
    - file:site/data/nav.toml
relations:
  - type: relates_to
    target: file:scripts/lib/site-pages.awk
  - type: relates_to
    target: file:.ai/repo/knowledge/curated/owner-order-what-is-not-on-master-deployed-and-verified-does-not-exist.md
---

# A standalone page under site/static owes the per-page contract

Publishing the memory benchmark page at /benchmarks/memory/ (pull request 3413) without a Rust
build meant writing it into `site/static/` from `scripts/site-build`. Composed mounts come from
`docs/generated/web.json`, which only the Rust executable writes, and Zola templates did not fit
a self-contained page. A page written into `site/static/` is checked like every other page the
site serves.

The rendered page, correct as a standalone artifact, failed five per-page checks in
`scripts/lib/site-pages.awk`:

- no `<meta name="description">`;
- inline ` style="` attributes;
- `js/nav.js` not loaded exactly once;
- a `max-w-[1240px]` class. The fixed-width check matches `-w-[` inside `max-w-[`;
- an element with both `x-show` and `x-cloak`. A `<template x-if>` passes the no-JavaScript check.

Two more site checks also failed:

- check 8 of `scripts/site-check` refused its CDN scripts and its Google Fonts;
- a new top-level section needs a group in `site/data/nav.toml`.

majordomus.dev serves no `/favicon.ico`. A page without `<link rel="icon" href="/favicon.svg">`
gets a 404, which the browser console reports as an error.

Run the per-page checks before the first push:
`awk -v pub=<dir> -f scripts/lib/site-pages.awk <page>`. Make the generator fix what it can: in
3413, `scripts/lib/memory-bench/site.mjs` serves each library from `/js/bench/` at its pinned
version, drops the web font, adds the icon, a description and the site's bar, and refuses a page
that still loads anything from another origin.
