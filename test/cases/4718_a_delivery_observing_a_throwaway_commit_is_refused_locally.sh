# majordomus-covers: none
# A derived delivery.json observes a commit the push publishes, or the commit hook refuses it
# (I4718). An offloaded derive that ran on its throwaway input commit (a `git stash create`
# snapshot, or a merge written by commit-tree) observed a commit that never reaches origin;
# the input hash still matched, so the hook and the before-push plan passed and CI's derived
# data check refused the push a round trip later (#3100, #3107, train #3112). The hook's
# `scripts/pages current` now runs `scripts/pages observed`, and so does scripts/derive-check.
. "$ROOT/test/lib.sh"

R="$T/repo"
mkdir -p "$R/bin" "$R/scripts" "$R/.ai/repo/ci" "$R/site/data/generated"
cp "$ROOT/scripts/pages" "$R/scripts/pages"
cp -R "$ROOT/lib" "$R/lib"
cp "$ROOT/.ai/repo/ci/pages.yaml" "$R/.ai/repo/ci/pages.yaml"
# the input hash half of `pages current`, held current, so its verdict is the observation's
printf '#!/bin/sh\necho fixture-hash\n' > "$R/scripts/generate-site-data"
chmod +x "$R/scripts/generate-site-data"
printf '{"source_hash":"fixture-hash"}\n' > "$R/site/data/generated/source.json"
git -C "$R" init -q; git -C "$R" config user.email t@example.com; git -C "$R" config user.name t
git -C "$R" add -A; git -C "$R" commit -qm base
base="$(git -C "$R" rev-parse HEAD)"
echo next > "$R/next.txt"; git -C "$R" add next.txt; git -C "$R" commit -qm next
head="$(git -C "$R" rev-parse HEAD)"
observe() { printf '{"observed":{"mode":"at","trunk":"%s","commit":"%s"}}\n' "$1" "$1" > "$R/site/data/generated/delivery.json"; }
pages() { "$R/scripts/pages" "$@" > "$T/out" 2>&1; }

# the offload's input: a commit-tree child of HEAD that no branch carries
throwaway="$(git -C "$R" commit-tree "HEAD^{tree}" -p HEAD -m "derive-offload input")"
observe "$throwaway"
rc=0; pages current || rc=$?
[ "$rc" = 10 ] || { cat "$T/out"; echo "    the hook's check passed an observation of a throwaway commit (exit $rc)"; exit 1; }
expect_grep "$throwaway" "$T/out"
expect_grep "plan delivery --at $head" "$T/out"
expect_grep "Deriving again may not repair" "$T/out"
expect_exit 10 "$R/scripts/pages" observed

# a stash snapshot is a throwaway input too
echo authored > "$R/authored.txt"; git -C "$R" add authored.txt
snapshot="$(git -C "$R" stash create "derive-offload input")"
git -C "$R" reset -q --hard
observe "$snapshot"
expect_exit 10 "$R/scripts/pages" observed

# HEAD, or an ancestor of it, passes, and so does the whole hook check
observe "$head"; pages current || { cat "$T/out"; echo "    an observation of HEAD was refused"; exit 1; }
observe "$base"; pages observed || { cat "$T/out"; echo "    an observation of an ancestor was refused"; exit 1; }

# a merge in progress: either parent of the merge it will be passes, a commit-tree input does not
git -C "$R" checkout -q -b side "$base"
echo side > "$R/side.txt"; git -C "$R" add side.txt; git -C "$R" commit -qm side
side="$(git -C "$R" rev-parse HEAD)"
git -C "$R" checkout -q -
git -C "$R" merge -q --no-ff --no-commit side >/dev/null 2>&1 || true
[ -f "$(git -C "$R" rev-parse --absolute-git-dir)/MERGE_HEAD" ] || { echo "    the fixture made no merge in progress"; exit 1; }
observe "$head"; pages observed || { cat "$T/out"; echo "    a merge refused an observation of its first parent"; exit 1; }
observe "$side"; pages observed || { cat "$T/out"; echo "    a merge refused an observation of the branch it merges"; exit 1; }
merge_input="$(git -C "$R" commit-tree "$(git -C "$R" write-tree)" -p "$head" -p "$side" -m "merge input")"
observe "$merge_input"
rc=0; pages observed || rc=$?
[ "$rc" = 10 ] || { cat "$T/out"; echo "    a merge passed an observation of its commit-tree input (exit $rc)"; exit 1; }
expect_grep "nor of the merge in progress" "$T/out"
git -C "$R" merge --abort

# an absent commit is refused in a repository with history, and not judged in an export
# committed into a fresh repository, which holds nothing to judge it against
absent=0123456789abcdef0123456789abcdef01234567
observe "$absent"; expect_exit 10 "$R/scripts/pages" observed
E="$T/export"; mkdir "$E"; (cd "$R" && tar -cf - --exclude=.git .) | tar -xf - -C "$E"
git -C "$E" init -q; git -C "$E" config user.email t@example.com; git -C "$E" config user.name t; git -C "$E" add -A; git -C "$E" commit -qm export
"$E/scripts/pages" observed > "$T/out" 2>&1 || { cat "$T/out"; echo "    an export with no history was refused"; exit 1; }
expect_grep "not judged" "$T/out"

# nothing observed, nothing to judge
rm "$R/site/data/generated/delivery.json"
expect_exit 0 "$R/scripts/pages" observed

# the two callers: the commit hook runs `pages current`, and derive-check runs `pages observed`
expect_grep '^scripts/pages current' "$ROOT/.githooks/pre-commit"
expect_grep 'scripts/pages" observed' "$ROOT/scripts/derive-check"
echo "    a delivery observing a commit the tree does not descend from is refused, with its remedy"
