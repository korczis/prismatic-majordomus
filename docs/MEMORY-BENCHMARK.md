# Memory benchmark

How Majordomus is measured against agent-memory systems on public data, and how anyone can
repeat the measurement. Every number lives in the generated
[`report.md`](../.ai/repo/benchmarks/memory/report.md), derived from the raw runs beside it;
this page states none, so it cannot drift from them.

## What is measured

The datasets are xmemory's public ones, [`xmemory-ai/datasets`](https://github.com/xmemory-ai/datasets),
pinned to one commit in [`methodology.json`](../.ai/repo/benchmarks/memory/methodology.json):

- **End-to-end memory**: four domains (corporate, education, finance, medical), each a
  sequence of natural-language writes (new facts, changed fields, removed links, renames,
  deletions) interleaved with reads whose answer depends on everything written so far.
- **Splitwise ledger**: fifty groups' journaled expenses and balance-style questions whose
  answer needs arithmetic over the whole history.

Every read is answered at its place in the sequence, from what the adapter returned at that
moment, through the synthesis prompt xmemory published for third-party backends (Appendix B
of `end_to_end/README.md`), and scored by the judge prompt xmemory published (Appendix A).
Both prompts are read verbatim from the pinned dataset at run time; their hashes are in every
run record.

## The adapters

| adapter | what stores and retrieves |
|---|---|
| `majordomus-literal` | Majordomus as shipped. Each write is a curated knowledge record (`knowledge/v1`) staged in a scratch repository, the way the knowledge layer discovers sources; each read is one `majordomus knowledge search` for the question verbatim, its first ten results in the order the search returned them. |
| `majordomus-terms` | The same store and the same search, with the adapter's query plan: one search per content word of the question (names first, at most eight), records ranked by how many words they matched, the best ten handed over in write order. |
| `bm25` | An independent plain-text baseline: Okapi BM25 over the same writes, best ten. |
| `structured-store` | Not Majordomus: an LLM-assisted structured reference store. The synthesis model folds each write into one JSON state of typed objects and relations under the dataset's published schema; a read hands that state to synthesis. Its writes cost model calls, and that cost counts toward its cost per correct answer. A write the model could not fold is recorded as lost. |
| `majordomus-recall-<budget>` | Majordomus native through `majordomus knowledge recall --budget <budget>` (methodology version 2): the whole store when it fits the budget (rung `fits-budget`), otherwise the records BM25 scores highest (from version 3, most score per token first), then records sharing rare words with them, while they fit, and from version 3 the remaining records newest first while they fit (rung `fill`); in write order. From version 3 a date written as ISO, "Month D[th], YYYY", "D Month YYYY" or M/D/YYYY is one word in the index and in the query. The report states the share of reads answered by `fits-budget`, where recall is full history. |
| `bm25@<budget>` | The independent baseline at the same budget: BM25 over the writes, the best-scoring while they fit, each charged what recall charges its record under the version's `cost_rule`: bytes of title and body over four (`title-and-body`, versions 1 and 2), and from version 3 the title left out when the body's first non-blank line begins with it (`title-once`). |
| `majordomus-structured-<budget>` | Majordomus as a structured store. The structured-store model folds each write into typed objects under the same rules, plus one: what the instance setup says later questions will ask about is kept computed in the state. Each object is one Majordomus knowledge record, rewritten when it changes and removed when it goes; the instance setup governs the fold and is not stored. A read is `majordomus knowledge recall --budget <budget>`, as for `majordomus-recall-<budget>`. The fold's cost counts toward its cost per correct answer. Majordomus contributes the store and the budgeted recall; the extraction is the model's. |
| `full-history` | No retrieval: every write so far goes to synthesis. It never sees a label; it is the ceiling a retrieval layer can reach under the same synthesis and judge. |

The recall sweep (`recall_budgets` in `methodology.json`: 256, 512 and 1024 tokens) was declared
before any of its runs. Every budget is reported and none is chosen after the fact. The design
of `knowledge recall` was frozen on the end-to-end suite, and Splitwise is held out: one run per
adapter, with no change after it. Runs of methodology versions 1 and 2 are never pooled or
paired, and `run` refuses an adapter that `methodology.json` does not declare.

