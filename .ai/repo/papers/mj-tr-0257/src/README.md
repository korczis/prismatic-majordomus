---
schema: context/v1
id: ai.repo.papers.mj-tr-0257.src
kind: context
title: MJ-TR-0257 artifact sources
description: The paper as data (data.js), its renderer (app.js), the page shell and the styles.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# Sources of the MJ-TR-0257 artifact

- `data.js` — the paper as tables: `TERMS` (one page per piece of technology), `CHAPTERS` (blocks
  of prose, cards, steps, figures, models, tables), `FLOWS` (declarative figures: nodes and edges
  only, the layout is computed), `ACCEPT`, `PLAN`, `EVAL`, `HATS` and `UI`, in English; `L(en)`
  looks its Czech up in the translation memory.
- `deep.js` — per term: tags, perex and the four explanatory sections.
- `app.js` — the reader: hash router, derived navigation, backlinks and tags, the React Flow node
  and edge types drawn along the routes ELK computes, and the p5.js and ECharts models.
- `template.html` and `input.css` — the Flowbite shell and the styles compiled by `../build.mjs`.
