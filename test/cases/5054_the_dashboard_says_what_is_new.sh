# majordomus-covers: none
# The /ui dashboard says what is new between the running build and the newest stable release
# (I5054), and says only what the changelog and the distribution derive. Held through a real
# server over a disposable repository, in three conditions:
#
#   not observed  no release is recorded: the panel says the newest stable was not observed,
#                 and never "Up to date"
#   behind        stable releases 0.1.0, 50.0.0 and 99.0.0 are recorded: the panel lists
#                 exactly the released release.changelog sections (read over the API) above
#                 this executable's version and up to the newest stable, here 50.0.0 and
#                 99.0.0, each with the changelog's own notes link, and not 0.1.0 or anything
#                 else
#   up to date    only this executable's own version is recorded: "Up to date with <version>"
#                 and that section's notes link
#
# The check that judges a page is then shown pages it must refuse: the panel removed, and a
# version the changelog does not hold in its place (the negative proof).
#
# Skips itself when there is neither cargo nor MAJORDOMUS_BIN, as the other Rust cases do.
. "$ROOT/test/lib.sh"
command -v curl >/dev/null 2>&1 || skip "curl not installed"
command -v jq >/dev/null 2>&1 || skip "jq not installed"
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
unset MAJORDOMUS_HTTP_HOST
running="$("$RB" --version | awk '{print $NF}')"
[ -n "$running" ] || { echo "    the executable states no version"; exit 1; }

"$MJ" init >/dev/null
git add -A >/dev/null && git commit -qm install

SRV=""
trap 'serve_down' EXIT
get() { curl -s --max-time 60 -o "$2" -w '%{http_code}' "$U$1" ; }   # <route> <file>
# the panel alone: from its heading to the next panel, so a word elsewhere never counts
# (the page is one line, so the sections are cut by their closing tag, not by line)
panel() { awk -v RS='</section>' '/aria-label="What is new"/{sub(/^.*aria-label="What is new"/, ""); print; exit}' "$1"; }
restart() { serve_down; serve_up serve.out serve.err || exit 1; }

# the page's panel against the expected state: <page> <expected word> <version>... (the versions
# the panel must list, and no other of the ones named by `not:`)
judge_behind() {   # <page> <behind count> <listed versions, space separated> <absent version>
  local body; body="$(panel "$1")"
  [ -n "$body" ] || { echo "    the dashboard carries no What is new panel"; return 1; }
  case "$body" in *"Up to date"*) echo "    a build behind the stable says it is up to date"; return 1 ;; esac
  case "$body" in *"$2 release(s) behind"*) ;; *) echo "    the panel does not count $2 releases behind"; return 1 ;; esac
  local v
  for v in $3; do
    case "$body" in *">v$v<"*) ;; *) echo "    the panel does not list v$v"; return 1 ;; esac
  done
  case "$body" in *">v$4<"*)
    echo "    the panel lists v$4, which is not between the build and the stable"
    printf '%s\n' "$body" | sed 's/^/    | /' | cut -c1-400; return 1 ;;
  esac
  return 0
}

# ---------------------------------------------------------------- not observed
serve_up serve.out serve.err || exit 1
[ "$(get /ui page.html)" = 200 ] || { echo "    /ui did not answer 200"; exit 1; }
body="$(panel page.html)"
[ -n "$body" ] || { echo "    the dashboard carries no What is new panel"; exit 1; }
case "$body" in *'was not observed here'*) ;; *) echo "    with no release recorded the panel does not say not observed"; exit 1 ;; esac
case "$body" in *"Up to date"*) echo "    an unobserved stable is drawn as up to date"; exit 1 ;; esac
serve_down

# ---------------------------------------------------------------- a repository that publishes
awk '/^  deployments: repo\/deployments$/{print; print "  releases: repo/releases"; next} {print}' \
  .ai/manifest.yaml > manifest.tmp && mv manifest.tmp .ai/manifest.yaml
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
record() {   # <version> <days ago>: a stable release at a commit of its own, tagged
  mkdir -p .ai/repo/releases
  git commit -q --allow-empty -m "fix: for $1"
  local sha; sha="$(git rev-parse HEAD)"
  git tag "v$1" "$sha"
  cat > ".ai/repo/releases/v$1.yaml" <<Y
schema: release/v1
version: "$1"
tag: v$1
channel: stable
commit: $sha
published_at: "2026-10-0${2}T00:00:00Z"
artifacts:
  - target: macos-aarch64
    name: fixture-v$1-aarch64-apple-darwin.tar.gz
    url: https://github.com/example/fixture/releases/download/v$1/fixture-v$1.tar.gz
    sha256: 1111111111111111111111111111111111111111111111111111111111111111
    size: 1024
Y
  git add -A >/dev/null && git commit -qm "chore(release): record v$1"
}
record 0.1.0 1; record 50.0.0 2; record 99.0.0 3

