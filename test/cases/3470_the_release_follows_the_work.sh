# majordomus-covers: none
# Whether the trunk's landed work is released (release.currency, I3070), and that the brief and
# doctor say so. This is clause 9 of project.land-and-publish and the owner's order of
# 2026-10-19: a measured version after every session and milestone, enforced.
#
# A disposable repository with a bare origin, a recorded release and a real history:
#
#   only a release commit past the release   current: a release commit is no landed work
#   a fix landed an hour ago                 owed, with the count and the wait, in the brief too,
#                                            and the same answer to a tools/call over MCP
#   a fix landed seven hours ago             overdue, and doctor's warning says so
#   a top made 7 h ago that landed 1 h ago   owed for an hour: the wait runs from when this
#                                            clone saw it land (its reflog), not from its commits
#   the same, its reflog gone                owed, the commit time bounding the wait from above,
#                                            and a bound alone is never overdue, in doctor either
#   a tag pushed past the record             current: releasing is never reported as owed
#   a fix past an unrecorded tag             the version is not decided, and the answer says why
#   a release that carries its registry      the version decided is the one release version
#                                            answers there (ADR 0051)
#   a fresh clone of the origin              owed, the commit time an upper bound it labels "at
#                                            most": git clone writes no reflog for the remote-
#                                            tracking trunk, while the clone it came from reads
#                                            the landing in its reflog (I3076)
#   a tag the forge holds no Release of      interrupted, three hours after its tag, naming the
#                                            step that finishes it, in the brief and doctor too
#                                            (I4332); a -dev.N tag is judged by its own Release
#   its Release, a successful deployment     current, as today: tagged, its record not landed yet
#   its Release, its deployment failed       not deployed, naming github-pages, the commit and
#                                            the state, in the brief and doctor too
#   no forge observation, or one made        neither: the line says the forge was not observed
#   before the publish's hour closed
#   a clone with no remote                   unknown, and doctor says what it cannot measure
#
# A landing is dated by the reflog of the remote-tracking trunk, so each push here records its
# time there (GIT_COMMITTER_DATE), as a fetch of a real landing would.
#
# Skips itself when there is neither cargo nor MAJORDOMUS_BIN, as the other Rust cases do.
. "$ROOT/test/lib.sh"
[ -f "$ROOT/apps/majordomus-cli/Cargo.toml" ] || { echo "    apps/majordomus-cli/Cargo.toml is missing"; exit 1; }
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
command -v jq >/dev/null 2>&1 || { echo "    jq is not installed"; exit 1; }
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE

S="$(mktemp -d "${TMPDIR:-/tmp}/mj-3470.XXXXXX")"
trap 'rm -rf "$S"' EXIT

"$MJ" init >/dev/null
git add -A >/dev/null && git commit -qm install

# ---------------------------------------------------------------- a repository that publishes
awk '/^  deployments: repo\/deployments$/{print; print "  releases: repo/releases"; next} {print}' \
  .ai/manifest.yaml > "$S/manifest.yaml" && mv "$S/manifest.yaml" .ai/manifest.yaml
grep -q '^  releases: repo/releases$' .ai/manifest.yaml || {
  echo "    the manifest did not gain a releases section; the skeleton's shape changed"; exit 1; }
cat >> .ai/repo/knowledge/sources.yaml <<'Y'

  - id: release
    kind: release-record
    discovery: vcs
    pathspec: ':(glob).ai/repo/releases/*.yaml'
    required: false
Y
mkdir -p .ai/repo/releases

# record VERSION TAG COMMIT
record() {
  cat > ".ai/repo/releases/$2.yaml" <<Y
schema: release/v1
version: "$1"
tag: $2
channel: stable
commit: $3
published_at: "2026-10-01T00:00:00Z"
artifacts:
  - target: macos-aarch64
    name: fixture-$2-aarch64-apple-darwin.tar.gz
    url: https://github.com/example/fixture/releases/download/$2/fixture-$2.tar.gz
    sha256: 1111111111111111111111111111111111111111111111111111111111111111
    size: 1024
Y
}

