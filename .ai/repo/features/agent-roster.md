---
schema: feature/v1
id: agent-roster
kind: feature
title: Agent selection follows the roster the client offers, and a name outside it is refused
short_title: Agent roster
headline: Which agents a session can delegate to is derived from Claude Code itself, so a plugin switched off never leaves a command routing work to an agent that is gone.
summary: The roster is the client's built-in agent types, every agent file with front matter and the agents of every enabled plugin; majordomus agents check refuses every command, skill or agent that names an agent type outside it, every agent file the client never loads and every path an agent of this repository names that the checkout lacks, and doctor reports it on every run.
status: stable
weight: 175
domain: governance
featured: true
areas: [governance, verification]
modules: [agents]
rules: [project.agent-references-resolve]
docs: [docs/AGENT_ROSTER.md, docs/EDITORS.md]
related: [doctrine, skills]
tags: [agents, claude-code, derivation]
---

## What it does

`majordomus agents check` derives the roster Claude Code would offer from the client's own
sources and lists it, with every plugin that is installed but not enabled and the agents it
would add. Then it reads every command, skill and loaded agent and refuses a reference to an
agent type outside the roster, unless the line routes by role through a preference chain
(`preferred` -> `fallback`) with a member the roster holds. An agent file without front
matter, which the client never loads, and an agent of this repository pointing at a path the
checkout lacks are refused too. Each finding names the file, the line, the reason and the
remedy; doctor fails a finding in the repository's own files and warns one under the home
directory.

## What it does not do

It never enables a plugin, edits a settings file or deletes an agent: the remedy is named and
the act is the owner's. It judges names by shape and by pattern, never by a suffix, and a
test of it asserts that a reference resolves, never how many agents there are.
