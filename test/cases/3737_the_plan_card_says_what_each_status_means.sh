# majordomus-covers: none
# The homepage's plan card invites the roadmap (I3764, the criterion that outlived I3917): the
# hero's product card links /roadmap/ beside its changelog link, outside any disclosure, and
# scripts/ci/homepage-check `plan-card` refuses a card that does not, exercised against a tree this
# case builds. The card's per-status counts, labels and progress bar the issue first asked for are
# not drawn: the owner took the plan's issues off the hero on 2026-10-22 (I3917), and /roadmap/
# carries every status count.
. "$ROOT/test/lib.sh"
CHECK="$ROOT/scripts/ci/homepage-check"
[ -x "$CHECK" ] || { echo "    scripts/ci/homepage-check is missing or not executable"; exit 1; }

F="$PWD/fixture"
LOG='<a href="/changelog/">Every change, release by release &rarr;</a>'
ROAD='<a href="/roadmap/" data-product-roadmap>The milestones, in the order their graph derives &rarr;</a>'
fresh() { # <card body>
  rm -rf "$F"; mkdir -p "$F/site/data/registry" "$F/site/data/generated" "$F/site/public" "$F/docs/generated"
  printf 'order = ["hero"]\n' > "$F/site/data/homepage.toml"
  printf '[indexing]\nunlisted = []\n' > "$F/site/data/nav.toml"
  printf '%s\n' '{"features":[],"providers":[],"evidence":{"available":false,"claims":{}}}' > "$F/site/data/registry/product.json"
  printf '%s\n' '{"surfaces":[{"id":"app","kind":"static-directory","mount":"/","artifact":"site/public","availability":"published-only"}]}' > "$F/docs/generated/web.json"
  printf '%s\n' '{"status_order":["guaranteed"],"claims":[]}' > "$F/site/data/generated/capabilities.json"
  printf '%s\n' '{"states":{"guaranteed":"neutral","unknown":"neutral"}}' > "$F/site/data/registry/design.json"
  printf '%s\n' '{"install_command":"i","next_command":"n","verify_command":"v"}' > "$F/site/data/registry/distribution.json"
  printf '%s\n' '{"registry":{"builtin":[]}}' > "$F/site/data/registry/registry.json"
  printf '<html><head><title>home</title></head><body><main><section id="hero"><figure data-product-view="ui">%s</figure></section></main></body></html>\n' "$1" > "$F/site/public/index.html"
  printf '<?xml version="1.0"?><urlset><url><loc>https://x.test/</loc></url></urlset>\n' > "$F/site/public/sitemap.xml"
}
run() { rc=0; MJ_ROOT="$F" "$CHECK" --only plan-card > out.txt 2>&1 || rc=$?; }
expect() { grep -qE "$1" out.txt || { echo "    $2: no line matching '$1'"; cat out.txt; exit 1; }; }

# --- the roadmap beside the changelog, outside any disclosure: OK
fresh "<p data-product-next>$LOG$ROAD</p>"; run
expect '^OK   plan-card +the hero.s product card links /roadmap/ beside the changelog link' "a card linking the roadmap"
[ "$rc" = 0 ] || { echo "    a clean card exited $rc"; exit 1; }

# --- negative: no roadmap link in the card
fresh "<p data-product-next>$LOG</p>"; run
expect '^FAIL plan-card +the hero.s product card offers no roadmap link' "a card without the roadmap"
[ "$rc" = 10 ] || { echo "    a card without the roadmap exited $rc, not 10"; exit 1; }

# --- negative: the roadmap link away from the changelog link
fresh "<p data-product-next>$ROAD</p><p>$LOG</p>"; run
expect '^FAIL plan-card +the roadmap link of the hero.s product card does not sit beside the changelog link' "a roadmap link apart from the changelog"

# --- negative: the roadmap link inside a disclosure
fresh "<details><summary>more</summary><p data-product-next>$LOG$ROAD</p></details>"; run
expect '^FAIL plan-card +the hero.s product card hides its roadmap link inside a <details> disclosure' "a roadmap link in a disclosure"

# --- the template draws it so
T="$ROOT/site/templates/index.html"
card="$(awk '/data-product-view=/{f=1} f{print} f&&/<\/figure>/{exit}' "$T")"
[ -n "$card" ] || { echo "    site/templates/index.html draws no product card"; exit 1; }
printf '%s\n' "$card" | grep 'data-product-next' | grep -q 'href="{{ roadmap_href }}" class="[^"]*" data-product-roadmap' \
  || { echo "    the card's changelog paragraph carries no roadmap link"; exit 1; }
! printf '%s\n' "$card" | grep -q '<details' || { echo "    the product card carries a disclosure"; exit 1; }

echo "    plan-card: the hero's product card links the roadmap beside the changelog, outside any disclosure"