# land SUBJECT MADE-AGO [LANDED-AGO]: a commit made on the trunk MADE-AGO seconds ago, pushed to
# the origin LANDED-AGO seconds ago (by default when it was made)
land() {
  at="$(( $(date +%s) - $2 ))"
  GIT_AUTHOR_DATE="@$at +0000" GIT_COMMITTER_DATE="@$at +0000" git commit -q --allow-empty -m "$1"
  push "$(( $(date +%s) - ${3:-$2} ))"
}
# push [AT]: push to the origin and fetch it back, the trunk's reflog recording AT (default now)
push() {
  when="@${1:-$(date +%s)} +0000"
  GIT_COMMITTER_DATE="$when" git push -q -f origin HEAD:master --tags 2>/dev/null \
    || { echo "    the push to the fixture's origin failed"; exit 1; }
  GIT_COMMITTER_DATE="$when" git fetch -q origin
}

git add -A >/dev/null && git commit -qm "publishes"
git init -q --bare --initial-branch=master "$S/origin.git"
git remote add origin "$S/origin.git"
push
git remote set-head origin master >/dev/null 2>&1 || true
released="$(git rev-parse HEAD)"
git tag v0.1.0 "$released"
record 0.1.0 v0.1.0 "$released"
git add -A >/dev/null && git commit -qm "chore(release): record v0.1.0"
push
recorded="$(git rev-parse HEAD)"

currency() { # [input]
  "$RB" run release.currency --input "${1:-"{\"next\":false}"}" --quiet --format json 2>/dev/null | jq -c '.output'
}
field() { printf '%s' "$1" | jq -r "$2"; }
# The same question over MCP, as a client asks it: one session against this fixture, alone,
# binding no port and writing no lease, and the typed answer of the tools/call or nothing.
mcp_currency() { # arguments -> the structured content majordomus_release_currency answers
  { printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case3470","version":"0"}}}\n'
    printf '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
    printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"majordomus_release_currency","arguments":%s}}\n' "$1"
  } | "$RB" mcp --standalone --repo "$PWD" 2>"$S/mcp.err" | sed -n 2p | jq -c '.result.structuredContent // empty'
}

# ---------------------------------------------------------------- 1. only a release commit past it
c="$(currency)"
[ "$(field "$c" .stance)" = current ] || { echo "    a release commit past the release is not current: $c"; exit 1; }
field "$c" .summary | grep -qF 'origin/master holds no landed work past v0.1.0' \
  || { echo "    the current answer does not say so: $c"; exit 1; }
echo "    a release commit past the release is no landed work: current"

# ---------------------------------------------------------------- 2. a fix landed an hour ago
land "fix: the second" 3600
c="$(currency)"
[ "$(field "$c" .stance)" = owed ] || { echo "    a fix landed an hour ago is not owed: $c"; exit 1; }
[ "$(field "$c" .landed)" = 1 ] || { echo "    not one landed commit: $c"; exit 1; }
w="$(field "$c" .waited_seconds)"
[ "$w" -ge 3500 ] && [ "$w" -lt 4000 ] || { echo "    the wait is not an hour: $c"; exit 1; }
b="$("$RB" brief --format json 2>/dev/null)"
[ "$(field "$b" .release.stance)" = owed ] || { echo "    the brief's release section is not owed: $(field "$b" .release)"; exit 1; }
field "$b" '.lines[]' | grep -q '^release      1 landed commit(s) in 1 landing(s) wait past v0.1.0 on origin/master' \
  || { echo "    the brief has no release line:"; field "$b" '.lines[]' | sed 's/^/    | /'; exit 1; }
