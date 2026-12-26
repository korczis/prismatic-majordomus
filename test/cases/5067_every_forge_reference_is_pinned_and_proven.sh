# majordomus-covers: script:scripts/ci/link-check
# majordomus-skip-runs-in: site
# Every forge reference the site prints goes through one component and is either proved or
# published as text that says why (I4298, site/templates/source-links.html).
#
#   1. link-check decides the pull request and line forms offline: a pull/<n> the build's
#      delivery data does not name as a merge, and a #L<n> past the end of its file, are findings
#      naming the link; one the data names, and a line the file holds, pass; with no delivery data
#      no pull request is proved; the build's own reading (build.json `delivery`) is preferred;
#   2. `link-check --settle` turns every <a data-forge> the build cannot prove into a
#      <span data-unresolved-link> carrying the finding as its reason, writes every unresolved
#      reference to /unresolved-links.json, and leaves a hand-written link alone, so the check
#      that follows still refuses it; after settling, the check passes and prints the
#      unresolved-link report;
#   3. the real templates, rendered by Zola: a clean build links commits, pull requests and files
#      at the built commit; a dirty build, and a build of an unknown commit, emit no blob/, tree/,
#      commit/, pull/ or compare/ link on any page a template makes, the footer included, and render
#      the references as text with the reason; the homepage says in words that the commit is
#      unknown; the changelog and the homepage name the release pointer's path and the commit it
#      was read at, from the published branch or from the release record, whichever named the
#      release the page offers.
. "$ROOT/test/lib.sh"
mj_runs python3 || skip "$(mj_runs_why python3)"
CHECK="$ROOT/scripts/ci/link-check"
REPO=https://github.com/owner/fixture

# ---------------------------------------------------------------- the fixture
fresh() {
  F="$PWD/site-$1"; rm -rf "$F"; mkdir -p "$F/site/public" "$F/site/data/generated" "$F/docs" "$F/docs/generated"
  printf 'base_url = "https://example.test"\n' > "$F/site/config.toml"
  printf '{"repository_url": "%s"}\n' "$REPO" > "$F/site/data/generated/project.json"
  printf 'one\ntwo\nthree\n' > "$F/docs/GUIDE.md"
  printf '%s\n' '{"surfaces":[{"id":"app","kind":"static-directory","mount":"/","artifact":"site/public","availability":"published-only"}]}' > "$F/docs/generated/web.json"
  git -C "$F" init -q -b master && git -C "$F" add -A && git -C "$F" -c user.name=t -c user.email=t@t commit -qm first
  FIRST="$(git -C "$F" rev-parse HEAD)"
  # the delivery data names pull request 7 as the merge of an issue, and no other
  printf '{"schema":1,"issues":[{"issue":"I0001","merged":{"commit":"%s","pull_request":7}}]}\n' "$FIRST" \
    > "$F/site/data/generated/delivery.json"
  cat > "$F/site/public/index.html" <<HTML
<!doctype html><html><body>
<a data-forge="commit" href="$REPO/commit/$FIRST" class="u">first</a>
<a data-forge="pull" href="$REPO/pull/7" class="u" title="the pull request that merged it">#7</a>
<a data-forge="line" href="$REPO/blob/$FIRST/docs/GUIDE.md#L3" class="u">GUIDE.md:3</a>
<span data-forge="commit" data-unresolved-link="commit/next" title="not linked: next names no commit" class="u">next</span>
</body></html>
HTML
}
add_link() {
  python3 - "$F/site/public/index.html" "$1" <<'PY'
import sys
p, link = sys.argv[1], sys.argv[2]
s = open(p).read(); open(p, 'w').write(s.replace('</body>', link + '\n</body>', 1))
PY
}
run() { rc=0; MJ_ROOT="$F" "$CHECK" "$@" > out.txt 2>&1 || rc=$?; }
want() { [ "$rc" = "$1" ] || { echo "    $2: expected exit $1, got $rc"; cat out.txt; exit 1; }; }

# ---------------------------------------------------------------- 1. decided offline
fresh clean; run; want 0 'a site whose pull request and line the data and the file prove'
expect_grep '1 reference\(s\) rendered as text, not linked' out.txt || exit 1
expect_grep 'UNRESOLVED +1  next names no commit' out.txt || exit 1

fresh pull; add_link "<a data-forge=\"pull\" href=\"$REPO/pull/8\">#8</a>"; run
want 10 'a pull request the delivery data does not name'
expect_grep "FAIL repository .*pull/8: #8 is not a pull request site/data/generated/delivery.json names as the merge of an issue" out.txt || exit 1

