+++
title = "One stack"
description = "the one-stack gate: `stack check`, which refuses a new `.py` or `python` invocation outside the economics fixture against a baseline that only shrinks, and how a unit leaves it"
weight = 84
[extra]
source = "docs/STACK.md"
+++

{% raw %}

The repository is written in Rust, with Rhai for scripted capabilities and WASM where a
sandbox must run somebody else's code (ADR 0069). It still carries Python: a handbook
builder, and a run of scripts, hooks and workflows that pipe JSON through `python3 -c`
where `jq` or the executable would do. The owner's order of 2026-12-25 is that none of it
grows and all of it goes: Rust, Rhai or WASM wherever that is possible, each with a full test
bench and Lean proofs, enforced always. The intent `one-stack-no-python-full-coverage` carries
that order with its criteria, and its milestone `one-stack-no-python` quotes it. This document is
the manual of the gate that enforces the first half: nothing new.

## The check

```sh
majordomus stack check --format json       # the verdict as a document; exit 10 on a finding
```

Without `--format json` the same verdict is printed for a person: every finding with its
remedy, then one line with the counts. `--write-baseline` records today's set first (see
"The baseline").

The capability is `stack.check` (`majordomus capabilities describe stack.check`); the
command, the MCP tool `majordomus_stack_check` and `GET /api/v1/stack/check` are its
projections. It reads the tree as git would commit it — tracked files, plus untracked
files no ignore rule excludes — so a unit is refused before it is added rather than after.

A **unit** is either a `.py` file anywhere outside the fixture, or a file under one of the
governed paths whose text invokes Python: the word `python` or `python3` outside a comment
line, as a shell, a workflow step or a recipe would run it. The governed paths are `bin/`,
`lib/`, `scripts/`, `share/`, `.githooks/`, `.github/`, `.claude/hooks/`, `test/cases/`,
`test/lib.sh`, `test/run.sh`, the `justfile`, `.just/` and `handbook/`. A mention in a
comment, a longer word (`pythonic`, `ipython`) and a mention under `docs/` are not units.

The **fixture**, `test/fixtures/economics/`, is the one declared exception: a foreign
Python project the economics acceptance tests exercise as their subject. Its files are
counted in the report and never refused, and a baseline line naming one is a finding.

Every unit must have its line in `.ai/repo/python-baseline.txt`, and every line there must
still name a unit. The findings:

<div class="overflow-x-auto" tabindex="0">

| code               | about                                                                     |
|--------------------|---------------------------------------------------------------------------|
| `python.new`       | a unit the baseline does not record — the refusal that keeps Python from growing |
| `python.stale`     | a line whose file no longer carries Python — removed deliberately, so the diff shows the shrink |
| `python.fixture`   | a line under the fixture, which needs none                                |
| `python.malformed` | a line that is not a repository-relative path, or a path recorded twice   |

</div>


Exit 0 is clean; 10 is a finding; 12 is a tree that could not be measured (no git, no work
tree), which is not a pass. The CI gate `python-check` runs it in the structure job on every
plan.

## The baseline

`.ai/repo/python-baseline.txt` is written by `--write-baseline`, once, from what the tree
carried the day the gate was declared, and never by hand after that. It only shrinks: a
unit that gains Python is `python.new` whether or not it ever carried it before, and a unit
that lost its Python is `python.stale` until its line is deleted. Deleting the line is the
act the pull request shows; writing the baseline again would hide which files moved, so a
second `--write-baseline` is for a repository that has none.

## Removing a unit

Rewrite it in the stack: a `scripts/ci` check that was a Python heredoc becomes a typed
capability with its tests and its bench (`docs/CAPABILITIES.md`); a `python3 -c` over a
JSON document becomes `jq` or a question to the executable; a builder becomes a Rust binary
or a `majordomus generate` stage. Then delete the file's line from the baseline. The
intent's milestone `one-stack-no-python` holds the issues, one per unit or family of units.

## Tests and the bench

The judgement is `apps/majordomus-cli/src/stack/mod.rs`, with its unit tests beside it; the
case `test/cases/5400_new_python_is_refused.sh` drives the executable against a repository
it builds; `apps/majordomus-cli/benches/stack.rs` measures the enumeration and the check at
three tree sizes. The numbers are reported, not asserted, until CI has measured a baseline.
{% endraw %}