field "$b" .line | grep -qF 'release owed 1' || { echo "    the brief's one line does not name it: $(field "$b" .line)"; exit 1; }
echo "    a fix landed an hour ago is owed, with its count and its wait, in the brief too"
m="$(mcp_currency '{"next":false}')"
[ -n "$m" ] || { echo "    majordomus_release_currency gave no typed answer over MCP:"; sed 's/^/    | /' "$S/mcp.err" | head -5; exit 1; }
[ "$(field "$m" .stance)" = owed ] && [ "$(field "$m" .landed)" = 1 ] \
  && [ "$(field "$m" .release.reference)" = "$(field "$c" .release.reference)" ] \
  && [ "$(field "$m" .waited_seconds)" -ge 3500 ] && [ "$(field "$m" .waited_seconds)" -lt 4000 ] \
  || { echo "    over MCP the tool does not answer what the command does: $m (the command: $c)"; exit 1; }
echo "    asked over MCP, majordomus_release_currency gives the command's answer: owed, one landed commit"

# ---------------------------------------------------------------- 3. seven hours ago: overdue
git reset -q --hard "$recorded"
land "fix: the second, long ago" 25200
c="$(currency)"
[ "$(field "$c" .stance)" = overdue ] || { echo "    a fix landed seven hours ago is not overdue: $c"; exit 1; }
"$MJ" doctor > "$S/doctor.out" 2>&1 || true
grep -E 'WARN.*release.*OVERDUE: 1 landed commit' "$S/doctor.out" >/dev/null \
  || { echo "    doctor does not warn that the release is overdue:"; grep -i release "$S/doctor.out" | sed 's/^/    | /'; exit 1; }
echo "    a fix landed seven hours ago is overdue, and doctor warns"

# ---------------------------------------------------------------- 3b. a top composed before it landed
git reset -q --hard "$recorded"
land "fix: a top composed long before it landed" 25200 3600
c="$(currency)"
[ "$(field "$c" .stance)" = owed ] && [ "$(field "$c" .landed_at)" = reflog ] \
  || { echo "    a top made 7 h ago that landed 1 h ago is not owed by its reflog: $c"; exit 1; }
w="$(field "$c" .waited_seconds)"
[ "$w" -ge 3500 ] && [ "$w" -lt 4000 ] || { echo "    the wait does not run from the landing: $c"; exit 1; }
echo "    a top made seven hours ago that landed an hour ago waits for an hour, as the reflog saw it land"

# ---------------------------------------------------------------- 3c. no reflog: a bound, never overdue
rm -f .git/logs/refs/remotes/origin/master
c="$(currency)"
[ "$(field "$c" .stance)" = owed ] && [ "$(field "$c" .landed_at)" = commit ] \
  || { echo "    with no reflog the commit time did not bound the wait as owed: $c"; exit 1; }
field "$c" .summary | grep -qF 'which alone makes nothing overdue' \
  || { echo "    the answer does not say the bound is only a bound: $c"; exit 1; }
"$MJ" doctor > "$S/doctor.out" 2>&1 || true
if grep -E 'release.*OVERDUE' "$S/doctor.out" >/dev/null; then
  echo "    doctor calls a commit-time bound overdue:"; grep -i release "$S/doctor.out" | sed 's/^/    | /'; exit 1
fi
grep -E 'WARN.*release.*at most' "$S/doctor.out" >/dev/null \
  || { echo "    doctor does not warn with the bound:"; grep -i release "$S/doctor.out" | sed 's/^/    | /'; exit 1; }
echo "    without a reflog the commit time bounds the wait, and the bound is owed, never overdue"

# ---------------------------------------------------------------- 4. a tag pushed past the record
git tag v0.1.1
push
c="$(currency)"
[ "$(field "$c" .stance)" = current ] || { echo "    a pushed tag did not make the trunk current: $c"; exit 1; }
[ "$(field "$c" .release.reference)" = v0.1.1 ] && [ "$(field "$c" .release.recorded)" = false ] \
  || { echo "    the release is not the unrecorded tag: $c"; exit 1; }
echo "    a tag pushed before its record lands is the release: current"

# ---------------------------------------------------------------- 5. the version, where it cannot be decided
land "fix: after the tag" 60
c="$(currency '{}')"
field "$c" .next_unmeasured | grep -qF 'v0.1.1 has no release record yet' \
  || { echo "    the version was not refused for an unrecorded release: $c"; exit 1; }
