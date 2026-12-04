# claims: memory-benchmark-reports-only-recorded-runs
# The memory benchmark (docs/MEMORY-BENCHMARK.md) publishes no number that a recorded run did
# not produce: the committed report under .ai/repo/benchmarks/memory/ is exactly what
# `scripts/memory-bench.mjs report` derives from the committed raw runs, a run made without a
# model is never counted, and a dataset not at the pinned commit is refused before anything
# runs. The importer, scoring, retrieval and report are held to fixtures by the node suite,
# with no network, model or credential; the page `page` derives from the same runs is driven in a
# real browser (scripts/lib/memory-bench/page.e2e.mjs).
. "$ROOT/test/lib.sh"
mj_runs node || {
  [ -z "${CI:-}" ] || { echo "    node is required on CI: the memory benchmark suite cannot run"; exit 1; }
  skip "$(mj_runs_why node)"; }

out="$(cd "$ROOT" && node --test --test-reporter=tap scripts/lib/memory-bench/memory-bench.test.mjs 2>&1)" \
  || { printf '%s\n' "$out" | grep -E '^not ok|# (pass|fail|skip)|Error|expected|actual' | head -40; exit 1; }
printf '%s\n' "$out" | grep -qE '^# fail 0$' || { printf '%s\n' "$out" | tail -20; exit 1; }
pass="$(printf '%s\n' "$out" | sed -n 's/^# pass \([0-9]*\)$/\1/p')"
# a suite that ran nothing passes nothing: the count is a measured floor (the native adapter's
# test needs majordomus on PATH and is counted as skipped without it)
[ "${pass:-0}" -ge 20 ] || { echo "    the suite ran ${pass:-0} test(s), fewer than the 20 it holds"; exit 1; }

bench="$ROOT/scripts/memory-bench.mjs"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# the committed report is the one the committed runs derive
node "$bench" report --check >"$work/check.out" 2>&1 \
  || { cat "$work/check.out"; echo "    the committed report is not what the recorded runs derive"; exit 1; }

# a report that differs from its runs is refused, and the refusal names the file
mkdir -p "$work/bench/runs/end_to_end"
node "$bench" report --runs-dir "$work/bench/runs" >/dev/null 2>&1 || { echo "    report on an empty runs directory failed"; exit 1; }
printf 'edited\n' >>"$work/bench/report.md"
st=0; node "$bench" report --runs-dir "$work/bench/runs" --check >"$work/stale.out" 2>&1 || st=$?
[ "$st" -eq 4 ] && grep -q 'stale .*report.md' "$work/stale.out" \
  || { cat "$work/stale.out"; echo "    an edited report was not refused (exit $st)"; exit 1; }

# arguments and datasets are refused before anything runs
st=0; node "$bench" >/dev/null 2>&1 || st=$?
[ "$st" -eq 2 ] || { echo "    no command: exit $st, expected 2"; exit 1; }
st=0; node "$bench" run --suite nope --adapter bm25 >/dev/null 2>&1 || st=$?
[ "$st" -eq 2 ] || { echo "    unknown suite: exit $st, expected 2"; exit 1; }
st=0; node "$bench" run --suite end_to_end --adapter bm25 --dataset "$work" >"$work/ds.out" 2>&1 || st=$?
[ "$st" -eq 3 ] && grep -q 'is not a clone' "$work/ds.out" \
  || { cat "$work/ds.out"; echo "    a directory that is not the pinned dataset was not refused (exit $st)"; exit 1; }

