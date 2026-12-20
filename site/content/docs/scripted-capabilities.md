+++
title = "Scripted capabilities"
description = "extending Majordomus without compiling: a capability as a YAML definition and a Rhai script, what is derived from it, what a script may do, when it is trusted, and contracts"
weight = 70
[extra]
source = "docs/SCRIPTED_CAPABILITIES.md"
+++

{% raw %}

A capability can be two files: a definition in YAML and a Rhai script beside it. Put them in
`.ai/repo/capabilities/`, commit them, and the capability is listed, described, validated,
benchmarked and served over HTTP and MCP like one written in Rust. Nothing is compiled, and
nothing is registered anywhere else.

This is how Majordomus is extended from outside. The saver's scenes are the first user of it;
nothing in it is about the saver.

## Writing one

```yaml
# .ai/repo/capabilities/demo.count.yaml
schema: capability/v1
id: demo.count
title: Open issues
description: How many issues are open, of how many there are. Reads only.
calls: [dashboard.overview]
output:
  type: object
  required: [ok]
  properties:
    ok:
      type: boolean
```

```rhai
// .ai/repo/capabilities/demo.count.rhai
fn run(input) {
    let read = cap("dashboard.overview", #{});
    #{ ok: read.ok }
}
```

Try it before committing it with `--discovery filesystem`, which reads the work tree for
everything else too. `share/capabilities/attention.list` is a real one, with an input, cases and
an output of some size.

The YAML is the layer's own subset ([SCHEMAS.md](@/docs/schemas.md)): nested keys and lists, no `{ … }`.

<div class="overflow-x-auto" tabindex="0">

| field | meaning |
|---|---|
| `schema` | `capability/v1` |
| `id` | `<namespace>.<name>`; the namespace is one no builtin module has |
| `title`, `description` | what every surface shows |
| `calls` | the exact ids the script may call; nothing else answers it |
| `input`, `output` | JSON Schema; the input is optional, and an object that admits only what it names |
| `cases` | named inputs it is tested and benchmarked with; needed when the input is not optional |
| `script` | the script's file name, when it is not the definition's with `.rhai` |
| `implements` | the contract it is a member of (below) |
| `config` | a member's settings: JSON Schema properties, each with a `default` |
| `tags` | words to find it by |
| `origin` | `url`, `commit` and the script's `sha256`, for one taken from elsewhere |

</div>


## What is derived

A definition says only what cannot be worked out. The rest follows from it:

- **the route and the tool** from the id: `demo.count` is `GET /api/v1/demo/count` and
  `majordomus_demo_count`; an input deeper than words and numbers makes it `POST`;
- **the effect** is reading, always: a definition that calls a capability which changes something
  is refused when it is loaded;
- **who may ask**: if anything it calls answers only this machine, so does it;
- **OpenAPI, the reference, the catalogue, benchmarks and tests** from the registry entry, by the
  projections every capability goes through.

## What a script can do

It calls `cap(id, input)` and gets `#{ ok, value, error }`; a refusal is an answer, not an
exception. `noise(a, b)` is a number in `[0, 1)` that depends on its arguments alone. That is
all. There is no file, process, network, clock or `eval`, and the sandbox of ADR 0069 bounds its
operations, depth and sizes. Beyond that:

- a run has ten seconds, shared with every script it waits on, and at most eight scripts wait on
  one another;
- every call goes through the executor: the same validation, cache, counters and redaction as a
  call from HTTP, made through a context that can only read;
- an answer may nest 64 deep, and a script that nests deeper fails without harming the process;
- an answer that is not the declared output is an error, and an error names the script's file, line
  and column on every surface.

## Trust

A definition in `share/capabilities/` is part of the installed release. One in a repository runs
only while it is exactly what the commit holds: an untracked, changed, staged or ignored file is
refused and reported. So what runs is what could be reviewed. A symbolic link is refused, and a
script is named by its file name and never by a path.

Something written elsewhere is copied in and committed, with `origin` saying where it is from. If
the script is not the bytes `origin` names, it is refused.

A definition that does not hold is a diagnostic naming the file and the field
(`capability_refused`), and all the others load.

## Contracts

A surface that wants to be extended declares a *contract*: the function a member defines, what it is
given, what it answers, and its limits. It is declared once, in Rust, beside the code that calls
it (`Contract` in `capability/contract.rs`). A definition that says `implements: saver.scene/v1` is
a member. The contract then fixes its input, output and limits, its host reaches it, and the
contract's own fixtures test and benchmark it. A member has no route of its own.

`majordomus run capabilities.contracts` (HTTP `/api/v1/capabilities/contracts`, MCP
`majordomus_contracts`) lists every contract with its schemas, its host and its members. The first is
`saver.scene/v1`: a way of drawing the saver's model ([SAVER.md](@/docs/saver.md)).

Any change a member would notice is a new version, and a definition naming a version this build does not
know is refused with the ones it does.

## What this is not

There are no shared libraries. Rust has no stable binary interface, a library loaded into the
process can do anything the process can, and the released executables are static. A plugin that
needs more than a script can do would be a separate process behind the same definition; it will be
built when something needs it.
{% endraw %}
