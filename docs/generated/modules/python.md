<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `python` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.6.0 -->
# Module `python` — Python that is left

Every file that still runs Python, held to a tracked list that only shrinks: new logic is typed Rust, a Rhai script over typed capabilities, or Rust compiled to WebAssembly.

Stability: behaviorally_verified. Capabilities: 1.

## `python.check` — Refuse new Python

Every code file that uses Python — a .py file, or a line outside a comment that names python or python3 — against .ai/repo/automation/python.jsonl: a file that is not listed, one that uses more than its record allows, a record that allows more than the file uses, a record whose file uses none, one that does not say why it is Python and what replaces it, a duplicate and one out of order are each a finding with its remedy. Reads the files git would commit; no build and no network.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_python_check` |
| HTTP | `GET /api/v1/python/check` |
| CLI | `majordomus python check` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::python |
| tags | python, governance, migration |

Input: none.

Output: `PythonReport`.