# with the dataset reachable, a run without a model is recorded as fake and never reported
if git ls-remote --exit-code https://github.com/xmemory-ai/datasets HEAD >/dev/null 2>&1; then
  ds="$work/dataset"
  node "$bench" fetch --dir "$ds" >"$work/fetch.out" 2>&1 || { cat "$work/fetch.out"; exit 1; }
  grep -q '^end_to_end: 4 scenario(s), 52 write(s), 109 read(s)$' "$work/fetch.out" \
    || { cat "$work/fetch.out"; echo "    the pinned dataset does not hold the published counts"; exit 1; }
  node "$bench" run --suite end_to_end --adapter bm25 --llm fake --only corporate \
    --dataset "$ds" --out "$work/fake/runs" >"$work/run.out" 2>&1 || { cat "$work/run.out"; exit 1; }
  ls "$work/fake/runs/end_to_end/"*.json >/dev/null 2>&1 || { echo "    the run wrote no record"; exit 1; }
  node "$bench" report --runs-dir "$work/fake/runs" >/dev/null 2>&1 || exit 1
  grep -q '"excluded_fake_runs": 1' "$work/fake/report.json" \
    || { echo "    a fake run was not excluded from the report"; exit 1; }
  printf 'dirty\n' >>"$ds/README.md"
  st=0; node "$bench" run --suite end_to_end --adapter bm25 --llm fake --dataset "$ds" >"$work/dirty.out" 2>&1 || st=$?
  [ "$st" -eq 3 ] && grep -q 'local changes' "$work/dirty.out" \
    || { cat "$work/dirty.out"; echo "    an edited dataset was not refused (exit $st)"; exit 1; }
else
  echo "    note: github.com is not reachable; the fetch and fake-run checks did not run"
fi

# the page is derived from the same runs and holds in a real browser: every chart renders, every
# control does what it says, nothing widens a phone, and the page raises no error
st=0; node "$bench" page >/dev/null 2>&1 || st=$?
[ "$st" -eq 2 ] || { echo "    page without --out: exit $st, expected 2"; exit 1; }
# its stylesheet is compiled Tailwind, inlined: without the CLI the page is refused, never
# handed to a runtime in the reader's browser
st=0; MEMORY_BENCH_NODE_MODULES="$work/no-modules" node "$bench" page --out "$work/unstyled.html" >"$work/unstyled.out" 2>&1 || st=$?
[ "$st" -eq 5 ] && grep -q 'no Tailwind CLI' "$work/unstyled.out" && [ ! -e "$work/unstyled.html" ] \
  || { cat "$work/unstyled.out"; echo "    a page without its compiled stylesheet was not refused (exit $st)"; exit 1; }
if [ ! -x "$ROOT/node_modules/.bin/tailwindcss" ]; then
  [ -z "${CI:-}" ] || { echo "    no Tailwind CLI on CI: the page was not compiled"; exit 1; }
  echo "    note: node_modules is not installed; the page was not compiled or driven"
  exit 0
fi
node "$bench" page --out "$work/page/index.html" >/dev/null 2>&1 || { echo "    page did not render"; exit 1; }
# one page per term and their index, in every language, beside the benchmark page
for t in terms/index.html terms/paired-difference.html cs/terms/index.html cs/terms/micro-f1-and-accuracy.html; do
  [ -s "$work/page/$t" ] || { echo "    $t was not written"; exit 1; }
done
if grep -q 'tailwindcss/browser' "$work/page/index.html" || ! grep -q '<style data-tailwind>/\*! tailwindcss v4' "$work/page/index.html"; then
  echo "    the page does not carry its compiled Tailwind stylesheet"; exit 1
fi
# as majordomus.dev serves it: every library from the site's own origin, copied beside the page
node "$bench" page --site "$work/site" >/dev/null 2>&1 || { echo "    page --site did not render"; exit 1; }
[ -f "$work/site/benchmarks/memory/index.html" ] || { echo "    page --site wrote no benchmarks/memory/index.html"; exit 1; }
# (a canonical or alternate address names the site itself and loads nothing), and so do the
# term pages beside it
if grep -rEho '<(script|link)[^>]+(src|href)="https?://[^>]*>' "$work/site/benchmarks/memory" \
  | grep -Ev '^<link rel="(canonical|alternate)"' | grep -q .; then
  echo "    a page the site serves loads from another origin"; exit 1
fi
for lib in echarts flowbite alpine; do
  [ -s "$work/site/js/bench/$lib.min.js" ] || { echo "    page --site did not copy js/bench/$lib.min.js"; exit 1; }
