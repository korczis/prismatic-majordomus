# majordomus-covers: none
# A rebuild is asked for when it is the thing that helps, and never when it would preempt.
#
# An owed publication has two causes and two remedies. If gh-pages does not carry the trunk's
# site, deploying is the fix. If gh-pages is right and GitHub's own builder errored, deploying
# again changes nothing — the tree it would push is already there — and only a direct request
# repairs it. On 2026-09-14 three consecutive builds of a correct tree errored with "Page build
# failed." and no message, and a request built the identical commit successfully.
#
# Two hazards, both observed rather than imagined:
#
#   A request PREEMPTS a build in flight: asking while GitHub is building kills that build, so
#   one slow build becomes two failed ones. The predicate must be "this commit's build errored
#   AND nothing is building".
#
#   The state is not stable under one reading — `building` at 01:03 was `errored` minutes later,
#   and the repository-level status disagreed with the per-build list at the same moment.
#
# The fixture is a `gh` on PATH: every state is a row it prints, and the POST is a file it
# appends to, so "did it ask?" is a question with a yes-or-no answer rather than a guess.
. "$ROOT/test/lib.sh"

P="$ROOT/scripts/pages"
[ -x "$P" ] || { echo "    scripts/pages is missing"; exit 1; }
C=1111111111111111111111111111111111111111   # the commit under test
O=2222222222222222222222222222222222222222   # some other commit

mkdir -p "$T/bin"
cat > "$T/bin/gh" <<'STUB'
#!/bin/sh
# `gh api repos/<slug>/pages/builds --jq ...` prints the rows MJ_STUB_ROWS holds;
# `gh api -X POST repos/<slug>/pages/builds` records that it was asked.
case "$*" in
  *"-X POST"*) printf 'asked\n' >> "$MJ_STUB_POSTS"; printf '{"status":"queued"}\n'; exit 0 ;;
  # the run behind a build in flight, as GitHub answers it: the caller's own --jq reads it
  *actions/runs*)
    case "$2" in */jobs*) f="$MJ_STUB_JOBS" ;; *) f="$MJ_STUB_RUNS" ;; esac
    [ -s "$f" ] || exit 1
    [ "$3" = --jq ] || exit 2
    exec jq -r "$4" "$f" ;;
esac
[ -n "${MJ_STUB_ROWS:-}" ] && [ -f "$MJ_STUB_ROWS" ] || exit 1
cat "$MJ_STUB_ROWS"
STUB
chmod +x "$T/bin/gh"

rows() { printf '%s\n' "$@" > "$T/rows"; }
# run_with <status>:<started> ...: GitHub's unfinished run of the branch, with these jobs
run_with() {
  printf '{"workflow_runs":[{"id":7,"status":"queued","created_at":"%s"},{"id":6,"status":"completed","created_at":"%s"}]}\n' "$old" "$old" > "$T/runs"
  printf '%s\n' "$@" | jq -R 'capture("^(?<status>[a-z_]+)=(?<started_at>.*)$")' | jq -s '{jobs: .}' > "$T/jobs"
}
posts() { wc -l < "$T/posts" 2>/dev/null | tr -d ' '; }
rebuild() {
  : > "$T/posts"
  rc=0
  ( cd "$ROOT" && PATH="$T/bin:$PATH" GITHUB_REPOSITORY=owner/repo MJ_STUB_ROWS="$T/rows" MJ_STUB_POSTS="$T/posts" \
      MJ_STUB_RUNS="$T/runs" MJ_STUB_JOBS="$T/jobs" \
      "$P" rebuild --commit "$C" ) > "$T/out.txt" 2>&1 || rc=$?
}

# ---------------------------------------------------------------- 1. errored, nothing in flight
rows "errored	$C	Page build failed."
rebuild
[ "$rc" = 0 ] || { echo "    an errored build with nothing in flight answered $rc, not 0"; cat "$T/out.txt"; exit 1; }
[ "$(posts)" = 1 ] || { echo "    the rebuild was not requested ($(posts) request(s))"; cat "$T/out.txt"; exit 1; }
grep -q 'errored' "$T/out.txt" || { echo "    the output does not say why it asked"; cat "$T/out.txt"; exit 1; }
echo "    an errored build with nothing in flight is asked for again"

