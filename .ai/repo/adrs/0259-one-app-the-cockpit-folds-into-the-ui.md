---
schema: adr/v1
id: adr-0259
kind: adr
title: One app per product; the Cockpit folds into the UI and every screen is derived
status: accepted
date: 2026-12-17
tags:
  - architecture
  - interface
  - ui
  - cockpit
  - site
supersedes:
  - adr-0135
related:
  - file:.ai/repo/adrs/0012-the-cockpit-is-a-projection-not-an-application.md
  - file:.ai/repo/adrs/0023-product-features-are-objects-of-the-layer-and-the-landing-page-is-a-projection.md
  - file:.ai/repo/adrs/0088-a-dashboard-is-a-projection-of-capabilities-and-every-card-names-its-source.md
  - file:.ai/repo/adrs/0135-majordomus-ui-is-the-primary-surface.md
  - file:.ai/repo/adrs/0147-the-cockpit-is-published-as-a-snapshot-by-the-exporter-that-reads-the-ui.md
  - file:.ai/repo/project/milestones/one-frame-one-kit-one-library-per-job.yaml
  - file:apps/majordomus-cli/src/cockpit/mod.rs
  - file:apps/majordomus-cli/src/ui/mod.rs
provenance:
  origin: authored
---

# 259. One app per product; the Cockpit folds into the UI and every screen is derived

## Context

ADR 0135 gave the browser two operator surfaces over one server: `/ui` was the primary,
high-level one, and `/cockpit` stayed the technical layer beneath it, with its own areas
and routes. Neither was to copy the other's pages. A study of origin/master at
`ced305d06185` on 2026-12-17 (read-only, before this record) found that the separation did
not hold and had turned into duplication:

- **The two apps share code but are not one app.** The UI is built on the Cockpit's
  element builder, views, asset server, CSP, logo, moves model and socket script. It still
  has its own component set (`mj-ui-*` beside `mj-*`), its own shell and a hand-written
  `SCREENS` list.
- **The same questions have several renderers.** The plan, roadmap, issues and milestones
  are rendered by the site, `/ui`, `/cockpit`, `docs/PLAN_STATUS.md` and the handbook. The
  mesh, peers and monitor are in both apps, in the observatory and in the terminal monitor.
  Capabilities and the API are in the site, `/swagger`, both apps and `docs/CAPABILITIES.md`.
  Delivery, CI, trends and evidence are in the site and both apps.
- **Assets are copied.** `theme.js`, `nav.js` and `socket.js` are kept byte-identical
  across copies, the vendored graph and generative libraries twice. The UI's navbar is cut
  out of the built site. Four Tailwind builds share only the design tokens.
- **Of the Cockpit's areas, the UI covered few.** Objects, directories, graphs, worktrees,
  trains, models, reasoning, economics, quality, artifacts, design, MCP, monitor and search
  had no UI screen. The UI linked down into them as its "technical view".
- **The public homepage is mostly derived (ADR 0023), but not entirely.** Its blackboard
  and mesh sections, product-card sentences, figure labels, identity, install claims,
  section numbers and link rails are typed in `site/templates/index.html`. It carries no
  JSON-LD and no `llms.txt`.

On 2026-12-17 the owner ordered, verbatim:

> Vse ciste, cisty master / dalsi goal bude consilidace cockpit (get rid off -> app) a vse
> derived infered dynamic generic ghpages landing page - > zadcni si vse stufdovat /
> cockpit a ostatni jsou duplicate, vse musi byt derived / infered / dynamic / genric /
> data driven / majordomus ai stuff / odstartnit boredl, duploicakce, hnusny ui, vse
> absprvvpvat / vse promitni do global /evolve ( ~/dev/prismatic-majordomus) a do project
> specific / co neni live and tested, green ci/cd, tak neexistuje a neni hotovo

