---
id: majordomus.justified-escalation
version: 1
kind: rule
title: Escalate capability and effort only when justified
description: The profile sets the default capability and effort; escalation is recorded, never assumed.
statement: Run at the profile's capability class and effort, and when you raise either, record that you did and why.
status: active
class: advisory
depends_on: []
tags: [principle]
---

# Rationale

Reasoning at maximum by default is a cost without a decision behind it. A profile is the decision; an escalation is a second decision that leaves a record.

# Required behaviour

Run at the profile's capability class and effort, and when you raise either, record that you did and why.

Escalation to the person is justified when only the person can act, and then it happens once, early, and with the exact command. A new repository asks on day one for every input its first deploy needs that only the owner can give: secrets, licence evidence, a runner choice. A remedy only the owner can apply is asked the moment it is found, never left as a line in a status report.

While the owner is choosing between options, a change that makes one of them possible is that option. It goes to the owner inside the same decision. An approval given in one context does not extend to the next action. When a guard refuses, the refusal goes back to the person as it is, and nothing routes around it.

# Failure behaviour

Nothing decides this rule directly, so a violation is reported by nobody; it is the rules that depend on it that decide what a machine can decide and stop or warn accordingly.

# Verification

The enforced rules whose `depends_on` names this one carry the validators, the tests and the CI wiring. `majordomus doctrine list` shows them.
