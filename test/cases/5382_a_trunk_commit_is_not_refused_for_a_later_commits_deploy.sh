# majordomus-covers: script:scripts/ci/pages-check
# A trunk commit is not refused for a publication that only later commits owe (I5334).
#
# `pages-check --for <commit>` refuses when the trunk has owed a publication for longer than
# the deploy window. A trunk commit's validate can wait in the queue for hours, and by the time
# its pages job runs the trunk may have moved on. On 2026-12-21 production served 9ce3f90e and
# 9ce3f90e's ci went red at its last job anyway: #3712 had landed meanwhile and its deploy had
# not run yet. The debt was #3712's; everything 9ce3f90e held was published.
#
# This case builds a trunk whose published commit is followed by a site change two hours old,
# and asks the gate about each. The published commit gets a note and no refusal. The trunk's
# head, which carries the unpublished change, is still refused, which is what makes the first
# assertion discriminating.
. "$ROOT/test/lib.sh"
S="$(mktemp -d "${TMPDIR:-/tmp}/mj5382.XXXXXX")"; trap 'rm -rf "$S"' EXIT

R="$S/repo"; mkdir -p "$R"
git init -q -b master "$R"
git -C "$R" config user.email t@example.com
git -C "$R" config user.name t

mkdir -p "$R/site" "$R/scripts/ci"
cp "$ROOT/scripts/ci/pages-check" "$R/scripts/ci/pages-check"
printf 'x\n' > "$R/site/index.md"
git -C "$R" add -A
git -C "$R" -c core.hooksPath=/dev/null commit -qm base
published="$(git -C "$R" rev-parse HEAD)"

# The debt: a change to the site two hours old, landed after the published commit.
old_at="$(( $(date +%s) - 7200 ))"
printf 'later\n' > "$R/site/a.md"
git -C "$R" add -A
GIT_AUTHOR_DATE="$old_at +0000" GIT_COMMITTER_DATE="$old_at +0000" \
  git -C "$R" -c core.hooksPath=/dev/null commit -qm "later change to the site"
trunk_head="$(git -C "$R" rev-parse HEAD)"

empty_tree="$(git -C "$R" hash-object -t tree /dev/null)"
gp="$(printf 'deploy: site from %s\n' "$published" | git -C "$R" commit-tree "$empty_tree")"
git -C "$R" update-ref refs/heads/gh-pages "$gp"
git -C "$R" remote add origin "$R"
git -C "$R" fetch -q origin 2>/dev/null || true

out="$S/published.txt"
status=0
( cd "$R" && env -u MAJORDOMUS_SHARE scripts/ci/pages-check --offline --owed-after 1800 \
    --for "$published" ) > "$out" 2>&1 || status=$?
if [ "$status" = 10 ]; then
  echo "the published trunk commit was refused (exit 10) for a later commit's publication" >&2
  cat "$out" >&2
  exit 1
fi
expect_grep "note  the site owes a publication" "$out"
expect_grep "all of them came after" "$out"
expect_no_grep "FAIL  the site owes a publication" "$out"

# The trunk's head carries the unpublished change, and is refused.
out="$S/trunk.txt"
status=0
( cd "$R" && env -u MAJORDOMUS_SHARE scripts/ci/pages-check --offline --owed-after 1800 \
    --for "$trunk_head" ) > "$out" 2>&1 || status=$?
if [ "$status" != 10 ]; then
  echo "want exit 10 for the trunk's head while a publication is owed, got $status" >&2
  cat "$out" >&2
  exit 1
fi
expect_grep "FAIL  the site owes a publication" "$out"
