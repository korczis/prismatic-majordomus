# Compare a local external memory with Majordomus

This experimental workflow extends [the existing runner](MEMORY-BENCHMARK.md). It does not claim that a particular NCM release has been tested. BioCortex describes a local MCP product: [Coding & Agents](https://ncm.biocortexai.eu/coding-agents.html). The implementation here supports a configurable **stdio server with a fresh profile per process, one string input per tool, and text-block results**. A different transport, mandatory tool fields or structured output requires a reviewed binding. Do not guess names or silently substitute another product. A client handshake identifies the MCP server; it does not by itself prove the NCM engine generation.

## Replay first (free, offline)

From the benchmark branch, select two existing `memory-bench-run/v1` JSON files from `.ai/repo/benchmarks/memory/runs/end_to_end/` with the same method, models, scenarios and reads. JSON filenames are recorded run IDs, not adapter aliases.

```sh
node scripts/memory-pair.mjs html "$RUN_A" "$RUN_B" > /tmp/paired.html
node scripts/memory-pair.mjs json "$RUN_A" "$RUN_B" > /tmp/paired.json
node --test scripts/lib/memory-bench/paired-replay.test.mjs
```

Open the HTML locally. The two bars count reads marked exactly correct by the existing judge; expand a question to see the reference and both answers. Failures are part of the denominator. The JSON also includes raw file hashes. These are private replay files: never publish them without reviewing their contents and rights. A pair alone is not a publishable result or a multi-run estimate.

## Probe an isolated installation, without model calls

Use a licensed installation that supports automated evaluation and an explicit disposable profile. Verify that profile isolation works in a disposable OS account or container: changing HOME is not a sandbox. Do not install a trial, accept terms, share a personal memory or buy model credits in CI. Use an already installed, lockfile-pinned Node MCP SDK compatible with the 1.x client API (`@modelcontextprotocol/sdk`); `sdk_root` is the directory from which Node resolves it. The launcher must be a trusted executable; for an interpreter or wrapper additionally pin the vendor payloads, SDK and wrapper before attributing results. Only the executable hash is currently enforced by the launcher.

Local config shape (placeholders, not vendor flags or MCP tool names):

```json
{"command":"/absolute/trusted-vendor-launcher","command_sha256":"<64 hex>","args":["<documented-profile-option>","{dir}"],"isolated_profile_verified":true,"sdk_root":"/absolute/locked-sdk-project","expected":{"name":"<from probe>","version":"<from probe>"},"mapping":{"writeTool":"<observed>","writeField":"<observed>","readTool":"<observed>","readField":"<observed>"}}
```

```sh
node scripts/memory-external-run.mjs probe "$NCM_CFG"
```

Inspect identities and schemas and verify the semantics against vendor documentation. A tool emitting final answers, echoing the query instead of returning memory, or returning a JSON envelope in a text block is not automatically equivalent to a raw-memory retriever. The single isolation canary is a smoke test, not a proof of lifetime isolation. Stop at `UNSUPPORTED` if the installation does not meet these prerequisites.

## Run the same task on both sides

Use the pinned dataset and a private output directory **outside** the checkout. The default CLI transport uses the repo's configured synthesiser and judge; verify credentials, model version, allowed spend and licensing first. Probe and replay do not require model calls. This experimental launcher does not enforce a monetary ceiling; use a capped external account or supervised one-scenario run. No automated full paid run.

```sh
node scripts/memory-bench.mjs fetch --dir "$DATASET"
node scripts/memory-bench.mjs run --suite end_to_end --adapter majordomus-recall-512 --only corporate --runs 1 --concurrency 1 --dataset "$DATASET" --out "$PRIVATE_DIR/native"
MEMORY_BENCH_ALLOW_MODEL_CALLS=1 node scripts/memory-external-run.mjs run "$NCM_CFG" "$DATASET" end_to_end "$PRIVATE_DIR/ncm" corporate
# RUN_A = native/end_to_end/<actual generated file>; RUN_B = ncm/<actual generated file>.
node scripts/memory-pair.mjs html "$RUN_A" "$RUN_B" > "$PRIVATE_DIR/pair.html"
```

The native adapter has an explicit retrieval budget. The external adapter passes opaque text blocks in vendor order, so this is a **native-context diagnostic**, not an equal-budget contest. No NCM tool receives the grader's labels, scenario object, future writes or the user's real sessions. The executable runs locally; model calls may send the synthetic dataset and returned context to the configured model provider. Use only material permitted for that processing. Public scores require a predeclared common context budget, known builds, repeat runs, per-read evidence and release review. Unknown, unsupported, vendor-reported and measured are distinct states; none of the first three is a numeric zero.