done
# a bare directory has no site to join: no search and no sitemap, and it says so
grep -q 'data-site-search-open' "$work/site/benchmarks/memory/index.html" && { echo "    a bare --site page carries a search it was given nowhere"; exit 1; }
# into a built site (its homepage in each language and its sitemap, as site-build leaves them
# after Zola): each page carries that language's search once, the Czech pages live under /cs/
# with the site bar's links there, and every page joins the sitemap once, however often it runs
built="$work/built"; mkdir -p "$built/cs"
for l in en cs; do
  d="$built"; [ "$l" = en ] || d="$built/$l"
  printf '<html><body><nav><button type="button" data-site-search-open aria-controls="site-search">%s</button></nav><dialog id="site-search" data-index="/docs/index.json"></dialog><script defer src="https://majordomus.dev/js/search.js"></script></body></html>' \
    "search-$l" > "$d/index.html"
done
printf '<?xml version="1.0"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n</urlset>' > "$built/sitemap.xml"
node "$bench" page --site "$built" > "$work/built.out" 2>&1 || { cat "$work/built.out"; echo "    page --site into a built site failed"; exit 1; }
node "$bench" page --site "$built" >/dev/null 2>&1 || { echo "    a second page --site into a built site failed"; exit 1; }
[ -f "$built/cs/benchmarks/memory/terms/budget.html" ] || { echo "    the Czech term pages are not under /cs/benchmarks/memory/"; exit 1; }
[ ! -e "$built/benchmarks/memory/cs" ] || { echo "    the site build kept the file pair's cs/ folder"; exit 1; }
[ "$(grep -c 'search-cs' "$built/cs/benchmarks/memory/terms/budget.html")" = 1 ] || { echo "    a Czech page does not carry the Czech search once"; exit 1; }
[ "$(grep -c 'search-en' "$built/benchmarks/memory/index.html")" = 1 ] || { echo "    the English page does not carry the English search once"; exit 1; }
grep -q 'href="/cs/challenge/"' "$built/cs/benchmarks/memory/index.html" || { echo "    the Czech site bar does not lead to the Czech sections"; exit 1; }
grep -q '<a class="lang-switch[^"]*" href="/benchmarks/memory/"' "$built/cs/benchmarks/memory/index.html" || { echo "    the Czech page's switch does not take the English address"; exit 1; }
pages="$(find "$built/benchmarks/memory" "$built/cs/benchmarks/memory" -name '*.html' | wc -l | tr -d ' ')"
[ "$(grep -c '<loc>' "$built/sitemap.xml")" = "$pages" ] || { echo "    the sitemap lists $(grep -c '<loc>' "$built/sitemap.xml") pages, not the $pages written, once each"; exit 1; }
grep -q 'hreflang="cs" href="https://majordomus.dev/cs/benchmarks/memory/terms/budget.html"' "$built/sitemap.xml" || { echo "    a sitemap entry names no Czech alternate"; exit 1; }
if [ -d "$ROOT/node_modules/playwright" ] && curl -fsI --max-time 10 https://cdn.jsdelivr.net/npm/echarts@6.0.0/dist/echarts.min.js >/dev/null 2>&1; then
  out="$(node "$ROOT/scripts/lib/memory-bench/page.e2e.mjs" "$work/page/index.html" 2>&1)" \
    || { printf '%s\n' "$out"; echo "    the benchmark page failed in the browser"; exit 1; }
  # every term page, in every language, beside it
  terms="$(node "$ROOT/scripts/lib/memory-bench/terms.e2e.mjs" "$work/page" 2>&1)" \
    || { printf '%s\n' "$terms"; echo "    a term page failed in the browser"; exit 1; }
  case "$out" in
    NO-BROWSER*) [ -z "${CI:-}" ] || { echo "    no browser on CI: the page was not driven"; exit 1; }
                 echo "    note: no browser started; the page was not driven" ;;
  esac
elif [ -n "${CI:-}" ]; then
  echo "    playwright or the CDN is missing on CI: the page was not driven"; exit 1
else
  echo "    note: playwright or the CDN is unavailable; the page was not driven"
fi
