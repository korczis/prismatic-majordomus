# majordomus-exclusive: compares measured durations with thresholds; a busy pool would add the noise it refuses
# majordomus-covers: bench
# majordomus-negative: bench
#
# The regression gate: --check runs fresh and compares p50, p95 and p99 per target and mode
# against the baseline with the policy's fractions; a regression is a FAIL naming the metric,
# both values and the threshold, and exit 10; no baseline is 12; a baseline of another schema
# is not comparable and exits 15 rather than producing a number; a target the baseline does
# not know is reported, not compared.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null || { echo "    jq is required to edit the baseline"; exit 1; }
"$MJ" init >/dev/null; "$MJ" update >/dev/null
mkdir -p lib && echo a > lib/a && git add . && git commit -qm base
B=.ai/repo/benchmarks/baseline.json

# --- no baseline
expect_exit 12 "$MJ" bench version --samples 1 --warmup 0 --check --no-save
expect_grep "FAIL bench +baseline .* no baseline at $B"
# --- not comparable
mkdir -p .ai/repo/benchmarks && echo '{"schema":"majordomus/benchmark-result/v1","results":[]}' > "$B"
expect_exit 15 "$MJ" bench version --samples 1 --warmup 0 --check --no-save
expect_grep 'not comparable: schema is not majordomus/benchmark-baseline/v1'
rm -f "$B"
# --- a bash without a millisecond clock (3.2, the stock macOS one) gives no verdict: its samples
# are whole seconds, and 0 ms was once "within thresholds" of any baseline
if [ -z "${EPOCHREALTIME:-}" ]; then
  expect_exit 0 "$MJ" bench version --samples 1 --warmup 0 --write-baseline --no-save
  expect_exit 15 "$MJ" bench version --samples 1 --warmup 0 --check --no-save
  expect_grep 'FAIL bench +clock .* not comparable: bash .* has no millisecond clock'
  echo "    no baseline 12, not comparable 15; without a millisecond clock no verdict is given"
  exit 0
fi

# --- within thresholds: a fresh measurement against a baseline it cannot exceed. Holding a
# second measurement of the same ~9 ms command to the first was a verdict on the runner, not
# on the gate: with three samples p95 and p99 are the slowest one, and on PR #864 (job
# 114104046492) one slow sample read 9 -> 18 ms cold and 10 -> 21 ms warm, over the 50%.
# The written baseline is raised to ten seconds per metric, so OK depends only on the
# comparison; the regression below is still a real measurement against one millisecond.
expect_exit 0 "$MJ" bench version --samples 3 --warmup 1 --write-baseline --no-save
jq -c '.results |= map(.p50_ms = 10000 | .p95_ms = 10000 | .p99_ms = 10000)' "$B" > "$B.tmp" && mv "$B.tmp" "$B"
git add "$B" && git commit -qm baseline
expect_exit 0 "$MJ" bench version --samples 3 --warmup 1 --check --no-save
expect_grep 'OK +bench +version cold .* within thresholds'
expect_grep 'OK +bench +version warm .* within thresholds'
# every finding names what it rests on: the sample count, the runner and its load average
expect_grep 'OK +bench +version cold .* within thresholds \(.*, 1 sample\(s\); runner .+ \(.+\), load [^ ]+ -> [^ ]+\)'
expect_grep 'OK +bench +version warm .* within thresholds \(.*, 3 sample\(s\); runner .+, load '

# --- a regression: the baseline claims the command took one millisecond
jq -c '.results |= map(.p50_ms = 1 | .p95_ms = 1 | .p99_ms = 1)' "$B" > "$B.tmp" && mv "$B.tmp" "$B"
expect_exit 10 "$MJ" bench version --samples 3 --warmup 1 --check --no-save
expect_grep 'FAIL bench +version warm .* regression: p50 1 -> [0-9]+ ms \(\+[0-9]+%, threshold 50%\)'
expect_grep 'FAIL bench +version warm .* regression: p95 1 -> [0-9]+ ms \(\+[0-9]+%, threshold 50%\)'
expect_grep 'FAIL bench +version warm .* regression: p99 1 -> [0-9]+ ms \(\+[0-9]+%, threshold 60%\)'
# --- one cold sample is a warning, two agreeing samples are a verdict (I2068): on #823 one
# cold sample of `version` read 9 -> 23 ms on a saturated runner and failed a change that ran
# none of the measured code. A read-only command has one cold sample unless asked for more.
expect_grep 'FAIL bench +version warm .* regression: p50 1 -> [0-9]+ ms .* on 3 of 3 sample\(s\); runner .+, load [^ ]+ -> [^ ]+'
expect_grep 'WARN bench +version cold .* one sample over: p50 1 -> [0-9]+ ms \(\+[0-9]+%, threshold 50%\) on 1 of 1 sample\(s\); runner .+, load [^ ]+ -> [^ ]+; not a regression until a second sample agrees'
expect_no_grep 'FAIL bench +version cold'
# the cold distribution alone, one sample over: reported, and the run passes
expect_exit 0 "$MJ" bench version --samples 1 --warmup 0 --mode cold --check --no-save
expect_grep 'WARN bench +version cold .* on 1 of 1 sample\(s\)'
expect_no_grep '^FAIL'
# two cold samples, each the first run in a repository of its own, both over: a regression
expect_exit 10 "$MJ" bench version --samples 1 --warmup 0 --cold-samples 2 --mode cold --check --no-save
expect_grep 'FAIL bench +version cold .* regression: p50 1 -> [0-9]+ ms \(\+[0-9]+%, threshold 50%\) on 2 of 2 sample\(s\); runner '
expect_exit 2 "$MJ" bench version --cold-samples 0 --check --no-save
# --- the threshold is the policy's, not the code's
git checkout -q "$B"
jq -c '.results |= map(.p50_ms = 1)' "$B" > "$B.tmp" && mv "$B.tmp" "$B"
sed -i.bak 's/^    p50: 0.5$/    p50: 100000/' .ai/repo/policy.yaml; rm -f .ai/repo/policy.yaml.bak
"$MJ" update >/dev/null
expect_exit 0 "$MJ" bench version --samples 3 --warmup 1 --check --no-save
expect_grep 'within thresholds'
reset_policy; "$MJ" update >/dev/null; git checkout -q "$B"

# --- a target the baseline does not know is reported, never compared
expect_exit 0 "$MJ" bench version doctor --samples 1 --warmup 0 --mode cold --check --no-save
expect_grep 'INFO +bench +doctor cold .* not in the baseline; no comparison'
expect_grep 'OK +bench +version cold .* within thresholds'
echo "    no baseline 12, not comparable 15, regression 10 naming metric, values, threshold, samples, runner and load; one cold sample warns, two agreeing fail; threshold from the policy"
