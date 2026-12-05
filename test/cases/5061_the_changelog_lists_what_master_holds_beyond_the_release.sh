# majordomus-covers: none
# The changelog lists what master holds beyond the newest release, even when no executable
# measured the delta (I5084).
#
# On 2026-12-05 https://majordomus.dev/changelog/ said, under "Since the last deploy",
# "Unknown: the executable could not measure the public contract: majordomus-cli: run: just
# build ... or set MAJORDOMUS_BIN", and the 30 commits on master after v1.5.0 were on no page:
# the Pages step looked for an artifact no master run keeps, and the record listed nothing
# without it. scripts/site-build now adds `unreleased` to every since-deploy record, read from
# git alone (the newest release site/data/generated/changelog.json names whose commit is an
# ancestor of the built one), and site/templates/partials/since-deploy.html renders it as
# "On master, not released", apart from the released versions.
#
# The fixture is a real repository with a real history and an executable that cannot run:
#
#   P   the commit the previous deployment was built from
#   R   feat, the release v0.3.0 is cut here (named by the committed changelog projection)
#   A   fix naming I0042 (recorded) and I0099 (not recorded)
#   M   a merge of a side branch carrying B (docs)
#   C   chore, the built commit
#
#   1. the delta is unknown and says why in a visitor's words, never a build instruction;
#   2. the record lists A, B and C after v0.3.0 and nothing at or before R, counts M as a merge;
#   3. the page lists them in their own section, each linked to its commit at its full SHA and
#      to the issue page its subject names only when the issue is recorded, and keeps R and P
#      out of it;
#   4. without a changelog projection, or with a release outside the built history, the section
#      says why and lists nothing;
#   5. the Pages workflow hands the since step the executable the run built, before the step.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || { echo "    jq is not installed"; exit 1; }
mj_zola_ready "$ROOT" || skip "$(mj_zola_why "$ROOT")"
BUILD="$ROOT/scripts/site-build"
PARTIAL="$ROOT/site/templates/partials/since-deploy.html"
[ -x "$BUILD" ] && [ -f "$PARTIAL" ] || { echo "    a unit of the mechanism is missing"; exit 1; }
S="$(mktemp -d "${TMPDIR:-/tmp}/mj-5061.XXXXXX")"; trap 'rm -rf "$S"' EXIT
fail() { printf '    %s\n' "$*"; exit 1; }
# an executable that cannot measure anything, as on the runner that found no artifact
printf '#!/bin/sh\necho "majordomus-cli:   run: just build   (cargo build --locked), or set MAJORDOMUS_BIN" >&2\nexit 12\n' > "$S/broken"
chmod +x "$S/broken"
MAJORDOMUS_BIN="$S/broken"; MAJORDOMUS_NO_BUILD=1; export MAJORDOMUS_BIN MAJORDOMUS_NO_BUILD
REPO_URL="https://github.com/example/fixture"

# ---------------------------------------------------------------- the history
mkdir -p .ai/repo/project/issues site/data/generated docs
printf 'id: I0042\ntitle: A recorded issue\n' > .ai/repo/project/issues/I0042.yaml
echo "# Guide" > docs/GUIDE.md
git add -A >/dev/null && git commit -qm "chore(fixture): the tree the previous deployment was built from"
P="$(git rev-parse HEAD)"
echo "released" >> docs/GUIDE.md
git add -A >/dev/null && git commit -qm "feat(guide): the released feature"
R="$(git rev-parse HEAD)"
jq -n --arg r "$R" '{schema: 1, current: "0.3.0", sections: [
  {version: "0.3.0", tag: "v0.3.0", unreleased: false, commit: $r, groups: []},
  {version: "0.2.0", tag: "v0.2.0", unreleased: false, commit: null, groups: []}]}' \
  > site/data/generated/changelog.json
echo "fixed" >> docs/GUIDE.md
git add -A >/dev/null && git commit -qm "fix(guide): mend the guide (I0042, I0099)"
A="$(git rev-parse HEAD)"
git checkout -qb side
echo "side" > docs/SIDE.md
git add -A >/dev/null && git commit -qm "docs(side): a page from a side branch"
B="$(git rev-parse HEAD)"
git checkout -q - && git merge -q --no-ff -m "Merge branch side" side
M="$(git rev-parse HEAD)"
echo "tidy" >> docs/GUIDE.md
git add -A >/dev/null && git commit -qm "chore(guide): tidy"
C="$(git rev-parse HEAD)"