[ "$(field "$c" '.next // "none"')" = none ] || { echo "    a version was decided from an unrecorded release: $c"; exit 1; }
echo "    the version is not decided from an unrecorded release, and the answer says why"

# ---------------------------------------------------------------- 5b. a version decided
# A release whose commit carries the contract it published, as case 743's fixture does: the
# executable's own registry and a declared version. A fix behind the boundary lands after it,
# and the version release.currency decides is the one release version answers there.
mkdir -p apps/majordomus-cli docs/generated share
printf '[package]\nname = "fixture"\nversion = "0.2.0"\nedition = "2021"\n' > apps/majordomus-cli/Cargo.toml
printf '# GENERATED FILE — DO NOT EDIT DIRECTLY\nversion=0.2.0\n' > share/version.txt
"$RB" generate registry >/dev/null 2>&1 || { echo "    generate registry failed in the fixture"; exit 1; }
[ -f docs/generated/registry.json ] || { echo "    generate registry wrote no registry"; exit 1; }
git add -A >/dev/null && git commit -qm "chore(release): the surface v0.2.0 published"
git tag v0.2.0
record 0.2.0 v0.2.0 "$(git rev-parse HEAD)"
git add -A >/dev/null && git commit -qm "chore(release): record v0.2.0"
push
published="$(git rev-parse HEAD)"
land "fix: a repair behind the boundary" 600
c="$(currency '{}')"
"$RB" release version --format json > "$S/version.json" 2>/dev/null || true
next="$(jq -r '.next // "none"' "$S/version.json")"
[ "$next" = 0.2.1 ] || { echo "    release version does not decide the patch above v0.2.0:"; cat "$S/version.json"; exit 1; }
[ "$(field "$c" '.next // "none"')" = "$next" ] && [ "$(field "$c" '.next_unmeasured // "none"')" = none ] \
  || { echo "    release.currency did not decide release version's $next: $c"; exit 1; }
echo "    over a release that carries its registry, the version decided is release version's $next"

# ---------------------------------------------------------------- 5c. a fresh clone: a labelled bound
# A clone made after a landing holds no reflog of its remote-tracking trunk, because git clone
# writes none for it: what a CI runner or a new host reads. There the commit time is the only
# reading, and the answer gives it as an upper bound.
git reset -q --hard "$published"
land "fix: composed two hours before it landed" 7200 3600
c="$(currency)"
w="$(field "$c" .waited_seconds)"
[ "$(field "$c" .landed_at)" = reflog ] && [ "$w" -ge 3500 ] && [ "$w" -lt 4000 ] \
  || { echo "    the clone that saw the landing does not date it by its reflog: $c"; exit 1; }
git clone -q "$S/origin.git" "$S/fresh" || { echo "    the fresh clone failed"; exit 1; }
f="$(cd "$S/fresh" && currency)"
w="$(field "$f" .waited_seconds)"
[ "$(field "$f" .stance)" = owed ] && [ "$(field "$f" .landed_at)" = commit ] \
  || { echo "    a fresh clone does not bound the wait by the commit time: $f"; exit 1; }
[ "$w" -ge 7100 ] && [ "$w" -lt 7600 ] || { echo "    the fresh clone's bound is not the commit's age: $f"; exit 1; }
field "$f" .summary | grep -qF 'for at most 2 h' \
  && field "$f" .summary | grep -qF 'this clone holds no record of when it landed' \
  || { echo "    the fresh clone's answer does not label its bound: $f"; exit 1; }
echo "    a fresh clone bounds the wait by the commit time and says so, where its origin's clone reads the reflog"