# ---------------------------------------------------------------- behind the newest stable
serve_up serve.out serve.err || exit 1
[ "$(get /ui page.html)" = 200 ] || { echo "    /ui did not answer 200"; exit 1; }
[ "$(get /api/v1/changelog api.json)" = 200 ] || { echo "    the changelog API did not answer 200"; exit 1; }
# what the changelog holds above this build and up to the stable, read from the changelog
want="$(jq -r '.sections[] | select(.unreleased != true) | .version' api.json \
  | while IFS= read -r v; do
      [ "$(printf '%s\n%s\n' "$running" "$v" | LC_ALL=C sort -V | tail -1)" = "$v" ] && [ "$v" != "$running" ] \
        && [ "$(printf '%s\n%s\n' 99.0.0 "$v" | LC_ALL=C sort -V | head -1)" = "$v" ] && echo "$v"
    done | LC_ALL=C sort -V | tr '\n' ' ')"
[ "$want" = "50.0.0 99.0.0 " ] || { echo "    the changelog's sections between $running and 99.0.0 are '$want', not 50.0.0 and 99.0.0"; exit 1; }
judge_behind page.html 2 "$want" 0.1.0 || exit 1
notes="$(jq -r '.sections[] | select(.version == "99.0.0") | .notes_url' api.json)"
[ -n "$notes" ] && [ "$notes" != null ] || { echo "    the changelog carries no notes link for 99.0.0"; exit 1; }
case "$(panel page.html)" in *"href=\"$notes\">notes</a>"*) ;; *) echo "    the panel does not carry the changelog's notes link $notes"; exit 1 ;; esac

# ---------------------------------------------------------------- the negative proof
# a page without the panel, and a page whose panel names a version the changelog does not hold,
# are refused by the very check that passed the real one
awk -v RS='</section>' -v ORS='</section>' '!/aria-label="What is new"/' page.html > without.html
! judge_behind without.html 2 "$want" 0.1.0 >/dev/null || { echo "    a page with no panel passed the check"; exit 1; }
sed 's/>v99\.0\.0</>v98.0.0</g' page.html > wrong.html
! judge_behind wrong.html 2 "$want" 0.1.0 >/dev/null || { echo "    a panel of the wrong version passed the check"; exit 1; }
sed 's/>v50\.0\.0</>v0.1.0</g' page.html > extra.html
! judge_behind extra.html 2 "$want" 0.1.0 >/dev/null || { echo "    a panel listing an older release passed the check"; exit 1; }
serve_down

# ---------------------------------------------------------------- up to date
git rm -q .ai/repo/releases/v0.1.0.yaml .ai/repo/releases/v50.0.0.yaml .ai/repo/releases/v99.0.0.yaml
git commit -qm "chore(release): forget the future"
git tag -d v50.0.0 v99.0.0 >/dev/null
record "$running" 4
serve_up serve.out serve.err || exit 1
[ "$(get /ui page.html)" = 200 ] || { echo "    /ui did not answer 200"; exit 1; }
[ "$(get /api/v1/changelog api.json)" = 200 ] || { echo "    the changelog API did not answer 200"; exit 1; }
body="$(panel page.html)"
case "$body" in *"Up to date with $running."*) ;; *) echo "    at the newest stable the panel does not say so"; exit 1 ;; esac
notes="$(jq -r --arg v "$running" '.sections[] | select(.version == $v) | .notes_url' api.json)"
[ -n "$notes" ] && [ "$notes" != null ] || { echo "    the changelog carries no notes link for $running"; exit 1; }
case "$body" in *"href=\"$notes\">Notes of $running</a>"*) ;; *) echo "    the panel does not lead to the notes $notes"; exit 1 ;; esac
case "$body" in *"mj-ui-timeline"*) echo "    an up to date build lists releases behind"; exit 1 ;; esac
echo "    the dashboard lists the changelog's sections between this build and the newest stable, says up to date only at it and not observed without it, and refuses a page without or with another panel"
