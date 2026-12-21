# A commit on the trunk is not refused for a publication owed by a commit that landed after it.
#
# `pages-check` refuses when the trunk has owed a publication for longer than the deploy
# window. A trunk commit whose history does not hold the unpublished change can neither have
# caused that debt nor be the deploy that pays it. On 2026-12-21 the validate run of master's
# 9ce3f90e sat queued for four hours; by the time its pages job ran, 4eac9e44 had landed and its
# own deploy was waiting in the same queue, so 9ce3f90e's run went red for 4eac9e44's
# publication.
#
# This case builds a trunk whose published commit is followed by a change to the site two hours
# old, and asks the gate about each. The published commit gets a note and no refusal. The
# commit holding the change is still refused, which is what makes the first assertion
# discriminating.
. "$ROOT/test/lib.sh"
S="$(mktemp -d "${TMPDIR:-/tmp}/mj5379.XXXXXX")"; trap 'rm -rf "$S"' EXIT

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

# The successor's debt: a change to the site two hours old that no deploy has published.
old_at="$(( $(date +%s) - 7200 ))"
printf 'later\n' > "$R/site/a.md"
git -C "$R" add -A
GIT_AUTHOR_DATE="$old_at +0000" GIT_COMMITTER_DATE="$old_at +0000" \
  git -C "$R" -c core.hooksPath=/dev/null commit -qm "a later change to the site"
later="$(git -C "$R" rev-parse HEAD)"

empty_tree="$(git -C "$R" hash-object -t tree /dev/null)"
gp="$(printf 'deploy: site from %s\n' "$published" | git -C "$R" commit-tree "$empty_tree")"
git -C "$R" update-ref refs/heads/gh-pages "$gp"
git -C "$R" remote add origin "$R"
git -C "$R" fetch -q origin 2>/dev/null || true

out="$S/earlier.txt"
status=0
( cd "$R" && env -u MAJORDOMUS_SHARE scripts/ci/pages-check --offline --owed-after 1800 \
    --for "$published" ) > "$out" 2>&1 || status=$?
if [ "$status" = 10 ]; then
  echo "a trunk commit was refused (exit 10) for a publication a later commit owes" >&2
  cat "$out" >&2
  exit 1
fi
expect_grep "note  the site owes a publication" "$out"
expect_grep "landed after" "$out"
expect_no_grep "FAIL  the site owes a publication" "$out"

# The commit that holds the change still owes it, and is refused.
out="$S/later.txt"
status=0
( cd "$R" && env -u MAJORDOMUS_SHARE scripts/ci/pages-check --offline --owed-after 1800 \
    --for "$later" ) > "$out" 2>&1 || status=$?
if [ "$status" != 10 ]; then
  echo "want exit 10 for the commit that holds the owed change, got $status" >&2
  cat "$out" >&2
  exit 1
fi
expect_grep "FAIL  the site owes a publication" "$out"
