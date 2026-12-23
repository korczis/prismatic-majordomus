+++
title = "The saver"
description = "the saver: generated ASCII art that draws only what the capabilities and the bus answered, in a terminal, a browser and XScreenSaver, with its doctrine (the art is free, the marks are not), its pipeline and how to add a scene"
weight = 69
[extra]
source = "docs/SAVER.md"
+++

{% raw %}

`majordomus saver` is generated ASCII art that draws only what the capabilities answered:
a screensaver, an oscilloscope and an equaliser for the repository, in a terminal. It is one
more projection of the registry, beside the HTTP routes, the MCP tools, the Cockpit and the
kiosk: it owns no data, no store and no route, and it changes nothing it reads.

`majordomus screensaver` is the same command.

```console
$ majordomus saver                         # animate until q; n/p or a digit change the scene
$ majordomus saver -s --cycle 20           # a screensaver: any key ends it
$ majordomus saver --source rules.report   # draw one more capability's answer as well
$ majordomus saver --once --scene scope    # one frame to standard output
$ majordomus saver --model                 # the data under the art, as JSON
$ majordomus saver --list                  # the scenes and their settings
$ majordomus saver --set rain.density=1.5  # change one
```

The same frames, everywhere the registry projects:

<div class="overflow-x-auto" tabindex="0">

| surface | how |
|---|---|
| terminal | `majordomus saver`, animated; `--once` and `--model` for one frame or the model |
| HTTP | `GET /api/v1/saver/model`, `GET /api/v1/saver/frame?scene=scope&width=120&height=36&seed=7` |
| MCP | `majordomus_saver_model`, `majordomus_saver_frame` |
| X11 | `majordomus saver --root`: a display mode of XScreenSaver (below) |
| UI | `/ui/saver`: the server draws the first frame into the page; `share/ui/saver.js` asks for the next every few seconds, cross-fades it in and turns the scene |

</div>


Both capabilities read the bus, the mesh's working state, so they answer a loopback caller
only, as `monitor.stream` does (ADR 0220). `saver.model` is always a new reading.
The frames of a screen share one for up to 20 seconds, so a screen asking for a frame every few
seconds reads the overview once, and the provenance line says when that was.

## Doctrine

1. **The art is free; the marks are not.** Motion, position, shape and glyph density are
   decoration, chosen at random or by a formula. What a mark *says* — its text, its number,
   its colour — is read out of a capability's answer. A random number may decide where a
   letter falls; it never decides which letter, or which colour.
2. **Colour is the source's verdict.** `ok` green, `warn` amber, `fail` red, an event on the
   bus cyan, and `unknown` grey. A thing nobody could judge is never drawn as if it held, and
   blending darkens a hue without changing it: a fading failure is a darker red, never brown.
3. **Every screen says what it shows.** The caption under the header names what the marks
   are; the panel names every source with when it was read and how long it took, or why it
   could not be. A missing source is a grey strand that states its reason, never a calm screen.
4. **Inference is a script, not a renderer.** What the data *means* for the picture — which
   objects become strands, which numbers become bars, how lively the bus is — is decided in
   `share/saver/derive.rhai`, which anyone can read, change, or replace with `--script`.
   Renderers do not interpret answers.
5. **Generic before specific.** The derivation walks any answer: an object with a verdict
   word (`status`, `state`, `verdict`) becomes a strand worded by its own `title`, `value` and
   `detail`; a number beside it becomes a band; a map of counts becomes a band per key. A new
   capability is drawn by naming it (`--source`), not by writing code for it.
6. **Reuse, do not re-implement.** Answers come through the one executor (the same answer
   HTTP, MCP and the Cockpit hand out); the bus is the running server's `monitor.stream`; the
   script runs in the crate's one Rhai sandbox (ADR 0069). The saver adds only drawing.
7. **Compose small parts.** Sources, derivation, model, scenes, canvas, frame and terminal
   are separate modules with one job each; another adapter — a web page, a status line —
   composes the same parts.

## The pipeline

<pre class="mermaid">
flowchart LR
    cap["capabilities"] --&gt;|executor| src["sources: each reading with when and why"]
    bus["monitor.stream"] --&gt;|server| src
    src --&gt; derive["derive.rhai: inference, sandboxed"]
    derive --&gt; model["model: plain data"]
    model --&gt; scenes["scenes: motion"]
    scenes --&gt; canvas["canvas: glyph, hue, luminance"]
    canvas --&gt; frame["frame: header, caption, ticker"]
    frame --&gt; terminal["terminal: raw mode, diff paint"]
</pre>


<div class="overflow-x-auto" tabindex="0">

