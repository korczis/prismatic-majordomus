//! A node follows the stable release by itself, by consent, and hands its server over in
//! order (ADR 0161, ADR 0235; I2721).
//!
//! `majordomus self update` ([`super::self_update`]) is what a person runs. This module is
//! what a running server decides on its own, every check interval: whether the upgrade the
//! published metadata offers may be applied here, now, without a person. Everything risky
//! stays where it already is — the judgement is [`super::self_update::decide`], the
//! download, verification and swap are `install.sh` — and what is added is the consent:
//!
//! - **what the declaration says** ([`FollowConfig`], the `self_update` section of the mesh
//!   declaration): `follow: stable` applies, `follow: pinned` only reports, `follow: off`
//!   starts no check at all; `check_interval_seconds` is how often (300 by default);
//!   `dirty: defer` (the default) waits for a clean checkout, `dirty: apply` does not;
//! - **what this machine says** ([`Override`], `MAJORDOMUS_SELF_UPDATE`), which can only
//!   narrow, except that `follow-dirty` is a machine's own consent to apply over a dirty
//!   checkout;
//! - **what the installation is**: only an executable `install.sh` laid out is ever
//!   upgraded; a build in a checkout is updated by building it, and never by this;
//! - **what the checkout is**: a working tree with uncommitted changes defers the upgrade,
//!   because a newer tool would judge a task in progress by another generation's rules;
//! - **what happened before**: a version that failed to install here is not retried until a
//!   newer one is published.
//!
//! [`gate`] is that decision, pure, so every branch of it is a unit test.
//!
//! ```
//! use majordomus_cli::release::follow::{gate, Facts, FollowConfig, Mode, Step};
//! use majordomus_cli::release::self_update::Verdict;
//! let mode = Mode::resolve(&FollowConfig::default(), None);
//! let clean = Facts { verdict: Verdict::Upgrade, target: "1.3.0".into(), installed: Ok(()),
//!     dirty: Some(false), failed_before: false };
//! assert_eq!(gate(&mode, &clean).step, Step::Apply);
//! let dirty = Facts { dirty: Some(true), ..clean.clone() };
//! assert_eq!(gate(&mode, &dirty).step, Step::Hold, "a dirty checkout defers without consent");
//! ```

use std::path::{Path, PathBuf};
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::self_update::Verdict;

/// The default seconds between two checks of the stable pointer: five minutes.
pub const DEFAULT_CHECK_INTERVAL: u64 = 300;

/// The shortest interval a declaration may state: a minute. A shorter one would ask the site
/// more often than a release can be published; `MAJORDOMUS_SELF_UPDATE_INTERVAL` may go
/// lower, for a test.
pub const MIN_CHECK_INTERVAL: u64 = 60;

/// What a node does with the stable pointer.
///
/// ```
/// use majordomus_cli::release::follow::Follow;
/// assert_eq!(serde_json::to_value(Follow::Stable).unwrap(), "stable");
/// assert_eq!(Follow::default(), Follow::Stable);
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Follow {
    /// Check every interval, and apply a newer stable release when consent allows.
    #[default]
    Stable,
    /// Check and report; apply only when a person runs `majordomus self update --apply`.
    Pinned,
    /// Start no check at all.
    Off,
}

/// Whether a checkout with uncommitted changes holds the upgrade back.
///
/// ```
/// use majordomus_cli::release::follow::Dirty;
/// assert_eq!(Dirty::default(), Dirty::Defer);
/// assert_eq!(serde_json::to_value(Dirty::Apply).unwrap(), "apply");
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Dirty {
    /// Wait until the checkout is clean, and check again next interval.
    #[default]
    Defer,
    /// Apply whatever the checkout holds: the declaration's consent for every node.
    Apply,
}

/// The `self_update` section of the mesh declaration. Every field has the safe default, and
/// the section as a whole is optional: a declaration that says nothing follows `stable`,
/// every five minutes, deferring over a dirty checkout.
///
/// ```
/// use majordomus_cli::release::follow::{Dirty, Follow, FollowConfig};
/// let stated: FollowConfig = serde_json::from_value(serde_json::json!({
///     "follow": "pinned", "check_interval_seconds": 900 })).unwrap();
/// assert_eq!((stated.follow, stated.check_interval_seconds, stated.dirty),
///     (Follow::Pinned, 900, Dirty::Defer));
/// assert!(FollowConfig { check_interval_seconds: 5, ..FollowConfig::default() }.validate().is_err());
/// assert!(serde_json::from_value::<FollowConfig>(serde_json::json!({"every": 5})).is_err(),
///     "a typo is an error, not a silently ignored wish");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FollowConfig {
    /// `stable` (default), `pinned` or `off`.
    #[serde(default)]
    pub follow: Follow,
    /// Seconds between two checks of `releases/latest.json`; 300 when absent, at least 60.
    #[serde(default = "default_interval")]
    pub check_interval_seconds: u64,
    /// `defer` (default) or `apply`: whether a checkout with uncommitted changes holds the
    /// upgrade back.
    #[serde(default)]
    pub dirty: Dirty,
}

fn default_interval() -> u64 {
    DEFAULT_CHECK_INTERVAL
}

impl Default for FollowConfig {
    fn default() -> Self {
        FollowConfig {
            follow: Follow::Stable,
            check_interval_seconds: DEFAULT_CHECK_INTERVAL,
            dirty: Dirty::Defer,
        }
    }
}

impl FollowConfig {
    /// Refuse an interval shorter than [`MIN_CHECK_INTERVAL`].
    ///
    /// ```
    /// use majordomus_cli::release::follow::{FollowConfig, MIN_CHECK_INTERVAL};
    /// assert!(FollowConfig::default().validate().is_ok());
    /// let hasty = FollowConfig {
    ///     check_interval_seconds: MIN_CHECK_INTERVAL - 1,
    ///     ..FollowConfig::default()
    /// };
    /// assert!(hasty.validate().unwrap_err().contains("below the minimum"));
    /// ```
    pub fn validate(&self) -> Result<(), String> {
        if self.check_interval_seconds < MIN_CHECK_INTERVAL {
            return Err(format!(
                "self_update.check_interval_seconds {} is below the minimum of {MIN_CHECK_INTERVAL}",
                self.check_interval_seconds
            ));
        }
        Ok(())
    }
}

