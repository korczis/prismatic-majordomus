# majordomus-covers: none
# claims: evidence-recorded-in-ci
# Proves claim evidence-recorded-in-ci (docs/CLAIMS.yaml), whose `test:` names this case.
#
# CI's evidence is kept where the run happened and published with the commit it proves (ADR 68,
# as ADR 0087 amends it). This case drives each half through the real executable and the real
# scripts, in fixtures of its own, because the behaviours that matter are about which run,
# which commit and which tree:
#
#   1  a `ci` recording inside a GitHub Actions environment names the run: id, attempt, job and
#      the address the provider gave, exactly
#   2  the same recording as `local`, or as `ci` outside a run, names no run, and the ledger row
#      carries no `run` member at all
#   3  scripts/ci/evidence-collect gathers a run: the manifest names the commit and the run,
#      counts the outcomes of that run only, keeps a failure as a failure, names what was
#      absent, and summarises coverage through scripts/rust-coverage. Beyond that:
#      a  a crate report that yields no test binary is named as absent, never read as nothing
#         to say
#      b  the head a pull request was built from is carried beside the commit that ran, and
#         never replaces it
#      c  the working tree is the one the producing jobs measured where they ran, carried into
#         each runner's rows: clean only when every recorded runner measured a clean tree,
#         dirty when any measured a dirty one; a report whose job left no measurement is not
#         recorded, and is named as refused and absent
#      d  a report whose job measured another commit is refused: it is not recorded, and it is
#         named as absent and refused; when every report is refused, nothing is gathered
#      f  the manifest's totals, tree and absences are the run record's, joined rather than
#         derived again: a second gather under the same run counts what it recorded, not every
#         row the ledger holds under that run
#      e  the report is the tracked ledger's: derived before the run's rows are recorded, on a
#         checkout measured first, so a claim only the run proved still reads `not_run` in it;
#         the verdict over the run's own rows is kept apart, as run-report.json (I3916)
#   4  nothing to gather is refused, not written as an empty success
#   5  scripts/pages evidence publishes `current` only when the run is of the published commit,
#      measured clean trees, derived its report on a clean checkout and carries it, and nothing
#      was absent, refused or failed; `unknown` with its reasons when the run cannot confirm the
#      report, a report the collector failed to derive or did not keep included,
#      `stale` for a failure or an ancestor's run, with its distance; a manifest from outside
#      the history, or none at all, as unavailable with a reason — never as current
#   6  validate.yml is wired for all of it: cargo writes no colour codes, the reports and the
#      gathered directory live outside the checkouts, each producing job measures the tree it
#      ran in excluding only the outputs its run names, at the paths where that run writes
#      them (rust-check writes in the crate's directory), and every reader of the suite's
#      report reads the file the suite wrote
. "$ROOT/test/lib.sh"
MJB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share"

# Reports, answers and gathered directories live outside every repository under test.
W="$(mktemp -d "${TMPDIR:-/tmp}/mj357.XXXXXX")"; trap 'rm -rf "$W"' EXIT

actions() {      # actions <command...> — run inside a described GitHub Actions run
  env GITHUB_ACTIONS=true GITHUB_SERVER_URL=https://forge.example GITHUB_REPOSITORY=owner/repo \
    GITHUB_RUN_ID=77 GITHUB_RUN_ATTEMPT=3 GITHUB_WORKFLOW=validate GITHUB_JOB=evidence \
    GITHUB_EVENT_NAME=push "$@"
}
row() {          # row <test> — that test's ledger row, compact
  jq -c --arg t "$1" '.executions[] | select(.test == $t)' "$T/.ai/repo/evidence/ledger.json"
}

# A repository with a layer of its own: the recorder refuses a directory that is not one.
( cd "$T" && "$MJ" init >/dev/null )
mkdir -p "$T/test/cases"
printf 'echo holds\n' > "$T/test/cases/01_holds.sh"
printf 'echo breaks\n' > "$T/test/cases/02_breaks.sh"
git -C "$T" add -A >/dev/null
git -C "$T" commit -qm fixture
FIXTURE="$(git -C "$T" rev-parse HEAD)"
printf '01_holds\tok\t1\tparallel\n02_breaks\tFAIL\t2\tparallel\n' > "$W/suite.tsv"

# ---------------------------------------------------------------- 1. a ci recording names its run
# a ci recording carries the measurement its own run made of the checkout
run_quiet "$W/s1.err" "$MJB" evidence --repo "$T" stamp --producer suite --report "$W/suite.tsv" --out "$W/suite.provenance.json" > /dev/null
run_quiet "$W/r1.err" actions "$MJB" evidence --repo "$T" record --suite "$W/suite.tsv" --provenance "suite=$W/suite.provenance.json" --origin ci > /dev/null
r="$(row suite:01_holds)"
[ "$(printf '%s' "$r" | jq -r '.run.url')" = "https://forge.example/owner/repo/actions/runs/77/attempts/3" ] \
  || { echo "    a ci recording did not name the run it happened in: $r"; exit 1; }
printf '%s' "$r" | jq -e '.run.id == "77" and .run.attempt == 3 and .run.job == "evidence" and .run.workflow == "validate" and .origin == "ci"' >/dev/null \
  || { echo "    the run named is not the run described: $r"; exit 1; }
row suite:02_breaks | jq -e '.outcome == "fail" and .run.id == "77"' >/dev/null \
  || { echo "    a failing case lost its outcome or its run: $(row suite:02_breaks)"; exit 1; }

# ---------------------------------------------------------------- 2. no run where there is none
run_quiet "$W/r2.err" actions "$MJB" evidence --repo "$T" record --suite "$W/suite.tsv" --origin local > /dev/null
row suite:01_holds | jq -e 'has("run") | not' >/dev/null \
  || { echo "    a local recording inside a CI shell claimed that run: $(row suite:01_holds)"; exit 1; }