# ---------------------------------------------------------------- 2. this commit is building
# A build that started a minute ago is not hung: it is waited on, with its own exit (13).
young="$(date -u -d '-60 seconds' +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || date -u -v-60S +%Y-%m-%dT%H:%M:%SZ)"
old="2026-01-01T00:00:00Z"   # older than any deploy.build_hung_after
rows "building	$C	no message	$young"
rebuild
[ "$rc" = 13 ] || { echo "    a build in flight answered $rc, not 13"; cat "$T/out.txt"; exit 1; }
[ "$(posts)" = 0 ] || { echo "    a request was sent while GitHub was building: that preempts the build"; exit 1; }
grep -q 'preempt' "$T/out.txt" || { echo "    the refusal does not say what it protects"; cat "$T/out.txt"; exit 1; }
# and it is this commit's own build that held it off, read before anything else is asked: the
# newest-build check of section 3 would also refuse here, and must not be the only guard
grep -q "a build of ${C:0:12} is building" "$T/out.txt" \
  || { echo "    the refusal does not name this commit's build in flight"; cat "$T/out.txt"; exit 1; }
echo "    a build in flight is left alone, and the refusal names the preemption"

# a build whose start time cannot be read is never taken for an old one
rows "building	$C	no message"
rebuild
[ "$rc" = 13 ] && [ "$(posts)" = 0 ] || { echo "    a build in flight with no start time answered $rc and $(posts) request(s), not 13 and 0"; cat "$T/out.txt"; exit 1; }

# ---------------------------------------------------------------- 2b. this commit's build is hung
# I3902: on 2026-10-22 a build stayed `building` for 47 minutes while the site served the
# previous commit, and the old predicate refused every request for as long as it did. Past
# deploy.build_hung_after the build in flight is replaced, and the line says why.
rows "building	$C	no message	$old"
run_with "completed=$old" "in_progress=$old"
rebuild
[ "$rc" = 0 ] || { echo "    a hung build answered $rc, not 0"; cat "$T/out.txt"; exit 1; }
[ "$(posts)" = 1 ] || { echo "    a hung build was not replaced ($(posts) request(s))"; cat "$T/out.txt"; exit 1; }
grep -q 'hung' "$T/out.txt" || { echo "    the request does not say the build was hung"; cat "$T/out.txt"; exit 1; }
echo "    a build in flight past deploy.build_hung_after is hung, and is replaced"

# Waiting is not hanging. On 2026-12-25 GitHub's run built the tree in 34 seconds and then waited
# for a runner for its deploy job; the builds API said `building` for three and a half hours, the
# scheduled run read that as hung and replaced it, and the new build began the wait again.
rows "building	$C	no message	$old"
run_with "completed=$old" "queued=$old"
rebuild
[ "$rc" = 13 ] && [ "$(posts)" = 0 ] || { echo "    a build that waits for a runner answered $rc and $(posts) request(s), not 13 and 0"; cat "$T/out.txt"; exit 1; }
grep -q 'waiting for a runner' "$T/out.txt" || { echo "    the refusal does not say the build waits for a runner"; cat "$T/out.txt"; exit 1; }
# and once its job runs, its age is counted from there, not from the request hours before
run_with "completed=$old" "in_progress=$young"
rebuild
[ "$rc" = 13 ] && [ "$(posts)" = 0 ] || { echo "    a build that has just begun to run answered $rc and $(posts) request(s), not 13 and 0"; cat "$T/out.txt"; exit 1; }
grep -q 'after its wait for a runner' "$T/out.txt" || { echo "    the refusal does not name the wait"; cat "$T/out.txt"; exit 1; }
# a run that cannot be read is no licence to preempt; no unfinished run at all leaves the bound
: > "$T/runs"
rebuild
[ "$rc" = 12 ] && [ "$(posts)" = 0 ] || { echo "    an unreadable run answered $rc and $(posts) request(s), not 12 and 0"; cat "$T/out.txt"; exit 1; }
printf '{"workflow_runs":[{"id":6,"status":"completed","created_at":"%s"}]}\n' "$old" > "$T/runs"
rebuild
[ "$rc" = 0 ] && [ "$(posts)" = 1 ] || { echo "    a build with no run behind it answered $rc and $(posts) request(s), not 0 and 1"; cat "$T/out.txt"; exit 1; }
run_with "completed=$old" "in_progress=$old"
echo "    a build that waits for a runner, or has just been given one, is not hung"

