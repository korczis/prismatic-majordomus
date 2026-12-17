# majordomus-covers: none
# claims: none
# A self-hosted runner's checkout that a power loss left with empty git objects is removed
# before actions/checkout, so one reboot does not fail every job that reaches the runner (I5273).
#
# On 2026-12-17 proton rebooted and its runner proton-ci kept a checkout with 954 empty objects.
# Every job it took then failed at actions/checkout ("object file .git/objects/eb/417db... is
# empty; fatal: fetch-pack: invalid index-pack output"), master's rust (1) to (3) among them,
# until a person removed the checkout by hand. This case refuses:
#   1. a job of validate.yml or pages.yml whose runs-on can name a self-hosted runner (a
#      vars.MJ_* label) without the guard step immediately before its first actions/checkout;
#   2. two copies of the guard that differ, since the step is one text in every such job;
#   3. a guard that keeps a checkout holding an empty loose object or pack, or that touches a
#      healthy checkout (an empty objects/info/packs is git's own, and stays), or a workspace
#      with no checkout at all;
#   4. a guard that fails its job: it runs here under the shell GitHub gives a `shell: bash` step
#      (`bash -eo pipefail`), and a directory it cannot read counts as no damage.
. "$ROOT/test/lib.sh"

NAME='a checkout with empty git objects is removed (I5273)'

# the guard's run body, as each job carries it: the lines under `run: |` of the named step
bodies() {
  awk -v name="      - name: $NAME" '
    /^  [a-zA-Z0-9_-]+:$/ { job = $1 }
    $0 == name { inside = 1; next }
    inside && /^        run: \|$/ { body = 1; printf "== %s\n", job; next }
    body && /^          / { print substr($0, 11); next }
    body { body = 0; inside = 0 }
  ' "$1"
}

# every job whose runs-on can name a vars.MJ_* label, with the line after the guard's body
# that must be its first actions/checkout
for wf in validate pages; do
  f="$ROOT/.github/workflows/$wf.yml"
  expect_file "$f"
  awk -v name="      - name: $NAME" '
    /^  [a-zA-Z0-9_-]+:$/ { job = $1; selfhosted = 0; guarded = 0; checked = 0 }
    /^    runs-on: .*vars\.MJ_/ { selfhosted = 1 }
    $0 == name { guarded = 1; inbody = 1; next }
    inbody && /^      - / { inbody = 0
      if ($0 !~ /^      - uses: actions\/checkout@/) { print FILENAME ": " job " has a step between the guard and its checkout"; bad = 1 } }
    /^      - uses: actions\/checkout@/ && selfhosted && !checked { checked = 1
      if (!guarded) { print FILENAME ": " job " may run self-hosted and checks out without the guard"; bad = 1 } }
    END { exit bad }
  ' "$f" > "$T/$wf.wiring" || { echo "    a self-hosted job is not guarded:"; cat "$T/$wf.wiring"; exit 1; }
  bodies "$f" > "$T/$wf.bodies"
done

# the jobs measured on 2026-12-17: six in validate.yml, four in pages.yml
[ "$(grep -c '^== ' "$T/validate.bodies")" -eq 6 ] \
  || { echo "    validate.yml carries $(grep -c '^== ' "$T/validate.bodies") guard(s), not 6"; exit 1; }
[ "$(grep -c '^== ' "$T/pages.bodies")" -eq 4 ] \
  || { echo "    pages.yml carries $(grep -c '^== ' "$T/pages.bodies") guard(s), not 4"; exit 1; }

# one text: every copy equals the first
cat "$T/validate.bodies" "$T/pages.bodies" | awk '
  /^== / { n++; next } { b[n] = b[n] $0 "\n" }
  END { for (i = 2; i <= n; i++) if (b[i] != b[1]) { print "copy " i " differs"; exit 1 } }
' || { echo "    the guard's copies differ"; exit 1; }
awk '/^== /{ if (seen++) exit; next } { print }' "$T/validate.bodies" > "$T/guard.sh"
expect_grep '::warning::' "$T/guard.sh"