run_quiet "$W/r3.err" env -u GITHUB_ACTIONS "$MJB" evidence --repo "$T" record --suite "$W/suite.tsv" --provenance "suite=$W/suite.provenance.json" --origin ci > /dev/null
row suite:01_holds | jq -e '(has("run") | not) and .origin == "ci"' >/dev/null \
  || { echo "    a ci recording outside any run invented one: $(row suite:01_holds)"; exit 1; }

# ---------------------------------------------------------------- 3. a run gathered
# The collector and the coverage script resolve the repository from where they live, so they
# are placed in the fixture: run from the checkout, they would record into this repository.
# The fixture also gains a claims matrix of its own, one guaranteed claim that 01_holds proves,
# and the crate test the cargo report below names.
mkdir -p "$T/scripts/ci" "$T/apps/majordomus-cli/src" "$T/apps/majordomus-cli/tests" "$T/docs"
cp "$ROOT/scripts/ci/evidence-collect" "$T/scripts/ci/evidence-collect"
cp "$ROOT/scripts/rust-coverage" "$T/scripts/rust-coverage"
mkdir -p "$T/lib"; cp "$ROOT/lib/rust_bin.sh" "$T/lib/rust_bin.sh"   # the launcher refusal (I4914)
cp "$ROOT/test/fixtures/coverage/sample.rs" "$T/apps/majordomus-cli/src/sample.rs"
chmod +x "$T/scripts/ci/evidence-collect" "$T/scripts/rust-coverage"
printf '#[test]\nfn holds() {}\n' > "$T/apps/majordomus-cli/tests/holds.rs"
printf '# Holds\n\nThe fixture holds.\n' > "$T/docs/HOLDS.md"
cat > "$T/docs/CLAIMS.yaml" <<'YAML'
version: 1
claims:
  - id: fixture-holds
    claim: The fixture holds
    source: docs/HOLDS.md
    implementation: test/cases/01_holds.sh
    test: test/cases/01_holds.sh
    status: guaranteed
YAML
# The ledger committed with the collector is the one the fixture commit holds. Sections 1 and 2
# recorded 01_holds into the working ledger; committing that would put a run's rows into the
# authority, and the report could no longer tell the two apart.
L=".ai/repo/evidence/ledger.json"
if git -C "$T" cat-file -e "$FIXTURE:$L" 2>/dev/null; then git -C "$T" show "$FIXTURE:$L" > "$T/$L"; else rm -f "$T/$L"; fi
git -C "$T" add -A >/dev/null
git -C "$T" commit -qm "the collector"
HEAD_T="$(git -C "$T" rev-parse HEAD)"
T="$T" python3 - "$ROOT/test/fixtures/coverage/export.json" "$W/export.json" <<'PY'
import json, os, sys
data = json.load(open(sys.argv[1]))
target = os.path.join(os.environ["T"], "apps/majordomus-cli/src/sample.rs")
for f in data["data"][0].get("files", []):
    if f["filename"] == "SAMPLE_ABS":
        f["filename"] = target
for fn in data["data"][0].get("functions", []):
    fn["filenames"] = [target if n == "SAMPLE_ABS" else n for n in fn.get("filenames", [])]
json.dump(data, open(sys.argv[2], "w"))
PY

fresh() {        # fresh — the fixture's working ledger back to its commit's, so a gather starts clean
  if git -C "$T" cat-file -e "HEAD:$L" 2>/dev/null; then git -C "$T" show "HEAD:$L" > "$T/$L"; else rm -f "$T/$L"; fi
  [ -z "$(git -C "$T" status --porcelain --untracked-files=all)" ] \
    || { echo "    the fixture is not clean before a gather:"; git -C "$T" status --porcelain --untracked-files=all; exit 1; }
}
gather() {       # gather <name> <collector options...> — gathered into $W/<name>, its summary in $W/<name>.out
  local name="$1"; shift
  fresh
  run_quiet "$W/$name.err" actions env -u MJ_RUN_HEAD_SHA MAJORDOMUS_BIN="$MJB" \
    "$T/scripts/ci/evidence-collect" --out "$W/$name" "$@" > "$W/$name.out"
}
tree() {         # tree <file> <commit> <working tree> — a producing job's measurement of its tree
  jq -n --arg c "$2" --arg wt "$3" '{commit: $c, working_tree: $wt, excluded: []}' > "$1"
}
state_of() {     # state_of <evidence show json> — the fixture claim's state in it
  jq -r '.claims[] | select(.id == "fixture-holds") | .state' "$1"
}
printf '     Running tests/holds.rs (target/debug/deps/holds-1a2b3c)\n\nrunning 1 test\ntest holds ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n\n' > "$W/cargo-test.txt"
# the producing jobs' measurements: the recorder refuses a CI report without its own
tree "$W/suite-clean.json" "$HEAD_T" clean
tree "$W/suite-dirty.json" "$HEAD_T" dirty
tree "$W/crate-clean.json" "$HEAD_T" clean

gather ev --suite "$W/suite.tsv" --suite-tree "$W/suite-clean.json" --crate-output "$W/no-such-output.txt" --coverage "$W/export.json"
M="$W/ev/manifest.json"
jq -e --arg c "$HEAD_T" '.commit == $c and .run.id == "77"' "$M" >/dev/null \
  || { echo "    the manifest does not name the commit and the run gathered"; jq -c . "$M"; exit 1; }
jq -e '.totals.executions == 2 and .totals.outcomes.pass == 1 and .totals.outcomes.fail == 1' "$M" >/dev/null \
  || { echo "    the manifest does not count this run's outcomes, failure included"; jq -c .totals "$M"; exit 1; }
