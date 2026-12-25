# majordomus-covers: none
# The scheduled macos and bench jobs of validate are cut into parts that can finish (I5381).
#
# Only the schedule, a dispatch and a ci:full pull request run them, and from 2026-09-11 to
# 2026-12-24 every scheduled run ended with both cancelled at their job bounds: the whole suite
# ran in one macos job (110 min bound; run 51575364644 had reported 89 of 732 cases when it was
# cut) and every benchmark target in one bench job (25 min bound; 183 of more than 800). A job
# cut at its bound prints no case's reason, so what fails on macOS stayed unread too. Held here:
#
#   1  the macos matrix is the shards 1/N .. N/N and `crate`, each shard given to
#      MJ_TEST_SHARD, and the shards test/run.sh deals for it are the whole suite, each case once
#   2  the bench matrix is every transport `majordomus bench --transport` takes except `all`,
#      read from the command line's own declaration, and the check runs with it
#   3  every part writes artifacts of its own name: upload-artifact refuses a second of one name
#   4  both matrices cap how many parts are queued at once, four together: GitHub drops a macOS
#      job no runner takes for about an hour, as it did seven of eleven in run 51667938015
#   5  no case inherits the job's receipts file
#   6  the undivided jobs this replaces, a missing shard or transport, and an uncapped matrix are refused
. "$ROOT/test/lib.sh"
command -v awk >/dev/null 2>&1 || { echo "    awk is not installed"; exit 1; }
V="$ROOT/.github/workflows/validate.yml"
CLI="$ROOT/apps/majordomus-cli/src/cli.rs"
expect_file "$V"; expect_file "$CLI"

job_of() { awk -v j="  $2:" '$0 == j { f = 1; print; next } f && /^  [a-zA-Z0-9_-]+:$/ { exit } f' "$1"; }
# the values of one matrix key of a job, one per line
matrix_of() { sed -n "s/^        $1: \[\(.*\)\]\$/\1/p" | tr ',' '\n' | tr -d ' '; }
# the transports the command line takes, from its enum: the variants, lower case, without All
transports() {
  awk '/^pub enum TransportArg/ { f = 1; next } f && /^}/ { exit } f && /^    [A-Z][A-Za-z]*,/ { gsub(/[ ,]/, ""); print tolower($0) }' "$CLI" \
    | grep -vx all | LC_ALL=C sort
}

# the most parts of a job queued at once; 99 where nothing caps them
cap_of() { sed -n 's/^      max-parallel: \([0-9][0-9]*\)$/\1/p' | awk '{ n = $1 } END { print (n ? n : 99) }'; }

holds() { # <validate.yml>
  local mac bench parts n i want got
  mac="$(job_of "$1" macos)"; bench="$(job_of "$1" bench)"
  parts="$(printf '%s\n' "$mac" | matrix_of part)"
  n="$(printf '%s\n' "$parts" | grep -c '^[0-9][0-9]*/[0-9][0-9]*$' || true)"
  [ "$n" -gt 1 ] || { echo "    the macos job is not a matrix of shards"; return 1; }
  want="$(i=1; while [ "$i" -le "$n" ]; do echo "$i/$n"; i=$((i + 1)); done; echo crate)"
  [ "$parts" = "$want" ] || { echo "    the macos parts are not 1/$n .. $n/$n and crate: $(printf '%s ' $parts)"; return 1; }
  printf '%s\n' "$mac" | grep -qF 'MJ_TEST_SHARD: ${{ matrix.part }}' \
    || { echo "    the macos suite step does not run its own part"; return 1; }
  want="$(transports)"
  [ "$(printf '%s\n' "$want" | grep -c .)" -gt 1 ] || { echo "    no transports read from $CLI"; return 1; }
  got="$(printf '%s\n' "$bench" | matrix_of transport | LC_ALL=C sort)"
  [ "$got" = "$want" ] || { echo "    the bench parts ($(printf '%s ' $got)) are not the transports of the command line ($(printf '%s ' $want))"; return 1; }
  printf '%s\n' "$bench" | grep -qF -- '--transport ${{ matrix.transport }}' \
    || { echo "    the bench step does not measure its own transport"; return 1; }
  got=$(( $(printf '%s\n' "$mac" | cap_of) + $(printf '%s\n' "$bench" | cap_of) ))
  [ "$got" -le 4 ] || { echo "    the macos and bench matrices queue more than four macOS jobs at once"; return 1; }
  printf '%s\n' "$mac" | grep -qF 'run: env -u MJ_CI_RECEIPTS bash test/run.sh' \
    || { echo "    the macos suite hands its cases the job's receipts file"; return 1; }
  printf '%s\n%s\n' "$mac" "$bench" | awk '/^ *name: ci-/ && !/matrix\.|strategy\.job-index/ { print "    a part uploads an artifact under a shared name:" $0; bad = 1 } END { exit bad }'
}
holds "$V" || exit 1

# 1. the parts are the suite: the runner deals each one, and nothing runs
n="$(job_of "$V" macos | matrix_of part | grep -c /)"
i=1; : > dealt
while [ "$i" -le "$n" ]; do
  MJ_TEST_LIST=1 MJ_TEST_JOBS=3 MJ_TEST_SHARD="$i/$n" bash "$ROOT/test/run.sh" >> dealt || exit 1
  i=$((i + 1))
done
for c in "$ROOT"/test/cases/*.sh; do basename "$c" .sh; done | LC_ALL=C sort > suite
LC_ALL=C sort dealt | cmp -s - suite || { echo "    the $n macos shards are not the suite, each case once"; exit 1; }

# 6. what it refuses
refused() { # <label> <copy>
  cmp -s "$V" "$2" && { echo "    the mutation did not apply: $1"; exit 1; }
  if holds "$2" >/dev/null; then echo "    a copy with $1 was accepted"; exit 1; fi
}
sed '/^        part: \[/d; s/MJ_TEST_SHARD: ${{ matrix.part }}//' "$V" > undivided.yml
refused "the whole suite in one macos job" undivided.yml
sed 's|^\(        part: \[\)1/[0-9]*, |\1|' "$V" > gap.yml
refused "the first macos shard missing" gap.yml
sed '/^        transport: \[/d; s/ --transport ${{ matrix.transport }}//' "$V" > one-bench.yml
refused "every benchmark target in one bench job" one-bench.yml
sed 's/^\(        transport: \[.*\), http\]/\1]/' "$V" > no-http.yml
refused "a transport nothing measures" no-http.yml
sed 's/ci-metrics-macos-${{ strategy.job-index }}/ci-metrics-macos/' "$V" > shared.yml
refused "every part uploading one artifact name" shared.yml
sed '/^      max-parallel: 3$/d' "$V" > uncapped.yml
refused "every macos part queued at once" uncapped.yml
sed 's/env -u MJ_CI_RECEIPTS bash/bash/' "$V" > receipts.yml
refused "the cases inheriting the receipts file" receipts.yml
echo "    $n macos shards and the crate's suites, one bench job per transport, and the undivided jobs are refused"
