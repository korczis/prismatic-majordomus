---
schema: feature/v1
id: saver
kind: feature
title: "The saver: generated ASCII art in which every mark is an answer"
short_title: Saver
headline: A terminal, a browser tab or the XScreenSaver of a desktop shows the state of the repository and its mesh as moving ASCII art, and every mark on it comes from something a capability answered.
summary: majordomus saver draws scenes over the dashboard, the newest events and the machines of the mesh. Each scene is a script in a file, a repository adds its own without compiling, and the same frames are drawn in a terminal, at /ui/saver and on a window XScreenSaver owns.
status: stable
weight: 95
domain: surfaces
areas: [observability]
modules: [saver, dashboard, mesh]
rules: [project.ui-derived-state, project.interfaces-are-projections]
claims: [saver-is-an-xscreensaver-mode]
docs: [docs/SAVER.md, docs/SCRIPTED_CAPABILITIES.md]
adrs: [adr-0264]
web: [ui]
related: [observatory, extensions]
tags: [terminal, interface, mesh]
---

## What it does

`majordomus saver` reads the capabilities it is pointed at, infers which of their fields are
verdicts, amounts and names, and draws them. The caption on screen says what the marks are, and
the footer says which capability each one was read from and when. A source that did not answer is
shown as unknown.

Four scenes ship with the tool. Each is a definition and a script, so a repository adds a scene by
committing two files, and the command, the interface and the API list it.

On a desktop, `majordomus saver --xscreensaver` prints the entry XScreenSaver needs. The daemon
then starts it on the window it owns and stops it when somebody returns.

## What it does not do

It writes nothing and starts no work. No tile changes between light and dark more than three times
a second. It does not lock the screen: XScreenSaver does that.