jq -e '.absent == ["crate"] and .refused == []' "$M" >/dev/null \
  || { echo "    what the run did not produce is not named as absent, or something was refused"; jq -c '{absent, refused}' "$M"; exit 1; }
jq -e '[.panels[].label] == ["evidence", "coverage"] and (.panels | all(.exit | type == "number"))' "$M" >/dev/null \
  || { echo "    the manifest does not describe both recorded commands"; jq -c .panels "$M"; exit 1; }
jq -e '.crate.lines.total > 0 and .crate.lines.covered < .crate.lines.total and (.files | has("apps/majordomus-cli/src/sample.rs"))' "$W/ev/coverage.json" >/dev/null \
  || { echo "    the coverage summary does not carry the measured sample, uncovered line included"; cat "$W/ev/coverage.json"; exit 1; }
[ -s "$W/ev/report.txt" ] && [ -s "$W/ev/ledger.json" ] || { echo "    the report or the ledger was not kept beside the manifest"; exit 1; }
# b: no head named, so the head is the commit that ran
jq -e '.head_sha == .commit and .event == "push"' "$M" >/dev/null \
  || { echo "    with no pull request head named, the head is not the commit that ran, or the event is lost"; jq -c '{commit, head_sha, event}' "$M"; exit 1; }
# c: the suite's job measured a clean tree, and the rows carry that measurement
rows_wt="$(row suite:01_holds | jq -r .working_tree)"
jq -e --arg w "$rows_wt" '.working_tree == "clean" and .producers.suite.working_tree == "clean" and .rows_working_tree == $w and $w == "clean"' "$M" >/dev/null \
  || { echo "    the suite job's clean measurement did not reach the manifest or the rows ($rows_wt)"; jq -c '{working_tree, rows_working_tree, producers}' "$M"; exit 1; }
# e: the report is the tracked ledger's. The committed ledger has no row for 01_holds, so the
#    claim reads not_run in the gathered report, while the working ledger, which now holds the
#    run's rows, answers otherwise
[ "$(state_of "$W/ev/report.json")" = not_run ] \
  || { echo "    the gathered report is not the tracked ledger's: the fixture claim reads '$(state_of "$W/ev/report.json")', not not_run"; exit 1; }
run_quiet "$W/after.err" "$MJB" evidence --repo "$T" show --format json > "$W/after.json"
after="$(state_of "$W/after.json")"
[ -n "$after" ] && [ "$after" != not_run ] \
  || { echo "    the run's rows did not reach the working ledger, so the report proves nothing about the order: '$after'"; exit 1; }
# and the verdict over the run's own rows is kept beside the report, apart from it: the count
# the site publishes (I3916) is this run's, and the report stays the tracked ledger's
[ "$(state_of "$W/ev/run-report.json")" = "$after" ] \
  || { echo "    the gathered run verdict is not the verdict over the run's rows: '$(state_of "$W/ev/run-report.json")', not '$after'"; exit 1; }
jq -e '.report_tree == "clean"' "$M" >/dev/null \
  || { echo "    the report was not derived on a checkout measured clean"; jq -c '{report_tree}' "$M"; exit 1; }

# a: a crate report with no test binary in it is absent, not an empty success
printf 'error: could not compile `majordomus-cli` (lib) due to 1 previous error\n' > "$W/cargo-broken.txt"
gather broken --suite "$W/suite.tsv" --suite-tree "$W/suite-clean.json" --crate-output "$W/cargo-broken.txt" --crate-tree "$W/crate-clean.json"
jq -e '.absent | any(.[]; . == "crate")' "$W/broken/manifest.json" >/dev/null \
  || { echo "    a crate report that yielded no test binary was not named as absent"; jq -c '{absent, totals}' "$W/broken/manifest.json"; exit 1; }
grep -q 'absent: .*crate' "$W/broken.out" \
  || { echo "    the summary line does not name the crate as absent:"; cat "$W/broken.out"; exit 1; }

# b: a pull request's head is carried beside the commit that ran, never in its place
PR_HEAD="0123456789abcdef0123456789abcdef01234567"
fresh
run_quiet "$W/head.err" actions env MJ_RUN_HEAD_SHA="$PR_HEAD" MAJORDOMUS_BIN="$MJB" \
  "$T/scripts/ci/evidence-collect" --out "$W/head" --suite "$W/suite.tsv" --suite-tree "$W/suite-clean.json" > /dev/null
jq -e --arg h "$PR_HEAD" --arg c "$HEAD_T" '.head_sha == $h and .commit == $c' "$W/head/manifest.json" >/dev/null \
  || { echo "    the pull request head is not carried beside the commit that ran"; jq -c '{commit, head_sha}' "$W/head/manifest.json"; exit 1; }

# c: the tree is the one the producing jobs measured
gather clean --suite "$W/suite.tsv" --suite-tree "$W/suite-clean.json" --crate-output "$W/cargo-test.txt" --crate-tree "$W/crate-clean.json"
jq -e '.working_tree == "clean" and .producers.suite.working_tree == "clean" and .producers.crate.working_tree == "clean" and .totals.runners.crate == 1 and .refused == []' "$W/clean/manifest.json" >/dev/null \
  || { echo "    two clean measurements did not give a clean tree, or the crate recorded nothing"; jq -c '{working_tree, producers, totals, refused}' "$W/clean/manifest.json"; exit 1; }
# the recorder's own checkout is clean: only the suite's measurement says dirty, and each
# runner's rows carry its own job's measurement, so the rows are mixed and the run is dirty
gather dirty --suite "$W/suite.tsv" --suite-tree "$W/suite-dirty.json" --crate-output "$W/cargo-test.txt" --crate-tree "$W/crate-clean.json"
jq -e '.working_tree == "dirty" and .rows_working_tree == "mixed" and .report_tree == "clean"' "$W/dirty/manifest.json" >/dev/null \
  || { echo "    a producer's dirty tree was not published as dirty over a clean recorder"; jq -c '{working_tree, rows_working_tree, report_tree}' "$W/dirty/manifest.json"; exit 1; }
