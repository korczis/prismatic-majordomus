# majordomus-covers: none
# claims: site-deploy-one-path
# A hand deploy publishes every chart the Pages workflow publishes, and an anchor's heading is
# never hidden under the sticky header (I5275).
#
# On 2026-12-17 the hand deploy of master ced305d served /trends/ with "No series reached this
# build": scripts/site-deploy has no trends step, and the series is read from the forge only by
# `scripts/pages trends` in pages.yml. The same day an audit measured the sticky header covering
# 73 px (1280 wide) to 97 px (390 wide) of the heading a `#anchor` link jumps to, because the
# document's scroll padding was 0. This case refuses:
#   1. a site-deploy that builds without first reading the trends series, unless --no-trends;
#   2. a site-deploy whose unread trends publish silently instead of refusing;
#   3. a base template whose <html> carries no scroll padding at phone and at desktop width.
. "$ROOT/test/lib.sh"

D="$ROOT/scripts/site-deploy"
B="$ROOT/site/templates/base.html"
expect_file "$D"
expect_file "$B"

build=$(grep -n 'step "build"; scripts/site-build' "$D" | head -1)
trends=$(grep -n '^ *scripts/pages trends' "$D" | head -1)
[ -n "$build" ] || { echo "    site-deploy has no build step"; exit 1; }
[ -n "$trends" ] || { echo "    site-deploy never reads the trends series: /trends/ publishes without one"; exit 1; }
[ "${trends%%:*}" -lt "${build%%:*}" ] \
  || { echo "    site-deploy reads the trends (line ${trends%%:*}) after it builds (line ${build%%:*})"; exit 1; }
case "$trends" in
  *"|| refuse "*) ;;
  *) echo "    an unread trends series does not refuse the deploy: $trends"; exit 1 ;;
esac
grep -q -- '--no-trends) TRENDS=0' "$D" \
  || { echo "    site-deploy has no --no-trends to publish knowingly without the series"; exit 1; }

html=$(grep -m1 '^<html ' "$B")
case "$html" in
  *"scroll-pt-"*"lg:scroll-pt-"*) ;;
  *) echo "    <html> carries no scroll padding for the sticky header at both widths: $html"; exit 1 ;;
esac

echo "    a hand deploy reads the trends before it builds, and an anchor clears the sticky header"