fresh line; add_link "<a data-forge=\"line\" href=\"$REPO/blob/$FIRST/docs/GUIDE.md#L4\">x</a>"; run
want 10 'a line past the end of its file'
expect_grep "FAIL repository .*GUIDE.md#L4: line 4 is past the end of docs/GUIDE.md, which holds 3 line\(s\)" out.txt || exit 1
fresh range; add_link "<a href=\"$REPO/blob/master/docs/GUIDE.md#L2-L9\">x</a>"; run
want 10 'a line range that ends past its file'
expect_grep 'line 9 is past the end of docs/GUIDE.md' out.txt || exit 1

fresh nodata; rm "$F/site/data/generated/delivery.json"; run
want 10 'a pull request with no delivery data to prove it'
expect_grep 'no delivery data names the merged pull requests, so #7 cannot be proved' out.txt || exit 1

# the build's own reading wins over the committed projection: it names 8, the projection does not
fresh buildfirst; add_link "<a data-forge=\"pull\" href=\"$REPO/pull/8\">#8</a>"
printf '{"schema":1,"delivery":{"issues":[{"issue":"I0002","merged":{"pull_request":8}}]}}\n' > "$F/site/public/build.json"
run; want 10 'the build reading names 8 and not 7'
expect_grep 'pull/7: #7 is not a pull request site/public/build.json names' out.txt || exit 1
expect_no_grep 'pull/8:' out.txt || exit 1

# ---------------------------------------------------------------- 2. settled into text, and reported
fresh settle
add_link "<a data-forge=\"commit\" href=\"$REPO/commit/0123456789abcdef0123456789abcdef01234567\" class=\"u\">gone</a>"
add_link "<a data-forge=\"pull\" href=\"$REPO/pull/8\" class=\"u\" title=\"the pull request that merged it\">#8</a>"
add_link "<a data-forge=\"line\" href=\"$REPO/blob/$FIRST/docs/GUIDE.md#L40\" class=\"u\">GUIDE.md:40</a>"
run --settle; want 0 'settling'
expect_grep 'settled 3 forge reference\(s\) the build cannot prove into text; 4 unresolved reference\(s\) listed in /unresolved-links.json' out.txt || exit 1
P="$F/site/public/index.html"
expect_no_grep 'href="[^"]*(0123456789abcdef|pull/8|#L40)' "$P" || exit 1
expect_grep "<span data-forge=\"pull\" data-unresolved-link=\"$REPO/pull/8\" title=\"not linked: #8 is not a pull request" "$P" || exit 1
expect_grep 'data-unresolved-link="[^"]*#L40" title="not linked: line 40 is past the end of docs/GUIDE.md[^"]*" class="u">GUIDE.md:40</span>' "$P" || exit 1
# what was proved stays a link
expect_grep "<a data-forge=\"pull\" href=\"$REPO/pull/7\"" "$P" || exit 1
expect_grep "<a data-forge=\"line\" href=\"$REPO/blob/$FIRST/docs/GUIDE.md#L3\"" "$P" || exit 1
python3 -I - "$F/site/public/unresolved-links.json" <<'PY' || exit 1
import json, sys
r = json.load(open(sys.argv[1]))
assert r['schema'] == 'unresolved-links/v1', r
assert r['count'] == 4 == len(r['references']), r
kinds = sorted(u['kind'] for u in r['references'])
assert kinds == ['commit', 'commit', 'line', 'pull'], kinds
assert all(u['page'] == '/' and u['reason'] for u in r['references']), r
PY
run; want 0 'the settled site'
expect_grep '4 reference\(s\) rendered as text, not linked' out.txt || exit 1
# settling twice changes nothing
cp "$P" before.html; run --settle; want 0 'settling again'; cmp -s before.html "$P" || { echo "    a second settle changed the page"; exit 1; }

# a hand-written link is decided, never settled: it still fails the check
fresh hand; add_link "<a href=\"$REPO/pull/8\">#8</a>"
run --settle; want 0 'settling a page with a hand-written link'
expect_grep "href=\"$REPO/pull/8\"" "$F/site/public/index.html" || exit 1
run; want 10 'a hand-written pull link after settling'

# ---------------------------------------------------------------- 3. the real templates
if ! mj_zola_ready "$ROOT"; then
  [ "${CI:-}" != true ] || { echo "    zola is absent on CI, where the site cases must run"; exit 1; }
  skip "$(mj_zola_why "$ROOT"); the templates were not rendered"