/// What a machine says for itself, in `MAJORDOMUS_SELF_UPDATE`: the service unit or the shell
/// profile of one node, never the repository.
///
/// ```
/// use majordomus_cli::release::follow::Override;
/// assert_eq!(Override::parse("off"), Some(Override::Off));
/// assert_eq!(Override::parse("follow-dirty"), Some(Override::FollowDirty));
/// assert_eq!(Override::parse("whatever"), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Override {
    /// This machine starts no check.
    Off,
    /// This machine checks and reports, and applies nothing.
    Check,
    /// The declaration decides (the same as no override).
    Follow,
    /// The declaration decides, and this machine consents to an upgrade over a dirty checkout.
    FollowDirty,
}

impl Override {
    /// Read one spelling; anything else is no override (and the reader says so).
    ///
    /// ```
    /// use majordomus_cli::release::follow::Override;
    /// assert_eq!(Override::parse(" check "), Some(Override::Check));
    /// assert_eq!(Override::parse("on"), None);
    /// ```
    pub fn parse(word: &str) -> Option<Override> {
        match word.trim() {
            "off" => Some(Override::Off),
            "check" => Some(Override::Check),
            "follow" => Some(Override::Follow),
            "follow-dirty" => Some(Override::FollowDirty),
            _ => None,
        }
    }

    /// The machine's override, from the environment.
    ///
    /// ```
    /// use majordomus_cli::release::follow::Override;
    /// // whatever the environment says, it is one of the spellings or no override at all
    /// let read = Override::from_env();
    /// let said = std::env::var("MAJORDOMUS_SELF_UPDATE").ok();
    /// assert_eq!(read, said.as_deref().and_then(Override::parse));
    /// ```
    pub fn from_env() -> Option<Override> {
        std::env::var("MAJORDOMUS_SELF_UPDATE")
            .ok()
            .and_then(|w| Override::parse(&w))
    }
}

/// The effective mode on this machine: the declaration, narrowed by the machine's override.
///
/// ```
/// use majordomus_cli::release::follow::{Follow, FollowConfig, Mode, Override};
/// let declared = FollowConfig::default();
/// assert_eq!(Mode::resolve(&declared, Some(Override::Check)).follow, Follow::Pinned);
/// assert_eq!(Mode::resolve(&declared, Some(Override::Off)).follow, Follow::Off);
/// assert!(Mode::resolve(&declared, Some(Override::FollowDirty)).dirty_consent);
/// // a machine cannot turn on what the declaration turned off
/// let off = FollowConfig { follow: Follow::Off, ..FollowConfig::default() };
/// assert_eq!(Mode::resolve(&off, Some(Override::Follow)).follow, Follow::Off);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Mode {
    /// What the node does.
    pub follow: Follow,
    /// Whether an upgrade may be applied over a dirty checkout.
    pub dirty_consent: bool,
    /// Seconds between checks.
    pub interval_seconds: u64,
    /// Where each part came from, in one line a person reads.
    pub source: String,
}

impl Mode {
    /// The declaration's section, narrowed by `machine`.
    ///
    /// ```
    /// use majordomus_cli::release::follow::{Dirty, FollowConfig, Mode, Override};
    /// let consenting = FollowConfig { dirty: Dirty::Apply, ..FollowConfig::default() };
    /// assert!(Mode::resolve(&consenting, None).dirty_consent);
    /// assert!(!Mode::resolve(&FollowConfig::default(), Some(Override::Follow)).dirty_consent);
    /// ```
    pub fn resolve(declared: &FollowConfig, machine: Option<Override>) -> Mode {
        let follow = match (declared.follow, machine) {
            (Follow::Off, _) | (_, Some(Override::Off)) => Follow::Off,
            (Follow::Pinned, _) | (_, Some(Override::Check)) => Follow::Pinned,
            (Follow::Stable, _) => Follow::Stable,
        };
        let dirty_consent =
            declared.dirty == Dirty::Apply || machine == Some(Override::FollowDirty);
        let interval_seconds = std::env::var("MAJORDOMUS_SELF_UPDATE_INTERVAL")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .filter(|s| *s > 0)
            .unwrap_or(declared.check_interval_seconds);
        let source = match machine {
            Some(m) => format!(
                "the mesh declaration, narrowed by MAJORDOMUS_SELF_UPDATE={}",
                serde_json::to_value(m)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default()
            ),
            None => "the mesh declaration".to_string(),
        };
        Mode {
            follow,
            dirty_consent,
            interval_seconds,
            source,
        }
    }
}

/// What one round knows when it asks whether to apply.
///
/// ```
/// use majordomus_cli::release::follow::{gate, Facts, FollowConfig, Mode, Step};
/// use majordomus_cli::release::self_update::Verdict;
/// let unknown = Facts { verdict: Verdict::Upgrade, target: "1.3.0".into(), installed: Ok(()),
///     dirty: None, failed_before: false };
/// // a checkout whose state could not be told holds the upgrade back
/// assert_eq!(gate(&Mode::resolve(&FollowConfig::default(), None), &unknown).step, Step::Hold);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// The verdict of [`super::self_update::decide`] on the stable pointer.
    pub verdict: Verdict,
    /// The version the stable pointer names (empty when unread).
    pub target: String,
    /// Whether the executable is an installation `install.sh` laid out, or why not.
    pub installed: Result<(), String>,
    /// Whether the served checkout has uncommitted changes; `None` when that could not be
    /// told, which holds the upgrade back like a dirty checkout does.
    pub dirty: Option<bool>,
    /// Whether this version failed to install on this installation before.
    pub failed_before: bool,
}

/// Apply now, or hold and check again next interval.
///
/// ```
/// use majordomus_cli::release::follow::Step;
/// assert_eq!(Step::default(), Step::Hold, "a record without a step applied nothing");
/// assert_eq!(serde_json::to_value(Step::Apply).unwrap(), "apply");
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// Run `self update --apply` now.
    Apply,
    /// Apply nothing this round, for the reason beside it.
    #[default]
    Hold,
}

