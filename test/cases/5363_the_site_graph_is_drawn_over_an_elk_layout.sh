# majordomus-covers: none
# The site's network views are drawn by Cytoscape.js at positions ELK computed when the site was
# built, in homenet's "The network, live" look (I5292; the owner's orders of 2026-12-18, mesh
# decisions r-1a2c19432750 and r-86a1d12574a4).
#
# The browser half (every control of every figure does what it says; the graph opens at a reading
# scale at 390 and 1440 px; a finger, a mouse and the wheel do what the map convention says) is
# scripts/interaction-probe's graph spec. This case holds what needs no browser:
#
#   1. the build-time layout (share/design/js/graph/layout.mjs): it reads every figure a built
#      site carries, inline or by data-graph-src, unions a graph drawn on two pages, drops an edge
#      to a node the graph lacks and an edge named twice, places every node in both orientations
#      (left to right, top to bottom) with a route for every edge, puts each kind of the page's
#      order in its own band, adds the network arrangement where the figure asks for it with no
#      card covering another, and its command line refuses a missing directory with exit 2;
#   2. the byte budget: only a page with a figure loads the viewer, the library or a layout, and
#      the viewer itself stays small.
. "$ROOT/test/lib.sh"

mj_runs node || { echo "    node is not available; this case runs the layout"; exit 1; }
[ -d "$ROOT/node_modules/elkjs" ] || skip "node_modules absent"

LAYOUT="$ROOT/share/design/js/graph/layout.mjs"
VIEWER="$ROOT/site/graph.js"
expect_file "$LAYOUT"
expect_file "$VIEWER"

S="$(mktemp -d)"
trap 'rm -rf "$S"' EXIT

echo "  the command line refuses a directory that is not there"
rc=0; node "$LAYOUT" "$S/absent" > /dev/null 2> "$S/err.txt" || rc=$?
[ "$rc" = 2 ] || { echo "    expected exit 2, got $rc"; exit 1; }
expect_grep 'usage' "$S/err.txt"
rc=0; node "$LAYOUT" > /dev/null 2>&1 || rc=$?
[ "$rc" = 2 ] || { echo "    expected exit 2 with no argument, got $rc"; exit 1; }

echo "  a built site's figures are laid out, inline and fetched, a graph on two pages as one"
mkdir -p "$S/site/a" "$S/site/cs/a" "$S/site/b" "$S/site/data"
cat > "$S/site/a/index.html" <<'HTML'
<figure class="x" data-graph="arch-data" data-graph-rings="entry,module,artifact" data-graph-method="network"></figure>
<script type="application/json" id="arch-data">{"nodes":[
 {"id":"e","label":"cli","kind":"entry"},{"id":"m1","label":"core","kind":"module"},
 {"id":"m2","label":"mesh","kind":"module"},{"id":"f","label":"file","kind":"artifact"}],
 "edges":[{"source":"e","target":"m1","kind":"uses"},{"source":"e","target":"m1","kind":"uses"},
 {"source":"m1","target":"f","kind":"writes"},{"source":"m2","target":"ghost","kind":"uses"}]}</script>
HTML
# the language copy carries one node more: the layout must place it too
cat > "$S/site/cs/a/index.html" <<'HTML'
<figure data-graph="arch-data" data-graph-rings="entry,module,artifact" data-graph-method="network"></figure>
<script type="application/json" id="arch-data">{"nodes":[{"id":"e","label":"cli","kind":"entry"},
 {"id":"m3","label":"extra","kind":"module"}],"edges":[{"source":"e","target":"m3","kind":"uses"}]}</script>
HTML
cat > "$S/site/b/index.html" <<'HTML'
<figure data-graph="road-data" data-graph-src="https://example.org/prefix/data/road.json?v=1"></figure>
<figure data-graph="lost-data" data-graph-src="/data/absent.json"></figure>
HTML
# a hub: one card with fourteen edges of two kinds, laid out both ways, where a comb would form
node -e '
const n=[{id:"h",label:"hub",kind:"entry"}], e=[];
for (let i=0;i<14;i+=1){ n.push({id:"l"+i,label:"leaf "+i,kind:i%2?"module":"artifact"}); e.push({source:"h",target:"l"+i,kind:i%2?"uses":"writes"}); }
process.stdout.write(`<figure data-graph="hub-data" data-graph-method="network"></figure>\n<script type="application/json" id="hub-data">${JSON.stringify({nodes:n,edges:e})}</script>\n`);
' > "$S/site/b/hub.html"
echo '{"nodes":[{"id":"r1","label":"one","kind":"milestone"},{"id":"r2","label":"two","kind":"milestone"}],"edges":[{"source":"r1","target":"r2","kind":"depends_on"}]}' > "$S/site/data/road.json"
node "$LAYOUT" "$S/site" > "$S/out.txt" 2> "$S/err.txt" || { echo "    layout.mjs failed:"; sed 's/^/    | /' "$S/err.txt"; exit 1; }
expect_grep 'arch: 5 node\(s\) laid out in the order entry,module,artifact, and as a network' "$S/out.txt"
expect_grep 'road: 2 node\(s\) laid out$' "$S/out.txt"
expect_no_grep 'lost' "$S/out.txt"
[ ! -e "$S/site/graphs/layout/lost.json" ] || { echo "    a figure whose data is missing was laid out"; exit 1; }

