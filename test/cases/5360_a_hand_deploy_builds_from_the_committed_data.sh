# majordomus-covers: none
# claims: site-deploy-one-path
# A hand deploy builds the site as the Pages workflow does, from the data as committed (I5274).
#
# On 2026-12-17 scripts/site-deploy at master ced305d passed its own `generate-site-data --check`.
# It then built with `scripts/site-build`, which regenerated the data. That rewrote what is read
# from refs (site/data/generated/delivery.json observes the trunk's commits) and left the tree
# dirty. scripts/site-check then failed 374 times, because on a dirty tree every source link
# falls back to `master`, and the deploy stopped. The Pages workflow never met this: scripts/pages
# builds with --no-data once the data is known current. This case refuses:
#   1. a site-deploy whose build step regenerates the data (no --no-data);
#   2. a site-deploy that builds with --no-data without first checking that the data is
#      current, which is the one condition site-build states for --no-data;
#   3. a scripts/pages build without --no-data, the reading this case holds the deploy to.
. "$ROOT/test/lib.sh"

D="$ROOT/scripts/site-deploy"
P="$ROOT/scripts/pages"
expect_file "$D"
expect_file "$P"

build=$(grep -n 'step "build"; scripts/site-build' "$D" | head -1)
[ -n "$build" ] || { echo "    site-deploy has no build step that runs scripts/site-build"; exit 1; }
case "$build" in
  *"scripts/site-build --no-data"*) ;;
  *) echo "    site-deploy builds by regenerating the data: $build"; exit 1 ;;
esac

check=$(grep -n 'scripts/generate-site-data --check' "$D" | head -1)
[ -n "$check" ] || { echo "    site-deploy builds with --no-data and never checks that the data is current"; exit 1; }
[ "${check%%:*}" -lt "${build%%:*}" ] \
  || { echo "    site-deploy checks the data (line ${check%%:*}) after it builds (line ${build%%:*})"; exit 1; }

grep -q 'build "$ROOT/scripts/site-build" --no-data' "$P" \
  || { echo "    scripts/pages no longer builds with --no-data; this case's reading of CI is stale"; exit 1; }

echo "    a hand deploy checks the data, then builds from it as committed, as the Pages workflow does"
