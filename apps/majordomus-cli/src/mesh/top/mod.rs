//! The whole mesh on the terminal: `majordomus mesh top` (I4993, I5042, ADR 0245).
//!
//! Every machine, runtime, session, claim, pull request, CI run and self-hosted runner, the
//! queue, the MCP servers and the recorded decisions, with load, memory and disk of every
//! machine, findings ranked by severity, trends a minute apart and a log of
//! what changed. One collection ([`collect`]) becomes one model ([`model::Overview`]), which
//! the capability `mesh.overview` serves (so the `/ui` screen of I4997 draws the same model)
//! and `mesh top` draws: [`panels`] turn the model into titled lines, [`spec`] declares the
//! panels, screens and keys, [`theme`] takes the colours from the design tokens, [`style`]
//! gives a line's glyphs their meaning, and [`render`] composes the components into one
//! ratatui buffer for the watching screen and for a transcript alike. [`app`] is the watching
//! screen's state machine and [`tty`] measures the terminal a transcript is printed for. The
//! command itself is [`crate::commands::mesh_top`].
//!
//! Read-only: nothing here moves a ref, writes to the repository or changes the mesh. What
//! it keeps between frames is its own history in its state directory ([`store`]).
//!
//! The views read [`model::Overview`] and nothing else, and the collection is behind
//! [`overview`] alone, so another source of the same model (the journaled telemetry of
//! I5057) replaces the collection without changing a view.
//!
//! Its environment is the one the Python monitor it replaces read: `MESHMON_REPO`,
//! `MESHMON_MAJORDOMUS`, `MESHMON_STATE`, `MESHMON_SSH`, `MESHMON_REPLAY`, `MESHMON_PROC`,
//! `MESHMON_ALIASES` and `MESHMON_TRUNK` ([`collect::Config`]). Nothing names a host or a
//! branch: the machines come from the mesh and the tailnet, the runners from GitHub, and
//! the trunk from the remote's `origin/HEAD` or GitHub's default branch.

pub mod app;
pub mod collect;
pub mod draw;
pub mod model;
pub mod panels;
pub mod render;
pub mod spec;
pub mod store;
pub mod style;
pub mod theme;
pub mod tty;

use std::path::Path;

use collect::Config;
use model::{Options, Overview};

/// The configuration the process environment describes, watching `repo` unless
/// `MESHMON_REPO` names another.
pub fn config(repo: &Path) -> Config {
    Config::from_env(&|k| std::env::var(k).ok(), repo)
}

/// One collection made into the model, this minute recorded in the state directory when
/// `record` holds: what `mesh.overview` answers and `mesh top` draws.
pub fn overview(cfg: &Config, record: bool) -> Result<Overview, String> {
    let c = collect::collect(cfg)?;
    Ok(derive(cfg, c, record))
}

/// The model of a collection already made.
pub fn derive(cfg: &Config, c: model::Collection, record: bool) -> Overview {
    let opts = Options {
        aliases: cfg.aliases.clone(),
        ssh_hosts: cfg.ssh_hosts.clone(),
        record,
    };
    Overview::derive(c, &opts, &cfg.store)
}
