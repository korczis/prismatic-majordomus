+++
title = "proceed.report"
description = "The progress of a plan that proceeds, read live and stated whole: a header (the repository, the moment, the trunk and its commit, this checkout's branch and commit, and the commit production serves with how many commits of the trunk it lacks, as the newest `served.show` observation says it); every milestone in the plan's order with DONE over its non-cancelled issues; every issue of the milestone in focus (the selection's, else the asked one, else the active one) with its status and its delivery stage as `plan.delivery` infers it (none, branch, pr_open, merged, released, deployed); the selection `proceed.plan` answers with its reason, its evidence had and needed, its scope, what the loop waits on (unread sources, READY issues held by another worker, unfinished issues by status) and the commands that take it; and every source — plan, board, mesh, each delivery source, production — read or not, an unread one said as unread with its reason and never as empty. `text` is the report drawn at `width` by `height` (80 by 24 when absent) without colour: no line wider, no more lines, every column allotted from the width so that a long id is cut rather than breaking the table; side by side from 140 columns. The command line draws the same model at the terminal's measured size (`--width`, `--height`, `COLUMNS`, `LINES`, then the device), with colour on a terminal unless `NO_COLOR` is set, and `--watch` redraws it in place. Writes nothing."
weight = 184
slug = "proceed-report"
[extra]
id = "proceed.report"
source = "apps/majordomus-cli/src/capability/builtin/proceed.rs"
+++