/// The step, with the sentence that says why.
///
/// ```
/// use majordomus_cli::release::follow::{gate, Facts, FollowConfig, Gated, Mode, Step};
/// use majordomus_cli::release::self_update::Verdict;
/// let clean = Facts { verdict: Verdict::Upgrade, target: "1.3.0".into(), installed: Ok(()),
///     dirty: Some(false), failed_before: false };
/// let gated: Gated = gate(&Mode::resolve(&FollowConfig::default(), None), &clean);
/// assert_eq!(gated.step, Step::Apply);
/// assert!(!gated.reason.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Gated {
    /// Apply or hold.
    pub step: Step,
    /// Why, in one sentence.
    pub reason: String,
}

/// Decide one round. The order is the order of the consent: nothing to apply, no
/// installation, a mode that only reports, a version that failed here, a checkout whose
/// state is unknown or dirty without consent — and only then apply.
///
/// ```
/// use majordomus_cli::release::follow::{gate, Facts, FollowConfig, Follow, Mode, Step};
/// use majordomus_cli::release::self_update::Verdict;
/// let mode = Mode::resolve(&FollowConfig::default(), None);
/// let f = Facts { verdict: Verdict::Upgrade, target: "1.3.0".into(), installed: Ok(()),
///     dirty: Some(false), failed_before: false };
/// let built = Facts { installed: Err("a build in a checkout".into()), ..f.clone() };
/// assert!(gate(&mode, &built).reason.contains("a build in a checkout"));
/// let failed = Facts { failed_before: true, ..f.clone() };
/// assert_eq!(gate(&mode, &failed).step, Step::Hold);
/// let pinned = Mode { follow: Follow::Pinned, ..mode.clone() };
/// assert!(gate(&pinned, &f).reason.contains("self update --apply"));
/// ```
pub fn gate(mode: &Mode, facts: &Facts) -> Gated {
    let hold = |reason: String| Gated {
        step: Step::Hold,
        reason,
    };
    let v = &facts.target;
    match facts.verdict {
        Verdict::Upgrade => {}
        Verdict::Current => return hold(format!("v{v} is running; nothing to apply")),
        Verdict::Refused => {
            return hold(format!(
                "the stable pointer names v{v}, which an update may not move to"
            ))
        }
        Verdict::Unanswered => {
            return hold("the stable pointer could not be read; checked again next interval".into())
        }
    }
    if let Err(why) = &facts.installed {
        return hold(format!(
            "v{v} is available, but this executable is not an installation: {why}"
        ));
    }
    match mode.follow {
        Follow::Off => return hold("follow is off".into()),
        Follow::Pinned => {
            return hold(format!(
                "v{v} is available; this node is pinned, so only a person applies it, with \
                 majordomus self update --apply"
            ))
        }
        Follow::Stable => {}
    }
    if facts.failed_before {
        return hold(format!(
            "v{v} failed to install here before; it is retried only once a newer release is published"
        ));
    }
    match (facts.dirty, mode.dirty_consent) {
        (None, false) => {
            return hold(format!(
                "v{v} is available, but whether the checkout is clean could not be told; deferred"
            ))
        }
        (Some(true), false) => {
            return hold(format!(
                "v{v} is available, and the checkout has uncommitted changes: deferred until it \
                 is clean (consent: self_update.dirty: apply in the declaration, or \
                 MAJORDOMUS_SELF_UPDATE=follow-dirty on this machine)"
            ))
        }
        _ => {}
    }
    Gated {
        step: Step::Apply,
        reason: format!("v{v} is newer, stable and listed, and every consent holds"),
    }
}

/// What the follower last did on this installation, kept at `<prefix>/self-update.json` so
/// that every server of the installation, and `self update --check`, read the same record.
///
/// ```
/// use majordomus_cli::release::follow::{FollowState, Step};
/// let s: FollowState = serde_json::from_str(r#"{"checked_at_unix":1,"running":"1.2.0",
///   "stable":"1.3.0","step":"hold","reason":"dirty"}"#).unwrap();
/// assert_eq!(s.step, Step::Hold);
/// assert!(s.failed.is_empty() && s.handover.is_none());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FollowState {
    /// When the round ran, seconds since the Unix epoch.
    pub checked_at_unix: u64,
    /// The version running when it ran.
    pub running: String,
    /// The version the stable pointer named, when it was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable: Option<String>,
    /// What the round decided.
    #[serde(default)]
    pub step: Step,
    /// Why.
    pub reason: String,
    /// The version the round installed and read back, when it applied one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed: Option<String>,
    /// How the running server was handed over to the new version, when one was installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handover: Option<String>,
    /// Versions that failed to install here, never retried.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<String>,
    /// The last version the installer refused because its provenance could not be
    /// verified: not a failure of the release, so it is tried again, but only after
    /// [`PROVENANCE_RETRY_INTERVALS`] intervals (I4728).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance_refused: Option<ProvenanceRefusal>,
    /// What started this round early, when something did: a linked runtime that runs a
    /// newer version. It is a trigger only; the version applied is the stable pointer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triggered_by: Option<String>,
}

/// A version an unattended round did not install because its provenance could not be
/// verified, and when (I4728).
///
/// ```
/// use majordomus_cli::release::follow::ProvenanceRefusal;
/// let r: ProvenanceRefusal = serde_json::from_str(
///     r#"{"version":"1.3.0","at_unix":5,"why":"gh is not signed in"}"#).unwrap();
/// assert_eq!((r.version.as_str(), r.at_unix), ("1.3.0", 5));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProvenanceRefusal {
    /// The version refused.
    pub version: String,
    /// When, seconds since the Unix epoch.
    pub at_unix: u64,
    /// The installer's words.
    pub why: String,
}

/// How many check intervals a provenance refusal holds the same version back before the
/// follower downloads it again: an hour at the default interval.
pub const PROVENANCE_RETRY_INTERVALS: u64 = 12;

