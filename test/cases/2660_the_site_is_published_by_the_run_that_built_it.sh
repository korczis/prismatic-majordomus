# majordomus-covers: none
# The site is published by the run that built it (I2660).
#
# With the Pages setting at `legacy`, the gh-pages push is only half a publication: GitHub's own
# "pages build and deployment" serves the branch, on a hosted runner, behind every queued job of
# the account. On 2026-12-10 that run (48586618899) sat queued from 15:57Z for more than three
# hours while every job of our deploy had finished and the site served df45c52. With the setting
# at `workflow` the deploy job hands the tree it pushed to actions/deploy-pages itself. The
# setting is read on every run (`scripts/pages source`), never mirrored in a variable, so the
# workflow can land before or after the setting changes. This case holds:
#
#   1  `scripts/pages source` reads the setting: workflow, legacy, or unknown with exit 12
#   2  pages.yml reads it in the rustdoc job, makes the deploy job a `github-pages` deployment
#      only under `workflow`, and under `workflow` alone uploads the gh-pages tree it pushed as
#      the Pages artifact and deploys it, after the push and before the public probe; GitHub's
#      own build is read only under `legacy`; the permissions carry pages and id-token writes
#   3  the scheduled remedy never asks GitHub to rebuild under `workflow`: there is no build
#   4  a hand deploy says what it cannot do: under `workflow` its push serves nothing until
#      the workflow deploys it, and it names the command; `--configure-pages` refuses to put
#      Pages back behind GitHub's build
#   5  each of the pages.yml holds is refused on a mutated copy
. "$ROOT/test/lib.sh"

P="$ROOT/scripts/pages"
WF="${MJ_2660_PAGES_YML:-$ROOT/.github/workflows/pages.yml}"
SD="$ROOT/scripts/site-deploy"

# ---------------------------------------------------------------- 1. the setting is read
mkdir -p "$T/bin"
cat > "$T/bin/gh" <<'STUB'
#!/bin/sh
# `gh api repos/<slug>/pages --jq ...` answers what MJ_STUB_PAGES says; empty is a failure.
case "$*" in
  *"repo view"*) echo "owner/repo"; exit 0 ;;
  *"-X PUT"*|*"-X POST"*) echo "written $*" >> "$MJ_STUB_WRITES"; exit 0 ;;
  *"/pages"*) [ -n "${MJ_STUB_PAGES:-}" ] || exit 1; echo "$MJ_STUB_PAGES"; exit 0 ;;
esac
exit 1
STUB
chmod +x "$T/bin/gh"
src() { ( cd "$ROOT" && PATH="$T/bin:$PATH" GITHUB_REPOSITORY=owner/repo MJ_STUB_PAGES="$1" "$P" source ) 2> "$T/src.err"; }
rc=0; got="$(src workflow)" || rc=$?
[ "$rc" = 0 ] && [ "$got" = workflow ] || { echo "    a workflow setting read as '$got' (exit $rc)"; exit 1; }
rc=0; got="$(src legacy)" || rc=$?
[ "$rc" = 0 ] && [ "$got" = legacy ] || { echo "    a legacy setting read as '$got' (exit $rc)"; exit 1; }
rc=0; got="$(src "")" || rc=$?
[ "$rc" = 12 ] && [ "$got" = unknown ] || { echo "    an unreadable setting read as '$got' (exit $rc), not unknown and 12"; exit 1; }
grep -q 'could not be read' "$T/src.err" || { echo "    an unreadable setting does not say so"; cat "$T/src.err"; exit 1; }
echo "    the Pages setting is read: workflow, legacy, or unknown with exit 12"

