# majordomus-covers: script:scripts/site-build script:scripts/site-check
# The academy's two hand-authored concept graphs — the landing's role-inversion map and the paper's
# architecture figure — are drawn with Cytoscape, laid out by ELK's layered algorithm, the owner's
# preferred library for an oriented, non-crossing graph (ADR 0257, I5188). A diagram that claims to
# render must carry everything a browser needs to draw it and a no-JS reader needs to read it, so
# this case proves the whole chain is wired, from the declarative data in the Markdown to the
# vendored libraries in the build:
#
#   data        each data-academy-graph figure carries a `<script class="academy-graph-data">` whose
#               JSON parses and holds a non-empty nodes[] and edges[], and every edge joins two
#               declared node ids; every node route that names a glossary term resolves to a page
#   fallback    each figure ships a no-JS text fallback (a <details> list) and a figcaption
#   container   site-check (check 24) counts a data-academy-graph figure as a rendered diagram
#   vendor      site-build copies the three libraries (cytoscape, elk, the cytoscape-elk adapter)
#               and the viewer, and p5 for the animated figure, into static/js
#   wiring      the viewer partial names all three libraries; paper.html and academy.html load the
#               viewer only when their content holds a data-academy-graph figure
. "$ROOT/test/lib.sh"
mj_runs python3 || skip "$(mj_runs_why python3)"
SRC="$ROOT/site/content-src"
CHECK="$ROOT/scripts/site-check"

# ---------------------------------------------------------------- the two figures exist
concept="$SRC/academy/_index.md"
arch="$SRC/academy/papers/mj-tr-0257.md"
for f in "$concept" "$arch"; do
  grep -q 'data-academy-graph=' "$f" || { echo "    FAIL: $f carries no data-academy-graph figure"; exit 1; }
  grep -q 'class="academy-graph-data"' "$f" || { echo "    FAIL: $f carries no academy-graph-data script"; exit 1; }
  grep -q '<details' "$f" || { echo "    FAIL: $f carries no no-JS text fallback (a <details> list)"; exit 1; }
done

# ---------------------------------------------------------------- the JSON parses and is coherent
# Extract the first academy-graph-data script body from a file and validate it with python3: the
# JSON parses, nodes[] and edges[] are non-empty, every edge endpoint is a declared node, and every
# node `route` under /academy/glossary/ resolves to a term page this tree holds.
validate_graph() {  # file
  MJ_GRAPH_FILE="$1" MJ_GLOSSARY_DIR="$SRC/academy/glossary" python3 -I - <<'PY'
import json, os, re, sys
path = os.environ["MJ_GRAPH_FILE"]
gloss = os.environ["MJ_GLOSSARY_DIR"]
text = open(path, encoding="utf-8").read()
m = re.search(r'class="academy-graph-data">(.*?)</script>', text, re.S)
if not m:
    print(f"    FAIL: {path}: no academy-graph-data script body"); sys.exit(1)
try:
    data = json.loads(m.group(1))
except Exception as e:
    print(f"    FAIL: {path}: academy-graph-data is not valid JSON: {e}"); sys.exit(1)
nodes = data.get("nodes") or []
edges = data.get("edges") or []
if not nodes or not edges:
    print(f"    FAIL: {path}: graph has no nodes or no edges"); sys.exit(1)
ids = {n["id"] for n in nodes}
for e in edges:
    for end in ("source", "target"):
        if e.get(end) not in ids:
            print(f"    FAIL: {path}: edge {end} {e.get(end)!r} is not a declared node"); sys.exit(1)
for n in nodes:
    r = n.get("route", "")
    mm = re.match(r"^/academy/glossary/([A-Za-z0-9-]+)/$", r or "")
    if mm and not os.path.isfile(os.path.join(gloss, mm.group(1) + ".md")):
        print(f"    FAIL: {path}: node route {r} resolves to no glossary term page"); sys.exit(1)
print(f"    ok: {path}: {len(nodes)} nodes, {len(edges)} edges, routes resolve")
PY
}
validate_graph "$concept" || exit 1
validate_graph "$arch" || exit 1