/// Where an installation's follower record lives.
///
/// ```
/// use majordomus_cli::release::follow::state_path;
/// let at = state_path(std::path::Path::new("/opt/majordomus"));
/// assert_eq!(at, std::path::Path::new("/opt/majordomus/self-update.json"));
/// ```
pub fn state_path(prefix: &Path) -> PathBuf {
    prefix.join("self-update.json")
}

/// Read the record; absent or unreadable is no record.
///
/// ```
/// use majordomus_cli::release::follow::{read_state, state_path};
/// let dir = tempfile::tempdir().unwrap();
/// assert!(read_state(dir.path()).is_none(), "absent");
/// std::fs::write(state_path(dir.path()), "not json").unwrap();
/// assert!(read_state(dir.path()).is_none(), "unreadable");
/// ```
pub fn read_state(prefix: &Path) -> Option<FollowState> {
    let text = std::fs::read_to_string(state_path(prefix)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Write the record atomically (a temporary file renamed over it).
///
/// ```
/// use majordomus_cli::release::follow::{read_state, write_state, FollowState};
/// let dir = tempfile::tempdir().unwrap();
/// let state = FollowState { running: "1.2.0".into(), reason: "up to date".into(),
///     ..FollowState::default() };
/// write_state(dir.path(), &state).unwrap();
/// assert_eq!(read_state(dir.path()), Some(state));
/// ```
pub fn write_state(prefix: &Path, state: &FollowState) -> std::io::Result<()> {
    let path = state_path(prefix);
    let tmp = path.with_extension(format!("json.{}", std::process::id()));
    let body = serde_json::to_string_pretty(state).unwrap_or_default();
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, &path)
}

/// One applier per installation: a lock file holding the applying process's pid, created
/// exclusively. A lock whose process is gone is taken over; a live one is never waited on.
///
/// ```
/// use majordomus_cli::release::follow::ApplyLock;
/// let dir = tempfile::tempdir().unwrap();
/// {
///     let _held = ApplyLock::take(dir.path()).unwrap();
///     assert!(dir.path().join("self-update.lock").exists());
/// }
/// assert!(!dir.path().join("self-update.lock").exists(), "the lock ends with its holder");
/// ```
pub struct ApplyLock {
    path: PathBuf,
}

/// How long an apply lock is honoured: an hour, far beyond any install. The file holds the
/// holder's decimal pid and nothing else; a lock older than this, or whose pid is gone, is
/// taken over, so a reused pid never holds an installation for longer than this.
pub const APPLY_LOCK_STALE: Duration = Duration::from_secs(3600);

impl ApplyLock {
    /// Take the lock, or say who holds it.
    ///
    /// ```
    /// use majordomus_cli::release::follow::ApplyLock;
    /// let dir = tempfile::tempdir().unwrap();
    /// let held = ApplyLock::take(dir.path()).unwrap();
    /// assert!(ApplyLock::take(dir.path()).is_err(), "one applier per installation");
    /// drop(held);
    /// assert!(ApplyLock::take(dir.path()).is_ok(), "released on drop");
    /// // a lock left by a process that is gone is taken over
    /// std::fs::write(dir.path().join("self-update.lock"), "999999999").unwrap();
    /// assert!(ApplyLock::take(dir.path()).is_ok());
    /// ```
    pub fn take(prefix: &Path) -> Result<ApplyLock, String> {
        let path = prefix.join("self-update.lock");
        for _ in 0..2 {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    use std::io::Write;
                    let _ = write!(f, "{}", std::process::id());
                    return Ok(ApplyLock { path });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let holder = std::fs::read_to_string(&path)
                        .ok()
                        .and_then(|s| s.trim().parse::<i32>().ok());
                    // a pid is reused: a lock older than any install takes is stale whoever
                    // holds the number now
                    let fresh = std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age < APPLY_LOCK_STALE);
                    match holder {
                        Some(pid) if pid > 0 && fresh && alive(pid) => {
                            return Err(format!("process {pid} is applying an update here"))
                        }
                        _ => {
                            let _ = std::fs::remove_file(&path);
                        }
                    }
                }
                Err(e) => return Err(format!("{}: {e}", path.display())),
            }
        }
        Err(format!("{} could not be taken", path.display()))
    }
}

impl Drop for ApplyLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn alive(pid: i32) -> bool {
    // SAFETY: kill with signal 0 sends nothing; it only asks whether the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Whether the checkout at `root` has uncommitted changes, untracked files included; `None`
/// when git could not answer.
///
/// ```
/// use majordomus_cli::release::follow::checkout_dirty;
/// let dir = tempfile::tempdir().unwrap();
/// assert_eq!(checkout_dirty(dir.path()), None, "no repository, no answer");
/// ```
pub fn checkout_dirty(root: &Path) -> Option<bool> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["status", "--porcelain=v1"])
        .output()
        .ok()?;
    out.status.success().then_some(!out.stdout.is_empty())
}

/// The wait before the next round: the interval with up to a tenth of it added, so that the
/// nodes of a mesh do not all ask the site in the same second.
///
/// ```
/// use majordomus_cli::release::follow::jittered;
/// use std::time::Duration;
/// let d = jittered(300, 7);
/// assert!(d >= Duration::from_secs(300) && d <= Duration::from_secs(330));
/// assert_eq!(jittered(1, 0), Duration::from_secs(1));
/// ```
pub fn jittered(interval_seconds: u64, seed: u64) -> Duration {
    let spread = interval_seconds / 10;
    let extra = if spread == 0 { 0 } else { seed % (spread + 1) };
    Duration::from_secs(interval_seconds + extra)
}

