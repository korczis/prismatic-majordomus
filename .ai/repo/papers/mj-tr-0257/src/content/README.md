---
schema: context/v1
id: ai.repo.papers.mj-tr-0257.src.content
kind: context
title: MJ-TR-0257 content
description: The paper's chapters, term pages, flowcharts, tables and interface strings, as data the renderer reads in name order.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# MJ-TR-0257 content

The files load in name order, and each adds to the objects `core.js` declares:

- `05-models.js`: the strings of the interactive models.
- `10-network-home.js`, `30-system.js`, `40-edge-security-resilience.js`: the term pages, one
  per piece of technology, with their flowcharts and sources.
- `90-chapters.js`: the chapters, their sections, figures and tables.
- `95-about.js`: the page that says how the paper is made.

Every string is English; its Czech lives in `site/i18n/cs/papers/mj-tr-0257.json`, and the
build refuses a string without it. The house style for figures is `../../STYLE.md`.
