+++
title = "The saver: generated ASCII art in which every mark is an answer"
description = "majordomus saver draws scenes over the dashboard, the newest events and the machines of the mesh. Each scene is a script in a file, a repository adds its own without compiling, and the same frames are drawn in a terminal, at /ui/saver and on a window XScreenSaver owns."
weight = 95
[extra]
id = "saver"
status = "stable"
source = ".ai/repo/features/saver.md"
+++
{% raw %}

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
{% endraw %}
