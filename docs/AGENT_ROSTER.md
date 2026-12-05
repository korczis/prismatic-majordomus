# Agent roster

Which agent types a Claude Code session can delegate to is a fact the machine can derive.
`majordomus agents check` derives it and refuses every reference to an agent type outside
it (I5087, rule `project.agent-references-resolve`).

```sh
majordomus agents check                  # the roster, disabled plugins, every finding; exit 10 on any
majordomus agents check --format json    # the same answer as an agent-roster/v1 document
majordomus agents check --home DIR       # read DIR/.claude instead of $HOME/.claude
```

The same check is the MCP tool `majordomus_agents_check`. It has no HTTP route: it reads the
caller's home directory, which is a local caller's question.

## Why it exists

On 2026-12-05 the owner asked why automatic agent selection, solved once, no longer worked.
`/orchestrate` carried a hand-typed registry of thirteen agent types. The `feature-dev` and
`pr-review-toolkit` plugins had been disabled months before, so nine of the names no longer
existed; `Bash` never was an agent type. Five agent files had no front matter, so the client
never loaded them, and an agent pointed at a skill that had not landed. Nothing compared any
of these names with what the client offers. This check is that comparison.

## The roster

```mermaid
flowchart LR
  B[built-in agent types<br/>crate::agents::BUILTIN_AGENTS] --> R((roster))
  U["~/.claude/agents/*.md<br/>with name + description"] --> R
  P["repository .claude/agents/*.md<br/>with name + description"] --> R
  S["enabledPlugins<br/>user, project, local settings"] --> E{enabled?}
  I["installed_plugins.json<br/>install path / agents/*.md"] --> E
  E -- yes --> R
  E -- no --> D[disabled: listed with<br/>the agents they would add]
```

- **Built-ins**: `crate::agents::BUILTIN_AGENTS` is the one place they are written; it tracks
  the client (`fork` is the Agent tool's word for a copy of the calling conversation).
- **Agent files**: `~/.claude/agents/*.md` and `<repository>/.claude/agents/*.md` whose front
  matter carries `name` and `description`. A symbolic link is judged by its target.
- **Plugins**: every key `enabledPlugins` sets to `true` in `~/.claude/settings.json`,
  `~/.claude/settings.local.json`, `.claude/settings.json` and `.claude/settings.local.json`
  (a later file overriding an earlier one), resolved through the install path
  `~/.claude/plugins/installed_plugins.json` records; an agent is named `<plugin>:<agent>`.

## References

The check reads every Markdown file under `~/.claude/commands`, `~/.claude/skills`, the
repository's `.claude/commands`, `.claude/skills` and `.ai/repo/skills`, and every loaded
agent file. Hidden directories (`.trash`) are skipped. A reference is:

| shape | example |
|---|---|
| a name given to `subagent_type` | `subagent_type: "general-purpose"`, `subagent_type="Explore"` |
| a backticked agent-shaped word on a line that mentions `subagent_type` | ``one of: `Explore`, `Plan` `` |
| a backticked `<plugin>:<agent>` of an installed plugin, anywhere | `` `feature-dev:code-reviewer` `` |

A line that is a **preference chain** is satisfied by any member the roster holds:

```text
| Code review | `feature-dev:code-reviewer` -> `pr-review-toolkit:code-reviewer` -> `general-purpose` |
```

That is how a command routes by role and keeps working when a plugin is switched off: the
owner's `/orchestrate` does exactly this.

## Findings

| code | refused when |
|---|---|
| `agents.unknown_reference` | a reference names an agent type outside the roster, off a chain with a present member |
| `agents.no_front_matter` | an agent file has no front matter with `name` and `description`, so the client never loads it |
| `agents.missing_path` | an agent that names this repository, or lives in it, points at a backticked path under `.ai/`, `.claude/`, `apps/`, `bin/`, `docs/`, `lib/`, `scripts/`, `share/` or `site/` that the checkout lacks |

`majordomus doctor` runs the check (category `agents`): a finding in the repository's own
files FAILs, one under the home directory WARNs. Case 5064 drives the regression through the
command and asks the check of this repository with an empty home.

## Related

- [EDITORS.md](EDITORS.md): what Claude Code, Zed and Antigravity read from this repository.
- [DOCTRINE.md](DOCTRINE.md): how a rule is enforced.
