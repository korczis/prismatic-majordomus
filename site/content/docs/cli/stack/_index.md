+++
title = "majordomus stack"
description = "The repository's one stack against the Python it still carries: every .py outside the declared fixture and every governed file that invokes python must be recorded in .ai/repo/python-baseline.txt, and the baseline only shrinks"
sort_by = "weight"
template = "docs-cli-group.html"
page_template = "docs-cli-command.html"
weight = 240
[extra]
route = "/docs/cli/stack/"
command = "majordomus stack"
source = "apps/majordomus-cli/src/cli.rs"
+++