node --input-type=module - "$S/site/graphs/layout" > "$S/check.txt" 2>&1 <<'NODE' || { echo "    the layouts are wrong:"; sed 's/^/    | /' "$S/check.txt"; exit 1; }
const { readFileSync } = await import('node:fs');
const dir = process.argv[2];
const arch = JSON.parse(readFileSync(`${dir}/arch.json`, 'utf8'));
const fail = (m) => { console.error(m); process.exit(1); };
const covering = (a, b) => a.x < b.x + b.w - 1 && b.x < a.x + a.w - 1 && a.y < b.y + b.h - 1 && b.y < a.y + a.h - 1;
for (const v of ['right', 'down', 'network']) {
  const at = arch[v];
  if (!at) fail(`no ${v} arrangement`);
  if (at.dir !== v) fail(`the ${v} arrangement says it is ${at.dir}`);
  const ids = Object.keys(at.nodes).sort().join(',');
  if (ids !== 'e,f,m1,m2,m3') fail(`${v} places ${ids}`);
  const keys = Object.keys(at.edges).sort().join(' ');
  if (keys !== 'e|m1|uses e|m3|uses m1|f|writes') fail(`${v} draws ${keys}: a duplicate or a dangling edge survived`);
  for (const pts of Object.values(at.edges)) if (pts.length < 2) fail(`${v} has an edge of ${pts.length} point(s)`);
  if (!(at.width > 0 && at.height > 0)) fail(`${v} has no size`);
  const boxes = Object.values(at.nodes);
  if (boxes.some((b) => b.w !== 208 || b.h !== 52)) fail(`${v} has a node that is not a card`);
  const over = boxes.flatMap((a, k) => boxes.slice(k + 1).filter((b) => covering(a, b))).length;
  if (over) fail(`${v}: ${over} pair(s) of cards cover each other`);
}
// the bands: every entry left of every module, every module left of every artifact
const at = arch.right.nodes;
const right = (id) => at[id].x + at[id].w;
if (!(right('e') <= Math.min(at.m1.x, at.m2.x, at.m3.x))) fail('an entry stands right of a module');
if (!(Math.max(right('m1'), right('m2'), right('m3')) <= at.f.x)) fail('a module stands right of an artifact');
// top to bottom, the same bands run downwards
const dn = arch.down.nodes;
if (!(dn.e.y + dn.e.h <= Math.min(dn.m1.y, dn.m2.y, dn.m3.y))) fail('top to bottom, an entry stands below a module');
if (arch.order.join(',') !== 'entry,module,artifact') fail(`the order is ${arch.order}`);
const road = JSON.parse(readFileSync(`${dir}/road.json`, 'utf8'));
if (road.order.length || !road.right.nodes.r1 || !road.down.nodes.r2) fail('the fetched graph was not laid out');
if (road.network) fail('a figure that did not ask for a network got one');
console.log('ok');
NODE

echo "  no edge passes through a card, in any arrangement, and the check refuses one that does"
node "$LAYOUT" --check "$S/site" > "$S/cross.txt" 2>&1 || { echo "    an edge passes through a card:"; sed 's/^/    | /' "$S/cross.txt"; exit 1; }
expect_grep '0 edge segment\(s\) pass through a card' "$S/cross.txt"
[ -s "$S/site/graphs/layout/hub.json" ] || { echo "    the hub figure was not laid out"; exit 1; }

