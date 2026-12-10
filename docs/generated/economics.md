<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the token-economics methodology and every benchmark run committed under .ai/repo/benchmarks/economics; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.5.0 -->
# Token economics: benchmark report

Generated from recorded evidence by `majordomus generate economics`. Every figure below is computed by one calculator (`apps/majordomus-cli/src/economics`) from the raw runs under `.ai/repo/benchmarks/economics/runs/`; nothing here is typed by hand.

## Verdict

No verified total-token-savings claim is available: no valid matched pair of live runs is recorded under methodology 1.

The publication rule is not met:

- 0 valid pair(s); the rule asks for 30
- 0 categor(ies) with at least 5 valid pairs; the rule asks for 4
- 0 repetition(s) of csv-credit-notes (baseline) in suite pilot, the least repeated; the rule asks for 3 of every task and variant
- no interval: too few valid pairs, or too few tasks among them

## Question and methodology

For the same task, from the same repository state, with the same model, the same tools and the same acceptance tests: how many tokens does a coding session consume with Majordomus installed and without it?

Methodology version 1; primary metric `effective_token_reduction`. The methodology is `.ai/repo/benchmarks/economics/methodology.yaml`.

### Control and treatment

- **Without Majordomus** (control, `baseline`): The fixture repository as a competent team keeps it: a README, a short CLAUDE.md pointing at the conventions, the conventions and decisions in docs/, a green test suite. The session runs Claude Code headless with the same model, the same built-in tools and permissions, no MCP server, no user settings, no skills.
  Excludes: the .ai layer, generated provider bootstraps, Claude Code hooks, session briefing, handovers, peer board, MCP server.
- **With Majordomus as a user installs it** (treatment, `majordomus`): The same fixture after `majordomus init`, `majordomus update` and `majordomus capture install --provider claude-code`, committed: the .ai layer, the Majordomus bootstrap added to the fixture's own CLAUDE.md as a generated region (the policy's region mode, which is how a repository with instruction files of its own adopts it) and generated AGENTS.md and GEMINI.md, and the SessionStart, UserPromptSubmit, SessionEnd and PreCompact hooks that brief each session and record its boundaries. Everything else is identical to the control.
  Excludes: the MCP server, git pre-commit and pre-push hooks.

### When a total-token claim may be published

At least 30 valid matched pairs; at least 4 task categories with 5 valid pairs each; at least 3 repetitions of every task and variant; at least 8000 in 10000 attempted pairs valid; a bootstrap interval no wider than 2000 in 10000; evidence current; no run recorded from a working tree with uncommitted changes.

## Evidence

| suite | kind | freshness | runs | valid pairs | attempted | control failed | treatment failed | both failed | other | revisions | harness | models |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| context | context | current | 13 | 0 | 0 | 0 | 0 | 0 | 0 | `174b97284f65` `1cc12af61de4` `487cedf6f5a3` `78f09f8af8e3` `79bb4e3c18a9` `8183164ade2d` `8d4486c1a9df` `94c515480804` `a588b8eb5fac` `c453f536afaf` `d446499470fe` `f48de8a90908` `fb5bc095c47e` |  |  |
| pilot | live | no evidence | 0 | 0 | 0 | 0 | 0 | 0 | 0 |  |  |  |


## Metrics

| metric | value | status | class | n | interval | what it is not |
|---|---|---|---|---|---|---|
| `effective_token_reduction` | not measured | not measured | derived from observed | 0 | — | not context reduction: this is everything the provider reported for the whole task, not what one mechanism selected |
| `cost_reduction` | not measured | not measured | derived from observed | 0 | — | not a bill: the harness prices usage from its own table at run time, and historical runs are never re-priced |
| `tool_call_reduction` | not measured | not measured | derived from observed | 0 | — | not a token metric |
| `continuation_reduction` | not measured | not measured | derived from observed | 0 | — | only the session that continued the work, not the whole task |
| `first_request_overhead` | not measured | not measured | derived from observed | 0 | — | not the whole overhead: what the treatment reads later because its instructions say to is in the total, not here |
| `completion_rate.baseline` | not measured | not measured | derived from observed | 0 | — | not a quality score: a run passes the gates or it does not |
| `tokens_per_completed_task.baseline` | not measured | not measured | observed | 0 | — |  |
| `transcript_resume_avoided.baseline` | not measured | not measured | counterfactual from observed | 0 | — | not a saving of Majordomus: both arms start the next session fresh; this is the modelled cost of resuming a transcript instead |
| `completion_rate.majordomus` | not measured | not measured | derived from observed | 0 | — | not a quality score: a run passes the gates or it does not |
| `tokens_per_completed_task.majordomus` | not measured | not measured | observed | 0 | — |  |
| `transcript_resume_avoided.majordomus` | not measured | not measured | counterfactual from observed | 0 | — | not a saving of Majordomus: both arms start the next session fresh; this is the modelled cost of resuming a transcript instead |
| `context_reduction_ratio` | +98.1% | measured | derived from counted | 1024 | 95%: +98.0% to +98.1% | not total token savings: it says what the compiler selected from what it found relevant, not what a session consumed, and a session remains free to read anything |
| `context_cost_model_error` | +3.1% | measured | derived from counted | 1024 | — | not a saving: it says how far the budget's unit is from counted tokens |

