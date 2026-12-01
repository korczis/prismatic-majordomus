+++
title = "The mesh is drawn once, and shown where a session starts"
description = "The mesh is drawn once, and shown where a session starts"
weight = 174
[extra]
kind = "rule"
slug = "project-the-mesh-is-drawn-once-1"
identity = "project.the-mesh-is-drawn-once@1"
status = "active"
source = ".ai/repo/rules/project/the-mesh-is-drawn-once.v1.md"
+++
{% raw %}

## Rationale

On 2026-12-01 the owner asked a session to join the mesh and draw it as text, read the
drawing, and asked for it on entry and on every surface (I4938). Before that the mesh was told
as JSON of 50 to 170 kB for five machines and 96 runtimes, as a list, or as a force graph in a
browser, and the two surfaces every worker reads first — the banner on `cd` and the briefing a
provider's session starts with — said whether the mesh was active and nothing about who was on
it. A picture drawn in several places drifts into several pictures; one drawn in one place is
one mesh whichever surface shows it.

## Required behaviour

- The drawing is `mesh::graph::draw(tree, summary, style)`, a pure function of `mesh.peers`'
  tree and `mesh.state`'s summary. `mesh.graph` is its one capability; the CLI, MCP and HTTP
  are its projections, and the banner, the briefing and `/ui/mesh` ask it.
- `env enter` asks for the compact form only when the services probe found the shared server
  answering, within `environment::MESH_BUDGET`, and draws it under the box (the header line
  alone in the short form). `.envrc` gains no line for it: the snapshot carries it
  (`project.envrc-is-an-adapter`). The drawing is the server's working state and is no part of
  the snapshot document, its digest or its cache.
- The briefing asks `majordomus mesh graph --compact` once, after the server is ensured, and
  prints nothing when the executable, the server or the mesh does not answer.
- A peer's text is data: control characters become spaces, every line is cut to the width, and
  the ASCII form replaces anything outside ASCII. The banner sanitises the server's lines again,
  because a server of another version drew them.
- What the drawing could not count is not drawn as a zero: without a summary it says nothing
  about the fold, and with cooperation inactive it says so and why.

## Failure behaviour

A drawing wider than asked, an ASCII drawing with a non-ASCII character, an escape sequence in
any form, a fold invented without a summary, or a banner or screen that draws the mesh by other
means fails the unit tests in `apps/majordomus-cli/src/mesh/graph.rs`,
`apps/majordomus-cli/src/environment/render.rs` and `apps/majordomus-cli/src/ui/mesh.rs`.
{% endraw %}
