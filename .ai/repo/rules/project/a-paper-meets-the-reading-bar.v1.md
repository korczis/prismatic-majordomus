---
id: project.a-paper-meets-the-reading-bar
version: 1
kind: rule
title: A paper under .ai/repo/papers is built from its data and meets the reading bar in a real browser
description: The owner's technical papers are maintained as data under .ai/repo/papers and rendered into a bilingual, routed, interactive artifact. A paper may change only when its build passes, every page walks clean at 1280 and 390 px in English and Czech, every figure keeps the house style, and the typography holds; a check that a deliberately broken page fails proves the bar is enforced.
statement: Change a paper through its data, then run its check (build, walk, geometry, typography) and read its screenshots; a paper that fails any of the four, or that names a secret or a person, is not published.
status: active
class: blocking
depends_on: [project.a-diagram-is-drawn-not-typed@2]
tags: [documentation, papers, typography, accessibility, web]

x-majordomus:
  tests:
    - test/cases/5337_a_paper_meets_the_reading_bar.sh
    - test/cases/5339_a_paper_is_not_left_behind_its_subject.sh
---

# Rationale

On 2026-12-13 the owner reviewed version 2 of MJ-TR-0257 and found it hard to read, with poor typography and layout ("obtížně čitelné, typograficky a co se DTP týče otřesné"). The owner also called it an encyclopedia entry rather than a paper. The owner's orders are verbatim:

- "ten paper budu chtit udrzovat, tak at je k tomu .ai/**"
- "vse zapis do .ai/ a enforce it at to muze mesh implementovat"
- "zlepsujte ten muj paper ... prubezne jako doctrine, automaticky, .ai, rule, enforced"

The issue is I5176.

A paper is read, not run, so the faults that hurt it are not ones a unit test sees:

- grey body text;
- a line a hundred characters long;
- straight quotes in Czech, or a one-letter preposition left alone at the end of a line;
- a flowchart whose arrows cross, or whose boxes overflow on a phone;
- a link to a page that was renamed;
- a figure that never drew.

Each of these is visible only in a browser, in the language and at the width where it happens. So the bar is checked there.

# The bar

`npm run check` in the paper's build directory (for MJ-TR-0257, `.ai/repo/papers/mj-tr-0257/`) runs four steps, and each must pass.

1. **Build** (`build.mjs`):
   - compiles the Flowbite and Tailwind Typography styles;
   - typesets every string in both languages;
   - refuses a string without its Czech translation memory entry;
   - refuses the Tailwind Play CDN;
   - refuses the retired name of the DNS record-rotation pattern.
2. **Walk** (`walk.mjs`): every page the paper's navigation lists, at 1280 and 390 px, in English and Czech. It fails on:
   - a console error or uncaught exception;
   - a figure or model that did not mount;
   - horizontal scroll;
   - a wrong current-page mark or a wrong `lang` attribute;
   - a link to a page or anchor that does not exist;
   - a figure without a caption and a text description;
   - a language switch that loses the page.
3. **Geometry** (`geom.mjs`): every flowchart, at both widths, against the house style in `STYLE.md`. It fails on:
   - overlapping boxes or labels;
   - crossing edges, or an edge through a box;
   - more than nine boxes, or more than three side by side;
   - a clipped box;
   - a zoom below 0.75 at 1280 px.

   The derived map and neighbourhood graphs are held only to the overlap rules.
4. **Typography** (`typo-check.mjs`): every page, in both languages and in the light and dark themes. It fails on:
   - text the typographer should have set: straight quotes, a breakable number and unit, a Czech one-letter word at a line end, a spaced hyphen, three dots;
   - body text under 16 px, or a line height outside 1.45–1.75;
   - a measure over 75 characters;
   - body text without hyphenation;
   - any text under 13 px;
   - contrast under 4.5:1, or under 7:1 for body text;
   - a table cell without tabular numerals;
   - a missing print stylesheet;
   - an endless animation under reduced motion.

A check passes on numbers. The maintainer also writes the screenshots (`SHOTS=<dir> npm run walk`) and reads them before publishing.

# What a paper never contains

A paper never contains:

- a credential, key, token, seed, unseal material or secret-store path;
- a person's name.

Hostnames and internal or tailnet addresses of the owner's machines may appear. A paper describes technology for operating one's own infrastructure. It describes nothing that targets anybody else's.

# Failure behaviour

`test/cases/5337_a_paper_meets_the_reading_bar.sh` runs the whole check on every paper build directory under `.ai/repo/papers/` and fails when any step fails.

It then proves the bar is enforced. It takes the built page, breaks it in two ways (dim, small body text, and an error thrown on load) and requires the walk and the typography check each to refuse the broken copy. A check that cannot fail is a check that stopped looking.

The case needs a browser. It is declared `majordomus-skip-runs-in: ui`, so CI runs it in the ui job, where a skip is a failure. Locally it skips when the paper's `node_modules` are absent.

# Maintenance

The maintenance loop is written in `.ai/repo/papers/README.md`, so any worker of the mesh can carry it.

A paper does not fall behind its subject. Its front-matter lists what it describes under `related:` (an ADR, an intent, a milestone, a document or a path). The gate `paper-freshness` runs `.ai/repo/papers/freshness.mjs` against the pull request's base. It refuses (exit 10) a change to any related path unless the same change also touches the paper, or a commit of the change carries the trailer `Paper-unaffected: <paper id>: <why>`. It exits 12 when it cannot read the base. A received review (`status: received`) is a record and is never refused. `test/cases/5339_a_paper_is_not_left_behind_its_subject.sh` proves each outcome on a fixture.