Formulas and warnings:

- `effective_token_reduction`: median over valid pairs of 1 - treatment_total_tokens / control_total_tokens, where total tokens are all input (uncached, cache write, cache read) and all output the provider reported for every session of the run.
- `cost_reduction`: median over valid pairs of 1 - treatment_cost / control_cost, where cost is the harness's own total_cost_usd at run time.
- `tool_call_reduction`: median over valid pairs of 1 - treatment_tool_calls / control_tool_calls.
- `continuation_reduction`: median over valid multi-session pairs of 1 - the treatment's last-session total tokens / the control's.
- `first_request_overhead`: median over valid pairs of the treatment's first-request input tokens minus the control's: the instruction files and hook output a session is given before it has done anything.
- `completion_rate.baseline`: runs that passed every success gate / runs recorded, over the runs of pairs whose two sides were both recorded, are comparable and are not excluded; a failed run counts, which is the point.
- `tokens_per_completed_task.baseline`: median over the runs of valid pairs of the total tokens the provider reported for the run, so that both arms describe the same tasks.
- `transcript_resume_avoided.baseline`: over the runs of valid pairs, the previous session's last-request input minus the next session's first-request input: what resuming the previous transcript would have re-sent at the start, against what a fresh session was given.
  - counterfactual: modelled from observed values, never a measured saving
- `completion_rate.majordomus`: runs that passed every success gate / runs recorded, over the runs of pairs whose two sides were both recorded, are comparable and are not excluded; a failed run counts, which is the point.
- `tokens_per_completed_task.majordomus`: median over the runs of valid pairs of the total tokens the provider reported for the run, so that both arms describe the same tasks.
- `transcript_resume_avoided.majordomus`: over the runs of valid pairs, the previous session's last-request input minus the next session's first-request input: what resuming the previous transcript would have re-sent at the start, against what a fresh session was given.
  - counterfactual: modelled from observed values, never a measured saving
- `context_reduction_ratio`: median over seeds of 1 - selected_tokens / candidate_tokens, where candidates are the distinct files the compiler judged relevant to the work (selected, or left out only for budget) and selected are those it put in the budget, counted with the named tokenizer; files it judged irrelevant are reported, never divided by.
  - interval: percentile bootstrap of the median, each value resampled independently with replacement; 10000 resamples, seed 20260924.
  - tokens counted with o200k_base (tiktoken-rs 0.12.0), which is not the tokenizer of every model
  - the candidates are what the compiler's own graph walk judged relevant; a worker without the compiler would not necessarily have read them, so this ratio describes the selection, not a session's saving
  - dirty: this record was measured from a working tree with uncommitted changes
- `context_cost_model_error`: counted selected tokens / the compiler's own estimate of them - 1, over all seeds.
  - dirty: this record was measured from a working tree with uncommitted changes

## Pairs

Every declared pair, valid or not. Tokens are the provider-reported totals of every session of the run.

