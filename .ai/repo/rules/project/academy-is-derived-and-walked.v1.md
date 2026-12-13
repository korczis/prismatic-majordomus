---
id: project.academy-is-derived-and-walked
version: 1
kind: rule
title: The Academy, Glossary and Blog are derived and walked
description: The Academy, Glossary and Blog sections are generated from one committed paper snapshot and the capability registry — no page is hand-written HTML — and every page is reachable, carries its backlinks, tags, relationship graph and derived backend links, and renders with no console error and no horizontal scroll at 1280 and 390 px in English and Czech.
statement: Every Academy chapter, Glossary term, tag and Blog post page is derived by scripts/lib/academy.mjs from site/data/academy/*.json and the capability registry; the committed data and content pages match the derivation, every backend link resolves to a page the site publishes, and a headless walk at 1280 and 390 px finds no console error, no horizontal scroll, no broken internal link, a working language switch and every term reachable from the navigation.
status: active
class: blocking
depends_on: [project.derived-files-regenerated@1]
tags: [derived, site, academy]

x-majordomus:
  tests: [test/cases/5071_academy_derived.sh, scripts/generate-site-data, scripts/lib/academy.mjs, scripts/site-probe]
---

# Rationale

The owner's standard for a technical paper (2026-12-13) is a navigable knowledge base, not a long
scroll: every chapter and every piece of technology is its own routable, SEO-friendly, bilingual
page with a perex, tags, an illustration, a relationship graph, backlinks and a link to the real
backend that implements it. That form is brought into the product as the Academy, the Glossary and
the Blog.

A page that is hand-written goes stale the day the paper changes, and a "wired to the backend" box
that is hand-typed names a capability that no longer exists. So none of it is written twice. The
paper's declarative data tables are imported once into a committed snapshot
(`site/data/academy/mj-tr-0257.json`, by `scripts/lib/academy-import.mjs`, which reads the paper
agent's source of record under `.ai/repo/papers` and never edits it). Every chapter page, term
page, tag page, backlink, neighbourhood graph and backend link is then derived from that snapshot
and from the capability registry (`site/data/registry/registry.json`,
`site/data/generated/executable.json`) by `scripts/lib/academy.mjs`, which `scripts/generate-site-data`
runs into its stage so the committed outputs are checked and published like every other derived file.

# Required behaviour

- The Academy (`/academy/`), Glossary (`/glossary/`), their tag pages and the Blog (`/blog/`) are
  generated from the committed snapshot and the capability registry; the committed data under
  `site/data/generated/{academy,glossary,blog}.json` and the content pages under
  `site/content/{academy,glossary,blog}` match a fresh derivation.
- A term that names a capability namespace links to that capability's own published page; a term
  that names none says so, and no backend link points at a page the site does not publish.
- Every Academy chapter, Glossary term and Blog post is reachable from the navigation, carries its
  perex, tags, relationship graph and backlinks, and renders with no console error and no
  horizontal scroll at 1280 and 390 px, in English and in its derived Czech copy, with a working
  language switch.

# Failure behaviour

`scripts/lib/academy.mjs --check` exits 10 and names the stale output when the committed data or a
content page does not match the derivation; `scripts/generate-site-data --check` carries the same
files in its staged diff and its orphan check, so a snapshot changed without re-deriving, or a term
removed without its page, refuses the commit. `test/cases/5071_academy_derived.sh` fails when a
backend link resolves to no published page or when a mutated snapshot does not make `--check` exit
10; the rendered walk at 1280 and 390 px is `scripts/site-probe` (horizontal overflow and
rendering on every built route, these sections included) and the broken-link, navigation and
language-counterpart checks are `scripts/site-check`, which run over the whole site in CI.

# Verification

`test/cases/5071_academy_derived.sh` proves it: it runs `scripts/lib/academy.mjs --check` on the
committed tree (in sync), mutates the snapshot and proves `--check` then exits 10 (the broken
fixture), and proves every derived backend link resolves to a content page the site publishes. The
rendered walk at 1280 and 390 px over these sections is `scripts/site-probe` (every built route),
and the broken-link, navigation and language-counterpart checks are `scripts/site-check`; both run
over the whole site, these sections included, in CI.