/// Whether the server this process runs is owned by a client (an MCP session's stdio, a
/// pipe, or a server started with `--idle`), and so may be handed over by starting the new
/// version beside it. A server that runs until it is stopped is a service manager's or an
/// operator's to restart (I2722).
///
/// ```
/// use majordomus_cli::release::follow::client_owned;
/// let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
/// assert!(client_owned(&args(&["majordomus-cli", "mcp"]), false));
/// assert!(client_owned(&args(&["majordomus-cli", "serve", "--idle", "1800"]), false));
/// assert!(client_owned(&args(&["majordomus-cli", "serve", "--idle=60"]), false));
/// assert!(!client_owned(&args(&["majordomus-cli", "serve", "--idle", "0"]), false));
/// assert!(!client_owned(&args(&["majordomus-cli", "serve"]), false));
/// assert!(client_owned(&args(&["majordomus-cli", "serve"]), true), "a pipe owns it");
/// ```
pub fn client_owned(args: &[String], stdin_is_a_pipe: bool) -> bool {
    if stdin_is_a_pipe || args.get(1).map(String::as_str) == Some("mcp") {
        return true;
    }
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let value = if a == "--idle" {
            it.next().cloned()
        } else {
            a.strip_prefix("--idle=").map(str::to_string)
        };
        if let Some(v) = value {
            return v.trim().parse::<u64>().is_ok_and(|s| s > 0);
        }
    }
    false
}

/// Whether a provenance refusal still holds `target` back at `now`: the reason when it does.
/// A refusal of another version, or one older than [`PROVENANCE_RETRY_INTERVALS`] intervals,
/// does not.
///
/// ```
/// use majordomus_cli::release::follow::{provenance_hold, FollowState, ProvenanceRefusal};
/// let state = FollowState { provenance_refused: Some(ProvenanceRefusal {
///     version: "1.3.0".into(), at_unix: 1_000, why: "gh is not signed in".into() }),
///     ..FollowState::default() };
/// assert!(provenance_hold(&state, "1.3.0", 1_100, 300).unwrap().contains("not signed in"));
/// assert!(provenance_hold(&state, "1.3.0", 1_000 + 12 * 300, 300).is_none(), "tried again");
/// assert!(provenance_hold(&state, "1.4.0", 1_100, 300).is_none(), "another version");
/// ```
pub fn provenance_hold(
    state: &FollowState,
    target: &str,
    now: u64,
    interval_seconds: u64,
) -> Option<String> {
    let r = state.provenance_refused.as_ref()?;
    let retry = interval_seconds.saturating_mul(PROVENANCE_RETRY_INTERVALS);
    let at = r.at_unix.saturating_add(retry);
    (r.version == target && now < at).then(|| {
        format!(
            "v{target} was refused {}s ago because its provenance could not be verified ({}); an \
             unattended follower installs nothing on the checksum alone, and tries again in {}s",
            now.saturating_sub(r.at_unix),
            r.why,
            at - now
        )
    })
}

/// The newest version a linked runtime announces that is newer than `running` and not yet
/// acted on: the trigger for an early round. Nothing a peer says is trusted as what to
/// install — the round reads the stable pointer itself, so a version the metadata does not
/// list changes nothing — and a version that does not parse is no trigger.
///
/// ```
/// use majordomus_cli::release::follow::announced_newer;
/// let peers = vec!["1.3.0".to_string(), "1.4.0".into(), "garbage".into()];
/// assert_eq!(announced_newer("1.3.0", &peers, &[]).as_deref(), Some("1.4.0"));
/// assert_eq!(announced_newer("1.3.0", &peers, &["1.4.0".into()]), None, "acted on once");
/// assert_eq!(announced_newer("1.4.0", &peers, &[]), None, "nothing newer");
/// ```
pub fn announced_newer(running: &str, announced: &[String], seen: &[String]) -> Option<String> {
    let running = super::version::Version::parse(running)?;
    announced
        .iter()
        .filter(|v| !seen.contains(v))
        .filter_map(|v| super::version::Version::parse(v).map(|p| (p, v)))
        .filter(|(p, _)| *p > running && !p.is_prerelease())
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, v)| v.clone())
}

/// The prefix of the link feature a runtime's card carries its follow setting in
/// (`follow:stable`, `follow:pinned`, `follow:off`): a feature string, so that a runtime
/// of a release before it reads the card as it always did (I2723, I3177).
pub const FOLLOW_FEATURE: &str = "follow:";

static ADVERTISED: std::sync::OnceLock<Follow> = std::sync::OnceLock::new();

/// Record the follow setting this process's runtime advertises on its card. The first word
/// a process says is the one it keeps: a server resolves its mode once, at start.
///
/// ```
/// use majordomus_cli::release::follow::{advertise, follow_feature, Follow};
/// advertise(Follow::Pinned);
/// advertise(Follow::Stable);
/// assert_eq!(follow_feature().as_deref(), Some("follow:pinned"));
/// ```
pub fn advertise(follow: Follow) {
    let _ = ADVERTISED.set(follow);
}

/// The feature this process's card carries, once [`advertise`] was called.
///
/// ```
/// // a process that resolved no mode advertises none
/// assert_eq!(majordomus_cli::release::follow::follow_feature(), None);
/// ```
pub fn follow_feature() -> Option<String> {
    ADVERTISED
        .get()
        .map(|f| format!("{FOLLOW_FEATURE}{}", f.as_str()))
}

/// The follow setting a card's features name, when they name one.
///
/// ```
/// use majordomus_cli::release::follow::follow_of;
/// let f = vec!["claims".to_string(), "follow:off".into()];
/// assert_eq!(follow_of(&f).as_deref(), Some("off"));
/// assert_eq!(follow_of(&["claims".to_string()]), None);
/// ```
pub fn follow_of(features: &[String]) -> Option<String> {
    features
        .iter()
        .find_map(|f| f.strip_prefix(FOLLOW_FEATURE))
        .map(str::to_string)
}

impl Follow {
    /// The word the declaration and the card spell it with.
    ///
    /// ```
    /// use majordomus_cli::release::follow::Follow;
    /// assert_eq!(Follow::Off.as_str(), "off");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Follow::Stable => "stable",
            Follow::Pinned => "pinned",
            Follow::Off => "off",
        }
    }
}

