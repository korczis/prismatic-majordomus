+++
title = "Proceeding"
description = "proceeding: what a session told only to proceed does — `proceed.plan`'s claim-aware decision, the take, and `proceed.step`'s work order (`do`, `fan_out`, `report`, `next_due_at`), why the same state answers the same order and key, when a step is done, and the generated `/proceed` skill"
weight = 21
[extra]
source = "docs/PROCEED.md"
+++

{% raw %}

How a session that is told only to proceed finds its work, takes it once, and knows when to
stop. Behaviour as implemented and tested; where this page and the executable disagree, the
page is wrong and changes in the same commit. The decision is
[ADR 0177](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/adrs/0177-a-session-proceeds-through-one-entrypoint-that-composes-the-capabilities.md);
the module is [`proceed.rs`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/apps/majordomus-cli/src/capability/builtin/proceed.rs), the
step is [`proceed/step.rs`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/apps/majordomus-cli/src/capability/builtin/proceed/step.rs) and
the report is [`proceed/report.rs`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/apps/majordomus-cli/src/capability/builtin/proceed/report.rs).

## Two capabilities, one order

<div class="overflow-x-auto" tabindex="0">

| what | command line | what it answers |
|---|---|---|
| `proceed.plan` | `majordomus proceed plan` | the decision: the READY issue nothing refuses, every READY issue passed over with the claim that refused it, and the sources read |
| `proceed.step` | `majordomus proceed step [--intent <id>]` | the step: one work order a loop acts on |
| `proceed.report` | `majordomus proceed report [--width N] [--height N] [--watch [S]]` | where the plan stands, drawn for the terminal of the person watching the loop |

</div>


Neither ranks anything of its own. What acts on the order is `devtask.implement` ([EXECUTIONS.md](@/docs/executions.md)): its execution holds the issue's claim until the run ends; `proceed take`, an earlier second path, is retired (ADR 0177, decision 3 amended). The order is the plan's (`plan.next`: the asked
milestone first, then wave, priority, what an issue unblocks, and id); a claim on the board or
the mesh removes an issue from it without reordering what remains.

## The work order

`proceed.step` asks `proceed.plan` for the decision, `intent_realization.work` for the intent
it serves and `models.route` for a worker's model, and answers:

<div class="overflow-x-auto" tabindex="0">

| field | holds |
|---|---|
| `do` | the capability to run next and its input: `devtask.implement` with the issue and the idempotency key `implement-<issue>`, which is the key `devtask.implement` itself defaults to |
| `fan_out` | the other free READY issues that may run beside it: declared `parallel_safe` (and the ordered issue must be too), sharing no path with anything already ordered, at most four |
| `report` | what to announce on the board, as `peers.announce` takes it: the claim `proceed`, one line, the ordered paths |
| `next_due_at` | when to step again: the next five-minute boundary after `at`; absent when the order is `done` |
| `outcome`, `done`, `reason` | `implement`, `wait` or `done`, and the one sentence that says why |
| `intent` | for an intent: its stage, criteria met, the unmet ones and the issues serving them |
| `key` | the order's identity: the digest of every field but `at`, `next_due_at` and `sources` |
| `at`, `sources` | the moment it was asked at (the clock, or `--at`), and what the decision was read from |

</div>


Each item of `do` and `fan_out` names the issue's execution profile, the effort that profile
declares and the model `models.route` selects for a worker that calls tools.

## The same state answers the same order

The order is a function of what it reads and of the moment it is asked at, and the moment
moves only `next_due_at`. Two steps inside one five-minute interval answer the same order,
byte for byte; a step in a later interval answers the same `key` with a later `next_due_at`;
any change of a fact the order rests on — a claim, a finished issue, new evidence — changes the
key. Nothing is stored: there is no queue of orders and no second claim ledger.

Running the order is idempotent because `devtask.implement` is: an order repeated over the
same state names the same key, and a repeated key answers the execution it started
(`deduplicated`) and creates nothing.

## When it stops

With an intent, only the issues serving its unmet criteria are ordered. The order is `done` —
no `do`, no `fan_out`, no `next_due_at` — when every criterion has current evidence, or the
intent is satisfied, cancelled or superseded. Without an intent the whole plan is stepped, and
the order is `done` when no unfinished issue is left. A step that may take nothing (every
serving issue held or waiting, or a provisional decision because the board or a declared mesh
could not be read) is `wait`: nothing to run, step again at `next_due_at`.

<div class="overflow-x-auto" tabindex="0">

| exit | `proceed step` |
|---|---|
| 0 | work is ordered, or the order is done |
| 10 | the step waits |

