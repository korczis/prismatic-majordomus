+++
title = "The product teaches itself"
description = "An Academy, a Glossary and a Blog, every page derived from repository data and wired to the live backend — starting with the MJ-TR-0257 edge-fabric paper."
date = "2026-12-13"
[extra]
slug = "2026-12-13-the-product-teaches-itself"
lang = "en"
kind = "post"
tags = ["academy","glossary","documentation","derived","mj-tr-0257"]
+++

A technical paper is a navigable knowledge base, not a long scroll. The MJ-TR-0257 edge-fabric
paper proves the point: every chapter and every piece of technology it names is its own
routable page, with a perex, tags, an illustration, a relationship graph and a link to the real
backend that implements it.

This release brings that form into the product itself. Three new sections appear on the site,
and every page in them is **derived**, not hand-written:

- **The [Academy](/academy/)** teaches the edge fabric one chapter at a time. Each chapter is a
  paper-quality page: a lead, its figures, the technologies it teaches, and the capabilities,
  surfaces and issues it is wired to.
- **The [Glossary](/glossary/)** gives every technology its own page — *how it works*, *its role
  here*, *pitfalls* and *evidence* — interlinked, tagged, with backlinks from every page that
  mentions it and a neighbourhood graph you can drag.
- **This Blog** collects dated, tagged notes from building Majordomus, this post among them.

Nothing here is typed twice. The Academy and Glossary are generated from one committed snapshot
of the paper (`site/data/academy/mj-tr-0257.json`), and the "wired to backend" box on each page
is derived from the capability registry — the same MCP tools and HTTP routes the server serves.
Add a term to the paper and its page, its backlinks and its graph follow; add a capability and
the terms that name it link to it automatically.

The source of record for the paper stays where it belongs, under `.ai/repo/papers`, maintained
as a doctrine. The site reads only the snapshot, so the published pages never depend on where
the paper lives. That is the shape every section here will take: a repository object in, a
derived, interlinked, bilingual page out.