/// How many releases `running` is behind `reference`, counted in minor releases: 0 when it
/// is the same minor release or newer, the difference of the minors within one major, and
/// a major release behind counts as more than any minor difference can.
///
/// ```
/// use majordomus_cli::release::follow::releases_behind;
/// use majordomus_cli::release::version::Version;
/// let v = |s| Version::parse(s).unwrap();
/// assert_eq!(releases_behind(&v("1.4.1"), &v("1.4.2")), 0, "a patch is the same release");
/// assert_eq!(releases_behind(&v("1.3.0"), &v("1.4.0")), 1);
/// assert_eq!(releases_behind(&v("1.2.0"), &v("1.4.0")), 2);
/// assert!(releases_behind(&v("0.9.0"), &v("1.0.0")) > 1, "a major release behind");
/// assert_eq!(releases_behind(&v("1.5.0"), &v("1.4.0")), 0, "ahead is not behind");
/// ```
pub fn releases_behind(
    running: &super::version::Version,
    reference: &super::version::Version,
) -> u64 {
    if running.major < reference.major {
        return u64::MAX;
    }
    if running.major > reference.major {
        return 0;
    }
    reference.minor.saturating_sub(running.minor)
}

/// One runtime of the mesh, as the rollout check reads it.
///
/// ```
/// use majordomus_cli::release::follow::RolloutNode;
/// let n = RolloutNode { name: "hub".into(), version: Some("1.3.0".into()),
///     follow: Some("stable".into()), this_node: true };
/// assert!(n.this_node);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutNode {
    /// Its display name, or its runtime key when it has none.
    pub name: String,
    /// The version it runs, when known.
    pub version: Option<String>,
    /// Its follow setting, when known: this node's own, or what a link's card says.
    pub follow: Option<String>,
    /// Whether it is the runtime that answers.
    pub this_node: bool,
}