# ---------------------------------------------------------------- 3. another commit is building
#     The newest build is what "nothing is building" is asked about — a request is repository-wide
#     and would preempt a build of anything, not only of this commit.
rows "building	$O	no message	$young" "errored	$C	Page build failed."
rebuild
[ "$rc" = 13 ] || { echo "    a build of another commit in flight answered $rc, not 13"; cat "$T/out.txt"; exit 1; }
[ "$(posts)" = 0 ] || { echo "    a request was sent while another commit was building"; exit 1; }
echo "    a build of another commit in flight is left alone too"
rows "building	$O	no message	$old" "errored	$C	Page build failed."
rebuild
[ "$rc" = 0 ] && [ "$(posts)" = 1 ] || { echo "    a hung build of another commit blocked the rebuild ($rc, $(posts) request(s))"; cat "$T/out.txt"; exit 1; }
echo "    and a hung build of another commit is replaced as well"

# ---------------------------------------------------------------- 4. already built: nothing to ask
rows "built	$C	no message"
rebuild
[ "$rc" = 0 ] || { echo "    a successful build answered $rc, not 0"; cat "$T/out.txt"; exit 1; }
[ "$(posts)" = 0 ] || { echo "    a rebuild was requested for a build that had succeeded"; exit 1; }
echo "    a build that succeeded is not asked for again"

# ---------------------------------------------------------------- 5. unreadable: refuse, never ask
: > "$T/rows"
rebuild
[ "$rc" = 12 ] || { echo "    an unreadable state answered $rc, not 12"; cat "$T/out.txt"; exit 1; }
[ "$(posts)" = 0 ] || { echo "    a request was sent without knowing the state"; exit 1; }
grep -q 'blindly' "$T/out.txt" || { echo "    the refusal does not say it will not ask blindly"; cat "$T/out.txt"; exit 1; }
echo "    a state that cannot be read is a refusal, not a blind request"

# ---------------------------------------------------------------- 6. the advice names the remedy
grep -q 'scripts/pages rebuild' "$P" \
  || { echo "    nothing points a reader at the remedy; 'dispatch the workflow' is a loop when the tree is already right"; exit 1; }
echo "    the errored verdict names the command that repairs it"

# ---------------------------------------------------------------- 7. the scheduled path chooses
# A remedy nothing calls is a remedy nobody has. The publisher's scheduled run finds a publication
# owed and then has to choose: deploy when gh-pages does not carry the tree, ask for a rebuild when
# it does and GitHub's build of it errored. Without the choice the loop redeploys an identical tree
# every thirty minutes, achieving nothing while looking like it is trying — the 2026-09-10 shape,
# where a built-then-errored commit left the site 27 minutes stale with every repository-owned
# signal green.
WF="$ROOT/.github/workflows/pages.yml"
[ -f "$WF" ] || { echo "    the pages workflow is missing"; exit 1; }
grep -q 'id: remedy' "$WF" \
  || { echo "    the scheduled path does not choose a remedy: one cause would be treated as both"; exit 1; }
awk '/id: remedy/{f=1} f{print} /^      - id: ask-rebuild/{exit}' "$WF" | grep -q 'pages built' \
  || { echo "    the remedy is chosen without reading the build state"; exit 1; }
awk '/id: ask-rebuild/{f=1; print; next} f && /^      - |^  [a-z][a-z-]*:$/{exit} f{print}' "$WF" | grep -q 'pages rebuild' \
  || { echo "    nothing asks for a rebuild: the errored-build cause has no remedy wired"; exit 1; }
# The request is a write to GitHub's Pages builder; the workflow grants `pages: read`, and a job
# that asks without `pages: write` is refused every time, so the remedy would exist only on paper.
job_of_rebuild="$(awk '/^  [a-z][a-z-]*:$/{j=$1} /id: ask-rebuild/{print j; exit}' "$WF" | tr -d ':')"
[ -n "$job_of_rebuild" ] || { echo "    no job of the workflow carries the ask-rebuild step"; exit 1; }
awk -v j="  $job_of_rebuild:" '$0 == j {f=1; next} /^  [a-z][a-z-]*:$/ {f=0} f' "$WF" | grep -qE '^      pages: write$' \
  || { echo "    the $job_of_rebuild job asks for a rebuild without pages: write; GitHub refuses the request"; exit 1; }
awk -v j="  $job_of_rebuild:" '$0 == j {f=1; next} /^  [a-z][a-z-]*:$/ {f=0} f' "$WF" | grep -qE '^      actions: read$' \
  || { echo "    the $job_of_rebuild job cannot read the run behind a build in flight (no actions: read)"; exit 1; }
