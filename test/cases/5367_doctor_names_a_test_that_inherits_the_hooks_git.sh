# majordomus-covers: doctor
# majordomus-negative: doctor
# doctor names a test that builds a repository of its own and keeps the variables a hook
# exports, and a checkout such a test has already made bare (I4602).
#
# Inside a hook of a linked worktree git exports an absolute GIT_DIR, and `git init` obeys it
# before the directory it stands in. Three repositories met it: Majordomus's own (2026-10-10),
# an adopter on 2026-11-15 and another on 2026-12-18, each time core.bare = true in the
# configuration every worktree shares, and commits on the branch being pushed.
#
#   one tree          every script that keeps the variables is named, and no other. Beside each way
#                     of keeping them stands its twin in order: the test that drops them, a runner
#                     of its directory, of its file or of the files beside it, a helper it imports
#                     in JavaScript, Python and Ruby, a conftest.py above it. One guarded test does
#                     not cover the test beside it; GIT_DIR dropped alone, or dropped too late, or
#                     in a comment, is not dropped. A message, a submodule, another command's
#                     "init", a tool with no temporary directory and an untracked file are not judged
#   the damage        an unguarded test, run by a linked worktree's pre-push, makes the
#                     repository bare; doctor there names the configuration, and in the primary
#                     checkout the refusal says why git finds no work tree
#   the remedy        the test with the line doctor prints leaves the repository untouched, and
#                     a tree whose scripts are all in order is read in silence
#   bare on purpose   a clone made bare has no index, and its worktree is not called damaged; nor
#                     is a checkout whose own worktree configuration says it is not bare
#   hooks             when every tracked hook drops the variables, what they run is in order
#
# The list is read from the function doctor calls, so it can be compared whole; doctor itself runs
# four times in the commit context, and each run must reach its closing line.
. "$ROOT/test/lib.sh"
W="$(mktemp -d "${TMPDIR:-/tmp}/mj5367.XXXXXX")"; trap 'rm -rf "$W"' EXIT
W="$(cd "$W" && pwd -P)"
P="$(pwd -P)"
UNSET='unset $(git rev-parse --local-env-vars)'

"$MJ" init >/dev/null
clone_lines() {  # clone_lines DIR: doctor's readings of this issue, run in DIR
  ( cd "$1" && MAJORDOMUS_DOCTOR_CONTEXT=commit "$MJ" doctor ) > "$W/full" 2>&1 || true
  grep -q '^doctor: ' "$W/full" || { echo "    doctor ended before its closing line"; tail -5 "$W/full"; exit 1; }
  grep -E '^[A-Z]+ +clone +(scratch|bare) ' "$W/full" > "$W/out" || true
}
bad() { echo "    $1"; cat "$W/out"; exit 1; }
put() { mkdir -p "$(dirname "$1")"; cat > "$1"; }

# ---------------------------------------------------------------- one tree, each with its twin
put "$W/scratch.sh" <<'X'
set -e
# git init in a comment is not a line that runs
d="$(mktemp -d)"
cd "$d"
git init -q .
git -c user.name=t -c user.email=t@t commit -q --allow-empty -m fixture
rm -rf "$d"
X
{ echo "$UNSET"; cat "$W/scratch.sh"; } > "$W/guarded.sh"
runner() { printf '%s\nfor c in %s/*.sh; do bash "$c"; done\n' "$1" "$2"; }
put a/test/cases/01.sh < "$W/scratch.sh"
put a/test/cases/02.sh < "$W/guarded.sh"
put b/test/cases/01.sh < "$W/scratch.sh"
runner "$UNSET" test/other | put b/test/run.sh              # another directory's runner
put c/test/cases/01.sh < "$W/scratch.sh"
runner "# $UNSET" test/cases | put c/test/run.sh            # the guard is a comment
put d/test/cases/01.sh < "$W/scratch.sh"
runner "$UNSET" test/cases | put d/test/run.sh              # in order
put e/lib/scratch.mjs <<'X'
export const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith('GIT_')));
X
put e/check.mjs <<'X'
import { mkdtempSync } from 'node:fs';
const git = (dir, ...a) => run('git', ['-C', dir, ...a]);
git(mkdtempSync('x'), 'init', '-q');
X
{ echo "import { env } from './lib/scratch.mjs';"; cat e/check.mjs; } | put e/guarded.mjs
put f/tests/test_it.py <<'X'
import subprocess
def test_it(tmp_path):
    subprocess.run(["git", "init", "-q", str(tmp_path)])
