# majordomus-covers: skills
# majordomus-negative: skills doctor
# A skill is proved by the adopter's own tests, and its findings name nothing of the tool's tree
# (I4256). An adopter's field report found doctor failing every skill as an orphan although
# tests/test_skills.py named each one, because the marker was read only from this tool's own
# test/cases and crate tests; it found warnings naming a page generator and a CI planner that
# only this tool's source holds; and it found `skills check` reporting every skill valid while
# doctor refused them. So, in a disposable repository with no test/cases: an orphan is the
# same FAIL to `skills check` and to doctor; a marker in tests/test_x.py makes the skill
# tested for skills verify, skills check and doctor alike; a marker outside the declared test
# paths proves nothing; the scope's `tests` key moves where tests are read from; and the gate
# warning is owed only once the repository declares a CI model, with a remedy that is a
# command, not a path of this tree.
# evidence: case_skill_proof_reads_the_adopters_layout
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
command -v jq >/dev/null || skip "jq absent"
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
MAJORDOMUS_BIN="$RB"; export MAJORDOMUS_BIN
S="$(mktemp -d "${TMPDIR:-/tmp}/mj4256.XXXXXX")"; trap 'rm -rf "$S"' EXIT
# no pack of the machine's own reaches the fixture
MAJORDOMUS_FLEET_PACK="$S/no-pack"; export MAJORDOMUS_FLEET_PACK
"$MJ" init >/dev/null; "$MJ" update >/dev/null
mkdir -p lib && echo a > lib/a && git add -A >/dev/null && git commit -qm base

# the marker, assembled so that this case's own fixtures do not bind it to their skill
M="majordomus-""skill:"
commit() { git add -A >/dev/null; git commit -qm "$1" >/dev/null; }
verify() { "$RB" skills verify --format json 2>/dev/null > "$S/v.json" || true; }
has() { jq -e --arg c "$1" '[.findings[] | "\(.level):\(.code)"] | index($c) != null' "$S/v.json" >/dev/null \
  || { echo "    expected finding $1:"; cat "$S/v.json"; exit 1; }; }
lacks() { jq -e --arg c "$1" '[.findings[] | "\(.level):\(.code)"] | index($c) == null' "$S/v.json" >/dev/null \
  || { echo "    did not expect finding $1:"; cat "$S/v.json"; exit 1; }; }
# the skill FAIL lines of a report, without their remedy, sorted: what a reader is refused for
fails() { grep '^FAIL skill ' "$1" | sed 's/  \[reproduce: .*\]$//' | sort; }
# skills check and doctor refuse the same skills for the same reasons
agree() {
  "$MJ" skills check > "$S/check.txt" 2>&1 || true
  "$MJ" doctor > "$S/doctor.txt" 2>&1 || true
  fails "$S/check.txt" > "$S/check.fails"; fails "$S/doctor.txt" > "$S/doctor.fails"
  cmp -s "$S/check.fails" "$S/doctor.fails" || {
    echo "    skills check and doctor disagree about the skills they refuse:"
    diff "$S/check.fails" "$S/doctor.fails"; exit 1; }
}

mkdir -p .ai/repo/skills/alpha .ai/repo/workflows
printf -- '---\nschema: skill/v1\nid: alpha\nversion: 1\ntitle: Skill alpha\ndescription: The alpha procedure.\nstatus: active\n---\n# Purpose\n\nWhy.\n\n# Procedure\n\n1. Do it.\n\n# Output\n\nA report.\n' \
  > .ai/repo/skills/alpha/SKILL.md
printf '# Uses alpha\n\nFollow majordomus://skill/alpha.\n' > .ai/repo/workflows/uses-alpha.md
commit "alpha, invoked, named by no test"
[ ! -e test/cases ] || { echo "    the fixture is meant to have no test/cases"; exit 1; }

# ---------------------------------------------------------------- the orphan, refused alike
expect_exit 10 "$MJ" skills check
expect_grep "^FAIL skill +\.ai/repo/skills/alpha/SKILL\.md — untested: orphan: no test names skill 'alpha'"
expect_grep 'under the test paths the scope declares \(\*\*/test/\*\*, \*\*/tests/\*\*\)'
agree
grep -q . "$S/doctor.fails" || { echo "    doctor refused nothing for an orphan:"; cat "$S/doctor.txt"; exit 1; }

