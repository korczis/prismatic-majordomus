<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `script` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.4.0 -->
# Module `script` — Scripts

The tracked Rhai scripts of the layer run as capabilities (ADR 0069): a script under .ai/repo/scripts/ reaches the repository only through capabilities, called by the same executor every transport uses, and only those whose effect its grant admits.

Stability: experimental. Capabilities: 2.

## `script.list` — List the tracked scripts

Every .rhai file git tracks under .ai/repo/scripts/: the name script.run takes, the repository-relative path and the SHA-256 of the file as it is in the working tree. Reads git's index and the files; nothing runs.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_script_list` |
| HTTP | `GET /api/v1/script/list` |
| CLI | `majordomus script list` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::script |
| tags | script, automation |

Input: none.

Output: `ScriptListAnswer`.

## `script.run` — Run a tracked script

Run the Rhai script .ai/repo/scripts/<name>.rhai — only a file git tracks — over `input`, and answer its last expression with every capability call it made, in order. The script reaches the repository only through `cap(id, input)`, which calls the capability through the executor; the grant is read-only, so a call to a capability that changes anything is refused and answered `ok: false`, and the run changes nothing. A script does not call a script. The run is bounded by operation, depth and size limits and by `deadline_ms`, and stops at its next operation when its execution is cancelled. An error names the file, line and column: a name that resolves to no tracked script is not_found, a script that throws, runs out of time or is cancelled is refused, and a script that does not compile is internal.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_script_run` |
| HTTP | `POST /api/v1/script/run` |
| CLI | `majordomus script run` |
| cache | — |
| benchmark | waived (repository_declaration) |
| provenance | builtin majordomus_cli::capability::builtin::script |
| tags | script, automation |

| input | type | required | description |
|---|---|---|---|
| `name` | string | yes | The script's name under `.ai/repo/scripts/`, without its `.rhai` extension
(`repository-probe`, `scoring`). Only a file git tracks there runs. |
| `input` | object | no | What the script sees as its constant `input`; an empty object when absent. |
| `deadline_ms` | integer or null | no | The wall-clock bound of the run in milliseconds, at most 600000; 60000 when absent. |

Output: `ScriptRunAnswer`.

