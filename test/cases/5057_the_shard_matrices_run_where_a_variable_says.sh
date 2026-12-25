# majordomus-covers: none
# The shard matrices run where a repository variable says (I5074, evidence
# shard_runner_is_a_variable_case).
#
# Master's validate 47286602327 (2026-12-05) spent 741 of its 912 job-minutes in five Linux
# matrices: suite-shard 334, interaction-probe-shard 133, ui-shard 117, rust 114 and
# site-probe-shard 43. The ci verdict already runs where vars.MJ_AGGREGATE_RUNNER points
# (I4532's era); these matrices now read vars.MJ_SHARD_RUNNER the same way, so the owner can
# move the minutes to the repository's own runner by setting one variable, and unset it to
# come back. This case reads validate.yml (MJ_5057_VALIDATE_YML overrides it) and holds:
#
#   1  every Linux matrix job whose runner is not chosen by its own matrix runs on exactly the
#      shard expression: a fork's pull request on ubuntu-latest, otherwise
#      vars.MJ_SHARD_RUNNER, otherwise ubuntu-latest — so unset, nothing moves. Derived from
#      the workflow, not from a list, so a new Linux matrix cannot be added without it.
#      The rust lanes alone read vars.MJ_RUST_RUNNER before it, so they can leave a host
#      whose memory two of them exhaust; unset, they run with the shards
#   2  the jobs that read the variable are exactly the five named below, each a matrix job,
#      plus ui-checks (owner order 2026-12-10: it runs with the UI shards), the one non-matrix
#      reader;
#      the install matrix (ubuntu-latest and macos-latest from matrix.runner, proving the
#      published installer on clean hosted runners) and the macOS jobs (bench, macos) never
#      read it: a self-hosted Linux label cannot stand in for them
#   3  the ci aggregate still runs on vars.MJ_AGGREGATE_RUNNER behind the same fork guard, and
#      does not read the shard variable
#   4  each of those holds is refused on a mutated copy: a shard without the fork guard, a
#      shard whose fallback is not ubuntu-latest, a new matrix job left on a plain runner, a
#      macOS job reading the variable, and a ci job moved to the shard variable
#   5  pages.yml's publication jobs (owed, rustdoc, ui-snapshot, deploy) run on exactly
#      vars.MJ_PAGES_RUNNER, otherwise ubuntu-latest, with no fork guard because the
#      workflow has no pull_request trigger (owner decision 2026-12-09, "Deploys and PR
#      shards"); one of them back on a plain runner, or a pull_request trigger added, is refused
#   6  the shards' fan-ins (suite, site-probe, interactions, ui, evidence) run on the fork
#      guard, then vars.MJ_FANIN_RUNNER, then the runner the plan chose for the first wave
#      (I4242), and no other job reads that variable (I5288); a fan-in without the guard, one
#      falling back to lundra or straight to ubuntu-latest, one that asks the plan before the
#      variable, one back on a plain runner and another job reading the variable are each refused
. "$ROOT/test/lib.sh"

SHARDS="suite-shard rust site-probe-shard interaction-probe-shard ui-shard"
# the one job outside the matrices that follows the shards (owner order 2026-12-10)
SINGLES="ui-checks"
GUARD="github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name != github.repository && 'ubuntu-latest'"
SHARD_EXPR="\${{ $GUARD || vars.MJ_SHARD_RUNNER || 'ubuntu-latest' }}"
RUST_EXPR="\${{ $GUARD || vars.MJ_RUST_RUNNER || vars.MJ_SHARD_RUNNER || 'ubuntu-latest' }}"
# the aggregate falls back to the runner the plan chose (I4242), never to the shard variable
AGG_EXPR="\${{ $GUARD || vars.MJ_AGGREGATE_RUNNER || fromJSON(needs.plan.outputs.runner || '\"ubuntu-latest\"') }}"

