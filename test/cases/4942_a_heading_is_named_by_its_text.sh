# majordomus-covers: none
# A site heading's accessible name is its own text, not "Anchor link for: <slug>" (I4966).
#
# site/config.toml sets `insert_anchor_links = "heading"`, so Zola wraps the text of every
# Markdown heading in the anchor its `anchor-link.html` template renders. The built-in template
# carries aria-label="Anchor link for: <slug>", and a label replaces a link's text as its name:
# every heading of majordomus.dev was announced as its slug, and a role-and-name query
# (getByRole('heading', { name: 'The hosted hub' })) found none.
#
# Zola keeps only the template's opening tag (regex `(<\s*a[^>]*>).*?<\s*/\s*a>`, no DOTALL) and
# puts the heading's text inside it; when the regex does not match, it emits the bare text with
# no anchor at all. So the override is one line, without a label.
#
#   1. the site still asks for heading anchors, and site/templates/anchor-link.html exists;
#   2. a fixture site rendered by zola with the REAL template wraps each heading's text, inline
#      markup included, in <a class="zola-anchor" href="#<id>">, with no aria-label;
#   3. the check is load-bearing: the built-in template (no override) is refused for its label,
#      and a two-line variant of the real template is refused for the anchor it loses.
. "$ROOT/test/lib.sh"

CONFIG="$ROOT/site/config.toml"
TEMPLATE="$ROOT/site/templates/anchor-link.html"

# ---------------------------------------------------------------- 1. the site's own settings
awk '/^\[/ { sect = $0 } sect == "[markdown]" && /^insert_anchor_links = "heading"$/ { f = 1 }
     END { exit !f }' "$CONFIG" \
  || { echo "    site/config.toml no longer sets [markdown] insert_anchor_links = \"heading\""; exit 1; }
[ -f "$TEMPLATE" ] || { echo "    site/templates/anchor-link.html is missing: Zola's built-in anchor names every heading by its slug"; exit 1; }
! grep '<a ' "$TEMPLATE" | grep -q 'aria-label' \
  || { echo "    site/templates/anchor-link.html carries an aria-label, which replaces the heading's name"; exit 1; }

mj_zola_ready "$ROOT" || skip_case "$(mj_zola_why "$ROOT"), so the rendered headings were not measured"

# ---------------------------------------------------------------- 2. rendered with the real template
# render <anchor-link.html or ""> -> the rendered fixture page; "" renders with Zola's built-in one
render() {
  local site; site="$(mktemp -d "$T/site.XXXXXX")"
  mkdir -p "$site/templates" "$site/content"
  printf 'base_url = "https://fixture.test"\n[markdown]\ninsert_anchor_links = "heading"\n' > "$site/config.toml"
  printf '{{ page.content | safe }}\n' > "$site/templates/page.html"
  [ -z "$1" ] || cp "$1" "$site/templates/anchor-link.html"
  printf '+++\ntitle = "x"\n+++\n## The hosted hub\n\ntext\n\n### A `mesh` claim\n\nmore\n' \
    > "$site/content/x.md"
  ( cd "$site" && zola build >/dev/null 2>&1 ) || { echo "    zola could not build the fixture site" >&2; return 1; }
  printf '%s' "$site/public/x/index.html"
}
# named <page>: 0 when every heading is named by its text and still links to its own id
named() {
  local want
  for want in \
    '<h2 id="the-hosted-hub"><a class="zola-anchor" href="#the-hosted-hub">The hosted hub</a></h2>' \
    '<h3 id="a-mesh-claim"><a class="zola-anchor" href="#a-mesh-claim">A <code>mesh</code> claim</a></h3>'; do
    grep -qF "$want" "$1" || {
      echo "    a heading is not its text inside its own anchor; want $want, got:"
      grep -oE '<h[1-6][^>]*>.*</h[1-6]>' "$1" | sed 's/^/      /'
      return 1
    }
  done
  ! grep -E '<h[1-6][^>]*>' "$1" | grep -q 'aria-label' \
    || { echo "    a heading carries an aria-label: $(grep -oE '<h[1-6][^>]*>.*</h[1-6]>' "$1" | head -1)"; return 1; }
}
PAGE="$(render "$TEMPLATE")" || exit 1
named "$PAGE" || { echo "    site/templates/anchor-link.html does not leave a heading named by its text"; exit 1; }

# ---------------------------------------------------------------- 3. the check is load-bearing
before="$(cksum < "$TEMPLATE")"
# the built-in template: the label is back, and the check refuses it
PAGE="$(render "")" || exit 1
grep -qF 'aria-label="Anchor link for: the-hosted-hub"' "$PAGE" \
  || { echo "    zola's built-in anchor no longer carries its label; this case no longer proves the override"; exit 1; }
! named "$PAGE" > mut.out || { echo "    the check accepted the built-in anchor's aria-label"; exit 1; }
grep -q 'aria-label' mut.out || { echo "    the refusal of the built-in anchor does not name its label: $(cat mut.out)"; exit 1; }
# the real template with a newline before </a>: zola's regex misses and the anchor is gone
awk '{ sub(/><\/a>/, ">\n</a>"); print }' "$TEMPLATE" > two-line.html
[ "$(grep -c '^</a>$' two-line.html)" = 1 ] || { echo "    the two-line mutation was not made"; exit 1; }
PAGE="$(render "$T/two-line.html")" || exit 1
grep -qF '<h2 id="the-hosted-hub">The hosted hub</h2>' "$PAGE" \
  || { echo "    a two-line anchor template no longer drops the anchor: $(grep -oE '<h2[^>]*>.*</h2>' "$PAGE")"; exit 1; }
! named "$PAGE" > mut.out || { echo "    the check accepted a heading that lost its anchor"; exit 1; }
[ "$(cksum < "$TEMPLATE")" = "$before" ] || { echo "    the case changed site/templates/anchor-link.html"; exit 1; }

echo "    a heading is its own text inside <a class=\"zola-anchor\" href=\"#<id>\">, with no aria-label;"
echo "    the built-in anchor (labelled) and a two-line template (anchor dropped) are both refused"
