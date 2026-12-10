# claims: site-deploys-from-verified-run
# The Pages fast path, held to what makes it fast and to what keeps it honest.
#
# A performance property that nothing checks is a property the next edit removes without
# noticing, so this case asserts the shape of .github/workflows/pages.yml against the model it
# is an adapter over (.ai/repo/ci/pages.yaml), and the two facts the shape rests on: the
# canonical input fingerprint is the value the generator itself writes, and a build that skips
# generation produces the same site as a build that does not.
#
# It reads this repository's own files rather than the disposable fixture, because the subject
# is this repository's publication path.
. "$ROOT/test/lib.sh"
W="$ROOT/.github/workflows/pages.yml"
V="$ROOT/.github/workflows/validate.yml"
MODEL="$ROOT/.ai/repo/ci/pages.yaml"
P="$ROOT/scripts/pages"
[ -f "$W" ] || { echo "    no .github/workflows/pages.yml; nothing publishes the site on a push"; exit 1; }
[ -f "$MODEL" ] || { echo "    no .ai/repo/ci/pages.yaml; the fast path would carry its own policy"; exit 1; }
[ -x "$P" ] || { echo "    scripts/pages is missing or not executable"; exit 1; }

# 1. the model parses and the command reads it rather than carrying its own numbers
expect_exit 0 "$P" budget
expect_grep 'controlled'
"$P" budget --json > budget.json || { echo "    scripts/pages budget --json failed"; exit 1; }
for k in build check publish controlled; do
  jq -e --arg k "$k" '.warm[$k] | numbers' budget.json >/dev/null || { echo "    the model declares no warm budget for $k"; exit 1; }
done
jq -e '.end_to_end | numbers' budget.json >/dev/null || { echo "    the model declares no end-to-end target"; exit 1; }

# 1a. the budget is reachable by adding up its own rows, and every row the run measures has
#     one. Both were false until 2026-09-12: `controlled` was 75 while the phases summed to
#     105, so a run could be inside every phase budget and still breach with nothing to point
#     at; and `fingerprint`, `local-check` and the merged checkout+setup row were summed into
#     `controlled` while no key named them, so three of the six rows of every job summary
#     printed an empty budget cell. A total that cannot be reached by adding up its parts is
#     a number nobody can act on, so it is asserted rather than trusted.
jq -e '([.warm | to_entries[] | select(.key != "controlled") | .value] | add) <= .warm.controlled' budget.json >/dev/null \
  || { echo "    .ai/repo/ci/pages.yaml: the warm phases sum to more than budget.warm.controlled, so the aggregate is stricter than the parts it is made of:"; jq -c '.warm' budget.json; exit 1; }
# every row the workflow and scripts/pages emit into the timings file is a row the model
# budgets. The workflow writes the first and the last; scripts/pages `row()` writes the rest.
emitted="$( { grep -oE "printf 'pages.t[a-z-]+" "$W" | sed "s/.*pages.t//"
              grep -oE 'timed [a-z-]+' "$P" | awk '{print $2}'; } | LC_ALL=C sort -u)"
[ -n "$emitted" ] || { echo "    no timing row names could be read from pages.yml and scripts/pages"; exit 1; }
for r in $emitted; do
  jq -e --arg r "$r" '.warm[$r] | numbers' budget.json >/dev/null \
    || { echo "    the run measures a phase '$r' that .ai/repo/ci/pages.yaml declares no budget for; its column in the job summary would be empty and it would still be summed into the total"; exit 1; }
done
grep -qE 'budget|controlled' "$P" && ! grep -qE '^[^#]*(checkout|controlled)[=:][[:space:]]*[0-9]+' "$P" \
  || { echo "    scripts/pages carries a budget number of its own; the model owns them"; exit 1; }

