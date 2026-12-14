# majordomus-covers: script:scripts/ci/verify-production
# The live production site is walked in a real browser after every Pages deploy (I5346):
# scripts/ci/verify-production opens the homepage in Chromium with its cache bypassed, reads the
# same-origin anchors the page carries and walks them breadth-first — never a typed list of
# routes — under a page cap and a time budget, and holds every page to four facts: it answered an
# HTTP 2xx status, it logged no browser console error, it made no failed network request, and the
# origin serves /build.json with the expected commit (read before and after the walk, so a
# redeploy mid-walk voids it). A finding names the page and which fact it broke. This closes the
# verify-gap global CLAUDE.md ("Merged, deployed, verified") and korczis.github.io's
# project.deployed-is-current ask for: a production check that sees what a reader sees.
#
# What is proved, over a fixture the probe serves at the site's own origin (no network), with a
# result.json written:
#   1  a site whose every page answers 2xx, logs no console error, makes no failed request and
#      serves the expected commit passes, having walked more than the homepage, and records it
#   2  a page that answers a non-2xx status is a finding (10), named with its status
#   3  a page that logs a console error is a finding (10), named
#   4  a page that makes a failed network request is a finding (10), named
#   5  a /build.json whose commit is not the expected one is a finding (10), naming both
#   6  the page cap bounds the walk, and the record says why it stopped
# It needs a browser: without one it skips outside CI (the convention of case 4563 and case 337).
. "$ROOT/test/lib.sh"
PROBE="$ROOT/scripts/ci/verify-production"
[ -x "$PROBE" ] || { echo "    scripts/ci/verify-production is missing or not executable"; exit 1; }
mj_runs node || skip "$(mj_runs_why node)"
[ -d "$ROOT/node_modules/playwright" ] || { [ "${CI:-}" = true ] && { echo "    playwright absent under CI"; exit 1; }; skip "playwright absent (npm ci)"; }

F="$PWD/fixture"; OUT="$PWD/out"
SHA=0123456789abcdef0123456789abcdef01234567
OTHER=fedcba9876543210fedcba9876543210fedcba98
fresh() {
  rm -rf "$F" "$OUT"; mkdir -p "$F/ok" "$F/deep"
  cat > "$F/index.html" <<HTML
<!doctype html><html><head><title>Home</title></head><body>
<nav><a href="/">Home</a> <a href="/ok/">ok</a> <a href="/deep/">deep</a>
<a href="https://example.test/away">offsite</a> <a href="/style.css">stylesheet</a></nav>
<main><h1>Home</h1></main>
</body></html>
HTML
  cat > "$F/ok/index.html" <<HTML
<!doctype html><html><head><title>Ok</title></head><body><h1>Ok</h1>
<a href="/">Home</a></body></html>
HTML
  cat > "$F/deep/index.html" <<HTML
<!doctype html><html><head><title>Deep</title></head><body><h1>Deep</h1>
<a href="/ok/">ok</a></body></html>
HTML
  printf 'body{color:#000}\n' > "$F/style.css"
  printf '{"schema":1,"commit":"%s","dirty":false}\n' "$SHA" > "$F/build.json"
}
probe() { # <extra args...>; prints the exit code; output in out.txt
  rc=0; "$PROBE" --public "$F" --out "$OUT" "$@" > out.txt 2>&1 || rc=$?
  if grep -q '^SKIP verify-production:' out.txt; then skip "no browser (install Chrome, set CHROME_BIN, or: npx playwright install chromium)"; fi
  echo "$rc"
}
expect_probe() { # <exit> <pattern> <what> [args...]
  rc="$(probe "${@:4}")"
  [ "$rc" = "$1" ] || { echo "    $3: exit $rc, expected $1"; cat out.txt; exit 1; }
  grep -qE -- "$2" out.txt || { echo "    $3: no line matching '$2'"; cat out.txt; exit 1; }
}

# ---------------------------------------------------------------- 1  a clean site, and the record of it
fresh
expect_probe 0 'ok — every one of [0-9]+ page' "a site that holds every page" --expected-commit "$SHA"
jq -e '.verdict == "ok" and (.findings | length) == 0 and (.unread | length) == 0 and .pages_walked > 1 and .commit_before == "'"$SHA"'"' "$OUT/result.json" > /dev/null \
  || { echo "    result.json does not record a clean walk of more than the homepage:"; cat "$OUT/result.json"; exit 1; }
# the walk reads the links the page carries, not a typed list: /ok/ and /deep/ were reached,
# the offsite link and the stylesheet were not walked as pages
jq -e '[.pages[].page] | index("/ok/") != null and index("/deep/") != null and index("/style.css/") == null' "$OUT/result.json" > /dev/null \
  || { echo "    the walk did not follow the same-origin page anchors it should:"; jq -c '[.pages[].page]' "$OUT/result.json"; exit 1; }
[ -s "$OUT/home.png" ] || { echo "    no homepage screenshot was written"; ls -la "$OUT"; exit 1; }

# ---------------------------------------------------------------- 2  a page that answers non-2xx
fresh; printf '<!doctype html><title>Home</title><a href="/gone/">gone</a>\n' > "$F/index.html"
expect_probe 10 'FAIL /gone/ — HTTP status 404, not 2xx' "a link to a missing page"

# ---------------------------------------------------------------- 3  a page that logs a console error
fresh; cat > "$F/ok/index.html" <<'HTML'
<!doctype html><title>Ok</title><h1>Ok</h1><script>console.error("boom from the page");</script>
HTML
expect_probe 10 'FAIL /ok/ — console error: boom from the page' "a page that logs a console error" --expected-commit "$SHA"

# ---------------------------------------------------------------- 4  a page that makes a failed request
fresh; cat > "$F/deep/index.html" <<'HTML'
<!doctype html><title>Deep</title><h1>Deep</h1><img src="/missing-asset.png" alt="x">
HTML
expect_probe 10 'FAIL /deep/ — failed request: .*missing-asset\.png \(HTTP 404\)' "a page that references a missing asset" --expected-commit "$SHA"

# ---------------------------------------------------------------- 5  a build.json that is not the expected commit
fresh
expect_probe 10 "FAIL /build.json — the origin serves ${SHA:0:12} and ${OTHER:0:12} was expected" "a served commit that is not the expected one" --expected-commit "$OTHER"

# ---------------------------------------------------------------- 6  the page cap bounds the walk
fresh
rc="$(probe --expected-commit "$SHA" --max-pages 1)"
[ "$rc" = 0 ] || { echo "    the capped walk did not pass: exit $rc"; cat out.txt; exit 1; }
jq -e '.pages_walked == 1 and (.stopped_because // "" | test("page cap"))' "$OUT/result.json" > /dev/null \
  || { echo "    the page cap did not bound the walk, or its reason was not recorded:"; cat "$OUT/result.json"; exit 1; }
