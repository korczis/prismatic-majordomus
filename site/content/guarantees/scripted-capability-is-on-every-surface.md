+++
title = "A definition and a script committed under .ai/repo/capabilities/ are a capability on the command line, over HTTP, in OpenAPI and over MCP with no other file edited, and a definition that is not committed, was changed since, or does not hold is refused by name"
description = "A repository adds a capability by committing two files: a definition in YAML and a script in"
weight = 273
[extra]
claim_id = "scripted-capability-is-on-every-surface"
status = "guaranteed"
source = "docs/claims/scripted-capability-is-on-every-surface.md"
+++
{% raw %}

## What it means

A repository adds a capability by committing two files: a definition in YAML and a script in
Rhai beside it. The command line, the HTTP API, the OpenAPI document and the MCP server then
serve it like a capability written in Rust. No list, route table or schema is edited.

A definition is loaded from the commit. One that is not committed, or whose file or script was
changed since, is refused by name and the rest of the registry is served without it.

## How it works

`apps/majordomus-cli/src/capability/scripted.rs` reads each definition, compiles its script and
composes the same `Capability` value the `capability!` macro does. The registry is the one
source of every projection, so nothing after that point knows where the capability came from.
The route, the tool name and the effect are derived from the id and from the capabilities it
may call.

`test/cases/5380_a_scripted_capability_is_on_every_surface.sh` commits a definition to a fixture
repository and asks every surface for it. It then checks that an uncommitted definition and a
changed one are refused, and that a broken one is reported by its file and field.

## How to see it

```bash
majordomus run attention.list
bash test/run.sh 5380_a_scripted_capability_is_on_every_surface
```

## What it does not cover

The case does not try to break out of the interpreter. The limits on operations, time, size and
nesting, and the refusal of a call that could change something, are held by the unit tests of
`apps/majordomus-cli/src/script/` and `apps/majordomus-cli/src/capability/scripted/`.

## Why it exists

An extension mechanism with a registry of its own would have to be kept in step with the first
one by hand. Here there is one registry, and this claim is what says so.
{% endraw %}
