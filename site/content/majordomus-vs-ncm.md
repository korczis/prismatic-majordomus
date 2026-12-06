+++
title = "Majordomus vs NCM: what each one keeps, and what we have not compared"
description = "BioCortexAI's NCM is a model-independent long-term memory for AI assistants and coding agents. Majordomus keeps an open question blocking when unfinished repository work passes to the next agent. A symmetric comparison of the two, the NCM 2 figures Lupa.cz reported with what they leave unstated, and why we publish no ranking of recall."
template = "page.html"
[extra]
lang = "en"
related = ["a-session-ends-the-work-does-not/"]
# The versioned record of the external sources this page cites (spec: one record with
# attribution, URL and dates, never a fetch at build time). Checked by hand on checked_on;
# nothing here is re-read from the web when the site is built.
[[extra.sources]]
id = "lupa-ncm2"
publisher = "Lupa.cz"
author = "Jan Sedlák"
headline = "Czechs remove further limits of today's AI: long-term memory for Claude or ChatGPT comes out in a second version"
language = "cs"
url = "https://www.lupa.cz/aktuality/cesi-odstranuji-dalsi-limity-soucasne-ai-dlouhodoba-pamet-pro-claude-nebo-chatgpt-vychazi-v-druhe-verzi/"
published_at = "2026-12-04T13:35:11+01:00"
checked_on = "2026-12-05"
source_class = "external report"
attribution = "BioCortex's NCM 2 benchmark as reported by Lupa.cz"
not_stated = ["sample size (n)", "corpus or task set", "grader", "uncertainty", "answering model and context budget", "how help per step is scored"]
[[extra.sources]]
id = "biocortex-ncm"
publisher = "BioCortexAI s.r.o."
author = "BioCortexAI"
headline = "NCM: cognitive memory for AI"
language = "cs, with EN, DE, FR and PL strings"
url = "https://ncm.biocortexai.eu/"
published_at = "not stated"
checked_on = "2026-12-05"
source_class = "vendor statement"
attribution = "BioCortexAI's own product page"
[[extra.sources]]
id = "biocortex-technology"
publisher = "BioCortexAI s.r.o."
author = "BioCortexAI"
headline = "NCM Technology – Neuromorphic Cognitive Memory"
language = "cs, with EN strings selected by ?lang=en"
url = "https://www.biocortexai.eu/technologie.html?lang=en"
published_at = "not stated"
checked_on = "2026-12-05"
source_class = "vendor statement"
attribution = "BioCortexAI's own technology page; on the check date it still describes the first generation"
[extra.translations]
cs = "majordomus-a-ncm/"
+++
{% raw %}

On 4 December 2026 Lupa.cz reported the second generation of NCM, the long-term memory for AI assistants made by BioCortexAI. Both NCM and Majordomus are about what an AI worker still knows when a session is over, so the question of how they relate is a fair one. The short answer is that they solve neighbouring problems. This page compares what each one declares or does, keeps the vendor's figures in a box of their own, and says plainly what nobody has tested yet.

## What each one is for

The NCM column is what its vendor declares, read on 5 December 2026. The Majordomus column is behaviour you can run on the main branch today.

<div class="overflow-x-auto" tabindex="0">