# ---------------------------------------------------------------- 5d. a publish stopped half-way
# What the forge holds is read from the record `majordomus served forge` writes, never from the
# network: the fixture writes that record (I4332). v0.3.0 is tagged three hours ago.
# stamp AGO: the RFC 3339 time AGO seconds ago, on GNU and BSD date alike
stamp() { t=$(( $(date +%s) - $1 )); date -u -d "@$t" +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || date -u -r "$t" +%Y-%m-%dT%H:%M:%SZ; }
# observe OBSERVED-AGO RELEASES DEPLOYMENTS: the record of an observation made OBSERVED-AGO
observe() {
  mkdir -p .ai/local/state/integration
  printf '{"schema":1,"repository":"example/fixture","repository_url":"https://forge.example/example/fixture","observed_at":"%s","deployments":%s,"releases":%s}\n' \
    "$(stamp "$1")" "$3" "$2" > .ai/local/state/integration/deployments.json
}
# forge TAG PUBLISHED-AGO [PRERELEASE]: one forge release
forge() { printf '{"tag":"%s","url":"https://forge.example/example/fixture/releases/tag/%s","published_at":"%s","prerelease":%s,"draft":false}' "$1" "$1" "$(stamp "$2")" "${3:-false}"; }
# pages SHA STATE CREATED-AGO: one deployment to github-pages
pages() { printf '{"id":"1","environment":"github-pages","sha":"%s","created_at":"%s","state":"%s"}' "$1" "$(stamp "$3")" "$2"; }
git reset -q --hard "$published"
land "feat: the third" 10800
GIT_COMMITTER_DATE="@$(( $(date +%s) - 10800 )) +0000" git tag -a -m v0.3.0 v0.3.0
push
third="$(git rev-parse HEAD)"
short="$(printf '%s' "$third" | cut -c1-11)"
finish='with no forge Release — the publish stopped after its tag (finish: create the Release for v0.3.0, then its record)'

observe 3600 "[$(forge v0.2.0 20000)]" '[]'
c="$(currency)"
[ "$(field "$c" .stance)" = interrupted ] || { echo "    a tag with no forge Release is not interrupted: $c"; exit 1; }
field "$c" .summary | grep -qF "v0.3.0 tagged 3 h " && field "$c" .summary | grep -qF "$finish" \
  || { echo "    the interrupted answer does not name its finishing step: $c"; exit 1; }
b="$("$RB" brief --format json 2>/dev/null)"
[ "$(field "$b" .release.stance)" = interrupted ] || { echo "    the brief's release section is not interrupted: $(field "$b" .release)"; exit 1; }
field "$b" '.lines[]' | grep -F "$finish" | grep -q '^release      WARN v0.3.0 tagged 3 h ' \
  || { echo "    the brief does not warn with the finishing step:"; field "$b" '.lines[]' | sed 's/^/    | /'; exit 1; }
field "$b" .line | grep -qF 'release INTERRUPTED' || { echo "    the brief's one line does not name it: $(field "$b" .line)"; exit 1; }
"$MJ" doctor > "$S/doctor.out" 2>&1 || true
grep '^WARN' "$S/doctor.out" | grep 'release' | grep -F "$finish" | grep -qF 'v0.3.0 tagged 3 h ' \
  || { echo "    doctor does not warn of the interrupted publish:"; grep -i release "$S/doctor.out" | sed 's/^/    | /'; exit 1; }
echo "    a tag the forge holds no Release of is interrupted, and the brief and doctor name the step that finishes it"

GIT_COMMITTER_DATE="@$(( $(date +%s) - 9000 )) +0000" git tag -a -m v0.4.0-dev.1 v0.4.0-dev.1
push
observe 60 "[$(forge v0.4.0 8000), $(forge v0.3.0 10000)]" "[$(pages "$third" success 9500)]"
c="$(currency)"
[ "$(field "$c" .stance)" = interrupted ] && field "$c" .summary | grep -qF 'create the Release for v0.4.0-dev.1' \
  || { echo "    a -dev.N tag is read as released by its final's Release: $c"; exit 1; }
observe 60 "[$(forge v0.4.0-dev.1 8000 true), $(forge v0.3.0 10000)]" "[$(pages "$third" success 7500)]"
c="$(currency)"
[ "$(field "$c" .stance)" = current ] && [ "$(field "$c" .publication.state)" = published ] \
  || { echo "    a -dev.N tag with its own pre-release Release and its deployment is not published: $c"; exit 1; }
