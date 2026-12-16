# majordomus-covers: none
# A derive's baseline is a record a script makes from the timings, never a number typed by hand
# (I2521, evidence derive_baseline_measurements). scripts/derive appends one JSON line per
# finished derive (case 3247); `scripts/derive --baseline <commit>` turns the lines of one commit
# into .ai/repo/benchmarks/derive-<commit>.json. Offline, over a fixture of timings:
#
#   1  three samples of one commit among others: the record states the commit, the machine,
#      the sample count, the load, the total, the lock wait and each stage as min/median/max,
#      and names the stage of the greatest median with its share, read from the samples
#   2  the same timings give the same bytes
#   3  a commit with no sample, or timings that do not parse, are refused (12) and nothing is
#      written; a name that is no commit, a stray flag or a flag without its value is a usage
#      error (2)
#   4  every committed derive record was written by the script and agrees with itself
. "$ROOT/test/lib.sh"
D="$ROOT/scripts/derive"
head="$(git -C "$ROOT" rev-parse HEAD)"
other="0000000000000000000000000000000000000001"
F="$T/timings.jsonl"
rec() { # <commit> <at> <load> <lock> <stage A ms> <stage B ms> [binary]
  jq -cn --arg c "$1" --arg at "$2" --arg load "$3" --argjson lock "$4" --argjson a "$5" \
    --argjson b "$6" --arg bin "${7:-borrowed}" '
    {schema: 1, at: $at, commit: $c, branch: "x", clock: "ms", load: $load, binary: $bin,
     total_ms: ($a + $b + $lock), lock_wait_ms: $lock,
     stages: [{stage: "stage A: one", ms: $a}, {stage: "stage B: two", ms: $b}]}' >> "$F"
}
rec "$head" 2026-10-21T10:00:00Z "4.00 3.00 2.00" 10 100 900
rec "$other" 2026-10-21T10:30:00Z "1.00 1.00 1.00" 0 5 5
rec "$head" 2026-10-21T11:00:00Z "8.50, 6.00, 4.00" 30 300 700 built
rec "$head" 2026-10-21T12:00:00Z "2.00 2.00 2.00" 20 200 2000

# ---------------------------------------------------------------- 1. the record
out="$T/derive.json"
expect_exit 0 "$D" --baseline "$head" --timings "$F" --out "$out" || { cat "$T/stderr" 2>/dev/null; exit 1; }
expect_grep 'from 3 sample\(s\) of '"${head:0:12}"'; largest stage: stage B: two' || exit 1
jq -e --arg c "$head" '
  .schema == "derive-baseline/v1" and .generated_by == "scripts/derive --baseline"
  and .commit == $c and .samples == 3
  and (.machine | (.os | length > 0) and (.arch | length > 0) and (.cpus | type == "number"))
  and .first_at == "2026-10-21T10:00:00Z" and .last_at == "2026-10-21T12:00:00Z"
  and .binary == {borrowed: 2, built: 1} and .clock == ["ms"]
  and .load_1min == {min: 2, median: 4, max: 8.5}
  and .lock_wait_ms == {min: 10, median: 20, max: 30}
  and .total_ms == {min: 1010, median: 1030, max: 2220}
  and .stages == [{stage: "stage A: one", samples: 3, min: 100, median: 200, max: 300},
                  {stage: "stage B: two", samples: 3, min: 700, median: 900, max: 2000}]
  and .largest_stage == {stage: "stage B: two", largest_in: 3, median_share: 0.9}' "$out" >/dev/null \
  || { echo "    the record does not carry what the samples say:"; cat "$out"; exit 1; }

# ---------------------------------------------------------------- 2. the same bytes
cp "$out" "$T/first.json"
expect_exit 0 "$D" --baseline "${head:0:12}" --timings "$F" --out "$out" || exit 1
cmp -s "$out" "$T/first.json" || { echo "    the same timings wrote different bytes"; diff "$T/first.json" "$out"; exit 1; }

# ---------------------------------------------------------------- 3. refusals
mkdir -p "$T/o"
expect_exit 12 "$D" --baseline "$head" --timings "$T/o/missing.jsonl" --out "$T/o/a.json" || exit 1
expect_grep 'no timings at' || exit 1
printf '%s\n' "$(sed -n 2p "$F")" > "$T/only-other.jsonl"
expect_exit 12 "$D" --baseline "$head" --timings "$T/only-other.jsonl" --out "$T/o/b.json" || exit 1
expect_grep 'has no recorded derive in' || exit 1
expect_exit 2 "$D" --baseline not-a-commit --timings "$F" --out "$T/o/c.json" || exit 1
expect_grep 'names no commit of this repository' || exit 1
{ sed -n 1p "$F"; echo 'not json'; } > "$T/broken.jsonl"
expect_exit 12 "$D" --baseline "$head" --timings "$T/broken.jsonl" --out "$T/o/e.json" || exit 1
expect_grep 'could not be read' || exit 1
expect_exit 2 "$D" --baseline "$head" --bogus || exit 1
expect_exit 2 "$D" --baseline "$head" --timings || exit 1
expect_exit 2 "$D" --baseline "$head" --out "" || exit 1
expect_exit 2 "$D" --baseline || exit 1
expect_exit 2 "$D" --baseline "$head" "$head" --timings "$F" --out "$T/o/d.json" || exit 1
[ -z "$(ls -A "$T/o")" ] || { echo "    a refused baseline wrote: $(ls -A "$T/o")"; exit 1; }

# ---------------------------------------------------------------- 4. the committed records
n=0
for r in "$ROOT"/.ai/repo/benchmarks/derive-*.json; do
  [ -f "$r" ] || continue
  n=$((n + 1)); name="$(basename "$r" .json)"; name="${name#derive-}"
  jq -e --arg p "$name" '
    .schema == "derive-baseline/v1" and .generated_by == "scripts/derive --baseline"
    and (.commit | test("^[0-9a-f]{40}$")) and (.commit | startswith($p)) and ($p | length) == 12
    and .samples >= 1 and (.stages | length) > 0
    and (. as $x | [.stages[].stage] | index($x.largest_stage.stage)) != null
    and .largest_stage.largest_in <= .samples
    and (.stages | all(.samples <= $r.samples and .min <= .median and .median <= .max))' \
    --argjson r "$(jq '{samples}' "$r")" "$r" >/dev/null \
    || { echo "    $r is not a record scripts/derive --baseline writes"; exit 1; }
done
[ "$n" -ge 1 ] || { echo "    no .ai/repo/benchmarks/derive-<commit>.json is committed"; exit 1; }

echo "    scripts/derive --baseline writes one commit's derives as a record of its samples, the same bytes each time, refuses a commit with none, and every committed record is one it wrote"