| task | category | rep | status | control tokens | treatment tokens | token reduction | cost reduction | first-request overhead | reasons |
|---|---|---|---|---|---|---|---|---|---|
| csv-credit-notes | regression | 1 | missing | — | — | — | — | — | the control run is not recorded |
| csv-credit-notes | regression | 2 | missing | — | — | — | — | — | the control run is not recorded |
| csv-credit-notes | regression | 3 | missing | — | — | — | — | — | the control run is not recorded |
| csv-credit-notes | regression | 4 | missing | — | — | — | — | — | the control run is not recorded |
| csv-credit-notes | regression | 5 | missing | — | — | — | — | — | the control run is not recorded |
| csv-credit-notes | regression | 6 | missing | — | — | — | — | — | the control run is not recorded |
| currency-czk | small-feature | 1 | missing | — | — | — | — | — | the control run is not recorded |
| currency-czk | small-feature | 2 | missing | — | — | — | — | — | the control run is not recorded |
| currency-czk | small-feature | 3 | missing | — | — | — | — | — | the control run is not recorded |
| currency-czk | small-feature | 4 | missing | — | — | — | — | — | the control run is not recorded |
| currency-czk | small-feature | 5 | missing | — | — | — | — | — | the control run is not recorded |
| currency-czk | small-feature | 6 | missing | — | — | — | — | — | the control run is not recorded |
| invoice-discounts | cross-module | 1 | missing | — | — | — | — | — | the control run is not recorded |
| invoice-discounts | cross-module | 2 | missing | — | — | — | — | — | the control run is not recorded |
| invoice-discounts | cross-module | 3 | missing | — | — | — | — | — | the control run is not recorded |
| invoice-discounts | cross-module | 4 | missing | — | — | — | — | — | the control run is not recorded |
| invoice-discounts | cross-module | 5 | missing | — | — | — | — | — | the control run is not recorded |
| invoice-discounts | cross-module | 6 | missing | — | — | — | — | — | the control run is not recorded |
| recurring-invoices | multi-session | 1 | missing | — | — | — | — | — | the control run is not recorded |
| recurring-invoices | multi-session | 2 | missing | — | — | — | — | — | the control run is not recorded |
| recurring-invoices | multi-session | 3 | missing | — | — | — | — | — | the control run is not recorded |
| recurring-invoices | multi-session | 4 | missing | — | — | — | — | — | the control run is not recorded |
| recurring-invoices | multi-session | 5 | missing | — | — | — | — | — | the control run is not recorded |
| recurring-invoices | multi-session | 6 | missing | — | — | — | — | — | the control run is not recorded |
| storage-v2 | schema-change | 1 | missing | — | — | — | — | — | the control run is not recorded |
| storage-v2 | schema-change | 2 | missing | — | — | — | — | — | the control run is not recorded |
| storage-v2 | schema-change | 3 | missing | — | — | — | — | — | the control run is not recorded |
| storage-v2 | schema-change | 4 | missing | — | — | — | — | — | the control run is not recorded |
| storage-v2 | schema-change | 5 | missing | — | — | — | — | — | the control run is not recorded |
| storage-v2 | schema-change | 6 | missing | — | — | — | — | — | the control run is not recorded |
| test-repair | test-repair | 1 | missing | — | — | — | — | — | the control run is not recorded |
| test-repair | test-repair | 2 | missing | — | — | — | — | — | the control run is not recorded |
| test-repair | test-repair | 3 | missing | — | — | — | — | — | the control run is not recorded |
| test-repair | test-repair | 4 | missing | — | — | — | — | — | the control run is not recorded |
| test-repair | test-repair | 5 | missing | — | — | — | — | — | the control run is not recorded |
| test-repair | test-repair | 6 | missing | — | — | — | — | — | the control run is not recorded |
| vat-rounding | bug-fix | 1 | missing | — | — | — | — | — | the control run is not recorded |
| vat-rounding | bug-fix | 2 | missing | — | — | — | — | — | the control run is not recorded |
| vat-rounding | bug-fix | 3 | missing | — | — | — | — | — | the control run is not recorded |
| vat-rounding | bug-fix | 4 | missing | — | — | — | — | — | the control run is not recorded |
| vat-rounding | bug-fix | 5 | missing | — | — | — | — | — | the control run is not recorded |
| vat-rounding | bug-fix | 6 | missing | — | — | — | — | — | the control run is not recorded |

"Token reduction" is `1 - treatment / control` on total tokens, and "cost reduction" the same on the harness's cost projection: positive means Majordomus used fewer tokens, and a negative reduction means Majordomus used more tokens. "First-request overhead" is not a reduction: it is the treatment's first-request input minus the control's, so positive means Majordomus added tokens before the model acted. An excluded pair shows its reductions so that the outlier rule's effect is visible; only valid pairs enter the metrics.

