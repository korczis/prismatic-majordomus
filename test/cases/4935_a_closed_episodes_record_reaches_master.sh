# majordomus-covers: session recover doctor
# A closed episode's record reaches master: on the trunk by a pull request, off it by a commit.
#
# I4953. On the trunk a close and a recovery write the record into the checkout-local outbox,
# and only a later episode boundary off the trunk in the same clone used to drain it; a
# primary checkout lives on the trunk, so its outbox never emptied, and on 2026-12-02 no
# tracked record of this repository was newer than 2026-11-05. Off the trunk only the end
# hook committed its record, so a hand `session close` left it untracked. This case holds
# both routes and the gate behind them. On the trunk no close and no `recover episodes`
# pushes, because a push runs the repository's pre-push: each says where the record waits,
# and `recover outbox` (or `recover all`) carries the outbox to one records branch built from
# origin/main by plumbing, pushed and offered as one pull request, with HEAD, main, the index
# and the working tree untouched. A later carry refreshes the same branch and pull request;
# with no gh it still pushes and names the command that opens the pull request; a second
# carry while one holds the lock refuses; a remote that refuses leaves the outbox as it was.
# Doctor fails while a record has waited past the stale threshold on no remote ref, names it
# while a records branch carries it, and passes once the trunk holds it, after which `recover
# outbox` retires the copies. Off the trunk a hand close commits exactly its record onto the
# branch and nothing the worker staged, a second close adds no commit, and nothing is
# committed onto a detached HEAD or into a merge in progress.
. "$ROOT/test/lib.sh"

unset MAJORDOMUS_PROVIDER_SESSION CLAUDE_CODE_SESSION_ID

"$MJ" init >/dev/null; "$MJ" update >/dev/null
git add -A >/dev/null 2>&1; git commit -qm "the layer" >/dev/null 2>&1 || true

# a remote whose default branch is main, and a local main tracking it
REMOTE="$(mktemp -d "${TMPDIR:-/tmp}/case4935.XXXXXX")"
trap 'rm -rf "$REMOTE"' EXIT
git init -q --bare "$REMOTE/origin.git"
git branch -M main
# The remote's configured URL is GitHub's, so the tool names the forge repository with --repo;
# insteadOf sends every transfer to the local bare repository, and no network is reached.
git remote add origin https://github.com/acme/widgets.git
git config url."$REMOTE/origin.git".insteadOf https://github.com/acme/widgets.git
git push -q -u origin main >/dev/null 2>&1
git remote set-head origin main >/dev/null 2>&1
[ "$(git symbolic-ref -q refs/remotes/origin/HEAD)" = refs/remotes/origin/main ] \
  || { echo "    the fixture has no recorded trunk"; exit 1; }

OUTBOX=.ai/local/state/outbox/sessions
SESSIONS=.ai/repo/sessions

# A forge that keeps one pull request: `pr create` records it, `pr list` returns it, and every
# call is logged, so the case can count what the tool asked of it.
GH_LOG="$REMOTE/gh.log"; GH_PR="$REMOTE/gh.pr"; : > "$GH_LOG"
mkdir -p "$REMOTE/stub"
cat > "$REMOTE/stub/gh" <<EOF
#!/bin/sh
printf '%s\n' "\$*" >> '$GH_LOG'
case "\$1 \$2" in
  'auth status') exit 0 ;;
  'pr list') if [ -s '$GH_PR' ]; then cat '$GH_PR'; fi; exit 0 ;;
  'pr create') echo 7 > '$GH_PR'; echo 'https://forge.invalid/pull/7'; exit 0 ;;
esac
exit 1
EOF
chmod +x "$REMOTE/stub/gh"
MJ_GH_BIN="$REMOTE/stub/gh"; export MJ_GH_BIN

sid_now() { sed -n 's/^session_id: //p' .ai/local/state/session-current.yaml | head -n 1; }
creates() { grep -c '^pr create' "$GH_LOG" || true; }
records_branch() { git ls-remote --heads origin 'refs/heads/chore/session-records-*' | awk '{ sub("refs/heads/", "", $2); print $2 }'; }
remote_tip() { git ls-remote origin "refs/heads/$1" | cut -f1; }
# Everything a trunk close must leave alone: HEAD, every local branch, the index and the
# working tree, and the tracked section.
local_state() {
  git rev-parse HEAD
  git for-each-ref --format='%(refname) %(objectname)' refs/heads
  git status --porcelain --untracked-files=all
  ls -A "$SESSIONS"
}
fail() { echo "    $*"; exit 1; }
WAITS='the record waits in the outbox \(run: majordomus recover outbox\)'

