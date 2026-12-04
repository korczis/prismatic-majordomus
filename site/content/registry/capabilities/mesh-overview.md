+++
title = "mesh.overview"
description = "One collection of every source the mesh monitor reads, made into the model `majordomus mesh top` draws and the `/ui` screen shows (I4993, I4997): every machine with its runtimes, versions, link delay, sessions and claims and its load, memory, disk and uptime (here, over batch-mode ssh from every online machine of the mesh, or from a session's phase), with the reason when a probe fails; every active session with its age (from its last progress, or for a task session from its start), idle task sessions folded; findings ranked critical, warning and info (master's failed runs with their age and run id, conflicted claims, disk, load, memory, absent machines once each, failed probes, blocked and stalled sessions, a silent source, an incomplete blackboard, a master still for three hours, expired and superseded runtimes, old versions, suspended claims); master and the last release from GitHub; the pull requests, CI runs and queue; the blackboard; and the trends and change log kept in the monitor's state directory (MESHMON_STATE). `record` writes this minute there, as the page does. Sources are the installed release, gh, git, tailscale and ssh, each through the bounded runner with its argument vector, configured by the MESHMON_* environment; a source that cannot answer is a finding, never an error. Reads only, apart from its own state directory."
weight = 138
slug = "mesh-overview"
[extra]
id = "mesh.overview"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
