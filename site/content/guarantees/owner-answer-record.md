+++
title = "An answer the owner gave is a tracked record that holds the question, the options and the answer byte for byte, refuses a selection or free text the provider transcript does not hold, and is reported when its stored text no longer matches its digest"
description = "An answer the repository's owner gives to a worker's question is kept as a durable, shared"
weight = 35
[extra]
claim_id = "owner-answer-record"
status = "guaranteed"
source = "docs/claims/owner-answer-record.md"
+++
{% raw %}

## What it means

An answer the repository's owner gives to a worker's question is kept as a durable, shared
record: `.ai/repo/answers/<id>.yaml`, kind `owner-answer`. It holds the question, the
options offered and the answer byte for byte, with who asked, when, and how the text was
obtained. A selection or free text that the provider's transcript does not hold is refused
when the record is written. A record whose stored text has drifted from its digests is
reported by `check` and `doctor`. Other records cite the answer as `owner-answer:<id>`
instead of retyping it, so the owner's words are stored once and every citation leads to
them (I4669).

## How it works

`question record` (`lib/question.sh`) writes the record and never edits it. With
`--transcript` and `--locator` it reads the provider transcript. It takes the question and
the options from the question tool's input, and the session and both times from the
transcript. It then checks that every `--selected` label and the `--free-text` occur byte
for byte in the tool result. It never parses the answer out of the result and never alters
it. The record says `text_source: transcript-checked` and names the transcript's file (never
its path), the locator and the sha256 of the raw lines. Without a transcript the text is
typed (`text_source: typed`). Either way the stored text carries sha256 digests, which the
validator of rule `majordomus.owner-answers-are-recorded` recomputes. A correction is a new
record that names the old one in `supersedes`. The schema is
`share/schemas/majordomus/owner-answer/owner-answer.v1.schema.json`.

## How to see it

```bash
majordomus question record --slug which-lessons \
  --transcript ~/.claude/projects/<project>/<session>.jsonl --locator '<tool-use id>#0' \
  --selected 'Owner answers in the repo' --settles issue:I4669
# recorded A-<yyyymmdd>-which-lessons (transcript-checked); cite it as owner-answer:A-...
majordomus question answers --settles issue:I4669
majordomus question answer A-20261125-which-majordomus-lessons
```

The repository's own answers are under `.ai/repo/answers/`, and the registry serves each one
as `majordomus://owner-answer/<id>`.
`test/cases/4669_an_owner_answer_carries_its_provenance.sh` exercises every path:

- the refusals: a missing transcript, a locator that names nothing, a label the result does
  not hold;
- the transcript-checked and typed records;
- the listings;
- the validator's findings for a paraphrase, a forged label and a citation of a missing
  record.

## What it does not cover

The transcript is the provider's file on the recording machine. The record stores its digest
and locator, not the transcript itself, so a reader elsewhere can confirm the record's own
integrity, not re-read the conversation. A `typed` record is only as good as the person who
typed it, and it says so. The validator's findings are advisory: they are reported and do
not change an exit code. Nothing obliges a worker to record an answer. The rule names the
duty, and the record is how the duty is kept.

## Why it exists

Owner answers lived in local, ignored records and in agent memory, so the decision that
settled an issue was invisible to every other checkout and every later reader. Sometimes the
answer was paraphrased where it was cited, and the paraphrase became the fact. A tracked
record with its provenance gives each answer one durable, checkable home that cites resolve
to.
{% endraw %}