echo "  a hub's edges leave it as trunks, never as a comb, and the check refuses a comb"
expect_grep '0 pair\(s\) of one card.s edges run closer than 4 px for over 40 px' "$S/cross.txt"
# the fourteen edges leave the hub by one port per kind in the layered drawings
node --input-type=module - "$S/site/graphs/layout/hub.json" > "$S/ports.txt" 2>&1 <<'NODE' || { echo "    the hub's edges do not leave by one port per kind:"; sed 's/^/    | /' "$S/ports.txt"; exit 1; }
import { readFileSync } from 'node:fs';
const all = JSON.parse(readFileSync(process.argv[2], 'utf8'));
for (const way of ['right', 'down']) {
  const starts = new Map();
  for (const [key, pts] of Object.entries(all[way].edges)) {
    const kind = key.split('|')[2];
    if (!starts.has(kind)) starts.set(kind, new Set());
    starts.get(kind).add(pts[0].join(','));
  }
  for (const [kind, at] of starts) if (at.size !== 1) throw new Error(`${way}: ${kind} leaves the hub at ${at.size} points`);
  if (starts.size !== 2) throw new Error(`${way}: ${starts.size} kinds, not 2`);
}
NODE
mkdir -p "$S/comb/graphs/layout"
cat > "$S/comb/graphs/layout/k.json" <<'JSON'
{"order":[],"right":{"dir":"right","width":600,"height":200,"nodes":{"a":{"x":0,"y":0,"w":100,"h":52},
"b":{"x":400,"y":0,"w":100,"h":52},"c":{"x":400,"y":120,"w":100,"h":52}},
"edges":{"a|b|uses":[[100,26],[400,26]],"a|c|uses":[[100,28],[300,28],[300,146],[400,146]],"a|c|writes":[[100,26],[350,26],[350,146],[400,146]]}}}
JSON
rc=0; node "$LAYOUT" --check "$S/comb" > "$S/comb.txt" 2>&1 || rc=$?
[ "$rc" = 1 ] || { echo "    a comb passed the check (exit $rc)"; exit 1; }
expect_grep 'k right: a\|b\|uses beside a\|c\|uses at a' "$S/comb.txt"
expect_grep 'k right: a\|c\|uses beside a\|c\|writes at a' "$S/comb.txt"
# a|b and a|c|writes share their first segment exactly: one trunk, not a comb
expect_no_grep 'a\|b\|uses beside a\|c\|writes' "$S/comb.txt"
expect_grep '2 pair\(s\) of one card' "$S/comb.txt"
mkdir -p "$S/bad/graphs/layout"
cat > "$S/bad/graphs/layout/g.json" <<'JSON'
{"order":[],"right":{"dir":"right","width":600,"height":52,"nodes":{"a":{"x":0,"y":0,"w":100,"h":52},
"b":{"x":200,"y":0,"w":100,"h":52},"c":{"x":400,"y":0,"w":100,"h":52}},"edges":{"a|c|uses":[[100,26],[400,26]],"a|b|uses":[[100,26],[200,26]]}},
"down":{"dir":"down","width":100,"height":52,"nodes":{"a":{"x":0,"y":0,"w":100,"h":52}},"edges":{}}}
JSON
rc=0; node "$LAYOUT" --check "$S/bad" > "$S/cross.txt" 2>&1 || rc=$?
[ "$rc" = 1 ] || { echo "    an edge through a card passed the check (exit $rc)"; exit 1; }
expect_grep 'g right: a\|c\|uses through b' "$S/cross.txt"
expect_no_grep 'a\|b\|uses' "$S/cross.txt"
rc=0; node "$LAYOUT" --check "$S/absent" > /dev/null 2>&1 || rc=$?
[ "$rc" = 2 ] || { echo "    --check of a missing directory exited $rc, not 2"; exit 1; }

echo "  the byte budget: only a page with a figure loads the viewer, and the viewer stays small"
SCRIPTS="$ROOT/site/templates/partials/graph-scripts.html"
expect_grep 'js/cytoscape.min.js' "$SCRIPTS"
expect_grep 'js/graph.js' "$SCRIPTS"
expect_no_grep 'graph.js|cytoscape|graphs/layout' "$ROOT/site/templates/base.html"
expect_grep 'data-graph-layout=' "$ROOT/site/templates/partials/graph.html"
expect_grep 'data-graph-max' "$ROOT/site/templates/partials/graph.html"
expect_grep 'data-graph-dir' "$ROOT/site/templates/partials/graph.html"
# the library loads on use, from the attribute: no <script src> names it
expect_no_grep '<script[^>]*src=[^>]*cytoscape' "$SCRIPTS"
viewer_gz="$(gzip -9c "$VIEWER" | wc -c | tr -d ' ')"
echo "    site/graph.js is $viewer_gz bytes gzipped"
# 20 kB gzipped: 16.2 kB measured on 2026-12-18, before minification
[ "$viewer_gz" -le 20480 ] || { echo "    site/graph.js is $viewer_gz bytes gzipped, over its 20 kB budget"; exit 1; }
# no layout engine reaches the browser: the viewer places nodes where ELK put them
expect_no_grep "cytoscape-elk['\"]|elkjs|new ELK|name: 'elk'" "$VIEWER"
expect_grep "name: 'preset'" "$VIEWER"
# The opening rule (the owner's decision of 2026-12-18): a layered drawing opens at the start of
# its flow only when that window holds the fill (12 cards, 5 on a phone), on the fullest window
# otherwise; the interaction spec measures it on the real build at 390 and 1440 px
expect_grep 'if \(a.held.length >= enough\(\)\) \{ return a; \}' "$VIEWER"
expect_grep 'var f = window_\(arr, z\);' "$VIEWER"
echo "    every claim held"
