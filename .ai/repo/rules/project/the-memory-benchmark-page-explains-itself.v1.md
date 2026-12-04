---
id: project.the-memory-benchmark-page-explains-itself
version: 1
kind: rule
title: The memory benchmark page explains every section, in every language, from the report alone
description: Every chart and section of the memory benchmark page carries its question, its reading and what is under it, every term it uses is defined on the page, both languages hold the same words, and every figure, table row and explanation that names data is derived from report.json.
statement: The memory benchmark page states nothing report.json does not hold. Every chart frame and every section carries an explainer (the question it answers, how to read it, what is under the hood) whose terms each link to an entry of the page's glossary; the English and Czech pages carry the same words, the same placeholders and their own address, alternates and structured data; every number of the report is in one table a reader can sort, filter, scope by methodology version and download; a mark, a row or a pair leads to the reads behind it; and the view a reader set is in the address. A chart, a section, a term or a word added tomorrow is held tomorrow, because the checks discover them from the rendered page.
status: active
class: blocking
depends_on: [project.derived-once@1, project.every-link-and-control-is-tested@1, project.the-site-is-offered-in-every-language@1]
tags: [benchmark, site, language, testing, explanation]

x-majordomus:
  tests: [scripts/lib/memory-bench/memory-bench.test.mjs, scripts/lib/memory-bench/page.e2e.mjs, scripts/lib/memory-bench/terms.e2e.mjs, test/cases/4939_the_memory_benchmark_reports_only_recorded_runs.sh]
---

# Rationale

On 2026-12-03 the owner asked for the memory benchmark page to be explained section by section,
bilingual, interactive, readable by anyone and still technical, with every number visible and
every statement derived, generic and enforced. Two defects found while doing it show why a check
and not a review holds this: the explanation of the held-out halves had the scenario ranges typed
by hand (001 to 025, 026 to 050), so a new partition would have been described wrongly with no
test failing; and the table of paired comparisons held every comparison of every version, 176 000
pixels tall on a phone, because nothing measured what a reader of one version and one suite sees.

# Required behaviour

- Every `frame-*` chart and every `sec-*` section has an entry in `EXPLAIN`
  (`scripts/lib/memory-bench/explain.mjs`) and shows it; an explanation that names data (scenario
  ranges, versions, counts) is computed from the report, as `halvesUnder` is, never typed.
- Every term an explainer names is a `TERMS` entry and its link lands on the page's glossary.
- `DICT` and `CLIENT_WORDS` (`i18n.mjs`) hold the same keys, shapes and placeholders in English
  and Czech, and a missing key is refused at render time, never shown as a key.
- Each language page has its canonical address, the `hreflang` alternates of both and
  `x-default`, a description, Open Graph and schema.org `Dataset` data, and a switch to the other.
- The table of every number holds one row per result, raw values in its data attributes, and
  sorts, filters, follows the version scope and downloads what it shows as CSV; in a Claude
  artifact the CSV goes through the viewer's `downloads` capability.
- A chart mark, a data row and a forest pair lead to the reads or the comparison behind them.
- The suite, metric, version scope, breakdown, comparison filter and explanation depth
  round-trip through the address, and one part of the page writing it keeps what another wrote.
- Every `TERMS` entry has its own page in every language (`terms.mjs`), whose links to the
  benchmark page are anchors read from the rendered page, never typed; every term has the surface
  forms (`FORMS`) by which the prose of every page links to it, and the glossary links each page.
- The method diagram's labels and the method document shown on the page are derived (the report;
  `docs/MEMORY-BENCHMARK.md` rendered whole, nothing raw left).
- The heading is never the headline adapter's score alone, because the benchmark must be able to say
  Majordomus is worse. It states, from the report, where the adapter stands against the full
  history and against the baseline that retrieves under the same budget, each as the paired test
  measured it (within the noise, measurably below, measurably above). The sentence under it names
  the sample (scenarios, reads, runs), the paired interval, the share of questions where the whole
  history fit and nothing was selected, the synthesis input saved against the full history (below
  `SAVING_THRESHOLD`, "no meaningful saving"), and the retrieval time beside the full history's.
  Every Majordomus adapter whose budget held every history whole is named as selecting nothing,
  in the finding and in the table.
- On the site every page carries the share contract (`share-check`), the site's search once, the
  site bar in its language, a sitemap entry with its alternates, and lives under its language's
  prefix (`/cs/benchmarks/memory/...`); every control carries `data-bench="<kind>"`, a kind the
  spec `interaction-specs/memory-benchmark.mjs` drives, and an unmarked control is a finding.

# Failure behaviour

`node --test scripts/lib/memory-bench/memory-bench.test.mjs` fails and names the chart, term,
key or header that is missing; `page.e2e.mjs` fails in a real browser and names the control that
did not do what it says; `terms.e2e.mjs` fails naming the term page, the chart not drawn, the
model that did not answer or the link that leads nowhere. Case 4939 runs all three, and the
pages workflow runs both browser checks against the public address after each deployment. A finding is fixed in the page or the dictionary,
never by removing the chart or the language from the check.

# Verification

The unit tests render both languages from the committed report and from fixtures, and hold the
dictionaries, explainers, glossary links, head and data table; the end-to-end test drives the
explainers, glossary, theme, data table (sort, filter, scope, CSV both ways), paired table, a
chart click, the address round trip after a reload, and the Czech page, at 1280 and 390 px.
