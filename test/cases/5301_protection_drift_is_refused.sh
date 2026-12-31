# majordomus-covers: none
# Evidence: case_protection_drift_refused (I3113).
# Holds the guaranteed claim a-bypass-is-observed (docs/CLAIMS.yaml).
# A default branch that stopped requiring the verdict check is a finding (I3113).
#
# Every gate this repository runs is worth what the protection that requires the `ci` verdict
# is worth: a master that no longer requires it accepts any merge while every gate goes on
# passing, and until this case nothing read the requirement. scripts/ci/github-check reads it
# from the ruleset that applies to the branch and from classic protection, and each reading is
# typed: requires, lacks, no status checks, not protected (404), forbidden (403) or unread.
# Either reading that requires the check passes; both read and neither requiring it is
# refused with the gh api command that restores it; anything it could not read is UNKNOWN,
# exit 13 under --protection and a NOTE in the full run, never a pass.
#
# Driven offline over a fixture forge: each reading is a file holding what gh api prints.
. "$ROOT/test/lib.sh"

GATE="$ROOT/scripts/ci/github-check"

# ---------------------------------------------------------------- the declaration is the repository's
expect_grep '^protection:' "$ROOT/.ai/repo/ci/github.yaml"
expect_grep '^  requires: ci$' "$ROOT/.ai/repo/ci/github.yaml"
expect_grep '^  ci:$' "$ROOT/.github/workflows/validate.yml"

# ---------------------------------------------------------------- a fixture repository and forge
FX="$T/fx"; mkdir -p "$FX/.ai/repo/ci" "$FX/.ai/repo/project" "$FX/.github/workflows"
printf 'version: 1\nprotection:\n  requires: ci\n  workflow: .github/workflows/validate.yml\n' \
  > "$FX/.ai/repo/ci/github.yaml"
printf 'default_branch: master\n' > "$FX/.ai/repo/project/project.yaml"
printf 'jobs:\n  ci:\n    runs-on: ubuntu-latest\n' > "$FX/.github/workflows/validate.yml"
RS="$T/ruleset.json"; CL="$T/protection.json"
NONE='[]'
RULE_CI='[{"type":"required_status_checks","parameters":{"required_status_checks":[{"context":"ci"}]}}]'
CLASSIC_CI='{"required_status_checks":{"strict":false,"contexts":["ci"],"checks":[{"context":"ci","app_id":15368}]}}'
CLASSIC_LINT='{"required_status_checks":{"strict":false,"contexts":["lint"],"checks":[{"context":"lint","app_id":null}]}}'
CLASSIC_BARE='{"enforce_admins":{"enabled":false}}'
E403='gh: Resource not accessible by integration (HTTP 403)'
E404_UNPROTECTED='{"message":"Branch not protected","documentation_url":"https://docs.github.com/rest"}
gh: Branch not protected (HTTP 404)'
E404='gh: Not Found (HTTP 404)'

prot() { # <ruleset reading> <classic reading>
  printf '%s\n' "$1" > "$RS"; printf '%s\n' "$2" > "$CL"
  MJ_ROOT="$FX" MJ_GH_REPO=o/r MJ_GH_FIXTURE_RULESET="$RS" MJ_GH_FIXTURE_PROTECTION="$CL" \
    "$GATE" --protection
}

# classic protection requires ci: a pass, saying what was read
expect_exit 0 prot "$NONE" "$CLASSIC_CI"
expect_grep '^OK   github-check  master requires ci \(ruleset lacks, classic requires\)'

# the ruleset requires it and classic cannot be read with this token: the ruleset decides
expect_exit 0 prot "$RULE_CI" "$E403"
expect_grep 'master requires ci \(ruleset requires, classic forbidden \(HTTP 403'

# classic protection requires other checks only: refused, with the command that restores it
expect_exit 10 prot "$NONE" "$CLASSIC_LINT"
expect_grep "^FAIL github-check  master no longer requires ci \(ruleset lacks, classic lacks\)"
expect_grep "run: gh api -X POST repos/o/r/branches/master/protection/required_status_checks/contexts -f 'contexts\[\]=ci'"

# a protection without status checks, and a branch not protected at all: refused, each by name
expect_exit 10 prot "$NONE" "$CLASSIC_BARE"
expect_grep 'classic no-status-checks'
expect_grep "run: gh api -X PUT repos/o/r/branches/master/protection .*'required_status_checks\[contexts\]\[\]=ci'"
expect_exit 10 prot "$NONE" "$E404_UNPROTECTED"
expect_grep 'classic not-protected'

# 403 with no requirement found: UNKNOWN, exit 13, never a pass
expect_exit 13 prot "$NONE" "$E403"
expect_grep '^UNKNOWN github-check  UNKNOWN whether master requires ci: ruleset lacks, classic forbidden'
expect_no_grep '^OK '

# an unread ruleset, and an unread classic document: UNKNOWN as well, with what went wrong
expect_exit 13 prot "$E404" "$E404_UNPROTECTED"
expect_grep 'ruleset unread \(gh: Not Found \(HTTP 404\)\)'
expect_exit 13 prot '{"not":"a list"}' "$E404"
expect_grep 'ruleset unread \(not a list of rules\), classic unread \(gh: Not Found \(HTTP 404\)\)'
expect_exit 13 prot "$NONE" '"a string"'
expect_grep 'classic unread \(not a protection document\)'

