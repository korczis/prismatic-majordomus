+++
title = "stack.check"
description = "Every .py file outside test/fixtures/economics, and every file under bin/, lib/, scripts/, share/, .githooks/, .github/, .claude/hooks/, test/cases/, handbook/, the justfile and .just/ that invokes python or python3 — as git would commit the tree — must be recorded in .ai/repo/python-baseline.txt, and every record there must still carry Python: a new unit is refused (python.new), a record whose file lost its Python is refused until the line goes (python.stale), so the set only shrinks and every removal is a deliberate act the diff shows. The fixture is counted, never refused. Reads the work tree and git; writes nothing."
weight = 230
slug = "stack-check"
[extra]
id = "stack.check"
source = "apps/majordomus-cli/src/capability/builtin/stack.rs"
+++