Version 3 was declared before any of its runs, after version 2's Splitwise results had been read:
recall's cost rule, a BM25 rung that takes records by score per token (a greedy knapsack), a
`fill` rung and date words changed for the whole store, not for Splitwise. Splitwise is therefore
no longer held out. By its author's declaration the version 3 design studied
`splitwise_benchmark_001` to `025` in detail; the author had also read the version 2 page data,
which lists failed reads across `001` to `050`, and the per-template counts over all 250 reads.
`026` to `050` are reported apart as the held-out half (`partitions` in `methodology.json`), and
it is only weakly held out: its failures were seen, though not analysed. The report gives both
halves apart ("Design and held-out halves", the held-out half marked weak), and the page's
Splitwise figure is the weakly held-out half's, labelled so, with the design half beside it. End-to-end is run again under version 3 to show what the
change cost there. Runs of version 3 are never pooled or paired with those of 1 or 2, and the
report's first line says under which versions its runs were recorded.

Majordomus's knowledge layer retrieves by identity and literal text (id, title, path, body),
with no embeddings, no vector store and no summariser. The adapters use it exactly as it is:
nothing is added to it to pass this benchmark, and no adapter sees a label.

## How a read is scored

- **Compatible score**: the judge's fact counts and false positives and negatives, through the
  published formulas, aggregated micro-averaged (true and false positives and false negatives
  pooled over every read), which is how the xmemory paper aggregates (arXiv 2604.27906, §8.3).
  This is the only number to compare with the published ones.
- **Accuracy**: a read the judge scores with precision 1 and recall 1. The Splitwise bundles
  name `single_answer_accuracy_llm`, whose prompt is not published; this is its approximation.
- **Errored reads**: a read whose retrieval, synthesis or judge failed is not scored, so every
  figure above leaves it out. The report states how many there were and an **accuracy, errors
  wrong** that counts each as a wrong answer, which is what a user of the system would have got;
  the page's Splitwise headline is that figure.
- **Strict accuracy**: normalised literal equality, list order ignored, no semantic latitude and
  no credit for a superset. Reported beside the compatible score and never folded into it.
- **Hallucination rate**: reads in which the judge found at least one false positive.
- **Latency**: write (adapter ingest), retrieval, synthesis and read end to end (retrieval plus
  synthesis), p50 and p95. The judge is evaluation, not the system, and is excluded.
- **Cost per correct answer**: what the system under test spent (synthesis, and model-assisted
  writes where an adapter makes them) over the reads answered correctly. The judge's cost is
  reported apart.

- **Paired differences**: every two adapters of one cohort (suite, models, methodology,
  dataset commit) compared on the reads both answered: a read one side never answered (every
  run of it errored) is left out of both sides, never of one. Each read is averaged over its runs
  first, and the interval is a seeded percentile bootstrap over whole scenarios, never over
  reads, because the reads of one scenario share its state. An interval that covers zero is
  reported as no measured difference; with fewer than ten scenarios the interval is labelled
  coarse.

Every run records the Majordomus executable it measured (path, version, sha256 and the commit
it reports): runs of two builds are reported as two results (`majordomus-terms@<sha>`) and never
pooled, so a change to the knowledge layer is measured against the runs before it.

Failures (reads failed in at least half the runs) are classified from the evidence: a read the
`full-history` ceiling answers but the adapter does not is a retrieval failure (`retrieval_empty`
when nothing came back, `retrieval_incomplete` otherwise); a read the ceiling also fails is
classed by its category (`negative_query`, `aggregation`, `state_update`, `relation_traversal`,
`answer_synthesis`); a literal match the judge refused is `judge_artifact`. Every failure in
`report.json` names its scenario and read, the writes that were handed over, the answer and the
label, so it can be replayed.

## What this is not

- **Not a run of xmemory.** xmemory's own pipeline (schema-driven extraction into typed objects)
  is not public. Its numbers in the report are as published, with their source, and are never
  shown as measured here.
- **Not the same judge model.** The bundles name `BEDROCK_ANTHROPIC_MINI` without a model id;
  the judge here is `claude-haiku-4-5`. The paper names Sonnet 4.6 for synthesis, which is used
  here. Temperatures are the provider's defaults; none are published.
- **Not the extraction benchmark.** Majordomus has no capability that extracts a document into a
  schema; running a model alone would measure the model, not Majordomus. It is listed as
  unsupported rather than scored.
- **Not a governance benchmark.** What Majordomus adds beyond memory (intent, provenance,
  supersession, enforcement, multi-agent continuity) needs its own scenarios and ground truth,
  and its scores must never be merged into this compatible F1.

## What the failures point at

The failure fixtures in `report.json` trace the native adapters' losses to properties of the
knowledge layer that hold independently of any score, each checkable in a scratch repository:

1. **No morphological matching.** `knowledge search` is literal: `projects` does not find a record
   saying `project`, `companies` does not find `company`. A question in the plural retrieves
   nothing.
2. **No question-shaped retrieval.** A whole question matches no record, so `majordomus-literal`
   hands synthesis nothing for almost every read; the term plan exists only in the adapter.
