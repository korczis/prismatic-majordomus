+++
title = "Performance truth"
description = "where a command's time goes (`MJ_TIMING=1`), what was slow and the shape of every fix, `majordomus bench` and its cold and warm distributions, local runs against the tracked baseline, the regression check and the budgets, the baseline of reading a profile before the resolver, and how to work on performance"
weight = 23
[extra]
source = "docs/PERFORMANCE.md"
+++

{% raw %}

How this repository knows what is slow, why, and whether a change made it faster: a phase
report on every command, one benchmark harness derived from the command registry, local
evidence that is never a baseline, a tracked baseline that is never edited by hand, and a
check that refuses a regression by policy. The rules behind it are
`project.derived-once`, `project.benchmarkable-commands` and
`project.performance-evidence` under [`.ai/repo/rules/project/`](https://github.com/korczis/prismatic-majordomus/tree/@source-ref@/.ai/repo/rules/project).

## Where the time goes: `MJ_TIMING`

Set `MJ_TIMING=1` on any command and its phases and work counters are reported on stderr at
exit, ranked by time; stdout is untouched.

```
$ MJ_TIMING=1 majordomus doctor >/dev/null
TIMING clock=epochrealtime total=2365 ms
phase       648 ms     1 x  validate:context
phase       446 ms     1 x  ctxd:scan
phase       341 ms     1 x  validate:catalogue
...
count       108     yaml_flatten
count        22     git
```

A phase is declared where a command does one thing: the doctrine dispatcher declares one
per validator, the knowledge compiler one per stage, the site generator one per section.
A counter is one unit of work worth counting: a YAML flatten, a batch flatten, a batch
hash, a git call. The counters are the structural evidence: a loop that regressed to one
process per item shows up as a count that grows with the input, long before a clock notices
it on a small repository. The clock is `EPOCHREALTIME` where bash has it and whole seconds
otherwise, and the report says which.

## What was slow, and the shape of the fix

Every hot spot found this way had the same shape: work that depends only on unchanged
canonical files, redone per item, each item paying a process. A process costs
milliseconds; a thousand of them cost the tool its users. The fixes are the same shape too:

- many files by one process: `mj_yaml_flatten_many` flattens any number of files in one awk
  (front matter only with `--front`, numbered outputs when basenames collide);
  `mj_sha256_many` hashes a list in one process; `lib/plan_json.awk` and `lib/mermaid.awk`
  build the plan's JSON and graphs in one pass over the model;
- a file into variables once: `mj_yload` turns a flat file into shell variables with one
  awk; `mj_yv` and `mj_yvlist` read them by expansion, and the catalogue, the context
  documents and the site generator read that way. The plan loads only its model rows like
  this: a record's fields are read from its flat file when asked for, because bash 3.2's
  variable table does not grow and 54 000 fields cost every command 12 s and more there;
- nothing per row that forks: the tab for `IFS` is computed once (`MJ_TAB`), a substring
  replaces a `cut`, and the generator's JSON strings and arrays are built by `jstr`,
  `jarr` and `jline` instead of a jq per value;
- the executable has the same shape: a read that chooses one record of many chooses from
  what every record already says (its front matter), and only the chosen one is asked what
  costs a `git` process — its ancestry, a diff. A served read pays a process per question,
  and a process costs whatever the machine's load makes it cost, so a question asked per
  candidate turns a page into a minute on a busy machine (`continuity.state`, I4243).

The measured deltas of each step are in the commit messages (`git log --grep perf`), the
accepted state is `baseline.json` under `.ai/repo/benchmarks/` once one is written, and the history of local runs is under `.ai/local/benchmarks/`. This
document carries no numbers on purpose: they go stale, and the files above do not.

## Benchmarking: `majordomus bench`

`bench` times every public command of [`share/commands.yaml`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/share/commands.yaml) in a
disposable repository. Nothing keeps a list: a command added to the registry is a target
from that moment, and the harness never times itself. When the tool's own suite is present,
a target's scenario is the first scenario of its fixture under `test/fixtures/commands/`,
so what is timed is what the site demonstrates and case 34 executes; otherwise it is the
bare command in an installed repository.

Cold and warm are recorded separately and never averaged together. A read-only command is
run once cold, warmed `benchmark.warmup` times, then sampled `benchmark.samples` times in
the same repository. A command that mutates state gets a fresh repository per sample: every
sample of it is cold, and it has no warm distribution. A sample is the wall-clock time of
the child process alone; setup is never inside the clock. Every distribution carries its
count, minimum, p50, p90, p95, p99, maximum, mean and standard deviation.

```
majordomus bench                       # every target
majordomus bench doctor context        # these two
majordomus bench --list                # the targets, their class and scenario
majordomus bench --format json         # the run as one document
majordomus bench --samples 30 --warmup 5
```

The command reference is the `bench` section of [`CLI.md`](@/docs/cli-specification.md); the document shapes
are in [`SCHEMAS.md`](@/docs/schemas.md).

## Evidence, baseline, check

Three things that are easy to confuse and are kept apart:

- **A run** is local evidence: `.ai/local/benchmarks/runs/<run-id>.json`, `latest.json`,
  one line per run in `history.jsonl`. It records the commit, whether the tree was dirty,
  the platform and the profile. It is ignored by git and proves nothing about another
  machine.
- **The baseline** is the accepted state: `baseline.json` under `.ai/repo/benchmarks/`, tracked,
  written only by `majordomus bench --write-baseline` on a clean tree (or with `--force`),
  in its own commit with the reason. It is reviewed like any other change.
- **The check** is `majordomus bench --check`: a fresh run compared with the baseline, per
  target and mode, on p50, p95 and p99; a value more than the policy's
  `benchmark.regression` fraction over the baseline is a `FAIL` naming the metric, both
  values and the threshold, and the command exits `10`. No baseline exits `12`; a baseline
  with another schema is not comparable and exits `15` rather than producing a number.
- **A regression needs two samples that agree.** Each sample is held to the same bound,
  baseline × (1 + threshold), and counted: a metric over its threshold on one sample (the
  only cold sample of a read-only command, or the one slow sample a small p95 rests on) is a
  `WARN` to re-measure, and does not fail. `--cold-samples <n>` takes further cold samples of
  a read-only command, each the first run in a repository of its own. Every finding names
  the samples it rests on (`on 2 of 3 sample(s)`), the runner and its 1-minute load average
  at the start and end of the run: on 2026-10-08 one cold sample of `version` read
  9 -> 23 ms on a saturated runner and failed a change that ran none of the measured code.
  The Rust executable's `bench --check` holds its baseline to the same rule (`WARN`,
  `agree/n`) and names its runner and load on the verdict line.