# both runners reported, the crate measured clean and the suite not measured at all: the
# recorder refuses a CI report without its measurement, so the suite is not recorded, it is
# named as refused for having none and as absent, and one clean measurement does not stand in
# for it anywhere in the rows
gather unmeasured --suite "$W/suite.tsv" --crate-output "$W/cargo-test.txt" --crate-tree "$W/crate-clean.json"
jq -e '.producers.suite == null and .producers.crate.working_tree == "clean"
       and (.refused == [{runner: "suite", reason: "no measurement"}]) and (.absent | any(.[]; . == "suite"))
       and (.totals.runners | has("suite") | not) and .totals.runners.crate == 1' "$W/unmeasured/manifest.json" >/dev/null \
  || { echo "    a runner nobody measured was recorded, or not named as refused and absent"; jq -c '{working_tree, producers, totals, refused, absent}' "$W/unmeasured/manifest.json"; exit 1; }
grep -q 'refused: suite (no measurement)' "$W/unmeasured.out" \
  || { echo "    the summary line does not name the unmeasured suite:"; cat "$W/unmeasured.out"; exit 1; }
# with nothing measured at all, nothing is recorded and nothing is gathered
fresh
expect_exit 12 actions env MAJORDOMUS_BIN="$MJB" "$T/scripts/ci/evidence-collect" --out "$W/none-measured" \
  --suite "$W/suite.tsv"
expect_grep "every report was refused: suite \(no measurement\)"

# d: a report whose job measured another commit is not recorded against this one
tree "$W/suite-foreign.json" "$FIXTURE" clean
gather refused --suite "$W/suite.tsv" --suite-tree "$W/suite-foreign.json" --crate-output "$W/cargo-test.txt" --crate-tree "$W/crate-clean.json"
jq -e '(.absent | any(.[]; . == "suite")) and (.refused | length == 1 and .[0].runner == "suite" and (.[0].reason | length > 0))
       and (.totals.runners | has("suite") | not) and .totals.runners.crate == 1' "$W/refused/manifest.json" >/dev/null \
  || { echo "    a report measured at another commit was not refused and named"; jq -c '{absent, refused, totals}' "$W/refused/manifest.json"; exit 1; }
jq -e --arg c "$HEAD_T" '[.executions[] | select(.runner == "suite" and .commit == $c)] | length == 0' "$T/$L" >/dev/null \
  || { echo "    the refused suite report was recorded against the commit that ran anyway"; exit 1; }
grep -q 'refused: suite' "$W/refused.out" \
  || { echo "    the summary line does not name the refusal:"; cat "$W/refused.out"; exit 1; }
fresh
expect_exit 12 actions env MAJORDOMUS_BIN="$MJB" "$T/scripts/ci/evidence-collect" --out "$W/all-refused" \
  --suite "$W/suite.tsv" --suite-tree "$W/suite-foreign.json"
expect_grep "every report was refused: suite"
[ ! -f "$T/$L" ] || jq -e '[.executions[] | select(.runner == "suite")] | length == 0' "$T/$L" >/dev/null \
  || { echo "    a run whose every report was refused recorded one anyway"; exit 1; }

# e: the checkout the report is derived in is measured, and a file left in it makes it dirty
fresh
printf 'left behind\n' > "$T/left-behind.txt"
run_quiet "$W/untracked.err" actions env -u MJ_RUN_HEAD_SHA MAJORDOMUS_BIN="$MJB" \
  "$T/scripts/ci/evidence-collect" --out "$W/untracked" --suite "$W/suite.tsv" --suite-tree "$W/suite-clean.json" > /dev/null
rm -f "$T/left-behind.txt"
jq -e '.report_tree == "dirty"' "$W/untracked/manifest.json" >/dev/null \
  || { echo "    a report derived in a checkout holding an untracked file was not marked dirty"; jq -c '{report_tree}' "$W/untracked/manifest.json"; exit 1; }

# f: the run's totals, tree and absences are the run record's, joined rather than derived again
jq -e -S --slurpfile r "$W/clean/record.json" '
    .totals == $r[0].run_record.totals and .working_tree == $r[0].run_record.working_tree
    and ((.absent | map(select(. != "coverage")) | sort)
         == ([$r[0].run_record.absent[].producer | select(. != "coverage")] | sort))' \
  "$W/clean/manifest.json" >/dev/null \
  || { echo "    the manifest does not carry the run record's totals, tree and absences"; jq -c '{totals, working_tree, absent}' "$W/clean/manifest.json"; jq -c '.run_record | {totals, working_tree, absent}' "$W/clean/record.json"; exit 1; }
# a second gather at the same commit under the same run, naming one test and no crate report:
# its totals are what it recorded, not every row the ledger holds under that run
printf '01_holds\tok\t1\tparallel\n' > "$W/suite-one.tsv"
run_quiet "$W/again.err" actions env -u MJ_RUN_HEAD_SHA MAJORDOMUS_BIN="$MJB" \
  "$T/scripts/ci/evidence-collect" --out "$W/again" --suite "$W/suite-one.tsv" --suite-tree "$W/suite-clean.json" > /dev/null
rows_of_run="$(jq --arg c "$HEAD_T" '[.executions[] | select(.commit == $c and .run.id == "77")] | length' "$T/$L")"
[ "$rows_of_run" -gt 1 ] || { echo "    the ledger holds $rows_of_run row(s) of the run, so the join proves nothing"; exit 1; }
jq -e --slurpfile r "$W/again/record.json" '.totals.executions == 1 and .totals == $r[0].run_record.totals' "$W/again/manifest.json" >/dev/null \
  || { echo "    the second gather counted the ledger's rows of the run ($rows_of_run), not what it recorded"; jq -c .totals "$W/again/manifest.json"; exit 1; }

