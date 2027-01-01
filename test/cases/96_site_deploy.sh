# majordomus-covers: none
# claims: site-deploy-one-path
# scripts/site-deploy publishes site/public to the gh-pages branch of a remote, and refuses
# what nobody could audit: a dirty tree, a commit master does not contain, a build that is
# not HEAD's. The remote here is a local bare repository, so the case needs no network and
# no GitHub; the deploy path is the same one the Pages workflow and a person run.
#
# Skips itself without zola or node_modules, as 12_site_build does; the build is real.
. "$ROOT/test/lib.sh"
mj_zola_ready "$ROOT" || skip "$(mj_zola_why "$ROOT")"
[ -d "$ROOT/node_modules/tailwindcss" ] || skip "node_modules absent"
S="$(mktemp -d "${TMPDIR:-/tmp}/mj96.XXXXXX")"; trap 'rm -rf "$S"' EXIT

# a clone of this checkout's HEAD with a bare remote of its own, so nothing here touches origin.
# The remote's master is HEAD, and the remote borrows this checkout's objects rather than being
# pushed them: a push of HEAD's history sends every blob it reaches, and a partial clone (CI's
# blobless checkouts, I3241) has none of the past to send ("unable to read <blob>", unpacker
# error). What the deploy pushes afterwards, gh-pages and new commits, is the clone's own.
git init -q --bare "$S/remote.git"
git clone -q "$ROOT" "$S/work" 2>/dev/null || { echo "    could not clone the checkout"; exit 1; }
cd "$S/work" || exit 1
objects="$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir)/objects"
printf '%s\n' "$objects" > "$S/remote.git/objects/info/alternates"
git -C "$S/remote.git" update-ref refs/heads/master "$(git rev-parse HEAD)" \
  || { echo "    the bare remote could not take HEAD as its master"; exit 1; }
git remote set-url origin "$S/remote.git"
ln -s "$ROOT/node_modules" node_modules
# The surfaces scripts/site-build composes into the site (ADR 0086) are producer outputs, never
# committed, so a clone has none and the build refuses without them. The clone borrows this
# checkout's, as it borrows node_modules; which ones, and where, is the clone's own topology.
# Under CI the suite job produced them first (.github/actions/rustdoc), so their absence there
# is a failure; locally it is the one thing the person has not run yet, and is said so.
composed="$(. "$ROOT/lib/common.sh"; mj_web_composed "$PWD" rows)" || { echo "    the clone's topology cannot be read"; exit 1; }
while IFS="$(printf '\t')" read -r c_id c_mount c_artifact c_producer; do
  [ -n "$c_id" ] || continue
  if [ ! -d "$ROOT/$c_artifact" ]; then
    [ "${CI:-}" = true ] && { echo "    surface $c_id ($c_artifact) was not produced before the suite; run: $c_producer"; exit 1; }
    skip "surface $c_id at $c_mount is not produced in this checkout (run: $c_producer)"
  fi
  mkdir -p "$(dirname "$c_artifact")"; ln -s "$ROOT/$c_artifact" "$c_artifact"
done <<EOF
$composed
EOF
# Build from the committed data, as Pages and case 12 do (I5274). Regenerating
# delivery.json at a merge commit can dirty the build and remove its source links.
# Restoring the checkout afterwards cannot repair a page built without those links.
expect_exit 0 scripts/site-build --no-data
jq -e --arg head "$(git rev-parse HEAD)" '.commit == $head and .dirty == false' \
  site/public/build.json >/dev/null \
  || { echo "    the site was not built from a clean checkout of HEAD"; exit 1; }
git diff --exit-code --quiet HEAD -- \
  || { echo "    the build changed tracked files"; exit 1; }
# What the publication model says a publication holds and the site build does not compose (the
# UI's snapshot, ADR 0141) is placed by the deploy job of the pages workflow, between the check
# and the push. The case stands where that job stands, so it places a stand-in read at this
# commit; test/cases/2983_the_published_ui_is_the_trunks.sh holds the refusal without one.
publication_snapshots "$PWD" site/public "$(git rev-parse HEAD)" || { echo "    the clone's publication model cannot be read"; exit 1; }

# --- a dirty tree is refused, nothing pushed
echo "x" >> README.md
expect_exit 10 scripts/site-deploy --skip-build
expect_grep 'REFUSE .*uncommitted'
git checkout -q -- README.md
[ -z "$(git ls-remote --heads origin gh-pages)" ] || { echo "    a refused deploy pushed gh-pages"; exit 1; }

# --- a commit off master is refused without --any-ref
git checkout -q -b preview
echo "preview" > PREVIEW.md && git add PREVIEW.md && git -c user.name=t -c user.email=t@t commit -qm preview
expect_exit 10 scripts/site-deploy --skip-build
expect_grep 'REFUSE .*not on origin/master'
git checkout -q master && git branch -q -D preview

# --- a dry run commits nothing to the remote and names what it would push
expect_exit 0 scripts/site-deploy --skip-build --dry-run
expect_grep 'would push .*/gh-pages: deploy: site from'
[ -z "$(git ls-remote --heads origin gh-pages)" ] || { echo "    a dry run pushed gh-pages"; exit 1; }

# --- the deploy: gh-pages is created, carries the site, .nojekyll and the source commit
head="$(git rev-parse HEAD)"
expect_exit 0 scripts/site-deploy --skip-build
expect_grep "pushed .* to origin/gh-pages"
git fetch -q origin gh-pages
git show origin/gh-pages:index.html | grep -q "/commit/$head" || { echo "    the published index does not name the source commit"; exit 1; }
git show origin/gh-pages:.nojekyll >/dev/null 2>&1 || { echo "    .nojekyll missing on gh-pages"; exit 1; }
git show origin/gh-pages:guarantees/index.html >/dev/null 2>&1 || { echo "    /guarantees/ missing on gh-pages"; exit 1; }
# every composed surface is published at its mount, with the declaration that says what it was
# built from: the deploy carries the build as composed, not the site's own pages alone
while IFS="$(printf '\t')" read -r c_id c_mount _; do
  [ -n "$c_id" ] || continue
  git show "origin/gh-pages:${c_mount#/}/index.html" >/dev/null 2>&1 || { echo "    surface $c_id is missing from gh-pages at $c_mount"; exit 1; }
  git show "origin/gh-pages:${c_mount#/}/surface.json" | jq -e --arg i "$c_id" '.id == $i and (.built_from | length) >= 7' >/dev/null \
    || { echo "    gh-pages carries no declaration of surface $c_id at $c_mount/surface.json"; exit 1; }
done <<EOF
$composed
EOF
git log -1 --format=%B origin/gh-pages | grep -q "source: $head" || { echo "    the gh-pages commit does not name its source"; exit 1; }

# --- the same site again: nothing to push, no second commit
n1="$(git rev-list --count origin/gh-pages)"
expect_exit 0 scripts/site-deploy --skip-build
expect_grep 'already serves .*; nothing to push'
git fetch -q origin gh-pages
[ "$(git rev-list --count origin/gh-pages)" = "$n1" ] || { echo "    an unchanged site made a new gh-pages commit"; exit 1; }

# --- a site not built from HEAD is refused: the footer names another commit
git -c user.name=t -c user.email=t@t commit -q --allow-empty -m "move head"
expect_exit 10 scripts/site-deploy --skip-build --any-ref
expect_grep 'REFUSE .*not built from HEAD'
