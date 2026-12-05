# majordomus-covers: none
# A capability exists only when it is tested, documented, enforced and visible:
# scripts/ci/existence-check, exercised against a tree this case builds, so it runs in seconds.
#
# What is proved, each by a mutation of a tree that holds every leg: the clean tree passes;
# each of these fails with a finding that names its subject and its leg — a capability module
# no stable feature names, also when only a draft names it (placed), a feature whose only
# claim is not guaranteed and one whose test is not in the tree (tested), a feature naming a
# module that is not behaviorally verified (tested), a feature whose document is not in the
# tree, one the README does not name, and one with no route that the README does not name
# (documented), a feature whose only rule is advisory, not enforced or gone (enforced), a
# feature whose page source is not in the tree (visible), and over a built site, a page that
# is missing and a page neither the home page nor the features page links (visible);
# --site-only judges the build alone. A feature that is not stable is counted, not judged.
# Then the backlog: an exempted finding prints KNOWN and passes, comments, blank lines,
# trailing spaces and CR in the list are tolerated, a stale exemption fails, an exemption
# the base revision does not carry fails, --strict honours none, and --write-baseline writes
# exactly the findings. Then usage (exit 2) and what cannot be measured (CANNOT, exit 12):
# a missing model, registry, README or site, a model jq cannot read, and empty populations.
# Rule: project.a-capability-exists-only-when-all-four-legs-hold.
. "$ROOT/test/lib.sh"
CHECK="$ROOT/scripts/ci/existence-check"
[ -x "$CHECK" ] || { echo "    scripts/ci/existence-check is missing or not executable"; exit 1; }

F="$PWD/fixture"
export MJ_ROOT="$F"
# the base revision's exemptions are judged against a ref that never exists, unless a step
# below names one
export MJ_EXISTENCE_BASE_REF=refs/no-such-base
# feature JSON: one stable feature "good", every leg held, plus a draft that claims nothing
good='{"id":"good","status":"stable","route":"/features/good/",
  "claim_refs":[{"id":"c","status":"guaranteed","test":"test/cases/1_good.sh"}],
  "module_refs":[{"id":"alpha","stability":"behaviorally_verified"},{"id":"beta","stability":"behaviorally_verified"}],
  "doc_refs":[{"path":"docs/GOOD.md"}],
  "rule_refs":[{"id":"project.good","class":"blocking","enforced":true,"path":".ai/repo/rules/project/good.v1.md"}]}'
draft='{"id":"draft","status":"draft","route":"/features/draft/","claim_refs":[],"module_refs":[{"id":"beta","stability":"implemented"}],"doc_refs":[],"rule_refs":[]}'
product() { # product FEATURE-JSON — write the model with that stable feature and the draft
  printf '{"features":[%s,%s]}\n' "$1" "$draft" > "$F/site/data/registry/product.json"
}
fresh() {
  rm -rf "$F"
  mkdir -p "$F/site/data/registry" "$F/site/content/features" "$F/test/cases" "$F/docs" \
    "$F/.ai/repo/rules/project" "$F/site/public/features/good"
  product "$good"
  printf '%s\n' '{"registry":{"modules":[{"id":"alpha","source":"builtin"},{"id":"beta","source":"builtin"},{"id":"adr","source":"declarative"}]}}' \
    > "$F/site/data/registry/registry.json"
  printf '# Product\n\nRead [the good guide](docs/GOOD.md).\n' > "$F/README.md"
  : > "$F/test/cases/1_good.sh"; : > "$F/docs/GOOD.md"; : > "$F/.ai/repo/rules/project/good.v1.md"
  : > "$F/site/content/features/good.md"
  printf '<html><body>good</body></html>\n' > "$F/site/public/features/good/index.html"
  printf '<html><body><a href="https://x.test/features/good/">Good</a></body></html>\n' > "$F/site/public/features/index.html"
  printf '<html><body>home</body></html>\n' > "$F/site/public/index.html"
}
with() { # with JQ-FILTER — rewrite the stable feature through a jq filter
  product "$(printf '%s' "$good" | jq -c "$1")"
}

# ---------------------------------------------------------------- the clean tree, every leg held
fresh
expect_exit 0 "$CHECK"
expect_grep '^OK existence  every capability is placed'
expect_grep '2 capability module\(s\), 1 stable feature\(s\), 1 feature\(s\) not claimed stable'
expect_no_grep 'draft'
expect_exit 0 "$CHECK" --site "$F/site/public"
expect_exit 0 "$CHECK" --help
expect_grep 'a capability exists only when four legs hold'