# render <record> -> the HTML of a fixture page that includes the partial over that record
render() {
  local site; site="$(mktemp -d "$S/site.XXXXXX")"
  mkdir -p "$site/templates/partials" "$site/content" "$site/data"
  printf 'base_url = "https://fixture.test"\n[extra]\nrepository_url = "%s"\n' "$REPO_URL" > "$site/config.toml"
  cp "$PARTIAL" "$site/templates/partials/since-deploy.html"
  printf '{%% include "partials/since-deploy.html" %%}\n' > "$site/templates/page.html"
  printf '+++\ntitle = "changelog"\n+++\n' > "$site/content/changelog.md"
  cp "$1" "$site/data/since-deploy.json"
  ( cd "$site" && zola build >/dev/null 2>&1 ) || { echo "    zola could not build the fixture page" >&2; return 1; }
  # one list item per line, so that an entry and its links are read together
  awk '{ gsub(/<\/li>/, "</li>\n"); printf "%s ", $0 } END { print "" }' "$site/public/changelog/index.html"
}

# ---------------------------------------------------------------- 1. unknown, in a visitor's words
expect_exit 0 "$BUILD" --since-deploy "$PWD" "$S/rec.json" --previous-commit "$P" || exit 1
[ "$(jq -r .state "$S/rec.json")" = unknown ] || fail "a broken executable measured a delta: $(jq -c . "$S/rec.json")"
reason="$(jq -r .reason "$S/rec.json")"
case "$reason" in
  *"just build"*|*cargo*|*MAJORDOMUS_BIN*|*majordomus-cli:*) fail "the page is handed a build instruction as its reason: $reason" ;;
esac
printf '%s' "$reason" | grep -q 'executable' || fail "the reason does not say what was missing: $reason"

# ---------------------------------------------------------------- 2. the record: after R, nothing at or before it
[ "$(jq -r '.unreleased.since.tag' "$S/rec.json")" = v0.3.0 ] \
  || fail "the unreleased commits are not counted from v0.3.0: $(jq -c .unreleased "$S/rec.json")"
[ "$(jq -r '.unreleased.since.commit' "$S/rec.json")" = "$R" ] || fail "the release is not named by its commit"
listed="$(jq -r '[.unreleased.commits[].commit] | sort | join(" ")' "$S/rec.json")"
want="$(printf '%s\n' "$A" "$B" "$C" | sort | tr '\n' ' ' | sed 's/ $//')"
[ "$listed" = "$want" ] || fail "the unreleased commits are not exactly A, B and C: $listed"
[ "$(jq -r '.unreleased.merges' "$S/rec.json")" = 1 ] || fail "the merge is not counted as the one merge"
[ "$(jq -r --arg a "$A" '.unreleased.commits[] | select(.commit == $a) | .issues | join(" ")' "$S/rec.json")" = I0042 ] \
  || fail "A does not name exactly the recorded issue I0042"
[ "$(jq -r '.unreleased.reason' "$S/rec.json")" = null ] || fail "a known list carries a reason"

# ---------------------------------------------------------------- 3. the page: its own section, linked
render "$S/rec.json" > "$S/page.html" || exit 1
grep -qF 'data-since-deploy="unknown"' "$S/page.html" || fail "the delta section does not say it is unknown"
grep -qF 'data-unreleased="known"' "$S/page.html" || fail "the page has no section of unreleased commits"
grep -qF 'On master, not released' "$S/page.html" || fail "the section is not headed On master, not released"
grep -qF 'data-unreleased-since="v0.3.0"' "$S/page.html" || fail "the section does not name v0.3.0"
grep -qF 'href="#0-3-0"' "$S/page.html" || fail "the section does not link the released version's own section"
# the unreleased section stands apart: it opens after the delta's section has closed
awk '/id="since-deploy"/{d=1} d && /<\/section>/{closed=1} /id="unreleased-on-master"/{print (closed ? "apart" : "inside"); exit}' \
  "$S/page.html" | grep -qx apart || fail "the unreleased commits are inside the delta's section"
