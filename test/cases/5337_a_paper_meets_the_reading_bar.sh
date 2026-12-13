# majordomus-covers: none
# majordomus-skip-runs-in: ui
# majordomus-timeout: 2400
# project.a-paper-meets-the-reading-bar (I5176, owner order 2026-12-13): every paper build
# directory under .ai/repo/papers/ builds, walks clean at 1280 and 390 px in English and Czech,
# keeps its figures' house style and its typography; and the walk and the typography check each
# refuse a deliberately broken copy of the built page, so the bar is proved able to fail.
#
# The paper is copied into the fixture and built there (PAPER_OUT), so nothing is written into
# the checkout. It needs a browser: the ui job runs it (majordomus-skip-runs-in: ui), where a
# skip is a failure; locally it skips when the paper's node_modules are absent.
. "$ROOT/test/lib.sh"
if [ -n "${CI:-}" ] && [ "${MAJORDOMUS_RUNS_IN:-}" != ui ]; then
  skip "papers are walked in the ui job (--runs-in ui), not in this CI run"
fi
mj_runs node || skip "$(mj_runs_why node)"

found=0
for dir in "$ROOT"/.ai/repo/papers/*/; do
  [ -f "$dir/check.mjs" ] || continue
  found=1
  name="$(basename "$dir")"
  work="$T/$name"
  mkdir -p "$work"
  # the sources, without the installed packages; those are linked, or installed in CI
  (cd "$dir" && tar cf - --exclude node_modules .) | (cd "$work" && tar xf -)
  if [ -d "$dir/node_modules/playwright" ]; then
    ln -s "$dir/node_modules" "$work/node_modules"
  elif [ -n "${CI:-}" ]; then
    (cd "$work" && npm ci --no-audit --no-fund >/dev/null 2>&1) \
      || { echo "    npm ci failed for $name"; exit 1; }
  else
    skip "the paper $name has no node_modules (npm ci in $dir), so it was not walked"
  fi
  out="$T/out-$name/"
  # load.mjs finds the repository root (the translation memory) from ROOT_DIR when it is copied
  export PAPER_ROOT="$ROOT/" PAPER_OUT="$out"
  unset PAPER_ALLOW_MISSING PAPER_ROUTES PAPER_URL PAPER_SKIP_BUILD
  (cd "$work" && node check.mjs) > "$T/check-$name.log" 2>&1 \
    || { echo "    the paper $name does not meet the bar:"; tail -40 "$T/check-$name.log" | sed 's/^/      /'; exit 1; }
  grep -q 'PASS paper' "$T/check-$name.log" || { echo "    $name: check printed no PASS"; exit 1; }

  # the proof: a broken copy of the page must be refused
  mkdir -p "$T/broken-$name"
  cp "$out/index.html" "$T/broken-$name/index.html"
  node -e '
    const fs = require("fs"); const f = process.argv[1]; let h = fs.readFileSync(f, "utf8");
    h = h.replace("</head>", "<style>.prose p{font-size:12px!important;color:#9aa3ad!important}</style></head>");
    h = h.replace("</body>", "<script>window.addEventListener(\"load\",()=>{throw new Error(\"broken fixture\")})</script></body>");
    fs.writeFileSync(f, h);' "$T/broken-$name/index.html"
  export PAPER_OUT="$T/broken-$name/" PAPER_ROUTES="home,ch-problem"
  if (cd "$work" && node walk.mjs) > "$T/broken-walk.log" 2>&1; then
    echo "    the walk accepted a page that throws on load"; exit 1
  fi
  grep -q 'broken fixture' "$T/broken-walk.log" || { echo "    the walk failed, but not on the thrown error:"; tail -5 "$T/broken-walk.log"; exit 1; }
  if (cd "$work" && node typo-check.mjs) > "$T/broken-typo.log" 2>&1; then
    echo "    the typography check accepted 12 px grey body text"; exit 1
  fi
  grep -q 'body text at 12px' "$T/broken-typo.log" || { echo "    the typography check failed, but not on the body text:"; tail -5 "$T/broken-typo.log"; exit 1; }
  grep -q 'contrast' "$T/broken-typo.log" || { echo "    the typography check did not report the contrast"; exit 1; }
  unset PAPER_ROUTES
done
[ "$found" = 1 ] || { echo "    no paper build directory under .ai/repo/papers"; exit 1; }