# ---------------------------------------------------------------- 4. nothing to gather
expect_exit 12 env MAJORDOMUS_BIN="$MJB" "$T/scripts/ci/evidence-collect" --out "$W/empty" --suite "$W/absent.tsv"
expect_grep "no report to record"

# ---------------------------------------------------------------- 4b. what the plan owed (I3668)
# Each producer given an obligation gets one state in receipt.json; an absence means what the
# plan said it means, never what the disk happens to hold.
owed() {         # owed <name> <want exit> <collector options...> — a gather given obligations
  local name="$1" want="$2"; shift 2
  fresh
  local rc=0
  actions env -u MJ_RUN_HEAD_SHA MAJORDOMUS_BIN="$MJB" "$T/scripts/ci/evidence-collect" --out "$W/$name" "$@" \
    > "$W/$name.out" 2> "$W/$name.err" || rc=$?
  [ "$rc" = "$want" ] || { echo "    the $name gather exited $rc, not $want"; cat "$W/$name.out" "$W/$name.err"; exit 1; }
  [ -s "$W/$name/receipt.json" ] || { echo "    the $name gather wrote no receipt"; exit 1; }
}
state() { jq -r --arg p "$2" '.obligations[] | select(.producer == $p) | .state' "$W/$1/receipt.json"; }

# a records-only plan: nothing owed, nothing to record, no executable needed, and exit 0
fresh
run_quiet "$W/records.err" actions env -u MAJORDOMUS_BIN -u MJ_RUN_HEAD_SHA "$T/scripts/ci/evidence-collect" --out "$W/records" \
  --suite "$W/absent.tsv" --obligation suite=false:skipped --obligation crate=false:success \
  --obligation coverage=false:skipped --planner "validate.yml plan, mode records" > "$W/records.out" \
  || { echo "    a records-only plan's gather failed"; cat "$W/records.out" "$W/records.err"; exit 1; }
jq -e '.planner == "validate.yml plan, mode records"
  and ([.obligations[] | .state] == ["not_required", "not_required", "not_required"])
  and (.obligations | all(.required == false and (.reason | test("selected no lane"))))' "$W/records/receipt.json" >/dev/null \
  || { echo "    a records-only plan's receipt does not say each report was not required, and why"; cat "$W/records/receipt.json"; exit 1; }
[ ! -e "$W/records/manifest.json" ] || { echo "    a gather that recorded nothing wrote a manifest a publication would read"; exit 1; }

# the suite owed, its job concluded, and it left no report: missing, and the gather fails
owed missing 12 --suite "$W/absent.tsv" --obligation suite=true:success --obligation crate=false:skipped
[ "$(state missing suite)" = missing ] || { echo "    an owed suite with no report is not missing"; cat "$W/missing/receipt.json"; exit 1; }
grep -q "suite: the plan required the suite report" "$W/missing.err" || { echo "    the failure does not name what was owed"; cat "$W/missing.err"; exit 1; }

# the crate owed and its job cancelled: interrupted, never a pass, even with a report on disk
owed interrupted 13 --crate-output "$W/cargo-test.txt" --crate-tree "$W/crate-clean.json" --obligation crate=true:cancelled
[ "$(state interrupted crate)" = interrupted ] || { echo "    a cancelled owed job is not interrupted"; cat "$W/interrupted/receipt.json"; exit 1; }

# the suite owed, but its report was measured on another commit: refused, and the gather fails
tree "$W/suite-elsewhere.json" 0000000000000000000000000000000000000000 clean
owed elsewhere 12 --suite "$W/suite.tsv" --suite-tree "$W/suite-elsewhere.json" --obligation suite=true:success
[ "$(state elsewhere suite)" = refused ] || { echo "    an owed report of another commit is not refused"; cat "$W/elsewhere/receipt.json"; exit 1; }

# the suite owed and recorded, the crate not owed, coverage owed and absent: gathered, exit 0;
# coverage is receipted as missing and decides nothing
owed full 0 --suite "$W/suite.tsv" --suite-tree "$W/suite-clean.json" \
  --obligation suite=true:failure --obligation crate=false:skipped --obligation coverage=true:failure
[ "$(state full suite)/$(state full crate)/$(state full coverage)" = recorded/not_required/missing ] \
  || { echo "    a gathered run's receipt is wrong"; cat "$W/full/receipt.json"; exit 1; }
[ -s "$W/full/manifest.json" ] || { echo "    a run that recorded the suite kept no manifest"; exit 1; }

# a malformed obligation is a usage error, not an obligation dropped
expect_exit 2 env MAJORDOMUS_BIN="$MJB" "$T/scripts/ci/evidence-collect" --out "$W/bad" --obligation suite=maybe:success
expect_exit 2 env MAJORDOMUS_BIN="$MJB" "$T/scripts/ci/evidence-collect" --out "$W/bad" --obligation lint=true:success
expect_exit 2 env MAJORDOMUS_BIN="$MJB" "$T/scripts/ci/evidence-collect" --out "$W/bad" --obligation suite=true