fi
mj_runs jq || skip "$(mj_runs_why jq)"
SITE_REPO="$(jq -r .repository_url "$ROOT/site/data/generated/project.json")"
COMMIT="$(git -C "$ROOT" rev-parse HEAD)"
PUBSHA=0123456789abcdef0123456789abcdef01234567
REL_PUB="{\"version\":\"1.5.0\",\"tag\":\"v1.5.0\",\"published_at\":\"2026-12-04T06:15:14Z\",\"notes_url\":\"$SITE_REPO/releases/tag/v1.5.0\",\"url\":\"https://example.test/releases/v1.5.0.json\",\"source\":\"published\",\"record\":\"1.5.0\",\"published\":\"1.5.0\",\"published_from\":\"origin/gh-pages@$PUBSHA\"}"
REL_REC="{\"version\":\"1.5.0\",\"tag\":\"v1.5.0\",\"published_at\":\"2026-12-04T06:15:14Z\",\"notes_url\":\"$SITE_REPO/releases/tag/v1.5.0\",\"url\":\"https://example.test/releases/v1.5.0.json\",\"source\":\"record\",\"record\":\"1.5.0\",\"published\":null,\"published_from\":null}"
mkdir -p S
( cd "$ROOT/site" && tar cf - --exclude ./public . ) | ( cd S && tar xf - )
mkdir -p S/static/js; : > S/static/app.css; : > S/static/kit.css
for js in "$ROOT"/site/*.js; do cp "$js" S/static/js/; done
render() {   # <out> <dirty> <release json> [commit]
  printf '{"schema":1,"commit":"%s","commit_time":"2026-12-05T12:00:00+00:00","dirty":%s,"surfaces":[],"snapshots":[],"release":%s}\n' \
    "${4:-$COMMIT}" "$2" "$3" > S/data/build.json
  ( cd S && zola build --force --output-dir "../$1" ) > "$1.log" 2>&1 || { tail -20 "$1.log"; echo "    zola could not render the site copy"; exit 1; }
}
ISSUE="$(jq -r '[.issues[] | select((.evidence // []) | map(.commit // "" | test("^[0-9a-f]{7,40}$")) | any)][0].id' "$ROOT/site/data/generated/plan.json")"
ILOW="$(printf '%s' "$ISSUE" | tr 'A-Z' 'a-z')"

# card <page> <key>: one card of the homepage's trust strip
card() {
  python3 -I - "$1" "$2" <<'PY'
import re, sys
m = re.search(r'<div\b[^>]*\bdata-trust-key="%s"[^>]*>.*?</div>' % re.escape(sys.argv[2]), open(sys.argv[1], encoding='utf-8').read(), re.S)
print(m.group(0) if m else '')
PY
}
# no_forge <out> <reason>: no page of the build links into the forge at a commit, a pull request, a
# file, a directory or a comparison. Left out are committed content's own links, which no template
# makes: the placeholder, which scripts/site-build answers (case 535), and an absolute URL somebody
# wrote in Markdown, which Zola marks rel="external".
no_forge() {
  local left
  left="$(grep -rnoE "<a [^>]*href=\"$SITE_REPO/(blob|tree|commits?|pull|compare)/[^\"]*\"" "$1" --include=index.html \
    | grep -v -e '/@source-ref@/' -e '<a rel="external"' | head -5 || true)"
  [ -z "$left" ] || { echo "    the $1 build still links into the forge: $left"; exit 1; }
  expect_grep "<span data-forge=\"commit\" data-unresolved-link=\"commit/[^\"]*\" title=\"not linked: $2\"" "$1/index.html" || exit 1
}

render clean false "$REL_PUB"
expect_grep "data-forge=\"file\" href=\"$SITE_REPO/blob/$COMMIT/\\.ai/repo/project/issues/$ISSUE\\.yaml\"" "clean/plan/$ILOW/index.html" || exit 1
expect_grep "<a data-forge=\"commit\" href=\"$SITE_REPO/commit/[0-9a-f]{7,40}\"" "clean/plan/$ILOW/index.html" || exit 1
expect_grep "<a data-forge=\"pull\" href=\"$SITE_REPO/pull/[0-9]+\"" clean/roadmap/index.html || exit 1
expect_grep "data-observed-commit=\"$COMMIT\"><a data-forge=\"commit\" href=\"$SITE_REPO/commit/$COMMIT\"" clean/roadmap/index.html || exit 1
expect_grep "<a data-forge=\"commit\" href=\"$SITE_REPO/commit/[0-9a-f]+\"" clean/changelog/index.html || exit 1
expect_grep "data-release-pointer=\"published\" data-release-pointer-path=\"releases/latest.json\" data-release-pointer-commit=\"$PUBSHA\"" clean/changelog/index.html || exit 1
expect_grep "read from <code class=\"font-mono\">releases/latest.json</code> on <code class=\"font-mono\">origin/gh-pages</code> at <code class=\"font-mono\">${PUBSHA:0:11}</code>" clean/changelog/index.html || exit 1
# the homepage names the same pointer in the card that offers the release, and links its commit
card clean/index.html release > card.txt
expect_grep "data-release-pointer=\"published\" data-release-pointer-path=\"releases/latest.json\" data-release-pointer-commit=\"$PUBSHA\"" card.txt || exit 1
expect_grep "releases/latest.json</code> on <code class=\"font-mono\">origin/gh-pages</code> at <code class=\"font-mono\">${PUBSHA:0:11}</code>" card.txt || exit 1
card clean/index.html commit > card.txt
expect_grep "<a data-forge=\"commit\" href=\"$SITE_REPO/commit/$COMMIT\"[^>]*>${COMMIT:0:7}</a>" card.txt || exit 1
# an entity's file references link through the component; a session's commits do too
grep -rqE "data-forge=\"file\" href=\"$SITE_REPO/(blob|tree)/$COMMIT/" clean/rules clean/adrs \
  || { echo "    no entity page links a referenced file through the component"; exit 1; }
grep -rqE "data-forge=\"commit\" href=\"$SITE_REPO/commit/" clean/sessions \
  || { echo "    no session page links its commits through the component"; exit 1; }
# no page of the converted templates names a branch, not even where the data hands it one
# (the changelog's decisions arrive as blob/master URLs and are linked at the built commit)
on_master="$(cd clean && grep -rlE "$SITE_REPO/(blob|tree)/master/" roadmap changelog plan sessions rules adrs doctrines --include=index.html | head -3 || true)"
[ -z "$on_master" ] || { echo "    a converted page links a source file on master: $on_master"; exit 1; }

render dirty true "$REL_REC"
no_forge dirty 'this site was built with uncommitted changes, which no commit holds'
expect_grep "data-forge=\"file\" data-unresolved-link=\"blob/\\.ai/repo/project/issues/$ISSUE\\.yaml\" title=\"not linked: this site was built with uncommitted changes, which no commit holds\"" "dirty/plan/$ILOW/index.html" || exit 1
expect_grep "data-observed-commit=\"$COMMIT\"><span data-forge=\"commit\" data-unresolved-link=\"commit/$COMMIT\" title=\"not linked: this site was built with uncommitted changes" dirty/roadmap/index.html || exit 1
# the URL form answers the build's own record, which says why
expect_grep 'href="https://majordomus.dev/build.json"' dirty/changelog/index.html || exit 1
expect_grep "data-release-pointer=\"record\" data-release-pointer-path=\"site/data/registry/distribution.json\" data-release-pointer-commit=\"$COMMIT\"" dirty/changelog/index.html || exit 1
expect_grep '\(with uncommitted changes\)</span>' dirty/changelog/index.html || exit 1
# the homepage: the commit as text with the reason, and the release record as the pointer it cites
card dirty/index.html commit > card.txt
expect_grep "<span data-forge=\"commit\" data-unresolved-link=\"commit/$COMMIT\"[^>]*>${COMMIT:0:7}</span>" card.txt || exit 1
expect_grep 'with uncommitted changes' card.txt || exit 1
card dirty/index.html release > card.txt
expect_grep "data-release-pointer=\"record\" data-release-pointer-path=\"site/data/registry/distribution.json\" data-release-pointer-commit=\"$COMMIT\"" card.txt || exit 1
# a pull request the delivery data does name is no link either
expect_grep '<span data-forge="pull" data-unresolved-link="pull/[0-9]+" title="not linked: this site was built with uncommitted changes' dirty/roadmap/index.html || exit 1

# a checkout without git records the commit "unknown": no link, and the page says why in words. The
# record is also ahead of what is published here, so the record, not latest.json, named the release
render unknown false "$(printf '%s' "$REL_PUB" | jq -c '.source = "record" | .published = "1.4.0"')" unknown
no_forge unknown 'the commit this site was built from is unknown'
card unknown/index.html commit > card.txt
expect_grep '>the commit this site was built from is unknown</dd>' card.txt || exit 1
card unknown/index.html release > card.txt
expect_grep 'data-release-pointer="record"' card.txt || exit 1
expect_no_grep '1\.4\.0' card.txt || exit 1
exit 0
