---
schema: context/v1
id: ai.repo.papers.mj-tr-0257
kind: context
title: MJ-TR-0257 artifact build
description: How the published artifact of MJ-TR-0257 is built from data and checked in a browser.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# MJ-TR-0257: the artifact, built from data

The published artifact (https://claude.ai/artifact/XovcF5DQEB9Wz2FahWzjTK) is built here from data.
`src/data.js` holds the chapters, the glossary (one page per piece of technology) and every
flowchart as declarative tables; `src/deep.js` gives each term its perex, tags and the sections
"How it works", "In this design", "Pitfalls" and "Evidence". The pages, the navigation, the
backlinks, the tag pages and each term's neighbourhood graph are derived from them.

`src/app.js` renders them: a hash router (one plain `#name` per page), React Flow 11 for the
figures, laid out by ELK (layered, orthogonal routing, crossing minimisation) so no edge overlaps
a box or another label, p5.js for the NAT model and ECharts for the latency scenario. Tailwind with
the Flowbite plugin and Typography is compiled at build time and inlined, never the Play CDN.

Every source here is English. The Czech copy is a translation memory keyed by the English text,
`site/i18n/cs/papers/mj-tr-0257.json`, inside the site's declared Czech edition (ADR 0218); the
build joins it back, and a string with no entry falls back to English.

- `npm install && npm run build` writes `tmp/papers/mj-tr-0257/index.html` (never beside the
  sources).
- With `python3 -m http.server 18977` serving that directory (or `PAPER_URL` set), `npm run walk`
  opens every page at 1280 and 390 px and fails on a console error, an unmounted figure or model,
  horizontal scroll, a wrong current-page mark, a broken internal link or a language switch that
  does not switch; `node geom.mjs` fails on any box overlapping a box, a label overlapping a box or
  a label, a clipped box, or a figure drawn below 0.7 zoom (the overview map excepted).

The prose of record is `../mj-tr-0257-fronting-a-home-origin.md`; a change to the paper changes
both.
