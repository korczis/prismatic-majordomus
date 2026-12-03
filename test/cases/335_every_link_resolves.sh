# majordomus-covers: script:scripts/ci/link-check
# Every link the site publishes resolves, decided offline: scripts/ci/link-check, exercised against
# a site and a git history this case builds, so the answer for each link is known before the check
# runs. Rule: project.every-link-and-control-is-tested.
#
# What is proved: a clean site passes and says how many links of each class it decided. Then each
# class fails with a finding that names the page and the link: an internal path with no file, a
# fragment its page does not carry, a blob link to an untracked file, a blob link to a directory, a
# commit outside the published history, a tag that does not exist, a host nothing can decide offline,
# javascript:, and a bare "#". A source a tracked benchmark record pins is decided; no other is. And a shallow clone refuses to report clean rather than skip what it
# cannot see.
#
# The fixture's topology composes a surface at /ref (ADR 0086): its pages are that surface's own and
# are not scanned — one of them carries a link to nowhere and the clean site still passes — while a
# site page's link INTO /ref is resolved against the composed files, a missing page and a missing
# fragment there being findings. The exemption is the topology's alone: undeclared, the same page is
# scanned and fails; with no topology the check refuses to decide (12).
. "$ROOT/test/lib.sh"
mj_runs python3 || skip "$(mj_runs_why python3)"
CHECK="$ROOT/scripts/ci/link-check"
REPO=https://github.com/owner/fixture

fresh() {
  F="$PWD/site-$1"; rm -rf "$F"; mkdir -p "$F/site/public/docs/guide" "$F/site/data/generated" "$F/docs"
  printf 'base_url = "https://example.test"\n' > "$F/site/config.toml"
  printf '{"repository_url": "%s"}\n' "$REPO" > "$F/site/data/generated/project.json"
  printf '# guide\n' > "$F/docs/GUIDE.md"
  mkdir -p "$F/docs/generated"
  printf '%s\n' '{"surfaces":[{"id":"app","kind":"static-directory","mount":"/","artifact":"site/public","availability":"published-only"},{"id":"ref","kind":"static-directory","mount":"/ref","artifact":"target/web/ref","availability":"both"}]}' > "$F/docs/generated/web.json"
  # the branch is named, not left to init.defaultBranch: the links below point at master
  git -C "$F" init -q -b master && git -C "$F" add -A && git -C "$F" -c user.name=t -c user.email=t@t commit -qm first
  FIRST="$(git -C "$F" rev-parse HEAD)"
  git -C "$F" tag v1.0.0
  cat > "$F/site/public/index.html" <<HTML
<!doctype html><html><head><link rel="canonical" href="https://example.test/"><link rel="stylesheet" href="https://example.test/app.css"></head>
<body><a href="#top" id="top">top</a><a href="https://example.test/docs/guide/#install">guide</a><a href="/docs/guide/">relative</a>
<a href="$REPO/blob/master/docs/GUIDE.md">source</a><a href="$REPO/tree/master/docs">docs</a><a href="$REPO/commit/$FIRST">commit</a>
<a href="$REPO/releases/tag/v1.0.0">release</a><a href="$REPO/compare/v1.0.0...master">compare</a></body></html>
HTML
  printf '<!doctype html><html><body><h2 id="install">install</h2><a href="https://example.test/">home</a></body></html>' > "$F/site/public/docs/guide/index.html"
  printf 'body{}' > "$F/site/public/app.css"
  # the composed surface: a page the site links into, by path and by fragment, and a page of its
  # own whose broken link is that surface's business, not the site's
  mkdir -p "$F/site/public/ref/api"
  printf '<!doctype html><html><body><a href="/nowhere-in-ref/">x</a></body></html>' > "$F/site/public/ref/index.html"
  printf '<!doctype html><html><body><h2 id="thing">thing</h2></body></html>' > "$F/site/public/ref/api/index.html"
  python3 - "$F/site/public/index.html" <<'PY3'
import sys
p = sys.argv[1]; s = open(p).read()
open(p, 'w').write(s.replace('</body>', '<a href="https://example.test/ref/api/#thing">reference</a></body>', 1))
PY3
  printf '<?xml version="1.0"?><urlset><url><loc>https://example.test/</loc></url><url><loc>https://example.test/docs/guide/</loc></url></urlset>' > "$F/site/public/sitemap.xml"
}
# the suite runs a case under `bash -e`, so an exit the case expects is captured, never left to abort it
run() { rc=0; MJ_ROOT="$F" "$CHECK" > out.txt 2>&1 || rc=$?; echo "$rc" > rc.txt; }
# expect_finding <exit> <pattern> <what>: the check exits so, and one FAIL line names the defect
expect_finding() {
  run
  [ "$(cat rc.txt)" = "$1" ] || { echo "    $3: expected exit $1, got $(cat rc.txt)"; cat out.txt; exit 1; }
  grep -E "$2" out.txt >/dev/null || { echo "    $3: no finding matching /$2/"; cat out.txt; exit 1; }
}
# break <name> <html>: a fresh fixture whose homepage carries one more link
# (python, not sed: the links carry every delimiter sed could use)
break_with() {
  fresh "$1"
  python3 - "$F/site/public/index.html" "$2" <<'PY2'
import sys
p, link = sys.argv[1], sys.argv[2]
s = open(p).read(); open(p, 'w').write(s.replace('</body>', link + '</body>', 1))
PY2
}

