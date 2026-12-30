# majordomus-covers: none
# The plan job decides the runner of every other Linux job of a validate run (I4242).
#
# The repository's own machines (vars.MJ_RUNNER, e.g. lundra) are the first wave, and a
# pull request from a fork must never reach them: the repository is public and they are
# machines of the fleet. What must stay true, each a line somebody could change without
# meaning to change this:
#
#   1  the plan job runs on ubuntu-latest unless vars.MJ_PLAN_RUNNER names a runner, behind
#      the fork guard, so a verdict is planned while the pool is offline once the variable is
#      unset (owner order 2026-12-10); a plan without the guard or the hosted default fails;
#   2  the first wave (FIRST below) takes
#      `fromJSON(needs.plan.outputs.runner || '"ubuntu-latest"')`, so a failed plan still
#      lets `ci` report, and the five unions of the shards read vars.MJ_FANIN_RUNNER before it; every other Linux job stays on ubuntu-latest. The first wave is the
#      jobs that run once beside the critical path (plan -> build -> the suite and ui shards
#      -> suite -> evidence -> ci) or are its cheap unions: three runners of one machine
#      serialise a full run's thirty jobs into hours (run 40407809503), while the shards run
#      twenty at once on GitHub-hosted runners. structure is not of it: its gates took 3214 s
#      on lundra-3 against 36-48 minutes hosted, past the job's bound (run 40613243708);
#   3  the plan's runner step sends a fork's pull request to ubuntu-latest whatever the
#      variable says, a same-repository one and a push to the chosen pool, and an unset or
#      unreadable choice to ubuntu-latest;
#   4  every first-wave job is given Node on a self-hosted runner (setup-site, or a
#      setup-node step guarded by runner.environment): a GitHub-hosted image carries node and
#      the pool need not, so a job that assumed it failed on lundra (`scripts/ui: node:
#      command not found`, structure, run 40416931397).
#
# Read from the tracked workflow with awk and the step's own script run under bash;
# nothing is built, nothing reaches the network.
. "$ROOT/test/lib.sh"
W="$ROOT/.github/workflows/validate.yml"
[ -f "$W" ] || { echo "    .github/workflows/validate.yml is missing"; exit 1; }
EXPR="\${{ fromJSON(needs.plan.outputs.runner || '\"ubuntu-latest\"') }}"
# ci, the verdict, may instead run where the owner points vars.MJ_AGGREGATE_RUNNER (master's
# own rule since 2026-11-02, kept by the trial merge); a fork's pull request is hosted either way
CI_EXPR="\${{ github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name != github.repository && 'ubuntu-latest' || vars.MJ_AGGREGATE_RUNNER || fromJSON(needs.plan.outputs.runner || '\"ubuntu-latest\"') }}"
# a shard matrix may run where the owner points vars.MJ_SHARD_RUNNER (I5074, d2118632424 on
# master); a fork's pull request is hosted either way
SHARD_EXPR="\${{ github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name != github.repository && 'ubuntu-latest' || vars.MJ_SHARD_RUNNER || 'ubuntu-latest' }}"
# the rust matrix reads its own variable before the shards' (I5341)
RUST_EXPR="\${{ github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name != github.repository && 'ubuntu-latest' || vars.MJ_RUST_RUNNER || vars.MJ_SHARD_RUNNER || 'ubuntu-latest' }}"
# a union of the shards may run where the owner points vars.MJ_FANIN_RUNNER (I5288), and takes
# the planned runner while that is unset; a fork's pull request is hosted either way
FANIN_EXPR="${CI_EXPR/MJ_AGGREGATE_RUNNER/MJ_FANIN_RUNNER}"
FANINS=" suite evidence site-probe interactions ui "
# the plan job itself may run where the owner points vars.MJ_PLAN_RUNNER; it cannot read its own
# output, so it carries the guarded expression, never the planned runner
PLAN_EXPR="\${{ github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name != github.repository && 'ubuntu-latest' || vars.MJ_PLAN_RUNNER || 'ubuntu-latest' }}"
FIRST=" suite coverage evidence site-probe interactions ui cockpit mesh-lab pages ci "
# the build job runs on the Ubuntu of the mesh lab's image: the lab runs the executable it builds, and
# glibc is backward compatible, not forward (PR #3587). Read from the Dockerfile, so neither moves alone
LAB_OS="ubuntu-$(sed -n 's/^FROM ubuntu:\([0-9.][0-9.]*\).*/\1/p' "$ROOT/test/mesh-lab/Dockerfile" | head -n 1)"
[ "$LAB_OS" != ubuntu- ] || { echo "    test/mesh-lab/Dockerfile names no ubuntu release"; exit 1; }

# "<job>\t<runs-on>" for every job
runs_on() {
  awk '
    /^jobs:/ { injobs = 1; next }
    !injobs { next }
    /^  [a-z0-9_-]+:[ \t]*$/ { job = $0; gsub(/[ :\t]/, "", job); next }
    /^    runs-on:/ { v = $0; sub(/^    runs-on:[ \t]*/, "", v); printf "%s\t%s\n", job, v }' "$1"
}