for c in "$A" "$B" "$C"; do
  line="$(grep -F "data-unreleased-commit=\"$c\"" "$S/page.html")" || fail "the page does not list $c"
  printf '%s' "$line" | grep -qF "href=\"$REPO_URL/commit/$c\"" || fail "$c is not linked to its commit at its SHA: $line"
  printf '%s' "$line" | grep -qF 'data-unreleased-label' || fail "$c is not labelled not released"
done
grep -F "data-unreleased-commit=\"$A\"" "$S/page.html" | grep -qF 'href="https://fixture.test/plan/i0042/"' \
  || fail "the recorded issue I0042 is not linked to its page"
! grep -qF 'data-unreleased-issue="I0099"' "$S/page.html" || fail "an issue nobody recorded is linked"
for c in "$R" "$P" "$M"; do
  ! grep -qF "data-unreleased-commit=\"$c\"" "$S/page.html" || fail "the page lists $c, which is released or a merge, as unreleased"
done
! grep -qF 'the released feature' "$S/page.html" || fail "the released commit's subject is among the unreleased"
grep -qF '1 merge commit(s)' "$S/page.html" || fail "the page does not say the merge is not listed"
! grep -qF 'data-movement=' "$S/page.html" || fail "an unknown delta lists movements"

# ---------------------------------------------------------------- 4. why, when it cannot be stated
# no changelog projection at the built commit
git rm -q site/data/generated/changelog.json && git commit -qm "chore(fixture): no changelog"
expect_exit 0 "$BUILD" --since-deploy "$PWD" "$S/none.json" --previous-commit "$P" || exit 1
render "$S/none.json" > "$S/none.html" || exit 1
grep -qF 'data-unreleased="unknown"' "$S/none.html" || fail "a commit without a changelog does not say the list is unknown"
grep -qF 'carries no changelog of its releases' "$S/none.html" || fail "the page does not say why: $(jq -r .unreleased.reason "$S/none.json")"
! grep -qF 'data-unreleased-commit=' "$S/none.html" || fail "an unknown list lists commits"
git reset -q --hard "$C"
# a release whose commit is not in the built history
side="$(git commit-tree "$P^{tree}" -p "$P" -m "a release cut on a branch that never merged")"
jq --arg s "$side" '.sections[0].commit = $s' site/data/generated/changelog.json > "$S/cl.json"
cp "$S/cl.json" site/data/generated/changelog.json && git commit -qam "chore(fixture): a foreign release"
expect_exit 0 "$BUILD" --since-deploy "$PWD" "$S/foreign.json" --previous-commit "$P" || exit 1
[ "$(jq -r .unreleased.since "$S/foreign.json")" = null ] || fail "a release outside the history is counted from"
jq -r .unreleased.reason "$S/foreign.json" | grep -qF 'no release this site describes is in the history' || fail "the reason does not say the release is outside the history"
git reset -q --hard "$C"

# ---------------------------------------------------------------- 5. wired in the Pages workflow
W="$ROOT/.github/workflows/pages.yml"
order="$(awk '$0 == "  deploy:" {f=1; next} /^  [a-z-]+:$/ {f=0} f && /^      - name: / {sub(/^      - name: /, ""); print}' "$W")"
dl="$(printf '%s\n' "$order" | grep -nx 'the executable the run built' | cut -d: -f1)"
since="$(printf '%s\n' "$order" | grep -nx 'since the last deploy' | cut -d: -f1)"
[ -n "$dl" ] && [ -n "$since" ] && [ "$dl" -lt "$since" ] \
  || fail "the deploy job does not download the run's executable before the since step (download ${dl:-none}, since ${since:-none})"
step="$(awk '$0 == "      - name: since the last deploy" {f=1; print; next} f && /^      - name: / {exit} f {print}' "$W")"
printf '%s\n' "$step" | grep -qF 'pages-executable/majordomus' || fail "the since step does not measure with the run's executable"
! printf '%s\n' "$step" | grep -qF 'majordomus-cli-x86_64' || fail "the since step still looks for an artifact no master run keeps"
exit 0
