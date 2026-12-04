# majordomus-covers: none
# A deploy refuses a published tree over the Pages byte budget (I4919).
#
# GitHub Pages does not publish a site over 1 GB, and until 2026-12-01 nothing measured the tree
# scripts/site-deploy pushed: three gh-pages trees in a row held 891.8, 919.0 and 966.8 MB, and a
# deploy past the limit would have left the public site where it was with every gate green.
# Held here with no zola, no Rust executable and no network: the remote is a bare repository,
# the site a directory written here, the publication model a fixture whose bounds are a few
# kilobytes, so a tree over them is cheap to make.
#
#   1. the declaration   the model declares deploy.size once, `scripts/pages size-budget` is its
#                        one reading, and neither number is written in the deploy path
#   2. the reading       size-budget refuses, 12, a bound that is absent, not a whole number,
#                        or a warn that is not below refuse
#   3. the deploy        a tree under warn is pushed and its bytes printed per top-level
#                        directory; a tree at or past warn is pushed with a warning; a tree at
#                        exactly refuse, and one past it, is refused, exit 10, and nothing is
#                        pushed; the bytes printed are the bytes git holds for the pushed tree
#   4. no reading        a model whose bound cannot be read refuses the deploy; a tree with no
#                        model at all is measured, reported and held to nothing
#   5. negative control  a site-deploy with the refusal taken out pushes the tree this case
#                        calls over budget, so the refusal above is the check's and no accident
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq is not installed"

S="$(mktemp -d "${TMPDIR:-/tmp}/mj4916.XXXXXX")"; trap 'rm -rf "$S"' EXIT
gitq() { git -c user.email=t@example.com -c user.name=t -c core.hooksPath=/dev/null "$@"; }
TAB="$(printf '\t')"

# ---------------------------------------------------------------- 1. the declaration
row="$(env -u MAJORDOMUS_ROOT -u MAJORDOMUS_SHARE "$ROOT/scripts/pages" size-budget)" \
  || { echo "    scripts/pages size-budget could not read the repository's model"; exit 1; }
IFS="$TAB" read -r warn refuse <<EOF
$row
EOF
[ "$warn" = 900000000 ] && [ "$refuse" = 980000000 ] \
  || { echo "    the model's byte budget is warn=$warn refuse=$refuse, not 900 MB and 980 MB"; exit 1; }
for f in scripts/site-deploy scripts/pages .github/workflows/pages.yml; do
  if grep -nE '9[08]0000000|9[08]0 ?MB' "$ROOT/$f"; then
    echo "    $f writes a byte bound of its own; deploy.size of .ai/repo/ci/pages.yaml is the one place"; exit 1
  fi
done
grep -q 'scripts/pages size-budget' "$ROOT/scripts/site-deploy" \
  || { echo "    site-deploy does not read the byte budget through scripts/pages size-budget"; exit 1; }
echo "    one declaration: deploy.size, read by scripts/pages size-budget alone"

# ---------------------------------------------------------------- the fixture
D="$S/work"; mkdir -p "$D/scripts" "$D/.ai/repo/ci" "$D/site"
git init -q --bare "$S/remote.git"
cp "$ROOT/scripts/site-deploy" "$ROOT/scripts/pages" "$D/scripts/"
cp -R "$ROOT/lib" "$D/lib"; cp -R "$ROOT/bin" "$D/bin"; cp -R "$ROOT/share" "$D/share"
cp "$ROOT/.ai/manifest.yaml" "$ROOT/.ai/README.md" "$D/.ai/"
model() {   # <warn> <refuse>: the fixture's publication model, with no snapshot to hold
  printf 'version: 1\ndeploy:\n  branch: gh-pages\n  output: site/public\n  identity: build.json\n  size:\n    warn: %s\n    refuse: %s\n' \
    "$1" "$2" > "$D/.ai/repo/ci/pages.yaml"
}
model 3000 6000
printf 'base_url = "https://example.invalid"\n' > "$D/site/config.toml"
printf 'site/public/\n' > "$D/.gitignore"
git init -q -b master "$D"; git -C "$D" remote add origin "$S/remote.git"
gitq -C "$D" add -A >/dev/null 2>&1; gitq -C "$D" commit -qm site; git -C "$D" push -q origin HEAD:master
HEADSHA="$(git -C "$D" rev-parse HEAD)"
built() {   # <bytes>: the site of HEAD, whose tree to publish holds exactly that many bytes
  rm -rf "$D/site/public"; mkdir -p "$D/site/public/big"
  printf '<a href="/commit/%s">source</a>\n' "$HEADSHA" > "$D/site/public/index.html"
  local have; have="$(wc -c < "$D/site/public/index.html" | tr -d ' ')"
  # .nojekyll, which the deploy adds, is empty; big/pad carries the rest
  head -c "$(( $1 - have ))" /dev/zero > "$D/site/public/big/pad"
}
deploy() { ( cd "$D" && env -u MAJORDOMUS_ROOT -u MAJORDOMUS_SHARE GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@example.com scripts/site-deploy --skip-build "$@" ); }
pushed() { git -C "$D" ls-remote origin refs/heads/gh-pages | cut -f1; }

