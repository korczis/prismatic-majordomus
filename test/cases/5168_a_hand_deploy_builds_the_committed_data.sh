# majordomus-covers: none
# claims: site-deploy-one-path
# A hand deploy publishes the committed derived data, as the Pages workflow does (I5168).
#
# `scripts/site-deploy` proves the derived data current with `generate-site-data --check` and
# then builds. Until 2026-12-13 it built without --no-data, so the build ran the generator in
# write mode over what the check had just accepted. The check reproduces the commit the
# committed delivery.json observes and a generation observes HEAD, so on master 3332d7b the
# build rewrote delivery.json, recorded the tree dirty in build.json, the templates emitted no
# forge links, and scripts/site-check failed 374 times. The Pages workflow's `scripts/pages
# build` renders the committed data (--no-data), and so must the deploy a person runs.
#
# Held here with no zola, no node, no cargo and no network: scripts/site-deploy is copied into
# a scratch repository whose generator, build and check are stand-ins that behave as the real
# ones do in the one respect that matters. The generator in write mode rewrites a tracked file;
# the build runs it unless it is given --no-data, records the tree's cleanliness in build.json
# and links the source only from a clean tree; the check fails a page with no source link.
#
#   1. stale data    a failed `generate-site-data --check` stops the deploy before any build
#   2. the deploy    the build is asked for --no-data, after the check and never before it; the
#                    generator never runs in write mode; the tree is as clean after the deploy
#                    as before it; gh-pages carries a clean build with its source links
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq is not installed"

S="$(mktemp -d "${TMPDIR:-/tmp}/mj5168.XXXXXX")"; trap 'rm -rf "$S"' EXIT
gitq() { git -c user.email=t@example.com -c user.name=t -c core.hooksPath=/dev/null "$@"; }
LOG="$S/calls"; : > "$LOG"
D="$S/work"; mkdir -p "$D/scripts" "$D/lib" "$D/site/data/generated"
git init -q --bare "$S/remote.git"
cp "$ROOT/scripts/site-deploy" "$D/scripts/site-deploy"

# the generator: --check accepts the committed data (or, with MJ_CASE_STALE, refuses it); a
# generation observes HEAD, which the committed delivery.json does not, and rewrites the file
cat > "$D/scripts/generate-site-data" <<'EOF'
#!/usr/bin/env bash
set -eu
printf 'generate-site-data %s\n' "$*" >> "$MJ_CASE_LOG"
if [ "${1:-}" = --check ]; then
  [ -z "${MJ_CASE_STALE:-}" ] || { echo "STALE site/data/generated/delivery.json (run: scripts/generate-site-data)"; exit 10; }
  exit 0
fi
f=site/data/generated/delivery.json
jq --arg c "$(git rev-parse HEAD)" '.observed.commit = $c' "$f" > "$f.tmp" && mv "$f.tmp" "$f"
EOF
# the build: regenerates unless --no-data, as scripts/site-build does; a dirty tree is
# recorded dirty and its pages carry no forge links (site/templates/source-links.html)
cat > "$D/scripts/site-build" <<'EOF'
#!/usr/bin/env bash
set -eu
printf 'site-build %s\n' "$*" >> "$MJ_CASE_LOG"
nodata=0; for a in "$@"; do [ "$a" != --no-data ] || nodata=1; done
[ "$nodata" = 1 ] || scripts/generate-site-data
head="$(git rev-parse HEAD)"
dirty=false; [ -z "$(git status --porcelain --untracked-files=no)" ] || dirty=true
rm -rf site/public; mkdir -p site/public
links=""
[ "$dirty" = true ] || links="<a href=\"https://github.com/o/r/blob/$head/scripts/site-deploy\">site-deploy</a>"
printf '<a href="/commit/%s">%s</a>%s\n' "$head" "$head" "$links" > site/public/index.html
jq -n --arg c "$head" --argjson d "$dirty" '{commit: $c, dirty: $d}' > site/public/build.json
EOF
# the check: a page that does not link its source as a blob fails, as scripts/site-check does
cat > "$D/scripts/site-check" <<'EOF'
#!/usr/bin/env bash
printf 'site-check %s\n' "$*" >> "$MJ_CASE_LOG"
grep -q '/blob/' site/public/index.html \
  || { echo "FAIL index.html does not link scripts/site-deploy as blob"; exit 10; }