# ---------------------------------------------------------------- 5. published with its distance
# Asked of this repository's own history, read-only: the commit being published, and its parent.
HERE="$(git -C "$ROOT" rev-parse HEAD)"
PARENT="$(git -C "$ROOT" rev-parse HEAD^ 2>/dev/null)" || { echo "    this checkout has no parent commit to publish evidence of"; exit 1; }
publish() {      # publish <name> <evidence commit> [<jq filter>] — a gathered directory claiming that commit
  mkdir -p "$W/$1"
  cp "$W/ev/report.txt" "$W/ev/coverage.txt" "$W/ev/coverage.json" "$W/$1/"
  jq --arg c "$2" "(${3:-.}) | .commit = \$c" "$M" > "$W/$1/manifest.json"
  run_quiet "$W/$1.err" "$ROOT/scripts/pages" evidence --commit "$HERE" --from "$W/$1" --out "$W/$1.json" > /dev/null
}
CONFIRMED='.working_tree = "clean" | .report_tree = "clean" | .absent = [] | .refused = [] | .totals.outcomes = {pass: 2}'
publish current "$HERE" "$CONFIRMED"
jq -e '.available and .current and .state == "current" and .unconfirmed == [] and .behind == 0 and .run.id == "77"' "$W/current.json" >/dev/null \
  || { echo "    a confirmed run of the published commit is not current"; jq -c 'del(.panels)' "$W/current.json"; exit 1; }
jq -e --rawfile r "$W/ev/report.txt" '.panels[0].output == $r and ([.panels[0].links[].href] | index("https://forge.example/owner/repo/actions/runs/77/attempts/3") != null)' "$W/current.json" >/dev/null \
  || { echo "    the published panel is not the recorded report, or does not link the run"; exit 1; }
jq -e '.coverage.crate.lines.total > 0' "$W/current.json" >/dev/null \
  || { echo "    the published evidence dropped the coverage summary"; exit 1; }

# The same commit, with one thing the run cannot confirm: never current, and the reason named.
n=0
for spoil in '.working_tree = "dirty"' 'del(.working_tree)' '.report_tree = "dirty"' '.absent = ["crate"]' \
  '.refused = [{runner: "suite", reason: "x"}]' '.panels[0].exit = 12'; do
  n=$((n + 1))
  publish "unconfirmed$n" "$HERE" "$CONFIRMED | $spoil"
  jq -e '.available and (.current | not) and .state == "unknown" and (.unconfirmed | length > 0)' "$W/unconfirmed$n.json" >/dev/null \
    || { echo "    a run of the published commit that cannot confirm its report ($spoil) was not published as unknown with a reason"; jq -c 'del(.panels)' "$W/unconfirmed$n.json"; exit 1; }
done
[ "$n" = 6 ] || { echo "    the unconfirmed cases did not all run ($n)"; exit 1; }
# a report that never reached the artifact, or reached it empty, is nothing to confirm
for how in missing empty; do
  publish "noreport-$how" "$HERE" "$CONFIRMED"
  if [ "$how" = missing ]; then rm -f "$W/noreport-$how/report.txt"; else : > "$W/noreport-$how/report.txt"; fi
  run_quiet "$W/noreport-$how.err" "$ROOT/scripts/pages" evidence --commit "$HERE" --from "$W/noreport-$how" --out "$W/noreport-$how.json" > /dev/null
  jq -e '.available and (.current | not) and .state == "unknown" and (.unconfirmed | length > 0)' "$W/noreport-$how.json" >/dev/null \
    || { echo "    a confirmed run whose report is $how was published as $(jq -r .state "$W/noreport-$how.json")"; jq -c 'del(.panels)' "$W/noreport-$how.json"; exit 1; }
done
publish failed "$HERE" "$CONFIRMED | .totals.outcomes = {pass: 1, fail: 1}"
jq -e '.available and (.current | not) and .state == "stale" and (.unconfirmed | length > 0)' "$W/failed.json" >/dev/null \
  || { echo "    a run of the published commit that recorded a failure was not published as stale"; jq -c 'del(.panels)' "$W/failed.json"; exit 1; }

publish stale "$PARENT"
jq -e '.available and (.current | not) and .state == "stale" and .behind >= 1' "$W/stale.json" >/dev/null \
  || { echo "    evidence of an ancestor was published as current, or without its distance"; jq -c 'del(.panels)' "$W/stale.json"; exit 1; }
# an ancestor's run is stale however well it confirms its own report
publish stale-confirmed "$PARENT" "$CONFIRMED"
jq -e '.available and (.current | not) and .state == "stale" and .behind >= 1' "$W/stale-confirmed.json" >/dev/null \
  || { echo "    a confirmed run of an ancestor was not published as stale"; jq -c 'del(.panels)' "$W/stale-confirmed.json"; exit 1; }

publish foreign "0000000000000000000000000000000000000001"
jq -e '(.available | not) and (.reason | test("not in the history"))' "$W/foreign.json" >/dev/null \
  || { echo "    evidence from outside the published history was not refused"; jq -c . "$W/foreign.json"; exit 1; }

mkdir -p "$W/nothing"
run_quiet "$W/nothing.err" "$ROOT/scripts/pages" evidence --commit "$HERE" --from "$W/nothing" --out "$W/nothing.json" > /dev/null
jq -e '(.available | not) and (.reason | length > 0) and (has("current") | not)' "$W/nothing.json" >/dev/null \
  || { echo "    no evidence at all was published as something other than unavailable"; jq -c . "$W/nothing.json"; exit 1; }

# ---------------------------------------------------------------- 6. the workflow as wired
# This repository's own validate.yml, read job by job the way 26_ci_wiring reads it.
WF="$ROOT/.github/workflows/validate.yml"
job() {          # job <name> — that job's block
  awk -v j="  $1:" '$0 == j {f=1; next} /^  [a-z][a-z-]*:$/ {f=0} f' "$WF"
}
step_with() {    # step_with <regex> — from the job block on stdin, every step whose text matches
  awk -v p="$1" '
    /^      - / { if (s ~ p) printf "%s", s; s = "" }
    { s = s $0 "\n" }
    END { if (s ~ p) printf "%s", s }'
}
# The suite runs in the suite-shard jobs (four shards, one measurement each, joined by the
# suite job into the one ci-evidence-suite-tree the evidence job reads), so they are its
# producer: the report is written there and the tree is measured there.
suite_job="$(job suite-shard)"; rust_job="$(job rust)"; evidence_job="$(job evidence)"
join_job="$(job suite)"
printf '%s\n' "$join_job" | step_with 'name: ci-evidence-suite-tree\n' | grep -qF '${{ runner.temp }}/suite-tree.json' \
  || { echo "    the suite job does not publish the shards' joined tree measurement"; exit 1; }
