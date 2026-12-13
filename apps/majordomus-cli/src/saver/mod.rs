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
//! 2. [`derive`] hands those answers to a Rhai script (`share/saver/derive.rhai`), compiled
//!    from a tracked file in the crate's one sandbox (ADR 0069). The script infers the
//!    [`model::Model`]: strands of text, bands, a wave, a mood and a tempo. What is inferred
//!    is a script anyone can read and change, not code hidden in a renderer.
//! 3. [`scene`] turns a model into motion on a [`canvas::Canvas`] of ASCII cells with
//!    luminance: rain, spectrum, scope, plasma. A scene draws marks from the model and nothing
//!    else; its randomness decides *where* and *when*, never *what* or *which colour*.
//! 4. [`canvas`] blends: phosphor decay, cross-fades between scenes, and the colour of a
//!    verdict, which is the source's word — `unknown` is grey and never green.
//!
//! The command `majordomus saver` is the terminal adapter over these parts; another adapter
//! (a web page, a status line) composes the same pieces.

pub(crate) mod canvas;
pub(crate) mod derive;
pub(crate) mod hud;
pub(crate) mod model;
pub(crate) mod rng;
pub(crate) mod scene;
pub(crate) mod sources;
