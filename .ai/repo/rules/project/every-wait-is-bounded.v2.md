---
id: project.every-wait-is-bounded
version: 2
kind: rule
title: Every wait is bounded
description: Every wait carries a timeout, a completion predicate and a recovery path; nothing is spawned without a condition that decides when it is done, and an absence of output is inspected rather than read as progress.
statement: A wait without a timeout, a completion predicate and a recovery path is not a wait but a hang; silence is inspected, never counted as progress.
status: active
class: blocking
depends_on: [project.execution-state-is-authoritative@1, project.never-reported-is-not-green@1]
tags: [process, shell, orchestration]

x-majordomus:
  tests: [test/cases/122_liveness_gate.sh, test/cases/121_liveness_doctrine.sh, test/cases/4584_a_shell_wait_loop_is_a_finding.sh]
---

# Rationale

A worker that has started something and is waiting for it has three ways to be wrong and only
one of them looks like failure. It can wait for something that already finished — the result
sat unconsumed while the worker sat idle, which is what the terminal-focus stall of 2026-09-10
did four times in one evening. It can wait for something that died — the child is gone, no
result will ever arrive, and the wait has become permanent. Or it can wait for something that
is genuinely still working, which is the only case where waiting is the right thing to do.

From inside the wait these three are indistinguishable, because all three produce the same
observation: nothing new. **The absence of output is not evidence about any of them.** A worker
that treats quiet as progress will sit through the first two cases forever, and this repository
has watched it happen: a derivation whose second stage prints nothing for minutes reads exactly
like a run that has been interrupted, and an agent that had already been killed read, for some
time, exactly like an agent that was thinking.

The repository already refuses the same reasoning about verdicts — a check that has not
reported is unknown, never passing. That rule governs how a *finished* run's absent verdict is
read. This one governs the live case: what a worker must have arranged *before* it starts
waiting, so that quiet becomes a question it can answer instead of a state it can only endure.

The arrangement is cheap and it has to be made in advance. Once a worker is blocked on a
foreground command with no timeout, there is no longer anywhere to put the recovery.

# Required behaviour

**Every wait carries three things**: a timeout, so it ends; a completion predicate over real
state, so it can tell finished from quiet; and a recovery path, so that reaching the timeout
leads somewhere other than a stop.

**Nothing is spawned without a completion condition.** A subprocess, background worker,
delegate, test suite, build or external command is started together with the answer to how its
completion will be observed — an exit status, a file, a marker, a message. Retain the
identifier that makes that possible: a pid, a run id, a task id, an output path.

**Silence is inspected, not interpreted.** Where an operation produces no observable progress
within the interval expected of it, the worker looks: at the process and its children, at the
output and log files, at the state artifacts. It establishes whether the work is progressing,
finished, or dead, and it acts on what it found. In particular it checks whether the result it
is waiting for has already arrived and is simply unconsumed, because that is the cheapest of
the three to fix and the easiest to miss.

**No indefinite foreground wait.** A command that can block is given a timeout or run under
something that supervises it. Output is captured rather than left to a terminal, so that the
question "what did it say" survives the wait.

# Failure behaviour

`scripts/liveness-check` reads every tracked shell file and reports two of this rule's shapes.
A network call with no bound on how long it may block — `curl` without `--max-time`, `-m` or
`--connect-timeout`, at command position — is an `unbounded-network` finding: a retry loop
whose body can wait forever is not bounded. A process put into the background whose completion
nothing records within the next six commands is an `unsupervised-spawn` finding: nothing
captures `$!` and nothing waits, so the work is started where no predicate will ever decide it.
The gate runs `always: true` in the `structure` job, and the debt that existed when it landed is
listed in `.ai/repo/liveness-baseline.txt` as `path:class`; a finding outside that list fails,
and a baseline line that no longer matches anything is reported too, so the ratchet tightens
rather than rots.

The scan reads files; a wait loop already running is a process. `majordomus doctor` reads the
account's process table once and names, as a `WARN process pid <pid>` finding, every shell
(bash, zsh, sh, dash, ksh) whose command line holds a `while` or `until` loop that sleeps and
that has run longer than the bound — 30 minutes, or `MAJORDOMUS_WAIT_LOOP_BOUND_SECONDS` —
with its age, resident size and command. Such loops grew to 11-12 GB each on this machine in
October 2026 and to about 49 GB in an adopter's session in November, and each was found only
when the disk was full. Doctor kills nothing; the loop's owner decides. A brief that delegates
work to another worker says it in one line: wait with one bounded command or a completion
notification, never with a background `until ...; do sleep ...; done` loop. The test runner
and a use-case scenario set `MAJORDOMUS_WAIT_LOOPS=off`, so their recorded output does not
depend on what else the machine runs (`test/cases/4584_a_shell_wait_loop_is_a_finding.sh`).

What the scan cannot see stays with review: a wait inside the Rust executable, a recovery path
that exists but is wrong, and a completion predicate that reads the wrong thing. The scan
decides the shapes it names; it does not certify the rest.

# Verification

`scripts/liveness-check`, gated in the `structure` job and mutation-tested by
`test/cases/122_liveness_gate.sh`; `test/cases/121_liveness_doctrine.sh` holds this rule's own
class and enforcement block. The follow-up ADR 0039 named is done: this rule is decided by its
scan rather than by review.
