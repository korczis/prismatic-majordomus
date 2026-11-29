---
schema: adr/v1
id: adr-0241
kind: adr
title: The web topology owns every destination, and each menu is a projection of it
status: proposed
date: 2026-11-28
tags:
  - navigation
  - web-topology
  - projection
related:
  - file:.ai/repo/project/issues/I1009.yaml
  - file:docs/HARDCODING_LEDGER.yaml
  - file:site/data/nav.toml
  - file:apps/majordomus-cli/src/web/model.rs
  - file:apps/majordomus-cli/src/web/discover.rs
  - file:apps/majordomus-cli/src/ui/mod.rs
  - file:apps/majordomus-cli/src/ui/shell.rs
  - file:apps/majordomus-cli/src/cockpit/nav.rs
  - file:apps/majordomus-cli/src/product.rs
  - file:docs/generated/web.json
  - test:test/cases/273_navigation_is_declared_once.sh
provenance:
  origin: authored
---

# 241. The web topology owns every destination, and each menu is a projection of it

## Context

Three surfaces each write their own list of destinations, and nothing declares how the
lists relate (`docs/HARDCODING_LEDGER.yaml`, row `three-navigation-lists`):

- the public site: `site/data/nav.toml`, four groups and about ninety hrefs, rendered once
  by the navbar and the footer since #1045;
- the product UI: `SCREENS` in `apps/majordomus-cli/src/ui/mod.rs`, twenty screens, each
  `{route, title, icon, answers}`;
- the Cockpit: `areas()` in `apps/majordomus-cli/src/cockpit/nav.rs`, twenty-six areas,
  each `{id, label, href, area}`. `static_routes()` is already derived from it.

Each list is held to its own routes, so none of them can dangle. What nobody can check is
the relation between them, because nothing declares it. The site's Plan page, the UI's
Roadmap and Issues screens and the Cockpit's Plan area answer the same question under
three names, and a visitor moving between the surfaces meets three vocabularies. I1009
asks for one derivation behind every menu, and I1016 is blocked on it.

Several declarations already exist, and the destination list belongs in one of them:

- **The web topology** (`web/model.rs`, `majordomus/web-topology/v1`, committed as
  `docs/generated/web.json` and copied to the site's data). It is the declaration of
  *where* things answer: eleven surfaces, the native ones contributed by the executable
  from its own constants (`web/discover.rs` `native_all()`). `nav.toml` already points into
  it by surface id (`surface = "ui"`). The ledger row `ui-shell-names-its-sibling-surfaces`
  already names it as the authority for the UI's links to its siblings.
- **The product model's features** (`.ai/repo/features/`, ADR 0023). Each feature already
  names the Cockpit areas (`cockpit:`) and web surfaces (`web:`) that present it.
- **The Why areas** (`.ai/repo/why/areas/`). These are nine operational themes. The
  Cockpit uses them as headings that group modules.

## Decision

### The topology gains destinations

A destination is a place a menu can lead to, one level below a surface: a UI screen, a
Cockpit area, a page of the site. The topology resolves the destinations of the surfaces it
holds (`web::destination`) and `web.json` carries them in a `destinations` list beside
`surfaces`, each naming its surface. A narrowed topology narrows its destinations, so a
surface that is not there contributes nothing. Each destination has:

- `id`, unique within its surface. Its identity across the topology is `<surface>/<id>`,
  for example `ui/roadmap` or `cockpit/plan`. The id is derived from the route by one rule
  for every surface: the path below the surface's mount, and `overview` at the mount
  itself. The Cockpit's hand-written area ids are held to that rule by a test.
- `route`, the path under the surface's mount.
- `label`, the name a menu shows.
- `answers`, one line saying what a reader finds there.
- optionally, `question`: a key that destinations on different surfaces share when they
  answer the same question. Its vocabulary is the Why catalogue's operational areas
  (`.ai/repo/why/areas/`: context, coordination, governance, decisions, work-tracking,
  verification, observability, cost, documentation), the one list of the questions this
  repository already keeps; a key that names no area fails a test. Each surface writes the
  key beside the destination it already declares: `ui::Screen::question` and
  `cockpit::nav::AreaInfo::question`.

The word is *destination*, never *surface*. "Surface" already means three things: a web
surface, `product::SURFACES` and a feature's interfaces.

### Each surface contributes the constant it already has

A native surface contributes its destinations the way `native_all()` contributes surfaces:
from the constant the surface already keeps. The UI contributes `SCREENS` and the Cockpit
contributes `areas()`. No fourth list is written, and each constant becomes the one source
for its surface. The site contributes the pages its generator already knows. A destination
is never declared in a data file for a surface that the executable answers itself.

### The relation is a key, not a list

The `question` key is the only thing that relates destinations across surfaces. A key used
by a single destination is still valid. A destination with no key relates to nothing, and
that is reported, not refused. The concordance a reader needs, "where else is this
answered", is derived from the keys.

### Every menu reads the resolution

- The UI sidebar and the Cockpit's navigation and `static_routes()` keep rendering from
  `SCREENS` and `areas()`. Those constants are the one source the destinations are derived
  from, so a sidebar that read the destinations would read the same list through one more
  step and gain nothing; the destination is what a menu of *another* surface reads.
- The UI shell's tool links render the sibling surfaces the served topology holds, at the
  mount it gives each, instead of literal routes. A surface the process does not hold is
  not linked. The short label and the icon stay the bar's: the topology carries a
  surface's title, not a menu's word.
- `site/data/nav.toml` stays editorial. Its groups, its labels and `bar` are a choice about
  the order in which a visitor asks questions, and that choice cannot be derived. A page of
  the site keeps its own href: the publication has no process, so a link into a native
  surface would lead nowhere. An item instead names the destination that answers the same
  question live (`destination = "ui/roadmap"`), which relates the page to it without
  changing the link, and `scripts/ci/nav-check` refuses a name the topology does not hold.
  An item that leads to a whole surface keeps the `surface` key it already has.

### What follows in later slices

A feature's `cockpit:` reference becomes a destination reference that can also name UI
screens. That widening belongs to I1009's last slice or to its own issue, not this one.

## Alternatives rejected

- **The feature records own destinations.** One feature spans many screens and many pages
  answer no feature, so the granularity is wrong. ADR 0023 already refused a second
  inventory of features, and destinations by feature would be one.
- **A new destinations file.** That would be a fourth hand-written list, which is the
  defect this record removes.
- **Deriving the whole site menu.** The site's grouping and its bar are editorial.
  `nav-check` and the UI navbar cut from the built site depend on them, and deriving them
  would remove the choice without removing the need for it.

## Consequences

- `web.json` gains a `destinations` array beside `surfaces`. It is committed and compared by
  `generate --check`, so the change is a re-derivation. `scripts/generate-site-data` must
  admit the new field through its jq allow-list, or the site would silently not see it.
- `scripts/site-check` admits `destination =` in `nav.toml` and resolves it. A reference
  that resolves to nothing is a failure.
- The UI's navbar is cut from the built site (`scripts/ui navbar --write`), so a change to
  `nav.toml` is followed by a re-cut in the same change.
- The ledger rows `three-navigation-lists` and `ui-shell-names-its-sibling-surfaces` close
  when the last menu reads the resolution.

## Verification

- `web.json` lists every `SCREENS` and every `areas()` entry as a destination with a unique
  `<surface>/<id>`, and a test fails when the two disagree.
- A test fails when the UI sidebar or the Cockpit navigation renders an entry that is not
  a destination of the topology.
- A `nav.toml` destination reference that does not resolve fails `scripts/site-check`.
- `majordomus generate --check` and `just derive-check` are clean.