The order was given in Claude Code session `3a418f5e-d8a7-44ee-ae45-d54567b0e470` between
20:05Z and 20:10Z, as successive lines of one `/loop` prompt. In English: once master is clean,
consolidate the Cockpit into the app and get rid of it. The GitHub Pages landing becomes
derived, inferred, dynamic and generic. The Cockpit and the other surfaces are duplicates:
remove the mess, the duplication and the ugly UI. Study everything first. Nothing that is not
live, tested and green in CI exists or is done.

## Decision

- **One app.** The product has one operator app, served at `/ui` and published as its
  snapshot. `/cockpit` is not a second surface. Its screens fold into the app, and its
  routes redirect there and then go. ADR 0135's "the Cockpit stays the technical layer"
  is superseded. Its other points still hold through this record: one server, one model,
  ADR 0088's naming of the source on every panel, and bounded first paint.
- **Every screen is derived, not typed.** A screen is a generic view over a kind of the
  registry or index, with one inspector per kind (capability, command, object, graph,
  issue, milestone, intent, rule, skill, ADR, session, runtime, deployment), or a composed
  view declared as data (which capabilities, which components). The app's navigation and
  its screen list are derived from that declaration, never from a hand-written list.
  A per-screen hand page is a defect to be removed, not a pattern to extend.
- **One renderer, one kit.** The app renders through one component module on the owner's
  Flowbite Pro, outside `cockpit::`, and uses one chart layer, ECharts, with graph
  layouts only where a relation needs them. Asset copies are replaced by one shared asset
  set. A copy that a build writes and checks is allowed while a consumer still needs it.
- **The landing is a projection too.** ADR 0023 is extended to the whole homepage: text, labels,
  identity, link rails and section order come from data (features, the docs index, the
  distribution model, the route layer). JSON-LD, `llms.txt` and `robots.txt` derive from
  that same route layer. A template names no feature and types no sentence that the data
  holds.
- **Order of removal.** Nothing is deleted until the app covers it. Each slice does one
  step and ships live, tested and green:
  1. Move the shared mechanics (element builder, views, assets, CSP, socket, moves) out
     of `cockpit::` into a neutral module that both apps import.
  2. Add the kind inspectors and declared views to the UI until every Cockpit area has a
     UI route. Check this with a gate that maps every Cockpit route to a UI route.
  3. Re-point every address that names `/cockpit`: entity routes, graph nodes,
     `dashboard.overview`, the UI's technical-view links, features' `cockpit:` areas and
     the feature schema.
  4. Redirect every `/cockpit/*` route, on the server and in the published snapshot, to
     its UI route.
  5. Move the Cockpit's tests, gates, probes and documentation to the app, and supersede
     the records that assume two surfaces.
  6. Delete the Cockpit module, its assets, its exporter subject and its CI jobs.

  The other duplicates (the plan renderers, the `/docs` re-serve of the site, the handbook,
  the report pages' own style) fold in by the same rule, each in its own slice.

## Consequences

- ADR 0135 is superseded. ADR 0147's Cockpit subject goes away at step 6. ADR 0012 still
  describes how the inspectors are built: they project the registry.
- The milestone `one-frame-one-kit-one-library-per-job` and its blocked issues (one frame,
  one kit) become steps 1 and 2 of this decision, not parity work between two surfaces.
  Issues planned as parity between `/ui` and `/cockpit` (shared menu, timing, language,
  readings, socket) are re-scoped to the one app or closed as void when step 6 lands.
- The navbar rule that compares `/ui` and `/cockpit` loses its second subject and
  compares the app with the site.
- Until step 6 lands, both mounts are served. A Cockpit page that the app already
  covers redirects; one that it does not stays reachable.
- No step of this decision is done until it is merged on master, deployed to
  majordomus.dev, covered by tests and verified in a real browser on production (owner
  policy 2026-12-15 and the order above).

## Status

Accepted on the owner's order of 2026-12-17, quoted above. Recorded in session
`3a418f5e-d8a7-44ee-ae45-d54567b0e470` after the read-only study the order asked for.