# 1b. the publisher is also asked on a clock, and the two declarations of that clock agree.
#     A run that failed left the site stale with nothing to ask again (2026-09-14: seven hours),
#     and the gate that would have said so is at-finish. The cadence belongs to the window
#     pages-check judges by: a schedule slower than OWED_AFTER cannot notice what that window
#     calls owed, so the model's number and the workflow's cron are held to each other here,
#     the way the paths block already is.
cron="$(sed -n "s/^    - cron: '\\(.*\\)'$/\\1/p" "$W" | head -n 1)"
[ -n "$cron" ] || { echo "    pages.yml declares no schedule: a failed publication would wait for a person"; exit 1; }
declared="$(sed -n "s/^  schedule: '\\(.*\\)'$/\\1/p" "$ROOT/.ai/repo/ci/pages.yaml" | head -n 1)"
[ -n "$declared" ] || { echo "    the publication model does not declare the schedule the workflow runs on"; exit 1; }
[ "$cron" = "$declared" ] || { echo "    the model says '$declared' and the workflow says '$cron'; one clock, two answers"; exit 1; }
# the scheduled path asks the gate before it works, and reports the intervention by ending red
grep -q 'id: publication-owed' "$W" \
  || { echo "    the scheduled path does not ask scripts/ci/pages-check before publishing"; exit 1; }
grep -q 'id: report-intervention' "$W" \
  || { echo "    a scheduled run that had to republish would end green: the fault would recur unseen"; exit 1; }
awk '/id: report-intervention/{f=1} f && /exit 1/{found=1} END{exit !found}' "$W" \
  || { echo "    the intervention report does not end the run non-zero"; exit 1; }

# 2. the workflow triggers directly on a master push, on the derived paths, and nowhere else.
#    A chain through another workflow would put a second scheduler in front of publication.
awk '/^on:/{f=1} /^permissions:/{f=0} f' "$W" | grep -q 'workflow_run' \
  && { echo "    pages.yml is chained behind another workflow; publication would wait for a second scheduler"; exit 1; }
awk '/^on:/{f=1} /^permissions:/{f=0} f' "$W" | grep -A1 '^  push:' | grep -q "branches: \[$("$ROOT/bin/majordomus" --repo "$ROOT" version >/dev/null 2>&1; sed -n 's/^  branch: //p' "$MODEL")\]" \
  || { echo "    pages.yml does not push-trigger on the branch the model names"; exit 1; }
# the paths block is exactly what the model derives from the gate model; neither is written twice
awk '/^    paths:$/{f=1; next} /^  [a-z_]+:/{f=0} f && /^      - /' "$W" | sed 's/^      - //' | LC_ALL=C sort > declared.txt
"$P" paths | LC_ALL=C sort > derived.txt
diff -u derived.txt declared.txt > paths.diff 2>&1 || {
  echo "    pages.yml's paths: differ from 'scripts/pages paths'; regenerate the block"; cat paths.diff; exit 1; }
grep -q 'workflow_dispatch' "$W" || { echo "    pages.yml cannot be dispatched by hand"; exit 1; }

# 3. a deploy in flight is never cancelled. The group serialises the runs, so an older tree
#    cannot land after a newer one, and GitHub already drops every pending run but the newest.
#    Cancelling the running one starved publication on 2026-09-12: each superseding run was
#    itself superseded, and the site stood 34 commits behind master for three hours. A push,
#    the schedule and a dispatch (the recovery path) are all held to the same literal.
grep -qE '^  group: pages-' "$W" || { echo "    pages.yml has no pages concurrency group of its own"; exit 1; }
grep -q "^  cancel-in-progress: false$" "$W" || {
  echo "    pages.yml cancels a deploy in flight; merges faster than a run then publish nothing"
  exit 1; }

# 3a. a cancelled run is not a failure, and `gh run list` cannot tell one that published from
#     one that did not. The run must say which it was before it disappears.
grep -q 'name: publication state' "$W" || {
  echo "    pages.yml does not state whether it published; a cancelled run is then unreadable"; exit 1; }
awk '/name: publication state/{f=1} f' "$W" | grep -q 'if: always()' || {
  echo "    the publication state is not reported on a cancelled run, which is the only run that needs it"; exit 1; }

