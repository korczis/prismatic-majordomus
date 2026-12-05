# majordomus-covers: none
# The Explorer (/explore/, I5078, ADR 0248) queries tables of the build with DuckDB-WASM served by
# the build, and `scripts/site-check --explorer` (check 8b of the full run, rule
# project.the-explorer-is-same-origin) refuses a build that breaks either half.
#
# A small public tree is written by the build's own step (scripts/lib/explore-tables.mjs write)
# from the committed site/data/generated and docs/generated, with one issue page and one milestone
# page in it, beside a vendored engine as scripts/site-build leaves it. The check is held both ways:
# green over the tree as written, whose issues table carries every issue of plan.json and whose
# resolver links only the pages the tree holds; red over an edited table, a missing table, an extra
# table, a vendored module that still imports the bare apache-arrow, a missing wasm, a script that
# names a CDN, a script that leaves extension auto-load on, and a pin that is a development build.
# The behaviour in a browser is the `explore` interaction spec's (scripts/interaction-probe --spec
# explore).
. "$ROOT/test/lib.sh"
command -v node >/dev/null || skip "node absent"
command -v jq >/dev/null || skip "jq absent"

SITECHECK="$ROOT/scripts/site-check"
TABLES="$ROOT/scripts/lib/explore-tables.mjs"
DATA="$ROOT/site/data/generated"
DOCS="$ROOT/docs/generated"
ISSUE="$(jq -r '.issues[0].id' "$DATA/plan.json")"
OTHER="$(jq -r '.issues[1].id' "$DATA/plan.json")"
MILESTONE="$(jq -r '.milestones[0].id' "$DATA/plan.json")"
low() { printf '%s' "$1" | tr 'A-Z' 'a-z'; }

fresh() { # a public tree as the build leaves it, and the script and the pin as committed
  rm -rf pub js pkg; mkdir -p "pub/plan/$(low "$ISSUE")" "pub/plan/$(low "$MILESTONE")" pub/js/duckdb js pkg
  : > "pub/plan/$(low "$ISSUE")/index.html"; : > "pub/plan/$(low "$MILESTONE")/index.html"
  : > pub/js/duckdb/duckdb-eh.wasm; : > pub/js/duckdb/duckdb-browser-eh.worker.js; : > pub/js/duckdb/arrow.mjs
  printf 'import*as u from"./arrow.mjs";export{u};\n' > pub/js/duckdb/duckdb-browser.mjs
  node "$TABLES" write pub "$DATA" "$DOCS" > write.log 2>&1 || { cat write.log; echo "    the tables could not be written"; exit 1; }
  cp "$ROOT/site/explore.js" js/explore.js
  cp "$ROOT/package.json" pkg/package.json
}
check() { "$SITECHECK" --explorer pub "$DATA" "$DOCS" js/explore.js pkg/package.json; }

# --- as written: green, every issue of plan.json, links only to pages the tree holds
fresh
expect_exit 0 check
expect_grep '^OK   explorer +the Explorer.s tables are the build.s data byte for byte'
[ "$(jq length pub/explore/tables/issues.json)" = "$(jq '.issues | length' "$DATA/plan.json")" ] \
  || { echo "    the issues table does not hold every issue of plan.json"; exit 1; }
jq -e '.tables | map(.name) | index("issues") and index("graph_nodes") and index("links") and index("findings")' \
  pub/explore/tables/manifest.json >/dev/null || { echo "    the manifest does not name the tables"; exit 1; }
jq -e --arg i "$(low "$ISSUE")" --arg r "/plan/$(low "$ISSUE")/" 'any(.[]; .identity == $i and .route == $r)' \
  pub/explore/tables/links.json >/dev/null || { echo "    the resolver does not link $ISSUE to its page"; exit 1; }
jq -e --arg r "/plan/$(low "$ISSUE")/" --arg i "majordomus://issue/$(low "$ISSUE")" 'any(.[]; .identity == $i and .route == $r)' \
  pub/explore/tables/links.json >/dev/null || { echo "    the resolver does not link the graph node of $ISSUE to its page"; exit 1; }
# MUTATION, RUN: offer every identity regardless of served() -> a link to a page the build did not write
jq -e --arg i "$(low "$OTHER")" 'any(.[]; .identity == $i) | not' pub/explore/tables/links.json >/dev/null \
  || { echo "    the resolver links $OTHER, whose page this tree does not hold"; exit 1; }
# a second write is the same bytes: the tables are a function of the data and the tree
cp -R pub/explore/tables first
node "$TABLES" write pub "$DATA" "$DOCS" > /dev/null
diff -r first pub/explore/tables > /dev/null || { echo "    two writes of the same data differ"; exit 1; }

# --- a table edited after the build: refused, naming the table
fresh
sed -i.bak '2s/"id":"/"id":"X/' pub/explore/tables/issues.json && rm -f pub/explore/tables/issues.json.bak
expect_exit 10 check
expect_grep '^FAIL explorer +explore/tables/issues.json differs from the table derived from the data'

# --- a table missing, and one no data derives
fresh
rm pub/explore/tables/links.json
printf '[]\n' > pub/explore/tables/extra.json
expect_exit 10 check
expect_grep '^FAIL explorer +explore/tables/links.json is missing from the build'
expect_grep '^FAIL explorer +explore/tables/extra.json is no table of this build.s data'

# --- the vendored engine: a bare import left, and the wasm absent
fresh
printf 'import*as u from"apache-arrow";\n' > pub/js/duckdb/duckdb-browser.mjs
rm pub/js/duckdb/duckdb-eh.wasm
expect_exit 10 check
expect_grep '^FAIL explorer +js/duckdb/duckdb-browser.mjs still imports the bare apache-arrow'
expect_grep '^FAIL explorer +js/duckdb/duckdb-eh.wasm is missing'

# --- the script: a CDN named, and extension auto-load left on
fresh
printf "var cdn = 'https://cdn.jsdelivr.net/npm/@duckdb/duckdb-wasm/';\n" >> js/explore.js
sed -i.bak '/SET autoload_known_extensions = false/d' js/explore.js && rm -f js/explore.js.bak
expect_exit 10 check
expect_grep '^FAIL explorer +explore.js names an http\(s\) address'
expect_grep '^FAIL explorer +explore.js does not set autoload_known_extensions = false'
expect_no_grep 'does not set autoinstall_known_extensions'

# --- the pin: a development build
fresh
jq '.devDependencies["@duckdb/duckdb-wasm"] = "1.33.1-dev57.0"' "$ROOT/package.json" > pkg/package.json
expect_exit 10 check
expect_grep "^FAIL explorer +package.json pins @duckdb/duckdb-wasm at '1.33.1-dev57.0'"
