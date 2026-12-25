# majordomus-covers: none
# The site's kit and the executable's kit draw one markup (I4537).
#
# test/fixtures/kit-contract.html holds the markup of every component both renderers draw. The
# crate's test `every_shared_component_is_drawn_as_the_contract_writes_it` holds
# apps/majordomus-cli/src/web/kit to it; this case holds site/templates/kit to it, by building
# a site of one page that calls each component with the same values. Then a template is changed
# and the comparison must name the component, so a comparison that cannot fail is caught here.
. "$ROOT/test/lib.sh"

command -v zola >/dev/null 2>&1 || skip_case "zola is not installed"
command -v node >/dev/null 2>&1 || skip_case "node is not installed"

mkdir -p s/content s/templates s/data
cp -R "$ROOT/site/templates/kit" s/templates/kit
cp -R "$ROOT/site/data/kit" s/data/kit
# the feed calls the site's own source link, which no component of the contract does
printf '{%% component source_url(url, label="", class="") %%}{{ label }}{%% endcomponent source_url %%}\n' > s/templates/stub.html
# the badge is the site's own component; its partial reads the design and the evidence
sed -n '/^{% component badge(/,/endcomponent badge/p' "$ROOT/site/templates/components.html" >> s/templates/stub.html
mkdir -p s/templates/partials s/data/registry
cp "$ROOT/site/templates/partials/status-badge.html" s/templates/partials/
printf '{"evidence": {"available": false, "claims": {}}}' > s/data/registry/product.json
printf 'base_url = "http://localhost"\n' > s/zola.toml
printf '+++\n+++\n' > s/content/_index.md
cat > s/templates/index.html <<'PAGE'
<!-- page_head -->{{ <page_head eyebrow="Issue" title="One kit" sub="one line" lead="one sentence" /> }}
<!-- panel -->{% <panel title="Issues" sub="every one"> %}<p>body</p>{% </panel> %}
<!-- kpis -->{{ <kpis items={[{"title": "Ready", "value": 429, "source": "plan.status"}]} /> }}
<!-- facts -->{{ <facts items={[{"title": "branch", "value": "master"}]} /> }}
<!-- alert -->{{ <alert level="fail" text="broken" /> }}
<!-- badge -->{{ <badge status="ok" label="ready" /> }}
<!-- table -->{{ <table columns={[{"key": "id", "title": "Issue"}]} rows={[{"id": "I1"}]} /> }}
<!-- meter -->{{ <meter done={3} total={7} /> }}
<!-- timeline -->{{ <timeline items={[{"at": "2026-12-25T10:00:00Z", "shown": "2026-12-25", "title": "new", "text": "detail"}]} /> }}
<!-- breadcrumbs -->{{ <trail items={[{"title": "Home", "href": "/ui"}, {"title": "Plan", "href": ""}]} /> }}
<!-- pagination -->{{ <pagination summary="1–50 of 101" page={1} slots={[{"n": 1, "href": "?page=1"}, {"n": 2, "href": "?page=2"}, {"n": 3, "href": "?page=3"}]} next="?page=2" /> }}
PAGE

cat > contract.mjs <<'JS'
import { readFileSync } from 'node:fs';
const ENTITY = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0', ndash: '\u2013', middot: '\u00b7' };
const decode = (s) => s.replace(/&(?:#x([0-9a-f]+)|#(\d+)|(\w+));/gi, (all, hex, dec, name) =>
  hex ? String.fromCodePoint(parseInt(hex, 16)) : dec ? String.fromCodePoint(Number(dec)) : ENTITY[name] ?? all);
// The tags, their attributes in any order, and the text, without the white space between.
// A data-* attribute is a surface's own hook and no part of the contract.
function tokens(html) {
  const out = [];
  for (const [, close, tag, attrs, text] of html.matchAll(/<(\/?)([a-zA-Z][\w-]*)((?:\s+[^\s=>\/]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+))?)*)\s*\/?>|([^<]+)/g)) {
    if (text !== undefined) { if (text.trim()) out.push(decode(text.trim())); continue; }
    if (close) { out.push('/' + tag.toLowerCase()); continue; }
    const found = [...attrs.matchAll(/([^\s=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|(\S+)))?/g)]
      .map(([, n, d, s, u]) => n + '=' + JSON.stringify(decode(d ?? s ?? u ?? '')));
    out.push('<' + tag.toLowerCase() + ' ' + found.filter((a) => !a.startsWith('data-')).sort().join(' '));
  }
  return out;
}
function sections(path) {
  const parts = readFileSync(path, 'utf8').split(/<!-- (\w+) -->/).slice(1);
  const found = {};
  for (let i = 0; i < parts.length; i += 2) found[parts[i]] = tokens(parts[i + 1]);
  return found;
}
const [want, got] = process.argv.slice(2).map(sections);
const names = [...new Set([...Object.keys(want), ...Object.keys(got)])].sort();
let bad = Object.keys(want).length === 0;
for (const n of names) {
  const w = want[n] ?? [], g = got[n] ?? [];
  const at = [...Array(Math.max(w.length, g.length)).keys()].find((i) => w[i] !== g[i]);
  if (at === undefined && want[n] && got[n]) continue;
  bad = true;
  console.log(n + ': the contract and the template part at ' + w[at ?? 0] + ' | ' + g[at ?? 0]);
}
if (bad) process.exit(10);
console.log(names.length + ' components drawn as the contract writes them');
JS

contract() {
  rm -rf out && ( cd s && zola build -o ../out ) >build.log 2>&1 || { cat build.log; return 12; }
  node contract.mjs "$ROOT/test/fixtures/kit-contract.html" out/index.html
}

expect_exit 0 contract
expect_grep '11 components drawn as the contract writes them'

# a class changed in one renderer alone is named with its component
sed 's/mj-meter-text/mj-meter-label/' "$ROOT/site/templates/kit/content.html" > s/templates/kit/content.html
expect_exit 10 contract
expect_grep '^meter: the contract and the template part at'