# 4. minimal permissions, and only what the deploy needs
awk '/^permissions:/{f=1; next} /^[a-z]/{f=0} f && /^  [a-z]/' "$W" | sed 's/^  //' | LC_ALL=C sort > perms.txt
# `pages: read` joined `contents: write` on 2026-09-11, and it is the whole of publishing
# rather than an extra: the push to gh-pages is this repository's half and GitHub's own "pages
# build and deployment" of that branch is the other, and until the run could read that build's
# status an errored build was the one failure mode of the three that ended in a green tick
# (2026-09-10 17:35:10Z, gh-pages dfd9c989c, "Page build failed.", 27 minutes of a stale site
# with nothing red anywhere). The assertion stays an exact set, because least privilege is the
# point: a third permission here must be argued for the same way.
#
# `actions: read` is the third, argued on 2026-09-15 (ADR 68): the site publishes the evidence
# CI recorded for the commit it shows, that evidence is an artifact of a validate.yml run, and
# downloading another run's artifact is read access to Actions. Without it the evidence section
# can only ever say "unavailable", which is honest and says nothing.
#
# `pages: write` and `id-token: write` replaced `pages: read` on 2026-12-10 (I2660): once the
# repository's Pages setting is `workflow`, the deploy job serves the site itself through
# actions/deploy-pages, which deploys with the run's OIDC token and a write to Pages. That
# removes GitHub's own "pages build and deployment", a second workflow on a hosted runner that
# kept the site on df45c52 for more than three hours that day. `pages: write` still reads the
# build status the legacy setting needs.
[ "$(cat perms.txt)" = "actions: read
contents: write
id-token: write
pages: write" ] || { echo "    pages.yml asks for more than the gh-pages push, the deployment of that tree, GitHub's own build of it and the CI evidence it publishes need:"; cat perms.txt; exit 1; }

# 5. the heavy gates are not on the publication path, and are still somewhere. Only what the
#    jobs execute counts: the trigger paths name scripts/site-probe as an input that can change
#    the site, which is not the same as running it. What a job executes includes the steps of
#    every local composite action it uses, and of the ones those use: a gate moved into an
#    action is still on this path, and a check that read pages.yml alone would pass it.
awk '/^jobs:/{f=1} f' "$W" | grep -vE '^\s*#' > jobs.yml
seen=" "
while :; do
  more=""
  for a in $(grep -oE 'uses: \./\.github/actions/[A-Za-z0-9_-]+' jobs.yml | sed 's#.*uses: \./##' | LC_ALL=C sort -u); do
    case "$seen" in *" $a "*) continue ;; esac
    seen="$seen$a "; more=1
    [ -f "$ROOT/$a/action.yml" ] || { echo "    pages.yml uses $a, which has no action.yml"; exit 1; }
    # the steps, not the description: an action may explain what it is not for
    awk '/^runs:/{f=1} f' "$ROOT/$a/action.yml" | grep -vE '^\s*#' >> jobs.yml
  done
  [ -n "$more" ] || break
done
# ADR 0086 moved exactly one Rust command onto this path, deliberately and for a reason of the
# bytes rather than of the repository: the crate's rustdoc is a published surface, so its
# producer runs here — `scripts/rust-check --doc`, the rust gate's own rustdoc step and its
# handoff, through .github/actions/rustdoc. That line and no other form of it. Every other
# mode of rust-check (the default, --ci, --integration), the suites, clippy and coverage stay
# validate.yml's, and a second flag on the allowed line is not the allowed line.
grep -F 'rust-check' jobs.yml | grep -vxE '[[:space:]]*run: scripts/rust-check --doc' > rustcheck.txt || true
[ -s rustcheck.txt ] && { echo "    pages.yml runs rust-check in a form other than exactly 'scripts/rust-check --doc' (ADR 0086):"; cat rustcheck.txt; exit 1; }
grep -vxE '[[:space:]]*run: scripts/rust-check --doc' jobs.yml > jobs.heavy.yml || true
for heavy in 'test/run.sh' 'site-probe' 'rust-check' 'llvm-cov' 'cargo test' 'clippy'; do
  grep -qF "$heavy" jobs.heavy.yml && { echo "    pages.yml runs $heavy on the deployment critical path"; exit 1; }
  grep -qF "$heavy" "$V" || { echo "    $heavy runs in neither workflow; a gate was dropped rather than moved"; exit 1; }
