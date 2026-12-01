---
id: majordomus.profile-requirements
version: 1
kind: rule
title: Profile requirements
description: A profile may demand more than the shared contract — a regression test, a decision record — and finish refuses without it.
statement: A profile may require more than the shared contract, and finish refuses a completed outcome that lacks it.
status: active
class: blocking
depends_on: [majordomus.justified-escalation@1]
tags: [profiles, finish]

x-majordomus:
  validator: profile_requirements
  category: regression
  enforced_by: [finish]
  exit_code: 10
  claims: [profile-axes, profile-validate]
  tests: [test/cases/16_profiles.sh, test/cases/4788_an_explore_task_closes_into_a_record.sh]
---

# Rationale

A profile may demand more than the shared contract — a regression test, a decision record — and finish refuses without it.

# Required behaviour

A profile may require more than the shared contract, and finish refuses a completed outcome that lacks it.

A profile that sets `verification.tracked_record_required: true` asks more of a task than a completed finish: `finish --outcome completed`, `partial` and `blocked` are each refused until the task has written a record that travels with the repository, an intent directly under the project section's `intents/` or an ADR directly under the `adrs` section, attributed by the files touched since the task's head. A decision and a question stay checkout-local, so neither satisfies it; an open question lets a task that has its record finish `partial`, and nothing more. `no_match` and `failed` are not judged. After the finish, such a profile's task is shown every record it wrote: the intents and ADRs by path, the decisions and questions by their text.

# Failure behaviour

A violation is a `FAIL` finding under the category `regression` (`decisions` for the decision record, `record` for the tracked record), and the command that found it exits 10. Under `watch` the same violation is reported as drift and the command exits 11.

# Verification

`mj_validate_profile_requirements` decides it, dispatched from `finish`. The behavioural cases `test/cases/16_profiles.sh` and `test/cases/4788_an_explore_task_closes_into_a_record.sh` prove it, and CI runs them.
