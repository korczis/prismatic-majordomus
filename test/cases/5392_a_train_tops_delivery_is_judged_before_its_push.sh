# claim: derived-data-current
# A pushed train top is judged by the merge it will be, before CI is (I5388).
#
# On 2026-12-25 the gate merge-delivery refused a train 50 minutes into its run: the train's own
# commit subjects named issues, and site/data/generated/delivery.json had been observed before
# those commits existed. Nothing said so at the push: run-plan --before-push left the gate out,
# and without a pull request the gate has nothing to judge. This drives the repository's real
# pre-push, run-plan and merge-delivery-check over a fixture whose executable is a stub: it
# answers an issue as merged when a commit subject, the title or the branch names it.
#
#   a top whose last subject names an issue its projection lacks   refused, the gate's remedy
#   the same commit pushed to a feature branch                     goes on, the gate not asked
#   the projection derived again                                   goes on, judged
#   a pushed top that is not the checkout                          the pushed commit is judged
#   two tops, one stale                                            both judged, refused
#   no executable of the tree's generation                         NOT JUDGED, goes on
#   an executable that fails for a reason of its own               refused
#
# Each MUTATION names a change to the code that this case must fail on.
. "$ROOT/test/lib.sh"
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR GIT_PREFIX MAJORDOMUS_BIN MAJORDOMUS_TRAIN_TOPS
unset MJ_MERGE_TITLE MJ_MERGE_BRANCH MJ_MERGE_NUMBER MJ_MERGE_AT GITHUB_EVENT_NAME GITHUB_EVENT_PATH
command -v jq >/dev/null 2>&1 || skip "jq absent"
fail() { printf '    %s\n' "$*"; exit 1; }
Z=0000000000000000000000000000000000000000
TOP=integration/train-20261225-a

mkdir -p fx/.githooks fx/bin fx/lib fx/scripts/ci fx/test/cases fx/site/data/generated
cp "$ROOT/.githooks/pre-push" fx/.githooks/
cp "$ROOT/scripts/ci/run-plan" "$ROOT/scripts/ci/merge-delivery-check" fx/scripts/ci/
stub() { printf '#!/bin/sh\n%s\n' "$2" > "fx/$1"; chmod +x "fx/$1"; }
stub bin/majordomus 'exit 0'
stub scripts/case-numbers 'exit 0'
stub scripts/ci-plan 'echo "{\"schema\":1,\"mode\":\"test\",\"reason\":\"a fixture\",\"selected\":[],\"gates\":[{\"id\":\"merge-delivery\",\"job\":\"structure\",\"runs\":\"scripts/ci/merge-delivery-check\",\"selected\":true,\"network\":false,\"reason\":\"always\"}]}"'
cat > fx/lib/rust_bin.sh <<'LIB'
mj_rust_same_generation() { return 1; }
mj_rust_resolve() { [ -z "${NO_EXE:-}" ] && { printf /bin/true; return 0; }; echo "${2}no executable" >&2; return 12; }
LIB
# the executable's answer to `plan delivery --at <commit> [--merge-title t] [--merge-branch b]`
cat > fx/bin/majordomus-cli <<'EXE'
#!/bin/sh
printf '%s\n' "$*" >> "$ASKED"
[ -z "${NO_EXE:-}" ] || { echo 'majordomus-cli:   run: just build   (cargo build --locked --manifest-path x), or set MAJORDOMUS_BIN' >&2; exit 12; }
[ -z "${EXE_FAILS:-}" ] || { echo 'the plan does not parse' >&2; exit 12; }
at=HEAD names=""
while [ $# -gt 0 ]; do
  case "$1" in --at) at="$2"; shift ;; --merge-title|--merge-branch) names="$names $2"; shift ;; esac
  shift
done
{ git log --format=%s "$at"; echo "$names"; } | jq -R -s '. as $said
  | [("I0001", "I0002") | . as $i | {issue: $i, stage: (if ($said | contains($i)) then "merged" else "none" end)}]
  | {tallies: {merged: (map(select(.stage == "merged")) | length), released: 0}, issues: .}'
EXE
chmod +x fx/bin/majordomus-cli
export ASKED="$T/asked" MJ_PUSH_DURATIONS="$T/durations.tsv" MJ_PUSH_CASES="$T/cases.tsv"
printf 'another\t2\n' > "$T/durations.tsv"; : > "$T/cases.tsv"

