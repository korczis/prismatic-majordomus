+++
title = "Every runtime on the host"
description = "A machine that hosts many checkouts runs many Majordomus servers, and until I3184 each could only be asked about its own repository. How one read, runnable from any directory with no checkout and no server, lists every runtime of a user on a machine from two sources it does not believe, without becoming a registry of its own."
template = "page.html"
[extra]
lang = "en"
related = ["one-branch-one-place/", "a-session-ends-the-work-does-not/"]
[extra.translations]
cs = "kazdy-runtime-na-stroji/"
+++
{% raw %}

A machine that hosts many checkouts runs many Majordomus servers. Every worktree gets its own, every repository its own set, and an older release may still be serving a checkout that nobody has opened since an upgrade. Each server can say a great deal about its own repository: [`docs/MCP.md`](@/docs/mcp.md) describes how `server.status` lists every checkout git registers for the repository, with its lease and where its server stands. What none of them could answer was the question a person asks of the machine: which Majordomus runtimes are running here, for which repositories, at which versions, and which of them are dead?

## One read, from anywhere

I3184 answered it with one capability, `server.runtimes`. On the command line it is [`majordomus runtimes --host`](@/docs/cli/runtimes.md), which runs from any directory and needs no checkout and no server. The same answer is `GET /api/v1/runtimes`, the MCP tool `majordomus_runtimes` and the resource `majordomus://runtimes`.

Each entry is a checkout: its root, the git repository it belongs to, the version it runs and where the version was read from, the port its lease names, the processes working on it, and its standing in the five words the lease already had:

<div class="overflow-x-auto" tabindex="0">

| standing | meaning |
|---|---|
| `absent` | no lease: nothing serves this checkout |
| `starting` | a lease without an address, young enough that its owner is still binding |
| `ready` | the server answers for this checkout, at this executable's version |
| `outdated` | it answers, but from another version or a replaced file |
| `stale` | the lease names a server that does not answer |

</div>


Only `ready` and `outdated` are live. A lease whose process is gone is `stale`, never live, so a dead server cannot pass for a running one. The answer carries the machine's node id as well, read from the mesh's `node.json` and never created by asking.

## Two sources, neither believed

There is no list of runtimes to read, and the decision was not to make one. The critique of 18 October 2026 put it plainly: an index that servers register in would be a new registry, and it would miss every released runtime that never registers. The answer is built from two sources instead, and neither is trusted on its own.

The first is a file of checkout roots, `checkout-roots`, beside `node.json` in the user's state directory. A server that publishes its lease adds its root there. The reader does not believe the file: it reads every root's lease again. The file is a cache, and deleting it loses nothing but speed. A root whose server stopped cleanly is counted under `not_running` and not listed.

The second is the process table: every `majordomus serve` and `majordomus mcp` of the machine, found by executable path and subcommand rather than by a bare name, with its checkout taken from `--repo` or its working directory. That is how a runtime older than the index, release 0.29.0 and earlier, or one started with another state directory, still appears. A process whose checkout cannot be found is listed under `unplaced`, not dropped.

When either source cannot be read, the answer says so in its own field rather than calling the machine empty.

## A read and nothing else

The capability starts nothing, stops nothing and takes over nothing. It has no process of its own and keeps no registry of servers: the index is a cache of roots, never of runtimes, and peers stay the mesh registry's. Case 4665 proves the read with two servers of two repositories, one of which never writes to the reader's index. [ADR 0199](@/adrs/adr-0199.md) records the boundary, in its amendment of 24 November 2026.

## What is not done

The answer is about this user on this machine. Another user's runtimes are not listed, and another machine's are the mesh's to show, through its own registry and state ([`docs/MESH.md`](@/docs/mesh.md)). A runtime listed as `stale` is reported, not cleaned up: removing what a dead server left is a separate, deliberate act. And `server.runtimes` is a snapshot of the moment it was asked; nothing watches the machine between two questions.
{% endraw %}
