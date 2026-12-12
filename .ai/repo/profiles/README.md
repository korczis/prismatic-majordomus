---
schema: context/v1
id: ai.repo.profiles
kind: context
title: Profiles
description: How much context, effort and ceremony a task gets, declared per working mode.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
tracks: [lib/common.sh, share/allow/profile.txt]
---

# Profiles

A profile is one working mode: how much context a task of that kind is assembled with,
how much effort it is worth, how the worker reports, and what it must produce before it
may finish. One YAML file per mode, its `name` equal to the file name; the policy names
the default (`profiles.default`), and a task carries the profile it was started with.

The keys are closed by `share/allow/profile.txt` — a key nothing reads is an error, not a
silent no-op. `context.*` switches the sections the context builder assembles;
`verification.*` is what `majordomus finish` refuses to skip. Nothing here decides *what* a
worker does; it decides how much the tool spends on helping.

## A fix proves its regression case

`debugging` sets `verification.regression_proof`: a task under it finishes `completed` only
with `finish --regression-case <file>`, a case that fails at the commit the task started at
(run in a disposable worktree with only the case file applied) and passes at the head. The
executable's `gates.regression` runs it under `verification.regression_command` — here
`bash test/run.sh {name}`, so a case under `test/cases/` is named by its file — and a case
that passes on the base, fails on the head or cannot run is refused by name. A touched test
file is not a proof. `verification.note_sections: [Root Cause]` asks the completed note for
a `# Root Cause` section naming the observed failure, the mechanism and the violated
invariant. `partial` and `blocked` owe neither. A case that fails at the base for a reason
other than the defect (it needs a build the base worktree does not have) reads as failing
there too, so name a case whose failure is the defect's.

## Who reads a profile

No resolver exists yet. Each command opens the file itself: `start`, `check`, `context`,
`finish`, `watch`, `doctor` and `update` in shell, and `reasoning`, `proceed.step` and the
object index in the executable. `docs/PROFILES.md` traces every reader to its line and
marks each link proven, advisory, duplicated or missing.
`.ai/repo/adrs/0232-one-resolver-in-the-profile-module-owns-the-effective-profile.md`
(ADR 0232) decides where this goes next. One resolver, in the executable's `profile` module, owns
the effective profile. Requirements and limits intersect, and preferences take
precedence. A key is added to `majordomus.profile/v1` only when it is optional and comes
with the code that reads it.

## Adding one

```bash
$EDITOR .ai/repo/profiles/my-mode.yaml     # name must equal the file name
majordomus doctor                          # parses every profile, resolves the default
majordomus start "..." --profile my-mode
```