| | BioCortexAI NCM 2 (as its vendor declares) | Majordomus (behaviour on the main branch) |
|---|---|---|
| **The user problem** | A language model keeps no memory of its own and rebuilds its context on every call. NCM keeps a user's experience across sessions, topics and models, so that an assistant remembers. | A new AI session, or a different agent, picks up half-finished work in a repository. Majordomus makes sure the unfinished state is handed over, and that a task with an open question cannot be closed as done. |
| **The unit of preserved information** | Memories in a local, model-independent associative memory, with a short-term and a long-term layer and periodic consolidation. Retrieval is by association rather than by text search, and the whole state can be exported as a `.ncm` file. | Plain records in the repository's `.ai/` layer. A handover has an objective, a current state and a next action, and the branch, commit and changed files are computed from git rather than typed ([`docs/claims/handover-record.md`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/docs/claims/handover-record.md)). An open question is a numbered entry that keeps the task which asked it. |
| **When it is used** | Continuously: while the user chats or codes, related memories are recalled and handed to the model, including, as the vendor puts it, earlier mistakes and how they were fixed. | At task boundaries: `start` names the prior handover, `check` lists what blocks acceptance, and `finish --outcome completed` is refused while a question is open. |
| **Declared integrations** | A browser extension for ChatGPT, Claude, Gemini, Perplexity and Grok, local Ollama models, and an MCP server for coding tools and agents: Claude Code and Desktop, Codex, Cursor, VS Code, Copilot, Antigravity, n8n and others (the vendor's list). | A command-line tool, and an MCP server and HTTP API over the same registry of capabilities ([MCP](@/docs/mcp.md)). It runs beside the agent you already use and never calls a model itself. |
| **What happens to an open decision** | The sources do not say. The vendor says NCM keeps contradictory facts with their chronology and knows which one holds now. Neither source mentions holding back work on an unanswered question, and we have not tested it. | It keeps blocking. After `handover --close` and a new `start`, `check` and `finish --outcome completed` both exit 10 until somebody answers the question. Finishing as `blocked` stays allowed, and the next task may answer the question it did not ask. |
| **What proof you can inspect** | The NCM 1 to NCM 2 results reported by Lupa.cz (below), with no published sample size, corpus, grader or uncertainty. The vendor also lists two Zenodo records, which we have not assessed, and offers a free trial. | A recorded run of the scenario with every command, exit code and full output, a public test suite in a public repository, and the command to repeat it in a throwaway repository (next section). |

</div>


Where the Majordomus result applies: the store of open questions belongs to one checkout, and the recorded scenario picks up the prior handover in the same worktree and on the same branch. Moving a handover to another machine is a separate, explicit step ([`docs/CONTINUITY.md`](@/docs/continuity.md)). This is not automatic continuity in any repository on any machine.

## Check the Majordomus side yourself

The use case [hand work over with a question still open, and keep it blocking](@/use-cases/carry-a-blocker-across-a-handover.md#handover) shows a recorded run, not a live one and not a simulation. A first worker opens a question and closes its task into a handover. The next worker starts a follow-up task and sees the same question in `question list`. Its `check` exits 10, and its `finish --outcome completed --verify-command 'test -d .ai'` exits 10 as well. That `--verify-command` is a single stand-in check that passed on its own, not a test suite. The refusal printed two unmet conditions, not one: the unresolved question, and the missing note or handover for the current task.

Repeat it in a disposable repository, never in your own checkout:

```sh
majordomus usecase run carry-a-blocker-across-a-handover
```

The behaviour is held by [`test/cases/50_blocker_across_handover.sh`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/test/cases/50_blocker_across_handover.sh), linked at the commit this page was built from. The case also narrows the gate back to the active task and expects the escape to return, so it would fail against the behaviour it exists to refuse. The gate itself is in [`lib/check.sh`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/lib/check.sh), and [`test/cases/94_use_cases.sh`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/test/cases/94_use_cases.sh) compares the run the site shows with the one the generator recorded.

## Externally reported: NCM 1 to NCM 2

<div class="not-format my-6 flex gap-3 rounded-base border p-4 text-sm border-brand-subtle bg-brand-softer text-fg-brand-strong" role="note">
<span class="font-mono text-xs font-semibold uppercase tracking-wide">Important</span>
<div class="min-w-0 flex-1">

These are BioCortex's NCM 2 benchmark results as reported by Lupa.cz (Jan Sedlák, 4 December 2026). We did not measure them, and on 5 December 2026 neither BioCortexAI page published them. They compare NCM 2 with NCM 1 only. They are not a comparison with Majordomus, and nothing on this site is plotted against them.

</div></div>


<div class="overflow-x-auto" tabindex="0">

| What was evaluated, in Lupa's words | NCM 1 | NCM 2 |
|---|---:|---:|
| Answers directly supported by memory | 56 % | 78 % |
| Cases where the first memory selected was relevant | 34 % | 53 % |
| Steps with at least one highly useful memory | 63 % | 82 % |
| Total help per step, summed over all memories | 127 % | 222 % |
| Sample size (n) | not stated | not stated |
| Corpus or task set | not stated | not stated |
| Grader (people or a model) | not stated | not stated |
| Uncertainty (interval, repeated runs) | not stated | not stated |

</div>


The last figure is a sum over every memory that helped a step, because several memories can help one step at once. It can exceed 100 % and it is not an accuracy or a share. Lupa does not say how help is scored, and the rows count different things (answers, cases, steps) without saying whether they share a denominator.

The same article quotes Michal Seidl, co-founder and lead researcher of BioCortexAI, saying that the memory's capacity was raised up to a hundredfold. That is his statement about NCM 2 against NCM 1. Neither source defines the capacity: its unit, how it was measured, or how recall holds at that size. The only baseline the vendor gives is that the first generation holds about two years of conversations at fifty iterations a day.

## Majordomus's own memory benchmark

Majordomus has a memory benchmark in progress on public xmemory datasets, but neither its harness nor the recall capability it measures is on our main branch yet, so we publish no retrieval score. What we do publish is the run of the handover scenario, a pass/fail completion contract that is not a recall measurement.

## Three questions, three answers

- **Carrying personal context between assistants.** This is what NCM is built for: one memory shared by ChatGPT, Claude, Gemini and local models. Majordomus does not do this. It keeps no personal or conversational memory.
- **Handing over work in progress in a repository.** This is what Majordomus is built for, and its main branch runs the specific behaviour above: the handover is a record, and an open question still blocks completion for the next agent. NCM declares support for coding agents through MCP and recalls related history, including earlier mistakes. We have not tested how it behaves on a handover with an open question, and not having tested it does not mean it cannot.
- **Who retrieves from memory better.** Unknown. We have not run a direct comparison of recall quality. NCM's results come from the vendor without a public method, and Majordomus publishes no retrieval score from its main branch. Only a shared experiment can settle this, not a count of green ticks.

## What would make a joint experiment possible

The same dataset, with ground truth, that both sides may legally run and publish. The same task and the same points at which a question is asked. The same answering model and the same context budget. The same metric, with its denominator and an interval, judged by a grader fixed in advance that does not know which system it is judging. The same conditions for both: each product run as it ships, or both run by a neutral third party, with every per-question record published. Until then we publish no ranking.

A runner that pairs Majordomus with a local NCM on the same questions is in review as pull request #3491. It is not on the main branch, and this page reports no result from it.

## In one paragraph, for a colleague

> BioCortexAI's NCM and Majordomus solve neighbouring problems. NCM is a model-independent, local long-term memory: through a browser extension and an MCP server it carries a user's experience across assistants and sessions, coding agents included, and recalls it by association. Majordomus is a supervision layer for repository work: it writes the handover of unfinished work as a record, and it refuses to close a task while a question is open, even after the work passes to a new agent. That behaviour can be repeated from its public test suite and from the recorded scenario on majordomus.dev. Evidence boundary: the NCM 1 to NCM 2 improvements are BioCortex's results as reported by Lupa.cz on 4 December 2026, without a published sample size, corpus, grader or uncertainty. Majordomus's claim is a pass/fail completion contract, not a recall score; it publishes no retrieval score from its main branch, and nobody has run the two side by side, so neither has been shown to retrieve better.

## Sources

Each source was read on 5 December 2026. No image, logo or text of theirs is copied here beyond short quotations for attribution, and the site does not fetch or link them when it is built: each address is given as text, because a link this site cannot check offline is not published.

- Jan Sedlák, "Czechs remove further limits of today's AI: long-term memory for Claude or ChatGPT comes out in a second version", Lupa.cz, `https://www.lupa.cz/aktuality/cesi-odstranuji-dalsi-limity-soucasne-ai-dlouhodoba-pamet-pro-claude-nebo-chatgpt-vychazi-v-druhe-verzi/`, in Czech, published 2026-12-04T13:35:11+01:00 (the title here is our translation). The source of the NCM 1 to NCM 2 figures and of the capacity quotation.
- BioCortexAI, NCM product page, `https://ncm.biocortexai.eu/`, no publication date stated. The editions, the declared integrations and the local storage.
- BioCortexAI, NCM technology page, `https://www.biocortexai.eu/technologie.html?lang=en`, no publication date stated. Associative retrieval and consolidation, described for the first generation.

## Where to go next

- [Watch it refuse unfinished work](@/challenge.md): the recorded refusal the homepage leads with.
- [Install it](@/docs/install.md) and run the scenario above in a throwaway repository.
- [Why a session's end is not the work's end](@/a-session-ends-the-work-does-not.md): what Majordomus writes at each boundary instead of saving the conversation.
- [Back to the homepage](@/_index.md).
{% endraw %}
