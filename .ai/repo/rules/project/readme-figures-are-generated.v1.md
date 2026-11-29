---
id: project.readme-figures-are-generated
version: 1
kind: rule
title: The README states a figure of the repository only through a generated region or a live badge
description: Every count, version and table of the layer the README shows (capabilities, rules, decisions, skills, issues, milestones, test cases, commands, profiles, the release) is written by a document region's generator or read live by a badge from the published site; the README's own prose names the page or the command that has the figure, never the figure.
statement: A figure of the repository in README.md is written by a generator into a region the policy declares, or shown by a badge the site publishes from the same generator's data; prose outside the regions states no such figure, and every region the policy gives the README is present and unedited.
status: active
class: blocking
depends_on: [project.no-counts-in-prose@1, project.derived-once@1]
tags: [documentation, projections, readme]

x-majordomus:
  tests: [test/cases/4833_the_readme_reads_its_figures_live.sh, test/cases/4263_a_document_region_is_a_projection.sh, test/cases/3365_the_readme_exit_codes_are_the_contracts.sh]
---

# Rationale

The README is the most read page of the project and was the least derived. Its command table
had fallen behind the registry it described, its profile table repeated the profile files by
hand, and its two charts were screenshots of one publication. `project.no-counts-in-prose`
forbade a count written by hand everywhere, and was enforced by review alone; the README is
where review missed it.

The owner's order of 2026-11-29 asked for a README that is always current, interactive, charted
and linked, documented and enforced (I4861).

# Required behaviour

- Every count, version and table of the layer the README shows comes from a region
  `documents.regions` declares for `README.md` in `.ai/repo/policy.yaml`, written by its
  generator, or from a badge the site publishes from `docs/generated/glance.json` under
  `/badges/` (the `glance` region carries the badges, not the figures, so the README does not
  change when a figure does).
- The README's prose outside its regions and code fences states no figure of the layer: no
  number of capabilities, commands, rules, decisions, skills, issues, milestones, test cases,
  releases, tools, routes or profiles. It names the page or the command that has it.
- Every region the policy gives the README is present, and its text matches the hash its begin
  marker carries; `generate --check` (gate `document-regions`) holds it to what its generator
  would write now.
- Each chart image the README embeds is drawn by the site build from the data of the
  interactive chart it links to (`scripts/lib/readme-live.mjs`), and `scripts/site-check`
  refuses a publication without it.

# Failure behaviour

Case 4833 fails on a figure in the README's prose outside its regions, on a region of the
README that is missing or edited by hand, and on a badge document that does not say what the
glance says; `generate --check` and the `document-regions` gate fail on a stale region;
`scripts/site-check` fails a publication whose badges or charts are missing or disagree.

# Verification

`test/cases/4833_the_readme_reads_its_figures_live.sh` (with a negative control for each
clause), `test/cases/4263_a_document_region_is_a_projection.sh` (the projection itself) and
`test/cases/3365_the_readme_exit_codes_are_the_contracts.sh` (the commands region against the
command model). There is no general everything-interlinked rule yet; this one holds the README
to it for the figures it shows: every figure the glance, the profiles, the commands and the plan
status show is a link to its page.