3. **Front matter is searched as body.** The words `title`, `provenance` or `verified` match every
   record through its YAML keys and values, which pads the result with noise.
4. **No entity identity across records.** A rename ("Initech has rebranded as Initrode") lives in
   one record and the older facts in others; nothing links the two names, so a question with the
   new name misses the old facts and the other way round.
5. **No supersession at ingest.** A later write that changes or clears a fact leaves the earlier
   record standing with equal weight; knowledge/v1 can mark a record superseded, but nothing does
   it when a fact arrives.
6. **No enumeration by type.** "Which hospitals are operating?" needs every hospital; literal
   retrieval returns only the records that happen to share a word with the question, so negative
   and exclusion questions see part of the population.
7. **No ranking signal.** The ladder (id, title, title prefix, path, body) ranks by where a word
   matched, not by how well a record answers; the adapter ranks by terms matched instead.
8. **Seconds per search.** `knowledge search` is the shell tool's command, not the Rust index's,
   and pays its start-up on every call; one read fans out to several calls.
9. **One process per term.** There is no multi-term or any-of query, so the adapter's plan costs a
   process per word.
10. **Writes are files in a git index.** Each fact is a staged record, which is the layer's
    contract for curated knowledge; it is cheap per write, but a high-frequency fact stream is not
    what the layer was built to ingest.
11. **A question with a line break fails.** `knowledge search` and `knowledge recall` hand the
    query to awk as `-v query=...`, and the BSD awk of macOS refuses a newline in a `-v` value
    (`awk: newline in string`). 50 of the 250 Splitwise reads ask a question followed by an
    answer-format instruction on its own line; every native adapter errors on all 50 at build
    62b02e884355, and the report counts them as wrong in "accuracy, errors wrong". Build
    5cca28dc1ccc passes the query through the environment as one line and errors on none; its
    Splitwise runs land where "accuracy, errors wrong" put the earlier build (recall-1024 92.0%,
    recall-512 28.8%, recall-256 24.0%, literal 57.2%).
12. **A budget the whole store fits is not retrieval.** At 1024 tokens every store of both suites
    fit, so `majordomus-recall-1024` handed over the whole history on every read: it reaches the
    full-history ceiling by size. Retrieval is measured at the budgets where `fits-budget` is
    below one (256 and 512 tokens). There Splitwise accuracy is 24.0% and 28.8% at 5cca28dc1ccc
    with no errored read, against 22.8% and 26.8% for bm25 at the
    same budget and 92.8% for full history: a balance needs every expense of the ledger, and no
    selection by words returns all of them.
13. **Under methodology 3 a cheaper record makes small stores fit.** At build 25d38ef03537 a
    title is charged once, so the end-to-end stores shrink: `majordomus-recall-512` fit the whole
    store on every read (97.02% F1 is the full-history ceiling by size and never the headline)
    and `majordomus-recall-256` on 64% of reads (95.68% ± 0.91 F1, against 89.14% with 35% under
    version 2). End-to-end at 256 tokens is therefore mostly whole history. Its paired lead over
    bm25@256 (18.0 points of accuracy, interval excluding zero) is partly the `fill` rung, which
    the bm25@N baselines do not have: they hand over only writes with a positive score (96 of 256
    tokens used on average). On Splitwise no store fits the 256 budget, and the 512 budget fits
    the whole store on 6% of reads. Accuracy with errors counted wrong is 55.2% and 61.2% against 10.4% and 44.4% for bm25 at the
    same budgets, every interval excluding zero; the design half reads 54.4% and 60.8%, the weakly
    held-out half 56.0% and 61.6%. By question form, read after the runs, a lookup is right 95% of
    the time at both budgets, a count 42% and 55%, and a balance 2% and 6%: a balance still needs
    the whole ledger, which only the 1024 budget holds (98%). The full-history ceiling of version 3
    is 96.74% F1 end-to-end and 91.6% accuracy on Splitwise: end-to-end, recall-256 is not
    measurably below it (1.5 points, interval covering zero); on Splitwise recall-256 and
    recall-512 stay 36.4 and 30.4 points below it, and bm25@1024 (65.2%) is not measurably apart
    from recall-512, though it is allowed twice the budget. The one comparison in which a native
    adapter is measurably worse, recall-256 against bm25@1024 on Splitwise (10.0 points, interval
    6.0 to 14.4), is at unequal budgets: a real loss of the 256 budget, not a like-for-like
    comparison of retrieval.

## Reproduce it

You need Node 22, git, the `majordomus` executable on `PATH`, and the `claude` CLI signed in.

