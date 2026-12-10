---
schema: adr/v1
id: adr-0245
kind: adr
title: The terminal is a surface, drawn with ratatui
status: proposed
date: 2026-12-05
tags:
  - tui
  - surface
  - mesh
  - design
related:
  - file:.ai/repo/adrs/0032-an-external-workspace-is-not-a-provider-the-term-the-depende.md
  - file:.ai/repo/project/intents/the-majordomus-tui-is-a-derived-surface.yaml
  - file:.ai/repo/project/issues/I5042.yaml
  - file:.ai/repo/skills/mesh-monitor/SKILL.md
  - file:apps/majordomus-cli/src/mesh/top/mod.rs
  - file:apps/majordomus-cli/src/commands/mesh_top.rs
  - file:docs/TUI.md
  - file:scripts/ci/crate-boundary
  - test:apps/majordomus-cli/tests/mesh_top.rs
provenance:
  origin: authored
---

# 245. The terminal is a surface, drawn with ratatui

## Context

`majordomus mesh top` (I4993) drew the whole mesh on one terminal page through a layer the
crate wrote for itself: termios and signal handling (`term.rs`), a byte parser for keys
(`keys.rs`), a fixed grid of boxes that only fitted 150 × 28 or more (`layout.rs`), cell
arithmetic (`draw.rs`) and a colourer that re-read the finished text with regular
expressions and painted it with RGB literals (`colour.rs`). Every new screen would have
repeated that layer, and none of it read the design tokens the other surfaces (`/ui`, the
Cockpit, the site) are drawn from.

The owner asked, on 2026-12-05, for the terminal UI to be a surface of its own beside `/ui`,
the Cockpit, MCP and HTTP: built on established libraries rather than reimplemented,
coloured with gradients from the shared design tokens, responsive to any terminal size,
data-driven and extensible, realtime, and measurably best in class.

## Decision

The terminal is a surface, and it is drawn with ratatui (0.30) on crossterm.

- **One renderer.** A page is a ratatui `Buffer`. The watching screen flushes it through the
  terminal backend inside a synchronized update; the transcript modes (`mesh top`,
  `--colour`, `--diff-colour`) print the same buffer as text, as SGR runs or with diff marks.
  Colour never moves a character, because it is a property of a cell, not of the text.
- **Declarative panels.** A panel is a `PanelSpec` (key, title, priority, minimum and ideal
  height, tone) in one table, and its content is a `ViewSpec` (rows of styled spans with a
  severity) that the Rust side draws. The help, the footer and the zoom keys are derived from
  that table, so a panel added there is reachable, documented and zoomable at once. A panel
  whose content comes from a Rhai script (I5043, I5044) returns the same `ViewSpec`.
- **The theme is the design.** Colours come from the compiled design tokens (status
  `ok`/`warn`/`bad`, panel tones); gradients are interpolated in Oklab with colorgrad; the
  colour depth (truecolor, 256, 16, none) is decided once from the terminal with termprofile
  and `NO_COLOR`; widgets never name a colour literal.
- **Responsive.** Three columns at 160 cells or more, two from 100, one below, a minimum of
  60 × 20 under which the screen says so and still answers `q`.
- **Synchronous and realtime.** The crate is synchronous (std threads, tiny_http, its own
  WebSocket), so the loop is std threads and a bounded `sync_channel`, with crossterm's
  `event::poll` bounded by the next frame tick; it redraws only when something changed.
- **Effects are bounded.** tachyonfx highlights a changed value and fades a screen in; effects
  run only while they move and stop within a frame of finishing.

## Alternatives rejected

- **Keep the hand-rolled layer.** It works for one screen and is the reason a second screen
  costs as much as the first; it cannot read the design tokens without a second colour model.
- **An async runtime (tokio) for the loop.** ADR 0032's amendment of 2026-12-05 admits one,
  but the crate is synchronous and nothing measured asks for it: a terminal loop on tokio
  would make the executable carry two concurrency models for one reader and one collector.
- **anstyle-lossy for colour reduction.** termprofile detects the depth and reduces colours in
  one place, and is maintained with ratatui.
- **A web view in a terminal emulator.** It would not run over SSH or in a chat transcript,
  which is where the page is read.

## Consequences

- `term.rs`, `layout.rs`, `colour.rs` and the byte parser of `keys.rs` are deleted, and
  `draw.rs` keeps only the cell arithmetic of text (width, fit, clip) the panels use;
  the model, the collection and the store are kept, and the capability `mesh.overview` is
  unchanged.
- The crate's `rust-version` is 1.88, ratatui's minimum.
- crossterm reads terminal events through mio, which `scripts/ci/crate-boundary` listed as an
  async runtime under ADR 0032. The owner admitted async runtimes (mio, tokio), HTTP server
  stacks and serde on 2026-12-05 (verbatim: "povoluji mio, tokio a pokrocile web servers, serde, etc, si uloz and projekt pokrocil"), recorded as
  ADR 0032's amendment of that date; the gate no longer names mio or tokio, and the five
  crates this decision adds are on its allow-list with their reasons. This surface still
  uses mio only as crossterm's synchronous readiness poll, on one thread.
- Every screen is tested by snapshots over ratatui's `TestBackend` at fixed sizes, by style
  assertions per colour depth and by pseudo-terminal tests of the loop.
- Follow-up work: the generic `majordomus tui` with a `Screen` registry (I5043), views derived
  from capability output schemas and fed live (I5044), the projection, rules and gate that
  enforce the surface (I5045), and its documentation, site page and figures (I5046).
