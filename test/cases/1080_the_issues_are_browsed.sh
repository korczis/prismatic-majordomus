# majordomus-covers: none
# The Issues screen of majordomus ui (I2475), through a real server over a real fixture plan:
#
#   the tabs      the plan's own statuses with their counts; one narrows the issues to it
#   the filters   a milestone and a search narrow together, and the pick stays picked
#   the links     an issue opens its inspector, its milestone the milestone's, and what
#                 blocks it that issue's
#   its trace     the inspector offers what realised the issue as a panel of its own route: the
#                 branches that name it and their commits (I4485)
#   a bad value   a status that is no word of the plan is dropped, never echoed
#
# Skips itself when there is neither cargo nor MAJORDOMUS_BIN, as the other Rust cases do.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
# the fixture's server listens on loopback whatever the machine's own default host is
unset MAJORDOMUS_HTTP_HOST

"$MJ" init >/dev/null
pj_init
pj_milestone M1 1
pj_milestone M2 2
pj_issue I0001 M1
pj_issue I0002 M1 I0001
pj_issue I0003 M2
git add -A >/dev/null && git commit -qm "a plan of three issues"
# a branch named for an issue, with two commits the trunk has not (I4485)
trunk="$(git symbolic-ref --short HEAD)"
git checkout -q -b feature/I0001-first
for n in one two; do echo "$n" > "$n.txt"; git add "$n.txt"; git commit -qm "feat: part $n"; done
git checkout -q "$trunk"

SRV=""
trap 'serve_down' EXIT
serve_up serve.out serve.err || exit 1
get() { curl -s --max-time 60 "$U$1"; }

# ---------------------------------------------------------------- the tabs
page="$(get /ui/issues)"
printf '%s' "$page" | grep -q '3 of 3 issues shown' \
  || { echo "    /ui/issues does not show every issue:"; printf '%s\n' "$page" | grep -o 'mj-ui-empty">[^<]*' | sed 's/^/    | /'; echo; exit 1; }
blocked="$(printf '%s' "$page" | grep -o 'href="/ui/issues?status=BLOCKED"' | head -n 1)"
[ -n "$blocked" ] || { echo "    no tab for the plan's BLOCKED status"; exit 1; }
get '/ui/issues?status=BLOCKED' | grep -q '1 of 3 issues shown' \
  || { echo "    the BLOCKED tab does not narrow to the one blocked issue"; exit 1; }

# ---------------------------------------------------------------- the filters
page="$(get '/ui/issues?milestone=M1&q=I0002')"
printf '%s' "$page" | grep -q '1 of 3 issues shown' \
  || { echo "    a milestone and a search do not narrow together"; exit 1; }
printf '%s' "$page" | grep -qF 'selected="selected" value="M1"' \
  || { echo "    the picked milestone does not stay picked"; exit 1; }

# ---------------------------------------------------------------- the links
page="$(get '/ui/issues?status=BLOCKED')"
for want in 'href="/ui/prs?issue=I0002#issue"' 'href="/ui/prs?issue=I0001#issue"' 'href="/ui/roadmap?milestone=M1#milestone"'; do
  printf '%s' "$page" | grep -qF "$want" || { echo "    the blocked issue has no link $want"; exit 1; }
done

# ---------------------------------------------------------------- what realised it
page="$(get '/ui/prs?issue=I0001')"
grep -qF 'data-panel-src="/ui/panels/issue-trace?issue=I0001"' <<<"$page" \
  || { echo "    the issue inspector does not offer its trace as a panel"; exit 1; }
grep -qF 'feat: part one' <<<"$page" \
  && { echo "    the first paint waited for git: the commits are in it"; exit 1; }
page="$(get '/ui/panels/issue-trace?fragment&issue=I0001')"
for want in 'feature/I0001-first' 'feat: part one' 'feat: part two' 'trace.issue'; do
  grep -qF "$want" <<<"$page" || { echo "    the trace of I0001 lacks $want"; exit 1; }
done
grep -q '/commit/' <<<"$page" \
  && { echo "    a commit is a link, and no source stated a forge"; exit 1; }
grep -q 'No branch names it' <<<"$(get '/ui/panels/issue-trace?issue=I0003')" \
  || { echo "    an issue no branch names does not say so"; exit 1; }

# ---------------------------------------------------------------- a bad value
page="$(get '/ui/issues?status=READY%22%20onclick%3D%22x')"
printf '%s' "$page" | grep -q '3 of 3 issues shown' \
  || { echo "    a status that is no word narrowed the issues"; exit 1; }
printf '%s' "$page" | grep -q 'onclick' && { echo "    the page echoes a handler a link carried"; exit 1; }

echo "    the plan's issues are browsed by status, milestone and text, each a link onward"