| part | where | its one job |
|---|---|---|
| sources | `apps/majordomus-cli/src/saver/sources.rs` | read each capability through the executor and the bus through the server, and wrap each reading with `state`, `read_at`, `took_ms`, and `answer`, `signals` or `error` |
| derivation | `share/saver/derive.rhai`, run by `saver/derive.rs` | `fn derive(sources, now)` returns the model; no clock but `now`, no file, no network, bounded work |
| model | `saver/model.rs` | strands, bands, wave, ticker, provenance, mood, tempo; an unknown verdict word is read as `unknown` |
| scenes | `share/capabilities/saver-scene.*`, hosted by `saver/scene/` | say which marks stand where at a phase; the host looks up words and colours, paints them, holds each scene for `--cycle` seconds and cross-fades to the next |
| flash limiter | `saver/flash.rs` | no part of the screen swings in brightness more than three times a second |
| canvas | `saver/canvas.rs` | cells of glyph, hue and luminance; phosphor decay; cross-fade |
| frame | `saver/hud.rs` | header, caption, ticker and the sources panel |
| still | `saver/frame.rs` | one frame of a scene after a few seconds of its time, as text and coloured runs: what `--once`, `saver.frame` and `/ui/saver` all draw through |
| capabilities | `apps/majordomus-cli/src/capability/builtin/saver.rs` | `saver.model` and `saver.frame`, declared once and projected to HTTP and MCP |
| terminal | `apps/majordomus-cli/src/commands/saver.rs` | background readers, frame pacing, keys, raw mode, painting only the cells that changed |
| screen | `apps/majordomus-cli/src/ui/saver.rs`, `share/ui/saver.js` | the first frame in the page, the next ones fetched and cross-faded |

</div>


## The model

<div class="overflow-x-auto" tabindex="0">

| field | inferred by the shipped script from |
|---|---|
| `strands` | every object of an answer carrying a verdict word, and every bus signal, with the source's verdict and its JSON pointer as `origin` |
| `bands` | numbers beside a verdict, maps of counts, and the bus's signals counted by kind |
| `wave` | the bus's signals per minute over the last hour; with no bus, the strands' verdicts (fail high, ok low, unknown zero), and the label says so |
| `ticker` | the bus's newest signals: an action red, attention amber, the rest an event |
| `mood` | the worst verdict word, in the overview's order: fail, unknown, warn, ok |
| `tempo` | 1 + the signals of the last ten minutes / 10, kept within 0.25..4 |
| `provenance` | one line per source: read when and how fast, or why not |

</div>


## The scenes

A scene is a [scripted capability](@/docs/scripted-capabilities.md) that implements `saver.scene/v1`: a
YAML file and a Rhai script. The tool ships some under `share/capabilities/`; a repository adds its
own under `.ai/repo/capabilities/`. Nothing else changes: `--list`, `--set`, the HTTP and MCP
frames, the screen, XScreenSaver's dialog, the tests and the benchmarks all find it.

```yaml
schema: capability/v1
id: saver-scene.dot
title: Dot
description: One mark, in the colour of the worst of {strands} answers
implements: saver.scene/v1
config:
  x:
    title: Column
    type: number
    minimum: 0
    maximum: 80
    default: 3
```

```rhai
fn draw(model, config, frame) {
    [#{ mark: "glyph", of: "mood", x: config.x, y: frame.height / 2, ink: "*" }]
}
```

`draw` is asked for every frame and remembers nothing: the same model, settings, size, seed and
phase give the same marks. A setting that is a number with a `minimum` and a `maximum` becomes a
slider in XScreenSaver's dialog. The description is the caption, and may hold `{strands}`,
`{bands}`, `{shares}` and `{wave}`.

A script never writes a word or picks a colour. Each thing it is given has a name, its `of`; a mark
names the thing, and the host looks up its text, number and verdict. A mark of nothing is drawn in
neutral ink and only in punctuation, so decoration cannot pass for data.

<div class="overflow-x-auto" tabindex="0">

| mark | what it is |
|---|---|
| `drop` | a thing's text spelled down a column, fading up its tail |
| `bar` | a number as a bar, its figure above and its label below |
| `trace` | the model's series across the screen, with a beam |
| `field` | a sum of waves over the whole screen, each verdict colouring its own share |
| `glyph`, `line` | one punctuation character, or a run of it |
| `word` | what a thing says, written out |

</div>


What each field means is in the schema the contract declares, which `majordomus capabilities`
prints for any scene. A frame has at most 2048 marks and 60 ms; a scene that fails says why on the
screen and the others go on.

A scene names a verdict, never a colour. Each verdict is drawn in the text colour the design
gives its status in the dark theme (`ok`, `warn`, `bad`, `neutral` for what nobody could judge,
`info` for a signal), and the frame's ink is the design's body text: every colour is read from
`share/design/tokens.yaml`, the declaration every other surface reads, so a change of the palette
reaches the saver with no change to it.

A cell's colour is its hue at its luminance, and a dim cell would be darker than a letter may be
on the stage. So every lit run of a frame is lifted toward white just as far as it must go to
read at 4.5:1 (WCAG AA for text) on the design's sunken ground in the dark theme, the stage the
screen draws on (`saver/frame.rs`, `legible`). A colour that already reads keeps its value, and
the dimmest letter stays the dimmest one that can still be read.

## XScreenSaver

```console
$ majordomus saver --xscreensaver ~/.local/share/majordomus-saver
```

writes three files there, all derived from the command and the scenes, and prints where each goes:
the program `majordomus-saver`, the settings dialog's XML, and a desktop entry for MATE and Xfce.
Run it again after adding a scene. It touches nothing outside that directory.

The program draws on the window XScreenSaver names in `XSCREENSAVER_WINDOW` (or `--window-id`), and
on nothing else. It maps no window and reads no input; it follows a resize and ends when the window
does. Locking the screen is XScreenSaver's work, never the saver's. The X11 protocol is spoken in
Rust alone, so the static builds have it too, with the X server's own fixed fonts.

## Not yet

- Pushing frames over the server's live channel instead of the screen asking for them.
{% endraw %}