# as GitHub runs a `shell: bash` step: bash --noprofile --norc -eo pipefail {0}
run_guard() { GITHUB_WORKSPACE="$1" bash --noprofile --norc -eo pipefail "$T/guard.sh" > "$T/out" 2>&1; }

# --- a healthy checkout is kept, byte for byte, including git's own empty objects/info/packs
mkdir -p "$T/src" && ( cd "$T/src" && git init -q && echo one > a && git add a \
  && git -c user.name=t -c user.email=t@t commit -qm one ) || { echo "    git fixture"; exit 1; }
git clone -q "$T/src" "$T/healthy"
mkdir -p "$T/healthy/.git/objects/info" && : > "$T/healthy/.git/objects/info/packs"
( cd "$T/healthy" && find . -type f -print0 | sort -z | xargs -0 shasum ) > "$T/before"
run_guard "$T/healthy" || { echo "    the guard failed on a healthy checkout:"; cat "$T/out"; exit 1; }
( cd "$T/healthy" && find . -type f -print0 | sort -z | xargs -0 shasum ) > "$T/after"
cmp -s "$T/before" "$T/after" || { echo "    the guard changed a healthy checkout"; exit 1; }
[ ! -s "$T/out" ] || { echo "    the guard spoke on a healthy checkout:"; cat "$T/out"; exit 1; }

# --- an empty loose object: the checkout goes, the workspace stays, the warning names the count
cp -R "$T/src" "$T/loose"   # own files: a local clone hard-links the source's objects
obj=$(find "$T/loose/.git/objects" -path '*/objects/[0-9a-f][0-9a-f]/*' -type f | head -1)
[ -n "$obj" ] || { echo "    the fixture has no loose object"; exit 1; }
chmod u+w "$obj" && : > "$obj"
run_guard "$T/loose" || { echo "    the guard failed:"; cat "$T/out"; exit 1; }
[ -d "$T/loose" ] || { echo "    the guard removed the workspace itself"; exit 1; }
[ -z "$(ls -A "$T/loose")" ] || { echo "    the corrupt checkout is still there:"; ls -A "$T/loose"; exit 1; }
expect_grep '::warning::1 empty git object' "$T/out"
git clone -q "$T/src" "$T/loose/again" || { echo "    a clone into the cleared workspace failed"; exit 1; }

# --- an empty pack index, as a cut-off fetch leaves it
git clone -q --no-local "$T/src" "$T/pack"
idx=$(find "$T/pack/.git/objects/pack" -name '*.idx' | head -1)
[ -n "$idx" ] || { echo "    the fixture has no pack"; exit 1; }
chmod u+w "$idx" && : > "$idx"
run_guard "$T/pack" || { echo "    the guard failed:"; cat "$T/out"; exit 1; }
[ -z "$(ls -A "$T/pack")" ] || { echo "    a checkout with an empty pack index is still there"; exit 1; }

# --- a directory the guard cannot read: the step still succeeds and removes nothing
if [ "$(id -u)" != 0 ]; then
  git clone -q "$T/src" "$T/locked"
  mkdir -p "$T/locked/.git/objects/zz" && chmod 000 "$T/locked/.git/objects/zz"
  rc=0; run_guard "$T/locked" || rc=$?
  chmod 755 "$T/locked/.git/objects/zz"
  [ "$rc" = 0 ] || { echo "    the guard failed its job on an unreadable directory:"; cat "$T/out"; exit 1; }
  [ -d "$T/locked/.git" ] || { echo "    the guard removed a checkout it could not read"; exit 1; }
fi

# --- a workspace with no checkout yet (a hosted runner, a first job): nothing to do
mkdir -p "$T/fresh"
run_guard "$T/fresh" || { echo "    the guard failed on a fresh workspace:"; cat "$T/out"; exit 1; }
[ ! -s "$T/out" ] || { echo "    the guard spoke on a fresh workspace"; exit 1; }

echo "    every self-hosted job removes a checkout with empty git objects before it checks out"