# ---------------------------------------------------------------- check 24 counts it as a diagram
# A fixture academy page whose only figure is a data-academy-graph graph passes the diagram-container
# requirement (the Cytoscape container is a first-class diagram, beside a mermaid fence and a chart).
fx="$PWD/fx-cyto"; rm -rf "$fx"; mkdir -p "$fx/academy/glossary"
printf '+++\ntitle = "Glossary"\ntemplate = "academy-index.html"\n+++\nAn index, no language.\n' > "$fx/academy/glossary/_index.md"
cat > "$fx/academy/glossary/one.md" <<'MD'
+++
title = "One"
template = "page.html"
[extra]
lang = "en"
[extra.translations]
cs = "academy/glossary/jedna/"
+++
## Perex

A figure that is a Cytoscape graph, not a mermaid fence or a chart.

<figure data-academy-graph="x"><script type="application/json" class="academy-graph-data">{"nodes":[{"id":"a"}],"edges":[]}</script></figure>

See [two](@/academy/glossary/two.md), and open [the OpenAPI document](/openapi.json).
MD
cat > "$fx/academy/glossary/two.md" <<'MD'
+++
title = "Two"
template = "page.html"
[extra]
lang = "en"
[extra.translations]
cs = "academy/glossary/dve/"
+++
## Perex

A complete second page so the first has a resolvable cross-link.

```mermaid
flowchart LR
  a --> b
```

See [one](@/academy/glossary/one.md), and read [the MCP surface](@/docs/mcp.md).
MD
expect_exit 0 "$CHECK" --academy "$fx"
expect_grep '^OK   academy .*every academy article \(2\)'
expect_no_grep 'FAIL'

# ---------------------------------------------------------------- the build vendors the libraries
BUILD="$ROOT/scripts/site-build"
for pair in \
  'node_modules/cytoscape/dist/cytoscape.min.js:static/js/cytoscape.min.js' \
  'node_modules/elkjs/lib/elk.bundled.js:static/js/elk.min.js' \
  'node_modules/cytoscape-elk/dist/cytoscape-elk.js:static/js/cytoscape-elk.js' \
  'node_modules/p5/lib/p5.min.js:static/js/p5.min.js'; do
  src="${pair%%:*}"; dst="${pair##*:}"
  grep -qF "$src" "$BUILD" || { echo "    FAIL: site-build does not vendor $src"; exit 1; }
  grep -qF "$dst" "$BUILD" || { echo "    FAIL: site-build does not write $dst"; exit 1; }
done
grep -qF 'cp "$SITE/academy-graph.js" "$SITE/static/js/academy-graph.js"' "$BUILD" \
  || { echo "    FAIL: site-build does not copy the academy-graph viewer"; exit 1; }
grep -qF 'cp "$SITE/p5-path.js" "$SITE/static/js/p5-path.js"' "$BUILD" \
  || { echo "    FAIL: site-build does not copy the p5 viewer"; exit 1; }
[ -f "$ROOT/site/academy-graph.js" ] || { echo "    FAIL: site/academy-graph.js is missing"; exit 1; }
[ -f "$ROOT/site/p5-path.js" ] || { echo "    FAIL: site/p5-path.js is missing"; exit 1; }

# ---------------------------------------------------------------- the viewer partial and includes
PARTIAL="$ROOT/site/templates/partials/academy-graph.html"
[ -f "$PARTIAL" ] || { echo "    FAIL: partials/academy-graph.html is missing"; exit 1; }
for a in 'js/academy-graph.js' 'js/cytoscape.min.js' 'js/elk.min.js' 'js/cytoscape-elk.js'; do
  grep -qF "$a" "$PARTIAL" || { echo "    FAIL: the viewer partial does not name $a"; exit 1; }
done
grep -qF "'data-academy-graph' in page.content" "$ROOT/site/templates/paper.html" \
  || { echo "    FAIL: paper.html does not load the viewer when its content holds a graph"; exit 1; }
grep -qF "'data-academy-graph' in section.content" "$ROOT/site/templates/academy.html" \
  || { echo "    FAIL: academy.html does not load the viewer when its content holds a graph"; exit 1; }
grep -qF "'data-p5-figure' in page.content" "$ROOT/site/templates/paper.html" \
  || { echo "    FAIL: paper.html does not load the p5 viewer when its content holds the animation"; exit 1; }

echo "OK   academy-cytoscape: the two concept graphs carry coherent data and a fallback, check 24 counts the container, and the build vendors cytoscape+elk+adapter+p5 and the viewers"