printf '%s\n' "$suite_job" | grep -qF 'name: ci-evidence-suite-tree-${{ matrix.shard }}' \
  || { echo "    the suite shards do not each publish their own tree measurement"; exit 1; }
[ -n "$suite_job" ] && [ -n "$rust_job" ] && [ -n "$evidence_job" ] \
  || { echo "    validate.yml has no suite, rust or evidence job to read"; exit 1; }

# the crate's output is plain text, and it is written outside the checkout
check="$(printf '%s\n' "$rust_job" | step_with '- name: rust-check')"
printf '%s\n' "$check" | grep -qE '^ +CARGO_TERM_COLOR: never$' \
  || { echo "    the rust-check step does not turn cargo's colour off, so its output reaches the recorder unreadable"; exit 1; }
printf '%s\n' "$check" | grep -qE '^ +MJ_CARGO_TEST_OUTPUT: \$\{\{ runner\.temp \}\}/' \
  || { echo "    the rust-check step writes cargo's output into the checkout it measures"; exit 1; }

# each producing job measures the tree it ran in, excluding exactly the outputs its run names,
# at the paths where that run writes them, and says so in the measurement it hands over
excludes() {     # excludes <step text> <path...> — the step's status call excludes exactly these paths
  local step="$1" p want got; shift
  printf '%s\n' "$step" | grep -q 'status --porcelain --untracked-files=all' || return 1
  for p in "$@"; do printf '%s\n' "$step" | grep -qF "':(exclude)$p'" || return 1; done
  [ "$(printf '%s\n' "$step" | grep -o ':(exclude)' | wc -l | tr -d ' ')" = "$#" ] || return 1
  want="$(if [ $# -gt 0 ]; then printf '%s\n' "$@" | jq -R . | jq -sc .; else echo '[]'; fi)"
  got="$(printf '%s\n' "$step" | sed -n 's/.*excluded: \(\[[^]]*\]\).*/\1/p' | head -1)"
  [ -n "$got" ] && jq -e --argjson w "$want" '. == $w' <<<"$got" >/dev/null
}
report="$(printf '%s\n' "$suite_job" | sed -n 's/^ *MJ_TEST_REPORT: *//p' | head -1)"
[ -n "$report" ] || { echo "    the suite job names no MJ_TEST_REPORT"; exit 1; }
excludes "$(printf '%s\n' "$suite_job" | step_with 'suite-tree\.json')" "$report" \
  || { echo "    the suite job has no step measuring its tree with only its report ($report) excluded, and saying so"; exit 1; }
# The rust job's outputs are whatever scripts/rust-check writes inside the checkout, and only
# that script knows where a relative name lands: the timings where the caller stood, the
# artifact directory under the crate it changes into. So the script says it (MJ_RUST_OUTPUTS)
# and the measuring step reads what it said. The step once carried a list of its own, with
# the timings under the crate: nothing was there, the file at the root was counted, and
# every lane of every run measured a dirty tree.
tree_step="$(printf '%s\n' "$rust_job" | step_with 'crate-tree\.json')"
[ -n "$tree_step" ] || { echo "    the rust job has no step measuring its tree"; exit 1; }
if printf '%s\n' "$tree_step" | grep -vE '^ *#' | grep -qF "':(exclude)"; then
  echo "    the rust job's tree step excludes paths it wrote down itself"; exit 1
fi
outputs_at="$(printf '%s\n' "$tree_step" | sed -n 's/^ *OUTPUTS: *//p' | head -1)"
case "$outputs_at" in '${{ runner.temp }}/'*) ;; *)
  echo "    the rust job's tree step reads no list of outputs from outside the checkout: '$outputs_at'"; exit 1 ;;
esac
runs=0
while IFS= read -r line; do
  runs=$((runs + 1))
done < <(printf '%s\n' "$rust_job" | grep -E '^ +run: .*scripts/rust-check ')
said=0
while IFS= read -r line; do
  [ "$line" = "$outputs_at" ] && said=$((said + 1))
done < <(printf '%s\n' "$rust_job" | sed -n 's/^ *MJ_RUST_OUTPUTS: *//p')
[ "$runs" -ge 2 ] && [ "$said" = "$runs" ] \
  || { echo "    $runs step(s) run scripts/rust-check and $said of them write the list the tree step reads ($outputs_at)"; exit 1; }

# What the script says, asked of the script itself with the names the workflow's step gives
# it: --lanes prints and builds nothing, and the list is written before any mode runs.
run_line="$(printf '%s\n' "$check" | sed -n 's/^ *run: *//p' | head -1)"
timings="$(printf '%s\n' "$run_line" | sed -n 's/.*MJ_CI_TIMINGS=\([^ ]*\).*/\1/p')"
artifact="$(printf '%s\n' "$run_line" | sed -n 's/.*--artifact \([^ ]*\).*/\1/p')"
[ -n "$timings" ] && [ -n "$artifact" ] \
  || { echo "    the rust-check step names no timings file or no artifact directory: $run_line"; exit 1; }
OUT="$W/rust-outputs.txt"
( cd "$ROOT" && MJ_CI_TIMINGS="$timings" MJ_RUST_OUTPUTS="$OUT" scripts/rust-check --lanes --artifact "$artifact" >/dev/null ) \
  || { echo "    scripts/rust-check could not say what it writes"; exit 1; }
