+++
title = "A build asks before it starts"
description = "On one shared machine, a build that starts by itself is how the disk runs out under every session at once. How Majordomus keeps ordinary commands from building, answers through an executable of the same generation when one exists, borrows one another worktree already built, counts the builds already running, and sends a derive to another machine."
template = "page.html"
[extra]
lang = "en"
related = ["a-saving-is-measured-not-claimed/", "a-doubt-is-settled-by-an-experiment/"]
[extra.translations]
cs = "build-se-pta-nez-zacne/"
+++
{% raw %}

The executable that answers for this repository is built from its own Rust crate. A build of it writes about 2.45 GB and takes minutes on an idle machine. Several AI sessions share one machine here, each in its own worktree, and a build each of them starts on its own is how that machine's disk runs out under all of them at once. On 16 November 2026 the free space of the shared Mac fell from 26 GiB to 6 GiB in about two hours, while three sessions' cargo builds and a container ran beside each other, none of them holding a build slot.

So the question is not how to build faster. It is who may start a build, when, and what a command does when there is no executable to run.

## An ordinary command never builds

On 22 October 2026 a pre-push on a loaded machine sat forty minutes in one gate, then timed out at ninety, queued behind the shared build lock with the tree's executable already built: nine gates ran `cargo run` and ignored the executable they were given. A critique the same day counted at least eight entry paths that could start a build or pass silently without one.

[ADR 0224](@/adrs/adr-0224.md) (accepted) ended it. An ordinary command never starts a build. Building is the explicit build command and the derive, nothing else. A gate, a hook, a recipe, the test harness and the MCP launcher call the tree's executable and never `cargo run`. When the executable is missing or older than its sources, the command either refuses with exit 12, naming the build that would fix it, or answers through a fallback, and every caller class declares which it does; none passes silently. Case 3958 holds every entry path and gate to that.

## A fallback is the same generation, not the same version

The fallback is a release that was built from the same crate. A version string does not prove that: two builds can carry one version and different code. The installed release answers for a tree only when the commit its own record names is in this repository and carries every crate input of the working tree unchanged. Anything else is refused, because a release of another crate answers for a tree it was not built from, and a session told it has no executable can be fixed, while one answered by the wrong one is misled.

## Borrowed from the next worktree

On 15 November 2026 a change to one shell file could not be committed. The commit hook found no executable in its worktree, and the installed release was of another generation, although other worktrees of the same checkout held current executables of the same crate. The only route the refusal named was a build, which cost 18 minutes and 3.4 GiB below the floor the sessions keep. A peer session had borrowed such an executable by hand the day before.

Since I4618 the resolver asks those worktrees before it refuses: after the tree's own executable and the installed release, and only when neither can answer. A worktree's executable is borrowed only when it exists where cargo puts it, is not older than its own sources, its crate has no uncommitted change (a worker editing it will rebuild it in place), and the commit that worktree checks out carries this tree's crate inputs byte for byte. The resolver says on stderr which worktree answered, and builds and copies nothing. When none fits, the refusal names every worktree it judged and why it was not taken. Case 4618 proves it.

## At most five builds at once

A build that is truly needed still asks the machine first. Clause 7 of the rule [project.the-cooperation-model-is-the-owners-word](@/rules/project-the-cooperation-model-is-the-owners-word-4.md) allows at most five builders on one machine, and since I3825 that is a count rather than a number each session has to remember. Before a build starts, the guard counts the cargo processes of the machine that compile, treating a cargo started by a counted one as the same build. At five, it refuses, lists the builds that are running, and names the two ways forward: wait for one to finish, or run the derive elsewhere. `MAJORDOMUS_MAX_BUILDERS=0` disables the count, and a CI runner, which runs one job's build at a time, is not counted. Case 3825 proves it.

## The derive goes elsewhere

The derive regenerates every committed derived file, and every session needs one before it commits; on the shared Mac under load it took up to an hour. [`majordomus offload derive`](@/docs/cli/offload/derive.md) runs it on another machine the repository declares, in that machine's turn, and brings the derived files back staged, committing nothing. The queue is first come, first served, under the rule [project.a-derive-offload-waits-its-turn](@/rules/project-a-derive-offload-waits-its-turn-1.md): before it, five sessions waited on one host with a loop around `mkdir`, the oldest for 2 hours 12 minutes, while later arrivals won the lock. The manual is [`docs/OFFLOAD.md`](@/docs/offload.md).

## What is not done

I3825 asked for two limits, and only one is code. The builder count is enforced; the disk floor still defaults to 5 GiB in the build guard, while the sessions on the shared Mac hold 35 GiB by hand, so I3825 stays open. A borrowed executable is judged at the moment it is asked for: a rebuild in the other worktree between that check and the run is not seen by the command already running. A shared cargo target directory names one executable for every worktree, so there is nothing to borrow. And a refusal with exit 12 is still a stop: the person or agent it reaches has to run the build, or the derive elsewhere, themselves.
{% endraw %}
