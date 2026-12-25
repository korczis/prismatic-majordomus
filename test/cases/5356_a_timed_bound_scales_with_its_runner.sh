# majordomus-covers: script:scripts/ci/timed
# A timed step's bound is multiplied by MJ_CI_BOUND_SCALE (I5257), so a job on a self-hosted
# runner that runs at 1.6-2x hosted time is not stopped by a bound measured on a hosted one.
#
# On 2026-12-15/16, with vars.MJ_SHARD_RUNNER=lundra, ui-shard (1)-(3) of master's run
# 49553197892 were stopped at exit 124 by bounds of 2400 s and 2100 s that their hosted runs
# meet in 23-36 min. validate.yml's ui-shard sets MJ_CI_BOUND_SCALE=2 where its runs-on resolves
# to a self-hosted label and raises its timeout-minutes to hold the scaled bounds.
#
#   1  no scale: a 2 s command under --bound 1 is stopped, exit 124, and names the 1 s bound
#   2  MJ_CI_BOUND_SCALE=3: the same command finishes inside the 3 s bound, exit 0
#   3  a scale that is not a positive whole number is refused, exit 2, before anything runs
#   4  validate.yml's ui-shard sets MJ_CI_BOUND_SCALE, and step-bound-check still holds
. "$ROOT/test/lib.sh"

fail() { printf '    %s\n' "$*"; exit 1; }
unset MJ_CI_BOUND_SCALE   # a job that sets it for its own steps must not scale step 1 here
command -v timeout >/dev/null 2>&1 || skip "no timeout(1) on this host"
timed="$ROOT/scripts/ci/timed"

status=0
"$timed" --bound 1 gate step rows.tsv sleep 2 2>err.txt || status=$?
[ "$status" = 124 ] || fail "1: unscaled --bound 1 over sleep 2 exited $status, expected 124"
grep -q "stopped at its 1s bound" err.txt || fail "1: the message does not name the 1 s bound: $(cat err.txt)"

status=0
MJ_CI_BOUND_SCALE=3 "$timed" --bound 1 gate step rows.tsv sleep 2 2>err.txt || status=$?
[ "$status" = 0 ] || fail "2: MJ_CI_BOUND_SCALE=3 --bound 1 over sleep 2 exited $status, expected 0"

for bad in 0 x 1.5 -2; do
  status=0
  MJ_CI_BOUND_SCALE=$bad "$timed" --bound 1 gate step rows.tsv touch ran 2>err.txt || status=$?
  [ "$status" = 2 ] || fail "3: MJ_CI_BOUND_SCALE=$bad exited $status, expected 2"
  [ ! -e ran ] || fail "3: MJ_CI_BOUND_SCALE=$bad ran the command"
done

awk '/^  ui-shard:/{f=1; next} f && /^  [a-z]/{f=0} f && /^      MJ_CI_BOUND_SCALE:/{found=1} END{exit !found}' \
  "$ROOT/.github/workflows/validate.yml" || fail "4: validate.yml's ui-shard does not set MJ_CI_BOUND_SCALE"
bash "$ROOT/scripts/ci/step-bound-check" "$ROOT/.github/workflows/validate.yml" >sb.txt 2>&1 \
  || fail "4: step-bound-check refuses validate.yml: $(tail -3 sb.txt)"
echo "ok: a timed bound scales with MJ_CI_BOUND_SCALE, and ui-shard scales its own"
