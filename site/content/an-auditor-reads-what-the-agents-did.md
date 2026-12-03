+++
title = "An auditor reads what the agents did"
description = "Continuous AI governance for software engineering: what a repository supervised by Majordomus can show a reviewer or an auditor about the work of AI agents, where that evidence lives, which documentation and quality duties of the EU AI Act and ISO/IEC 42001 it supports in part, and what it does not do."
template = "page.html"
[extra]
lang = "en"
related = ["proof-carrying-documentation/", "silence-is-not-a-verdict/"]
[extra.translations]
cs = "auditor-cte-co-agenti-udelali/"
+++
{% raw %}

A team that builds software with AI agents will be asked how it controls them: by a customer, by its own management, and in some cases by an auditor. The usual answer is a policy document and a questionnaire filled in after the fact. Majordomus gives a different kind of answer. It keeps a record of what each agent was allowed to change, which rules it worked under, when its claim of done was refused and why, and what verified the work that was accepted. Each entry is appended by the tool when the work passes through one of its commands, with the time, the commit and the verdict computed rather than typed; the reasons and notes in it are still the agent's own words.

That is continuous governance of software engineering with AI, and nothing more. Majordomus does not make an organisation compliant with any law, and this page says below where its evidence fits, where it does not, and where it is kept.

## What the record holds

Each item links the guarantee that states it; every guarantee page names the test that is to prove it and the run that last did.

- **The scope, declared when the task starts.** A task names the paths it may change ([scoped task](@/guarantees/scoped-task.md)). A change outside them is a named failure at `check` and at `finish`, not a warning ([scope enforcement](@/guarantees/scope-enforcement.md)).
- **The rules in force.** Policy and profiles live once, in the repository's `.ai/` layer, and are rendered into the instruction files of each provider the policy declares, such as Claude Code, Codex or Gemini CLI ([projection generation](@/guarantees/projection-generation.md)). `majordomus check --explain` prints the effective policy and profile one task runs under.
- **A claim of done is evaluated, not believed.** `finish` judges the [finish contract](@/guarantees/finish-contract.md): the scope, the state, the open blockers, the completion note, and a verification command that it runs itself, recording the exit code and the tree it ran on. Every refused finish is recorded with the outcome that was claimed and the rules that refused it ([a refusal is recorded](@/guarantees/finish-refusal-is-recorded.md)).
- **Decisions with their reasons.** A decision is recorded with the task and the commit it was made at and why, and is superseded by a later entry rather than edited ([decision record](@/guarantees/decision-record.md)). An entry missing its task, commit or reason is reported, not blocked ([decision attribution](@/guarantees/decision-attribution.md)). A handover carries what the next session needs ([handover record](@/guarantees/handover-record.md)).
- **An append-only ledger.** Starting a task, a refused or accepted finish, a decision and a handover are each a line of the ledger; a malformed line is a failure rather than a skipped record ([ledger integrity](@/guarantees/ledger-integrity.md)). A line names the session that wrote it, as that session was supplied, not verified ([record attribution](@/guarantees/record-attribution.md)), and `majordomus history` reads the ledger back with its task and commit ([reading the ledger](@/guarantees/history-ledger-read.md)).
- **What the person asked, kept private.** The prompts a person wrote can be captured for continuity, today from Claude Code. The archive is bounded, readable by its owner alone, has known credential shapes redacted before anything is written, and stays out of git ([prompt continuity](@/guarantees/prompt-continuity.md)). A prompt can hold personal data, so this is deliberate.

## Where the record lives

An auditor should know this before relying on any of it. The ledger, the decisions, the handovers and the captured prompts are checkout-local state: they live under `.ai/local/` in the working copy where the work was done, git ignores them, and a fresh clone does not have them ([local state](@/guarantees/local-state-ignored.md)). The full trail is therefore read in that checkout, or from a copy of its state the organisation chooses to keep.

