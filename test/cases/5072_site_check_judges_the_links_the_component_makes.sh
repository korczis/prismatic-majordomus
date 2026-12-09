# majordomus-covers: script:scripts/site-check
# site-check judges a page's forge links by the links site/templates/source-links.html makes,
# in every state of the build, and never expects a branch.
#
# Since I4298 the component names no branch: a build pinned at a commit links into the forge at
# that commit, and a build that names none (a dirty tree, an unknown commit, no build.json)
# links the build's own record, /build.json, instead. site-check still expected master links
# for the unpinned builds, so the suite's case 12, whose build is dirty by construction (its
# data generation observes HEAD and rewrites delivery.json), failed 374 checks on master
# (e955bb3f) and every pull request after it. This holds checks 15 and 16's link halves,
# through `scripts/site-check --forge-links`, on pages rendered by Zola from the real component
# and the real lines of command.html and responsibility.html:
#
#   pinned     a clean build at a commit passes, every link into the forge at that commit;
#   unpinned   a dirty build, a build of an unknown commit and a build with no build.json each
#              pass, every link answering /build.json; the checkout-local path is still named
#              and never linked;
#   refused    the pages of one state are refused when judged as another: forge links judged
#              as unpinned, /build.json links judged as pinned, and a page that names master
#              where the component names nothing (the mode's old expectation) — exit 10, each
#              finding named; a page missing for a command is refused too.
. "$ROOT/test/lib.sh"
mj_zola_ready "$ROOT" || {
  [ "${CI:-}" != true ] || { echo "    zola is not ready on CI, where the site cases must run: $(mj_zola_why "$ROOT")"; exit 1; }
  skip "$(mj_zola_why "$ROOT")"
}
command -v jq >/dev/null || skip "jq absent"
CHECK="$ROOT/scripts/site-check"
REPO_URL="$(jq -r .repository_url "$ROOT/site/data/generated/project.json")"
COMMIT="$(git -C "$ROOT" rev-parse HEAD)"
# the real lines that write the links, so a change to either template is judged here
EVID="$(grep -F '{% for t in c.tests.behaviour %}' "$ROOT/site/templates/command.html" || true)"
FILES="$(grep -F '{% for f in r.files %}' "$ROOT/site/templates/responsibility.html" || true)"
IMPL="$(grep -F '<source_blob path={r.implementation} />' "$ROOT/site/templates/responsibility.html" || true)"
for v in EVID FILES IMPL; do
  [ -n "$(eval "printf '%s' \"\$$v\"")" ] || { echo "    the template line for $v is gone; this case reads it"; exit 1; }
done

# render <name> <build.json content, or ""> -> a fixture site at $T/<name>, built
render() {
  local s="$T/$1"
  mkdir -p "$s/templates" "$s/content/commands" "$s/content/supervises" "$s/data/generated"
  cp "$ROOT/site/templates/source-links.html" "$s/templates/source-links.html"
  printf 'base_url = "https://fixture.test"\n' > "$s/config.toml"
  printf '{"repository_url": "%s"}\n' "$REPO_URL" > "$s/data/generated/project.json"
  # the behaviour list carries both cases: the negative line is the same markup over another list
  printf '%s\n' '{"commands": [{"name": "check", "tests": {"behaviour": ["04_start_check", "108c_scope_after_a_dirty_start"], "negative": []}}]}' \
    > "$s/data/generated/commands.json"
  printf '%s\n' '{"does": [{"slug": "policy", "implementation": "lib/common.sh", "files": [
    {"path": ".ai/repo/policy.yaml", "forge": "blob"}, {"path": "share/schemas", "forge": "tree"},
    {"path": ".ai/local/state.yaml", "forge": null}]}]}' > "$s/data/generated/readme.json"
  [ -z "$2" ] || printf '%s\n' "$2" > "$s/data/build.json"
  printf '{{ section.title }}\n' > "$s/templates/section.html"
  printf 'home\n' > "$s/templates/index.html"
  { printf '{%%- set cs = load_data(path="data/generated/commands.json") -%%}{%%- set c = cs.commands | first -%%}\n'; printf '%s\n' "$EVID"; } \
    > "$s/templates/command-fixture.html"
  { printf '{%%- set rs = load_data(path="data/generated/readme.json") -%%}{%%- set r = rs.does | first -%%}\n'; printf '%s\n%s\n' "$FILES" "$IMPL"; } \
    > "$s/templates/responsibility-fixture.html"
  printf '+++\n+++\n' > "$s/content/commands/_index.md"
  printf '+++\n+++\n' > "$s/content/supervises/_index.md"
  printf '+++\ntitle = "check"\ntemplate = "command-fixture.html"\n+++\n' > "$s/content/commands/check.md"
  printf '+++\ntitle = "policy"\ntemplate = "responsibility-fixture.html"\n+++\n' > "$s/content/supervises/policy.md"
  ( cd "$s" && zola build >"$s.zola.log" 2>&1 ) || { echo "    zola could not build the $1 fixture:"; sed 's/^/      /' "$s.zola.log"; exit 1; }
  [ -f "$s/public/commands/check/index.html" ] && [ -f "$s/public/supervises/policy/index.html" ] \
    || { echo "    the $1 fixture has no command or responsibility page"; exit 1; }
}
# judge <name> <build.json> <want exit> [<grep>...]: --forge-links over a fixture's pages
judge() {
  local name="$1" build="$2" want="$3" rc=0 out; shift 3
  out="$("$CHECK" --forge-links "$T/$name/public" "$T/$name/data/generated" "$build" 2>&1)" || rc=$?
  [ "$rc" = "$want" ] || { echo "    $name judged by $build: exit $rc, want $want"; printf '%s\n' "$out" | sed 's/^/      /'; exit 1; }
  for g in "$@"; do
    printf '%s\n' "$out" | grep -qF -- "$g" || { echo "    $name judged by $build does not say: $g"; printf '%s\n' "$out" | sed 's/^/      /'; exit 1; }
  done
}

