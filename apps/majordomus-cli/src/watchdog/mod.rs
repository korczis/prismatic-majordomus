//! The watchdog: one read of which waiting work is stalled (I3182's core), and a bounded
//! response to it (I4009's core) — one safe retry, then escalation to the owner off the
//! host the work runs on.
//!
//! [`model`] says what waits and for how long; [`sources`] gathers it; [`act`] recovers and
//! escalates; [`carrier`] makes a detached release or landing carrier watchable. The
//! capability module `watchdog` (`capability/builtin/watchdog.rs`) projects it, and the
//! manual is `docs/WATCHDOG.md`.

pub(crate) mod act;
pub(crate) mod carrier;
pub mod model;
pub(crate) mod sources;

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use act::Act;
pub use model::{Deadline, Finding, Observed, Standing};
pub use sources::SourceState;

/// The watchdog's answer: every finding, how each source was read, the deadlines it was
/// judged by and, after `watchdog act`, what was done.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WatchdogReport")]
pub struct Report {
    /// When it was judged, RFC 3339.
    pub at: String,
    /// One sentence: how many pieces of work are stalled.
    pub summary: String,
    /// How many findings are not merely waiting.
    pub stalled: usize,
    /// Every piece of waiting work, stalled first.
    pub findings: Vec<Finding>,
    /// Each source, read or not and why.
    pub sources: Vec<SourceState>,
    /// The deadlines the model declares.
    pub deadlines: Vec<Deadline>,
    /// What `watchdog act` did; empty for `watchdog status`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acts: Vec<Act>,
}

/// Judge `observed`, read from `sources`.
pub(crate) fn report(observed: &Observed, sources: Vec<SourceState>) -> Report {
    let findings = model::classify(observed);
    let stalled = findings
        .iter()
        .filter(|f| f.standing != Standing::Waiting)
        .count();
    let unread = sources.iter().filter(|s| !s.read).count();
    let mut summary = match stalled {
        0 => format!("nothing stalled among {} waiting item(s)", findings.len()),
        n => format!("{n} stalled of {} waiting item(s)", findings.len()),
    };
    if unread > 0 {
        summary.push_str(&format!("; {unread} source(s) could not be read"));
    }
    Report {
        at: crate::peers::rfc3339(
            std::time::UNIX_EPOCH + std::time::Duration::from_secs(observed.now),
        ),
        summary,
        stalled,
        findings,
        sources,
        deadlines: model::deadlines(),
        acts: Vec::new(),
    }
}

/// A snapshot read from `path` under `root`: what a fixture replays. The path must stay
/// inside the repository.
pub(crate) fn snapshot(root: &Path, path: &str) -> Result<Observed, String> {
    let relative = Path::new(path);
    if relative.is_absolute()
        || relative
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!(
            "{path:?}: a snapshot is named relative to the repository, inside it"
        ));
    }
    let text = std::fs::read_to_string(root.join(relative)).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{path} is not a watchdog snapshot: {e}"))
}

/// The snapshot as every source states it: read, from a fixture.
pub(crate) fn fixture_sources() -> Vec<SourceState> {
    vec![SourceState {
        source: "snapshot".into(),
        read: true,
        detail: "replayed from a snapshot; nothing live was read".into(),
    }]
}