```
scripts/memory-bench.mjs fetch                       # clone and verify the pinned dataset
scripts/memory-bench.mjs run --suite end_to_end --adapter majordomus-terms --runs 3
scripts/memory-bench.mjs run --suite end_to_end --adapter full-history --runs 3
scripts/memory-bench.mjs run --suite splitwise --adapter majordomus-terms
scripts/memory-bench.mjs report                      # derive report.json and report.md
scripts/memory-bench.mjs report --check              # refuse a report its runs do not derive
scripts/memory-bench.mjs page --out report.html      # the same report as one interactive page
```

`page` writes one self-contained HTML page derived from the same runs. It opens on a landing
(`scripts/lib/memory-bench/landing.mjs`, in English and Czech): the headline with the runs and
the budget share it rests on, the key figures, what is measured in three cards, who competes,
the questions the page answers (each a link to the section that answers it), the sources, and a
guided tour whose step is in the address (`?tour=N`). Then the findings
in plain words: paragraphs assembled from the report (what is compared, end-to-end, Splitwise,
where Majordomus is measured worse, why reads fail, what it costs), each with the figures it
states, and "not measured" wherever no run measured a figure. Then the score of every adapter
beside the published systems (hatched, labelled as published); the score by budget for recall
and BM25 with the full-history ceiling; why recall picked each record (its rungs); the score
on the design scenarios beside the held-out ones; the score by question form (lookup, count, aggregate, yes or no), read from the question text
by fixed patterns after the runs and choosing nothing; the synthesis model's input per question;
the breakdown by
category and domain; the failure classes; every paired difference with its interval, as a
chart and a table; cost against latency; every failed read with its question, label, answer
and the command that replays it; and a glossary of the page's terms. "Measured worse" lists
each paired comparison in which a Majordomus adapter is below a retrieving baseline (not full
history, not another Majordomus adapter) with an interval wholly under zero. One suite switch,
the metric, the breakdown and the comparisons filter live in an Alpine store that the controls
bind to, so the suite is in the address. It is what is published as the benchmark's
artifact; `scripts/lib/memory-bench/page.e2e.mjs` drives it in a real browser. Its stylesheet
is compiled Tailwind (`scripts/lib/memory-bench/css.mjs`): the pinned Tailwind 4 CLI with the
Flowbite plugin compiles exactly the classes the rendered page holds and the page carries the
result inline, so no Tailwind runtime runs in the reader's browser. Without an installed
`node_modules` (`npm ci`) `page` refuses with exit 5 rather than write an unstyled page.
`page --site DIR` writes the page as majordomus.dev serves it, at
`DIR/benchmarks/memory/index.html` (`scripts/lib/memory-bench/site.mjs`): its three libraries
copied from `node_modules` to `DIR/js/bench/` at the versions the page pins, the web font left
out for the site's system fonts, the site's icon, a description from the headline, and the
site's bar (its sections from `site/data/nav.toml`, opened on a phone by `site/nav.js`) above
the page; a page that still loads anything from another origin is refused with exit 5.
`scripts/site-build` runs it, so the site publishes the page at `/benchmarks/memory/` from
the recorded runs of the commit it builds, and the deployment drives `page.e2e.mjs` against
the public address once the site serves that commit (the step "the memory benchmark it
publishes" in `.github/workflows/pages.yml`).
`--only` writes a partial run; record it with `--out` outside the runs directory, because the
report refuses a result whose runs read different scenarios.

### What the heading may say

The heading never states the headline adapter's score by itself. A score of 95.68 % reads as
success whether or not retrieval did anything. The heading says where Majordomus stands
against the full history and against the baseline at the same budget, each as the paired test
measured it, for example "Within 256 tokens, Majordomus is within the noise of the full
history (−1.06 pp) and 15.28 pp above bm25@256 at the same budget".

The sentence under it states what works against Majordomus as plainly as what works for it:
- the sample (scenarios, reads per run, runs of each side) and the paired interval;
- the share of questions where the whole history fit the budget, so that nothing was selected;
- the synthesis input saved against the full history, said to be no meaningful saving below 10 %;
- the retrieval time beside the full history's, which needs none.

Adapters whose budget held every history whole (`fits_budget_share` = 1) selected nothing, and
are named so in the finding and in the table. Their scores are the full history's, not
selection's. `landing.mjs` (`headlineText`, `SAVING_THRESHOLD`) words it from `headline()`'s facts
in both languages, and the unit tests refuse a heading that is the score alone.

### How the page explains itself

The page is written in English and Czech (`--out` gets English, `cs/<file>` beside it Czech;
on the site `/benchmarks/memory/` and `/cs/benchmarks/memory/`, under each language's prefix as
every page of the site is), each with its canonical address, `hreflang` alternates, a description,
Open Graph tags with the site's social card at the size its PNG states and the locales of
`site/i18n/languages.json`, and schema.org `Dataset` data.

On majordomus.dev the pages are part of the site, not beside it. `scripts/site-build` writes them
into the built site after Zola and the languages and before the documentation index, so each page
carries the site's bar (its sections, in the page's language), the site's search as that language's
built homepage renders it (trigger, dialog and `js/search.js`, once each), and joins the site's
`sitemap.xml` with its alternates, once. `site-check` holds them to what it holds every page to:
the share contract, the search, the sitemap, every `<pre>` scrolling, and every link decided. The
dataset, its tree at the recorded commit and the arXiv paper are links `link-check` decides by
provenance (class `cited`), because a tracked `report.json` pins them. Every control carries
`data-bench="<kind>"`, and `scripts/lib/interaction-specs/memory-benchmark.mjs` drives every kind
in a real browser (`scripts/interaction-probe`).
Every word it shows comes from `scripts/lib/memory-bench/i18n.mjs`, which holds the same keys
and placeholders in both languages and refuses a missing one.