# job name, matrix (1 or 0) and runs-on of every job, one tab-separated line each
jobs_of() {
  awk '
    /^jobs:/ { in_jobs = 1; next }
    in_jobs && /^[^ #]/ { in_jobs = 0 }
    !in_jobs { next }
    /^  [a-zA-Z0-9_-]+:$/ { if (job != "") print job "\t" m "\t" r; job = $1; sub(/:$/, "", job); m = 0; r = ""; next }
    /^    strategy:$/ { m = 1 }
    /^    runs-on: / { r = $0; sub(/^    runs-on: /, "", r) }
    END { if (job != "") print job "\t" m "\t" r }
  ' "$1"
}

holds() {
  local v="${MJ_5057_VALIDATE_YML:-$ROOT/.github/workflows/validate.yml}" rows job m r n want
  [ -f "$v" ] || { echo "    no workflow at $v"; return 1; }
  rows="$(jobs_of "$v")"
  [ -n "$rows" ] || { echo "    no jobs read from $v"; return 1; }
  # 1. every matrix job not running on its own matrix's runner carries the shard expression
  while IFS="$(printf '\t')" read -r job m r; do
    [ "$m" = 1 ] || continue
    case "$r" in *'matrix.'*) continue ;; esac
    # the sharded macOS jobs (I5381): a Linux label cannot stand in for them, which 2 holds
    [ "$r" = macos-latest ] && continue
    want="$SHARD_EXPR"; [ "$job" = rust ] && want="$RUST_EXPR"
    [ "$r" = "$want" ] || { echo "    matrix job $job runs on '$r', not on the shard expression '$want'"; return 1; }
  done <<<"$rows"
  # 2. exactly the five read the variable, each a matrix job; nothing on macOS does
  n=0
  while IFS="$(printf '\t')" read -r job m r; do
    case "$r" in *MJ_SHARD_RUNNER*) ;; *) continue ;; esac
    case " $SINGLES " in *" $job "*)
      [ "$r" = "$SHARD_EXPR" ] || { echo "    $job runs on '$r', not on the shard expression '$SHARD_EXPR'"; return 1; }
      continue ;;
    esac
    case " $SHARDS " in *" $job "*) ;; *) echo "    $job reads vars.MJ_SHARD_RUNNER and is not one of the shard matrices ($SHARDS) or $SINGLES"; return 1 ;; esac
    [ "$m" = 1 ] || { echo "    $job reads vars.MJ_SHARD_RUNNER and is not a matrix job"; return 1; }
    n=$((n + 1))
  done <<<"$rows"
  for job in $SHARDS; do
    grep -q "^$job	" <<<"$rows" || { echo "    the shard matrix $job is gone from $v; its minutes moved, so this case's list must follow"; return 1; }
  done
  [ "$n" = 5 ] || { echo "    $n jobs read vars.MJ_SHARD_RUNNER, not the five shard matrices"; return 1; }
  for job in $SINGLES; do
    r="$(awk -F'\t' -v j="$job" '$1 == j { print $3 }' <<<"$rows")"
    [ "$r" = "$SHARD_EXPR" ] || { echo "    $job runs on '$r', not on the shard expression '$SHARD_EXPR'"; return 1; }
  done
  if grep -qE "^(install|bench|macos)	.*MJ_SHARD_RUNNER" <<<"$rows"; then
    echo "    a macOS or install job reads vars.MJ_SHARD_RUNNER; a self-hosted Linux label cannot stand in for it"; return 1
  fi
  # 3. the aggregate keeps its own variable and guard
  r="$(awk -F'\t' '$1 == "ci" { print $3 }' <<<"$rows")"
  [ "$r" = "$AGG_EXPR" ] || { echo "    the ci job runs on '$r', not on '$AGG_EXPR'"; return 1; }
  return 0
}

holds || exit 1
V="$ROOT/.github/workflows/validate.yml"