# ---------------------------------------------------------------- (a) a trunk close waits; recover outbox carries
BEFORE="$(local_state)"
expect_exit 0 "$MJ" session start --owner tester
SID1="$(sid_now)"; [ -n "$SID1" ] || fail "no episode opened"
REC1="$("$MJ" session close < /dev/null 2> "$REMOTE/err1")" || { cat "$REMOTE/err1"; fail "the trunk close failed"; }
case "$REC1" in "$OUTBOX"/*.md) ;; *) fail "the close's stdout is not the path of its outbox record: $REC1" ;; esac
grep -qE "session close: $WAITS" "$REMOTE/err1" || { cat "$REMOTE/err1"; fail "the trunk close did not say where its record waits"; }
[ -z "$(records_branch)" ] || fail "a trunk close pushed: no lifecycle step may run the pre-push"
[ ! -s "$GH_LOG" ] || fail "a trunk close asked the forge"
[ "$(local_state)" = "$BEFORE" ] || { printf '%s\n' "$(local_state)" | sed 's/^/    | /'; fail "the trunk close moved HEAD, a branch, the index or the working tree"; }

expect_exit 0 "$MJ" recover outbox
[ "$(local_state)" = "$BEFORE" ] || { printf '%s\n' "$(local_state)" | sed 's/^/    | /'; fail "the carry moved HEAD, a branch, the index or the working tree"; }
BR="$(records_branch)"
[ "$(printf '%s\n' "$BR" | grep -c .)" = 1 ] || { cat "$REMOTE/err1"; fail "the remote holds no single records branch: '$BR'"; }
TIP1="$(remote_tip "$BR")"
[ "$(git rev-parse "$TIP1^")" = "$(remote_tip main)" ] || fail "the records branch is not built on origin/main"
[ "$(git rev-list --parents -n 1 "$TIP1" | wc -w | tr -d ' ')" = 2 ] || fail "the records commit is not a single-parent commit"
NAME1="$(basename "$REC1")"
[ "$(git diff --name-only "$TIP1^" "$TIP1")" = "$SESSIONS/$NAME1" ] \
  || { git diff --name-only "$TIP1^" "$TIP1" | sed 's/^/    | /'; fail "the records commit is not exactly the record"; }
git show "$TIP1:$SESSIONS/$NAME1" | cmp -s - "$REC1" || fail "the carried record differs from the outbox copy"
[ "$(git ls-tree "$TIP1" -- "$SESSIONS/$NAME1" | awk '{ print $1 }')" = 100644 ] || fail "the carried record is not mode 100644"
[ "$(creates)" = 1 ] || { cat "$GH_LOG"; fail "the close did not open exactly one pull request"; }
grep -q "^pr create --repo acme/widgets --base main --head $BR " "$GH_LOG" \
  || { cat "$GH_LOG"; fail "the pull request does not go from $BR to main of acme/widgets"; }
[ -f "$REC1" ] || fail "the outbox copy was retired on a push, before the trunk holds it"

# ---------------------------------------------------------------- (b) a second carry refreshes the same branch
expect_exit 0 "$MJ" session start --owner tester
expect_exit 0 "$MJ" session close < /dev/null
expect_grep "$WAITS"
expect_exit 0 "$MJ" recover outbox
expect_grep 'outbox: refreshed #7'
TIP2="$(remote_tip "$BR")"
[ "$(git rev-parse "$TIP2^")" = "$TIP1" ] || fail "the second carry did not build on the branch's tip"
[ "$(git diff --name-only "$(remote_tip main)" "$TIP2" -- "$SESSIONS" | grep -c .)" = 2 ] || fail "the branch does not carry both records"
[ "$(creates)" = 1 ] || { cat "$GH_LOG"; fail "a second close opened another pull request"; }
[ "$(local_state)" = "$BEFORE" ] || fail "the second trunk close changed the checkout"

# ---------------------------------------------------------------- (c) nothing new moves nothing; --check asks nobody
expect_exit 0 "$MJ" recover outbox
[ "$(remote_tip "$BR")" = "$TIP2" ] || fail "a carry with nothing new moved the branch"
calls="$(wc -l < "$GH_LOG")"
SNAP="$(find .ai/local/state/outbox -type f | sort; git for-each-ref --format='%(refname) %(objectname)')"
expect_exit 0 "$MJ" recover outbox --check
expect_grep "every staged record is on origin/$BR already"
[ "$(wc -l < "$GH_LOG")" = "$calls" ] || fail "recover outbox --check called the forge"
[ "$(find .ai/local/state/outbox -type f | sort; git for-each-ref --format='%(refname) %(objectname)')" = "$SNAP" ] \
  || fail "recover outbox --check wrote something"

# ---------------------------------------------------------------- the lock: a live holder is refused, a dead one is not
# The lock is judged by its holder's process, not by its age, because a push through a long
# pre-push outlives any age threshold; a carry that finds it held refuses rather than race.
expect_exit 0 "$MJ" session start --owner tester
expect_exit 0 "$MJ" session close < /dev/null
LOCK=.ai/local/state/locks/outbox-carry
sleep 300 & HOLDER=$!
mkdir -p "$LOCK"; printf '%s\n' "$HOLDER" > "$LOCK/pid"
touch -t 202601010000 "$LOCK"          # far older than any age threshold
expect_exit 0 "$MJ" recover outbox
expect_grep "another carry holds .*outbox-carry \(process $HOLDER\); this one refuses"
[ "$(remote_tip "$BR")" = "$TIP2" ] || fail "a carry ran while another held the lock"
kill "$HOLDER" 2>/dev/null || true; wait "$HOLDER" 2>/dev/null || true

# ---------------------------------------------------------------- (d) no gh: the branch goes out, the command is named
expect_exit 0 env MJ_GH_BIN=/nonexistent/gh "$MJ" recover outbox
expect_grep "open the pull request: gh pr create --repo acme/widgets --base main --head $BR\$"
[ ! -e "$LOCK" ] || fail "the carry that took an abandoned lock left it behind"
TIP3="$(remote_tip "$BR")"
[ "$(git rev-parse "$TIP3^")" = "$TIP2" ] || fail "without gh the record was not pushed"

# ---------------------------------------------------------------- (f) a recovered episode travels in the same pull request
expect_exit 0 "$MJ" session start --owner tester --provider claude-code --provider-session cc-stranded
SIDS="$(grep -l cc-stranded .ai/local/state/sessions-open/*.yaml | head -n 1 | xargs sed -n 's/^session_id: //p')"
[ -n "$SIDS" ] || fail "no stranded episode opened"
sleep 2
# Run from another open episode: recovery never takes the episode it runs inside.
expect_exit 0 "$MJ" session start --owner tester --provider claude-code --provider-session cc-recoverer
expect_exit 0 env MAJORDOMUS_PROVIDER_SESSION=cc-recoverer "$MJ" recover episodes --older-than 1s
expect_grep "stranded: .*close with outcome interrupted"
expect_grep "recover: the record\\(s\\) wait in the outbox \\(run: majordomus recover outbox\\)"
[ "$(remote_tip "$BR")" = "$TIP3" ] || fail "recover episodes pushed: only recover outbox and recover all carry"
expect_exit 0 env MAJORDOMUS_PROVIDER_SESSION=cc-recoverer "$MJ" recover all --older-than 1s
expect_grep '^outbox — session records staged in'
TIP4="$(remote_tip "$BR")"
[ "$(git rev-parse "$TIP4^")" = "$TIP3" ] || fail "the recovery did not carry its record to the branch"
git grep -q "^session_id: $SIDS\$" "$TIP4" -- "$SESSIONS" || fail "the recovered record is not on the branch"
[ "$(creates)" = 1 ] || fail "the recovery opened another pull request"
expect_exit 0 env MAJORDOMUS_PROVIDER_SESSION=cc-recoverer "$MJ" session close < /dev/null
expect_exit 0 "$MJ" recover outbox

# ---------------------------------------------------------------- (e) doctor: a stale record fails until the trunk holds it
OLD="$OUTBOX/20260101T000000Z--s-20260101000000-0a0a.md"
sed -e 's/^session_id: .*/session_id: s-20260101000000-0a0a/' -e 's/^closed_at: .*/closed_at: 2026-01-01T00:00:00Z/' \
  "$REC1" > "$OLD"