EOF
# the Rust generate --check is CI's and the executable's; this case asks it nothing
cat > "$D/lib/rust_bin.sh" <<'EOF'
mj_cargo_bounded() { printf 'cargo %s\n' "$*" >> "$MJ_CASE_LOG"; }
EOF
chmod +x "$D/scripts/"*
printf '{"observed":{"commit":"0000000000000000000000000000000000000000"},"issues":[]}\n' \
  > "$D/site/data/generated/delivery.json"
printf 'base_url = "https://example.invalid"\n' > "$D/site/config.toml"
printf 'site/public/\n' > "$D/.gitignore"
git init -q -b master "$D"; git -C "$D" remote add origin "$S/remote.git"
gitq -C "$D" add -A; gitq -C "$D" commit -qm site; git -C "$D" push -q origin HEAD:master
HEADSHA="$(git -C "$D" rev-parse HEAD)"
COMMITTED="$(cat "$D/site/data/generated/delivery.json")"
deploy() {
  ( cd "$D" && env -u MAJORDOMUS_ROOT -u MAJORDOMUS_SHARE MJ_CASE_LOG="$LOG" MJ_CASE_STALE="${MJ_CASE_STALE:-}" \
      GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@example.com \
      GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.hooksPath GIT_CONFIG_VALUE_0=/dev/null \
      scripts/site-deploy "$@" )
}

# ---------------------------------------------------------------- 1. stale data
MJ_CASE_STALE=1 expect_exit 10 deploy
expect_grep 'STALE site/data/generated/delivery\.json'
if grep -q '^site-build' "$LOG"; then echo "    the deploy built over derived data its check refused:"; cat "$LOG"; exit 1; fi
[ -z "$(git -C "$D" ls-remote --heads origin gh-pages)" ] || { echo "    a refused deploy pushed gh-pages"; exit 1; }
echo "    site-deploy: derived data the check refuses stops the deploy before the build"

# ---------------------------------------------------------------- 2. the deploy
: > "$LOG"
expect_exit 0 deploy || { echo "    calls:"; sed 's/^/      /' "$LOG"; exit 1; }
expect_grep "pushed .* to origin/gh-pages: deploy: site from ${HEADSHA:0:7}"
check_at="$(grep -n '^generate-site-data --check$' "$LOG" | head -1 | cut -d: -f1)"
build_at="$(grep -n '^site-build ' "$LOG" | head -1 | cut -d: -f1)"
[ -n "$check_at" ] && [ -n "$build_at" ] && [ "$check_at" -lt "$build_at" ] \
  || { echo "    the build did not follow the derived-data check:"; cat "$LOG"; exit 1; }
grep -E '^site-build ' "$LOG" | grep -qE '(^| )--no-data( |$)' \
  || { echo "    the deploy built without --no-data, so the build regenerated the committed data:"; cat "$LOG"; exit 1; }
grep -E '^site-build ' "$LOG" | grep -qF -- '--previous-deploy origin/gh-pages' \
  || { echo "    the build was not told the deployment it replaces:"; cat "$LOG"; exit 1; }
if grep -qE '^generate-site-data( |$)' <(grep -v -- '--check' "$LOG"); then
  echo "    the generator ran in write mode during the deploy:"; cat "$LOG"; exit 1
fi
[ -z "$(git -C "$D" status --porcelain --untracked-files=no)" ] \
  || { echo "    the deploy left the tree dirty:"; git -C "$D" status --short; exit 1; }
[ "$(cat "$D/site/data/generated/delivery.json")" = "$COMMITTED" ] \
  || { echo "    the deploy rewrote the committed delivery.json"; exit 1; }
git -C "$D" fetch -q origin gh-pages
[ "$(git -C "$D" show origin/gh-pages:build.json | jq -r .dirty)" = false ] \
  || { echo "    gh-pages carries a build recorded dirty"; exit 1; }
git -C "$D" show origin/gh-pages:index.html | grep -qF "/blob/$HEADSHA/scripts/site-deploy" \
  || { echo "    gh-pages carries pages without their source links"; exit 1; }
echo "    site-deploy: builds the committed data with --no-data after its check; the tree stays clean"
