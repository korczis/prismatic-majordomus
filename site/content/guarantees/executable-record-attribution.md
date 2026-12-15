+++
title = "A record the executable writes (a plan transition, a continuity publish, a reasoning record), through the command line or MCP, names the caller's own episode and never the episode the checkout opened last"
description = "A plan transition, a continuity publish and a reasoning record, written by the Rust"
weight = 33
[extra]
claim_id = "executable-record-attribution"
status = "guaranteed"
source = "docs/claims/executable-record-attribution.md"
+++
{% raw %}

## What it means

A plan transition, a continuity publish and a reasoning record, written by the Rust
executable through `majordomus run` or an MCP tool, name the episode of the worker that
called, never the episode the checkout opened last. With two workers in one checkout, each
one's plan transition carries its own session. A caller whose identity names no open
episode gets a record with no session, not somebody else's. It is the rule the shell's
writers have kept since ADR 0164 (see [record-attribution](@/guarantees/record-attribution.md)),
now kept by the executable too (I4291).

## How it works

`apps/majordomus-cli/src/session/attribution.rs` resolves the caller in order:

1. An explicit key. Over MCP, that is the provider session of the episode the calling
   connection belongs to.
2. `MJ_SESSION_KEY`.
3. The provider's session environment: `MAJORDOMUS_PROVIDER_SESSION`, then each
   provider's own variable (`CLAUDE_CODE_SESSION_ID` for Claude Code).
4. With no key, the one episode open in this checkout, or none when several are open.

The key is looked up among the open-episode records under
`.ai/local/state/sessions-open/`, and an episode recorded for another worktree belongs to
that checkout and names nothing here. The ledger, the continuity publisher and the
reasoning store take the session from this resolution. Before I4291 they read
`state/session-current.yaml`, which only says which episode opened last. The task relation
follows the shell's rule: a record relates the active task unless a different,
still-open episode opened it.

## How to see it

```bash
majordomus session start --provider-session worker-a
majordomus session start --provider-session worker-b   # opened last
MAJORDOMUS_PROVIDER_SESSION=worker-a majordomus run plan.transition \
  --input '{"issue":"I0001","transition":"start"}' --format json
jq -c 'select(.event == "plan_start") | {issue, session}' .ai/local/state/ledger.jsonl | tail -n 1
# names worker-a's episode, although worker-b's opened last
```

`test/cases/3049_a_second_workers_record_lands_on_the_first_workers_task.sh` makes a plan
transition from each of two open episodes and checks that each names its own. A third
transition from a caller whose episode is not open must name none.

## What it does not cover

The identity is supplied and never verified, exactly as for the shell's records. A process
that sets another worker's session variable is attributed to that worker. With no episode
open, two callers cannot be told apart. The resolution says which episode a record names;
it does not decide who may write it. The records that decide whether work is done refuse
under another worker's task through the shell's `finish` and `evidence` (I4292), not
through this module.

## Why it exists

The shell's writers stopped misattributing records with ADR 0164, but most workers write
through the executable: the MCP tools and `majordomus run`. There, the ledger read the
checkout's pointer to the last-opened episode, so worker A's plan transition was stamped
with worker B's session whenever B had opened after A. That is the misattribution
milestone M002, "A durable record names the worker that wrote it", exists to end, on the
path most workers take.
{% endraw %}