/// The `self-update` check of `mesh doctor` (I2721, I2723): what this node's follow setting
/// does — a pinned node and a node with follow off are left alone, and the check says so —
/// and how far the stable release has rolled out over the runtimes this one knows. It names
/// every runtime more than one release behind the stable pointer (the follower's last
/// record of it, or the newest version on the mesh when this node has none), and fails when
/// one of them follows the release, because then something keeps it from following.
///
/// ```
/// use majordomus_cli::release::follow::{doctor_check, RolloutNode};
/// let node = |name: &str, v: &str, follow: &str| RolloutNode { name: name.into(),
///     version: Some(v.into()), follow: Some(follow.into()), this_node: name == "here" };
/// let behind = doctor_check(Ok("stable"), Some("1.4.0"),
///     &[node("here", "1.4.0", "stable"), node("old", "1.2.0", "stable")]);
/// assert!(!behind.ok && behind.detail.contains("old v1.2.0 is 2 releases behind"), "{}", behind.detail);
/// let pinned = doctor_check(Ok("pinned"), Some("1.4.0"), &[node("here", "1.2.0", "pinned")]);
/// assert!(pinned.ok && pinned.detail.contains("left alone"), "{}", pinned.detail);
/// ```
pub fn doctor_check(
    own_follow: Result<&str, String>,
    stable: Option<&str>,
    nodes: &[RolloutNode],
) -> crate::mesh::doctor::DoctorCheck {
    use super::version::Version;
    let mut parts = vec![match &own_follow {
        Ok("stable") => "this node follows the stable release".to_string(),
        Ok("pinned") => {
            "this node is pinned: it checks and reports, and is left alone until a person runs \
             `majordomus self update --apply`"
                .to_string()
        }
        Ok(other) => format!("follow is {other}: this node is left alone"),
        Err(why) => format!("this node follows nothing: {why}"),
    }];
    let known: Vec<(&RolloutNode, Version)> = nodes
        .iter()
        .filter_map(|n| {
            n.version
                .as_deref()
                .and_then(Version::parse)
                .map(|v| (n, v))
        })
        .collect();
    let (reference, measured) = match stable.and_then(Version::parse) {
        Some(v) => (Some(v), "the stable pointer"),
        None => (
            known.iter().map(|(_, v)| v.clone()).max(),
            "the newest version on the mesh (no follower record of the stable pointer here)",
        ),
    };
    let mut lagging_followers = Vec::new();
    if let Some(reference) = &reference {
        let reached = known.iter().filter(|(_, v)| v >= reference).count();
        parts.push(format!(
            "v{reference} ({measured}) reached {reached} of {} known runtime(s)",
            known.len()
        ));
        for (n, v) in &known {
            let behind = releases_behind(v, reference);
            if behind <= 1 {
                continue;
            }
            let count = if behind == u64::MAX {
                "a major release".to_string()
            } else {
                format!("{behind} releases")
            };
            let left_alone = matches!(n.follow.as_deref(), Some("pinned") | Some("off"));
            parts.push(format!(
                "{} v{v} is {count} behind{}",
                n.name,
                if left_alone {
                    format!(
                        " (follow {}: left alone)",
                        n.follow.as_deref().unwrap_or("")
                    )
                } else {
                    String::new()
                }
            ));
            if !left_alone {
                lagging_followers.push(n.name.clone());
            }
        }
    }
    for n in nodes.iter().filter(|n| !n.this_node) {
        if let Some(f @ ("pinned" | "off")) = n.follow.as_deref() {
            parts.push(format!("{} is {f}: left alone", n.name));
        }
    }
    let detail = parts.join("; ");
    if lagging_followers.is_empty() {
        crate::mesh::doctor::DoctorCheck {
            check: "self-update".into(),
            ok: true,
            detail,
            impact: None,
            remediation: None,
        }
    } else {
        crate::mesh::doctor::DoctorCheck {
            check: "self-update".into(),
            ok: false,
            detail,
            impact: Some(format!(
                "{} follow(s) the release and still run(s) more than one release behind: \
                 what the newer nodes send may be answered only in part (I3177)",
                lagging_followers.join(", ")
            )),
            remediation: Some(
                "on each node named, `majordomus self update --check` says why its follower \
                 holds (its last round), and `majordomus self update --apply` upgrades it"
                    .into(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            verdict: Verdict::Upgrade,
            target: "1.3.0".into(),
            installed: Ok(()),
            dirty: Some(false),
            failed_before: false,
        }
    }

    /// The evidence I2721 names for the consent: a following node applies a newer stable
    /// release over a clean checkout, and holds it back over a dirty one, an unknown one, a
    /// version that failed here, a pinned or switched-off mode and a build in a checkout.
    #[test]
    fn node_follows_stable_pointer_test() {
        let mode = Mode::resolve(&FollowConfig::default(), None);
        assert_eq!(gate(&mode, &facts()).step, Step::Apply);

        let dirty = Facts {
            dirty: Some(true),
            ..facts()
        };
        let held = gate(&mode, &dirty);
        assert_eq!(held.step, Step::Hold);
        assert!(held.reason.contains("uncommitted"), "{}", held.reason);
        // consent, from the declaration or from the machine, applies over it
        let declared = FollowConfig {
            dirty: Dirty::Apply,
            ..FollowConfig::default()
        };
        assert_eq!(
            gate(&Mode::resolve(&declared, None), &dirty).step,
            Step::Apply
        );
        let machine = Mode::resolve(&FollowConfig::default(), Some(Override::FollowDirty));
        assert_eq!(gate(&machine, &dirty).step, Step::Apply);
        // an unknown checkout is held like a dirty one, and consent covers it too
        let unknown = Facts {
            dirty: None,
            ..facts()
        };
        assert_eq!(gate(&mode, &unknown).step, Step::Hold);
        assert_eq!(gate(&machine, &unknown).step, Step::Apply);

        for (m, why) in [
            (
                Mode::resolve(&FollowConfig::default(), Some(Override::Check)),
                "pinned",
            ),
            (
                Mode::resolve(&FollowConfig::default(), Some(Override::Off)),
                "off",
            ),
        ] {
            let g = gate(&m, &facts());
            assert_eq!(g.step, Step::Hold, "{why}");
            assert!(g.reason.contains(why), "{}", g.reason);
        }
        let built = Facts {
            installed: Err("a build in a checkout is updated by building it".into()),
            ..facts()
        };
        assert!(gate(&mode, &built).reason.contains("not an installation"));
        let failed = Facts {
            failed_before: true,
            ..facts()
        };
        assert!(gate(&mode, &failed)
            .reason
            .contains("failed to install here"));
        // nothing to apply is never an apply, whatever the consent
        for verdict in [Verdict::Current, Verdict::Refused, Verdict::Unanswered] {
            let f = Facts { verdict, ..facts() };
            assert_eq!(gate(&machine, &f).step, Step::Hold, "{verdict:?}");
        }
    }

    #[test]
    fn an_apply_lock_older_than_any_install_is_taken_over_whoever_holds_its_pid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("self-update.lock");
        // this process is alive, so a fresh lock naming it is held
        std::fs::write(&path, format!("{}\n", std::process::id())).unwrap();
        assert!(ApplyLock::take(dir.path()).is_err(), "a live, fresh holder");
        // the same pid an hour and more ago is a reused number, not a holder
        let old = std::time::SystemTime::now() - APPLY_LOCK_STALE - Duration::from_secs(60);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let taken = ApplyLock::take(dir.path()).expect("a stale lock is taken over");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            std::process::id().to_string()
        );
        drop(taken);
        assert!(!path.exists());
    }

    #[test]
    fn the_record_round_trips_and_is_replaced_whole() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_state(dir.path()).is_none());
        let s = FollowState {
            checked_at_unix: 7,
            running: "1.2.0".into(),
            stable: Some("1.3.0".into()),
            step: Step::Apply,
            reason: "every consent holds".into(),
            installed: Some("1.3.0".into()),
            handover: Some("serve ensure".into()),
            failed: vec![],
            provenance_refused: None,
            triggered_by: Some("a linked runtime runs v1.3.0".into()),
        };
        write_state(dir.path(), &s).unwrap();
        assert_eq!(read_state(dir.path()), Some(s));
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(leftovers, vec!["self-update.json".to_string()]);
    }

    /// The evidence I2721 names for announcements: a linked runtime that says it runs a
    /// newer version only starts a round early; what is applied is the stable pointer's
    /// version, so an announced version the metadata does not list changes nothing.
    #[test]
    fn peer_announcement_not_trusted_test() {
        let announced = vec!["9.9.9".to_string()];
        let trigger = announced_newer("1.3.0", &announced, &[]);
        assert_eq!(
            trigger.as_deref(),
            Some("9.9.9"),
            "a newer runtime starts a round"
        );
        // the round's facts come from the stable pointer: it names 1.3.0, the running
        // version, so the verdict is current and nothing is applied, whatever was announced
        let mode = Mode::resolve(&FollowConfig::default(), None);
        let round = Facts {
            verdict: Verdict::Current,
            target: "1.3.0".into(),
            ..facts()
        };
        assert_eq!(gate(&mode, &round).step, Step::Hold);
        // a trigger is acted on once, and a pre-release or a garbled version is none
        assert_eq!(announced_newer("1.3.0", &announced, &announced), None);
        let odd = vec!["2.0.0-alpha.1".to_string(), "v-x".into()];
        assert_eq!(announced_newer("1.3.0", &odd, &[]), None);
        assert_eq!(announced_newer("not a version", &announced, &[]), None);
    }

    #[test]
    fn a_provenance_refusal_holds_its_version_for_twelve_intervals() {
        let mut state = FollowState::default();
        assert!(
            provenance_hold(&state, "1.3.0", 10, 300).is_none(),
            "no refusal"
        );
        state.provenance_refused = Some(ProvenanceRefusal {
            version: "1.3.0".into(),
            at_unix: 100,
            why: "the GitHub CLI is not signed in".into(),
        });
        let held = provenance_hold(&state, "1.3.0", 400, 300).unwrap();
        assert!(
            held.contains("checksum alone") && held.contains("300s ago"),
            "{held}"
        );
        assert!(provenance_hold(&state, "1.3.0", 100 + 12 * 300 - 1, 300).is_some());
        assert!(provenance_hold(&state, "1.3.0", 100 + 12 * 300, 300).is_none());
    }

    #[test]
    fn the_doctor_names_every_runtime_behind_and_every_one_left_alone() {
        let node = |name: &str, v: Option<&str>, follow: Option<&str>, here: bool| RolloutNode {
            name: name.into(),
            version: v.map(str::to_string),
            follow: follow.map(str::to_string),
            this_node: here,
        };
        let nodes = [
            node("here", Some("1.4.0"), Some("stable"), true),
            node("major", Some("0.9.0"), None, false),
            node("frozen", Some("1.1.0"), Some("off"), false),
            node("pinned", Some("1.4.0"), Some("pinned"), false),
            node("unknown", None, None, false),
        ];
        let c = doctor_check(Ok("stable"), Some("1.4.0"), &nodes);
        assert!(
            !c.ok,
            "a runtime of unknown follow a major release behind fails"
        );
        for want in [
            "this node follows the stable release",
            "v1.4.0 (the stable pointer) reached 2 of 4 known runtime(s)",
            "major v0.9.0 is a major release behind",
            "frozen v1.1.0 is 3 releases behind (follow off: left alone)",
            "frozen is off: left alone",
            "pinned is pinned: left alone",
        ] {
            assert!(c.detail.contains(want), "{want}: {}", c.detail);
        }
        assert!(c.impact.as_deref().unwrap().starts_with("major follow"));
        assert!(c
            .remediation
            .as_deref()
            .unwrap()
            .contains("self update --check"));
        // without a record of the stable pointer, the newest version on the mesh is the bar
        let c = doctor_check(Ok("off"), None, &nodes[..1]);
        assert!(c.ok);
        assert!(
            c.detail.contains("follow is off: this node is left alone"),
            "{}",
            c.detail
        );
        assert!(
            c.detail.contains("the newest version on the mesh"),
            "{}",
            c.detail
        );
        let c = doctor_check(Err("the mesh declaration is disabled".into()), None, &[]);
        assert!(
            c.ok && c
                .detail
                .contains("follows nothing: the mesh declaration is disabled")
        );
        // a pinned node is left alone until a person applies, and says how
        let c = doctor_check(Ok("pinned"), Some("1.4.0"), &nodes[..1]);
        assert!(
            c.ok && c.detail.contains("this node is pinned"),
            "{}",
            c.detail
        );
        assert!(c.detail.contains("self update --apply"), "{}", c.detail);
    }

    /// The declaration's section: an absent interval is the default, one below the minimum
    /// is refused, and every spelling of a machine's override is read and nothing else.
    #[test]
    fn the_declaration_and_the_override_are_read_as_written() {
        let read: FollowConfig = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(read, FollowConfig::default());
        assert_eq!(read.check_interval_seconds, DEFAULT_CHECK_INTERVAL);
        let hasty = FollowConfig {
            check_interval_seconds: MIN_CHECK_INTERVAL - 1,
            ..FollowConfig::default()
        };
        let why = hasty.validate().unwrap_err();
        assert!(why.contains("below the minimum of 60"), "{why}");
        for (word, said) in [
            ("off", Override::Off),
            (" check ", Override::Check),
            ("follow", Override::Follow),
            ("follow-dirty", Override::FollowDirty),
        ] {
            assert_eq!(Override::parse(word), Some(said), "{word}");
        }
        assert_eq!(Override::parse("on"), None);
        assert_eq!(Follow::Stable.as_str(), "stable");
        assert_eq!(Follow::Pinned.as_str(), "pinned");
        assert_eq!(Follow::Off.as_str(), "off");
    }

    /// One applier per installation: a prefix that is not there cannot hold the lock, and a
    /// lock path that cannot be removed is reported after the second try, not looped on.
    #[test]
    fn an_apply_lock_that_cannot_be_taken_says_where() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("no-such-prefix");
        let why = ApplyLock::take(&missing).err().unwrap();
        let lock = missing.join("self-update.lock").display().to_string();
        assert!(why.starts_with(&lock), "{why}");
        // a directory where the lock file belongs: it exists, names no process, and cannot be
        // removed as a file, so both tries meet it
        std::fs::create_dir(dir.path().join("self-update.lock")).unwrap();
        let why = ApplyLock::take(dir.path()).err().unwrap();
        assert!(why.ends_with("could not be taken"), "{why}");
    }

    /// Who owns a server: an MCP session, a pipe, or a positive idle bound; a server with no
    /// bound, or an idle bound of zero or nonsense, runs until it is stopped.
    #[test]
    fn a_server_is_client_owned_by_a_pipe_an_mcp_session_or_an_idle_bound() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(client_owned(&args(&["majordomus-cli", "serve"]), true));
        assert!(client_owned(&args(&["majordomus-cli", "mcp"]), false));
        assert!(client_owned(
            &args(&["majordomus-cli", "serve", "--idle", "1800"]),
            false
        ));
        assert!(client_owned(
            &args(&["majordomus-cli", "serve", "--idle=60"]),
            false
        ));
        assert!(!client_owned(
            &args(&["majordomus-cli", "serve", "--idle", "0"]),
            false
        ));
        assert!(!client_owned(
            &args(&["majordomus-cli", "serve", "--idle", "soon"]),
            false
        ));
        assert!(!client_owned(
            &args(&["majordomus-cli", "serve", "--idle"]),
            false
        ));
        assert!(!client_owned(&args(&["majordomus-cli", "serve"]), false));
        assert!(!client_owned(&[], false));
    }

    /// The newest of several announced versions is the trigger, and a node a major release
    /// ahead of the reference is not behind it.
    #[test]
    fn the_newest_announcement_triggers_and_ahead_is_never_behind() {
        let peers = vec!["1.4.0".to_string(), "1.6.0".into(), "1.5.0".into()];
        assert_eq!(
            announced_newer("1.3.0", &peers, &[]).as_deref(),
            Some("1.6.0")
        );
        let v = |s| super::super::version::Version::parse(s).unwrap();
        assert_eq!(releases_behind(&v("2.0.0"), &v("1.4.0")), 0);
        assert_eq!(releases_behind(&v("1.0.0"), &v("2.0.0")), u64::MAX);
    }
}