What reaches everyone with the repository is narrower. The git history carries every change and the pull requests that reviewed it. The recorded CI runs carry the test verdicts. When an episode closes, an immutable session record is written into the tracked tree from git and the ledger, to be committed with the work, naming its commits, tasks and handovers ([session records](@/guarantees/session-records.md)); the refusals and the verification runs themselves stay in the checkout's ledger. Keeping that state for as long as an audit may ask for it is the organisation's decision, not something Majordomus does on its own.

## Watch it happen

The use case [Show an auditor what the agents did](@/use-cases/show-an-auditor-what-the-agents-did.md) runs these steps against the real tool in a disposable repository every time the site's data is derived. A task claims `lib`. The agent also edits a file under `docs`, and `check` refuses it by name. The agent says it is done without naming anything that verifies it, and `finish` refuses and names the rule. With a verification that passes, `finish` accepts. Then `history` reads back the task, the decision, the handover, the refusal and the acceptance, and `decision list` reads back what was decided and why. If any of that stopped being true of the tool, the site's data would fail to derive and this page would not be rebuilt.

[The challenge](@/challenge.md) replays a longer recorded run of the same kind, and [the contract](@/contract.md) states what `finish` judges.

## Where this evidence fits in the EU AI Act

Regulation (EU) 2024/1689, the AI Act, places duties chiefly on the providers and deployers of AI systems, and on importers, distributors and the providers of general-purpose AI models. The heaviest fall on high-risk systems, while the prohibitions, the duty of AI literacy and the transparency duties apply more widely. A team that uses AI coding agents at work is the deployer of those agents, so the duty of AI literacy in Article 4 applies to it; coding agents are not, as such, high-risk systems. Writing software with them does not by itself make that software an AI system, or the team the provider of one.

Where a team does build a high-risk AI system, several requirements concern how that system is developed, in Articles 9 to 15 and 17. A record like this one is partial evidence for two of them:

- **Article 11 with Annex IV, technical documentation.** Annex IV asks, among much else, for a description of the development process and of the validation and testing procedures used. The ledger, the finish contracts and the verification runs supply part of that description: dated records of how each change was scoped, verified and accepted. They do not describe the system's design, data, metrics or risk management, and they are not the signed test reports Annex IV also asks for.
- **Article 17, the quality management system.** A provider keeps written procedures for design, development, quality control, examination, test and validation, and keeps records. Policy in the repository can be part of those written procedures, and a refused finish shows one of them enforced. Keeping the records for the period the Act requires is up to the organisation, as the section above explains.

Outside the Act, ISO/IEC 42001, the management-system standard for organisations that develop or use AI, asks for documented information and operational control over AI-related processes. This record is evidence for that control in software development; an audit against the standard covers the whole management system.

Two articles are often cited here and do not fit. Article 12, record-keeping, requires a high-risk AI system to be able to record events of its own operation automatically, and Article 14, human oversight, requires such a system to be designed so that people can oversee it while it is in use. Both are requirements on the system a team builds and deploys. Majordomus records how the coding agents were used to build software; it does not log or oversee that software once deployed, and since the agents are not high-risk systems, those two articles are not what its record answers.

This page cites articles, not dates: the Act's application schedule has been under revision, and the dates belong in a legal assessment, not here.

## What it does not do

- **It is not a legal assessment.** It does not classify risk, does not declare conformity and replaces no auditor. It gives an auditor evidence they can check, and they still judge it.
- **It sees the repository, not the organisation.** It keeps no inventory of the AI tools a company uses elsewhere and does not discover AI use outside the repositories it supervises.
- **It judges work at its gates, not each action.** Nothing inspects or refuses an individual tool call while an agent works. The tool records what passes through its commands, scope is judged at `check` and `finish`, and an overlap between two workers' scopes is reported rather than blocked. [Limitations](@/limitations.md) lists the rest.
- **It does not retain or protect the record for you.** The full trail stays in the checkout where the work was done, and the ledger is a plain file with no signature. Retention, backups, protected branches and CI are what an organisation adds to make the record last and to keep the shared part from being rewritten.

What it does change is the order of things. Evidence about how AI agents worked is not gathered for an audit after the fact; it exists because the work could not be accepted without it.
{% endraw %}
