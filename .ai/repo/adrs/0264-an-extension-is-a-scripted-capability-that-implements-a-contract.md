---
schema: adr/v1
id: adr-0264
kind: adr
title: An extension is a scripted capability, and a surface that wants extending declares a contract
status: proposed
date: 2026-12-19
tags:
  - automation
  - capabilities
  - architecture
  - security
related:
  - file:.ai/repo/adrs/0069-a-capability-may-be-scripted.md
  - file:.ai/repo/adrs/0255-a-check-is-composed-in-rhai-proven-in-lean-and-exported-as-facts.md
  - file:docs/SCRIPTED_CAPABILITIES.md
  - file:docs/SAVER.md
  - rule:project.no-new-nouns
  - rule:project.no-network-no-eval
  - file:.ai/repo/project/issues/I1801.yaml
---

# 0264. An extension is a scripted capability, and a surface that wants extending declares a contract

## Context

The saver had four scenes compiled into the executable. The owner asked for it to be extended from
outside without compiling, and for the mechanism to be the general one: scripted in Rhai, derived,
tested, benchmarked, proved where a proof means something, and with nothing more to maintain by hand.
The owner also wished for shared libraries.

ADR 0069 already decided that a capability may be scripted, and its engine is in the tree. What
was missing was the kind, and an answer to a narrower question: how a surface such as the saver is
extended by scripts it has never heard of.

## Decision

**An extension is a scripted capability.** A YAML definition and a Rhai script beside it, under
`.ai/repo/capabilities/` or the release's `share/capabilities/`. It enters the one registry. There
is no plugin registry, no manifest and no new noun.

**A surface that wants extending declares a contract.** A contract is declared once, in Rust, beside
the code that calls it: the function a member defines, its input and output, its limits and the
fixtures it is tried with. A definition says `implements: <contract>`; the rest of its
shape is then the contract's, and stating it again is refused. `saver.scene/v1` is the first.
A change a member would notice is a new version.

**What can be worked out is not declared.** Route, tool, HTTP method, effect and who may ask are
derived from the id, the input and the graph of what a definition calls. A definition may call only
exact ids it names, and only those that read. One that calls something answering this machine
alone answers this machine alone.

**A repository's script runs only as committed.** An untracked, changed, staged or ignored file is refused,
so what runs is what could be reviewed. `--discovery filesystem` is how an author tries one first.
Something written elsewhere is vendored and committed, with its origin and digest.

**A script names things and a host says them.** A scene places marks and names what each is of. The
host looks up the words, the number and the colour. So an extension cannot misreport, whatever its
author meant, and that is a property of the interface and not of review.

**No shared library is loaded.** Rust has no stable binary interface; a library in the process has
the whole of the process's authority and can crash it; and the released executables are static. An
extension that needs a native library, or misses a measured budget after a host function was tried,
is to be a separate process behind the same definition. That tier is named here and not built.

**What is proved is what decides.** `proofs/Admission.lean` proves that a script's call is admitted
only if it reads, at any depth, and that no definition is admitted over something unknown, so no
circle is. `proofs/Flash.lean` proves that two opposing swings of one part of the screen are at
least 334 ms apart whatever a scene asks for. These are models. Each prints a table, and a test
holds the Rust code to it.

## Alternatives rejected

**A plugin system beside the registry.** A second registry, which ADR 0069 and
`project.no-new-nouns` refuse, and which every surface would have to learn.

**A scene trait in Rust with a script adapter.** Two ways to write a scene, one needing a compiler;
the shipped scenes would then never prove that the scripted way is enough.

**A script that paints cells.** It can write any word in any colour, so nothing it draws could be
trusted, and it costs one operation per cell instead of one per mark.

## Consequences

- The four scenes are scripts, and the compiled ones are gone. A repository's scene is listed, set,
  tested and benchmarked exactly as a shipped one.
- A definition that does not hold is a diagnostic, and everything else still loads.
- The contract is Rust and the members are not: adding a surface that can be extended still needs a
  release, adding to one does not.
- What a script costs is time: a frame runs in an interpreter, under a limit on its operations
  and its milliseconds.