X
put g/tests/unit/test_it.py < f/tests/test_it.py
put g/tests/conftest.py <<'X'
import os
for name in [n for n in os.environ if n.startswith("GIT_")]:
    os.environ.pop(name)
X
printf '#!/bin/sh\necho "run git init first"\n' | put h/tests/says.sh
printf '#!/bin/sh\ngit init -q "$1"\n' | put h/new-project.sh
# one guarded test does not cover the one beside it, whatever else it names
put i/test/naked.sh < "$W/scratch.sh"
{ cat "$W/guarded.sh"; echo 'cp test/data.txt .'; } | put i/test/guarded.sh
# dropped alone, too late, or only compared
{ echo 'unset GIT_DIR'; cat "$W/scratch.sh"; } | put j/test/half.sh
{ cat "$W/scratch.sh"; echo "$UNSET"; } | put j/test/late.sh
{ echo 'echo hi # unset GIT_DIR GIT_INDEX_FILE'; cat "$W/scratch.sh"; } | put j/test/said.sh
{ echo 'if (process.env.GIT_DIR === undefined) go();'; cat e/check.mjs; } | put j/compared.mjs
{ echo 'unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE'; cat "$W/scratch.sh"; } | put j/test/three.sh
# a call whose words stand on lines of their own
printf "execFileSync(\n  'git',\n  ['init', '-q'],\n  { cwd: mkdtempSync('x') },\n);\n" | put k/split.mjs
# a runner of one file, and of the files beside it
put l/one.test.sh < "$W/scratch.sh"
printf '%s\nbash l/one.test.sh\n' "$UNSET" | put l-verify.sh
put m/one.sh < "$W/scratch.sh"
printf '%s\nfor t in "$(dirname "$0")"/*.sh; do bash "$t"; done\n' "$UNSET" | put m/all.bash
# a helper, imported as each language does
printf 'import os\ndef clean():\n    for n in [n for n in os.environ if n.startswith("GIT_")]:\n        os.environ.pop(n)\n' | put n/tests/gitenv.py
{ echo 'from gitenv import clean'; cat f/tests/test_it.py; } | put n/tests/test_it.py
printf 'ENV.delete_if { |k, _| k.start_with?("GIT_") }\nENV.delete("x")\n' | put o/test/test_helper.rb
printf 'require "test_helper"\nsystem("git", "init", "-q", dir)\n' | put o/test/a_test.rb
printf 'system("git", "init", "-q", dir)\n' | put o/test/b_test.rb
# not a repository of its own
printf 'cd "$(mktemp -d)"\ngit submodule init\ngit commit -m "init"\ngit clone -q a b && npm init -y\n' | put p/test/other.sh
printf 'expect(hint).toBe("run git init first");\n' | put p/test/hint.test.mjs
put 'q/test/a tést.sh' < "$W/scratch.sh"
git add -A >/dev/null && git commit -qm "the tree"
put h/tests/untracked.sh < "$W/scratch.sh"

reading() {  # reading DIR: every script the function doctor calls names, sorted
  sed -n '/^mj_scratch_repositories()/,/^mj_report_scratch_repositories()/p' "$ROOT/lib/doctor.sh" | sed '$d' > "$W/fn.sh"
  ( MJ_ROOT="$1"; . "$W/fn.sh"; mj_scratch_repositories ) | LC_ALL=C sort
}
cat > "$W/want" <<'X'
a/test/cases/01.sh:5
b/test/cases/01.sh:5
c/test/cases/01.sh:5
e/check.mjs:3
f/tests/test_it.py:3
i/test/naked.sh:5
j/compared.mjs:4
j/test/half.sh:6
j/test/late.sh:5
j/test/said.sh:6
k/split.mjs:3
o/test/b_test.rb:1
q/test/a tést.sh:5
X
reading "$P" > "$W/got"
diff "$W/want" "$W/got" > "$W/out" || bad "the scripts named are not the scripts that keep the variables (< missing, > named without cause):"

clone_lines "$P"
grep -qE '^WARN +clone +scratch +— 13 script\(s\).* a/test/cases/01\.sh:5, .* and 5 more; run' "$W/out" || bad "doctor does not count thirteen and list eight by file and line:"
grep -qF "$UNSET" "$W/out" || bad "the warning does not print its remedy:"
grep -q 'clone *bare' "$W/out" && bad "a checkout that is not bare is called bare:"

