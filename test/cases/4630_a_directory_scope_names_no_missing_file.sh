# A derived plan page that names a file the tree does not hold is found before the push (I4630).
#
# On 2026-11-17 one record's scope (`test/cases`) made the derive write 57 scope_conflict lines
# into docs/plan-status/ naming other issues' planned case files, most of them absent. The
# before-push plan said "nothing CI would find here first", and the structure job refused the
# combined top #3073 at `every reference resolves` (scripts/ci/reference-check) after 944 s.
# This case runs the real scripts/ci/run-plan --before-push and the real reference-check in a
# fixture whose plan names the pages a push changed, and proves:
#
#   a pushed plan page names test/cases/9999_missing.sh   FAILED reference-check, the page
#                                                         and the path named, exit 1
#   the page names test/cases, which the tree holds       ok reference-check, exit 0
#   the push changes no plan page                         reference-check does not run
#
# The other two criteria of I4630 (the finding names the directory, the directory warning of
# plan validate) change lib/project.awk's findings, which src/plan.rs mirrors byte for byte
# (case 99), and are recorded on the issue as owed with the crate.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq absent"

fail() { printf '    %s\n' "$*"; exit 1; }

mkdir -p fx/scripts/ci fx/scripts/lib fx/lib fx/test/cases fx/docs/plan-status
cp "$ROOT/scripts/ci/run-plan" "$ROOT/scripts/ci/reference-check" fx/scripts/ci/
cp "$ROOT/scripts/lib/markdown-scan.awk" "$ROOT/scripts/lib/markdown-links.awk" fx/scripts/lib/
# the plan: the pushed commits change a plan page when PAGES is set
printf '#!/bin/sh\nc=""; [ -n "${PAGES:-}" ] && c="\\"docs/plan-status/M1.md\\""\n%s\n' \
  'printf "{\"schema\":1,\"mode\":\"test\",\"reason\":\"a fixture\",\"changed\":[%s],\"selected\":[],\"gates\":[]}\n" "$c"' \
  > fx/scripts/ci-plan
chmod +x fx/scripts/ci-plan
cat > fx/lib/rust_bin.sh <<'LIB'
mj_rust_same_generation() { return 1; }
mj_rust_resolve() { echo "${2}no executable" >&2; return 12; }
LIB
: > "$T/durations.tsv"; : > "$T/cases.tsv"
export MJ_PUSH_DURATIONS="$T/durations.tsv" MJ_PUSH_CASES="$T/cases.tsv"
unset MAJORDOMUS_BIN
printf 'echo a\n' > fx/test/cases/1_a.sh
# the schema the copied reference-check names in its own comments
mkdir -p fx/share/schemas/majordomus/adr && printf '{}\n' > fx/share/schemas/majordomus/adr/adr.v1.schema.json
page() { printf '| WARN | `scope_conflict` | `I1` | shares %s with I2; they may not run concurrently |\n' "$1" \
  > fx/docs/plan-status/M1.md; (cd fx && git add -A && git -c user.name=t -c user.email=t@t commit -qm page); }
(cd fx && git init -q .)
plan() { (cd fx && bash scripts/ci/run-plan --before-push) > "$T/out" 2>&1; }

# a page naming a planned case that does not exist: refused before the push, naming both
page test/cases/9999_missing.sh
rc=0; PAGES=1 plan || rc=$?
[ "$rc" = 1 ] || { cat "$T/out"; fail "a page naming a missing file exited $rc, not 1"; }
grep -q '^  FAILED reference-check' "$T/out" || { cat "$T/out"; fail "reference-check did not fail"; }
grep -q 'docs/plan-status/M1.md names test/cases/9999_missing.sh' "$T/out" \
  || { cat "$T/out"; fail "the page and the missing path are not named"; }
grep -q '| fix: name what the tree holds in the scope the page quotes, then scripts/derive' "$T/out" \
  || { cat "$T/out"; fail "the fix is not named"; }

# the page names the directory, which is there: it holds
page test/cases
rc=0; PAGES=1 plan || rc=$?
[ "$rc" = 0 ] || { cat "$T/out"; fail "a page naming a directory the tree holds exited $rc"; }
grep -q '^  ok     reference-check' "$T/out" || { cat "$T/out"; fail "reference-check did not run on a changed plan page"; }

# no plan page pushed: the check is not spent
page test/cases/9999_missing.sh
rc=0; plan || rc=$?
[ "$rc" = 0 ] || { cat "$T/out"; fail "a push that changes no plan page exited $rc"; }
if grep -q 'reference-check' "$T/out"; then cat "$T/out"; fail "reference-check ran for a push that changes no plan page"; fi
echo "    a derived plan page naming a missing file is refused before the push, not first in CI"
