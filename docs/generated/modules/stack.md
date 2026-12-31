<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `stack` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.6.0 -->
# Module `stack` — One stack

The repository's one stack — Rust, Rhai and WASM — measured against the Python it still carries: a baseline of the files that carry it today, which only shrinks (the intent one-stack-no-python-full-coverage, the owner's order of 2026-12-25).

Stability: behaviorally_verified. Capabilities: 1.

## `stack.check` — Refuse new Python

Every .py file outside test/fixtures/economics, and every file under bin/, lib/, scripts/, share/, .githooks/, .github/, .claude/hooks/, test/cases/, handbook/, the justfile and .just/ that invokes python or python3 — as git would commit the tree — must be recorded in .ai/repo/python-baseline.txt, and every record there must still carry Python: a new unit is refused (python.new), a record whose file lost its Python is refused until the line goes (python.stale), so the set only shrinks and every removal is a deliberate act the diff shows. The fixture is counted, never refused. Reads the work tree and git; writes nothing.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_stack_check` |
| HTTP | `GET /api/v1/stack/check` |
| CLI | `majordomus stack check` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::stack |
| tags | stack, governance, migration |

Input: none.

Output: `PythonReport`.

