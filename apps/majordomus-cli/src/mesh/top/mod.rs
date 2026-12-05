//! The whole mesh on one terminal page: `majordomus mesh top` (I4993).
//!
//! Every machine, runtime, session, claim, pull request and CI run, with load, memory and
//! disk of every machine, findings ranked by severity, trends a minute apart and a log of
//! what changed. One collection ([`collect`]) becomes one model ([`model::Overview`]), which
//! the capability `mesh.overview` serves (so the `/ui` screen of I4997 draws the same model)
//! and `mesh top` draws: [`panels`] turn the model into titled lines, [`layout`] sets them
//! in boxes on a page of exactly the size asked, and [`colour`] paints the page afterwards
//! without moving a character. [`keys`] is the watching page's keyboard and [`term`] its
//! terminal. The command itself is [`crate::commands::mesh_top`].
//!
//! Read-only: nothing here moves a ref, writes to the repository or changes the mesh. What
//! it keeps between frames is its own history in its state directory ([`store`]).
//!
//! Its environment is the one the Python monitor it replaces read: `MESHMON_REPO`,
//! `MESHMON_MAJORDOMUS`, `MESHMON_STATE`, `MESHMON_SSH`, `MESHMON_REPLAY`, `MESHMON_PROC`
//! and `MESHMON_ALIASES` ([`collect::Config`]).

pub mod collect;
pub mod colour;
pub mod draw;
pub mod keys;
pub mod layout;
pub mod model;
pub mod panels;
pub mod store;
pub mod term;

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