Wall-clock thresholds are noisy across machines, so the fractions in the policy are
conservative and relative; the exact evidence is the counters.

## Budgets

The policy declares a budget for the commands the hooks pay for: `benchmark.budget.doctor_ms`
and `benchmark.budget.watch_ms`. Each command reports its own wall time against its budget
at the end of its run, `INFO` under and `WARN` over, and never lets it change the exit code.
A budget is set after a run, not before, and the run is written into the policy beside the
number: how many samples, on what machine and in what state, and the median, p90 and max
they produced. A budget whose justification is not written beside it is the next number
nobody can defend.

Three rules make one of these answerable rather than merely present.

**From the p90 with headroom, never from the median.** A budget met half the time is a
warning that fires half the time, and a warning that is usually noise is a warning nobody
reads. How much headroom is itself a measurement: the run-to-run spread of `doctor` on one
developer machine, at a fixed corpus, is close to 4x, because wall time there is mostly the
host's concurrency. That is why the budget these keys carry refuses a gross structural
change — an index build on doctor's path, a validator that walks the whole tree several
times over — and nothing subtler. The instrument for anything subtler is `majordomus
bench`, which takes a distribution rather than one sample and compares it against a
baseline under the `regression` fractions.

**The whole command, not a phase.** `MJ_TIMING=1` names about forty phases inside `doctor`,
but there is one budget key per command because there is one reader of it
(`mj_report_budget` in `lib/doctor.sh`); nothing prints a budget cell against a phase, so a
per-phase key would be a number with no reader. What the phases are for is the coherence
check a whole-command budget has to survive: **an aggregate below the sum of the parts it
contains is wrong on the file's own evidence, before anyone measures anything.** The 3000 ms
this pair carried from 2026-09-05 to 2026-09-12 failed exactly that test — the four dearest
phases alone cost four times it.

**Two subjects, measured separately.** `.ai/repo/policy.yaml` judges these commands over
this repository's corpus; `share/skeleton/policy.yaml` judges them over a repository on the
day it adopts Majordomus. `majordomus bench doctor` measures the second, because it runs its
target in a disposable repository, and it is what moves the skeleton's pair.

