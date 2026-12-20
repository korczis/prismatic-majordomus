//! The saver: generated art that draws only what a capability answered (docs/SAVER.md).
//!
//! A screensaver is the oldest projection there is, and here it is one more projection of the
//! registry: it owns no data, no store and no route. It is a pipeline of four small parts,
//! each usable without the others:
//!
//! 1. [`sources`] reads capability answers through the one executor — the same answers the
//!    HTTP routes, the MCP tools and the Cockpit hand out — and the running server's
//!    `monitor.stream`, the bus on which the mesh, the executor and GitHub speak. Each answer
//!    is wrapped with when it was read, how long it took, and why it could not be read.
//! 2. [`derive`] hands those answers to a Rhai script (`share/saver/derive.rhai`), compiled in
//!    the crate's one sandbox (ADR 0069). The script infers the [`model::Model`]: strands of
//!    text, bands, a wave, a mood and a tempo. What is inferred is a script anyone can read and
//!    change, not code hidden in a renderer.
//! 3. [`scene`] asks a scene — a scripted capability that implements `saver.scene/v1` — which marks
//!    stand where, and paints them on a [`canvas::Canvas`] of cells with luminance. The script
//!    decides *where*; the words, the numbers and the colours are looked up in the model.
//! 4. [`canvas`] blends scenes, and [`flash`] keeps any part of the screen from flickering.
//!
//! A terminal (`majordomus saver`), a window XScreenSaver owns ([`x11`]) and a page
//! (`/ui/saver`) are three adapters over these parts.

pub(crate) mod canvas;
pub(crate) mod derive;
pub(crate) mod flash;
pub(crate) mod frame;
pub(crate) mod hud;
pub(crate) mod model;
pub(crate) mod scene;
pub(crate) mod sources;
#[cfg(test)]
pub(crate) mod testing;
pub(crate) mod x11;
pub(crate) mod xscreensaver;