# ---------------------------------------------------------------- clean
fresh clean; run
[ "$(cat rc.txt)" = 0 ] || { echo "    a clean site did not pass"; cat out.txt; exit 1; }
expect_grep '^OK   links .* resolve: [0-9]+ internal, [0-9]+ fragment, 5 repository' out.txt

# ---------------------------------------------------------------- each class, broken
break_with internal '<a href="https://example.test/docs/missing/">x</a>'
expect_finding 10 'FAIL internal .*/docs/missing/ resolves to no file' 'an internal link with no page'
break_with relative '<a href="/nowhere/">x</a>'
expect_finding 10 'FAIL internal .*/nowhere/ resolves to no file' 'a root-relative link with no page'
break_with fragment '<a href="https://example.test/docs/guide/#uninstall">x</a>'
expect_finding 10 'FAIL fragment .*#uninstall, which /docs/guide/ does not carry' 'a fragment its page lacks'
break_with selffrag '<a href="#bottom">x</a>'
expect_finding 10 'FAIL fragment .*#bottom, which / does not carry' 'an in-page fragment that is missing'
break_with untracked "<a href=\"$REPO/blob/master/.ai/local/state.yaml\">x</a>"
expect_finding 10 'FAIL repository .*\.ai/local/state\.yaml is not a tracked file' 'a blob link to an untracked path'
break_with blobdir "<a href=\"$REPO/blob/master/docs\">x</a>"
expect_finding 10 'FAIL repository .*docs is a directory; the link is tree/, not blob/' 'a blob link to a directory'
break_with commit "<a href=\"$REPO/commit/0123456789abcdef0123456789abcdef01234567\">x</a>"
expect_finding 10 'FAIL repository .*is not in the history being published' 'a commit outside the history'
break_with tag "<a href=\"$REPO/releases/tag/v9.9.9\">x</a>"
expect_finding 10 'FAIL repository .*tag v9\.9\.9 does not exist' 'a release tag that does not exist'
break_with foreign '<a href="https://elsewhere.example/page">x</a>'
expect_finding 10 'FAIL refused .*elsewhere\.example cannot be decided offline' 'a host nothing decides offline'
break_with script '<a href="javascript:void(0)">x</a>'
expect_finding 10 'FAIL refused .*is not a link' 'a javascript: href'
break_with bare '<a href="#">x</a>'
expect_finding 10 'FAIL refused .*a bare "#" goes nowhere' 'a bare fragment'
fresh sitemap; sed -i.bak 's|</urlset>|<url><loc>https://example.test/gone/</loc></url></urlset>|' "$F/site/public/sitemap.xml"; rm -f "$F/site/public/sitemap.xml.bak"
expect_finding 10 'FAIL internal +/sitemap\.xml: https://example\.test/gone/ resolves to no file' 'a sitemap entry with no page'

# ---------------------------------------------------------------- an actions run, by provenance
# A run link is decided only when the publication's own data read that run from the forge: the
# evidence's run, and every run /trends/ draws (I4220). Any other run stays undecidable.
break_with norun "<a href=\"$REPO/actions/runs/999\">x</a>"
expect_finding 10 'FAIL refused .*actions/runs/999: a actions link cannot be decided offline' 'a run nothing published names'
break_with evrun "<a href=\"$REPO/actions/runs/777\">x</a>"
printf '{"run": {"id": 777}}\n' > "$F/site/data/evidence.json"; run
[ "$(cat rc.txt)" = 0 ] || { echo "    the evidence's own run was not decided"; cat out.txt; exit 1; }
break_with trendrun "<a href=\"$REPO/actions/runs/888\">x</a>"
printf '{"schema": "trends/v1", "runs": [{"run_id": 887}, {"run_id": 888}]}\n' > "$F/site/data/trends.json"; run
[ "$(cat rc.txt)" = 0 ] || { echo "    a run trends.json names was not decided"; cat out.txt; exit 1; }
break_with trendother "<a href=\"$REPO/actions/runs/999\">x</a>"
printf '{"schema": "trends/v1", "runs": [{"run_id": 888}]}\n' > "$F/site/data/trends.json"
expect_finding 10 'FAIL refused .*actions/runs/999: a actions link cannot be decided offline' 'a run trends.json does not name'
# only the series `scripts/pages trends` writes decides a run (I4207): the same runs in a file of
# another shape were read by nobody, so they decide nothing
break_with trendschema "<a href=\"$REPO/actions/runs/888\">x</a>"
printf '{"schema": "trends/v0", "runs": [{"run_id": 888}]}\n' > "$F/site/data/trends.json"
expect_finding 10 'FAIL refused .*actions/runs/888: a actions link cannot be decided offline' 'a run named by a series of another schema'
printf '[{"run_id": 888}]\n' > "$F/site/data/trends.json"
expect_finding 10 'FAIL refused .*actions/runs/888: a actions link cannot be decided offline' 'a run named by a series with no schema'

