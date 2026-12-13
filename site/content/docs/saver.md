+++
title = "The saver"
description = "the saver: generated ASCII art — rain, spectrum, scope, plasma — that draws only what the capabilities and the bus answered, derived by a Rhai script, with its doctrine (the art is free, the marks are not), its pipeline and its scenes"
weight = 69
[extra]
source = "docs/SAVER.md"
+++

{% raw %}

`majordomus saver` is generated ASCII art that draws only what the capabilities answered:
a screensaver, an oscilloscope and an equaliser for the repository, in a terminal. It is one
more projection of the registry, beside the HTTP routes, the MCP tools, the Cockpit and the
kiosk: it owns no data, no store and no route, and it changes nothing it reads.

```console
$ majordomus saver                         # animate until q; n/p or 1-4 change the scene
$ majordomus saver -s --cycle 20           # a screensaver: any key ends it
$ majordomus saver --source rules.report   # draw one more capability's answer as well
$ majordomus saver --once --scene scope    # one frame to standard output
$ majordomus saver --model                 # the data under the art, as JSON
$ majordomus saver --list                  # the scenes
```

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

```
capabilities ──executor──▶ sources ──▶ derive.rhai ──▶ model ──▶ scenes ──▶ canvas ──▶ frame ──▶ terminal
monitor.stream ──server──▶  (wrapped     (inference,     (plain    (motion)   (glyph,    (header,   (raw mode,
                             with when    sandboxed)      data)               hue,       caption,   diff paint)
                             and why)                                         luminance) ticker)
```

<div class="overflow-x-auto" tabindex="0">

| part | where | its one job |
|---|---|---|
| sources | `apps/majordomus-cli/src/saver/sources.rs` | read each capability through the executor and the bus through the server, and wrap each reading with `state`, `read_at`, `took_ms`, and `answer`, `signals` or `error` |
| derivation | `share/saver/derive.rhai`, run by `saver/derive.rs` | `fn derive(sources, now)` returns the model; no clock but `now`, no file, no network, bounded work |
| model | `saver/model.rs` | strands, bands, wave, ticker, provenance, mood, tempo; an unknown verdict word is read as `unknown` |
| scenes | `saver/scene/` | rain, spectrum, scope, plasma, and the director that holds each for `--cycle` seconds and cross-fades to the next |
| canvas | `saver/canvas.rs` | cells of glyph, hue and luminance; phosphor decay; cross-fade |
| frame | `saver/hud.rs` | header, caption, ticker and the sources panel |
| terminal | `apps/majordomus-cli/src/commands/saver.rs` | background readers, frame pacing, keys, raw mode, painting only the cells that changed |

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

<div class="overflow-x-auto" tabindex="0">

| scene | what is data | what is decoration |
|---|---|---|
| `rain` | each column spells one strand, top to bottom, in its verdict; a column is earned by weight (a `fail` three for an `ok`'s one); a new bus signal falls once, bright | where and when a drop starts |
| `spectrum` | each bar is a band on a log scale against the largest, with its figure on it and its label under it; a zero is a floor | the bars breathe by a tenth around their height |
| `scope` | the trace is the wave, stretched across the width, in the mood's colour; the caption gives its range | the sweep and the slow scroll |
| `plasma` | each colour covers its verdict's share of the strands' weight | the shape of the field |

</div>


A scene is one file in `saver/scene/` implementing `Scene`, and one entry in `scene::all()`.

## Not yet

- A web adapter (`/ui/saver`) composing the same canvas into a `<pre>` over the server's
  live channel, beside the kiosk (ADR 0160), which draws different scenes with p5.
- Scenes written in Rhai as well as derived in it, once a per-frame script can be bounded
  cheaply enough to run at 24 frames a second.
{% endraw %}
