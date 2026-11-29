+++
title = "Any Markdown file can hold named regions written by a generator the policy names, and a region edited by hand is drift"
description = "A document the policy names under documents.regions holds one or more **regions**, each"
weight = 28
[extra]
claim_id = "document-regions"
status = "guaranteed"
source = "docs/claims/document-regions.md"
+++
{% raw %}

## What it means

A document the policy names under `documents.regions` holds one or more **regions**, each
between a begin and an end marker and each written by one **generator** out of the layer: the
plan, the profiles, the shell tool's command registry, the index and the capability registry.
Everything outside the markers is the document's author's, is never read as input and is never
rewritten. `majordomus update` and `majordomus generate regions` write the regions;
`majordomus doctor` and `majordomus watch` report one whose text differs from the hash its own
begin marker carries (an edit by hand), and `majordomus generate --check` one that no longer
says what its generator would (its sources moved). `update` refuses to overwrite a hand-edited
region without `--force`.

This README's glance, its profiles and commands tables and the plan's status are regions;
so is the list of generators in [`docs/SCHEMAS.md`](@/docs/schemas.md#document-regions).

## How to add a region to a document

1. Pick the generator: the list is generated into
   [`docs/SCHEMAS.md`](@/docs/schemas.md#document-regions) (`glance`, `plan-status`, `commands`,
   `profiles`, `region-generators`, and whatever the registry holds by the time you read this).
2. Declare it in `.ai/repo/policy.yaml`, one entry per region:

   ```yaml
   documents:
     site_url: https://example.org   # optional: links go to the site, else to repository paths
     routes:                         # the pages that site serves, by kind; unrouted: the source
       - kind: milestone
         path: /plan/{id}/
     regions:
       - target: docs/STATUS.md      # any Markdown file in the repository
         region: plan                # one word, unique in that file
         generator: plan-status
   ```

3. Put the two markers where the region belongs (without them, `update` appends it at the end).
   An all-zero hash over an empty body is a region not generated yet: `doctor` reports it
   absent and `update` writes it.

   ```markdown
   <!-- majordomus:begin region=plan generator=plan-status content=0000000000000000 (generated; edit the policy, then run majordomus update) -->
   <!-- majordomus:end region=plan -->
   ```

4. Run `majordomus update` (or `majordomus generate regions`), and commit the
   document with the policy. From then on CI's `document-regions` gate refuses a stale one.

A generator is added in one place: a function and a line in `GENERATORS` in
`apps/majordomus-cli/src/document_regions.rs`. A new target needs no change to the tool.

## How it works

`apps/majordomus-cli/src/document_regions.rs` holds the registry of generators, the marker
format and the splice: each target is read once, every region the policy gives it is written
in declaration order, and the result is one artifact of `majordomus generate`. The begin
marker carries the first 16 hex digits of the SHA-256 of the text between the markers and
nothing that changes with the policy, so a region is byte-stable while what it shows is
unchanged. Markers inside a fenced code block are examples, not regions. The shell tool's
`doctor`, `watch` and `update`'s hand-edit protection do not parse the markers again: asked
for the regions, `majordomus-cli generate --check regions` first prints one line per declared
region, `region <state> <target> <region>` (ok, stale, edited, unwritten, missing, malformed,
absent), and `mj_doc_region_states` (`lib/common.sh`) reads those lines.

Links are generic. A page of this repository (its release, rules, decisions, skills, plan,
milestones, test cases, profiles) goes to the route `documents.routes` declares for its kind
on `site_url`, and to its source in the repository when there is none; the tool's own pages
(its capabilities, its commands) go to the site the tool's distribution model names, which
documents the tool for every repository that uses it.

With `badges: true` the `glance` generator writes no figure into the document: it writes
shields.io badges that read `<site_url>/badges/<id>.json`, which the site build publishes from
`docs/generated/glance.json`, the same figures counted by the same generator. A figure then
changes on the site, not in the README, and two branches do not conflict over a count.

## How to see it

Test case `test/cases/4263_a_document_region_is_a_projection.sh` runs this in a disposable
repository; the shape of it:

```console
$ majordomus update
generated the document regions the policy declares
$ majordomus update --dry-run
unchanged document regions
$ majordomus doctor
OK   projection  README.md — region 'plan' matches its stamp
$ majordomus watch          # after an edit between the markers
DRIFT projection  README.md — region 'plan' differs from its stamp (hand-edited?)
```

## What it does not cover

A document region is a projection of the layer, not a template language: a generator takes
no arguments in the policy, and a region shows what its generator writes and nothing else.
A target that is already a provider projection (`AGENTS.md`, `CLAUDE.md`, ...) is refused:
one file has one generator of record. The links a generator writes follow this repository's
site layout when `site_url` is set.

## Why it exists

An adopter's field report (I4263) wanted its README and wiki to show plan status, the rule
index and the knowledge index, always current, and wrote its own region generator because
projections covered provider files only. This repository's README had the same defect: its
command table had fallen behind the registry it described.
{% endraw %}
