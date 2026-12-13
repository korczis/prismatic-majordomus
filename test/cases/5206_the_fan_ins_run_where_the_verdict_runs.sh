# majordomus-covers: none
# The fan-ins run where the ci verdict runs (I5163, evidence fan_ins_run_where_the_verdict_runs_case).
#
# Over the 112 validate runs of 2026-12-10..12 the jobs that only join the shards' reports
# (suite, site-probe, interactions, ui) and record the run (evidence), 0.3-1.3 minutes of work
# each, waited a median 9-51 minutes for a hosted runner after every shard had passed, and a
# green run's verdict arrived a median 18 and at most 246 minutes after its last real job. The
# ci verdict already runs where vars.MJ_AGGREGATE_RUNNER points (case 26); the fan-ins now read
# the same variable, so one setting moves the run's whole tail off the hosted queue and unset
# nothing moves. This case reads validate.yml (MJ_5206_VALIDATE_YML overrides it) and holds:
#
#   1  every job that is not a matrix and needs a shard matrix (a matrix job on the shard
#      expression of case 5057) runs on exactly the aggregate expression: a fork's pull
#      request on ubuntu-latest, otherwise vars.MJ_AGGREGATE_RUNNER, otherwise the runner the
#      plan chose (I4242), ubuntu-latest when the plan chose none.
#      Derived from the workflow, not from a list, so a new fan-in cannot be added without it
#   2  those are the only jobs that read vars.MJ_AGGREGATE_RUNNER: a job that builds or drives
#      a browser (site, ui-checks, the shards) never follows it to a runner sized for joins
#   3  the jobs are the six this change measured (suite, site-probe, interactions, ui,
#      evidence, ci), so a fan-in that silently stops being one is told
#   4  the ui fan-in, whose union is a Node module, sets Node up on a self-hosted runner before
#      the union, since a runner's service need not carry Node on its PATH
#   5  each of those holds is refused on a mutated copy
. "$ROOT/test/lib.sh"

FANINS="ci evidence interactions site-probe suite ui"
GUARD="github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name != github.repository && 'ubuntu-latest'"
SHARD_EXPR="\${{ $GUARD || vars.MJ_SHARD_RUNNER || 'ubuntu-latest' }}"
AGG_EXPR="\${{ $GUARD || vars.MJ_AGGREGATE_RUNNER || fromJSON(needs.plan.outputs.runner || '\"ubuntu-latest\"') }}"

