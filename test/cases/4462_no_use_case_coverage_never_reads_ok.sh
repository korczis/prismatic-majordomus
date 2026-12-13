# majordomus-covers: doctor
# Zero use-case coverage is never a pass (I4462). In a repository initialised from the
# skeleton, whose policy declares every coverage class advisory, doctor names `0 of <N>`
# as an INFO finding with the policy entries that permit it, never as `OK use-case 0 of`;
# one active use case that runs a listed command brings back the OK line with `1 of`; and a
# required class with no use case still fails the use-case line with the scaffold remedy.
. "$ROOT/test/lib.sh"
"$MJ" init >/dev/null; "$MJ" update >/dev/null
git add -A >/dev/null && git commit -qm install
UC=.ai/repo/use-cases

# --- no use case, advisory policy: zero is reported as zero, with the policy named
"$MJ" doctor > "$T/doctor.out" 2>&1 || true
grep -Eq '^OK +use-case +0 of' "$T/doctor.out" && {
  echo "    doctor reads zero use-case coverage as OK"; grep 'use-case' "$T/doctor.out"; exit 1; }
grep -Eq '^INFO +use-case +0 of [1-9][0-9]* target\(s\) covered — the policy requires none \(use_cases\.coverage: commands=advisory, claims=advisory, mcp_tools=advisory\)' "$T/doctor.out" || {
  echo "    doctor does not name zero coverage and the policy that allows it"
  grep 'use-case' "$T/doctor.out"; exit 1; }
grep -Eq '^INFO +use-case +0 of .*\[reproduce: majordomus usecase scaffold, or majordomus usecase coverage\]' "$T/doctor.out" || {
  echo "    the zero-coverage finding names no remedy"; grep 'use-case' "$T/doctor.out"; exit 1; }

# --- one active use case that runs one listed command: the OK line, as before
cat > "$UC/see-the-version.md" <<'MD'
---
id: see-the-version
kind: use-case
title: 'See which version runs'
summary: 'Print the version.'
category: adoption
status: active
target: guaranteed
actors: [operator]
difficulty: basic
commands: [version]
doctrines: []
claims: []
responsibilities: []
applications: []
---

# Situation

Which tool is this?

# Scenario

```yaml
setup: bare
given:
  - 'nothing installed'
steps:
  - id: print
    run: ['version']
    note: 'the version string'
    expect:
      exit: 0
then:
  - 'the version needs no repository'
```

# Outcome

The version, from anywhere.
MD
git add -A >/dev/null && git commit -qm "one use case"
"$MJ" doctor > "$T/doctor.out" 2>&1 || true
grep -Eq '^OK +use-case +1 of [1-9][0-9]* target\(s\) covered' "$T/doctor.out" || {
  echo "    one covered target does not read OK with 1 of"; grep 'use-case' "$T/doctor.out"; exit 1; }
grep -Eq '^INFO +use-case +0 of' "$T/doctor.out" && {
  echo "    the zero-coverage finding outlives real coverage"; grep 'use-case' "$T/doctor.out"; exit 1; }

# --- a required class with no use case fails as it always did, with the scaffold remedy
git rm -q "$UC/see-the-version.md"
awk '/^use_cases:/{u=1} u && /^    commands: /{sub(/advisory/,"required"); u=0} {print}' \
  .ai/repo/policy.yaml > "$T/policy.yaml" && cp "$T/policy.yaml" .ai/repo/policy.yaml
grep -q '^    commands: required' .ai/repo/policy.yaml || { echo "    fixture: policy not edited"; exit 1; }
git add -A >/dev/null && git commit -qm "commands required"
"$MJ" doctor > "$T/doctor.out" 2>&1 && { echo "    doctor passed a required coverage gap"; exit 1; }
grep -Eq '^FAIL +use-case +command version — gap: .*\[reproduce: majordomus usecase scaffold --for command:version\]' "$T/doctor.out" || {
  echo "    a required gap does not fail the use-case line with the scaffold remedy"
  grep 'use-case' "$T/doctor.out"; exit 1; }
grep -Eq '^(OK|INFO) +use-case +0 of' "$T/doctor.out" && {
  echo "    a failing tally also prints a closing line"; grep 'use-case' "$T/doctor.out"; exit 1; }
exit 0
