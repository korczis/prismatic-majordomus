# Compare BioCortex NCM and Majordomus on the same questions

This experimental workflow extends [the memory benchmark](MEMORY-BENCHMARK.md). It does not claim that a particular NCM release has been tested. BioCortex advertises [Coding & Agents over local MCP](https://ncm.biocortexai.eu/coding-agents.html). The implemented binding supports **stdio, one disposable profile per process, one string input per tool, and text-block results**. A different interface needs a reviewed binding. Do not invent tool names or silently substitute another product. A server handshake alone does not establish NCM engine generation.

## Offline: replay already recorded evidence

<!-- majordomus:unrun the replay needs two recorded runs the reader chooses; case 4939 runs the four test files -->
```sh
node --test scripts/lib/memory-bench/paired-replay.test.mjs scripts/lib/memory-bench/shared-context-cap.test.mjs scripts/lib/memory-bench/paired-verify.test.mjs scripts/lib/memory-bench/preregistration.test.mjs
node scripts/memory-pair.mjs html "$RUN_A" "$RUN_B" > /tmp/paired.html
node scripts/memory-pair.mjs json "$RUN_A" "$RUN_B" > /tmp/paired.json
```

Select two real recorded `memory-bench-run/v1` files with matching methodology, pinned dataset, prompts, models, scenarios and reads. For new coordinated runs the plan, repeat and cap must match too. Legacy files without a paired envelope are diagnostic only. Expand individual questions in the HTML for the two answers and reference. Bars count **judge-exact answers**, not micro-F1. Failures stay in the denominator. The CLI JSON includes source file hashes. Replaying a recording is deterministic; freshly invoking the model is not.

## Configure a disposable local NCM installation

Use an authorised installation permitting automated evaluation. Verify the vendor's disposable profile argument in a disposable OS account or container: changing HOME alone is not a sandbox. Never point at personal, production or shared memories. Do not activate a subscription or accept terms automatically. Use an installed, lockfile-pinned Node MCP SDK compatible with the 1.x client API (`@modelcontextprotocol/sdk`); `sdk_root` is its project directory. Verify the native release, edition and NCM core version independently of the MCP launcher. When the binary is an interpreter or wrapper, separately pin the wrapper and payload before attributing results. Only the launcher binary hash is currently enforced.

Local config shape (placeholders, not vendor flags or tool names; do not commit it):

```json
{"command":"/absolute/trusted-vendor-launcher","command_sha256":"<64 hex>","args":["<documented-profile-option>","{dir}"],"isolated_profile_verified":true,"sdk_root":"/absolute/locked-sdk-project","expected":{"name":"<from probe>","version":"<from probe>"},"mapping":{"writeTool":"<observed>","writeField":"<observed>","readTool":"<observed>","readField":"<observed>"}}
```

<!-- majordomus:unrun it starts a licensed local NCM installation, which a test machine does not have -->
```sh
node scripts/memory-external-run.mjs probe "$NCM_CFG"
```

Probe starts the pinned process, discovers actual advertised schemas and makes no model calls. Verify semantic mapping: raw memory/context is not a final model answer, an echo, or a status line. Check whether text blocks wrap a structured envelope. Reject a mapping that does not return the actual memory text. Unsupported transport/schema is a blocker, not zero recall.

## Live: one pilot, both products, one plan

Prerequisites: native Majordomus binary supporting `knowledge recall`; clean pinned xmemory dataset; validated NCM config; working, authorised synthesis and judge transport; external/private result directory. Use an externally capped model account as well: the runner's caps count every attempt, retries included, and price each from recorded runs, but they are not the provider's final bill. Model calls can transmit synthetic questions and recalled content to the configured model provider. Do not use private user data.

<!-- majordomus:unrun it makes paid model calls against a local NCM installation; case 4939 proves its refusals without either -->
```sh
export MAJORDOMUS_BIN="$(command -v majordomus)"
node scripts/memory-bench.mjs fetch --dir "$DATASET"
MEMORY_BENCH_ALLOW_MODEL_CALLS=1 MEMORY_BENCH_LIMIT_BYTES=2048 \
  MEMORY_BENCH_REPEATS=1 MEMORY_BENCH_MAX_CALLS=128 MEMORY_BENCH_MAX_USD=2 \
  node scripts/memory-external-run.mjs pair "$NCM_CFG" "$DATASET" end_to_end "$PRIVATE_DIR" corporate
```

Before the first model call the launcher checks the plan size and dataset, writes `plan.json`, and performs a write/read visibility and cross-profile isolation canary. One run replays the same chronological writes and questions for both sides. The common UTF-8 byte limit charges the **actual rendered memory bullets** before synthesis and preserves returned order; the query and identical fixed prompt are not charged. Native retrieval uses `majordomus-recall-512` to select candidates; the outer cap is **bytes, not tokens**. This compares effective supplied context, not equal internal compute or equal memory size. More repetitions alternate adapter order. `run` instead of `pair` records only the external side and is not an equal-budget comparison.

Open the printed private `pair-*/pair-1.html`. `pair-1.json` is the per-read projection; the raw files contain the grader and retrieval trace. `receipt.json` lists input file hashes, calls, errors and the budget ledger. Keep the plan and all repeats. A partially completed job has no successful receipt; errors produce a nonzero exit even when a diagnostic report exists. Model-provider failures can still limit repeatability. Do not present one pair as a product ranking. No public NCM comparison has been established by adding this code. This pilot is exploratory: the evaluation is the registered jobs (see "Pre-registration and holdout" below). Before public results: the registered jobs run in full, verified build identity, measured coverage, and privacy/licensing review.

## Verify a job, and cap what it may spend

<!-- majordomus:unrun it reads a private job directory a live pair wrote; case 4939 runs verify on synthetic jobs -->
```sh
node scripts/memory-external-run.mjs verify "$PRIVATE_DIR"/pair-XXXX \
  [--expect-receipt SHA256] [--native "$MAJORDOMUS_BIN"] [--config "$NCM_CFG"] [--dataset "$DATASET"]
```

`verify` reads a job directory and calls no model. It exits 0 with a JSON summary only when everything holds; otherwise it exits 4 with one finding per line. It recomputes every recorded hash: the code from the runner's commit (a plan frozen from a dirty checkout cannot be verified), the scenarios, questions and prompts (from `--dataset`, else from the committed runs that recorded the pinned commit), the price table, the plan, every raw file and the receipt. It binds each raw run to the frozen plan: the same planned questions, references and chronology, the same players in their places, the same prompts, models, dataset, methodology version and byte cap. It renders `pair-N.json` and `pair-N.html` again and compares them byte for byte. It refuses fake, missing, incomplete, reused or duplicated runs, removed failures, future writes, mixed units, datasets or methodology versions across the jobs given together, and private paths or account names in the projections. Its summary pools micro precision, recall and F1 from the per-question counts, never from averaged percentages, and counts exact answers against every planned question. `--expect-receipt` binds the job to a digest quoted elsewhere, for example in a pull request; without it, somebody who rewrites both a raw file and the receipt is caught only by the plan binding and the recomputed counts. `--native` and `--config` recompute the binary and launcher hashes, which `verify` otherwise names as not rechecked.

`MEMORY_BENCH_MAX_USD` caps dollars beside `MEMORY_BENCH_MAX_CALLS`, which caps transport attempts. Both are frozen in `plan.json` before the first call, with a per-call price table: for each model, the highest cost one call is recorded to have cost in the committed runs of the methodology. A model no run prices is `unknown`, never 0, and with a dollar cap set the plan is refused before anything runs. Before every attempt, retries included, the runner refuses the one that would pass either cap. An attempt is charged the cost the CLI reports, or its table price when it reports none. The receipt's `budget` ledger records the attempts, the reported and charged dollars, and how many attempts had an unknown cost. A raw run's `usage.cost_usd` keeps its recorded format, so 0 can still mean "not reported" there; the ledger is where an unknown cost is said.

## Pre-registration and holdout

`.ai/repo/benchmarks/memory/preregistration.json` declares the whole evaluation before any registered job runs. It follows the shape and versioning of `methodology.json`: each version has a dated `versions` entry, a change after a registered job ran is a new version, and jobs of two versions are never pooled. It fixes:

- **Cohorts.** The frozen holdout is primary and independent: 6 scenarios in 3 domains, 144 writes and 36 questions, 6 of each of six kinds. `end_to_end` is secondary and seen, because knowledge recall was designed on it: 4 domains, 52 writes, 109 questions. Splitwise is left out. Methodology v3 records its held-out half as only weakly held out, and data already seen is not an independent holdout.
- **Unit and budgets.** The unit is UTF-8 bytes of the rendered bullets (`appendix-b-utf8-prefix/v1`). The holdout runs at 1024 and 2048 bytes and `end_to_end` at 1024 only: no `end_to_end` history reaches 2048 bytes, so that cap would never bind. There is no tokenizer cohort; one added later is separate, with its tokenizer pinned.
- **Repeats and uncertainty.** Each question runs twice, with the order alternated. Uncertainty is clustered by scenario (CR1, t with G - 1 degrees of freedom). With fewer than 10 clusters, which is the case for both cohorts, every interval carries the declared limitation.
- **Tracks.** Native, equal synthesis budget, and retrieval-only. Retrieval-only is computed only on the holdout, which has gold source ids, and only for players whose references map to writes. NCM's opaque text blocks read `unsupported`, never 0.
- **Metrics.** The primary metric is exact answers over all planned reads, reported with coverage, error rate and the evaluated subset. Micro-F1 is pooled from the original numerators and denominators. Latency is p50/p95 for write, retrieval, synthesis and grading separately. Tokens and cost per correct answer are reported too: an unknown cost is `unknown`, and a licence fee is kept separate.
- **Baselines.** BM25 runs in the equal-budget and native tracks, full-history in the native track only. Neither is an external product.
- **Rules.** The primary comparison is `holdout.equal_synthesis_budget.1024`. The decision rule, the drilldown selection and the stopping rule are fixed too.

`majordomus-recall-256` and `majordomus-recall-512` are how Majordomus selects candidates for the 1024- and 2048-byte caps. They do not promise that NCM spent equal compute.

`.ai/repo/benchmarks/memory/holdout/v1.json` is the frozen holdout. It is synthetic and was written for this benchmark before any adapter ran on it; it holds no third-party or private data. Each question carries its gold answer, its gold source ids (writes `w1`..`wN`) and its kind. The pre-registration pins the file's sha256. `scripts/lib/memory-bench/holdout.mjs` refuses a file whose hash or kind distribution differs, a gold source written after its question, and any other shape. A new holdout is a new file and a new pre-registration version.

To run a registered job, name it. The runner refuses a launch whose operation, scenarios, byte cap or repeats differ from the job before it reads any configuration:

<!-- majordomus:unrun it makes paid model calls against a local NCM installation; case 4939 proves the registered launch's refusals without either -->
```sh
MEMORY_BENCH_ALLOW_MODEL_CALLS=1 MEMORY_BENCH_REGISTERED_JOB=holdout.equal_synthesis_budget.1024 \
  MEMORY_BENCH_LIMIT_BYTES=1024 MEMORY_BENCH_REPEATS=2 MEMORY_BENCH_MAX_CALLS=320 MEMORY_BENCH_MAX_USD=5 \
  node scripts/memory-external-run.mjs pair "$NCM_CFG" "$DATASET" holdout "$PRIVATE_DIR" ALL
```

A registered plan freezes the job id, the record's sha256, the primary metric, and the holdout's sha256 and kind distribution. The job writes `evaluation.json` from its raw runs. `verify` refuses a registered job in any of these cases:

- it deviates from its job: budget, repeats, scenarios, players, candidate plan, metric, holdout or kinds;
- the record was edited after the job registered under it;
- its runs replayed another holdout;
- its `evaluation.json` does not derive from the raw runs. The finding names a retrieval-only score where the track is unsupported, and micro-F1 averaged from percentages.

A job with no registration, such as the first corporate pilot, is exploratory. `verify` says so, and its result is never the registered evaluation. The runner runs only the registered pair jobs. The BM25 and native-track jobs are declared, but the runner has no operation for them yet.
