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

# Exercise the real deploy up to the check, with no network or publication. A successful
# build reaches the check's sentinel exit 43. A failing build must keep its own status.
trial="$T/manual"
mkdir -p "$trial/bin" "$trial/scripts" "$trial/site/data" "$trial/lib"
printf 'mj_cargo_bounded() { :; }\n' > "$trial/lib/rust_bin.sh"
cp "$D" "$trial/scripts/site-deploy"
cat > "$trial/bin/git" <<'STUB'
#!/bin/sh
case "$1" in
  rev-parse) echo aabbccdd ;;
  status|fetch) : ;;
  *) exit 99 ;;
esac
STUB
printf '#!/bin/sh\nexit 0\n' > "$trial/scripts/generate-site-data"
printf '#!/bin/sh\nexit 43\n' > "$trial/scripts/site-check"
cat > "$trial/scripts/pages" <<'STUB'
#!/bin/sh
[ "$1" = trends ] && [ ! -e offline ] || exit 12
echo fresh > site/data/trends.json
STUB
cat > "$trial/scripts/site-build" <<'STUB'
#!/bin/sh
if [ -e site/data/trends.json ] || [ -L site/data/trends.json ]; then
  cat site/data/trends.json > seen
else
  echo absent > seen
fi
[ ! -e fail ] || exit 44
[ ! -e concurrent ] || echo newer > site/data/trends.json
STUB
chmod +x "$trial/bin/git" "$trial"/scripts/*
deploy() {
  local want="$1"; shift
  : > "$trial/seen"
  expect_exit "$want" env -i HOME="$trial" PATH="$trial/bin:/usr/bin:/bin" \
    "$trial/scripts/site-deploy" --dry-run --any-ref "$@"
}
series="$trial/site/data/trends.json"
deploy 43 --no-trends
expect_grep '^absent$' "$trial/seen"
[ ! -e "$series" ]
echo old > "$series"
deploy 43 --no-trends
expect_grep '^absent$' "$trial/seen"
expect_grep '^old$' "$series"
touch "$trial/fail"
deploy 44 --no-trends
expect_grep '^absent$' "$trial/seen"
expect_grep '^old$' "$series"
rm "$trial/fail"
deploy 43
expect_grep '^fresh$' "$trial/seen"
touch "$trial/offline"
deploy 10
expect_grep 'REFUSE scripts/pages trends'
[ ! -s "$trial/seen" ]
touch "$trial/concurrent"
deploy 10 --no-trends
expect_grep '^absent$' "$trial/seen"
expect_grep '^newer$' "$series"
expect_grep '^fresh$' "$trial"/site/data/.trends.*/trends.json

echo "    a hand deploy reads the trends before it builds, and an anchor clears the sticky header"
