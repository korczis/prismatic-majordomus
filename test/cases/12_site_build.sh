# majordomus-exclusive: builds the site into site/public of this checkout and runs site-check over it
# The built site (when zola is present): routes, sections, derived content, prefix, mermaid, and site-check.
. "$ROOT/test/lib.sh"
mj_zola_ready "$ROOT" || skip "$(mj_zola_why "$ROOT")"
command -v jq >/dev/null || skip "jq absent"
[ -d "$ROOT/node_modules/tailwindcss" ] || skip "node_modules absent"
# Built from the data as committed, as the Pages workflow builds it (scripts/pages build passes
# --no-data; the data itself is generate-site-data --check's and cases 10 and 11's). A full
# build regenerated it, and on master that rewrote delivery.json: a landing's merge commit names
# an issue the committed file, observed at the commit before, does not hold as merged. The tree
# went dirty, build.json said so, site-check read every source link as `master`'s and failed 374
# times, and this case kept master red after every landing from 2026-12-12 to 12-17 (I5274).
expect_exit 0 "$ROOT/scripts/site-build" --no-data
P="$ROOT/site/public"
for r in "" why why/two-agents-one-bug features features/matrix getting-started limitations roadmap profiles profiles/debugging policy guarantees guarantees/guaranteed guarantees/init-refuses supervises supervises/finish commands commands/doctor architecture docs docs/cli docs/design render-test; do [ -f "$P/$r/index.html" ] || { echo "    missing route /$r/"; exit 1; }; done
# homepage sections come from data, not templates: every chapter is a feature that declares
# itself featured, and the marks beside it are the ones the model derived
PD="$ROOT/site/data/registry/product.json"
for id in $(jq -r '.features[] | select(.featured and .status != "draft") | .id' "$PD"); do
  expect_grep "/features/$id/" "$P/index.html"
  [ -f "$P/features/$id/index.html" ] || { echo "    featured feature $id has no page"; exit 1; }
done
# every public feature has its page, and the section lists it
for id in $(jq -r '.features[] | select(.status != "draft") | .id' "$PD"); do
  [ -f "$P/features/$id/index.html" ] || { echo "    feature $id has no page"; exit 1; }
  expect_grep "/features/$id/" "$P/features/index.html"
done
# the matrix shows exactly the marks the model derived, on the homepage and on its own page
# the matrix says what is proven, not only where a feature is reachable: one column with its
# denominator, derived from the claims each feature names and the test each claim settles on
# Two defined columns (slice E): what is declared with a test, and what a recorded run supports;
# the ambiguous "proven" header is gone, and each column is defined in the page's legend.
expect_grep '>declared [+] test<' "$P/features/matrix/index.html"
# the second column is the committed ledger's verdict and says so (I4317)
expect_grep '>supported in the ledger<' "$P/features/matrix/index.html"
expect_grep 'id="declared-with-test"' "$P/features/matrix/index.html"
expect_grep 'id="supported-by-a-run"' "$P/features/matrix/index.html"
pr="$(jq -r '[.matrix.rows[] | select(.proven != null)] | length' "$PD")"
[ "$pr" -gt 0 ] || { echo "    no matrix row carries a proven count; the column would render nothing"; exit 1; }
# and a feature page names the case that settles each claim it guarantees, rather than only
# linking the claim: the evidence is one read away, not three
tf="$(jq -r '[.features[] | select(.claim_refs != null) | .claim_refs[] | select(.test != null)][0].test' "$PD")"
[ "$tf" != null ] && [ -n "$tf" ]   || { echo "    no claim in the product data carries the test that settles it"; exit 1; }
fid="$(jq -r --arg t "$tf" '[.features[] | select([.claim_refs[]?.test] | index($t))][0].id' "$PD")"
expect_grep "$(printf '%s' "$tf" | sed 's/[.[\*^$]/\\&/g')" "$P/features/$fid/index.html"

