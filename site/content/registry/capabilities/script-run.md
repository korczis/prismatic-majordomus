+++
title = "script.run"
description = "Run the Rhai script .ai/repo/scripts/<name>.rhai — only a file git tracks — over `input`, and answer its last expression with every capability call it made, in order. The script reaches the repository only through `cap(id, input)`, which calls the capability through the executor; the grant is read-only, so a call to a capability that changes anything is refused and answered `ok: false`, and the run changes nothing. A script does not call a script. The run is bounded by operation, depth and size limits and by `deadline_ms`, and stops at its next operation when its execution is cancelled. An error names the file, line and column: a name that resolves to no tracked script is not_found, a script that throws, runs out of time or is cancelled is refused, and a script that does not compile is internal."
weight = 208
slug = "script-run"
[extra]
id = "script.run"
source = "apps/majordomus-cli/src/capability/builtin/script.rs"
+++
