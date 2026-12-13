# The Academy, Glossary and Blog are derived from one committed paper snapshot and the
# capability registry, not hand-written: scripts/lib/academy.mjs regenerates them, its --check
# refuses a snapshot changed without re-deriving, every derived backend link resolves to a page
# the site publishes, and every chapter, term and post has its own content page. The rendered
# walk at 1280 and 390 px over these sections is scripts/site-probe, the broken-link and
# navigation checks are scripts/site-check; both run over the whole built site in CI and are out
# of scope for this static shell case. Rule project.academy-is-derived-and-walked.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null || skip "jq absent"
command -v node >/dev/null || skip "node absent"

A="$ROOT/scripts/lib/academy.mjs"
SNAP="$ROOT/site/data/academy/mj-tr-0257.json"
[ -f "$SNAP" ] || skip "the paper snapshot is not present (run scripts/lib/academy-import.mjs)"
[ -f "$ROOT/site/data/generated/glossary.json" ] || skip "the derived glossary is not present (run scripts/generate-site-data)"

# 1. the committed derivation is in sync with the committed snapshot and registry
expect_exit 0 node "$A" --check

# 2. the broken fixture: a snapshot changed without re-deriving makes --check exit 10. The
#    mutated copy lives in the temp dir, so the working tree is never touched.
jq '.terms[0].title.en = (.terms[0].title.en + " — MUTATED")' "$SNAP" > "$T/snap.json"
expect_exit 10 node "$A" --snapshot "$T/snap.json" --check
expect_grep "stale" # the finding names what is stale

# 3. every derived backend link resolves to a page the site publishes — no dead "wired to the
#    backend" link. A capability route /registry/capabilities/<x>/ is the page site/content/
#    registry/capabilities/<x>.md; a surface href is a section or page under site/content.
missing=0
for route in $(jq -r '[.terms[].backend.capabilities[].route] + [.chapters[].backend.capabilities[].route] | unique[]' \
      "$ROOT/site/data/generated/glossary.json" "$ROOT/site/data/generated/academy.json" 2>/dev/null \
    | LC_ALL=C sort -u); do
  rel="${route#/}"; rel="${rel%/}"
  [ -f "$ROOT/site/content/$rel.md" ] || [ -f "$ROOT/site/content/$rel/_index.md" ] \
    || { echo "    backend link $route resolves to no page under site/content"; missing=$((missing+1)); }
done
[ "$missing" = 0 ] || { echo "    $missing derived backend link(s) are dead"; exit 1; }

# 4. every chapter, term, tag and post the derivation lists has its own content page (reachable)
for slug in $(jq -r '.chapters[].slug' "$ROOT/site/data/generated/academy.json"); do
  expect_file "$ROOT/site/content/academy/$slug.md"
done
for slug in $(jq -r '.terms[].slug' "$ROOT/site/data/generated/glossary.json"); do
  expect_file "$ROOT/site/content/glossary/$slug.md"
done
for slug in $(jq -r '.tags[].slug' "$ROOT/site/data/generated/glossary.json"); do
  expect_file "$ROOT/site/content/glossary/tag/$slug.md"
done
for slug in $(jq -r '.posts[].slug' "$ROOT/site/data/generated/blog.json"); do
  expect_file "$ROOT/site/content/blog/$slug.md"
done

# 5. the sections are in the navigation (interlinked), and the nav check holds every href to a
#    page — here we assert the three top entries are declared.
for href in "/academy/" "/glossary/" "/blog/"; do
  grep -qF "href = \"$href\"" "$ROOT/site/data/nav.toml" \
    || { echo "    site/data/nav.toml does not link $href"; exit 1; }
done

echo "    academy/glossary/blog derived, checked, interlinked and backend-resolved"
