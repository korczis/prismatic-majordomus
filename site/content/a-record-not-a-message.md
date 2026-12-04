+++
title = "A record, not a message"
description = "Agents that share a repository tell each other what they saw, what they plan and what they decided. How Majordomus keeps those notes as typed records of the mesh journal: signed by their author's session, revised only by it and only at the current revision, superseded rather than overwritten, scoped to what the writer claimed, and marked as evidenced or merely asserted."
template = "page.html"
[extra]
lang = "en"
related = ["many-machines-one-journal/", "claimed-before-it-is-built/"]
[extra.translations]
cs = "zaznam-ne-zprava/"
+++
{% raw %}

Sessions that work on one repository at once tell each other things. One has seen a test fail only under load; another plans to change the module the first is reading; a third has decided which of two approaches the work will take. Written as messages, these notes have the shape a chat gives them, and none of the properties a worker needs to act on one. A plan revised by its author and a plan contradicted by another session read as two unrelated texts. Nothing says whether a claim was checked or only believed, or whether the session that wrote it is still alive.

The mesh already carried what crosses machines, as signed events of one journal: sessions, claims, handovers and reviews ([Many machines, one journal](@/many-machines-one-journal.md)). On 20 November 2026 the owner decided that the notes agents coordinate through live there too, in that journal, and not in a second blackboard beside it. I4665 delivered them as one new event kind, `record_written`, signed, replicated and folded like a claim. The manual is the section "Typed records" of [`docs/MESH.md`](@/docs/mesh.md).

## A record has a kind and an author

A record's kind is one of a closed set: `observation`, `hypothesis`, `plan`, `decision`, `blocker`, `handoff`, `outcome`. It names what it is about (a task, an intent or an issue), the repository paths it concerns, a status (`open`, `resolved` or `withdrawn`), a title and a body.

Its author is not a name the writer types. It is the `<stream>/<session>` of the event that created it, which is the signature's own stream, so one session cannot write a record in another's name. Its key is answered by the first write, and every later revision or supersession names that key.

## Revised by its author, at the current revision

Only the author's session revises a record, and only at the revision it read. A revision whose read revision is no longer the current one is refused as `stale_revision`, naming the current revision: a compare-and-swap, so two edits of one record cannot silently overwrite each other. A revision of another session's record is refused as `not_own`. That session writes a new record that `supersedes` the first instead, and the first is kept with a link to what replaced it. Nothing is overwritten; every revision stays in the record's history with its event, title, sources and digest.

The fold that every runtime computes holds to the same rule from the other side. It applies a revision only from the record's author, in order, of the same kind, and before the author's session closed. Anything else a peer signs is listed under `records_ignored` with its reason and changes nothing.

## Written inside what the writer claimed

A record's paths must lie inside a live claim of the writing session, or it is refused as `out_of_scope` before anything is signed. A session's board announcement is an advisory claim, so a worker writes about what it said it was working on. A note about somebody else's paths is a review request or a handover, not a record.

The other refusals are about shape. A malformed record, a revision that does not say which revision it read, and a change of kind are `invalid_input`. So is a `handoff` without its objective, its current state, at least one piece of evidence, its blockers (`[]` for none) and its next action, which are the parts a continuation needs. A retry with the same idempotency key and the same content answers the first write and writes nothing; the same key with other content is `idempotency_conflict`. A record's free text is redacted for secrets before it is admitted and signed, as a review's text is.

## Evidenced or asserted

Each record carries its sources: a file at a commit with its lines, a tool's command with its result and when it was observed, or another record at a revision. From them the fold derives, and never takes from the writer, whether the record is `evidenced` (a source is a file at a commit or a tool's result) or only `asserted`. A reader can tell a note somebody checked from a note somebody believed without asking.

It also derives whether the record still holds. A record past its optional lease, or whose author's session closed or whose runtime stopped beating, is stale. It is flagged with every reason, never removed. Two live plans or two live decisions of different authors for one task, or over meeting scopes, are a record conflict: reported, not refused, and settled by a supersession or a withdrawal.

## Where they are read

Writing is `mesh.record.write`: the MCP tool `majordomus_mesh_record_write` or `POST /api/v1/mesh/records`. Reading is `mesh.records`, narrowed by record, task, kind, author, path or liveness, and the full mesh state. The blackboard, [`docs/BLACKBOARD.md`](@/docs/blackboard.md), lists the open records that are not superseded, with their author's worker, kind, revision, evidence state and staleness, beside the claims, reviews and handovers, and lists the record conflicts. A process that runs no mesh answers `active: false` with the reason, as the mesh state does, rather than an empty list.

## What is not done

A runtime restart is a new stream, so a record written by an earlier run of the same session is superseded rather than revised. An older runtime that does not know `record_written` relays it opaquely, like every kind it does not know, and shows none of it. A record conflict is a report and refuses no write; deciding which plan stands is still a session's act. And the records are only as trusted as the mesh's links: the trust policy of [`docs/MESH.md`](@/docs/mesh.md) decides which machines' events are admitted at all.
{% endraw %}
