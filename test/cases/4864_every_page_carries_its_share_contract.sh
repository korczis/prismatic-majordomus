# majordomus-covers: script:scripts/site-check
# Every page the build publishes is classified, and every content page carries the share
# contract in its head (rule project.every-page-carries-its-share-contract, issue I4869).
#
# What is proved:
#
#   - the validator's own tests hold: a valid fixture tree and a new valid page with its copy
#     pass without being named anywhere, and every mutation the rule names (a missing or
#     duplicated tag, a canonical to the homepage or to nothing, a noindex page in the sitemap,
#     an alternate that does not answer, an image that is not one or is mis-declared, a raw tag
#     or a local path in a value, a 404 with a canonical, a stray file) is refused with its own
#     finding; the step that finishes every head (scripts/lib/page-head.mjs, I4871) holds its own
#     tests, and scripts/site-build runs it after every other pass over the pages;
#   - scripts/site-check's relay of the validator, run as site-check runs it against a
#     stand-in validator, fails on a FAIL line, fails on a non-zero exit that printed nothing
#     (the swallowed status), and passes a clean run;
#   - the chain to publication holds: scripts/pages check runs scripts/site-check, and the
#     deploy job of pages.yml runs scripts/pages check before it pushes gh-pages; and
#     validate.yml's site job runs scripts/site-check before a pull request can land.
. "$ROOT/test/lib.sh"
mj_runs node || skip "$(mj_runs_why node)"

node --test --test-reporter=tap "$ROOT/scripts/lib/share-check.test.mjs" "$ROOT/scripts/lib/page-head.test.mjs" > unit.txt 2>&1 \
  || { echo "    the validator's tests fail"; grep -E '^not ok|error:' unit.txt | head -20; exit 1; }
grep -q '^# fail 0$' unit.txt || { echo "    the validator's tests did not report"; tail -5 unit.txt; exit 1; }

# The step that finishes the heads runs in the build, last: after the documentation index, which
# keeps the full titles a visitor searches, and no later pass writes a page (I4871).
heads_run_last() {
  awk '/docs-index\.mjs" "\$PUBLIC"/{index_at=NR} /^[^#]*page-head\.mjs" "\$PUBLIC"/{head_at=NR} /^[^#]*(site-i18n|diagrams|docs-index)\.mjs" /{last=NR} END{exit !(index_at && head_at > index_at && head_at > last)}' "$1"
}
heads_run_last "$ROOT/scripts/site-build" \
  || { echo "    scripts/site-build does not finish the heads after every other pass"; exit 1; }
grep -v 'page-head\.mjs"' "$ROOT/scripts/site-build" > build-unplugged
if heads_run_last build-unplugged; then echo "    the build assertion passed its mutant"; exit 1; fi

# The relay, cut from scripts/site-check as it is, run against a stand-in validator.
awk '/^# 13n\. /{on=1; print; next} on && /^# [0-9]+[a-z]?\. /{exit} on' "$ROOT/scripts/site-check" > relay.sh
grep -q 'scripts/lib/share-check.mjs' relay.sh \
  || { echo "    scripts/site-check no longer runs scripts/lib/share-check.mjs in section 13n"; exit 1; }
relay() {  # relay <stand-in body>: prints the fails the relay counted, then BAD lines
  mkdir -p stub/scripts/lib
  printf '%s\n' "$1" > stub/scripts/lib/share-check.mjs
  ROOT="$PWD/stub" PUB="$PWD/stub/public" bash -c '
    fails=0; bad() { echo "BAD $*"; fails=$((fails+1)); }
    . ./relay.sh
    echo "fails=$fails"'
}
out="$(relay 'console.log("OK   share      clean"); process.exit(0);')"
printf '%s\n' "$out" | grep -q '^fails=0$' || { echo "    a clean run was counted as a failure:"; printf '%s\n' "$out"; exit 1; }
out="$(relay 'console.log("FAIL share      /x/: no og:image"); process.exit(10);')"
printf '%s\n' "$out" | grep -q '^fails=1$' || { echo "    a FAIL line was not counted:"; printf '%s\n' "$out"; exit 1; }
printf '%s\n' "$out" | grep -q '^FAIL share      /x/: no og:image$' || { echo "    the finding was not relayed verbatim"; exit 1; }
out="$(relay 'process.exit(10);')"
printf '%s\n' "$out" | grep -q '^BAD share share-check exited 10 and printed nothing' \
  || { echo "    a silent non-zero exit was swallowed:"; printf '%s\n' "$out"; exit 1; }
out="$(relay 'console.error("TypeError: boom"); process.exit(1);')"
printf '%s\n' "$out" | grep -q '^FAIL share      TypeError: boom$' \
  || { echo "    a crash's output was not turned into a failure:"; printf '%s\n' "$out"; exit 1; }

# The chain to publication.
grep -qE '"\$ROOT/scripts/site-check"' "$ROOT/scripts/pages" \
  || { echo "    scripts/pages no longer runs scripts/site-check"; exit 1; }
awk '/^  deploy:/{on=1} on && /run: scripts\/pages check/{found=1} END{exit !found}' "$ROOT/.github/workflows/pages.yml" \
  || { echo "    pages.yml's deploy job no longer runs scripts/pages check"; exit 1; }
# and the other gate before a merge: validate.yml's site job runs scripts/site-check (I4879)
site_job_runs_site_check() {
  awk '/^  site:/{on=1; next} on && /^  [a-z][a-z0-9_-]*:/{on=0} on && /^[^#]*run: .*scripts\/site-check/{found=1} END{exit !found}' "$1"
}
site_job_runs_site_check "$ROOT/.github/workflows/validate.yml" \
  || { echo "    validate.yml's site job no longer runs scripts/site-check"; exit 1; }
# the assertion is held to its own mutants: the step removed, and the step commented out
grep -v 'scripts/site-check --no-sync' "$ROOT/.github/workflows/validate.yml" > validate-unplugged.yml
sed 's|^\( *\)\(run: .*scripts/site-check --no-sync\)|\1# \2|' "$ROOT/.github/workflows/validate.yml" > validate-commented.yml
for m in validate-unplugged.yml validate-commented.yml; do
  if site_job_runs_site_check "$m"; then echo "    the site-job assertion passed its mutant $m"; exit 1; fi
done
grep -q 'scripts/lib/share-check.test.mjs' "$ROOT/.ai/repo/rules/project/every-page-carries-its-share-contract.v2.md" \
  || { echo "    the rule no longer names its tests"; exit 1; }
echo "    the validator, its relay in site-check and the chain to publication hold"
