# majordomus-covers: doctor
# majordomus-negative: doctor
# claims: dispatcher-wiring
. "$ROOT/test/lib.sh"
# An enforcement entry that declares no arguments (`args: []`) is a repository's own gate run
# by its path alone. doctor proves it wired when a hook line invokes that path with nothing
# after it, or a shell separator, and not when the only mention is a comment (I4783). Before
# the fix the pattern demanded whitespace and then a first argument, so a path at the end of
# a line, or followed by `|| exit $?`, was reported unwired on every run, and adopters added a
# dummy argument to both the entry and the hook to get past it.
"$MJ" init >/dev/null
"$MJ" update >/dev/null
git config core.hooksPath .githooks
mkdir -p .githooks scripts
printf '#!/usr/bin/env bash\nexit 0\n' > scripts/gate
chmod +x scripts/gate

# the entry under test, beside the two the skeleton declares
awk '{ print } /^enforcement:$/ {
  print "  - name: repo-gate"
  print "    path: scripts/gate"
  print "    args: []"
  print "    wired_by: git-hook:pre-push"
}' .ai/repo/policy.yaml > "$T/policy.yaml"
mv "$T/policy.yaml" .ai/repo/policy.yaml
grep -q 'name: repo-gate' .ai/repo/policy.yaml || { echo '    the entry did not reach the policy'; exit 1; }

hook() { # body of the pre-push hook
  printf '#!/usr/bin/env bash\n%s\n' "$1" > .githooks/pre-push
  chmod +x .githooks/pre-push
}
# doctor fails on other findings of a bare fixture (no pre-commit hook), so the verdict read
# here is the line of the entry, never the exit code
doc() { LAST_OUT="$("$MJ" doctor 2>&1)" || true; }

# 1. the path alone at the end of a line: wired
hook 'scripts/gate'
doc
expect_grep 'OK   wiring +repo-gate — wired via .githooks/pre-push$'

# 2. the path alone followed by `|| exit $?` with one space: wired
hook 'scripts/gate || exit $?'
doc
expect_grep 'OK   wiring +repo-gate — wired via .githooks/pre-push$'

# ... and by `;`, `&&` or `|` with no space at all: still the program alone
hook 'scripts/gate&& echo done'
doc
expect_grep 'OK   wiring +repo-gate — wired via .githooks/pre-push$'

# 3. the path alone with its exit code swallowed: refused as swallowing it
hook 'scripts/gate || true'
doc
expect_grep 'FAIL wiring +repo-gate — .githooks/pre-push invokes it but swallows the exit code'

# 4. a comment that names the path is not an invocation: unwired, and the message and its
# remedy carry no trailing space or empty argument
hook '# scripts/gate runs here one day'
doc
expect_grep 'FAIL wiring +repo-gate — gate is not invoked by .githooks/pre-push or anything in .githooks/pre-push.d/'
expect_no_grep 'gate  is not invoked'
expect_no_grep "grep -rn 'gate '"

# 5. a longer program whose name only begins with the entry's is not the entry
hook 'scripts/gatekeeper'
doc
expect_grep 'FAIL wiring +repo-gate — gate is not invoked'

# 6. an entry with arguments keeps its meaning: the first argument must follow the program,
# and a comment naming the invocation is not one
hook "# $MJ finish --check"
doc
expect_grep 'FAIL wiring +finish-on-push — majordomus finish is not invoked'
hook "scripts/gate || exit \$?
$MJ finish --check || exit \$?"
doc
expect_grep 'OK   wiring +finish-on-push — wired via .githooks/pre-push$'
expect_grep 'OK   wiring +repo-gate — wired via .githooks/pre-push$'