# a fixture reading that is missing reads as unread, not as an empty requirement
rm -f "$RS"
expect_exit 13 env MJ_ROOT="$FX" MJ_GH_REPO=o/r MJ_GH_FIXTURE_RULESET= MJ_GH_FIXTURE_PROTECTION="$CL" \
  "$GATE" --protection
expect_grep 'ruleset unread \(no fixture for repos/o/r/rules/branches/master\)'

# the repository is read from the remote when nothing names it; none at all is UNKNOWN
git -C "$FX" init -q
printf '%s\n' "$CLASSIC_CI" > "$CL"
expect_exit 13 env MJ_ROOT="$FX" GITHUB_REPOSITORY= MJ_GH_FIXTURE_PROTECTION="$CL" "$GATE" --protection
expect_grep 'no GitHub repository for origin'
git -C "$FX" remote add origin git@github.com:o/r.git
expect_exit 0 env MJ_ROOT="$FX" GITHUB_REPOSITORY= MJ_GH_FIXTURE_RULESET= MJ_GH_FIXTURE_PROTECTION="$CL" "$GATE" --protection
expect_grep 'master requires ci \(ruleset unread'

# a requirement that names a job the workflow does not declare is a verdict nothing produces
printf 'jobs:\n  verdict:\n    runs-on: ubuntu-latest\n' > "$FX/.github/workflows/validate.yml"
expect_exit 10 prot "$NONE" "$CLASSIC_CI"
expect_grep '.github/workflows/validate.yml declares no job ci'
printf 'jobs:\n  ci:\n    runs-on: ubuntu-latest\n' > "$FX/.github/workflows/validate.yml"

# no declaration: nothing to judge, said, exit 12
printf 'version: 1\n' > "$FX/.ai/repo/ci/github.yaml"
expect_exit 12 prot "$NONE" "$CLASSIC_CI"
expect_grep 'declares no protection.requires'
printf 'version: 1\nprotection:\n  requires: ci\n  workflow: .github/workflows/validate.yml\n' \
  > "$FX/.ai/repo/ci/github.yaml"

# no default branch: UNKNOWN
mv "$FX/.ai/repo/project/project.yaml" "$T/project.yaml"
expect_exit 13 prot "$NONE" "$CLASSIC_CI"
expect_grep 'no default_branch in .ai/repo/project/project.yaml'
mv "$T/project.yaml" "$FX/.ai/repo/project/project.yaml"

# ---------------------------------------------------------------- the live reading goes through gh api
# A gh that answers as the Actions token does: the ruleset is readable and empty, classic
# protection is a 403. Then a PATH with no gh at all: UNKNOWN, never a pass.
mkdir -p "$T/bin" "$T/nogh"
cat > "$T/bin/gh" <<'GH'
#!/bin/sh
case "$2" in
  */rules/branches/*) echo '[]' ;;
  */protection) echo 'gh: Resource not accessible by integration (HTTP 403)' >&2; exit 1 ;;
esac
GH
chmod +x "$T/bin/gh"
expect_exit 13 env PATH="$T/bin:$PATH" MJ_ROOT="$FX" MJ_GH_REPO=o/r "$GATE" --protection
expect_grep 'ruleset lacks, classic forbidden \(HTTP 403'
for tool in bash env awk sed head tr grep cat dirname jq; do
  p="$(command -v "$tool")" && ln -sf "$p" "$T/nogh/$tool"
done
expect_exit 13 env PATH="$T/nogh" MJ_ROOT="$FX" MJ_GH_REPO=o/r "$GATE" --protection
expect_grep 'the requirement of master was not read: gh is not installed'

# ---------------------------------------------------------------- the full run says it every time
# The gate beside an adapter that finds no drift: the projection passes, and the requirement
# is read after it. Under the Actions token classic protection is a 403: NOTE, not a failure.
TOOL="$T/tool"; mkdir -p "$TOOL/scripts/ci"
cp "$GATE" "$TOOL/scripts/ci/github-check"
printf '#!/bin/sh\nexit 0\n' > "$TOOL/scripts/github-sync"; chmod +x "$TOOL/scripts/github-sync"
printf 'never-created 0\nadopt 0\n' > "$T/baseline.txt"
: > "$T/issues.tsv"
full() { # <ruleset reading> <classic reading>
  printf '%s\n' "$1" > "$RS"; printf '%s\n' "$2" > "$CL"
  MJ_ROOT="$FX" MJ_GH_REPO=o/r MJ_GH_FIXTURE_ISSUES="$T/issues.tsv" MJ_GH_BASELINE="$T/baseline.txt" \
    MJ_GH_FIXTURE_RULESET="$RS" MJ_GH_FIXTURE_PROTECTION="$CL" "$TOOL/scripts/ci/github-check"
}
expect_exit 0 full "$NONE" "$E403"
expect_grep '^NOTE github-check  UNKNOWN whether master requires ci: ruleset lacks, classic forbidden'
expect_grep 'github-check: 0 finding'
expect_exit 10 full "$NONE" "$CLASSIC_LINT"
expect_grep '^FAIL github-check  master no longer requires ci'
expect_grep 'github-check: 1 finding'
expect_exit 0 full "$RULE_CI" "$E403"
expect_grep '^OK   github-check  master requires ci'

# a fixture remote of issues alone reads no protection and prints nothing about it
expect_exit 0 env MJ_ROOT="$FX" MJ_GH_FIXTURE_ISSUES="$T/issues.tsv" MJ_GH_BASELINE="$T/baseline.txt" \
  "$TOOL/scripts/ci/github-check"
expect_no_grep 'requires ci'
