# claim: derived-data-current
# A staged merge derived once commits through the pages gate in one go (I4513).
#
# scripts/derive derives a merge in progress as the commit it will be, both parents as history
# (I3963). The pre-commit gate, `scripts/pages current`, asked `generate --check` from HEAD, the
# merge's first parent, so the two-parent output read as stale: on 2026-10-30 #1056, #1083 and
# #2688 each committed the merge with HEAD's output and derived it a second time. The gate now
# judges a fully staged merge in a scratch worktree of the commit `scripts/derive --merge-input`
# names, the same commit the derive reads.
#
# The fixture is a disposable repository with copies of scripts/derive, scripts/pages and lib/,
# and stub generators that keep their shape: the "executable" projects the history of the tree
# it is asked about (`git log`, as the changelog and released_in read it) and `generate --check`
# compares it; the "site generator" writes the input hash `pages current` compares. The hook is
# the real one's pages line.
#
#   1  a fully staged merge with HEAD's output is refused, and the gate says it judged the merge
#   2  one derive, then a stale staged file is still refused, then git commit succeeds, and a
#      derive of the committed merge changes nothing; no scratch worktree is left behind
#   3  a merge with an unstaged change is judged from HEAD alone, as before
#   4  outside a merge the gate is unchanged: current passes, a stale file is refused, and
#      --merge-input answers 1 (no merge), 2 (usage)
. "$ROOT/test/lib.sh"

fail() { printf '    %s\n' "$*"; exit 1; }

