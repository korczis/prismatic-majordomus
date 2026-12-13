---
schema: context/v1
id: ai.repo.papers.mj-tr-0257
kind: context
title: MJ-TR-0257 artifact build
description: How the published artifact of MJ-TR-0257 is built from data, typeset in two languages and checked in a browser.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# MJ-TR-0257: the artifact, built from data

The published artifact is a private claude.ai page. Its URL is in the `artifact` field of `../mj-tr-0257-fronting-a-home-origin.md`.

Version 3 is the current artifact (I5176): https://claude.ai/artifact/QFMZamMjpRhMiCj6wsfooY. Version 2 (https://claude.ai/artifact/XovcF5DQEB9Wz2FahWzjTK) is kept, unchanged, as the record of what the owner reviewed on 2026-12-13.

## Data

The paper is data in `src/`. The schema is in [`src/README.md`](src/README.md).

- `src/core.js` holds the helpers, the groups, the parts and the interface strings.
- The `src/content/*.js` files hold every chapter, every term (one page per piece of technology), every flowchart and every table. They are loaded in name order:
  - `05-models.js` holds the strings of the interactive models.
  - `10-network-home.js` covers the network and the home lab.
  - `30-system.js` covers Majordomus, the mesh and algoglyph.
  - `40-edge-security-resilience.js` covers the edge, its security and resilient ingress.
  - `90-chapters.js` holds the remaining chapters, the plan and the acceptance set.
  - `95-about.js` holds the colophon.
- `src/models.js` holds the interactive models:
  - the p5.js NAT traversal simulator;
  - the measured round trips, the latency model and the DNS resilience simulator, all in ECharts;
  - the five roles of the edge, as tabs.
- `data/measurements-2026-12-13.json` holds the round trips and relay latencies, recorded with the command written inside it.

`src/app.js` renders the paper:
- a hash router, with one plain `#name` per page;
- breadcrumbs, a table of contents and previous/next links;
- derived backlinks, tag pages, the map and every neighbourhood graph;
- React Flow 11 figures laid out by ELK, in the house style of [`STYLE.md`](STYLE.md).

Every figure can be maximised, has a deep link (`#<page>--f<n>`) and has a text description.

## Language and type

Every string in the sources is English, wrapped in `L()`. The Czech is a translation memory keyed by the English text, `site/i18n/cs/papers/mj-tr-0257.json`. `node tm.mjs <fragment.json>` merges new entries, and `node tm.mjs --missing` lists the strings still untranslated. The build refuses a missing translation unless `PAPER_ALLOW_MISSING=1` is set, which is for drafts only.

`typo.mjs` typesets both languages at build time:
- quotes: “…” in English and „…“ in Czech;
- en dashes;
- non-breaking spaces between a number and its unit and after labels such as ADR and RFC;
- in Czech, non-breaking spaces after one-letter prepositions and conjunctions.

## Commands

- `npm install && npm run build` writes `tmp/papers/mj-tr-0257/index.html`, never beside the sources. `PAPER_OUT` overrides the output directory.
- `npm run check` runs the build, then the walk, the geometry check and the typography check. These are the four steps of `project.a-paper-meets-the-reading-bar`, proved by `test/cases/5337_a_paper_meets_the_reading_bar.sh`. Each step can also be run alone: `npm run walk`, `npm run geom`, `npm run typo`.
- `SHOTS=<dir> npm run walk` also writes screenshots of six representative pages at both widths. Read them before publishing.
- `npm run export` writes `tmp/papers/mj-tr-0257/paper.json`: every page, typeset, in both languages. The site's Academy, Blog and Glossary import it.

## Prose of record

The prose of record is `../mj-tr-0257-fronting-a-home-origin.md`. A change to the paper changes both. The maintenance loop is in `../README.md`.