LAST_OUT="$("$MJ" doctor 2>&1 || true)"
expect_grep 'FAIL +clone +outbox .*1 session record\(s\) have waited in .* past the stale threshold .*s-20260101000000-0a0a.*main'
expect_exit 0 "$MJ" recover outbox
git grep -q '^session_id: s-20260101000000-0a0a$' "$(remote_tip "$BR")" -- "$SESSIONS" || fail "recover outbox did not carry the stale record"
[ -n "$(find "$OUTBOX" -name '*.md')" ] || fail "the outbox copies were retired on a push, before the checkout held them"
# carried and waiting for its pull request to land: named, not failed
LAST_OUT="$("$MJ" doctor 2>&1 || true)"
expect_no_grep 'FAIL +clone +outbox'
expect_grep "INFO +clone +outbox .*carried to origin/$BR and wait for its pull request to land on origin/main"
# The landing seat lands the pull request; the trunk then holds every record.
git push -q origin "$(remote_tip "$BR"):refs/heads/main" >/dev/null 2>&1 || fail "the fixture could not land the records branch"
git fetch -q origin
LAST_OUT="$("$MJ" doctor 2>&1 || true)"
expect_no_grep 'FAIL +clone +outbox'
git pull -q --ff-only >/dev/null 2>&1 || fail "the landed trunk does not fast-forward"
expect_exit 0 "$MJ" recover outbox
expect_grep 'already tracked; the staged copy is retired'
[ -z "$(find "$OUTBOX" -name '*.md')" ] || { find "$OUTBOX" -name '*.md' | sed 's/^/    | /'; fail "recover outbox did not retire the tracked copies"; }
LAST_OUT="$("$MJ" doctor 2>&1 || true)"
expect_no_grep 'clone +outbox'