# 1 and 2
fail=0
while IFS="$(printf '\t')" read -r job value; do
  case "$job:$value" in
    plan:*) [ "$value" = "$PLAN_EXPR" ] || { echo "    the plan job runs on '$value', not the guarded MJ_PLAN_RUNNER with its hosted default"; fail=1; } ;;
    ci:*) [ "$value" = "$CI_EXPR" ] || { echo "    the ci job runs on '$value', not the aggregate runner or the planned one"; fail=1; } ;;
    rust:*) [ "$value" = "$RUST_EXPR" ] || { echo "    the rust matrix runs on '$value', not its own variable, then the shards'"; fail=1; } ;;
    build:*) [ "$value" = "$LAB_OS" ] || { echo "    the build job runs on '$value', not the mesh lab image's $LAB_OS"; fail=1; } ;;
    *:macos-latest|*:'${{ matrix.runner }}') ;;
    *) case "$FANINS" in
         *" $job "*) [ "$value" = "$FANIN_EXPR" ] || { echo "    fan-in $job runs on '$value', not its own variable, then the planned runner"; fail=1; }; continue ;;
       esac
       case "$FIRST" in
         *" $job "*) [ "$value" = "$EXPR" ] || { echo "    first-wave job $job runs on '$value', not the planned runner"; fail=1; } ;;
         *) [ "$value" = ubuntu-latest ] || [ "$value" = "$SHARD_EXPR" ] || { echo "    job $job runs on '$value'; only the first wave takes the planned runner"; fail=1; } ;;
       esac ;;
  esac
done <<EOF
$(runs_on "$W")
EOF
[ "$(runs_on "$W" | wc -l)" -gt 10 ] || { echo "    fewer than ten jobs were read from the workflow"; fail=1; }
[ "$fail" = 0 ] || exit 1
echo "    the first wave takes the planned runner; every other job stays hosted or names its platform"
# 1 refuses a plan that lost its fork guard or its hosted default
plan_on() { runs_on "$1" | awk -F'\t' '$1 == "plan" { print $2 }'; }
awk '/^  plan:$/{f=1} f && /^    runs-on: /{print "    runs-on: ${{ vars.MJ_PLAN_RUNNER || '"'"'ubuntu-latest'"'"' }}"; f=0; next} {print}' "$W" > "$T/plan-no-guard.yml"
[ "$(plan_on "$T/plan-no-guard.yml")" != "$PLAN_EXPR" ] || { echo "    a plan without the fork guard was accepted"; exit 1; }
sed '/^  plan:$/,/^    runs-on:/ s/vars.MJ_PLAN_RUNNER || .ubuntu-latest./vars.MJ_PLAN_RUNNER || '"'"'lundra'"'"'/' "$W" > "$T/plan-lundra.yml"
cmp -s "$W" "$T/plan-lundra.yml" && { echo "    the plan fallback mutation changed nothing"; exit 1; }
[ "$(plan_on "$T/plan-lundra.yml")" != "$PLAN_EXPR" ] || { echo "    a plan falling back to lundra was accepted"; exit 1; }
[ "$(plan_on "$W")" = "$PLAN_EXPR" ] || { echo "    the plan expression is not the tracked one"; exit 1; }
echo "    the plan runs on MJ_PLAN_RUNNER behind the fork guard, hosted when it is unset"

# 4: "<job>" for every job given Node on a self-hosted runner
with_node() {
  awk '
    /^jobs:/ { injobs = 1; next }
    !injobs { next }
    /^  [a-z0-9_-]+:[ \t]*$/ { job = $0; gsub(/[ :\t]/, "", job); guard = 0; next }
    /^      - if: runner\.environment == .self-hosted.[ \t]*$/ { guard = 1; next }
    guard && /^        uses: actions\/setup-node@/ { print job; guard = 0; next }
    /^        uses: \.\/\.github\/actions\/setup-site[ \t]*$/ { print job; next }
    /^      - / { guard = 0 }' "$1" | LC_ALL=C sort -u
}
NODE=" $(with_node "$W" | tr '\n' ' ') "
for job in $FIRST; do
  case "$NODE" in
    *" $job "*) ;;
    *) echo "    first-wave job $job is not given Node on a self-hosted runner"; fail=1 ;;
  esac
done
[ "$fail" = 0 ] || exit 1
echo "    every first-wave job is given Node on a self-hosted runner"

# 3: the step's own script, out of the workflow
STEP="$(mktemp)"; OUT="$(mktemp)"
trap 'rm -f "$STEP" "$OUT"' EXIT
awk '
  /^      - id: runner[ \t]*$/ { instep = 1; next }
  instep && /^      - / { exit }
  instep && /^        run: \|/ { inrun = 1; next }
  inrun { l = $0; sub(/^          /, "", l); print l }' "$W" > "$STEP"
grep -q 'GITHUB_OUTPUT' "$STEP" || { echo "    the plan job has no runner step"; exit 1; }

planned() { # <event> <head repo> <choice> -> the runner the step writes
  : > "$OUT"
  EVENT="$1" HEAD_REPO="$2" CHOSEN="$3" GITHUB_REPOSITORY=korczis/prismatic-majordomus \
    GITHUB_OUTPUT="$OUT" GITHUB_STEP_SUMMARY=/dev/null bash "$STEP" >/dev/null
  sed -n 's/^runner=//p' "$OUT"
}

expect() { # <want> <event> <head repo> <choice>
  local got; got="$(planned "$2" "$3" "$4")"
  [ "$got" = "$1" ] || { echo "    $2 from '${3:-}' with '${4:-}' plans '$got', not '$1'"; exit 1; }
}

expect '"ubuntu-latest"' pull_request someone/fork lundra
expect '"ubuntu-latest"' pull_request '' lundra
expect '["self-hosted","lundra"]' pull_request korczis/prismatic-majordomus lundra
expect '["self-hosted","lundra"]' push '' lundra
expect '["self-hosted","lundra","X64"]' schedule '' '["self-hosted","lundra","X64"]'
expect '"ubuntu-latest"' push '' ''
expect '"ubuntu-latest"' push '' '[1,2]'
expect '"ubuntu-latest"' workflow_dispatch '' '[not json'
echo "    a fork stays hosted, the repository's own events reach the pool, a bad choice is hosted"