# ---------------------------------------------------------------- 2. the workflow deploys its own tree
job() { awk -v j="  $1:" '$0 == j {f=1; next} /^  [a-z][a-z-]*:$/ {f=0} f' "$2"; }
holds() {   # $1: the workflow file; prints the first hold it breaks, or nothing
  w="$1"
  job rustdoc "$w" | grep -q 'scripts/pages source' || { echo "the rustdoc job does not read the Pages setting"; return; }
  job rustdoc "$w" | grep -qE '^      pages_source: \$\{\{ steps\.source\.outputs\.build_type \}\}$' \
    || { echo "the rustdoc job does not hand the setting to the deploy job"; return; }
  d="$(job deploy "$w")"
  printf '%s\n' "$d" | grep -qF "environment: \${{ needs.rustdoc.outputs.pages_source == 'workflow' && 'github-pages' || '' }}" \
    || { echo "the deploy job is not a github-pages deployment exactly when Pages publishes from the workflow"; return; }
  printf '%s\n' "$d" | grep -q 'uses: actions/upload-pages-artifact@' || { echo "the deploy job uploads no Pages artifact"; return; }
  printf '%s\n' "$d" | grep -q 'uses: actions/deploy-pages@' || { echo "the deploy job deploys nothing itself"; return; }
  tree="$(printf '%s\n' "$d" | awk '/name: the published tree, as a Pages artifact/{f=1} f && /^      - name: the artifact Pages serves/{exit} f')"
  printf '%s\n' "$tree" | grep -qF "if: needs.rustdoc.outputs.pages_source == 'workflow'" \
    || { echo "the artifact is made whatever the setting says"; return; }
  printf '%s\n' "$tree" | grep -q 'git archive FETCH_HEAD' || { echo "the artifact is not the gh-pages tree that was pushed"; return; }
  printf '%s\n' "$tree" | grep -q 'build.json' || { echo "the artifact is not checked to be this commit's"; return; }
  n_pub="$(printf '%s\n' "$d" | grep -n 'scripts/site-deploy --skip-build' | head -1 | cut -d: -f1)"
  n_dep="$(printf '%s\n' "$d" | grep -n 'uses: actions/deploy-pages@' | head -1 | cut -d: -f1)"
  n_pro="$(printf '%s\n' "$d" | grep -n 'scripts/pages verify --commit' | head -1 | cut -d: -f1)"
  [ -n "$n_pub" ] && [ -n "$n_dep" ] && [ -n "$n_pro" ] && [ "$n_pub" -lt "$n_dep" ] && [ "$n_dep" -lt "$n_pro" ] \
    || { echo "the deployment is not between the push and the public probe"; return; }
  printf '%s\n' "$d" | awk "/name: GitHub's own build of what we pushed/{f=1} f && /if:/{print; exit}" \
    | grep -qF "needs.rustdoc.outputs.pages_source != 'workflow'" \
    || { echo "GitHub's own build is read even when there is none"; return; }
  awk '/^permissions:/{f=1; next} /^[a-z]/{f=0} f' "$w" | grep -qE '^  id-token: write$' \
    || { echo "the run has no OIDC token to deploy with"; return; }
  awk '/^permissions:/{f=1; next} /^[a-z]/{f=0} f' "$w" | grep -qE '^  pages: write$' \
    || { echo "the run cannot write to Pages"; return; }
}
why="$(holds "$WF")"
[ -z "$why" ] || { echo "    $why"; exit 1; }
echo "    under workflow the deploy job uploads and deploys the tree it pushed, between the push and the probe"

# ---------------------------------------------------------------- 5. each hold is refused when broken
mutant() {   # $1: label, $2: sed expression
  sed "$2" "$WF" > "$T/mutant.yml"
  cmp -s "$WF" "$T/mutant.yml" && { echo "    the mutation '$1' did not apply"; exit 1; }
  [ -n "$(holds "$T/mutant.yml")" ] || { echo "    a pages.yml with $1 still passes"; exit 1; }
}
mutant "no deploy-pages step" 's#uses: actions/deploy-pages@#uses: actions/checkout@#'
mutant "an unconditional environment" "s#environment: \${{ needs.rustdoc.outputs.pages_source == 'workflow' \&\& 'github-pages' || '' }}#environment: github-pages#"
mutant "an artifact made under legacy too" "s#if: needs.rustdoc.outputs.pages_source == 'workflow' \&\& steps.publish.outcome == 'success'#if: steps.publish.outcome == 'success'#"
mutant "site/public instead of the pushed tree" 's#git archive FETCH_HEAD#cp -R site/public/. "$dir"; true#'
mutant "GitHub's build read under workflow" "s#\&\& needs.rustdoc.outputs.pages_source != 'workflow'##"
mutant "no OIDC token" 's#^  id-token: write$#  id-token: none#'
echo "    each of those holds is refused on a mutated pages.yml"

# ---------------------------------------------------------------- 3. no rebuild under workflow
step="$T/remedy.sh"
awk '/^      - id: remedy$/{f=1; next} f && /^      - /{exit} f && /^        run: \|$/{r=1; next} r{print}' "$WF" \
  | sed 's/^          //' > "$step"
grep -q 'pages built' "$step" || { echo "    the remedy step's script could not be lifted from the workflow"; exit 1; }
R="$T/repo"; mkdir -p "$R/scripts"; git init -q "$R"
cat > "$R/scripts/pages" <<'STUB'
#!/bin/sh
case "$1" in
  source) echo "$MJ_STUB_SOURCE" ;;
  built) printf 'errored\t%s\tPage build failed.\n' "$(git rev-parse origin/gh-pages)" ;;
