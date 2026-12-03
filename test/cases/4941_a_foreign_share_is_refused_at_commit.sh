# majordomus-covers: none
# claims: none
# A MAJORDOMUS_SHARE that names another worktree's share/ is refused at generate, at
# generate --check and at commit (I4965, evidence foreign_share_refused_at_commit).
#
# On 2026-12-03 a shell carried the primary checkout's MAJORDOMUS_SHARE into a linked
# worktree: a standalone `majordomus generate` there dropped all 62 allow/* rows from
# docs/generated/artifacts.*, and the pre-commit hook, inheriting the same variable, accepted
# the commit. The pre-push already refused such a share through lib/common.sh. Here, in a
# fixture repository with two linked worktrees:
#
#   1  unset, generate, generate --check and a commit through the hook's own refusal line
#      all proceed
#   2  naming the sibling worktree's share, each of the three refuses, names the foreign
#      share and this worktree's own share, and leaves the artifacts and HEAD unchanged
#   3  naming this worktree's own share, all three proceed again
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?

mkdir -p "$T/wt"; W="$(cd "$T/wt" && pwd -P)"; R="$W/repo"
fixture_repo "$R" >/dev/null
git -C "$R" init -q .
git -C "$R" config user.email t@example.com
git -C "$R" config user.name t
git -C "$R" add -A >/dev/null
git -C "$R" commit -qm fixture >/dev/null
A="$R-wt/feature/a"; B="$R-wt/feature/b"
git -C "$R" worktree add -q -b feature/a "$A"
git -C "$R" worktree add -q -b feature/b "$B"

# The hook under test is the repository's own refusal line, taken out of .githooks/pre-commit
# rather than written again here: the rest of that hook asks gates this fixture has no part in.
line="$(grep -F 'mj_require_share_is_ours' "$ROOT/.githooks/pre-commit")"
[ -n "$line" ] || { echo "    .githooks/pre-commit refuses no foreign share"; exit 1; }
mkdir -p "$R/.githooks"
printf '#!/bin/sh\n%s\n' "$line" > "$R/.githooks/pre-commit"
chmod +x "$R/.githooks/pre-commit"
git -C "$R" config core.hooksPath "$R/.githooks"

# every invocation from worktree A, with MAJORDOMUS_SHARE as the first argument says
mj() { local share="$1"; shift
  if [ -n "$share" ]; then ( cd "$A" && MAJORDOMUS_SHARE="$share" "$RB" "$@" )
  else ( cd "$A" && env -u MAJORDOMUS_SHARE "$RB" "$@" ); fi; }
commit() { local share="$1" msg="$2"
  echo "$msg" >> "$A/notes.txt"; git -C "$A" add notes.txt
  if [ -n "$share" ]; then ( cd "$A" && MAJORDOMUS_SHARE="$share" git commit -qm "$msg" )
  else ( cd "$A" && env -u MAJORDOMUS_SHARE git commit -qm "$msg" ); fi; }
# the artifacts generate writes, as one fingerprint
state() { ( cd "$A" && git status --porcelain && find share/allow -type f -exec cksum {} + | LC_ALL=C sort ); }

# ---------------------------------------------------------------- 1. unset, everything proceeds
expect_exit 0 mj "" generate allow
expect_exit 0 mj "" generate allow --check
expect_exit 0 commit "" "unset"
# what that generate wrote is committed, so that the fingerprint below starts from a clean tree
if [ -n "$(git -C "$A" status --porcelain)" ]; then
  git -C "$A" add -A >/dev/null
  expect_exit 0 env -u MAJORDOMUS_SHARE git -C "$A" commit -qm "generated"
fi

# ---------------------------------------------------------------- 2. the sibling's share is refused
before="$(state)"; head="$(git -C "$A" rev-parse HEAD)"
foreign="$B/share"
expect_exit 15 mj "$foreign" generate allow
expect_grep "MAJORDOMUS_SHARE names $foreign"
expect_grep "own share is $A/share"
expect_exit 15 mj "$foreign" generate allow --check
expect_grep "MAJORDOMUS_SHARE names $foreign"
expect_grep "own share is $A/share"
[ "$(state)" = "$before" ] || { echo "    a refused generate changed the artifacts"; exit 1; }
# git exits 1 whatever code the hook refused with; the refusal is in the output
expect_exit 1 commit "$foreign" "foreign"
expect_grep "MAJORDOMUS_SHARE names $foreign"
expect_grep "own share is $A/share"
[ "$(git -C "$A" rev-parse HEAD)" = "$head" ] || { echo "    the commit went through"; exit 1; }
git -C "$A" reset -q

# ---------------------------------------------------------------- 3. its own share proceeds
expect_exit 0 mj "$A/share" generate allow
expect_exit 0 mj "$A/share" generate allow --check
expect_exit 0 commit "$A/share" "own"
[ "$(git -C "$A" rev-parse HEAD)" != "$head" ] || { echo "    the commit with its own share did not go through"; exit 1; }