# ---------------------------------------------------------------- placed
fresh; with '.module_refs = [.module_refs[0]]'
expect_exit 10 "$CHECK"
# only the draft names beta, and a draft claims nothing
expect_grep '^FAIL existence  capability:beta placed: no stable feature names the capability module beta'
expect_no_grep 'capability:adr'
expect_no_grep 'capability:alpha'

# ---------------------------------------------------------------- tested
fresh; with '.claim_refs[0].status = "declared"'
expect_exit 10 "$CHECK"
expect_grep '^FAIL existence  feature:good tested: no guaranteed claim of good names a test'
fresh; rm "$F/test/cases/1_good.sh"
expect_exit 10 "$CHECK"
expect_grep '^FAIL existence  feature:good tested: no guaranteed claim'
fresh; with '.module_refs[1].stability = "implemented"'
expect_exit 10 "$CHECK"
expect_grep '^FAIL existence  feature:good tested: good names modules that are not behaviorally verified: beta$'

# ---------------------------------------------------------------- documented
fresh; rm "$F/docs/GOOD.md"
expect_exit 10 "$CHECK"
expect_grep '^FAIL existence  feature:good documented: good names no document that is in the tree'
fresh; printf '# Product\n\nNothing here.\n' > "$F/README.md"
expect_exit 10 "$CHECK"
expect_grep '^FAIL existence  feature:good documented: README.md names none of good'"'"'s documents and not its route /features/good/'
# the route is as good as a document
printf '# Product\n\nSee https://x.test/features/good/.\n' > "$F/README.md"
expect_exit 0 "$CHECK"
# a feature with no route is named by a document or not at all
with '.route = null'
expect_exit 10 "$CHECK"
expect_grep 'README.md names none of good'"'"'s documents and not its route \(none\)'

# ---------------------------------------------------------------- enforced
fresh; with '.rule_refs[0].class = "advisory"'
expect_exit 10 "$CHECK"
expect_grep '^FAIL existence  feature:good enforced: good names no blocking, enforced rule'
fresh; with '.rule_refs[0].enforced = false'
expect_exit 10 "$CHECK"
expect_grep '^FAIL existence  feature:good enforced:'
fresh; rm "$F/.ai/repo/rules/project/good.v1.md"
expect_exit 10 "$CHECK"
expect_grep '^FAIL existence  feature:good enforced:'

# ---------------------------------------------------------------- visible
fresh; rm "$F/site/content/features/good.md"
expect_exit 10 "$CHECK"
expect_grep '^FAIL existence  feature:good visible: site/content/features/good.md is not in the tree'
fresh; rm "$F/site/public/features/good/index.html"
expect_exit 0 "$CHECK"
expect_exit 10 "$CHECK" --site "$F/site/public"
expect_grep '^FAIL existence  feature:good visible: the built site has no page features/good/index.html'
fresh; printf '<html><body>nothing</body></html>\n' > "$F/site/public/features/index.html"
expect_exit 10 "$CHECK" --site "$F/site/public"
expect_grep '^FAIL existence  feature:good visible: neither the built home page nor the features page links /features/good/'
# the home page linking it is enough
printf '<html><body><a href="/features/good/">Good</a></body></html>\n' > "$F/site/public/index.html"
expect_exit 0 "$CHECK" --site "$F/site/public"
# --site-only judges the build alone: a tree leg that fails is the structure gate's, not its
fresh; with '.rule_refs = []'
expect_exit 10 "$CHECK"
expect_exit 0 "$CHECK" --site "$F/site/public" --site-only
expect_no_grep 'enforced'
rm "$F/site/public/features/good/index.html"
expect_exit 10 "$CHECK" --site "$F/site/public" --site-only
expect_grep '^FAIL existence  feature:good visible: the built site has no page'
expect_no_grep 'enforced'

