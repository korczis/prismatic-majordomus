---
schema: adr/v1
id: adr-0258
kind: adr
title: "ChatGPT reaches Majordomus only through officially supported mechanisms, never by reading or resuming a browser conversation, and a vendor's writes have an intent of their own"
status: accepted
date: 2026-12-16
tags:
  - chatgpt-project
  - remote-callers
  - governance
supersedes:
  - adr-0212
related:
  - file:.ai/repo/adrs/0212-a-workspace-is-read-in-the-operator-s-own-signed-in-browser-or-f.md
  - file:.ai/repo/adrs/0126-a-caller-beyond-loopback-reads-and-changes-nothing-it-cannot-authenticate.md
  - file:.ai/repo/adrs/0204-the-hub-is-reached-privately-over-the-tailnet-first-a-public-ing.md
  - file:.ai/repo/project/intents/what-a-workspace-decides-reaches-the-repository-with-its-source.yaml
  - file:.ai/repo/project/intents/a-vendor-writes-only-what-the-owner-allows.yaml
  - file:.ai/repo/project/issues/I3285.yaml
  - file:.ai/repo/project/issues/I3286.yaml
  - file:.ai/repo/project/issues/I4481.yaml
  - file:.ai/repo/project/issues/I4847.yaml
  - file:.ai/repo/project/issues/I3196.yaml
  - file:.ai/repo/knowledge/curated/s-20261018084357-7bca-0373844f873a.md
  - file:.ai/repo/knowledge/curated/s-20261018084357-7bca-3ea48508170d.md
provenance:
  origin: authored
  derived_from:
    - issue:I4847
    - file:.ai/repo/knowledge/curated/s-20261018084357-7bca-0373844f873a.md
    - file:.ai/repo/knowledge/curated/s-20261018084357-7bca-3ea48508170d.md
---

# 258. ChatGPT reaches Majordomus only through officially supported mechanisms, never by reading or resuming a browser conversation, and a vendor's writes have an intent of their own

## Context

ADR 0212 (proposed) read a ChatGPT project through an in-page read in the owner's signed-in
browser, relayed to a loopback receiver, with the vendor's export as a fallback. On 2026-10-20
the owner decided that it is to be superseded: the mesh mission forbids reading or resuming
browser ChatGPT conversations, and keeping the browser read beside a connector was rejected.
The same day the owner gave a vendor's writes an intent of their own, because the remote-write
criterion contradicted the workspace intent, whose non-goals exclude writing to the vendor.
Both decisions reached the tracked tree only as curated conventions on 2026-11-29.

On 2026-12-16 the owner asked again for ChatGPT and Claude to talk without the owner copying
text between them. The supported path (I3285, I3286) was blocked by milestone edges rather than
by its own prerequisites, and by an open critique finding that left whether anything public is
hosted for a connector to the owner.

## Decision

1. A vendor workspace reaches Majordomus only through mechanisms the vendor supports
   officially. For ChatGPT these are a remote MCP connector or MCP App (ChatGPT calling the
   repository's MCP projection), and the OpenAI API for a programmatic worker. No browser
   conversation is read, scraped or resumed, and no other tool's credential is used. ADR 0212's
   in-page transport is withdrawn. The vendor's documented data export remains a read the
   owner runs by hand.
2. A connector needs an HTTPS endpoint the vendor's cloud can reach. That endpoint is a
   deployment target in ADR 0204's sense, never an application change. It is a listener of
   its own that admits a caller only as the ADR amending ADR 0126 defines (I3285). A vendor
   connector presents an OAuth credential, and that ADR decides whether its identity resolves
   through web-sign-in's router identity (I1205) or why not. No such endpoint is served before
   that amendment is accepted, before I4481's per-transport effect ceiling holds, and before
   I3196 makes a deployment's external URL, trusted hosts and forwarded headers one typed fact,
   which accepted ADR 0204 requires before any ingress exposes the server. An operator's own
   SSH forward to loopback stays local by design (ADR 0126).
3. Reading and writing are separate grants. Reads serve the workspace intent's
   `a-vendor-reads-and-never-writes` (I3285). Writes serve the intent `a-vendor-writes-only-what-the-owner-allows`, which now
   holds `a-proposal-names-its-source` (I3286): a proposal needs a write grant of its own, and
   a retry with the same request identity is idempotent. A vendor's proposal becomes planned
   work only when a person adds its milestones and criteria (ADR 0144). A vendor requesting
   execution is not decided here and needs a criterion and an issue of its own.
4. Until the connector exists, an agent-to-agent thread on the forge may serve as a mailbox:
   an issue thread both vendors already reach through their own supported GitHub integrations.
   It carries addressed messages with no transcripts and no secrets, and it grants nobody any
   write to the repository beyond what each agent's own session already holds.

## Alternatives rejected

- Keeping ADR 0212's in-page read beside the connector. The owner rejected it on 2026-10-20.
- The Codex token on the vendor backend. It is another tool's credential, and it breaks the
  vendor's terms.
- A public listener before the vendor-auth ADR and the effect ceiling exist. It would put a
  write surface on the internet ahead of its authorisation model.
- A CI job that runs an agent on every mailbox comment. Hosted runner capacity is this
  account's bottleneck, and the job would need a new secret.

## Consequences

- ADR 0212 reads superseded, with `superseded_by: adr-0258`.
- Milestone `a-workspace-reaches-the-repository` is no longer gated on whole milestones. I3285
  depends on I2123 (done), I4481 and I3196. I3286 keeps I3281 for the provenance reference.
- The critique finding `vendor-connector-premises-are-wrong` is planned: (a) by I3285's
  amendment of ADR 0126, (b) by I3196, and (c) by this ADR.

## Sources

- The owner's decisions of 2026-10-20, as the curated conventions
  `s-20261018084357-7bca-0373844f873a` and `s-20261018084357-7bca-3ea48508170d` record them.
- The owner's answer of 2026-12-16 in Claude Code session `0bc437c9-5443-4fc7-ac03-ca36a4d63752`.
  It was given at about 22:55Z to the proposal that named these record changes and the mailbox
  (issue #3318, comment 7788437511), and it approved that proposal. Verbatim: "schvaluji,
  pokracuj" ("I approve, continue").

## Acceptance

Accepted by the owner on 2026-12-16 in Claude Code session
`0bc437c9-5443-4fc7-ac03-ca36a4d63752`. The owner was shown this ADR's text as proposed in pull
request #3707, with the note that the owner's acceptance would mark it accepted and ADR 0212
superseded, and answered verbatim: "schvaluji, pokracuj" ("I approve, continue").