mkdir -p scripts lib bin docs .githooks .ai/repo/ci
cp "$ROOT/scripts/derive" "$ROOT/scripts/pages" scripts/
cp "$ROOT"/lib/*.sh "$ROOT"/lib/*.awk lib/
cp "$ROOT/.ai/repo/ci/pages.yaml" .ai/repo/ci/
# the executable: `generate [--check] --repo R` projects R's history, or compares it
cat > bin/majordomus-cli <<'EOF'
#!/usr/bin/env bash
set -eu
[ "${1:-}" = generate ] || exit 0
shift; check=""; repo="$PWD"
while [ $# -gt 0 ]; do
  case "$1" in --check) check=1 ;; --repo) repo="$2"; shift ;; esac; shift
done
want="$(git -C "$repo" log --no-merges --format=%s | LC_ALL=C sort)"
# the launcher names its own checkout's share/ unless told; a tree judged with another's is stale
share="${MAJORDOMUS_SHARE:-$(cd "$(dirname "$0")/.." && pwd)/share}"
if [ -n "$check" ] && [ "$(cd "$share" && pwd -P)" != "$(cd "$repo/share" && pwd -P)" ]; then
  echo "generated artifact(s) stale: docs/generated/share.txt (differs)"; exit 10
fi
if [ -n "$check" ]; then
  [ "$want" = "$(cat "$repo/docs/generated/history.txt" 2>/dev/null)" ] && exit 0
  echo "generated artifact(s) stale: docs/generated/history.txt (differs)"; exit 10
fi
mkdir -p "$repo/docs/generated"; printf '%s\n' "$want" > "$repo/docs/generated/history.txt"
EOF
# the site generator: the input hash, written and fingerprinted
cat > scripts/generate-site-data <<'EOF'
#!/usr/bin/env bash
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
h="$(cat "$ROOT"/docs/*.md | git hash-object --stdin)"
[ "${1:-}" = --fingerprint ] && { printf '%s\n' "$h"; exit 0; }
mkdir -p "$ROOT/site/data/generated"
printf '{"source_hash":"%s"}\n' "$h" > "$ROOT/site/data/generated/source.json"
EOF
printf '#!/bin/sh\nexit 0\n' > scripts/rules-package
printf '#!/bin/sh\nexit 0\n' > scripts/gitattributes
printf '#!/bin/sh\nscripts/pages current || exit $?\n' > .githooks/pre-commit
chmod +x bin/majordomus-cli scripts/* .githooks/pre-commit
git config core.hooksPath .githooks
export MAJORDOMUS_BIN="$T/bin/majordomus-cli"
unset MAJORDOMUS_BIN_COMMIT MAJORDOMUS_SHARE
export MAJORDOMUS_DERIVE_LOCK="$T/machine/.derive.lock"
export MAJORDOMUS_DERIVE_PRIORITY="$T/machine/.derive.priority"
export MAJORDOMUS_DERIVE_TIMINGS=""
printf 'machine/\n.ai/local/\n' > .gitignore
D="$T/scripts/derive"
derive_commit() { git add -A; expect_exit 0 "$D" || exit 1; git add -A; expect_exit 0 git commit -qm "$1" || exit 1; }
worktrees() { git worktree list | wc -l | tr -d ' '; }

mkdir -p share; echo kinds > share/kinds.yaml
echo seed > docs/seed.md; echo notes > notes.txt
derive_commit "base"
master="$(git rev-parse --abbrev-ref HEAD)"
git checkout -q -b feature
echo feature > docs/feature.md && derive_commit "feature: its own page"
git checkout -q "$master"
echo master > docs/master.md && derive_commit "master: a page the branch has not seen"
git checkout -q feature

# ---------------------------------------------------------------- 1. HEAD's output is refused
git merge -q --no-ff --no-commit "$master" >/dev/null 2>&1 || true
[ -e "$(git rev-parse --git-dir)/MERGE_HEAD" ] || fail "the fixture did not leave a merge in progress"
git checkout -q --ours -- docs/generated site && git add docs/generated site
"$T/scripts/generate-site-data" && git add site   # the input hash is current; history is not
expect_exit 10 scripts/pages current
expect_grep 'judged as the commit it will be, both parents as history'
expect_grep 'docs/generated/history.txt \(differs\)'
[ "$(worktrees)" = 1 ] || fail "the gate left a scratch worktree: $(git worktree list)"

# ---------------------------------------------------------------- 2. one derive, one commit
expect_exit 0 "$D"
expect_grep 'the merge is derived and staged'
grep -qx 'master: a page the branch has not seen' docs/generated/history.txt \
  || fail "the derive did not project the merged history: $(cat docs/generated/history.txt)"
mkdir -p machine; cp docs/generated/history.txt "$T/machine/history"
grep -v '^master:' "$T/machine/history" > docs/generated/history.txt; git add docs/generated
expect_exit 1 git commit -q --no-edit
expect_grep 'docs/generated/history.txt \(differs\)'
cp "$T/machine/history" docs/generated/history.txt; git add docs/generated
expect_exit 0 git commit -q --no-edit
[ "$(git rev-list --parents -n 1 HEAD | wc -w | tr -d ' ')" = 3 ] || fail "the commit is not a merge of two parents"
[ "$(worktrees)" = 1 ] || fail "a scratch worktree was left behind: $(git worktree list)"
expect_exit 0 "$D"
[ -z "$(git status --porcelain)" ] \
  || fail "a derive of the committed merge changed what the merge committed: $(git status --porcelain)"

# ---------------------------------------------------------------- 3. an unstaged change: HEAD
git checkout -q "$master"
echo again > docs/master.md && derive_commit "master: changed again"
git checkout -q feature
git merge -q --no-ff --no-commit "$master" >/dev/null 2>&1 || true
git checkout -q --ours -- docs/generated site && git add docs/generated site
expect_exit 0 "$D"
echo edited >> notes.txt
expect_exit 10 scripts/pages current
expect_grep 'a merge in progress with a path unresolved or unstaged: judged from HEAD alone'
expect_exit 10 "$D" --merge-input
git checkout -q -- notes.txt
expect_exit 0 git commit -q --no-edit

# ---------------------------------------------------------------- 4. outside a merge: unchanged
expect_exit 0 scripts/pages current
expect_grep 'the registry projections are in sync with this tree'
expect_no_grep 'a merge in progress'
echo stale >> docs/generated/history.txt
expect_exit 10 scripts/pages current
git checkout -q -- docs/generated
expect_exit 1 "$D" --merge-input
expect_exit 2 "$D" --merge-input extra
echo "    a staged merge derived once commits through the gate; a stale staged file is still refused"