# ---------------------------------------------------------------- (h) a remote that refuses keeps the outbox
printf '#!/bin/sh\necho "the fixture refuses every push" >&2\nexit 1\n' > "$REMOTE/origin.git/hooks/pre-receive"
chmod +x "$REMOTE/origin.git/hooks/pre-receive"
TIPH="$(remote_tip "$BR")"
expect_exit 0 "$MJ" session start --owner tester
SIDH="$(sid_now)"
expect_exit 0 "$MJ" session close < /dev/null
expect_exit 0 "$MJ" recover outbox
expect_grep "outbox: origin refused $BR .*record\\(s\\) are not carried"
grep -rlq "^session_id: $SIDH\$" "$OUTBOX" || fail "a refused push dropped the outbox copy"
[ "$(remote_tip "$BR")" = "$TIPH" ] || fail "a refused push moved the branch"
rm -f "$REMOTE/origin.git/hooks/pre-receive"

# ---------------------------------------------------------------- (g) off the trunk a hand close commits its record
git checkout -q -b feature/x
printf 'not the record\n' > unrelated.txt
git add unrelated.txt
expect_exit 0 "$MJ" session start --owner tester
cp -R .ai/local/state/sessions-open "$REMOTE/open-saved"
cp -P .ai/local/state/session-current.yaml "$REMOTE/pointer-saved"
H0="$(git rev-parse HEAD)"
RECG="$("$MJ" session close < /dev/null 2> "$REMOTE/errg")" || { cat "$REMOTE/errg"; fail "the branch close failed"; }
H1="$(git rev-parse HEAD)"
[ "$(git rev-parse "$H1^")" = "$H0" ] || { cat "$REMOTE/errg"; fail "the hand close did not add exactly one commit"; }
[ "$(git diff --name-only "$H0" "$H1")" = "$RECG" ] \
  || { git diff --name-only "$H0" "$H1" | sed 's/^/    | /'; fail "the commit is not exactly the record $RECG"; }
[ "$(git diff --cached --name-only)" = unrelated.txt ] || fail "what the worker staged did not stay staged"
[ -z "$(git status --porcelain -- "$RECG")" ] || fail "git status still shows the committed record"
grep -q 'session close: record committed as ' "$REMOTE/errg" || fail "the close did not say it committed the record"

# the same episode closed again, as a second end event would: the commit path is reached
# with the record already in HEAD, composes a tree equal to HEAD's, and adds no commit
cp -R "$REMOTE/open-saved/." .ai/local/state/sessions-open/
rm -f .ai/local/state/session-current.yaml
cp -P "$REMOTE/pointer-saved" .ai/local/state/session-current.yaml
expect_exit 0 "$MJ" session close < /dev/null
expect_grep 'already has a record'
expect_no_grep 'record committed as'
[ "$(git rev-parse HEAD)" = "$H1" ] || fail "a second close of the same episode added a commit"
[ "$(git diff --cached --name-only)" = unrelated.txt ] || fail "the second close changed what the worker staged"

# a merge in progress is never committed into
expect_exit 0 "$MJ" session start --owner tester
MH="$(git rev-parse --git-path MERGE_HEAD)"
git rev-parse HEAD > "$MH"
expect_exit 0 "$MJ" session close < /dev/null
expect_grep 'not committed while a MERGE_HEAD is in progress'
[ "$(git rev-parse HEAD)" = "$H1" ] || fail "a close committed into a merge in progress"
rm -f "$MH"

# a detached HEAD has no branch to hold a commit: nothing is committed
git checkout -q --detach
expect_exit 0 "$MJ" session start --owner tester
expect_exit 0 "$MJ" session close < /dev/null
expect_no_grep 'record committed as'
[ "$(git rev-parse HEAD)" = "$H1" ] || fail "a close committed onto a detached HEAD"
git checkout -q feature/x