# ---------------------------------------------------------------- the backlog only shrinks
fresh; with '.rule_refs = []'
expect_exit 10 "$CHECK"
expect_exit 0 "$CHECK" --write-baseline
expect_grep 'wrote 1 exemption'
expect_grep '^feature:good enforced$' "$F/.ai/repo/existence-baseline.txt"
expect_exit 0 "$CHECK"
expect_grep '^KNOWN existence  feature:good enforced: '
expect_grep '0 finding\(s\) outside the exemptions, 1 exempted'
expect_grep '^OK existence  no finding outside the backlog; the backlog above is still owed'
expect_grep '^NOTE existence  refs/no-such-base carries no'
# a hand-edited list: a comment, a blank line, trailing spaces and a CR are not a new line
printf '# a note\n\nfeature:good enforced  \r\n' > "$F/.ai/repo/existence-baseline.txt"
expect_exit 0 "$CHECK"
expect_grep '^KNOWN existence  feature:good enforced: '
# --strict honours no exemption
expect_exit 10 "$CHECK" --strict
expect_grep '^FAIL existence  feature:good enforced: '
# a new finding beside the exemption is still refused
rm "$F/site/content/features/good.md"
expect_exit 10 "$CHECK"
expect_grep '^KNOWN existence  feature:good enforced: '
expect_grep '^FAIL existence  feature:good visible: '
# the debt is paid and the line is not removed: a stale exemption fails
: > "$F/site/content/features/good.md"; product "$good"
expect_exit 10 "$CHECK"
expect_grep '^FAIL existence  feature:good enforced: stale exemption, the finding no longer stands'

# an exemption the base revision does not carry is refused: --write-baseline cannot widen the
# list unseen. The fixture becomes a repository of its own, with the list as its base.
fresh; with '.rule_refs = []'
"$CHECK" --write-baseline >/dev/null
git -C "$F" init -q && git -C "$F" add -A && git -C "$F" -c user.email=t@t -c user.name=t commit -qm base
git -C "$F" update-ref refs/existence-base HEAD
export MJ_EXISTENCE_BASE_REF=refs/existence-base
expect_exit 0 "$CHECK"
expect_no_grep 'exemption added'
with '.rule_refs = [] | .module_refs[1].stability = "implemented"'
"$CHECK" --write-baseline >/dev/null
expect_exit 10 "$CHECK"
expect_grep '^KNOWN existence  feature:good tested: '
expect_grep '^FAIL existence  feature:good tested: exemption added, refs/existence-base does not carry it'
expect_no_grep 'feature:good enforced: exemption added'
export MJ_EXISTENCE_BASE_REF=refs/no-such-base

# ---------------------------------------------------------------- usage
fresh
expect_exit 2 "$CHECK" --no-such-flag
expect_grep 'unknown argument --no-such-flag'
expect_exit 2 timeout 10 "$CHECK" --site
expect_grep 'site needs a directory'
expect_exit 2 "$CHECK" --site-only
expect_grep 'site-only needs --site DIR'
expect_exit 2 "$CHECK" --site "$F/site/public" --site-only --write-baseline
expect_grep 'cannot write the baseline'

# ---------------------------------------------------------------- what cannot be measured
fresh; rm "$F/site/data/registry/product.json"
expect_exit 12 "$CHECK"
expect_grep '^CANNOT existence  site/data/registry/product.json is missing'
fresh; rm "$F/site/data/registry/registry.json"
expect_exit 12 "$CHECK"
expect_grep '^CANNOT existence  site/data/registry/registry.json is missing'
fresh; rm "$F/README.md"
expect_exit 12 "$CHECK"
expect_grep '^CANNOT existence  README.md is missing'
fresh
expect_exit 12 "$CHECK" --site "$F/no-such-site"
expect_grep '^CANNOT existence  the built site .* is missing'
# a model jq cannot read is not a clean model, even with no exemption to hide behind
fresh; printf '{"features": [' > "$F/site/data/registry/product.json"
expect_exit 12 "$CHECK" --strict
expect_grep '^CANNOT existence  jq could not read site/data/registry/product.json'
expect_no_grep '^OK'
fresh; printf '{"features": 3}\n' > "$F/site/data/registry/product.json"
expect_exit 12 "$CHECK" --strict
expect_grep '^CANNOT existence  jq could not read site/data/registry/product.json'
# a renamed key reads as an empty population, and an empty population is not a pass
fresh; printf '%s\n' '{"registry":{"modules":[]}}' > "$F/site/data/registry/registry.json"
expect_exit 12 "$CHECK"
expect_grep '^CANNOT existence  site/data/registry/registry.json declares no capability module'
fresh; printf '{"features":[%s]}\n' "$draft" > "$F/site/data/registry/product.json"
expect_exit 12 "$CHECK"
expect_grep '^CANNOT existence  site/data/registry/product.json holds no stable feature'
