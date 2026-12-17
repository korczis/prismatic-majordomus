---
id: majordomus.externalise-decisions
version: 1
kind: rule
title: Externalise decisions and durable state
description: A decision you make goes into a record, dated, with what was rejected and why; a question for a person goes into the questions store.
statement: Record every choice between real alternatives with its reason, and every blocker that waits on a person, in the stores the commands read; never leave either in prose only you can find.
status: active
class: advisory
depends_on: []
tags: [principle]
---

# Rationale

A decision that exists only in a transcript is re-litigated by the next worker. A question that exists only in a handover paragraph does not block anything. Both become gates only when they are written where a command reads them.

# Required behaviour

Record every choice between real alternatives with its reason, and every blocker that waits on a person, in the stores the commands read; never leave either in prose only you can find.

An answer the owner gives to a question is recorded in the repository in the same session, quoted verbatim with the question, never from memory or as a paraphrase. A record that cites the owner cites those words.

A blocker that waits on the person is raised when only the person can act, and then once, early, and with the exact command. A new repository asks on day one for every input its first deploy needs that only the owner can give: secrets, licence evidence, a runner choice. A remedy only the owner can apply is asked the moment it is found, never left as a line in a status report.

While the owner is choosing between options, a change that makes one of them possible is that option. It goes to the owner inside the same decision. An approval given in one context does not extend to the next action. When a guard refuses, the refusal goes back to the person as it is, and nothing routes around it.

# Failure behaviour

Nothing decides this rule directly, so a violation is reported by nobody; it is the rules that depend on it that decide what a machine can decide and stop or warn accordingly.

# Verification

The enforced rules whose `depends_on` names this one carry the validators, the tests and the CI wiring. `majordomus doctrine list` shows them.