# ---------------------------------------------------------------- 2. the reading
sb() { ( cd "$D" && env -u MAJORDOMUS_ROOT -u MAJORDOMUS_SHARE scripts/pages size-budget ); }
expect_exit 0 sb
[ "$LAST_OUT" = "3000${TAB}6000" ] || { echo "    size-budget printed '$LAST_OUT', not warn and refuse tab-separated"; exit 1; }
printf 'version: 1\ndeploy:\n  output: site/public\n' > "$D/.ai/repo/ci/pages.yaml"
expect_exit 12 sb
expect_grep 'must declare deploy\.size\.warn and deploy\.size\.refuse, each a whole number of bytes'
model 3000 6MB
expect_exit 12 sb
expect_grep 'must declare deploy\.size\.warn and deploy\.size\.refuse'
model 6000 6000
expect_exit 12 sb
expect_grep 'deploy\.size\.warn \(6000\) must be below deploy\.size\.refuse \(6000\)'
model 3000 6000
echo "    size-budget: an absent, a malformed and an inverted bound are 12"

# ---------------------------------------------------------------- 3. the deploy
# under warn: pushed, the bytes printed per top-level directory, largest first, and no warning
built 2000
expect_exit 0 deploy
expect_grep 'pushed .* to origin/gh-pages: deploy: site from'
expect_grep 'the tree to publish holds 0\.0 MB in 3 files \(deploy\.size: warn at 0\.0 MB, refuse at 0\.0 MB\); by top-level directory:'
expect_no_grep 'warning: the tree to publish'
printf '%s\n' "$LAST_OUT" | grep -E '^ +[0-9.]+ MB +[0-9]+ files  ' > "$S/rows"
[ "$(sed -n 1p "$S/rows" | awk '{ print $4, $5 }')" = "files big/" ] \
  && [ "$(sed -n 2p "$S/rows" | awk '{ print $3, $4, $5 }')" = "2 files (top-level" ] \
  || { echo "    the breakdown is not big/ (1 file) then the top-level files (2), largest first:"; cat "$S/rows"; exit 1; }
# the bytes it stated are the bytes git holds for the tree it pushed
git -C "$D" fetch -q origin gh-pages
held="$(git -C "$D" ls-tree -r -l origin/gh-pages | awk '{ t += $4 } END { print t }')"
[ "$held" = 2000 ] || { echo "    the pushed tree holds $held bytes, and the fixture wrote 2000"; exit 1; }
first="$(pushed)"

# at warn: pushed, with the warning and what remains before the refusal
built 3000
expect_exit 0 deploy
expect_grep 'pushed .* to origin/gh-pages'
expect_grep 'warning: the tree to publish holds 0\.0 MB, at or past the 0\.0 MB deploy\.size\.warn of \.ai/repo/ci/pages\.yaml; 0\.0 MB remain before it is refused'
[ "$(pushed)" != "$first" ] || { echo "    a tree at warn was not pushed"; exit 1; }
second="$(pushed)"

# at exactly refuse, and past it: refused before the push
for bytes in 6000 50000; do
  built "$bytes"
  expect_exit 10 deploy
  expect_grep "REFUSE the tree to publish holds 0\.[0-9] MB \($bytes bytes\), at or past the 0\.0 MB deploy\.size\.refuse of \.ai/repo/ci/pages\.yaml; GitHub Pages does not publish a site over 1 GB"
  expect_grep 'by top-level directory:'
  [ "$(pushed)" = "$second" ] || { echo "    a tree of $bytes bytes, over the budget, was pushed"; exit 1; }
  expect_exit 10 deploy --dry-run
  expect_grep "REFUSE the tree to publish holds .* \($bytes bytes\)"
done
built 5999
expect_exit 0 deploy --dry-run
expect_grep 'would push .* to origin/gh-pages'
echo "    deploy: under warn pushed, at warn pushed with a warning, at and past refuse refused, unpushed"

# ---------------------------------------------------------------- 4. no reading
printf 'version: 1\ndeploy:\n  output: site/public\n  size:\n    warn: 3000\n' > "$D/.ai/repo/ci/pages.yaml"
built 2000
expect_exit 10 deploy --allow-dirty
expect_grep 'REFUSE how many bytes a publication may hold could not be read \(scripts/pages size-budget\)'
rm "$D/.ai/repo/ci/pages.yaml"
built 50000
expect_exit 0 deploy --allow-dirty --dry-run
expect_grep 'the tree to publish holds 0\.[0-9] MB in 3 files; by top-level directory:'
expect_no_grep 'deploy\.size'
git -C "$D" checkout -q -- .ai/repo/ci/pages.yaml
echo "    an unreadable bound refuses; no model is measured and held to nothing"

# ---------------------------------------------------------------- 5. negative control
grep -q '^  refuse "the tree to publish holds' "$D/scripts/site-deploy" \
  || { echo "    the refusal line this control removes is not where the case looks for it"; exit 1; }
sed '/^  refuse "the tree to publish holds/s/^  refuse /  : /' "$ROOT/scripts/site-deploy" > "$D/scripts/site-deploy"
built 50000
# (the mutant is an uncommitted change of the fixture's tree, hence --allow-dirty)
expect_exit 0 deploy --dry-run --allow-dirty
expect_grep 'would push .* to origin/gh-pages'
cp "$ROOT/scripts/site-deploy" "$D/scripts/site-deploy"
expect_exit 10 deploy --dry-run --allow-dirty
echo "    the mutant without the refusal pushes the tree; the refusal is the check's"

# the help still states the whole header, the refusal of the bytes included
expect_exit 0 "$ROOT/scripts/site-deploy" --help
expect_grep 'reach the publication model.s deploy\.size\.refuse'
expect_grep 'names a newer version than the build does\.$'

echo "    a deploy refuses a published tree over the Pages byte budget"
