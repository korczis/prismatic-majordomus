+++
title = "A document a surface shows is drawn as a document, by one renderer, one diagram viewer and one highlighter"
description = "A document a surface shows is drawn as a document, by one renderer, one diagram viewer and one highlighter"
weight = 69
[extra]
kind = "rule"
slug = "project-a-document-is-drawn-as-a-document-1"
identity = "project.a-document-is-drawn-as-a-document@1"
status = "active"
source = ".ai/repo/rules/project/a-document-is-drawn-as-a-document.v1.md"
+++
{% raw %}

## Rationale

Until this rule the site drew the repository's documents and the executable did not: `/ui/docs`
listed them, and the Cockpit showed one as the text of its file, diagrams included. A reader of
a decision saw its Mermaid source where the published page draws the decision.

One renderer also decides once what a document may do to a page. A document is repository
content: its HTML is shown as text, a link leads only to `http`, `https`, `mailto`, a fragment
or a document this surface can show, and nothing it holds can run.

## Failure behaviour

- A crate test fails when a file other than `src/web/markdown.rs` uses the Markdown parser or
  writes a diagram element of its own.
- `scripts/ci/highlighter-check` fails when a surface loads, calls or styles a second
  highlighter.
- The case opens a document in the UI and in the Cockpit at phone and desktop width and fails
  when it is not drawn, its diagram has no viewer, a link is dead or its markup is live.

## Verification

```sh
scripts/ci/highlighter-check
bash test/run.sh 5395_a_document_is_drawn_as_a_document
```
{% endraw %}