# ---------------------------------------------------------------- a cited source, by provenance
# A benchmark record git tracks (.ai/repo/benchmarks/*/report.json) pins the dataset it ran on, at
# its commit, and the paper its published figures quote: exactly those addresses are decided
# (I4975); another tree of the dataset, another paper, or a record git does not track decides none.
DS=https://github.com/other/datasets; DC=0123456789abcdef0123456789abcdef01234567
record() {
  mkdir -p "$F/.ai/repo/benchmarks/memory"
  printf '{"dataset":{"url":"%s","commit":"%s"},"published":[{"source":"arXiv 2604.27906 v3, table 8"}]}\n' "$DS" "$DC" \
    > "$F/.ai/repo/benchmarks/memory/report.json"
  if [ "${1:-}" != untracked ]; then
    git -C "$F" add .ai && git -C "$F" -c user.name=t -c user.email=t@t commit -qm record
  fi
}
break_with cited "<a href=\"$DS\">d</a><a href=\"$DS/tree/$DC\">t</a><a href=\"https://arxiv.org/abs/2604.27906\">p</a>"
record; run
[ "$(cat rc.txt)" = 0 ] || { echo "    the sources a tracked record pins were not decided"; cat out.txt; exit 1; }
expect_grep '3 cited' out.txt
break_with citedtree "<a href=\"$DS/tree/master\">x</a>"; record
expect_finding 10 'FAIL refused .*other/datasets/tree/master is on the forge but not this repository' 'another tree of the cited dataset'
break_with citedpaper '<a href="https://arxiv.org/abs/2604.00001">x</a>'; record
expect_finding 10 'FAIL refused .*arxiv\.org cannot be decided offline' 'a paper the record does not quote'
break_with citeduntracked '<a href="https://arxiv.org/abs/2604.27906">x</a>'; record untracked
expect_finding 10 'FAIL refused .*arxiv\.org cannot be decided offline' 'a source named only by an untracked record'

# ---------------------------------------------------------------- the composed surface
fresh composed; run
[ "$(cat rc.txt)" = 0 ] || { echo "    a clean site with a composed surface did not pass"; cat out.txt; exit 1; }
expect_grep 'the 2 page\(s\) under /ref/ are composed surfaces' out.txt
break_with intoref '<a href="https://example.test/ref/missing/">x</a>'
expect_finding 10 'FAIL internal .*/ref/missing/ resolves to no file' 'a site link into the composed mount with no page there'
break_with reffrag '<a href="https://example.test/ref/api/#nothing">x</a>'
expect_finding 10 'FAIL fragment .*#nothing, which /ref/api/ does not carry' 'a site link to a fragment the composed page lacks'
fresh undeclared
printf '%s\n' '{"surfaces":[{"id":"app","kind":"static-directory","mount":"/","artifact":"site/public","availability":"published-only"}]}' > "$F/docs/generated/web.json"
expect_finding 10 'FAIL internal +/ref/: /nowhere-in-ref/ resolves to no file' 'a page under a mount the topology does not compose is scanned'
fresh notopology; rm "$F/docs/generated/web.json"
expect_finding 12 'web.json is missing' 'no topology to tell the site from a composed surface'

# ---------------------------------------------------------------- a shallow clone cannot decide
fresh deep; git -C "$F" -c user.name=t -c user.email=t@t commit -q --allow-empty -m second
S="$PWD/shallow"; rm -rf "$S"; git clone -q --depth 1 "file://$F" "$S"
cp -R "$F/site/public" "$S/site/"; cp "$F/site/data/generated/project.json" "$S/site/data/generated/"
rc=0; MJ_ROOT="$S" "$CHECK" > out.txt 2>&1 || rc=$?
[ "$rc" = 12 ] || { echo "    a shallow clone reported exit $rc instead of refusing (12)"; cat out.txt; exit 1; }
# The refusal must say it could not decide and name the remedy. Asserted on those two rather
# than on the whole sentence: the message now names which half the clone lacks (history, tags,
# or both), because a `--depth 1` clone is missing both and only the depth used to be reported.
expect_grep 'cannot be decided' out.txt
expect_grep 'fetch-depth: 0' out.txt
# and it must not deny what it could not see: tags are absent from this clone, not from the repo
# `if`, not `grep ... && { ... }`: the good case is grep finding nothing, and under `set -e` that
# compound returns non-zero and takes the case down exactly when it is passing.
if grep -q 'does not exist' out.txt; then
  echo "    the refusal also denied a tag it was never given"; cat out.txt; exit 1
fi