# and neither the reference nor the deploy runs when the remedy is a rebuild: deploying an
# identical tree and asking for a rebuild of it at once is the loop this exists to stop
awk '$0 == "  rustdoc:" {f=1; next} /^  [a-z][a-z-]*:$/ {f=0} f' "$WF" | grep -qE "needs\.owed\.outputs\.remedy == 'deploy'" \
  || { echo "    the jobs that deploy are not held off when the remedy is a rebuild: it would deploy and ask"; exit 1; }
echo "    the scheduled path reads the state and chooses deploy or rebuild"

# ---------------------------------------------------------------- 8. only a right tree is rebuilt
# The choice itself, run rather than read: the remedy step's own script, lifted from the workflow,
# in a clone whose gh-pages names a commit, beside a `scripts/pages` that reports an errored build.
# A rebuild repairs an errored build of the trunk's tree and nothing else. When gh-pages carries an
# older tree — a push deploy that failed before publishing, over a build that had errored too —
# rebuilding republishes the stale site and skips the deploy on every scheduled run, for ever.
step="$T/remedy.sh"
awk '/^      - id: remedy$/{f=1; next} f && /^      - /{exit} f && /^        run: \|$/{r=1; next} r{print}' "$WF" \
  | sed 's/^          //' > "$step"
grep -q 'pages built' "$step" || { echo "    the remedy step's script could not be lifted from the workflow"; exit 1; }
R="$T/repo"; mkdir -p "$R/scripts"
git init -q "$R"
printf '#!/bin/sh\nprintf '"'"'errored\\t%%s\\tPage build failed.\\n'"'"' "$(git rev-parse origin/gh-pages)"\n' > "$R/scripts/pages"
chmod +x "$R/scripts/pages"
git -C "$R" -c user.name=t -c user.email=t@t add -A
git -C "$R" -c user.name=t -c user.email=t@t commit -q -m trunk
trunk="$(git -C "$R" rev-parse HEAD)"
remedy_for() {   # $1: the commit gh-pages' build.json names
  git -C "$R" checkout -q --orphan pub
  git -C "$R" rm -rq --cached . 2>/dev/null || true
  printf '{\n  "schema": 1,\n  "commit": "%s",\n  "surfaces": [ { "commit": "%s" } ]\n}\n' "$1" "$trunk" > "$R/build.json"
  git -C "$R" -c user.name=t -c user.email=t@t add build.json
  git -C "$R" -c user.name=t -c user.email=t@t commit -q -m "deploy: site from $1"
  git -C "$R" update-ref refs/remotes/origin/gh-pages HEAD
  git -C "$R" checkout -q -f "$trunk"
  git -C "$R" branch -q -D pub
  rm -f "$R/build.json"
  : > "$T/gh_output"; : > "$T/summary"
  rc=0
  ( cd "$R" && GITHUB_OUTPUT="$T/gh_output" GITHUB_STEP_SUMMARY="$T/summary" bash -e "$step" ) \
    > "$T/step.out" 2>&1 || rc=$?
  [ "$rc" = 0 ] || { echo "    the remedy step failed ($rc)"; cat "$T/step.out"; exit 1; }
  sed -n 's/^remedy=//p' "$T/gh_output"
}
got="$(remedy_for "$trunk")"
[ "$got" = rebuild ] || { echo "    an errored build of the trunk's own tree chose '$got', not rebuild"; cat "$T/step.out"; exit 1; }
# a build of the trunk's own tree still in flight goes to the rebuild too, which replaces it once
# hung and otherwise waits; deploying would push the identical tree again (I3902)
printf '#!/bin/sh\nprintf '"'"'building\\t%%s\\tno message\\t2026-01-01T00:00:00Z\\n'"'"' "$(git rev-parse origin/gh-pages)"\n' > "$R/scripts/pages"
got="$(remedy_for "$trunk")"
[ "$got" = rebuild ] || { echo "    a build in flight of the trunk's own tree chose '$got', not rebuild"; cat "$T/step.out"; exit 1; }
printf '#!/bin/sh\nprintf '"'"'errored\\t%%s\\tPage build failed.\\n'"'"' "$(git rev-parse origin/gh-pages)"\n' > "$R/scripts/pages"
got="$(remedy_for 3333333333333333333333333333333333333333)"
[ "$got" = deploy ] || {
  echo "    an errored build of an OLDER tree chose '$got', not deploy: it would rebuild a stale site"
  cat "$T/step.out"; exit 1; }
echo "    an errored build is rebuilt only when gh-pages carries the trunk's tree; a stale one is deployed"
