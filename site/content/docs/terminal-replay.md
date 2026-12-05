+++
title = "The terminal replay: majordomus.dev/terminal/ and the README figure"
description = "the terminal replay: how majordomus.dev/terminal/ and the README figure show `majordomus mesh top` from its own recorded frames, the page's controls and address, the generator and its `--check`, and the tests that hold both current"
weight = 69
[extra]
source = "docs/TERMINAL_REPLAY.md"
+++

{% raw %}

`majordomus mesh top` draws the whole mesh on one terminal page: every machine with its load,
memory and disk, the runtimes, sessions and claims, the pull requests and CI runs, the findings
ranked by severity and what changed minute by minute. A terminal page cannot be shown on a
website, so the site replays it instead. [`/terminal/`](https://majordomus.dev/terminal/)
shows the frames the executable printed, and the README shows one of them as a figure. Both are
derived from one recorded fixture, and CI refuses either one when it is stale.

Rule: `project.the-terminal-page-replays-current-frames`. Issue: I5046. The TUI itself is
I5042 and ADR 0245.

## What the page does

<div class="overflow-x-auto" tabindex="0">

| Control | What it does | In the address |
|---|---|---|
| Screen tabs | the whole page, or one panel zoomed to the whole page; one tab per panel `mesh top --zoom` accepts | `view` |
| Play, Pause, the minute slider | step through the recorded minutes; the change log, the trends and the findings move as they do in a watching terminal | `step` |
| Terminal presets | the page at every size it was drawn at, from the 60×20 minimum to 220×60, so each layout breakpoint can be seen | `size` |
| Colour | 24-bit, 256 colours, 16 colours, or no colour | `depth` |
| Full window | the replay fills the browser window; Escape leaves | `full=1` |

</div>


The address holds the state. A link such as `/terminal/?view=h&size=80x24&depth=mono&step=7`
opens that frame, and parameters the page does not own are kept. A value the frames do not
hold falls back to the default, so an old link never shows an empty screen.

When the screen has focus, or the replay fills the window, the page answers the terminal's own
keys. Each zoom key opens its panel. Escape leaves the full window first, then the zoom. Space
plays or pauses. The arrow keys step one minute back or forward.

When a colour depth is drawn byte for byte like another depth, the frames record that, and the
page says which depth it shows. For example, an executable that has no 16-colour palette draws
16 colours as 256.

Without JavaScript the page shows the README figure. That frame is drawn when the site is built.

## Where the frames come from

<pre class="mermaid">
flowchart LR
  fixture["test/fixtures/terminal/collection.json&lt;br&gt;one recorded collection, invented machines"]
  gen["scripts/terminal-frames.mjs&lt;br&gt;timeline of collections a minute apart"]
  exe["majordomus mesh top&lt;br&gt;MESHMON_REPLAY, --width, --height, --zoom, --colour"]
  frames["site/data/terminal/frames.json&lt;br&gt;terminal-frames/v1"]
  page["/terminal/&lt;br&gt;site/templates/terminal.html + site/terminal.mjs"]
  svg["site/static/images/readme/mesh-top.svg&lt;br&gt;the README figure"]
  fixture --&gt; gen --&gt; exe --&gt; frames
  frames --&gt; page
  frames --&gt; svg
</pre>


1. **The fixture.** `test/fixtures/terminal/collection.json` is one collection that
   `mesh top --record` wrote over the invented mesh of the TUI's own tests (machines alpha to
   golf, nothing real). The host name and the time are fixed.
2. **The timeline.** The generator derives one collection per minute from the fixture. Load,
   memory and disk move. The machine whose host key was unknown answers from the middle on.
   CI runs pass and fail, master moves, one pull request merges and another opens. The rules
   are `stepOf` in the generator, and they are deterministic.
