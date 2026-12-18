---
id: project.a-graph-is-drawn-by-the-one-library
version: 1
kind: rule
title: Every graph of nodes and edges, a flowchart included, is drawn by the one graph component
description: A network, a dependency graph or a flowchart on any surface of this repository is data drawn by one component, Cytoscape.js at positions ELK computed. No second graph library is installed, no file outside the component constructs a graph, the exceptions that predate the rule are counted in one declaration that can only shrink, and every published flowchart is source the component can read whole.
statement: Draw a graph of nodes and edges by giving its data to the graph component (share/ui/graph, laid out by ELK); construct Cytoscape.js, ELK, Mermaid, an ECharts graph series or any other graph library nowhere else, and install no other. A flowchart in a document stays a mermaid block, which is its source. Charts of numbers stay on ECharts.
status: active
class: blocking
depends_on: [project.a-diagram-is-drawn-not-typed@2, project.derived-once@1]
tags: [visualisation, web, accessibility, design]

x-majordomus:
  tests: [test/cases/5375_a_graph_is_drawn_by_the_one_library.sh]
---

# Rationale

The owner, on 2026-12-18, about the flowchart of
<https://korczis.github.io/grand-finale/pravidla/vedome-potvrzeni/> (translated from Czech):
"could you please use the same library as here for flowcharts and charts in general, and enforce
it through a rule or policy in `.ai/`? And port the existing graphs?" On that day this
repository drew graphs with four libraries: Cytoscape.js, set up separately in four files,
Mermaid, an ECharts graph series and three.js. Each had its own colours, gestures and keyboard,
so a reader learned a new one from page to page, and a fix to one reached none of the others.

# Required behaviour

1. **One component.** A graph is `{ nodes, edges }` handed to the component whose paths
   `.ai/repo/graph-library.json` declares. ELK places the nodes and routes the edges; Cytoscape.js
   draws them at those positions. ELK is called directly: the `cytoscape-elk` adapter loses the
   ports and bend points.
2. **A flowchart's source is its mermaid block.** It stays in the one document that states the
   relationship, where a forge draws it too. `scripts/lib/flowchart.mjs` reads it into nodes,
   edges and groups, and refuses a statement it cannot read rather than leave an edge out.
3. **Charts are not graphs.** A line, a bar, a treemap or a sankey stays on ECharts, through its
   own one layer.
4. **An exception is counted, explained and ends.** A drawing that predates the rule is listed in
   `.ai/repo/graph-library.json` with its file, engine, count, reason and the issue that ends it.
   The list only shrinks: a change that removes a drawing lowers its count in the same change.

# Failure behaviour

The `graph-library` gate (`node scripts/lib/graph-library.mjs`) exits 10 and names the file and
line of each graph drawn outside the component, each exception that counts more than is there,
each refused package in `package.json`, and each flowchart statement that cannot be read. It
judges where a library draws, not how the drawing looks: whether a graph fits a phone and answers
to a finger is the interaction probe's to decide.

# Verification

Case 5375 runs the gate over trees that must pass and trees that must be refused, and over this
repository.