want="$(jq '[.matrix.rows[] | select(.status != "draft") | .exposed | length] | add' "$PD")"
got="$(grep -o '✓' "$P/features/matrix/index.html" | wc -l | tr -d ' ')"
[ "$want" = "$got" ] || { echo "    /features/matrix/ shows $got marks, the model derived $want"; exit 1; }
# the hero's positioning words are marketing.toml's, and the h1 is its title
# The title is followed by the hero's subtitle, rendered inside the same h1 as a <span>, so
# the title ends at `</h1>` or at that span. It was asserted as `...title</h1>` alone, which
# the template has not produced since the subtitle was added — the case aborted here on
# every run and no assertion below this line executed. The title is escaped as a literal:
# it ends in `.`, which in ERE matches any character.
hero_title="$(sed -n 's/^title = "\(.*\)"$/\1/p' "$ROOT/site/data/marketing.toml" | head -1 | sed 's/[][\.*^$+?(){}|/]/\\&/g')"
expect_grep "<h1[^>]*>${hero_title}(</h1>|<span)" "$P/index.html"
expect_grep 'id="install"' "$P/index.html"
expect_grep 'id="map"' "$P/index.html"
# the homepage's map is the product's domains (ADR 0104): drawn from product.json, one
# disclosure per shown domain, each linking its page
n_dom="$(jq '[.domains[] | select(.status == "stable" and (.features | length) > 0)] | length' "$ROOT/site/data/registry/product.json")"
[ "$(grep -o 'data-domain="[a-z-]*"' "$P/index.html" | wc -l | tr -d ' ')" = "$n_dom" ] \
  || { echo "    the homepage map does not draw the $n_dom domain(s) the product model shows"; exit 1; }
# the routes that moved answer with a redirect rather than a 404
for from in $(awk '/^from *= *"/ { f=$0; sub(/^from *= *"/,"",f); sub(/".*$/,"",f); print f }' "$ROOT/site/data/nav.toml"); do
  [ -f "$P${from}index.html" ] || { echo "    the moved route $from has no redirect"; exit 1; }
  expect_grep 'Redirect' "$P${from}index.html"