Every section and every chart opens an explainer with three parts: the question it answers, how
to read its marks, and what lies under them, with links to the glossary entries of the terms it
uses and to the part of this document that defines it (`explain.mjs`). Where an explanation
names data, it is computed from the report: the halves' scenario ranges, for instance, come from
the partitions the report records. Every heading has a permalink; a light, dark or system
theme is remembered.

An explanation has three depths a reader switches between, remembered and kept in the address
(`?depth=`): plain (the question and how to read it), technical (what lies under it) and
scientific (the formal definition, `formal.mjs`: estimators, the bootstrap, the classes as
`classify()` assigns them). The method section draws the pipeline as a Mermaid flowchart whose
labels are derived from the report (dataset commit, suites, result counts by kind, budgets,
models, the bootstrap's resamples, seed and confidence) and whose every node leads to the
section or source that shows it (`diagram.mjs`), and it renders this document's sections in
place from its Markdown (`markdown.mjs`: headings, tables with their alignment, lists, links
resolved against the document's address, fenced code highlighted for shell and JSON; raw HTML or
an unclosed fence is refused). A matrix draws every Majordomus adapter against every baseline at
the stated version, coloured by the sign and by whether the interval excludes zero, each cell
leading to its row of the paired table.

Every term has a page of its own, in both languages (`terms/<term>.html`, `cs/terms/…`, and an
index, `terms.mjs`): its definition at the three depths, gathered from every explainer that uses
it; its quantity across every result of the stated version as a chart and a table, per suite;
an interactive model where the term is a formula (precision against recall with equal-F1 curves
and a point the reader drags; a chosen paired comparison on a number line with zero); where it
appears on the benchmark page, linked to the frame or section the rendered page holds; and the
terms it is used with. The prose of every page links the first mention of each term to its page,
from the surface forms `FORMS` lists per language. On the site the term pages load ECharts from
`/js/bench/` like the benchmark page; `terms.e2e.mjs` drives every one of them, in a browser,
before the merge and again at the public address after the deployment.

The sections run from the answer to the evidence: summary, scores, which differences are
measured, what the budget buys, breakdown, cost, failures, every number, method, glossary. A
mark leads to its evidence: a bar or a point lists that adapter's failed reads, a pair in the
forest plot highlights its row in the comparisons table, and a row of the table of every number
(one row per result, every measure, raw values) lists its failures. That table and the
comparisons table follow a version scope (the current methodology, or every version), so no
count pools versions; the comparisons table shows fifteen rows until asked for all, with a
search. Suite, metric, scope, breakdown and comparison filter are in the address's query, so a
view is a link. The table downloads what it shows as CSV, through the viewer's `downloads`
capability when the page is a Claude artifact. The rule
`project.the-memory-benchmark-page-explains-itself` holds all of it, through the unit suite and
`page.e2e.mjs`.

`run` refuses a dataset that is not a clean checkout of the pinned commit. `--llm fake` runs
the whole pipeline with no model, for testing; its records are marked and never reported.
`--only corporate` restricts a run to named scenarios. Each `claude -p` call loads none of the
caller's settings, hooks, MCP servers or tools, and runs in an empty directory.

The runner is `scripts/memory-bench.mjs` over `scripts/lib/memory-bench/`; its suite is
`scripts/lib/memory-bench/memory-bench.test.mjs`, and case 4939 runs the suite and
`report --check`.
