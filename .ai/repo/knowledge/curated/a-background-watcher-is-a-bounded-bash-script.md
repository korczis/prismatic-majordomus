---
schema: knowledge/v1
id: a-background-watcher-is-a-bounded-bash-script
kind: knowledge
class: lesson
title: A background watcher is a bounded bash script
description: "When a session or a subagent waits for something in the background (a remote log, a pull request, a run): why a zsh loop with trap 'kill 0' grows without bound, and what to run instead"
status: verified
epistemics: observed
date: 2026-11-30
tags:
  - post-mortem
  - disk
  - memory
  - agents
provenance:
  origin: authored
  derived_from:
    - file:scripts/wait-until
    - file:test/cases/4869_a_background_watcher_is_a_bounded_bash_script.sh
relations:
  - type: documents
    target: file:scripts/wait-until
  - type: relates_to
    target: file:docs/WORKTREES.md
---

# A background watcher is a bounded bash script

## The incident

An agent's shell tool runs each command as `/bin/zsh -c 'source <shell snapshot> && eval "<cmd>"'`,
and agents wrote their background waits as zsh loops:

```sh
trap 'kill 0' EXIT TERM INT
for i in $(seq 1 120); do
  out=$(ssh -o BatchMode=yes host 'grep -E "rc=|DONE" ~/.cache/x.log' 2>/dev/null)
  echo "$out" | grep -q DONE && { echo "$out"; exit 0; }
  sleep 60
done
```

- 2026-10-26: such loops reached 55, 80, 32 and 28 GB. Swap grew from 4 GB to 55 GB, and the Mac's
  free disk fell from 44 GiB to 4-10 GiB.
- 2026-11-03: one merge watcher reached 141 GB in 7 h, and the disk fell to 1 GiB free.
- 2026-11-11 and 2026-11-28: further loops reached 38, 11 and 6.2 GB, the last one 81 minutes
  past its own deadline.
- 2026-11-30: three watchers of one session reached 40 GB and 15 GB in 30-80 minutes. Swap filled
  (16.5 of 17 GB), the disk fell from 41 to 18 GiB, and the landing seat's release push was blocked.

Every time, `kill <pid>` (TERM) did nothing; only SIGKILL by exact pid stopped a loop.

## What was ruled out

All of the following stay at 8-18 MB RSS, in bash, in plain zsh and in zsh with the snapshot
sourced, with and without the trap:

- 100 000 fast iterations of `out=$(echo a); echo "$out" | grep -q zzz`;
- live loops with a slow child (`out=$(sleep 2; echo x)`) at `sleep 0.1` and `sleep 1` for 60 s
  (5-6 MB, flat).

So neither command substitution, the snapshot's `grep` wrapper, the period, nor the slow child
leaks.

## The diagnosis

Each variant ran in a process group of its own (`set -m`), with a sampler that SIGKILLed the group
at 1 GB of summed RSS or at its deadline (zsh 5.9, bash 5.3.15, macOS 26, 2026-11-30):

| variant | after 60 s |
|---|---|
| zsh, `trap 'kill 0' EXIT TERM INT; sleep 1; exit 0` | still alive, 14 MB to 577 MB |
| the same with the snapshot sourced | still alive, 576 MB |
| zsh, the same trap, a loop that simply ends | still alive, 563 MB |
| zsh, `trap 'kill 0' TERM INT; kill 0` | still alive, 581 MB |
| zsh, `trap 'kill 0' EXIT` only | exited in 2 s |
| bash, `trap 'kill 0' EXIT TERM INT; sleep 1; exit 0` | exited in 2 s |
| any live loop, zsh or bash, trap or none | 5-6 MB, flat |

The root cause is the trap, not the loop. In zsh, once a `trap 'kill 0'` that also catches TERM
fires (on `exit`, on the loop's natural end through the EXIT trap, or on any TERM), `kill 0`
sends TERM to the trap's own process group. The shell is in that group, so the TERM handler
runs again and sends TERM again. The process never exits, and its RSS grows by about 9.5 MB/s
(about 34 GB an hour) at 15-35% CPU. TERM is what feeds the recursion, so a plain `kill` cannot
stop it; only SIGKILL can. A watcher therefore leaks from the moment it finishes or is told to
stop. That is why it seemed to grow with wall time: it grows from its end onward. The
experiment also has a hazard of its own: run without `set -m`, `trap 'kill 0'` signals the
caller's group.

## The rule

- A background watcher runs through `scripts/wait-until --every <sec> --for <sec> -- <command>`.
  It is bash whatever shell starts it. It bounds the command by the deadline and checks its own
  RSS every round (exit 13 past `--max-rss-mb`, default 256). It keeps each round's output in a
  file, and it exits at once on TERM, INT and HUP (143, 130, 129), stopping its children by their
  own process groups.
- Never write a raw zsh loop in the snapshot shell for a wait, and never write `trap 'kill 0'`.
  A trap that must stop children names them by pid or by the process group the script gave them.
- Test case 4869 proves each of these, and also refuses any tracked automation line that answers
  TERM, INT or HUP with `kill 0`.
- When the disk drains and no build is running, read `sysctl vm.swapusage` and `top -o mem`. A
  shell over 1 GB is a watcher of this kind: stop it with SIGKILL by its exact pid. macOS frees
  swap files lazily, so `df` recovers over minutes.
