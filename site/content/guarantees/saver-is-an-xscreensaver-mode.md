+++
title = "The saver draws on the window XScreenSaver names, ends when it is told to, and refuses a name that is no window"
description = "XScreenSaver runs a program of its own choosing, hands it a window and stops it when somebody"
weight = 275
[extra]
claim_id = "saver-is-an-xscreensaver-mode"
status = "guaranteed"
source = "docs/claims/saver-is-an-xscreensaver-mode.md"
+++
{% raw %}

## What it means

XScreenSaver runs a program of its own choosing, hands it a window and stops it when somebody
returns. `majordomus saver --root` is such a program: it draws on the window named in
`XSCREENSAVER_WINDOW` and creates none of its own when one is named.

## How it works

`apps/majordomus-cli/src/saver/x11.rs` speaks the X protocol and paints the same canvas the
terminal is painted from. `majordomus saver --xscreensaver` prints the entry for
`~/.xscreensaver`, derived from the command's own options.

`test/cases/5379_the_saver_is_a_mode_of_xscreensaver.sh` starts a virtual X server, makes a window,
starts the saver on it, reads the picture back and checks that something was drawn. It then
stops the saver with the signal XScreenSaver uses, and checks that a name that is no window is
refused and that the refusal names the variable.

## How to see it

```bash
majordomus saver --xscreensaver
bash test/run.sh 5379_the_saver_is_a_mode_of_xscreensaver
```

## What it does not cover

The case does not run the XScreenSaver daemon. That was done once by hand, with version 6.08 on
a virtual server: it blanked, our process drew after about a second, and it ended on
deactivation. The case is skipped where Xvfb is not installed. The saver does not lock the
screen; XScreenSaver does.

## Why it exists

A screen saver that outlives the moment somebody returns, or draws over another window, is worse
than none.
{% endraw %}