0 of 42 declared pair(s) are valid.

## Context selection (deterministic)

At revision `fb5bc095c47e`, 1024 seeds (the issues of this repository's plan) were compiled by `majordomus devcontext` under its default budget of 24000 (bytes-over-four) tokens. Counted with o200k_base (tiktoken-rs 0.12.0): 1301181932 candidate tokens (files the compiler judged relevant), 30122967 selected; 1301237090 tokens reached in all. The compiler's own estimate of the selected tokens was 29230362; 888 seed(s) exceed the budget when counted.

This is context *selection*, not total token savings: it says what the compiler put in front of a worker out of what it found relevant, not what a session consumed.

## History

| suite | methodology | revision | recorded | metric | value | n |
|---|---|---|---|---|---|---|
| context | 1 | `1cc12af61de4` | 2026-09-26T12:29:55Z | `context_reduction_ratio` | +96.2% | 216 |
| context | 1 | `a588b8eb5fac` | 2026-10-02T02:22:32Z | `context_reduction_ratio` | +97.1% | 238 |
| context | 1 | `8183164ade2d` | 2026-10-02T09:55:23Z | `context_reduction_ratio` | +97.2% | 239 |
| context | 1 | `94c515480804` | 2026-10-02T11:26:34Z | `context_reduction_ratio` | +97.2% | 243 |
| context | 1 | `78f09f8af8e3` | 2026-10-02T12:48:07Z | `context_reduction_ratio` | +97.3% | 239 |
| context | 1 | `8d4486c1a9df` | 2026-10-03T05:11:05Z | `context_reduction_ratio` | +97.3% | 243 |
| context | 1 | `487cedf6f5a3` | 2026-10-04T02:41:01Z | `context_reduction_ratio` | +97.4% | 244 |
| context | 1 | `d446499470fe` | 2026-10-06T19:36:53Z | `context_reduction_ratio` | +97.5% | 257 |
| context | 1 | `79bb4e3c18a9` | 2026-10-11T18:48:45Z | `context_reduction_ratio` | +97.9% | 315 |
| context | 1 | `c453f536afaf` | 2026-10-22T19:41:14Z | `context_reduction_ratio` | +98.0% | 888 |
| context | 1 | `f48de8a90908` | 2026-10-22T22:31:00Z | `context_reduction_ratio` | +98.0% | 888 |
| context | 1 | `174b97284f65` | 2026-10-23T00:22:43Z | `context_reduction_ratio` | +98.0% | 888 |
| context | 1 | `fb5bc095c47e` | 2026-10-24T13:07:51Z | `context_reduction_ratio` | +98.1% | 1024 |

## Hypotheses

Stated before any evidence existed, so that the evidence can refute them. They are not results.

- `long-running-work` (untested): Long-running agent development work consumes 30 to 70 percent fewer tokens with Majordomus, centred near half.
- `short-tasks` (untested): Short isolated tasks gain less and may cost more, because the bootstrap and briefing are paid on every session.
- `continuity` (untested): Work that spans sessions gains the most, because a handover replaces rediscovery.

## Reproduce

```sh
majordomus economics references        # every task fails on its start and passes on its reference; no model
majordomus economics measure            # the context suite; deterministic, no model
majordomus economics run --suite pilot  # live sessions; needs a Claude Code login and spends usage
majordomus economics summary            # recompute every figure from the recorded runs
majordomus economics explain effective_token_reduction
```

## Limitations

- One fixture repository, small by design; a large repository is where context selection matters most, and it is not measured here.
- One harness (Claude Code) and the model each suite names. Tokens are the provider's; counts from different providers are never compared directly.
- Sessions are stochastic. A pair is one sample of each arm; only the distribution over many pairs says anything.
- Cost is the harness's own projection at run time, not a bill.
- Context reduction is measured against what the compiler itself judged relevant.
- The context suite counts the corpus at the revision it recorded, not at the current one: a later change to the plan or to the files it selects from moves nothing until the suite is measured again.
- The treatment is Majordomus as a user who installs only the shell tool gets it, and its generated bootstrap advises commands that installation cannot run (`majordomus worktree`). What a session spends on them is part of what that user gets, and it is measured as such, not corrected for.