done
expect_grep "v$(jq -r .version "$ROOT/site/data/generated/project.json")" "$P/index.html"
for p in $(jq -r '.profiles[].slug' "$ROOT/site/data/generated/profiles.json"); do expect_grep "$p" "$P/profiles/index.html"; done
expect_grep "$(jq -r '.principles[0]' "$ROOT/site/data/generated/lifecycle.json" | cut -d' ' -f1-3)" "$P/supervises/index.html"
# the derived product graph lives on /features/, and the list under it is the same graph
# without a script: the page is readable with Cytoscape blocked. The homepage carries no
# graph runtime; its map is the domains, as disclosures.
expect_grep 'data-graph="product-data"' "$P/features/index.html"
expect_grep 'js/graph.js' "$P/features/index.html"
expect_grep 'data-graph-fallback' "$P/features/index.html"
expect_no_grep 'js/graph.js' "$P/index.html"
expect_grep 'class="mermaid' "$P/getting-started/index.html"; expect_grep 'js/mermaid.min.js' "$P/getting-started/index.html"
expect_grep 'stateDiagram-v2' "$P/getting-started/index.html"
# docs pages: typography container, syntax classes, anchors, wrapped tables, footnote, callout, fenced mermaid
# the typography container is on a rendered document; /docs/cli/ is the generated command
# tree, and the shell CLI's own prose lives at its own slug (doc_slug, CLI_SPEC_SLUG)
expect_grep 'class="format' "$P/docs/cli-specification/index.html"
# Zola/giallo class-based highlighting with the one generated theme (ADR 0166 §7): the frame,
# and tokens whose class names a kind, coloured by share/design/code.css inside app.css
expect_grep 'class="giallo z-code"' "$P/render-test/index.html"
expect_grep 'class="z-[0-9]' "$P/render-test/index.html"
expect_grep 'id="second-level-heading"' "$P/render-test/index.html"
expect_grep 'overflow-x-auto' "$P/render-test/index.html"
expect_grep 'role="note"' "$P/render-test/index.html"
expect_grep 'footnote' "$P/render-test/index.html"
# The class, not the whole tag: the build's conformance pass puts every scrolling element
# in the tab order, so this `pre` carries a `tabindex` the diagram does not choose. The
# bracket keeps it from matching a class that merely starts with the word.
expect_grep '<pre class="mermaid"[ >]' "$P/render-test/index.html"
# navigation: five groups, dropdown menus present with Flowbite hooks; render-test is noindex
# a dropdown per navigation group that has items; the count comes from the data, not from
# a number written here, so adding a group to site/data/nav.toml does not break this case
want_dropdowns=$(awk '/^\[\[groups\]\]/{g++} /^items *=/{i++} END{print i+0}' "$ROOT/site/data/nav.toml")
[ "$(grep -o 'data-dropdown-toggle="nav-menu-' "$P/index.html" | wc -l | tr -d ' ')" = "$want_dropdowns" ]
expect_grep '<meta name="robots" content="noindex">' "$P/render-test/index.html"
expect_no_grep '<meta name="robots" content="noindex">' "$P/index.html"
# homepage: one primary CTA in the final block, and the boundary statement marketing.toml holds
expect_grep "$(sed -n 's/^boundary = "\(.\{0,60\}\).*$/\1/p' "$ROOT/site/data/marketing.toml" | head -1)" "$P/index.html"
expect_grep "$(sed -n 's/^next = "\(.*\)"$/\1/p' "$ROOT/site/data/marketing.toml" | head -1)" "$P/index.html"
# every homepage tile is a link to a page that exists
for href in $(grep -oE 'href="[^"]*/(features|profiles|guarantees|commands|why|doctrines)/[a-z0-9_-]+/"' "$P/index.html" | sed -E 's#^href="##; s#^https?://[^/]+##; s#^/##; s#"$##' | LC_ALL=C sort -u); do [ -f "$P/$href/index.html" ] || { echo "    homepage tile links to missing $href"; exit 1; }; done
expect_grep 'href="[^"]*/features/"' "$P/index.html"
[ "$(grep -oE 'href="[^"]*/supervises/[a-z]+/"' "$P/supervises/index.html" | LC_ALL=C sort -u | wc -l | tr -d ' ')" = "$(jq '.does | length' "$ROOT/site/data/generated/readme.json")" ]
# The recognition grid is the moments that declare themselves featured, counted from the
# catalogue the executable derives. It used to be counted from site/content-src/why/*.md,
# which stopped existing when a moment became an object of the layer (ADR 0018): the glob
# then matched nothing, the count was one, and a bare comparison under `set -e` failed with
# no message. The count must also be non-zero, or the comparison passes by both sides being
# empty — a check that cannot fail is worse than the one it replaced.
n_why="$(jq '[.moments[] | select(.status == "stable" and .featured)] | length' "$ROOT/site/data/registry/why.json")"
[ "$n_why" -gt 0 ] || { echo "    the catalogue features no stable moment; the homepage would link none"; exit 1; }
n_linked="$(grep -oE 'href="[^"]*/why/[a-z-]+/"' "$P/index.html" | LC_ALL=C sort -u | wc -l | tr -d ' ')"
[ "$n_linked" = "$n_why" ] || { echo "    the homepage links $n_linked why moment(s); $n_why declare themselves featured"; exit 1; }
# The rule list is asserted where it lives. It used to be on the homepage, and 75729f35c moved
# it: the homepage now tells the product's story in a declared order and sends a reader to the
# section with one link, while /doctrines/ carries the list itself. The assertion stayed on the
# homepage, so it failed on the first rule it reached (adr-integrity) and read as "one link is
# missing" when the truth was that the page names no rule at all — a stale expectation dressed
# as a regression. What the site owes is unchanged and is asserted here: the homepage reaches
# the section, and every rule the site publishes is linked from it and has a page.
expect_grep 'href="[^"]*/doctrines/"' "$P/index.html"
DOCPAGE="$P/doctrines/index.html"
[ -f "$DOCPAGE" ] || { echo "    the site has no /doctrines/ page to carry the rule list"; exit 1; }
n_ruled=0
for r in $(jq -r '.rules[].id' "$ROOT/site/data/registry/product.json"); do
  slug="$(jq -r --arg i "$r" '.doctrines[] | select(.id == $i) | .slug' "$ROOT/site/data/generated/doctrines.json")"
  # a rule the site publishes is linked; one it does not is still named, never a dead link
  [ -n "$slug" ] || continue
  n_ruled=$((n_ruled + 1))
  expect_grep "/doctrines/$slug/" "$DOCPAGE"
  [ -f "$P/doctrines/$slug/index.html" ] || { echo "    the section names rule $r, which has no page"; exit 1; }
done
[ "$n_ruled" -gt 0 ] || { echo "    the product model names no rule with a published doctrine; the list would be empty"; exit 1; }
n_doc="$(grep -oE 'href="[^"]*/doctrines/[a-z0-9-]+/"' "$DOCPAGE" | LC_ALL=C sort -u | wc -l | tr -d ' ')"
[ "$n_doc" -ge "$n_ruled" ] \
  || { echo "    /doctrines/ links $n_doc doctrine(s); the product model names $n_ruled with a page — a section that lists one is not a list"; exit 1; }
# claim pages carry provenance and a verify command
expect_grep 'bash test/run.sh 03_update' "$P/guarantees/wiring-reconciliation/index.html"
expect_grep 'supervises/doctor/' "$P/guarantees/wiring-reconciliation/index.html"
expect_grep 'why/two-rulebooks-one-repository/' "$P/guarantees/wiring-reconciliation/index.html"
expect_grep 'guarantees/finish-contract/' "$P/commands/finish/index.html"
# guarantees table rows == claims
[ "$(grep -o '<tr class="align-top">' "$P/guarantees/index.html" | wc -l | tr -d ' ')" = "$(jq '.claims | length' "$ROOT/site/data/generated/capabilities.json")" ]
# the full check passes
expect_exit 0 "$ROOT/scripts/site-check"
