<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `diagram` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.6.0 -->
# Module `diagram` — Diagrams are drawn

A relationship in a published document is a mermaid block, which a page draws, links and themes, and never box art or arrows typed as text.

Stability: behaviorally_verified. Capabilities: 1.

## `diagram.check` — Refuse a diagram typed as text

Every Markdown fence and every HTML pre or multi-line code block of the published trees (the documents, the site's pages and templates, the decisions, the rules, the handbook, and the Markdown the UI renders from its sources) that draws a relationship in box art or arrows, each with its document, line, language and first line of content. A mermaid block, literal output fenced as what it is (console, bash, json and the like, or an HTML class or data-lang that says so), a file listing with its annotations, and a quoted HTML comment are not drawings. Reads the files git would commit; no build and no network.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_diagram_check` |
| HTTP | `GET /api/v1/diagram/check` |
| CLI | `majordomus diagram check` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::diagram |
| tags | diagrams, documentation, governance |

Input: none.

Output: `DrawnReport`.