3. **The drawing.** For every step, the generator has the executable draw the page at every size
   preset, for the whole page and for every panel `mesh top --help` lists under `--zoom`, at
   every colour depth. It drives the executable through `MESHMON_REPLAY`. Each drawing runs in its
   own copy of the state directory as it stood before that step, so the change log and the trends
   build up as they do in a watching terminal. The order and the parallelism of the drawings
   cannot change a frame. The generator lists no panel itself. A panel the TUI adds becomes a tab
   at the next recording.
4. **The file.** `site/data/terminal/frames.json` stores every distinct line once and every frame
   as indices into that line table. It records the executable's `--version`, the sizes, views,
   depths and steps, and the digest of its inputs. `scripts/site-build` copies it to
   `/terminal/frames.json` and copies the module to `/js/terminal.mjs`. Both are served from the
   site's own origin. The page loads nothing from anywhere else.
5. **The page.** `site/templates/terminal.html` renders the tabs, presets and depth buttons from
   the file at build time, so every control exists without a script. `site/terminal.mjs` parses
   the SGR sequences of each line into runs and paints them: 24-bit colour, the xterm
   256-colour palette, the sixteen ANSI colours, bold, dim, italic, underline and inverse. The
   page paints each colour the frame names and computes no colour of its own, so a gradient the
   TUI draws is the same gradient on the page.
6. **The figure.** The same module's `frameSvg` draws one frame as SVG: the whole page at 150×40,
   24-bit, at the last step. It places every run at its own column, so the boxes line up in
   whatever monospace font the reader's browser picks. GitHub runs no script in Markdown, so the
   figure is static and links to the live page.

## The generator

```sh
node scripts/terminal-frames.mjs                 # record frames.json and the figure
node scripts/terminal-frames.mjs --check         # write nothing; exit 10 if either is stale
node scripts/terminal-frames.mjs --bin PATH      # draw with this executable
```

The executable is `--bin`, else `$MAJORDOMUS_BIN`, else `bin/majordomus`. Exit 0 means current
or written, 10 means stale, and 12 means the generator cannot tell (the fixture is unreadable,
or there are no frames and no executable to draw them).

An executable without `mesh top` cannot draw the frames again. This is the case for every
release before I5042. The check then holds `frames.json` to the digest of its inputs (the
fixture and the generator) and holds the figure to `frames.json`. It says on one line that the
frames were not drawn again, and exits 0 only if both hold. An executable that offers
`mesh top` draws every frame again, and any difference, even one cell, is stale. So a change to
the TUI that leaves the page behind is refused by case 5046, which the site job runs after it
builds the site.

To refresh the frames after a change to the TUI, build the executable (or take CI's), run
`node scripts/terminal-frames.mjs --bin <it>`, and commit both files with the change.

## Tests

- `scripts/lib/terminal/terminal.test.mjs` (node's test runner): the ANSI reader against every
  SGR form, the palette, the figure, the address round trip, the help parser, the timeline, the
  line table, the depth folding, and the command end to end over a stand-in executable
  (`stand-in.mjs`), including every exit code.
- `scripts/lib/terminal/page.e2e.mjs` (Playwright, a real Chromium): the built page at desktop
  and phone width, with real clicks on every tab, play and pause, the slider, every size and
  colour depth, the deep link, the full window and Escape, the keys, no horizontal overflow, no
  console error, and no request to another origin. It records the module's V8 coverage, and the
  test fails if a line of `site/terminal.mjs` that neither it nor the unit tests ran exists.
  With `--live URL` the same script drives the deployed page.
- `scripts/lib/interaction-specs/terminal-replay.mjs`: the site's control inventory claims
  every control of the page (`scripts/ci/interaction-check`), and `scripts/interaction-probe`
  exercises each one in the interaction-probe jobs.
- Case `test/cases/5046_the_terminal_page_replays_current_frames.sh` runs in the site job after
  the build: the unit tests, the generator's `--check` with the job's executable, a line
  coverage check of the generator, and the browser test over the built site.
- The Pages deploy drives the deployed page with `page.e2e.mjs --live` once the site serves
  the commit (`.github/workflows/pages.yml`, "the terminal page in a real browser").
{% endraw %}