# ---------------------------------------------------------------- the adopter's own test proves it
mkdir -p tests
printf '# %s alpha\ndef test_alpha():\n    assert True\n' "$M" > tests/test_x.py
commit "the adopter's own test names alpha"
verify; lacks fail:untested; lacks fail:unused
expect_exit 0 "$RB" skills verify
"$RB" skills explain alpha --format json 2>/dev/null > "$S/alpha.json"
jq -e '.standing == "partial" and .tested.state == "unrunnable"
    and ([.tested.tests[].path] == ["tests/test_x.py"])' "$S/alpha.json" >/dev/null \
  || { echo "    the adopter's test does not make alpha tested:"; cat "$S/alpha.json"; exit 1; }
expect_exit 0 "$MJ" skills check
expect_no_grep '^FAIL skill '
agree
[ ! -s "$S/doctor.fails" ] || { echo "    doctor still refuses a skill the adopter's test names:"; cat "$S/doctor.fails"; exit 1; }
# no site and no CI model here: no page and no gate is owed, and nothing names this tool's tree
lacks warn:undocumented; lacks warn:unenforced
jq -e '[.findings[] | .message, .reproduce] | map(select(test("scripts/|site/content|bin/majordomus-cli"))) == []' \
  "$S/v.json" >/dev/null || { echo "    a finding names a path of the tool's own tree:"; cat "$S/v.json"; exit 1; }

# ---------------------------------------------------------------- a marker outside the test paths
git rm -q tests/test_x.py
printf '# %s alpha\n' "$M" > lib/check_alpha.py
commit "the marker leaves the test paths"
verify; has fail:untested
agree
grep -q 'untested: orphan' "$S/check.fails" || { echo "    skills check missed the orphan:"; cat "$S/check.txt"; exit 1; }
git rm -q lib/check_alpha.py

# ---------------------------------------------------------------- the scope says where tests live
# a repository whose tests live under spec/ declares them, and the default gives way; init
# seeds no `tests` key, so a repository that declares none reads under an older executable
! grep -q '^tests:' .ai/repo/scope.yaml || { echo "    init seeded a tests key"; exit 1; }
awk '/^in:/ { print; print "  - spec/**"; next } { print }' .ai/repo/scope.yaml > "$S/scope.yaml"
{ cat "$S/scope.yaml"; printf 'tests:\n  - spec/**\n'; } > .ai/repo/scope.yaml
mkdir -p tests spec
printf '# %s alpha\n' "$M" > tests/test_x.py
commit "tests live under spec; tests/ is no longer one"
verify; has fail:untested
"$MJ" doctor > "$S/doctor.txt" 2>&1 || true
expect_no_grep_in() { ! grep -qE "$1" "$2" || { echo "    unexpected: $1"; grep -E "$1" "$2"; exit 1; }; }
expect_no_grep_in 'scope\.yaml — unknown key' "$S/doctor.txt"
printf "// %s alpha\ntest('alpha', () => {});\n" "$M" > spec/explorer.spec.mjs
commit "a Playwright test under spec names alpha"
verify; lacks fail:untested
"$RB" skills explain alpha --format json 2>/dev/null > "$S/alpha.json"
jq -e '[.tested.tests[].path] == ["spec/explorer.spec.mjs"]' "$S/alpha.json" >/dev/null \
  || { echo "    the declared test path is not where tests are read from:"; cat "$S/alpha.json"; exit 1; }
agree
[ ! -s "$S/doctor.fails" ] || { echo "    doctor refuses a skill its declared test names:"; cat "$S/doctor.fails"; exit 1; }
# a malformed test path is refused with the key named
cp .ai/repo/scope.yaml "$S/scope.good"
{ cat "$S/scope.yaml"; printf 'tests:\n  - /spec/**\n'; } > .ai/repo/scope.yaml
expect_exit 10 "$RB" skills verify
expect_grep "tests: '/spec/\*\*' must be relative to the repository root"
cp "$S/scope.good" .ai/repo/scope.yaml

# ---------------------------------------------------------------- a CI model makes the gate owed
mkdir -p .ai/repo/ci
printf 'version: 1\ngates:\n  - id: unrelated\n    job: structure\n    runs: scripts/unrelated\nclasses:\n  - id: skills\n    paths: [.ai/repo/skills/**]\n    gates: [unrelated]\n' \
  > .ai/repo/ci/gates.yaml
commit "a CI model with no skills gate"
verify; has warn:unenforced
jq -e '[.findings[] | select(.code == "unenforced") | .reproduce] == ["majordomus skills explain alpha"]' \
  "$S/v.json" >/dev/null || { echo "    the unenforced remedy is not a command of the tool:"; cat "$S/v.json"; exit 1; }