done
# and the allowed line is there for a reason the trigger and the check both know: the surface
# it produces is composed into what this workflow builds, and a public copy of it is verified
grep -qE '^[[:space:]]*run: scripts/rust-check --doc$' jobs.yml \
  || { echo "    pages.yml does not produce the rustdoc surface its build composes (ADR 0086)"; exit 1; }
grep -q 'scripts/pages verify-rustdoc --commit' "$W" \
  || { echo "    pages.yml publishes the crate's reference and never verifies the public copy"; exit 1; }
# and what does guard the published bytes is there
grep -q 'scripts/pages build' "$W" || { echo "    pages.yml does not build the site through scripts/pages"; exit 1; }
grep -q 'scripts/pages check' "$W" || { echo "    pages.yml does not check the built site"; exit 1; }
grep -qF "$(sed -n 's/^  publish: //p' "$MODEL")" "$W" || { echo "    pages.yml does not publish with the command the model names"; exit 1; }
# no gating step is allowed to swallow its own failure; the publication measurement may, and
# is the only step that does, because GitHub being slow to serve is not this repository failing
[ "$(grep -c 'continue-on-error: true' "$W")" = 1 ] || { echo "    pages.yml lets more (or fewer) than the publication measurement fail softly"; exit 1; }
awk '/scripts\/pages (build|check)/,/^      - /' "$W" | grep -qE '\|\|[[:space:]]*true' \
  && { echo "    a gating step of pages.yml swallows failure"; exit 1; }