# name, matrix (1 or 0), runs-on and needs (space-separated) of every job, one line each
jobs_of() {
  awk '
    function out() { if (job != "") print job "\t" m "\t" r "\t" n }
    /^jobs:/ { in_jobs = 1; next }
    in_jobs && /^[^ #]/ { in_jobs = 0 }
    !in_jobs { next }
    /^  [a-zA-Z0-9_-]+:$/ { out(); job = $1; sub(/:$/, "", job); m = 0; r = ""; n = ""; next }
    /^    strategy:$/ { m = 1 }
    /^    runs-on: / { r = $0; sub(/^    runs-on: /, "", r) }
    /^    needs: / { n = $0; sub(/^    needs: /, "", n); gsub(/[][,]/, " ", n); gsub(/  +/, " ", n); sub(/^ /, "", n); sub(/ $/, "", n) }
    END { out() }
  ' "$1"
}

# the steps of one job, as the workflow writes them
job_block() { awk -v j="  $2:" '$0 == j {f=1; next} f && /^  [a-zA-Z0-9_-]+:$/ {f=0} f' "$1"; }

holds() {
  local v="${MJ_5206_VALIDATE_YML:-$ROOT/.github/workflows/validate.yml}" rows shards job m r n dep fanins blk
  [ -f "$v" ] || { echo "    no workflow at $v"; return 1; }
  rows="$(jobs_of "$v")"
  [ -n "$rows" ] || { echo "    no jobs read from $v"; return 1; }
  shards="$(awk -F'\t' -v e="$SHARD_EXPR" '$2 == 1 && $3 == e { print $1 }' <<<"$rows" | tr '\n' ' ')"
  [ -n "$shards" ] || { echo "    no matrix job of $v runs on the shard expression"; return 1; }
  # 1. every non-matrix job that needs a shard matrix runs on the aggregate expression
  fanins=""
  while IFS="$(printf '\t')" read -r job m r n; do
    [ "$m" = 0 ] || continue
    for dep in $n; do
      case " $shards " in *" $dep "*)
        [ "$r" = "$AGG_EXPR" ] || { echo "    $job joins the shard matrix $dep and runs on '$r', not on '$AGG_EXPR'"; return 1; }
        fanins="$fanins $job"; break ;;
      esac
    done
  done <<<"$rows"
  # 2. nothing else reads the aggregate's variable
  while IFS="$(printf '\t')" read -r job m r n; do
    case "$r" in *MJ_AGGREGATE_RUNNER*) ;; *) continue ;; esac
    case "$fanins " in *" $job "*) ;; *) echo "    $job reads vars.MJ_AGGREGATE_RUNNER and joins no shard matrix; the variable names a runner sized for joins"; return 1 ;; esac
  done <<<"$rows"
  # 3. the six this change measured
  fanins="$(printf '%s\n' $fanins | LC_ALL=C sort | tr '\n' ' ')"
  [ "$fanins" = "$FANINS " ] || { echo "    the fan-ins are '$fanins', not the measured '$FANINS'"; return 1; }
  # 4. the ui union is Node: set up on a self-hosted runner before it runs
  blk="$(job_block "$v" ui)"
  awk '
    /^      - if: runner.environment == .self-hosted.$/ { g = NR }
    /^        uses: actions\/setup-node@/ && g == NR - 1 { node = NR }
    /scripts\/ui union/ { if (node) ok = 1; exit }
    END { exit ok ? 0 : 1 }
  ' <<<"$blk" || { echo "    the ui fan-in runs scripts/ui union without setting Node up on a self-hosted runner first"; return 1; }
  return 0
}

holds || exit 1
V="$ROOT/.github/workflows/validate.yml"

# 5. each hold refuses a mutated copy
refused() { # <label> <copy>
  if MJ_5206_VALIDATE_YML="$2" holds >/dev/null; then
    echo "    a copy with $1 was accepted"; exit 1
  fi
}
runs_on_of() { # <job> <replacement line> <out>: the job's runs-on replaced
  awk -v j="  $1:" -v l="$2" '$0 == j {f=1} f && /^    runs-on: / {print l; f=0; next} {print}' "$V" > "$3"
  cmp -s "$V" "$3" && { echo "    the mutation of $1 changed nothing"; exit 1; }
  return 0
}
# a fan-in back on a hosted runner: it would queue behind the builds again
runs_on_of suite "    runs-on: ubuntu-latest" "$T/hosted.yml"
refused "the suite's union back on ubuntu-latest" "$T/hosted.yml"
# a fan-in without the fork guard: a fork's pull request would reach the repository's machines
runs_on_of ui "    runs-on: \${{ vars.MJ_AGGREGATE_RUNNER || 'ubuntu-latest' }}" "$T/no-guard.yml"
refused "the ui fan-in's fork guard removed" "$T/no-guard.yml"
# a job that builds the site reading the aggregate's variable
runs_on_of site "    runs-on: $AGG_EXPR" "$T/site.yml"
refused "the site build on the aggregate's runner" "$T/site.yml"
# a new fan-in of a shard matrix left on a hosted runner
{ cat "$V"; printf '  extra-union:\n    needs: [plan, suite-shard]\n    runs-on: ubuntu-latest\n    steps:\n      - run: true\n'; } > "$T/new-fanin.yml"
refused "a new fan-in on a hosted runner" "$T/new-fanin.yml"
# the ui union without Node on a self-hosted runner
awk '$0 == "  ui:" {f=1} f && /^      - if: runner.environment == .self-hosted.$/ {skip=4} skip > 0 {skip--; next} {print}' "$V" > "$T/no-node.yml"
cmp -s "$V" "$T/no-node.yml" && { echo "    the Node mutation changed nothing"; exit 1; }
refused "the ui union without Node set up" "$T/no-node.yml"
exit 0