git tag -d v0.4.0-dev.1 >/dev/null && git push -q origin :refs/tags/v0.4.0-dev.1 2>/dev/null
echo "    a -dev.N tag is judged by its own pre-release Release, never by its final's"

observe 600 "[$(forge v0.3.0 10000)]" "[$(pages "$third" success 9500)]"
c="$(currency)"
[ "$(field "$c" .stance)" = current ] \
  && [ "$(field "$c" .summary)" = 'origin/master holds no landed work past v0.3.0 (tagged, its record not landed yet)' ] \
  || { echo "    a released and deployed tag does not read as today: $c"; exit 1; }
echo "    a tag with its forge Release and a successful deployment reads as today: tagged, its record not landed yet"

observe 600 "[$(forge v0.3.0 10000)]" "[$(pages "$third" failure 9500)]"
c="$(currency)"
[ "$(field "$c" .stance)" = not_deployed ] \
  && field "$c" .summary | grep -qF "v0.3.0 released 2 h " \
  && field "$c" .summary | grep -qF "not deployed — github-pages at $short: failure (finish: redeploy v0.3.0, then verify it)" \
  || { echo "    a Release whose deployment failed is not 'not deployed' with its environment, commit and state: $c"; exit 1; }
b="$("$RB" brief --format json 2>/dev/null)"
field "$b" '.lines[]' | grep -q "^release      WARN v0.3.0 released .* not deployed — github-pages at $short: failure" \
  && field "$b" .line | grep -qF 'release NOT DEPLOYED' \
  || { echo "    the brief does not warn that it is not deployed:"; field "$b" '.lines[]' | sed 's/^/    | /'; field "$b" .line; exit 1; }
"$MJ" doctor > "$S/doctor.out" 2>&1 || true
grep '^WARN' "$S/doctor.out" | grep 'release' | grep -qF "not deployed — github-pages at $short: failure (finish: redeploy v0.3.0, then verify it)" \
  || { echo "    doctor does not warn that it is not deployed:"; grep -i release "$S/doctor.out" | sed 's/^/    | /'; exit 1; }
echo "    a Release whose deployment failed is not deployed, naming github-pages, the commit and the state, in the brief and doctor too"

rm -f .ai/local/state/integration/deployments.json
c="$(currency)"
[ "$(field "$c" .stance)" = current ] && field "$c" .summary | grep -qF '; forge not observed' \
  || { echo "    with no forge observation the tag is judged, or the line does not say so: $c"; exit 1; }
observe 20000 "[$(forge v0.2.0 30000)]" '[]'
c="$(currency)"
[ "$(field "$c" .stance)" = current ] && field "$c" .summary | grep -qF '; forge not observed since v0.3.0 was tagged' \
  || { echo "    an observation older than the tag judged it, or the line does not say so: $c"; exit 1; }
# observed two minutes after the tag, while the publish ran: the hour has closed since, and a
# record that predates its close is no finding
observe 10680 "[$(forge v0.2.0 30000)]" '[]'
c="$(currency)"
[ "$(field "$c" .stance)" = current ] && field "$c" .summary | grep -qF '; forge not observed since the hour after v0.3.0 was tagged' \
  || { echo "    an observation made mid-publish was read as a fault: $c"; exit 1; }
rm -f .ai/local/state/integration/deployments.json
echo "    with no forge observation, none since the tag or none since its hour closed, neither half-state is answered and the line says so"

# ---------------------------------------------------------------- 6. no remote
git remote remove origin
c="$(currency)"
[ "$(field "$c" .stance)" = unknown ] || { echo "    a clone with no remote is not unknown: $c"; exit 1; }
"$MJ" doctor > "$S/doctor.out" 2>&1 || true
grep -E 'release.*no remote-tracking branch' "$S/doctor.out" >/dev/null \
  || { echo "    doctor does not say what it cannot measure:"; grep -i release "$S/doctor.out" | sed 's/^/    | /'; exit 1; }
echo "    a clone with no remote is unknown, and doctor says what it cannot measure"
echo "    release.currency, the brief and doctor say whether the trunk's landed work is released"