esac
STUB
chmod +x "$R/scripts/pages"
git -C "$R" -c user.name=t -c user.email=t@t add -A
git -C "$R" -c user.name=t -c user.email=t@t commit -q -m trunk
trunk="$(git -C "$R" rev-parse HEAD)"
git -C "$R" checkout -q --orphan pub; git -C "$R" rm -rq --cached . 2>/dev/null || true
printf '{\n  "schema": 1,\n  "commit": "%s"\n}\n' "$trunk" > "$R/build.json"
git -C "$R" -c user.name=t -c user.email=t@t add build.json
git -C "$R" -c user.name=t -c user.email=t@t commit -q -m "deploy: site from $trunk"
git -C "$R" update-ref refs/remotes/origin/gh-pages HEAD
git -C "$R" checkout -q -f "$trunk"; rm -f "$R/build.json"
remedy() {
  : > "$T/gh_output"
  ( cd "$R" && MJ_STUB_SOURCE="$1" GITHUB_OUTPUT="$T/gh_output" GITHUB_STEP_SUMMARY=/dev/null bash -e "$step" ) > "$T/step.out" 2>&1 \
    || { echo "    the remedy step failed"; cat "$T/step.out"; exit 1; }
  sed -n 's/^remedy=//p' "$T/gh_output"
}
got="$(remedy legacy)"
[ "$got" = rebuild ] || { echo "    under legacy an errored build of the trunk's tree chose '$got', not rebuild"; cat "$T/step.out"; exit 1; }
got="$(remedy workflow)"
[ "$got" = deploy ] || { echo "    under workflow the remedy chose '$got': there is no GitHub build to ask for"; cat "$T/step.out"; exit 1; }
echo "    under workflow the scheduled remedy deploys; it never asks for a build that does not exist"

# ---------------------------------------------------------------- 4. a hand deploy says what it cannot do
H="$T/hand"; B="$T/remote.git"
git init -q --bare "$B"
mkdir -p "$H/scripts" "$H/site/static/releases"
cp "$SD" "$H/scripts/site-deploy"
cat > "$H/scripts/pages" <<'STUB'
#!/bin/sh
[ "$1" = source ] && { echo "${MJ_STUB_SOURCE:-unknown}"; [ -n "$MJ_STUB_SOURCE" ] || exit 12; }
STUB
chmod +x "$H/scripts/pages" "$H/scripts/site-deploy"
git init -q "$H"; git -C "$H" remote add origin "$B"
G="$T/pub"; git init -q "$G"; mkdir -p "$G/releases"
printf '{"tag":"v1.0.0","version":"1.0.0"}\n' > "$G/releases/latest.json"
git -C "$G" -c user.name=t -c user.email=t@t add -A
git -C "$G" -c user.name=t -c user.email=t@t commit -q -m site
git -C "$G" push -q "$B" HEAD:refs/heads/gh-pages
hand() {   # $1: the setting, $2: the tag
  printf '{"tag":"%s","version":"%s"}\n' "$2" "${2#v}" > "$H/site/static/releases/$2.json"
  cp "$H/site/static/releases/$2.json" "$H/site/static/releases/latest.json"
  git -C "$H" -c user.name=t -c user.email=t@t add -A
  git -C "$H" -c user.name=t -c user.email=t@t commit -q -m "record $2"
  rc=0
  ( cd "$H" && env -u GITHUB_ACTIONS MJ_STUB_SOURCE="$1" GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@t \
      scripts/site-deploy --release-metadata "$2" ) > "$T/hand.out" 2>&1 || rc=$?
  [ "$rc" = 0 ] || { echo "    the hand deploy of $2 failed ($rc)"; cat "$T/hand.out"; exit 1; }
}
hand workflow v1.1.0
grep -q 'serves nothing until the Pages workflow deploys it' "$T/hand.out" \
  || { echo "    under workflow a hand deploy does not say its push serves nothing yet"; cat "$T/hand.out"; exit 1; }
grep -q 'gh workflow run pages.yml --ref master' "$T/hand.out" \
  || { echo "    under workflow a hand deploy does not name the command that serves it"; cat "$T/hand.out"; exit 1; }
hand legacy v1.2.0
grep -q "GitHub's own build of gh-pages serves it" "$T/hand.out" \
  || { echo "    under legacy a hand deploy does not say GitHub's build serves it"; cat "$T/hand.out"; exit 1; }
echo "    a hand deploy says what serves its push, and under workflow names the command"

: > "$T/writes"
rc=0
( cd "$H" && PATH="$T/bin:$PATH" MJ_STUB_SOURCE=workflow MJ_STUB_WRITES="$T/writes" scripts/site-deploy --configure-pages ) \
  > "$T/conf.out" 2>&1 || rc=$?
[ "$rc" = 10 ] || { echo "    --configure-pages under workflow answered $rc, not 10"; cat "$T/conf.out"; exit 1; }
[ ! -s "$T/writes" ] || { echo "    --configure-pages under workflow wrote the setting:"; cat "$T/writes"; exit 1; }
grep -q 'publishes from the workflow' "$T/conf.out" || { echo "    the refusal does not say why"; cat "$T/conf.out"; exit 1; }
echo "    --configure-pages refuses to put Pages back behind GitHub's build"