## Policy

```yaml
benchmark:
  samples: 10            # warm samples per target
  warmup: 2              # unsampled runs before them
  regression:            # fractions over the baseline that --check refuses
    p50: 0.5
    p95: 0.5
    p99: 0.6
  budget:                # reported by doctor and watch, WARN never exit
    doctor_ms: 100000    # measured; the policy records the twenty runs behind each
    watch_ms: 60000
```

Every key is read with `mj_pol_req`: declared or refused, no reader-side default.

## Profile reads

This is the baseline the profile resolver (ADR 0232) is measured against. It was taken
before the resolver exists, while every command still reads its profile through
`mj_load_profile`. The trace of every reader is in [`PROFILES.md`](@/docs/profiles.md).

Conditions:

<div class="overflow-x-auto" tabindex="0">

| | |
|---|---|
| Commit | d7fd9a36170 (origin/master at the time), worktree clean |
| Tool | `bin/majordomus`, the shell lifecycle. No cargo build: `start` and `check --explain` read a profile in shell |
| Host | Apple M5 Pro, 18 cores, macOS 26.5.1, GNU bash 5.3.15 |
| Host load | 1-minute load average 40.43 at the start and 47.76 at the end. The machine was shared with other sessions' builds, which explains the spread |
| When | 2026-11-07, 15:22:37Z to 15:29:45Z |
| Fixture | a fresh `git init` plus `majordomus init` in a scratch directory, never this repository |
| Samples | 9 per command and profile, taken in sequence, no warm-up discarded |

</div>


Wall time in milliseconds. The interquartile range is p75 minus p25:

<div class="overflow-x-auto" tabindex="0">

| Command | Profile | min | median | max | IQR |
|---|---|---:|---:|---:|---:|
| `start --profile <p>` | debugging | 1012 | 1213 | 2196 | 665 |
| `start --profile <p>` | deep-work | 858 | 1236 | 1754 | 620 |
| `start --profile <p>` | implementation | 1288 | 2389 | 3967 | 1453 |
| `start --profile <p>` | routine | 1238 | 1890 | 2890 | 697 |
| `check --explain` | debugging | 1804 | 2193 | 3813 | 1307 |
| `check --explain` | deep-work | 1637 | 2107 | 4067 | 805 |
| `check --explain` | implementation | 1906 | 3737 | 6303 | 1927 |
| `check --explain` | routine | 2120 | 2747 | 4363 | 1127 |
| `mj_yaml_flatten <profile>` alone | debugging | 4 | 10 | 12 | 5 |
| `mj_yaml_flatten <profile>` alone | deep-work | 4 | 9 | 15 | 6 |
| `mj_yaml_flatten <profile>` alone | implementation | 6 | 21 | 39 | 14 |
| `mj_yaml_flatten <profile>` alone | routine | 5 | 9 | 11 | 4 |

</div>


The profile parse is roughly 10 ms of a 1 to 4 s command. In the same fixture,
`MJ_TIMING=1 majordomus check --explain` counted 66 `yaml_flatten` calls and 3 cache hits,
and only one of those flattens is the profile. A resolver therefore saves little time by
reading the profile faster. What it buys is one answer in place of eight readers. The
brief's targets of 50 ms warm and 150 ms cold for resolution belong to the brief. The
target that binds is the one the resolver's own bench records and the policy then
declares. No profile-dependent difference is visible here above the load noise:
`implementation` ran third, during the busiest minutes.

The command that measured it. It takes the worktree, a scratch fixture directory and the
number of runs, and prints `command<TAB>profile<TAB>ms`:

<!-- majordomus:unrun a timing run over every profile in a scratch fixture, minutes long and load-sensitive; the table above is its recorded output -->
```bash
set -u; WT="$1"; FX="$2"; N="${3:-9}"; unset MAJORDOMUS_SHARE; MJ="$WT/bin/majordomus"
rm -rf "$FX"; mkdir -p "$FX"; cd "$FX" || exit 1
git init -q . && git config user.email b@b && git config user.name b
git commit -q --allow-empty -m root; "$MJ" init >/dev/null 2>&1
git add -A >/dev/null 2>&1; git commit -qm init >/dev/null 2>&1; mkdir -p lib
ms() { perl -MTime::HiRes=time -e 'printf "%d\n", time()*1000'; }
for p in $(for f in .ai/repo/profiles/*.yaml; do basename "$f" .yaml; done); do
  for i in $(seq 1 "$N"); do
    t0=$(ms); "$MJ" start "bench $p $i" --scope lib --profile "$p" >/dev/null 2>&1; t1=$(ms)
    "$MJ" check --explain >/dev/null 2>&1; t2=$(ms)
    printf 'start\t%s\t%s\nexplain\t%s\t%s\n' "$p" $((t1-t0)) "$p" $((t2-t1))
    printf '# Reason\nbenchmark run\n' > "$FX/.note.md"
    "$MJ" finish --outcome no_match --note "$FX/.note.md" >/dev/null 2>&1
  done
done
```

