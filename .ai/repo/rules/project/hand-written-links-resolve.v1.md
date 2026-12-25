---
id: project.hand-written-links-resolve
version: 1
kind: rule
title: Every link a hand-written document carries resolves, and nothing hides a broken one
description: A relative link in a tracked hand-written Markdown document names a tracked file or directory against the document's own directory, a fragment names an anchor its target has, and no projection turns a link that resolves nowhere into plain text.
statement: Every inline link, image, reference definition and `<a href>` of a tracked hand-written Markdown document resolves offline against what git tracks, relative to the document's directory, and every fragment names an anchor the site gives its target; a projection that meets a link to an untracked path refuses it rather than unlinking it, so that a broken link is named at its line before it can reach the site.
status: active
class: blocking
depends_on: [project.every-link-and-control-is-tested@1]
tags: [documentation, links, references, site, testing]

x-majordomus:
  tests: [scripts/ci/reference-check, test/cases/4832_hand_written_links_resolve.sh, test/cases/59_reference_integrity.sh]
---

# Rationale

A document is read where it is written: on the forge, in an editor, and projected onto the site. Its links are
claims about the layout, and a wrong one costs a reader the time to follow it and teaches them a layout that is
not there. Two holes let such links reach master and stay there:

- `scripts/ci/reference-check` read path-shaped tokens written from the repository root (a `docs/` or `.ai/` path), and rejected a token preceded by `/`. A `../x.md`, a same-directory `x.md` and every `#fragment`
  were decided by nothing.
- `scripts/lib/project-links.awk` projected a link to a path git does not track as its text alone. The site
  showed no link, so `scripts/ci/link-check`, which decides every href of the built site, never saw it.

On 2026-11-29 `docs/QUALITY.md` linked "ADR 0023" to a file that never existed (the decision is ADR 0028), and
`.bb/AGENTS.md` linked `.ai/` under `.bb/`, because its template was written for the repository root.

# Required behaviour

**Every link is decided at its line.** `scripts/ci/reference-check` runs `scripts/lib/markdown-links.awk` over
every tracked Markdown document that is not exempt, and refuses each link that does not resolve as
`<file>:<line> <target> — <reason>`:

- A relative target names a tracked file or directory, resolved against the document's own directory. A file
  present on disk but not tracked satisfies nothing, since a fresh clone does not have it. A target that climbs
  out of the repository is refused.
- A fragment on a Markdown target names an anchor of the page the link lands on. A target the site gives a
  page (the documents the docs index routes, `AGENTS.md`, `docs/README.md`, a claim document) lands on that
  page, whose anchors are Zola's: a heading's explicit `{#id}`, or its text slugified as `slugify.anchors =
  "on"` slugifies it (lower case, every run of other characters one hyphen, none at either end, so "this
  repository's mesh" is `this-repository-s-mesh`), a repeated slug numbered `-1`, `-2` in order, and no
  anchor for the first-line title the projection drops. Any other target lands on its forge blob, whose
  anchors are GitHub's (`this-repositorys-mesh`, `snake_case`). An `id` or `name` raw HTML carries is an
  anchor of both.
- A document the site gives a page is read on GitHub too, so a link to one of its headings whose two slugs
  differ breaks for one of the readers whichever form it takes. It is refused, within the document and from
  another, and the refusal names both slugs (I5391). `<a id="this-repositorys-mesh"></a>` on a line of its own
  before the heading makes that anchor one of both pages; rewording the heading does too.
- What a reader is shown rather than follows is not a link: a fenced block (closed only by a fence of the
  same character at least as long), a code span (on one line or across several), an indented code block, an
  escaped bracket, an HTML comment, front matter, a footnote. An absolute URL, a root-relative site route and
  a Zola `@/` path are decided in the build by `scripts/ci/link-check`.

**A push is asked about what it can break.** `scripts/ci/run-plan --before-push` runs
`reference-check --links --since <merge base>`: the changed documents, those that link to a heading of a
changed document, and those that name a file since deleted. A failure is reported, or refused on a train top,
as `project.a-push-runs-what-ci-would-find-first` says of every gate of that step.

**The gate and the projection read links alike.** What a link is, where a fence ends, which text is shown,
how a target is read (its query dropped, `%XX` decoded) and which documents the site routes are defined once,
in `scripts/lib/markdown-scan.awk`, which `scripts/lib/markdown-links.awk` (the gate) and
`scripts/lib/project-links.awk` (the projection) both load. The projection leaves shown text as written.

The exempt trees are the records, true of the day they were written (sessions, ADRs, the project's issues and
milestones, curated knowledge notes, campaign briefs), the documents generated whole (the site projection under
`site/content`, `docs/generated`, the documents `scripts/generate-site-data` writes into `docs/`), the site's
hand-written pages under `site/content-src`, whose relative links are routes of the site, and the suite's
fixtures. `reference-check` says so in its header, and case 4832 proves each class.

**No projection hides a broken link.** `scripts/generate-site-data` collects every link of a projected document
that names a path git does not track and refuses the generation (exit 10) once every document is read, naming
each, under `--check` and before a publish alike. A record keeps such a link's text, and a link inside a code
span is an example. A test fixture that copies only part of the tree says so with
`MJ_SITE_DATA_PARTIAL_TREE=1` (`fixture_repo` in `test/lib.sh`); there, and in a tree in which git tracks
nothing, the link keeps its text as before.

**A generated document's links are fixed at their source.** A provider bootstrap such as `.bb/AGENTS.md` is
checked like any other document; a broken link in one is fixed in its template (`share/providers/` or
`.ai/repo/providers/`) and regenerated with `majordomus update`, never in the output.

# Failure behaviour

- `reference-check` exits 1, listing every unresolved link with its file, line, target and reason. When the
  links check cannot run (the library is missing, awk fails), it says so and exits 1: a check that decided
  nothing is not a pass.
- `generate-site-data` exits 10 with `a projected document links to a path git does not track` and one
  `<document>: <target>` row per link, and publishes nothing.

# Proof

`test/cases/4832_hand_written_links_resolve.sh` builds a repository whose links all resolve and proves the gate
passes it, then refuses a broken relative link, a broken fragment, a link to a routed page's heading whose two
slugs differ (either form, naming both), a forge file's fragment in Zola's form, the title a routed page's
projection drops, a broken href, a link out of the repository and a link only an untracked file satisfies; that
`--since` judges what a change can break and nothing else (case 1021 drives it through the push's step); that the projection, run on the same document, refuses nothing the
gate passes and the link the gate refuses, and keeps a record's broken link as text; and that the site
generator refuses such a link with exit 10 and publishes nothing. `test/cases/59_reference_integrity.sh` holds
the gate's other checks and its wiring into `scripts/ci/core-check`.