# ---------------------------------------------------------------- pinned
render clean "{\"commit\": \"$COMMIT\", \"dirty\": false}"
P="$T/clean/public"
grep -qF "href=\"$REPO_URL/blob/$COMMIT/test/cases/04_start_check.sh\"" "$P/commands/check/index.html" \
  || { echo "    the clean fixture's evidence link is not at the commit; the fixture proves nothing"; exit 1; }
judge clean "$T/clean/data/build.json" 0 "into the forge at ${COMMIT:0:12}"

# ---------------------------------------------------------------- unpinned, three ways
render dirty "{\"commit\": \"$COMMIT\", \"dirty\": true}"
render unknown '{"commit": "unknown", "dirty": false}'
render absent ""
for s in dirty unknown absent; do
  P="$T/$s/public"
  if grep -qE 'blob/|tree/' "$P/commands/check/index.html" "$P/supervises/policy/index.html"; then
    echo "    the $s fixture links into the forge; the component names no branch and no commit there"; exit 1
  fi
  grep -qF 'href="https://fixture.test/build.json"' "$P/commands/check/index.html" \
    || { echo "    the $s fixture's evidence link does not answer /build.json"; exit 1; }
  judge "$s" "$T/$s/data/build.json" 0 "every evidence and file link answers /build.json"
done
# the checkout-local path: named, and not linked even to the record
grep -qF '>.ai/local/state.yaml</code>' "$T/dirty/public/supervises/policy/index.html" \
  || { echo "    the checkout-local path is not named as code on the dirty page"; exit 1; }

# ---------------------------------------------------------------- refused
# forge links judged as an unpinned build: nothing answers the record
judge clean "$T/absent/data/build.json" 10 \
  "FAIL command      check: 04_start_check is not linked on the page" \
  "FAIL supervises   policy: does not link .ai/repo/policy.yaml as blob" \
  "FAIL supervises   policy: does not link share/schemas as tree" \
  "FAIL supervises   policy: does not link lib/common.sh as blob"
# record links judged as a pinned build: nothing points into the forge at the commit
judge dirty "$T/clean/data/build.json" 10 "FAIL command      check: 108c_scope_after_a_dirty_start is not linked on the page"
# a page that names master where the component names nothing is not what the build meant
M="$T/master"; cp -R "$T/dirty" "$M"
sed "s#href=\"https://fixture.test/build.json\"#href=\"$REPO_URL/blob/master/test/cases/04_start_check.sh\"#" \
  "$T/dirty/public/commands/check/index.html" > "$M/public/commands/check/index.html"
judge master "$M/data/build.json" 10 "FAIL command      check: 04_start_check is not linked on the page"
# a link to the checkout-local path is refused, pinned and unpinned
L="$T/local"; cp -R "$T/dirty" "$L"
sed 's#<code\([^>]*\)>.ai/local/state.yaml</code>#<a href="https://fixture.test/build.json" class="x">.ai/local/state.yaml</a>#' \
  "$T/dirty/public/supervises/policy/index.html" > "$L/public/supervises/policy/index.html"
judge local "$L/data/build.json" 10 "FAIL supervises   policy: links .ai/local/state.yaml, which git does not track"
# ... and pinned, where a forge link to it is what would 404
LP="$T/localpinned"; cp -R "$T/clean" "$LP"
sed "s#<code\\([^>]*\\)>.ai/local/state.yaml</code>#<a href=\"$REPO_URL/blob/$COMMIT/.ai/local/state.yaml\">.ai/local/state.yaml</a>#" \
  "$T/clean/public/supervises/policy/index.html" > "$LP/public/supervises/policy/index.html"
judge localpinned "$LP/data/build.json" 10 "FAIL supervises   policy: links .ai/local/state.yaml, which git does not track"
# evidence and files the repository does not hold are named, whatever the links say
G="$T/gone"; cp -R "$T/clean" "$G"
jq '.commands[0].tests.negative = ["0_no_such_case"]' "$T/clean/data/generated/commands.json" > "$G/data/generated/commands.json"
jq '.does[0].files += [{"path": "no/such/file.md", "forge": null}]' "$T/clean/data/generated/readme.json" > "$G/data/generated/readme.json"
judge gone "$G/data/build.json" 10 \
  "FAIL command      check: evidence names test/cases/0_no_such_case.sh, which does not exist" \
  "FAIL supervises   policy: names no/such/file.md, which does not exist" \
  "FAIL supervises   policy: does not name no/such/file.md"
# a command and a responsibility with no page
rm "$M/public/commands/check/index.html" "$M/public/supervises/policy/index.html"
judge master "$M/data/build.json" 10 "FAIL command      no page for check" "FAIL supervises   no page for policy"
# and the mode refuses what it cannot read
rc=0; "$CHECK" --forge-links "$T/nowhere" "$T/clean/data/generated" >/dev/null 2>&1 || rc=$?
[ "$rc" = 12 ] || { echo "    --forge-links over a missing public directory exited $rc, want 12"; exit 1; }
exit 0
