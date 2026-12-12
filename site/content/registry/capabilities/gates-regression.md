+++
title = "gates.regression"
description = "The regression proof a debugging task finishes `completed` with (I3309): the case the task names is run twice under the command its profile declares (`verification.regression_command`, `sh {case}` by default) — at the commit the task started at, in a disposable worktree with only the case file applied, where it must fail, and at the head, over the working tree as it stands, where it must pass. `proved` is the only verdict that lets the task finish; `passes_on_base` names a case that does not detect the defect, `fails_on_head` one the fix does not make pass, and `unrunnable` what could not be run on both sides, never a pass. The answer names the case, both revisions, both exits and the last lines each run printed. It runs the repository's own commands, so it is offered on no surface of its own: `majordomus finish` asks it through `majordomus run`."
weight = 83
slug = "gates-regression"
[extra]
id = "gates.regression"
source = "apps/majordomus-cli/src/capability/builtin/gates.rs"
+++
