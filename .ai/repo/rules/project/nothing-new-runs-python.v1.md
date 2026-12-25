---
id: project.nothing-new-runs-python
version: 1
kind: rule
title: Nothing new runs Python, and what still does only shrinks
description: The owner ruled Python out. New logic is typed Rust, a Rhai script over typed capabilities, or Rust compiled to WebAssembly for a browser; every file that still uses Python is on a tracked list whose counts only go down.
statement: Never add a Python file, an embedded Python program or a call of python3; write the logic as a typed capability in Rust, a Rhai script over typed capabilities or Rust compiled to WebAssembly, with its tests and its benchmark, and lower the record of .ai/repo/automation/python.jsonl whenever a use goes.
status: active
class: blocking
depends_on: []
tags: [automation, migration, rust]

x-majordomus:
  tests: [apps/majordomus-cli/tests/python_check.rs]
---

# Rationale

The owner's order of 2026-12-25, verbatim: "nenavidim python, chci vsude kde to je mozne
rhai/rust/wasm + full test bench lean coverage, enforced, always".

A program embedded in a shell script is also a second runtime a machine must have. Gates that
passed on a Mac failed on an image without it, and a version manager's `python3` that is on
`PATH` and starts nothing answered for a parser.

# What is allowed

`python.jsonl` names every file that still uses Python, how many times, why, and what replaces
it. A file that is not listed may use none. A listed file may use exactly what its record says,
so a use that goes takes its number with it and cannot come back.

# Failure behaviour

`majordomus python check` exits 10 and names each file with its remedy, and 12 when the tree
could not be read.

# Verification

```sh
majordomus python check
```