The flatten row came from sourcing `lib/common.sh` in that fixture and timing
`mj_yaml_flatten .ai/repo/profiles/<p>.yaml` nine times per profile with
`$EPOCHREALTIME`. Repeat the whole run on an idle host before comparing a resolver against
it. A load average near 45 on 18 cores spreads one sample by a factor of two.

## What the runtime costs: `scripts/fabric-baseline`

Majordomus Fabric would move connectivity to one user-scoped host agent. Before any such claim
(its gate G1), `scripts/fabric-baseline` measures today's model. That model is one shared server
per checkout (ADR 0003, ADR 0044), started by the first client or by `env enter` (ADR 0043),
with every later client a bridge. The script builds disposable repositories, brings that model
up and records what it costs:

<!-- majordomus:unrun it builds the executable and runs L3 (ten servers, twenty clients) for minutes; case 4663 runs the script at L1 and L2 against a built executable -->
```bash
just build
scripts/fabric-baseline --level L3 --runs 5 --bin apps/majordomus-cli/target/debug/majordomus --out /tmp/l3.json
```

<div class="overflow-x-auto" tabindex="0">

| Level | Repositories | Checkouts | Concurrent MCP sessions |
|---|---|---|---|
| L1 | 1 | 1 | 1 |
| L2 | 1 | 2 (a linked worktree) | 4 |
| L3 | 2 | 10 | 20 |

</div>


Every run does the following for every checkout, in an order that alternates between runs:

1. a cold `env enter`, the wait until its server is ready, and a warm `env enter`;
2. every client at once: MCP initialize, one canonical read (`tools/call majordomus_peers`),
   held for `--hold` seconds and then detached;
3. while the clients are attached, a sample of the fixture's own processes: servers and clients,
   their TCP listeners, UDP sockets and Unix-domain sockets, aggregate and peak RSS, and file
   descriptors;
4. every server is stopped through its own lease.

The document (`majordomus-fabric-baseline/v1`) holds every run's raw samples, the p50/p95/p99
of each latency, failures beside the attempts they came from, the machine, and the entry budgets
of `.ai/repo/policy.yaml`. The budgets are printed and never changed by a measurement. The
machine is its system, its processors, its load as the run began, the time and the command. Its
name and its paths are left out. Compare two documents only from one machine under one load.

The baseline counts each attempt and protects existing work.

- A failure is counted, never dropped. With `--kill-one-server`, a server dies just before its
  clients attach, and samples plus failures still equal attempts. A JSON-RPC error or an MCP
  tool error counts as a failed attachment, even if the request ID matches.
- It runs only in a fixture it made. A directory that is not empty and not marked, or one inside
  a git work tree, is refused (exit 3) before anything starts. A marked directory gets a fresh
  measurement directory on each invocation. Bash 3.2 uses the clock in jq. Bash 5 uses its own clock.

Case 4663 proves the L1 positive, the refusals and the killed server. Case 4722 proves that a
refused or half-written answer is not an attachment, and the rest of what this section says of
the document and the fixture. The numbers depend on the machine and are attached to the change
that uses them. They are not committed as a budget.

## Working on performance

1. Measure first: `MJ_TIMING=1 bin/majordomus <command>` and read the ranking.
2. Change the smallest thing that removes the repeated work; prefer one process for many
   items over a cache, because a cache is a second thing that can be believed.
3. Prove the output unchanged: the case that covers the code path, and for a generator a
   byte comparison of its output before and after.
4. Measure again, and put both numbers in the commit message.
5. Run `majordomus bench <command>` and, when the change is accepted, update the baseline
   in its own commit.

What is not done, on purpose: no cross-process result cache (the batch reads made it
unnecessary; if one is ever added it must not change any observable result and must be
proved by a case over every read-only command), no hot reload, no metrics service, no
dashboard.
{% endraw %}
