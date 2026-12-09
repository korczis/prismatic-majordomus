+++
title = "The terminal surface"
description = "the terminal surface (ADR 0245): `majordomus mesh top` drawn with ratatui on crossterm, coloured from the design tokens, composed of components declared in one registry, its keys and screens, and the transcript format a chat or the site prints"
weight = 69
[extra]
source = "docs/TUI.md"
+++

{% raw %}

Majordomus is drawn on the terminal as well as in a browser. The terminal surface is a
surface of its own beside `/ui`, the Cockpit, MCP and HTTP ([`SURFACES.md`](@/docs/surfaces.md)),
and it is decided in [ADR 0245](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/adrs/0245-the-terminal-is-a-surface-drawn-with-ratatui.md):
it is drawn with [ratatui](https://ratatui.rs) on crossterm, coloured from the design tokens,
composed of components declared in one registry, and fed by the mesh's event stream. Its
first screen set is `majordomus mesh top`; its model is the capability `mesh.overview`, the
same model the `/ui` mesh screen draws.

The intent it serves is
[`the-majordomus-tui-is-a-derived-surface`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/project/intents/the-majordomus-tui-is-a-derived-surface.yaml);
the slice described here is issue [I5042](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/project/issues/I5042.yaml), and the
slices that follow are I5043 to I5046.

## Using it

```console
$ majordomus mesh top --watch                 # the full screen, tabs, keys, mouse, live
$ majordomus mesh top --watch --interval 30   # collect every 30 s besides every event
$ majordomus mesh top                         # one page, sized to the terminal above it
$ majordomus mesh top --zoom 8 --colour       # one panel (WORK), with colour
$ majordomus mesh top --diff-colour           # for a chat: lines marked for a diff block
$ just mesh-top --watch                       # the same command through the justfile
```

The flags are the same as before the port: `--watch`, `--interval`, `--width`, `--height`,
`--zoom`, `--colour`, `--diff-colour` and `--record`. The `MESHMON_*` environment of
[`MONITOR.md`](@/docs/monitor.md) still applies.

### Screens and tabs

The watching screen has a tab bar under the header, one tab per screen of the registry, each
with a live badge: a count, coloured by the worst finding of that screen.

<div class="overflow-x-auto" tabindex="0">

| Tab | Shows |
| --- | --- |
| Overview | every panel, in the tuned grid (150 × 28 and more) or stacked |
| Machines | machines, network, sparklines, trends |
| Work | work in flight, blackboard, coordination, sessions |
| GitHub | pull requests and CI, automation (runners, queue, MCP, decisions), cooperation, changes |
| Signals | health, the NOW strip, the trunk's runs |

</div>


`Tab` and `Shift-Tab` move between screens, `F1` to `F5` open one, a click on a tab opens it.
The digit and letter keys zoom a panel, as before.

### Keys

The keys are declared once, in `KEYMAP` and `PANELS` of `apps/majordomus-cli/src/mesh/top/spec.rs`;
the footer and the help (`?`) are derived from them, so this table and the screen cannot
disagree for long.

<div class="overflow-x-auto" tabindex="0">

| Key | Does |
| --- | --- |
| `1`–`9`, `0`, `k`, `n`, `h`, `b`, `a` | zoom a panel (its key is in its title); again to return |
| `Enter` | zoom the screen's first panel |
| `Tab`, `Shift-Tab`, `F1`–`F5`, a click | change screen |
| `g`, `Esc` | back from a zoom or the help |
| `r` | collect now |
| `p` | pause or resume the automatic collection |
| `c` | colour on or off |
| `f` | filter WORK by machine |
| `s` | sort WORK: attention, freshness, host, client |
| `?` | the help |
| `q`, `Ctrl-C` | quit; the terminal is given back as it was |
| `Ctrl-Z` | give the terminal back and stop; it is taken again on `fg` |

</div>


## How it is built

<pre class="mermaid">
flowchart LR
  collect["collect.rs"] --&gt; model["model.rs&lt;br/&gt;Overview = mesh.overview"]
  model --&gt; panels["panels.rs&lt;br/&gt;lines per panel"]
  spec["spec.rs&lt;br/&gt;PANELS, SCREENS, KEYMAP"] --&gt; render["render.rs&lt;br/&gt;Components, layout, Buffer"]
  panels --&gt; render
  styling["style.rs"] --&gt; render
  theme["theme.rs"] --&gt; render
  render --&gt; watch["watching screen&lt;br/&gt;crossterm, synchronized update,&lt;br/&gt;tachyonfx effects, app.rs keys"]
  render --&gt; transcript["transcript&lt;br/&gt;plain, --colour SGR runs,&lt;br/&gt;--diff-colour marks"]
</pre>


- **One renderer.** A page is a ratatui `Buffer`. The watching screen hands it to the
  terminal backend, which flushes only the cells that changed; a transcript prints the same
  buffer as plain lines, as SGR colour runs or with diff marks. Colour is a property of a
  cell, so it never moves a character.
- **Components.** A screen is a composition of components (`render::Component`): each panel
  of the registry is a `PanelBox`, the header and the tab bar are components too. A
  component draws itself into a `Rect` of the buffer from the model and the theme.
- **Theme.** `theme.rs` reads the status colours (`ok`, `warn`, `bad`, `info`), the text
  roles and the six tones from the compiled design declaration
  (`share/design/tokens.yaml`), in its dark theme. Gradients (heat: ok → warn → bad; cool:
  cyan → violet → rose) are interpolated in Oklab with colorgrad. No widget names a colour.
- **Colour depth.** Decided once: truecolor, the 256-colour palette, sixteen named colours
  chosen by meaning (green is healthy, yellow degraded, red critical) or none (`NO_COLOR`),
  where glyphs (`■`, `▲`, `●`) and weight carry the meaning alone. The watching screen detects
  the terminal with termprofile; a transcript reads `COLORTERM` and `NO_COLOR`.
- **Responsive.** The overview keeps its tuned grid at 150 × 28 and more and stacks the most
  important panels below that; the other screens set their panels in three columns from
  160 cells, two from 100 and one below; a panel that does not fit its floor is left out.
  Under 60 × 20 the screen says what it needs and `q` still quits.
- **Realtime.** A collector thread collects every `--interval` seconds; a follower thread
  reads `majordomus monitor --follow` and asks for a collection as soon as something happens,
  at most once every five seconds: an event sooner than that is answered when the five seconds
  are over. A follower that ends is started again, and it ends with the page. Both hand the screen their results through a bounded
  channel; the screen takes the newest. It draws only when something changed (the countdown
  in the header changes once a second), every frame inside a synchronized update
  (`CSI ? 2026`), and erases the screen only on a resize.
- **Effects.** A row whose text changed since the last frame is lit in the accent colour and
  fades in 600 ms; changing screen fades the body in. Text in the terminal's default colour
  stays lit and then returns, because it has no RGB value to fade to. Only a truecolor
  terminal shows effects, and none with the colour off. Effects run at 60 frames a second only
  while they move, and the loop idles once they end.
- **Given back on every way out.** `q`, Ctrl-C, SIGINT, SIGTERM and SIGHUP end the loop, a
  guard and a panic hook restore the terminal, and Ctrl-Z gives it back before stopping the
  whole job, `just` included. A page whose terminal was closed ends within seconds, and one
  printing into a pipe ends when nobody reads it any more.

## The transcript format

`majordomus mesh top` without `--watch` prints one frame as text, and that text is a stable
format: the site's replay page (I5046) and the README figures read it, so a change to it is
a change to this section and to the tests that pin it.

- **A frame** is exactly `--height` lines (default: the terminal's rows less 10, at least
  30) of exactly `--width` cells each (default: the terminal's columns less 5, at least 100),
  each line ended by `\n`. A wide character counts as two cells and is printed once.
- **Plain** (the default): the characters only, box-drawing frames included. The header is
  the first four lines, there is no tab bar and no footer, and the body follows.
- **`--colour`**: the same characters with SGR runs between them: a style change is written
  as `ESC[0m` followed by the new style's parameters (`1` bold, `7` reversed, `38;2;R;G;B` or
  `38;5;N` or `3x`/`9x` for the foreground, the same with `48`/`4x`/`10x` for the
  background), and a line whose last cell is styled ends with `ESC[0m`. Removing every
  `ESC[...m` gives the plain frame back, byte for byte. The depth is `COLORTERM`'s
  (`truecolor`/`24bit` give RGB, anything else the 256-colour palette) and `NO_COLOR` gives
  the plain frame.
- **`--diff-colour`**: the plain frame one cell narrower, each line prefixed by one mark for
  a `diff` code block: `-` for a critical finding or a change stamped ` - `, `+` for all
  clear or a change stamped ` + `, a space otherwise.
- **`--zoom K`**: the same frame with panel `K` filling the body.
- **`--record FILE`**: not a frame but the collection as JSON, which `MESHMON_REPLAY=FILE`
  draws again; a replay page that wants many frames records collections and renders them.

The watching screen draws the same buffer; only the terminal it is flushed to differs.

## Where the data comes from

The views have one input, the `Overview` model (`top/model.rs`), which the capability
`mesh.overview` serves; the collection that makes it is isolated behind one function
(`top::overview`, over `collect.rs`). That boundary is deliberate. The owner's order of
2026-12-05 asks for the whole telemetry of this dashboard to be read almost for free and in
constant time from the mesh, as one derived surface exposed on every interface; the
producers (host records, a forge observer, doctor verdicts) and one folded read that yields
the same `Overview` from the journal are a separate slice. When it lands, the source behind
`top::overview` changes and no view does. Until then the views add no reads of their own: the
event-stream follower is one long-lived process, not a read per frame.

## Adding a panel

1. Write its content in `panels.rs`: a function from the model and an inner width to a
   title and lines of text, and a branch of `panel()` for its key.
2. Declare it in `PANELS` of `spec.rs`: its key, its id, a few words of what it shows, its
   priority and its floor of rows. The help, the footer and the zoom key follow from the
   table; `--zoom <key>` needs its variant in `cli::MeshTopPanel` as well.
3. Name it in a screen of `SCREENS` if it belongs on one.
4. Pin it with a test: the render tests draw every screen at every size of the table below.

A panel whose content is declared by a Rhai script in `.ai/repo/` and drawn by the same
renderer is slice I5043/I5044.

## How it is tested

<div class="overflow-x-auto" tabindex="0">

| What | Where |
| --- | --- |
| every screen at 40×10, 80×24, 100×30, 150×40, 187×53 and 220×60 is exactly its size | `render.rs` tests |
| a style moves no character at any colour depth | `style.rs`, `render.rs` tests |
| colours are the design's, gradients run between them, each depth gives its kind of colour | `theme.rs` tests |
| every key, click and resize is a state transition | `app.rs` tests |
| the footer and the help are derived from the tables | `spec.rs` tests |
| the full screen answers keys and signals and gives the terminal back | `tests/mesh_top.rs` (a pseudo-terminal) |
| one page of every size names every finding and every panel zooms | `tests/mesh_top.rs`, `test/cases/4943_the_mesh_monitor_draws_one_page.sh` |

</div>

{% endraw %}