# 4. each hold refuses a mutated copy
refused() { # <label> <copy>
  if MJ_5057_VALIDATE_YML="$2" holds >/dev/null; then
    echo "    a copy with $1 was accepted"; exit 1
  fi
}
# a shard without the fork guard: a fork's pull request would reach the repository's machines
awk '/^  rust:$/{f=1} f && /^    runs-on: /{print "    runs-on: ${{ vars.MJ_SHARD_RUNNER || '"'"'ubuntu-latest'"'"' }}"; f=0; next} {print}' "$V" > "$T/no-guard.yml"
refused "the rust lanes' fork guard removed" "$T/no-guard.yml"
# the rust lanes no longer following the shards when their own variable is unset
awk '/^  rust:$/{f=1} f && /^    runs-on: /{sub(/vars.MJ_SHARD_RUNNER \|\| /, ""); f=0} {print}' "$V" > "$T/rust-alone.yml"
cmp -s "$V" "$T/rust-alone.yml" && { echo "    the rust fallback mutation changed nothing"; exit 1; }
refused "the rust lanes not falling back to the shard variable" "$T/rust-alone.yml"
# a browser matrix reading the rust variable: it would follow the lanes off the shards' host
awk '/^  ui-shard:$/{f=1} f && /^    runs-on: /{sub(/vars.MJ_SHARD_RUNNER/, "vars.MJ_RUST_RUNNER || vars.MJ_SHARD_RUNNER"); f=0} {print}' "$V" > "$T/ui-rust.yml"
cmp -s "$V" "$T/ui-rust.yml" && { echo "    the ui mutation changed nothing"; exit 1; }
refused "the ui shards reading the rust variable" "$T/ui-rust.yml"
# a shard whose fallback is not hosted: unset, it would no longer run where it ran
awk '/^  suite-shard:$/{f=1} f && /^    runs-on: /{sub(/vars.MJ_SHARD_RUNNER \|\| .ubuntu-latest./, "vars.MJ_SHARD_RUNNER || '"'"'lundra'"'"'"); f=0} {print}' "$V" > "$T/fallback.yml"
cmp -s "$V" "$T/fallback.yml" && { echo "    the fallback mutation changed nothing"; exit 1; }
refused "the suite shards falling back to lundra" "$T/fallback.yml"
# a new Linux matrix job left on a plain hosted runner
{ cat "$V"; printf '  extra-shard:\n    strategy:\n      matrix:\n        shard: [1, 2]\n    runs-on: ubuntu-latest\n    steps:\n      - run: true\n'; } > "$T/new-matrix.yml"
refused "a new matrix job on a plain runner" "$T/new-matrix.yml"
# a macOS job reading the variable
awk '/^  macos:$/{f=1} f && /^    runs-on: /{print "    runs-on: ${{ vars.MJ_SHARD_RUNNER || '"'"'macos-latest'"'"' }}"; f=0; next} {print}' "$V" > "$T/macos.yml"
refused "the macos job reading the shard variable" "$T/macos.yml"
# the aggregate moved to the shard variable
awk '/^  ci:$/{f=1} f && /^    runs-on: /{sub(/MJ_AGGREGATE_RUNNER/, "MJ_SHARD_RUNNER"); f=0} {print}' "$V" > "$T/ci.yml"
cmp -s "$V" "$T/ci.yml" && { echo "    the ci mutation changed nothing"; exit 1; }
refused "the ci job on the shard variable" "$T/ci.yml"
# ui-checks without the fork guard: a fork's pull request would reach the repository's machines
awk '/^  ui-checks:$/{f=1} f && /^    runs-on: /{print "    runs-on: ${{ vars.MJ_SHARD_RUNNER || '"'"'ubuntu-latest'"'"' }}"; f=0; next} {print}' "$V" > "$T/ui-checks.yml"
cmp -s "$V" "$T/ui-checks.yml" && { echo "    the ui-checks mutation changed nothing"; exit 1; }
refused "ui-checks without the fork guard" "$T/ui-checks.yml"
# ui-checks back on a plain hosted runner: the owner's routing would silently stop applying
awk '/^  ui-checks:$/{f=1} f && /^    runs-on: /{print "    runs-on: ubuntu-latest"; f=0; next} {print}' "$V" > "$T/ui-checks-plain.yml"
refused "ui-checks on a plain runner" "$T/ui-checks-plain.yml"
# 5. the publication jobs of pages.yml run where vars.MJ_PAGES_RUNNER says. pages.yml runs on
# a push to master, the schedule and a dispatch, never on a pull request, so it runs no
# pull request's code and needs no fork guard; a pull_request trigger would end that.
PAGES_JOBS="owed rustdoc ui-snapshot deploy"
PAGES_EXPR="\${{ vars.MJ_PAGES_RUNNER || 'ubuntu-latest' }}"
pages_holds() {
  local p="${MJ_5057_PAGES_YML:-$ROOT/.github/workflows/pages.yml}" rows job r
  [ -f "$p" ] || { echo "    no workflow at $p"; return 1; }
  if awk '/^jobs:/ { exit } { print }' "$p" | grep -qE '^  pull_request(_target)?:'; then
    echo "    pages.yml runs on pull requests, so vars.MJ_PAGES_RUNNER would need a fork guard"
    return 1
  fi
  rows="$(jobs_of "$p")"
  for job in $PAGES_JOBS; do
    r="$(awk -F'\t' -v j="$job" '$1 == j { print $3 }' <<<"$rows")"
    [ "$r" = "$PAGES_EXPR" ] || { echo "    pages job $job runs on '$r', not on '$PAGES_EXPR'"; return 1; }
  done
  return 0
}
pages_holds || exit 1
P="$ROOT/.github/workflows/pages.yml"
pages_refused() { # <label> <copy>
  if MJ_5057_PAGES_YML="$2" pages_holds >/dev/null; then
    echo "    a pages.yml copy with $1 was accepted"; exit 1
  fi
}
awk '/^  deploy:$/{f=1} f && /^    runs-on: /{print "    runs-on: ubuntu-latest"; f=0; next} {print}' "$P" > "$T/pages-plain.yml"
cmp -s "$P" "$T/pages-plain.yml" && { echo "    the pages deploy mutation changed nothing"; exit 1; }
pages_refused "the deploy job back on a plain runner" "$T/pages-plain.yml"
awk '{print} /^on:$/{print "  pull_request:"}' "$P" > "$T/pages-pr.yml"
pages_refused "a pull_request trigger" "$T/pages-pr.yml"
# 6. the fan-ins of the shards run where vars.MJ_FANIN_RUNNER says (I5288): suite, site-probe,
# interactions, ui and evidence only join and judge what their shards uploaded, so they carry
# the shards' fork guard and fall back to the planned runner, and no other job reads the variable
FANINS="suite site-probe interactions ui evidence"
FANIN_EXPR="\${{ $GUARD || vars.MJ_FANIN_RUNNER || fromJSON(needs.plan.outputs.runner || '\"ubuntu-latest\"') }}"
fanin_holds() {
  local v="${MJ_5057_VALIDATE_YML:-$ROOT/.github/workflows/validate.yml}" rows job m r n=0
  rows="$(jobs_of "$v")"
  for job in $FANINS; do
    r="$(awk -F'\t' -v j="$job" '$1 == j { print $3 }' <<<"$rows")"
    [ "$r" = "$FANIN_EXPR" ] || { echo "    fan-in $job runs on '$r', not on '$FANIN_EXPR'"; return 1; }
  done
  while IFS="$(printf '\t')" read -r job m r; do
    case "$r" in *MJ_FANIN_RUNNER*) n=$((n + 1)) ;; *) continue ;; esac
    case " $FANINS " in *" $job "*) ;; *) echo "    $job reads vars.MJ_FANIN_RUNNER and is not one of the fan-ins ($FANINS)"; return 1 ;; esac
  done <<<"$rows"
  [ "$n" = 5 ] || { echo "    $n jobs read vars.MJ_FANIN_RUNNER, not the five fan-ins"; return 1; }
  return 0
}
fanin_holds || exit 1
fanin_refused() { # <label> <copy>
  if MJ_5057_VALIDATE_YML="$2" fanin_holds >/dev/null; then
    echo "    a copy with $1 was accepted"; exit 1
  fi
}
awk '/^  interactions:$/{f=1} f && /^    runs-on: /{print "    runs-on: ${{ vars.MJ_FANIN_RUNNER || '"'"'ubuntu-latest'"'"' }}"; f=0; next} {print}' "$V" > "$T/fanin-no-guard.yml"
fanin_refused "the interactions fan-in's fork guard removed" "$T/fanin-no-guard.yml"
awk '/^  evidence:$/{f=1} f && /^    runs-on: /{sub(/vars.MJ_FANIN_RUNNER \|\| fromJSON.*\)/, "vars.MJ_FANIN_RUNNER || '"'"'lundra'"'"'"); f=0} {print}' "$V" > "$T/fanin-fallback.yml"
cmp -s "$V" "$T/fanin-fallback.yml" && { echo "    the fan-in fallback mutation changed nothing"; exit 1; }
fanin_refused "the evidence fan-in falling back to lundra" "$T/fanin-fallback.yml"
# the order is the variable, then the plan: either other order is refused
awk '/^  suite:$/{f=1} f && /^    runs-on: /{sub(/vars.MJ_FANIN_RUNNER \|\| fromJSON.*\)/, "fromJSON(needs.plan.outputs.runner) || vars.MJ_FANIN_RUNNER"); f=0} {print}' "$V" > "$T/fanin-plan-first.yml"
cmp -s "$V" "$T/fanin-plan-first.yml" && { echo "    the fan-in order mutation changed nothing"; exit 1; }
fanin_refused "the suite fan-in asking the plan before the variable" "$T/fanin-plan-first.yml"
awk '/^  site-probe:$/{f=1} f && /^    runs-on: /{sub(/fromJSON.*\) \}\}/, "'"'"'ubuntu-latest'"'"' }}"); f=0} {print}' "$V" > "$T/fanin-no-plan.yml"
cmp -s "$V" "$T/fanin-no-plan.yml" && { echo "    the fan-in planned-runner mutation changed nothing"; exit 1; }
fanin_refused "the site-probe fan-in skipping the planned runner" "$T/fanin-no-plan.yml"
awk '/^  ui:$/{f=1} f && /^    runs-on: /{print "    runs-on: ubuntu-latest"; f=0; next} {print}' "$V" > "$T/fanin-plain.yml"
fanin_refused "the ui fan-in back on a plain runner" "$T/fanin-plain.yml"
awk '/^  cockpit:$/{f=1} f && /^    runs-on: /{sub(/ubuntu-latest/, "${{ vars.MJ_FANIN_RUNNER || '"'"'ubuntu-latest'"'"' }}"); f=0} {print}' "$V" > "$T/fanin-extra.yml"
cmp -s "$V" "$T/fanin-extra.yml" && { echo "    the cockpit mutation changed nothing"; exit 1; }
fanin_refused "the cockpit job reading the fan-in variable" "$T/fanin-extra.yml"
exit 0
