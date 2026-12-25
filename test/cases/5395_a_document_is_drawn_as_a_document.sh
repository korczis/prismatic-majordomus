# majordomus-covers: none
# majordomus-skip-runs-in: ui
# majordomus-timeout: 600
# A document of the repository is drawn as a document in the UI and in the Cockpit, its diagrams
# by the site's one viewer and its code by the one highlighter (I2656, I2747, ADR 0152, ADR 0166).
#
#   drawn        /ui/docs?document=<path> and /cockpit/object?uri=<uri> show headings, a table,
#                highlighted code and no Markdown syntax as text
#   diagram      the mermaid fence is an SVG in the viewer, with its toolbar, and is drawn again
#                when the theme changes
#   linked       a relative link leads to the page of the document it names; one that names no
#                document is its words
#   inert        markup written in the document is text: no script of it runs, no element of it
#   source       with no script the diagram's own source is what a reader gets
#   phone        no horizontal scroll at 390 px; no console error at either width
#   lazy         a page with no diagram asks for neither the viewer nor Mermaid
#
# Needs a browser scripts/lib/browser.mjs can launch and the libraries npm ci installs.
. "$ROOT/test/lib.sh"
mj_runs node || skip "$(mj_runs_why node)"
command -v curl >/dev/null 2>&1 || skip "curl not installed"
command -v jq >/dev/null 2>&1 || skip "jq not installed"
[ -d "$ROOT/node_modules/playwright" ] || skip "playwright is not installed (npm ci)"
[ -f "$ROOT/node_modules/mermaid/dist/mermaid.min.js" ] || skip "mermaid is not installed (npm ci)"
RB="$(rust_bin)" || rust_bin_exit $?

S="$(mktemp -d "${TMPDIR:-/tmp}/mj-5395.XXXXXX")"
PID=""
trap '[ -n "$PID" ] && kill "$PID" 2>/dev/null; rm -rf "$S"' EXIT
# a distribution of this case's own, so the vendored library is there whatever the checkout ran
cp -R "$ROOT/share" "$S/share"
mkdir -p "$S/share/ui/vendor" "$S/share/cockpit/vendor"
cp "$ROOT/node_modules/mermaid/dist/mermaid.min.js" "$S/share/ui/vendor/"
cp "$ROOT/node_modules/mermaid/dist/mermaid.min.js" "$S/share/cockpit/vendor/"
MAJORDOMUS_SHARE="$S/share"; export MAJORDOMUS_SHARE

R="$T/repo"; mkdir -p "$R/docs"
(
  cd "$R" || exit
  git init -q .
  git config user.email t@example.com
  git config user.name t
  "$MJ" init >/dev/null
  "$MJ" update >/dev/null
  cat > docs/ONE.md <<'DOC'
# The first document

It names [the second](TWO.md), [nothing](MISSING.md) and [a script](javascript:alert(1)).

<script>window.planted = true</script>

| part | state |
|------|-------|
| kit  | **done** |

```rust
fn main() { println!("hello"); }
```

```mermaid
flowchart LR
  a["written"] --> b["drawn"]
```
DOC
  printf '# The second document\n\nPlain words.\n' > docs/TWO.md
  git add -A && git commit -qm base
)
( cd "$R" && XDG_STATE_HOME="$S/state" exec "$RB" serve --host 127.0.0.1 --port 0 --idle 0 --discovery filesystem </dev/null >"$S/serve.log" 2>&1 ) &
PID=$!
url=""
for _ in $(seq 1 200); do
  url="$(jq -r --argjson pid "$PID" 'select(.pid == $pid) | .url // empty' "$R/.ai/local/state/mcp/server.json" 2>/dev/null)"
  [ -n "$url" ] && break
  sleep 0.2
done
[ -n "$url" ] || { echo "    the server did not publish an address"; cat "$S/serve.log"; exit 1; }
uri="$(curl -fsS --max-time 60 "$url/api/v1/objects?kind=document" | jq -r '.objects[] | select(.path == "docs/ONE.md") | .uri')"
[ -n "$uri" ] || { echo "    the index holds no docs/ONE.md"; exit 1; }

