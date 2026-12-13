---
schema: context/v1
id: ai.repo.papers
kind: context
title: Papers
description: Long-form technical reports the owner maintains, each a source of record for a published artifact, kept current by a rule.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# Papers

Long-form technical reports the owner maintains. Each paper has two parts:

- a source of record here, `<slug>.md`, which holds the paper's prose of record and its front-matter;
- a build directory, `<slug>/`, which holds the paper as data and builds the published, interactive artifact from that data.

The data is canonical and the artifact is its rendering. A paper is kept current as the work it describes moves. Its `status` and its pages track the real state, never an aspiration.

Owner, 2026-12-13, verbatim: "ten paper budu chtit udrzovat, tak at je k tomu .ai/**"; "vse zapis do .ai/ a enforce it at to muze mesh implementovat"; "zlepsujte ten muj paper ... prubezne jako doctrine, automaticky, .ai, rule, enforced". The rule is `project.a-paper-meets-the-reading-bar` and the issue is I5176.

## Contract

- **The source of record.** Each paper has one source file, `<slug>.md`. Its front-matter holds:
  - `id`, `title` and `report_id`, such as MJ-TR-0257;
  - `status`;
  - `artifact`, the published URL;
  - `related`, the ADRs, intents and documents the paper derives from.
- **The paper as data.** Every chapter and term is a record under `<slug>/src/content/`. Each record has a perex, key points, sections, a figure, `wire` (where it lives in the running system) and `src` (its sources).
  - The reader derives every page, link, backlink, tag page, table of contents and graph from these records.
  - `export.mjs` writes the same data as JSON for the site's Academy, Blog and Glossary.
- **Bilingual.** Every string is English wrapped in `L()`. Its Czech is in the translation memory `site/i18n/cs/papers/<slug>.json`, keyed by the English string.
  - The build fails if any string lacks its Czech.
  - `typo.mjs` typesets both languages at build time.
- **The stack.** The artifact is built on the owner's mandated stack:
  - Flowbite Pro shell and Tailwind Typography, compiled at build time;
  - React Flow with ELK for flowcharts, p5.js for simulators and ECharts for data.
- **House style.** The figures and the typography follow `<slug>/STYLE.md`.
  - `geom.mjs` refuses a figure that breaks the style.
  - `typo-check.mjs` refuses a page that breaks it.
- **Sources and secrets.** Every fact names its source. A paper never contains a secret value, and it never names a person.

## The maintenance loop

Any worker of the mesh can carry it. Run it whenever the work a paper describes moves: a merged change to a file that the paper's `related` list names, or to anything a page's `src` cites.

1. **Find what moved.** Use `git log --since=<the paper's last change> -- <every related path>`. Also check the issues the paper's plan names (`majordomus plan status`).
2. **Change the data, not the page.** Edit the records under `<slug>/src/content/`:
   - a fact changed: update the section and its `src`;
   - a new piece of technology: add a term (the schema is in `<slug>/src/README.md`);
   - a decision changed: update the chapter.
   Then change the prose of record, `<slug>.md`, in the same commit.
3. **Translate.** `npm run build` lists every string without Czech in `tmp/papers/<slug>/missing-cs.json`. Add each one to the translation memory.
4. **Check.** Run `npm install && npm run check` in `<slug>/`. It runs:
   - the build;
   - the walk of every page at 1280 and 390 px in both languages;
   - the geometry check of every figure;
   - the typography check (contrast in light and dark, measure, line height, hyphenation, quotes and non-breaking spaces, tabular numerals, print, reduced motion).
   All four must pass.
5. **Look.** Write screenshots with `SHOTS=<dir> npm run walk` and read them. A check passes on numbers; a reader judges the page.
6. **Publish.** Publish the built `tmp/papers/<slug>/index.html` as a new version of the paper's artifact. Use a new artifact when the old one is not editable from this account, and record its URL in the source's front-matter and in `<slug>/README.md`.
7. **Second pass.** After adding pages, walk the paper again: every related term, every backlink and every chapter that mentions the new subject gets its text updated, so nothing is left stale.

## Current papers

- [`mj-tr-0257-fronting-a-home-origin.md`](mj-tr-0257-fronting-a-home-origin.md): the Gigalixir-edge / proton-origin fabric (ADR 0257), with the home lab, the mesh, NAT traversal and resilient ingress. Its build is in [`mj-tr-0257/`](mj-tr-0257/README.md).
- [`mj-tr-0257-review-1.md`](mj-tr-0257-review-1.md): the external review of that design.
- [`mj-tr-0256-owner-review.md`](mj-tr-0256-owner-review.md): the owner's own review of ADR 0256, which the paper's chapter 12 carries.