[ "$(wc -l < "$OUT" | tr -d ' ')" = 2 ] \
  || { echo "    scripts/rust-check names other than its two outputs:"; cat "$OUT"; exit 1; }
# a name outside the checkout is not an output inside it
( cd "$ROOT" && MJ_CI_TIMINGS="$W/elsewhere.tsv" MJ_RUST_OUTPUTS="$W/none.txt" scripts/rust-check --lanes >/dev/null )
[ ! -s "$W/none.txt" ] || { echo "    a timings file outside the checkout was named as an output inside it:"; cat "$W/none.txt"; exit 1; }

# The step itself, run: in a checkout holding exactly what the script says it writes, the
# tree is clean and the measurement names the same paths; one file more is dirty; and with
# the list the step used to carry, the run's own timings are the dirt.
printf '%s\n' "$tree_step" | awk '/^        run: \|$/ {f=1; next} f && /^          / {sub(/^          /, ""); print; next} f {exit}' > "$W/tree-step.sh"
[ -s "$W/tree-step.sh" ] || { echo "    the tree step's script could not be read out of the workflow"; exit 1; }
CO="$W/checkout"; mkdir -p "$CO"
( cd "$CO" && git init -q && git config user.email t@example.invalid && git config user.name t \
  && echo tracked > file && git add file && git commit -qm one ) || { echo "    no fixture checkout"; exit 1; }
measure() {      # measure <outputs file> — run the step there; print "<working_tree> <excluded>"
  rm -f "$W/rt/crate-tree.json"; mkdir -p "$W/rt"
  ( cd "$CO" && RUNNER_TEMP="$W/rt" OUTPUTS="$1" bash -eu "$W/tree-step.sh" >/dev/null ) || return 1
  jq -r '"\(.working_tree) \(.excluded | join(","))"' "$W/rt/crate-tree.json"
}
while IFS= read -r p; do
  case "$p" in */dist) mkdir -p "$CO/$p"; echo bin > "$CO/$p/majordomus" ;; *) mkdir -p "$(dirname "$CO/$p")"; echo row > "$CO/$p" ;; esac
done < "$OUT"
want="clean $(paste -sd, "$OUT")"
got="$(measure "$OUT")" || { echo "    the tree step failed in a fixture checkout"; exit 1; }
[ "$got" = "$want" ] || { echo "    a run's own outputs were not measured as a clean tree: '$got', expected '$want'"; exit 1; }
[ "$(jq -r .commit "$W/rt/crate-tree.json")" = "$(git -C "$CO" rev-parse HEAD)" ] \
  || { echo "    the measurement names another commit than the checkout's"; exit 1; }
echo stray > "$CO/left-behind.txt"
got="$(measure "$OUT")"
[ "${got%% *}" = dirty ] || { echo "    a file the run did not name was not measured as dirt: '$got'"; exit 1; }
rm -f "$CO/left-behind.txt"
printf 'apps/majordomus-cli/%s\napps/majordomus-cli/%s\n' "$timings" "$artifact" > "$W/old-list.txt"
got="$(measure "$W/old-list.txt")"
[ "${got%% *}" = dirty ] || { echo "    the list that named the timings under the crate measures clean: this case proves nothing"; exit 1; }
# a run that left no list excludes nothing, and says so
got="$(measure "$W/absent.txt")"
[ "$got" = "dirty " ] || { echo "    with no list of outputs the step did not measure everything: '$got'"; exit 1; }
# ... and before the plan it downloads into the checkout
at_tree="$(printf '%s\n' "$rust_job" | grep -n 'crate-tree\.json' | head -1 | cut -d: -f1)"
at_plan="$(printf '%s\n' "$rust_job" | grep -n 'name: ci-plan$' | head -1 | cut -d: -f1)"
[ -n "$at_tree" ] && [ -n "$at_plan" ] && [ "$at_tree" -lt "$at_plan" ] \
  || { echo "    the rust job measures its tree after downloading the plan into it"; exit 1; }
printf '%s\n' "$rust_job" | step_with 'name: ci-evidence-crate' | grep -qF '${{ runner.temp }}/crate-tree.json' \
  || { echo "    the rust job does not upload its measurement beside the crate's output"; exit 1; }

# every reader of the suite's report reads the file the suite wrote
readers=0
for f in $(printf '%s\n' "$suite_job" | grep -oE -- '--report [^ ]+' | awk '{print $2}'); do
  readers=$((readers + 1))
  [ "$f" = "$report" ] || { echo "    a step of the suite job reads --report $f, and the suite wrote $report"; exit 1; }
done
[ "$readers" -gt 0 ] || { echo "    no step of the suite job reads the suite's report"; exit 1; }

# the evidence job reads the measurements, and neither its downloads nor its output are in its checkout
fetch="$(printf '%s\n' "$evidence_job" | step_with 'download-artifact')"
printf '%s\n' "$fetch" | grep -q 'ci-evidence-suite-tree' \
  || { echo "    the evidence job does not download the suite's measurement"; exit 1; }
printf '%s\n' "$fetch" | grep -qE '^ +path: \$\{\{ runner\.temp \}\}/' \
  || { echo "    the evidence job downloads the reports into its own checkout"; exit 1; }
printf '%s\n' "$evidence_job" | step_with 'evidence-collect --out' | grep -qE -- '--out "?(\$RUNNER_TEMP|\$\{\{ runner\.temp \}\})/' \
  || { echo "    the evidence job gathers into its own checkout"; exit 1; }
printf '%s\n' "$evidence_job" | grep -qE '^ +MJ_RUN_HEAD_SHA: ' \
  || { echo "    the evidence job does not name the head a pull request was built from"; exit 1; }