# ---------------------------------------------------------------- the damage
git init -q --bare "$W/origin.git"
git remote add scratch-origin "$W/origin.git"
git worktree add -q -b work/pushed "$W/linked"
mkdir "$W/hooks"
push() {  # push SCRIPT REF: a push of the linked worktree whose pre-push runs SCRIPT
  printf '#!/bin/sh\nexec bash "%s" </dev/null\n' "$1" > "$W/hooks/pre-push"; chmod +x "$W/hooks/pre-push"
  ( cd "$W/linked" && git -c core.hooksPath="$W/hooks" push -q scratch-origin HEAD:refs/heads/"$2" ) >/dev/null 2>&1 || true
}
shared() { git config --file "$P/.git/config" --type=bool --default false core.bare; }
before="$(git rev-parse work/pushed)"

push "$W/guarded.sh" guarded
[ "$(shared)" = false ] && [ "$(git rev-parse work/pushed)" = "$before" ] || { echo "    the remedy doctor prints does not protect the repository"; exit 1; }
push "$W/scratch.sh" unguarded
[ "$(shared)" = true ] || { echo "    the fixture proves nothing: an unguarded test under the hook left core.bare alone"; exit 1; }

git -C "$W/linked" rm -qr a b c e f i j k o q
git -C "$W/linked" commit -qm "only scripts in order"
[ -z "$(reading "$W/linked")" ] || { echo "    a tree whose scripts are all in order is named:"; reading "$W/linked"; exit 1; }
clone_lines "$W/linked"
grep -E '^WARN +clone +bare ' "$W/out" | grep -qF "git config --file '$P/.git/config' core.bare false" || bad "a checkout made bare is not named with its remedy:"
grep -q 'clone *scratch' "$W/out" && bad "a tree whose scripts are all in order is warned about:"
( cd "$P" && "$MJ" doctor ) > "$W/out" 2>&1 && bad "doctor in the bare checkout succeeded:"
grep -q 'core.bare = true' "$W/out" || bad "the refusal in the bare checkout does not say why:"
( cd "$W" && "$MJ" doctor ) > "$W/out" 2>&1 && bad "doctor outside a repository succeeded:"
grep -q 'not inside a git repository' "$W/out" || bad "the refusal outside a repository changed:"

# the primary's own worktree configuration says it is not bare: git works there, so nothing is said
git config --file "$P/.git/config" extensions.worktreeConfig true
git config --file "$P/.git/config.worktree" core.bare false
git -C "$P" status --porcelain >/dev/null || { echo "    the fixture is wrong: git does not work in the primary"; exit 1; }
( . "$ROOT/lib/common.sh"; ! mj_bare_checkout "$P/.git" ) >/dev/null || { echo "    a checkout whose worktree configuration is not bare is called bare"; exit 1; }
git config --file "$P/.git/config.worktree" core.bare true
git config --file "$P/.git/config" core.bare false
said="$( . "$ROOT/lib/common.sh"; mj_bare_checkout "$P/.git")" || { echo "    bare in the worktree configuration alone is not seen"; exit 1; }
[ "$said" = "$P/.git/config.worktree" ] || { echo "    the file named is $said"; exit 1; }
rm "$P/.git/config.worktree"; git config --file "$P/.git/config" --unset extensions.worktreeConfig

# ---------------------------------------------------------------- the hooks themselves
printf '#!/bin/sh\n%s\nmake verify\n' "$UNSET" | put .githooks/pre-push
git add .githooks
[ -z "$(reading "$P")" ] || { echo "    the tests of hooks that drop the variables are named:"; reading "$P"; exit 1; }
printf '#!/bin/sh\nmake verify\n' | put .githooks/pre-commit
git add .githooks
reading "$P" | diff "$W/want" - > "$W/out" || bad "one hook that keeps the variables does not bring the list back:"
git rm -qrf .githooks

# ---------------------------------------------------------------- bare on purpose
git clone -q --bare "$W/linked" "$W/kept.git"
git -C "$W/kept.git" worktree add -q "$W/kept" work/pushed
[ ! -f "$W/kept.git/index" ] || { echo "    the fixture is wrong: a bare clone has an index"; exit 1; }
clone_lines "$W/kept"
grep -q 'clone' "$W/full" || { echo "    doctor did not read the bare clone's worktree"; tail -5 "$W/full"; exit 1; }
grep -q 'clone *bare' "$W/out" && bad "a repository made bare on purpose is called damaged:"
exit 0
