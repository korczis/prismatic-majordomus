---
id: project.a-diagram-is-drawn-not-typed
version: 2
kind: rule
title: An architectural relationship in a published document is drawn, never typed in box art
description: A diagram made of box-drawing characters is a picture nothing can read — it cannot be rendered, linked, themed or checked against what it claims to describe, and on a phone it is the one element that cannot wrap. Every architectural relationship a published document states is a mermaid block — in the documents, the site's own pages and templates, the decisions, the rules, the handbook and the markdown majordomus ui renders; literal terminal output, file listings, quoted file content and the verbatim campaign packs are exempt by declaration.
statement: Draw an architectural relationship as a mermaid block in the one document that states it; box art is a terminal rendering, and a picture typed by hand is a projection nothing derives, nothing validates and nothing can redraw.
status: active
class: blocking
depends_on: [project.derived-once@1, project.interfaces-are-projections@1]
tags: [documentation, diagrams, web, accessibility]

x-majordomus:
  tests: [apps/majordomus-cli/tests/diagram_check.rs]
---

# Rationale

This repository is careful about facts that are written twice. A diagram typed in
`─│┌└┼` and `-->` is exactly that, and it escaped the care for a long time because it does
not look like data.

It is a projection of the system's structure, made by hand, and it has every failure of a
hand-made projection and one of its own:

- **Nothing can read it.** A `stateDiagram` that a machine can parse can be compared with the
  transitions the code actually declares. A picture of the same states cannot, so it drifts
  from them silently while continuing to look authoritative — the shape `DYNAMICITY.md` names.
- **Nothing can redraw it.** The same relationship on the website, in the Cockpit, in a
  terminal and in an API response needs four renderings. Typed box art is one of them,
  frozen, and the other three either do without or re-type it — which is how one architecture
  comes to be maintained in four independent pictures.
- **It cannot wrap.** Box art has no space to break at. A diagram wide enough to be useful on
  a desktop is a horizontal scrollbar on a phone, and this repository holds its surfaces to
  320px.
- **It cannot be themed or read aloud.** The design system supplies colours from tokens and
  the site is checked for contrast in both themes; a picture made of characters takes part in
  neither, and a screen reader is handed a wall of punctuation.

Mermaid fixes the last three immediately and makes the first one *possible*: a parseable
topology is something a later gate can diff against the registry that owns it. That is why
the target is mermaid and not an image — an SVG would render and still be unreadable.

# Required behaviour

**An architectural relationship in anything this repository publishes is a ```mermaid
block.** That is lifecycles, state machines, pipelines, dependency and governance graphs,
projections from a declaration to its surfaces, and anything else whose content is *what
connects to what*.

**Published means every form a reader meets it in**, not only the Markdown. The canonical
trees are:

- `docs/**`, the pages written straight into `site/content-src/**`, and the templates those
  pages are rendered through, `site/templates/**`;
- the decisions, `.ai/repo/adrs/**`, and the rules, `.ai/repo/rules/**`. Both are published
  as pages of the site and read in the handbook's reading room, so a drawing typed into one
  is a drawing on two surfaces;
- `handbook/**`, the chapters and the page they are assembled into;
- the markdown `majordomus ui` renders: the Rust sources under `apps/majordomus-cli/src/ui/**`,
  whose doc comments rustdoc publishes and whose strings the screens draw, and the scripts
  under `share/ui/**`.

`site/content/**` is a projection of `docs/` and `site/content-src/` and the generator
overwrites it, so a finding reported there would name a file its author cannot fix.

And in each of them, both forms a block is written in — a ```fenced block and an HTML `<pre>`/`<code>` block. The second is not a technicality: the
most-published document in this repository is a template, and for the rule's first weeks a
hand-drawn control loop sat in one, in HTML, where a gate reading fences only could not see
it at any scope.

**An HTML block declares its language the way HTML does**, in `class` or `data-lang`:
`class="console"` is exactly as exempt as a ```console fence, `language-bash` and
`data-lang="mermaid"` are read the same way, and a `<pre>` wearing only layout classes
declares nothing and is judged on its contents.

**Four things made of the same characters are not diagrams, or are not published, and are
exempt by declaration:**

- **literal terminal output** — what a command actually printed. Fence it `console`, `bash`,
  `sh` or `shell-session`. Redrawing a terminal as a graph would be a lie about what the
  terminal showed, and this repository shows real output rather than mock-ups;
- **a file listing** — `├── lib/` says where files are, not how they relate, and a reader
  compares it against their own `ls`. A tree's `# …` annotations are prose, so an arrow
  inside one is a sentence, not an edge. A listing keeps every glyph in its indentation,
  before an entry's name; `executor ──┬── MCP` connects two things after a name, and a block
  that does that is a drawing however tree-like its left margin looks;
- **quoted file content** — a block showing what a generated header looks like contains
  `<!-- … -->`, and an HTML comment is not an arrow;
- **the campaign packs** — `campaigns/**` holds operator prompt packs kept byte for byte as
  provenance and recorded in `campaigns/MANIFEST.sha256`. Nothing there is published or
  loaded, and rewriting a brief would falsify the record of what was asked.

**Every diagram is the interactive viewer, and a node is named by what it is.** On the site a
mermaid block reaches the one viewer of ADR 0152 (`site/diagrams.js`), and the build
(`scripts/lib/diagrams.mjs`) links every node whose id or label is the identity of an object
the site has a page for: a rule id, `ADR 0152`, an issue, a capability such as
`executions.get`, a command such as `majordomus doctor`, a document path. So a node that is
such an object carries its identity in its label, and is clickable without anybody writing
an `href`. The handbook draws the same blocks with its own Mermaid, in the page's colours,
and again when the theme changes; in a handbook chapter the block is a
`<pre class="mermaid-src" data-lang="mermaid">`.

**Mermaid is a renderer, not a second source.** Where the relationship already exists as data
— the outcomes a workflow declares, the surfaces a capability is exposed on, the rules a
doctrine dispatches — the diagram is generated from that data and never typed beside it. A
mermaid block written by hand is for the explanatory relationship that no registry holds, and
even then it is written **once**, in the document that states it, and not repeated in ASCII
next to it for the terminal.

# Failure behaviour

`majordomus diagram check`, registered as the `diagram-check` gate, exits 10 on any hand-drawn
diagram in the published trees and names each with its document, line and first line of
content. It exits 12 when the trees could not be read. There is no baseline: the last drawing
typed as text was converted on 2026-10-17.

# Verification

```sh
majordomus diagram check                 # the gate; --format json for a machine
```

The unit tests of `apps/majordomus-cli/src/diagram/drawn.rs` build the blocks the gate must
tell apart: box art, a flow, a plus-box, a drawing whose arrows only point down and one whose
margin looks like a listing are found as a fence, as HTML, in a doc comment and in a string. A
mermaid block, a `console` transcript, a listing whose annotation holds an arrow, a quoted
comment and the markup of a drawing inside a fence are not. A property test reads any mixture
of those pieces. `apps/majordomus-cli/tests/diagram_check.rs` runs the command on a planted
drawing and on this repository.

# History

Version 1 covered `docs/**`, `site/content-src/**` and `site/templates/**`. Box art survived
outside them, in a decision (ADR 0033), the handbook and a UI module. Inside them, a drawing
whose only arrows were `▼` and `↓` passed as a file listing. Version 2 (ADR 0166, decision 6)
adds the decisions, the rules, the handbook and the markdown `majordomus ui` renders. It reads
`▼ ▲ ↓ ↑ ← ◄ ►` as arrows, and it accepts a block as a listing only when the glyphs stay in
the indentation.