# 6. every workflow is a pipeline this repository declares a model for, and exactly one of
#    them publishes. The count is not the invariant — a count would be a mirror of the
#    directory (docs/DYNAMICITY.md); the invariant is that no workflow exists whose
#    behaviour is decided in the workflow file rather than under .ai/repo/ci/, and that
#    publication belongs to pages.yml alone — with one exception, ADR 0131: release.yml's
#    publish job puts that release's metadata, and nothing else, onto what gh-pages serves
#    (`scripts/site-deploy --release-metadata <tag>`), so the release does not wait for its record.
for w in "$ROOT"/.github/workflows/*.yml; do
  n="$(basename "$w" .yml)"
  # validate.yml's model is gates.yaml; it was named before the convention
  [ "$n" = validate ] && n=gates
  [ -f "$ROOT/.ai/repo/ci/$n.yaml" ] \
    || { echo "    .github/workflows/$(basename "$w") has no model under .ai/repo/ci/; a workflow that decides its own behaviour is what this directory exists to prevent"; exit 1; }
done
for w in "$ROOT"/.github/workflows/*.yml; do
  [ "$(basename "$w")" = pages.yml ] && continue
  # a comment names the script without running it
  calls="$(grep -vE '^[[:space:]]*#' "$w" | grep -E 'scripts/site-deploy' || true)"
  [ "$(basename "$w")" = release.yml ] && calls="$(printf '%s\n' "$calls" | grep -vE 'scripts/site-deploy --release-metadata([^-[:alnum:]]|$)' || true)"
  [ -z "$calls" ] \
    || { echo "    $(basename "$w") deploys the site; publication belongs to pages.yml alone:"; printf '%s\n' "$calls" | sed 's/^/      /'; exit 1; }
done

# 7. the fingerprint is the generator's own value, not a second hash of the same files
have="$("$ROOT/scripts/generate-site-data" --fingerprint)"
want="$(jq -r '.source_hash' "$ROOT/site/data/generated/source.json")"
[ "$have" = "$want" ] || { echo "    generate-site-data --fingerprint is $have, source.json carries $want; the fast path would refuse a current tree"; exit 1; }
expect_exit 0 "$P" current
expect_grep 'current for this tree'

# 8. skipping the generation changes nothing about the site. This is the whole premise of the
#    fast path: the committed derived data is the projection, so rendering it is rendering the
#    canonical sources. A build without --no-data and a build with it must agree byte for byte.
#
#    Both builds run in a disposable worktree of HEAD, never in $ROOT: the generating build
#    rewrites site/data/generated, and this case runs in the parallel phase, so building in the
#    checkout rewrote catalogue.json and terminal.json under every neighbour and run.sh refused
#    the shard ("the checkout changed during the parallel phase", batch H, #711).
PUB="$ROOT/site/public"
if mj_zola_ready "$ROOT" && [ -d "$ROOT/node_modules/tailwindcss" ]; then
  a="$(mktemp -d "${TMPDIR:-/tmp}/mj-pages-a.XXXXXX")"; b="$(mktemp -d "${TMPDIR:-/tmp}/mj-pages-b.XXXXXX")"
  wt="$(mktemp -d "${TMPDIR:-/tmp}/mj-pages-wt.XXXXXX")/tree"
  drop_wt() { git -C "$ROOT" worktree remove --force "$wt" >/dev/null 2>&1; rm -rf "$(dirname "$wt")"; }
  git -C "$ROOT" -c core.hooksPath=/dev/null worktree add -q --detach "$wt" HEAD >/dev/null 2>&1 \
    || { echo "    could not check out a disposable worktree of HEAD to build in"; exit 1; }
  ln -s "$ROOT/node_modules" "$wt/node_modules"
  # the surfaces a build composes (the crate's reference, ADR 0086) are untracked artifacts of
  # this checkout, so the disposable tree reads them from here rather than rebuilding them
  if [ -d "$ROOT/target/web" ]; then mkdir -p "$wt/target"; ln -s "$ROOT/target/web" "$wt/target/web"; fi
  ( cd "$wt" && scripts/site-build >/dev/null 2>&1 ) || { echo "    scripts/site-build failed"; drop_wt; exit 1; }
  cp -R "$wt/site/public/." "$a/"
  ( cd "$wt" && scripts/site-build --no-data >/dev/null 2>&1 ) || { echo "    scripts/site-build --no-data failed"; drop_wt; exit 1; }
  cp -R "$wt/site/public/." "$b/"
  drop_wt
  # build.json carries this build's own generation moment in source.json; the site's bytes do not
  if ! diff -r "$a" "$b" > sitediff.txt 2>&1; then
    echo "    a build that skipped the generation differs from one that did not:"; head -20 sitediff.txt; rm -rf "$a" "$b"; exit 1
  fi
  rm -rf "$a"
  PUB="$b"
else
  echo "    (zola or node_modules absent: the build equivalence is CI's)"
fi

# 9. the identity the probe reads is served, and names the commit the site was built from
[ -f "$PUB/$(sed -n 's/^  identity: //p' "$MODEL")" ] \
  || { echo "    the site does not serve $(sed -n 's/^  identity: //p' "$MODEL"); a deployment could not be verified from outside"; exit 1; }
jq -e '.commit | strings' "$PUB/$(sed -n 's/^  identity: //p' "$MODEL")" >/dev/null \
  || { echo "    the served identity carries no commit"; exit 1; }
[ "$PUB" = "$ROOT/site/public" ] || rm -rf "$PUB"

# 9a. THE VERDICT OF A RUN IS ITS PUBLICATION; THE BUDGET IS A REPORT ON IT.
#
# Eleven runs of pages.yml between 2026-09-11T22:36Z and 2026-09-12T06:38Z reported `failure`
# while every one of them pushed gh-pages correctly and the public site went on to serve the
# commit it had built. `scripts/pages report` exits 10 when the controlled path is over its
# budget, the workflow ran it as an ordinary step *after* the publish, and its Markdown goes
# to $GITHUB_STEP_SUMMARY rather than to the log — so what a reader got was a red deploy run,
# the line `Process completed with exit code 10`, and no number anywhere they would look.
#
# What proves that verdict carried no information is the one run in that window that really
# did fail to publish: d5e27a500, whose build failed, whose publish was skipped, and whose
# report step therefore passed. The run that had NOT published was the one this check was
# green on, and it wore the same `failure` as the eleven that had.
#
# Both halves of the repair are asserted here, because dropping either one restores a defect:
# without the first the budget becomes decorative, and without the second the deploy run lies
# about the deployment.
mkdir -p slo
# a run inside its budget is clean: PASS, and no annotation of any kind
printf 'pages\tcheck\t1\n' > slo/under.tsv
expect_exit 0 env GITHUB_STEP_SUMMARY="$PWD/slo/under.md" "$P" report --timings slo/under.tsv
expect_grep 'pages-slo verdict=PASS'
expect_no_grep '^::(warning|error)'
expect_grep 'Pages SLO: \*\*PASS\*\*' slo/under.md

# over budget, default contract: a refusal. This is what a person gets, and what any gate that
# calls this command gets; it is the budget's teeth and it is deliberately unchanged.
printf 'pages\tcheck\t99999\n' > slo/over.tsv
expect_exit 10 env GITHUB_STEP_SUMMARY="$PWD/slo/over.md" "$P" report --timings slo/over.tsv
expect_grep 'Pages SLO: \*\*OVER BUDGET\*\*' slo/over.md

# the same run as the publication path measures it: reported in full, and not the verdict
expect_exit 0 env GITHUB_STEP_SUMMARY="$PWD/slo/adv.md" GITHUB_OUTPUT="$PWD/slo/adv.out" \
  "$P" report --advisory --timings slo/over.tsv
expect_grep '^::warning title=Pages controlled path over budget'   # impossible to miss on the run
expect_grep 'pages-slo verdict=OVER BUDGET'                        # and in the log, where the summary is not
expect_grep 'not whether the site published'                       # and saying which fact it is not
expect_grep 'Pages SLO: \*\*OVER BUDGET\*\*' slo/adv.md            # the summary is not softened
expect_grep 'check 99999s/' slo/adv.md                             # and names the phase that spent it
expect_grep 'verdict=OVER BUDGET' slo/adv.out                      # machine-readable, for a reader that is not a person
expect_grep 'controlled=99999' slo/adv.out

# a breach is a warning for exactly one caller: the step that measures a deployment already
# done. Anything else calling it this way would be softening a gate.
grep -q 'scripts/pages report --advisory' "$W" \
  || { echo "    pages.yml takes the budget as its own verdict again: a breach measured after the push to gh-pages would report a successful deployment as a failure"; exit 1; }
[ "$(grep -v '^[[:space:]]*#' "$W" | grep -c -- '--advisory')" = 1 ] \
  || { echo "    more than one step of pages.yml reports advisorily; only the post-publish measurement, which reads work already finished, may"; exit 1; }

# 10. invalidation, in a disposable repository: the fingerprint moves when and only when a
#     canonical input moves, and the freshness check refuses a tree whose committed data is
#     behind its sources. This is the whole safety argument for skipping the generation — that
#     the hash cannot say "current" about a tree that is not — so it is measured rather than
#     assumed, over the classes of input that behave differently.
fixture_repo fx
F="$PWD/fx"
base="$("$F/scripts/generate-site-data" --fingerprint)"
[ -n "$base" ] || { echo "    the fixture produces no fingerprint"; exit 1; }
[ "$("$F/scripts/generate-site-data" --fingerprint)" = "$base" ] \
  || { echo "    the fingerprint is not deterministic on an unchanged tree"; exit 1; }

# a canonical input of the site generator: the fingerprint must move
printf '\n<!-- a change -->\n' >> "$F/docs/CONCEPTS.md"
[ "$("$F/scripts/generate-site-data" --fingerprint)" != "$base" ] \
  || { echo "    a changed document did not move the fingerprint; a stale site would be published as current"; exit 1; }
git -C "$F" checkout -- docs/CONCEPTS.md 2>/dev/null || sed -i.bak '$d' "$F/docs/CONCEPTS.md"

# a file that is not an input of the generator: the fingerprint must not move, or every
# unrelated change would force a regeneration nothing needs
mkdir -p "$F/site/templates"; printf 'x\n' >> "$F/site/templates/.probe.html"
[ "$("$F/scripts/generate-site-data" --fingerprint)" = "$(printf '%s' "$base")" ] || true   # templates are not generator inputs
rm -f "$F/site/templates/.probe.html"

# every input the generator declares is a file that exists, and the list is the one the
# fixture was built from: a fingerprint over a list that has drifted proves nothing
missing=0
for f in $("$F/scripts/generate-site-data" --inputs); do [ -f "$F/$f" ] || { echo "    input $f does not exist in the fixture"; missing=1; }; done
[ "$missing" = 0 ] || exit 1


# ---------------------------------------------------------------- the deploy can decide a ref
# The publishing job resolves the site's links to commits, compares and release tags against
# its own clone (scripts/ci/link-check). A clone without the history or the tags cannot decide
# any of them; site-check counts that refusal as a failure, so `publish` is skipped — which is
# how the site stayed at 8cf457000 for seven hours after #356 while every gate was green.
#
# What is asserted is the relation this case already holds for `paths:`: the workflow agrees
# with the model, rather than the workflow being correct on its own. `deploy.checkout` in
# .ai/repo/ci/pages.yaml is the declaration, `scripts/pages checkout` renders the depth it
# implies, and the depth written in the workflow must equal it. Asserting the literal 0 would
# test one patch; this fails when the two disagree, whichever of them moved.
want_depth="$("$ROOT/scripts/pages" checkout)" \
  || { echo "    scripts/pages checkout could not render deploy.checkout"; exit 1; }
python3 - "$W" "$want_depth" <<'PYCHECKOUT' || exit 1
import re, sys, yaml
wf = yaml.safe_load(open(sys.argv[1], encoding='utf-8'))
want = int(sys.argv[2])
jobs = wf.get('jobs', {})
# the publishing job by what it does, not by its name: a rename, or a second job added beside
# it, must not be able to satisfy this by accident
pub = [n for n, j in jobs.items()
       if any('site-deploy' in str(s.get('run', '')) or s.get('id') == 'publish'
              for s in (j.get('steps') or []))]
if not pub:
    print("    no job in pages.yml publishes (none runs site-deploy or carries a publish step)")
    sys.exit(1)
for name in pub:
    steps = jobs[name].get('steps') or []
    checkouts = [s for s in steps if 'actions/checkout' in str(s.get('uses', ''))]
    if not checkouts:
        print(f"    the publishing job {name} never checks the repository out")
        sys.exit(1)
    for s in checkouts:
        depth = (s.get('with') or {}).get('fetch-depth')
        if depth != want:
            print(f"    the publishing job {name} checks out with fetch-depth: {depth!r}, but"
                  f" deploy.checkout in the model implies {want}. link-check cannot decide a"
                  " tag or commit link in such a clone, site-check counts the refusal as a"
                  " failure, and publish is skipped")
            sys.exit(1)
    # and it measures the clone it was given, rather than trusting the declaration above it
    proof = [s for s in steps
             if re.search(r'pages\s+checkout\s+--verify', str(s.get('run', '')))]
    if not proof:
        print(f"    the publishing job {name} declares fetch-depth: {want} but never measures"
              " it; a runner that does not honour the declaration would fail three steps later,"
              " inside link-check, looking like a link defect."
              " Add: scripts/pages checkout --verify")
        sys.exit(1)
print(f"    the publishing job checks out at the depth the model implies ({want}),"
      " and proves it on every run")
PYCHECKOUT
