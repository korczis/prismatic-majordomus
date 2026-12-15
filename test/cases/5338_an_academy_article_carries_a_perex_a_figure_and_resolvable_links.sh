# majordomus-covers: script:scripts/site-check
# An article of the academy owes, beyond an ordinary article's bilingual counterparts and
# reciprocal related links (check 21, case 3389), a perex or an abstract, a figure its template
# can draw (a mermaid fence or an ECharts data-chart table), at least one cross-link to another
# academy page that resolves to a file this tree holds, a bilingual counterpart declared in
# [extra.translations], and a link to a live Majordomus backend surface (the MCP/API docs,
# /openapi.json, or the /ui or /cockpit the publication carries). Check 24 of scripts/site-check
# reads these from site/content-src, so it needs no build; `--academy <content-dir>` runs it
# alone. This case holds it to fixtures for each failure and then to the real tree (I5188).
#
# What is proved, against a fixture of two complete academy pages that cross-link each other: a
# complete academy passes, counting its articles; an index that declares no language is not an
# article and is not counted; and each of these is refused, naming the file — a page with no
# perex or abstract, a page with no figure, a cross-link to an academy page that is at no such
# route, a page that names no academy cross-link at all, a page that declares no bilingual
# counterpart, and a page that links no live backend surface. Then the real tree passes.
. "$ROOT/test/lib.sh"
CHECK="$ROOT/scripts/site-check"

# acad_good DIR: two complete academy articles that cross-link each other, one with a mermaid
# figure and one with a data-chart figure, each declaring a counterpart and linking a backend
# surface, plus an index that declares no language.
acad_good() {
  rm -rf "$1"; mkdir -p "$1/academy/glossary"
  printf '+++\ntitle = "Glossary"\ntemplate = "academy-index.html"\n+++\nAn index, no language.\n' > "$1/academy/glossary/_index.md"
  cat > "$1/academy/glossary/one.md" <<'MD'
+++
title = "One"
template = "page.html"
[extra]
lang = "en"
[extra.translations]
cs = "academy/glossary/jedna/"
+++
## Perex

A complete academy article with a mermaid figure and a cross-link.

```mermaid
flowchart LR
  a --> b
```

See [two](@/academy/glossary/two.md), and open [the OpenAPI document](/openapi.json).
MD
  cat > "$1/academy/glossary/two.md" <<'MD'
+++
title = "Two"
template = "page.html"
[extra]
lang = "en"
[extra.translations]
cs = "academy/glossary/dve/"
+++
## Perex

A complete academy article with an ECharts data-chart figure and a cross-link.

<figure data-chart="line"><table><thead><tr><th>x</th><th data-series="s">s</th></tr></thead><tbody><tr><td>a</td><td data-value="1">1</td></tr></tbody></table></figure>

See [one](@/academy/glossary/one.md), and read [the MCP surface](@/docs/mcp.md).
MD
}
run() { expect_exit "$1" "$CHECK" --academy "$PWD/$2"; }

# ---------------------------------------------------------------- a complete academy passes
acad_good fx
run 0 fx
expect_grep '^OK   academy .*every academy article \(2\)'
expect_no_grep 'FAIL'

# ---------------------------------------------------------------- no perex or abstract
acad_good fx
cat > fx/academy/glossary/one.md <<'MD'
+++
title = "One"
template = "page.html"
[extra]
lang = "en"
[extra.translations]
cs = "academy/glossary/jedna/"
+++
No heading of its own, so no perex.

```mermaid
flowchart LR
  a --> b
```

See [two](@/academy/glossary/two.md), and open [the OpenAPI document](/openapi.json).
MD
run 10 fx
expect_grep 'FAIL academy .*one\.md carries no perex or abstract'

# ---------------------------------------------------------------- no figure
acad_good fx
cat > fx/academy/glossary/one.md <<'MD'
+++
title = "One"
template = "page.html"
[extra]
lang = "en"
[extra.translations]
cs = "academy/glossary/jedna/"
+++
## Perex

Prose only, no figure its template can draw.

See [two](@/academy/glossary/two.md), and open [the OpenAPI document](/openapi.json).
MD
run 10 fx
expect_grep 'FAIL academy .*one\.md renders no diagram container'

# ---------------------------------------------------------------- a cross-link to no page
acad_good fx
cat > fx/academy/glossary/one.md <<'MD'
+++
title = "One"
template = "page.html"
[extra]
lang = "en"
[extra.translations]
cs = "academy/glossary/jedna/"
+++
## Perex

A figure, but a link to a page that is at no such route.

```mermaid
flowchart LR
  a --> b
```

See [nowhere](@/academy/glossary/nowhere.md), and open [the OpenAPI document](/openapi.json).
MD
run 10 fx
expect_grep 'FAIL academy .*one\.md links @/academy/glossary/nowhere\.md, and no page is at'

# ---------------------------------------------------------------- no academy cross-link at all
acad_good fx
cat > fx/academy/glossary/one.md <<'MD'
+++
title = "One"
template = "page.html"
[extra]
lang = "en"
[extra.translations]
cs = "academy/glossary/jedna/"
+++
## Perex

A perex and a figure, but no academy cross-link.

```mermaid
flowchart LR
  a --> b
```

Open [the OpenAPI document](/openapi.json).
MD
run 10 fx
expect_grep 'FAIL academy .*one\.md names no academy cross-link'

# ---------------------------------------------------------------- no bilingual counterpart
acad_good fx
cat > fx/academy/glossary/one.md <<'MD'
+++
title = "One"
template = "page.html"
[extra]
lang = "en"
+++
## Perex

A perex, a figure and a cross-link, but no counterpart in another language.

```mermaid
flowchart LR
  a --> b
```

See [two](@/academy/glossary/two.md), and open [the OpenAPI document](/openapi.json).
MD
run 10 fx
expect_grep 'FAIL academy .*one\.md declares no bilingual counterpart'

# ---------------------------------------------------------------- no live backend link
acad_good fx
cat > fx/academy/glossary/one.md <<'MD'
+++
title = "One"
template = "page.html"
[extra]
lang = "en"
[extra.translations]
cs = "academy/glossary/jedna/"
+++
## Perex

A perex, a figure, a cross-link and a counterpart, but nothing that opens the running product.

```mermaid
flowchart LR
  a --> b
```

See [two](@/academy/glossary/two.md).
MD
run 10 fx
expect_grep 'FAIL academy .*one\.md links no live backend surface'

# ---------------------------------------------------------------- a Cytoscape figure is a figure too
# A page whose only figure is a `data-academy-graph` Cytoscape+ELK graph (ADR 0257) — no mermaid
# fence, no data-chart table — satisfies the diagram-container requirement, so the academy's
# layered concept maps count as the diagrams they are.
acad_good fx
cat > fx/academy/glossary/one.md <<'MD'
+++
title = "One"
template = "page.html"
[extra]
lang = "en"
[extra.translations]
cs = "academy/glossary/jedna/"
+++
## Perex

A complete academy article whose only figure is a Cytoscape+ELK layered graph.

<figure id="g" data-academy-graph="concept"><div data-academy-graph-canvas></div></figure>

See [two](@/academy/glossary/two.md), and open [the OpenAPI document](/openapi.json).
MD
run 0 fx
expect_grep '^OK   academy .*every academy article \(2\)'
expect_no_grep 'FAIL'

# ---------------------------------------------------------------- the real tree
expect_exit 0 "$CHECK" --academy "$ROOT/site/content-src"
expect_grep '^OK   academy .*every academy article'
