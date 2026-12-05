---
id: project.agent-references-resolve
version: 1
kind: rule
title: Every agent type a command, skill or agent names resolves in the derived roster
description: Agent selection is derived from the roster Claude Code actually offers — its built-ins, agent files with front matter and the agents of enabled plugins — and `majordomus agents check` refuses every reference outside it, every agent file the client never loads and every path an agent of this repository names that the checkout lacks; doctor reports it, case 5064 pins the regression.
statement: Never write a fixed list of agent types into a command, skill, agent or prompt; route by role with a preference chain whose last member the roster holds, keep every agent file loadable, and keep `majordomus agents check` clean for this repository's own files.
status: active
class: blocking
depends_on: []
tags: [agents, claude-code, derivation, governance]

x-majordomus:
  tests: [test/cases/5064_an_agent_reference_resolves_in_the_roster.sh]
---

# Rationale

On 2026-12-05 the owner asked why automatic agent selection, solved once, had stopped
working, why no test covered it and why nothing had noticed. The answer was a hand-typed
list. `/orchestrate` carried an "enforced" registry of thirteen agent types. Between
2026-08-17 and 2026-09-09 the `feature-dev` and `pr-review-toolkit` plugins were disabled in
`enabledPlugins` (they stayed installed in the plugin cache), so nine of the thirteen names
no longer existed, and `Bash` never was an agent type. Five agent files under
`~/.claude/agents/` had no front matter, so the client never loaded them, while a registry
document called them operational. The `mesh-monitor` agent pointed at a skill and a script
that existed only on an unlanded branch. Every one of these was a name typed by hand and
never compared with what the client offers.

The roster is a fact the machine can derive. A list written down beside it goes stale the
day a plugin is toggled, and nothing tells anyone.

# Required behaviour

**The roster is derived.** `agents.check` (`majordomus agents check`,
`majordomus_agents_check`) reads it from the client's own sources: the built-in agent types
(`crate::agents::BUILTIN_AGENTS`, the one place they are written, which tracks the client),
every `~/.claude/agents/*.md` and `<repository>/.claude/agents/*.md` whose front matter
carries `name` and `description` (a symbolic link is judged by its target), and the agents of
every plugin `enabledPlugins` enables across the user's, the project's and the local settings,
read from the install path `installed_plugins.json` records and named `<plugin>:<agent>`.
Plugins installed but not enabled are listed with the agents they would add.

**References are found by shape and by pattern, never by suffix.** A reference is a name
given to `subagent_type` (`subagent_type: "x"`, `subagent_type="x"`, or a `subagent_type: x`
key opening a line), a backticked agent-shaped word on a line that mentions
`subagent_type`, or a backticked `<plugin>:<agent>` of an installed plugin. A line that is a
preference chain (`preferred` -> `fallback`) is satisfied by any member the roster holds:
that is how a command routes by role and keeps working when a plugin is disabled.

**Three findings refuse.** `agents.unknown_reference`, `agents.no_front_matter`,
`agents.missing_path` (an agent that names this repository, or lives in it, pointing at a
backticked path under `.ai/`, `.claude/`, `apps/`, `bin/`, `docs/`, `lib/`, `scripts/`,
`share/` or `site/` that the checkout lacks). Each names the file, the line, the subject, the
reason and the remedy; the command exits 10.

**Assert resolution, never counts.** A test of the roster asserts that a named reference
resolves or is refused; a floor such as "more than N agents" is not evidence and rots.

# Failure behaviour

`majordomus doctor` runs the check: a finding in this repository's own files FAILs (and with
it the commit hook that runs doctor); a finding under the home directory is the machine's and
WARNs, naming the file, the line and `majordomus agents check`. Case 5064 drives the exact
regression through the command and asks the check of this repository with an empty home.

# Remedy

Route by role: write the preferred agent and a fallback the roster holds on one line
(`feature-dev:code-reviewer` -> `general-purpose`), or enable the plugin; add front matter to
an agent file or delete it when nothing uses it; land the path an agent points at, or point
it at what the trunk has.
