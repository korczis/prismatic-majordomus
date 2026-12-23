+++
title = "Extensions: a new capability is two files, and nothing is compiled"
description = "A definition under .ai/repo/capabilities/ and the Rhai script beside it become a capability of the one registry. Its route, its tool name, its effect and who may ask are derived; what it may reach is the list of reading capabilities its definition names, and it runs within limits on operations, time, size and nesting."
weight = 72
[extra]
id = "extensions"
status = "stable"
source = ".ai/repo/features/extensions.md"
+++
{% raw %}

## What it does

A repository extends Majordomus without a compiler. The definition states an id, what the
capability answers, the schemas of its input and output, the capabilities it may call and the
inputs it is tested with. The script turns the answers of those capabilities into its own.

Everything else is derived from the definition, as it is for a built-in capability: the HTTP
route, the OpenAPI operation, the MCP tool, the entry in the reference, the tests over its
declared inputs and the benchmark target. No list is edited anywhere.

A surface that wants to be extended declares a contract. A definition that implements a
contract takes its input, output and limits from it, and states only its own settings. The
scenes of the saver are the first such members.

## What it does not do

A script reaches no file, no process and no network. It may call only capabilities that read,
and only the ones its definition names. A definition of a repository is loaded only when it
matches the commit, so an edit nobody has reviewed runs for nobody else.

Shared libraries are not loaded. Rust has no stable binary interface for them, a library
inside the process cannot be confined, and the released static builds cannot open one.
{% endraw %}
