# A commit that is not on the trunk is not refused for the trunk's owed publication.
#
# `pages-check` refuses when the trunk has owed a publication for longer than the deploy
# window. That debt is the trunk's deployment: a pull request's head can neither have caused
# it nor be the deploy that pays it. Refusing the head anyway refused every pull request while
# the trunk's deploy was red, the one carrying the repair among them. On 2026-12-21 the trunk's
# deploy failed on the Czech homepage's weight, #3731 fitted the homepage, and #3731's own
# validate went red on this section, cancelled itself, and could not land.
#
# This case builds a trunk that owes a publication two hours old and a branch off it, and asks
# the gate about each. The branch's head gets a note and no refusal. The trunk's own head is
# still refused, which is what makes the first assertion discriminating.
. "$ROOT/test/lib.sh"
S="$(mktemp -d "${TMPDIR:-/tmp}/mj5377.XXXXXX")"; trap 'rm -rf "$S"' EXIT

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

# The trunk's debt: a change to the site two hours old that no deploy has published.
old_at="$(( $(date +%s) - 7200 ))"
printf 'older\n' > "$R/site/a.md"
git -C "$R" add -A
GIT_AUTHOR_DATE="$old_at +0000" GIT_COMMITTER_DATE="$old_at +0000" \
  git -C "$R" -c core.hooksPath=/dev/null commit -qm "older change to the site"
trunk_head="$(git -C "$R" rev-parse HEAD)"

# A pull request's head: one commit on a branch off the trunk, never merged into it.
git -C "$R" checkout -q -b topic
printf 'repair\n' > "$R/site/b.md"
git -C "$R" add -A
git -C "$R" -c core.hooksPath=/dev/null commit -qm "the repair"
head="$(git -C "$R" rev-parse HEAD)"
git -C "$R" checkout -q master

empty_tree="$(git -C "$R" hash-object -t tree /dev/null)"
gp="$(printf 'deploy: site from %s\n' "$published" | git -C "$R" commit-tree "$empty_tree")"
git -C "$R" update-ref refs/heads/gh-pages "$gp"
git -C "$R" remote add origin "$R"
git -C "$R" fetch -q origin 2>/dev/null || true

out="$S/head.txt"
status=0
( cd "$R" && env -u MAJORDOMUS_SHARE scripts/ci/pages-check --offline --owed-after 1800 \
    --for "$head" ) > "$out" 2>&1 || status=$?
if [ "$status" = 10 ]; then
  echo "a head off the trunk was refused (exit 10) for the trunk's owed publication" >&2
  cat "$out" >&2
  exit 1
fi
expect_grep "note  the site owes a publication" "$out"
expect_grep "not on master" "$out"
expect_no_grep "FAIL  the site owes a publication" "$out"

# The trunk's own head still owes it, and is refused.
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