cat > "$S/probe.mjs" <<JS
const { launch } = await import('$ROOT/scripts/lib/browser.mjs');
const [url, uri] = process.argv.slice(2);
const browser = await launch();
if (!browser) { console.log('NOBROWSER'); process.exit(0); }
let failed = false;
const say = (ok, line) => { console.log((ok ? 'ok ' : 'FAIL ') + line); if (!ok) failed = true; };
const pages = {
  ui: '/ui/docs?document=' + encodeURIComponent('docs/ONE.md'),
  cockpit: '/cockpit/object?uri=' + encodeURIComponent(uri),
};
for (const [width, height] of [[1280, 900], [390, 844]]) {
  for (const [surface, path] of Object.entries(pages)) {
    const at = surface + ' ' + width;
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: 'light' });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(String(e)));
    page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
    // a screen's first reading of a source may still be running: read again until it is there
    let there = false;
    for (let i = 0; i < 30 && !there; i++) {
      await page.goto(url + path, { waitUntil: 'load' });
      there = await page.locator('.mj-doc').count() > 0;
      if (!there) await page.waitForTimeout(500);
    }
    const doc = await page.evaluate(() => {
      const d = document.querySelector('.mj-doc');
      const link = (t) => Array.from(d.querySelectorAll('a')).find((a) => a.textContent === t)?.getAttribute('href') || null;
      return { heading: d.querySelector('h3')?.textContent, table: Boolean(d.querySelector('.mj-table-wrap table')),
        strong: d.querySelector('td strong')?.textContent, code: d.querySelectorAll('[class*="z-"]').length,
        raw: /\*\*|\`\`\`|\]\(/.test(d.innerText), second: link('the second'), missing: link('nothing'), script: link('a script'),
        planted: Boolean(window.planted), element: d.querySelectorAll('script').length };
    }).catch((e) => ({ error: String(e) }));
    say(doc.heading === 'The first document' && doc.table && doc.strong === 'done' && doc.code > 0 && !doc.raw, at + ' drawn ' + JSON.stringify(doc));
    say(Boolean(doc.second) && doc.missing === null && doc.script === null, at + ' linked');
    say(!doc.planted && doc.element === 0, at + ' inert');
    const drawn = (theme) => page.waitForFunction((t) => {
      const p = document.querySelector('pre.mermaid');
      return p && p.getAttribute('data-diagram-rendered') === t && p.querySelector('svg g.node');
    }, theme, { timeout: 30000 }).then(() => true, () => false);
    const light = await drawn('light');
    await page.evaluate(() => document.documentElement.classList.add(document.documentElement.dataset.themeClass));
    const dark = await drawn('dark');
    const bar = await page.locator('[data-diagram-action]').count();
    say(light && dark && bar > 0, at + ' diagram light=' + light + ' dark=' + dark + ' controls=' + bar);
    const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    say(over <= 0, at + ' no horizontal scroll (' + over + ')');
    say(errors.length === 0, at + ' no error ' + JSON.stringify(errors));
    if (surface === 'ui' && width === 1280 && doc.second) {
      const asked = [];
      page.on('request', (r) => asked.push(r.url()));
      await page.goto(new URL(doc.second, url).href, { waitUntil: 'load' });
      say((await page.locator('.mj-doc h3').textContent()) === 'The second document', 'ui follows a link');
      say(!asked.some((u) => /mermaid|diagrams/.test(u)), 'ui lazy');
    }
    await context.close();
  }
}
const bare = await browser.newContext({ javaScriptEnabled: false });
const page = await bare.newPage();
await page.goto(url + pages.ui, { waitUntil: 'load' });
say((await page.locator('pre.mermaid').textContent()).includes('a["written"] --> b["drawn"]'), 'source without a script');
await bare.close();
await browser.close();
process.exit(failed ? 1 : 0);
JS
node "$S/probe.mjs" "$url" "$uri" > "$S/probe.out" 2>&1 \
  || { echo "    the browser run failed:"; sed 's/^/    | /' "$S/probe.out"; exit 1; }
if grep -q '^NOBROWSER' "$S/probe.out"; then skip_case "no browser scripts/lib/browser.mjs can launch"; fi
n="$(grep -c '^ok ' "$S/probe.out")"
[ "$n" -eq 27 ] || { echo "    $n checks answered, expected 27"; sed 's/^/    | /' "$S/probe.out"; exit 1; }
echo "    a document is drawn as a document in the UI and the Cockpit, at two widths and in two themes"
