+++
title = "python.check"
description = "Every code file that uses Python — a .py file, or a line outside a comment that names python or python3 — against .ai/repo/automation/python.jsonl: a file that is not listed, one that uses more than its record allows, a record that allows more than the file uses, a record whose file uses none, one that does not say why it is Python and what replaces it, a duplicate and one out of order are each a finding with its remedy. Reads the files git would commit; no build and no network."
weight = 200
slug = "python-check"
[extra]
id = "python.check"
source = "apps/majordomus-cli/src/capability/builtin/python.rs"
+++