</div>


## `/proceed`

`/proceed` is generated from the declaration of `proceed.step` — `.skill("proceed",
"intent")` and its `.follow(...)` — by `majordomus generate editors`, for every product that
reads skills: `.claude/skills/proceed/SKILL.md` for Claude Code and
`.agents/skills/proceed/SKILL.md` for Antigravity and Zed. No file holds a procedure of its
own; a hand edit of either fails `majordomus generate --check`. The text typed after
`/proceed` is the intent, and with none the whole plan is stepped.

```text
/proceed a-session-proceeds-through-the-mesh
  -> proceed.step {intent}            the order
  -> peers.announce report            on the board
  -> devtask.implement do.input       once; a repeat is the same execution
  -> a worker per fan_out item        on the model and effort it names
  -> step again at next_due_at        (/loop), until done
```

The evidence is `test/cases/4005_proceed_step_is_one_idempotent_work_order.sh`.

## Where the plan stands: `proceed.report`

A person who runs `/loop` with `/proceed` watches a loop that does not stop to explain itself.
`proceed.report` is what that person reads, composed from live records each time it is asked
and from nothing typed by hand:

- **the header**: the repository, the moment, the size it was drawn at, the trunk and its
  commit, this checkout's branch and commit, and the commit production serves with how many
  commits of the trunk it lacks (the newest `served.show` observation, counted with
  `git rev-list`);
- **the selection** `proceed.plan` answers: the issue, its reason, its evidence had and needed,
  its scope, what the loop waits on (an unread or partial source, a READY issue another worker
  holds, the unfinished issues by status) and the commands that take it;
- **every milestone** in the plan's order with a bar of DONE over its non-cancelled issues, the
  one in focus marked (the selection's milestone, else `--milestone`, else the active one);
- **every issue of that milestone** with its status, its delivery stage as `plan.delivery`
  infers it (`none`, `branch`, `pr_open`, `merged`, `released`, `deployed`) and its title, the
  selected one marked;
- **every source**, read or not: the plan, the board, the mesh, each delivery source (forge,
  deployments, releases) and production. An unread source is said unread with its reason and
  never drawn as empty.

The capability answers the model and `text`, the model drawn at `width` by `height` (80 by 24
when absent) without colour. One registry projects it to every surface: `majordomus proceed
report`, `GET /api/v1/proceed/report`, the MCP tool `majordomus_proceed_report`, and
[`/cockpit/proceed`](@/docs/cockpit.md), which shows the same model as cards and draws `text` at the
size its URL asks (`?width=238&height=59`). It writes nothing.

```bash
majordomus proceed report --width 80 --height 24
majordomus proceed report --format json
```

**The size.** The command line draws at the terminal's exact size: `--width` and `--height`
first, then `COLUMNS` and `LINES`, then the device (`TIOCGWINSZ` on standard output, standard
error, then `/dev/tty`), then 80 by 24. A height read from the terminal leaves its last row to
the prompt that follows. Every column is allotted from the width — the title gives way first,
an id is cut with an ellipsis rather than pushed out of line — so no line is wider and the
report is never taller; from 140 columns the milestones and the issues sit side by side. The
same width-aware table lays out `majordomus plan status` and `majordomus plan list`, where a
long milestone id used to break every row after it.

**Colour** only when standard output is a terminal and `NO_COLOR` is unset; box characters
only under a UTF-8 locale, ASCII otherwise. `--format json` is the model, the same document
every other surface returns.

**`--watch [SECONDS]`** redraws the report in place on the alternate screen every 30 seconds
(or every `SECONDS`), and at once when the terminal is resized; Ctrl-C, `TERM` or `HUP` restores
the screen the person had and exits 0. A redraw that fails draws what went wrong in its place
and tries again at the next one.

<!-- majordomus:unrun it holds the alternate screen until it is interrupted; its loop is driven by the unit tests of terminal/screen.rs and commands/proceed.rs, which stop it after two frames -->
```bash
majordomus proceed report --watch 10
```

What it draws, at the owner's 238 by 59 and at the classic 80 by 24, over a plan made up for
it, is [`docs/generated/proceed-report.txt`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/docs/generated/proceed-report.txt): `majordomus
generate` writes it from this renderer, so the specimen cannot drift from the drawing.

**Why Rust and not Rhai.** The report measures the terminal with an `ioctl`, reads the
delivery inference and the production observation the executable already holds, restores the
screen from a signal handler, and is shared by three projections and the Cockpit; a Rhai
module can do none of the first three and would be a second reader of the plan.
{% endraw %}
