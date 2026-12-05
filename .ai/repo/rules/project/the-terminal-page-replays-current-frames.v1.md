---
id: project.the-terminal-page-replays-current-frames
version: 1
kind: rule
title: The terminal page and the README figure show frames the current executable draws, recorded from it and never drawn by hand
description: majordomus.dev/terminal/ replays `majordomus mesh top` and the README shows one of its frames. Both are derived by scripts/terminal-frames.mjs from one recorded fixture, through the executable itself, and its --check refuses frames, a figure or a page that the current executable and the current inputs would not produce.
statement: Every frame the site replays and the README figure are output of `majordomus mesh top` over test/fixtures/terminal/collection.json, recorded by scripts/terminal-frames.mjs into site/data/terminal/frames.json and site/static/images/readme/mesh-top.svg. An executable that offers `mesh top` draws every frame again and any difference is stale; one that does not holds the frames to the digest of their inputs. The page's controls are read from the frames, every one is driven in a real browser, and the page loads nothing from another origin.
status: active
class: blocking
depends_on: [project.every-link-and-control-is-tested@1]
tags: [site, tui, derived, readme, projections]

x-majordomus:
  tests: [test/cases/5046_the_terminal_page_replays_current_frames.sh, scripts/lib/terminal/terminal.test.mjs, scripts/lib/terminal/page.e2e.mjs, scripts/lib/interaction-specs/terminal-replay.mjs]
---

# Rationale

The owner's order of 2026-12-05 (intent `the-majordomus-tui-is-a-derived-surface`): the TUI is
"documented, marketed, always up to date", presented "on the landing README.md with figures
rendered at build time from fixtures by the TUI's own renderer (refused by a --check gate when
stale)" and "on the site with an interactive page that replays real frames"; and "musi byt
visible na majordomus.dev, pokryto testy, jinak to neexistuje".

A screenshot in a README is out of date as soon as the next change to the TUI lands, and a page
that redraws a terminal in HTML is a second renderer that drifts from the first. The page and
the figure therefore show the executable's own output. The only thing recorded by hand is the
fixture, and the only check that matters is whether the executable still draws what was
recorded.

# Required behaviour

1. **One source.** The frames are recorded by `scripts/terminal-frames.mjs`. It derives a
   timeline from `test/fixtures/terminal/collection.json` and has the executable draw each step
   through `MESHMON_REPLAY`, at every size preset, for the whole page and for every panel
   `mesh top --help` lists under `--zoom`, at every colour depth. Nothing else writes
   `site/data/terminal/frames.json` or `site/static/images/readme/mesh-top.svg`, and neither file
   is edited by hand.
2. **Nothing listed twice.** The tabs are read from the executable's help, and the presets,
   depths and steps from the frames. The template renders the controls from the frames file, and
   the module paints the colours the frames name. Neither lays out a panel or chooses a colour of
   the TUI's.
3. **Current or refused.** `node scripts/terminal-frames.mjs --check` exits 10 when either file
   differs from what the current inputs and executable produce. Case 5046 runs it with the
   suite's executable. An executable without `mesh top` holds the frames to the digest of the
   fixture and the generator, and says on one line that it did not draw them again.
4. **Driven in a browser.** Every control of the page is claimed by
   `scripts/lib/interaction-specs/terminal-replay.mjs`. `scripts/lib/terminal/page.e2e.mjs`
   clicks every tab, play and pause, the slider, every preset and depth, the deep link, the full
   window and Escape, at desktop and phone width. It refuses horizontal overflow, a console
   error and a request to another origin, and it refuses a line of `site/terminal.mjs` that no
   test ran. With `--live` it drives the deployed page.

# Failure behaviour

- A stale `frames.json` or figure: case 5046 fails with the generator's line naming the file.
  The remedy is `node scripts/terminal-frames.mjs --bin <an executable of this tree>`, with
  both files committed alongside the change that moved them.
- Frames recorded from other inputs, judged by an executable without `mesh top`: exit 10, the
  same remedy with an executable that offers `mesh top`.
- An unclaimed control: `scripts/ci/interaction-check` names it. A control the spec cannot
  drive: `scripts/interaction-probe` names it.
- A behaviour the browser test refutes, overflow, a console error, a foreign request or an
  unrun line: `page.e2e.mjs` exits 10 and names each one.

# Verification

```sh
node --test scripts/lib/terminal/*.test.mjs
node scripts/terminal-frames.mjs --check --bin <executable>
scripts/site-build --no-data && node scripts/lib/terminal/page.e2e.mjs
node scripts/lib/terminal/page.e2e.mjs --live https://majordomus.dev/terminal/
test/run.sh 5046
```