cd fx || exit 1
git init -q . && git config user.email t@example.invalid && git config user.name t
derive() { ASKED=/dev/null bin/majordomus-cli plan delivery --at HEAD > "$T/d" && cp "$T/d" site/data/generated/delivery.json; }
echo base > README; git add README; git commit -qm "chore: base"; derive
git add -A; git commit -qm "chore: derive"
echo fix > fix; git add fix; git commit -qm "fix: a thing (I0002)"
STALE="$(git rev-parse HEAD)"
derive; git add -A; git commit -qm "chore: derive again"
FRESH="$(git rev-parse HEAD)"

push() { # <remote branch> <commit> ...: the hook, with those refs on its stdin
  : > "$ASKED"
  while [ $# -gt 0 ]; do printf 'refs/heads/x %s refs/heads/%s %s\n' "$2" "$1" "$Z"; shift 2; done \
    | sh .githooks/pre-push origin url
}

echo "  a top whose own subject names an issue its projection lacks is refused, with the remedy"
git checkout -q --detach "$STALE"
# MUTATION: the hook does not name the tops to run-plan, or run-plan does not judge them -> exit 0.
expect_exit 1 push "$TOP" "$STALE"
expect_grep 'FAILED merge-delivery'
expect_grep 'I0002: none -> merged, because the trunk or the head moved'
expect_grep 'remedy: .*run scripts/derive at its head'
expect_grep "refused: this push carries the train top $TOP,"
# judged as that branch's pull request, under a title that names no issue
grep -q -- "--merge-title .*--merge-branch $TOP\$" "$ASKED" || fail "the merge asked about is not the top's: $(cat "$ASKED")"
grep -qE 'I[0-9]{3,}' "$ASKED" && fail "the neutral title names an issue: $(cat "$ASKED")"

echo "  a feature branch is judged as before: the gate is left to CI"
# MUTATION: every pushed ref is handed over as a top -> exit 0 still, and the executable was asked.
expect_exit 0 push fix/a-thing "$STALE"
expect_grep 'left out merge-delivery: no recorded duration'
expect_no_grep 'as the merge it will be'
[ ! -s "$ASKED" ] || fail "a feature push asked for a merge: $(cat "$ASKED")"
MAJORDOMUS_TRAIN_TOPS="$TOP=$STALE" expect_exit 0 push fix/a-thing "$STALE"

echo "  the projection derived again, and the top goes on"
git checkout -q --detach "$FRESH"
expect_exit 0 push "$TOP" "$FRESH"
expect_grep 'ok     merge-delivery'
expect_no_grep 'left out merge-delivery'

echo "  the pushed commit is judged, not the checkout"
# MUTATION: the gate reads HEAD or the working tree's projection -> exit 0, then exit 1.
expect_exit 1 push "$TOP" "$STALE"
git checkout -q --detach "$STALE"
expect_exit 0 push "$TOP" "$FRESH"
expect_exit 1 push "$TOP" "$FRESH" integration/train-20261225-b "$STALE"
expect_grep "the train top $TOP at $(printf %.12s "$FRESH"), as the merge it will be:"
expect_grep "the train top integration/train-20261225-b at $(printf %.12s "$STALE"), as the merge it will be:"
expect_exit 0 push fix/a-thing "$STALE" "$TOP" "$Z"

echo "  without an executable it is left to CI; an executable's own failure refuses"
NO_EXE=1 expect_exit 0 push "$TOP" "$STALE"
expect_grep 'NOT JUDGED merge-delivery'
EXE_FAILS=1 expect_exit 1 push "$TOP" "$STALE"
expect_grep 'could not read the delivery at .* \(the plan does not parse\)'

echo "  the gate itself: a commit without a projection, and no commit at all"
gate() { MJ_MERGE_TITLE=t MJ_MERGE_AT="$1" scripts/ci/merge-delivery-check; }
expect_exit 0 gate "$(git rev-list --max-parents=0 HEAD)"
expect_grep 'commits no site/data/generated/delivery.json'
expect_exit 12 gate 1111111111111111111111111111111111111111
expect_grep 'is no commit here'
