//! The `self` module: an installation keeps itself at the published stable release, through
//! the one installer (ADR 0161, I2720).
//!
//! One operation, `self.update`, a command of the trusted command line only: `--check` reads
//! the published metadata and judges it against the running version, writing nothing;
//! `--apply` re-runs the published `install.sh` with the target's tag and this installation's
//! own prefix and launcher directory, then reads the installed version back from the launcher.
//! It reaches the network and, applied, replaces the executable that answers, so no browser
//! or MCP client is handed it. The decision and the installation's places are
//! [`crate::release::self_update`]; the download, verification and swap are the installer's,
//! and exist nowhere else.
//!
//! ```
//! use majordomus_cli::capability::builtin::self_update;
//! use majordomus_cli::capability::model::CapabilityKind;
//! let m = self_update::module();
//! let update = &m.capabilities[0].capability;
//! assert_eq!(update.id.as_str(), "self.update");
//! assert_eq!(update.kind, CapabilityKind::Command);
//! assert!(update.exposure.http.is_none() && update.exposure.mcp.is_none(), "the command line only");
//! assert_eq!(update.exposure.cli.as_ref().unwrap().path, vec!["self", "update"]);
//! ```

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{
    BenchmarkPolicy, CapabilityKind, CliExposure, Exposure, Stability, WaiverReason,
};
use crate::capability::module::ModuleDescriptor;
use crate::capability::CachePolicy;
use crate::release::follow::{self, Facts, Follow, FollowState, Mode, Override, Step};
use crate::release::self_update::{self, Applied, Decision, Installation, Verdict};
use crate::release::version::Version;
use crate::served::{Curl, Fetch, Fetched};
use crate::{capability, module};

/// The input of `self.update`: report (the default), or apply; the stable release unless a
/// version is named.
///
/// ```
/// use majordomus_cli::capability::builtin::self_update::UpdateInput;
/// let input: UpdateInput = serde_json::from_str(r#"{"apply":true,"version":"v1.0.0"}"#).unwrap();
/// assert!(input.apply && input.version.as_deref() == Some("v1.0.0"));
/// assert!(serde_json::from_str::<UpdateInput>(r#"{"prefix":"/tmp"}"#).is_err(),
///     "the places are the installation's own, never given");
/// ```
#[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    /// Install the target. Without it the command reports and writes nothing.
    #[serde(default)]
    pub apply: bool,
    /// The release to move to (`v1.0.0` or `1.0.0`); the stable pointer when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The release base to read the metadata and the installer from; when absent,
    /// `MAJORDOMUS_RELEASE_BASE_URL`, else the installer base of share/distribution.yaml.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// The bound on each metadata read, in seconds; twenty when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_seconds: Option<u64>,
    /// Install only an archive whose provenance the installer verified: it runs with
    /// `MAJORDOMUS_REQUIRE_PROVENANCE=1` whatever the environment says. Every unattended
    /// caller (the follower, a hub's service) sets it (I4728).
    #[serde(default)]
    pub require_provenance: bool,
}

impl BenchmarkCases for UpdateInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        // nothing: the capability is waived because it reads the published metadata over
        // the network; timing it in a loop would measure a CDN, not this executable
        Vec::new()
    }
}

/// What `self.update` found and did: the running and the stable version, where the metadata
/// was read, the decision, whether `--apply` would install anything, the installation this
/// executable belongs to (or why it is none), the installer run under `--apply`, and the
/// exit status the command line reports.
///
/// ```
/// use majordomus_cli::capability::builtin::self_update::UpdateReport;
/// let r: UpdateReport = serde_json::from_str(r#"{
///   "running":"0.9.0","stable":"1.0.0","target":"1.0.0",
///   "metadata_url":"https://majordomus.dev/releases/latest.json",
///   "decision":{"verdict":"upgrade","reason":"v1.0.0 is newer"},
///   "applies":true,"exit_code":0}"#).unwrap();
/// assert!(r.applies && r.applied.is_none(), "a check applies nothing");
/// assert_eq!(r.exit_code, 0);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct UpdateReport {
    /// The version this installation runs: its tree's `share/version.txt`, or the version
    /// this executable was built as when it is not an installed release.
    pub running: String,
    /// The version the stable pointer (`releases/latest.json`) names, when it was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable: Option<String>,
    /// The version asked about: the one named, or the stable one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Where the metadata was read.
    pub metadata_url: String,
    /// The judgement: upgrade, current or refused, with its reason.
    pub decision: Decision,
    /// Whether `--apply` would install something.
    pub applies: bool,
    /// The installation this executable belongs to, when it is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installation: Option<Installation>,
    /// Why this executable is not an installation `--apply` can update, when it is not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_installed: Option<String>,
    /// What running the installer came to, under `--apply`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied: Option<Applied>,
    /// What became of the macOS application firewall's admission after `--apply` installed
    /// a new release: it admits an executable by its path, and every release has its own,
    /// so the new one is re-admitted when this process may, and the commands a person runs
    /// are named when it may not (I5026).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firewall: Option<crate::mesh::firewall::Readmission>,
    /// The follower of this repository's servers: the mode the declaration and this
    /// machine give it, and what it last did on this installation (ADR 0235).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follower: Option<FollowerView>,
    /// The exit status the command line reports: 0 nothing to do, an upgrade reported or
    /// installed and read back; 10 refused, or an installer that failed; 12 not answered
    /// (the metadata could not be read, or this is no installation to apply to).
    pub exit_code: i32,
}

/// The follower as `self update --check` reports it.
///
/// ```
/// use majordomus_cli::capability::builtin::self_update::FollowerView;
/// let v: FollowerView = serde_json::from_str(r#"{"enabled":false,
///   "why_not":"the mesh declaration is absent or disabled"}"#).unwrap();
/// assert!(!v.enabled && v.mode.is_none() && v.last.is_none());
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FollowerView {
    /// Whether a server of this checkout runs the follower.
    pub enabled: bool,
    /// Why it does not, when it does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_not: Option<String>,
    /// The effective mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    /// What it last did on this installation, from `<prefix>/self-update.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<FollowState>,
}

/// The follower's mode for the repository `ctx` serves: on only when its mesh declaration
/// is enabled and `follow` is not `off` once this machine's override is applied.
pub(crate) fn follower_mode(ctx: &Context) -> Result<Mode, String> {
    let resolved = crate::capability::builtin::mesh::resolved_declaration(ctx);
    let config = match resolved.declaration {
        None => return Err("the repository declares no mesh, so no node of it is enrolled".into()),
        Some(Err(e)) => return Err(format!("the mesh declaration does not parse: {e}")),
        Some(Ok(c)) if !c.enabled => return Err("the mesh declaration is disabled".into()),
        Some(Ok(c)) => c,
    };
    let mode = Mode::resolve(&config.self_update, Override::from_env());
    if mode.follow == Follow::Off {
        return Err(format!("follow is off ({})", mode.source));
    }
    Ok(mode)
}

fn follower_view(ctx: &Context, at: Option<&Installation>) -> FollowerView {
    let last = at.and_then(|a| follow::read_state(&a.prefix));
    match follower_mode(ctx) {
        Ok(mode) => FollowerView {
            enabled: true,
            why_not: None,
            mode: Some(mode),
            last,
        },
        Err(why) => FollowerView {
            enabled: false,
            why_not: Some(why),
            mode: None,
            last,
        },
    }
}

/// Start the follower of a server once per process: a thread that runs [`follow_round`]
/// after a short first wait and then every interval, jittered. It ends by itself when this
/// executable is no installation, because a build in a checkout never becomes one.
pub(crate) fn start_follower(ctx: std::sync::Arc<Context>, root: std::path::PathBuf) {
    static STARTED: std::sync::Once = std::sync::Once::new();
    let mode = match follower_mode(&ctx) {
        Ok(mode) => mode,
        Err(why) => {
            follow::advertise(Follow::Off);
            tracing::info!("self-update follower not started: {why}");
            return;
        }
    };
    follow::advertise(mode.follow);
    // once per process, whatever activates the mesh again
    STARTED.call_once(|| {
        let owned = follow::client_owned(
            &std::env::args().collect::<Vec<_>>(),
            crate::http::server::stdin_is_a_pipe(),
        );
        let _ = std::thread::Builder::new()
            .name("majordomus-self-update".into())
            .spawn(move || follow_loop(&ctx, &mode, &root, owned));
    });
}

/// The follower's thread: a first round shortly after the server starts, then one every
/// interval, jittered, or sooner when a linked runtime runs a newer version. It ends when
/// this executable is no installation, because a build in a checkout never becomes one.
fn follow_loop(ctx: &Context, mode: &Mode, root: &std::path::Path, owned: bool) {
    let seed = u64::from(std::process::id())
        ^ std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u64)
            .unwrap_or_default();
    tracing::info!(
        follow = ?mode.follow,
        interval_seconds = mode.interval_seconds,
        "self-update follower started ({})",
        mode.source
    );
    // the first round waits a little, so a server's start is never also a download
    std::thread::sleep(follow::jittered(mode.interval_seconds.min(30), seed));
    follow_rounds(
        ctx,
        follow::jittered(mode.interval_seconds, seed),
        &mut |trigger| follow_round(ctx, mode, root, owned, trigger),
    );
    tracing::info!("self-update follower ends: this executable is no installation");
}

/// The follower's rounds after its first wait: `round` until it returns nothing, waiting
/// `wait` (or less, see [`wait_for_round`]) between two of them.
///
/// A function of its own, not the tail of [`follow_loop`], for the coverage measurement: a
/// server that exits within its first wait has entered `follow_loop` and never reached a round,
/// and with the loop in `follow_loop` the loop body's count (rounds less entries) came out
/// negative over the merged profiles and saturated (28c, run 46660155768: 26 entries, 13 rounds).
/// Here the entries are the rounds' own, so every count stays consistent.
fn follow_rounds(
    ctx: &Context,
    wait: std::time::Duration,
    round: &mut dyn FnMut(Option<String>) -> Option<FollowState>,
) {
    let mut trigger = None;
    let mut seen: Vec<String> = Vec::new();
    while let Some(state) = round(trigger.take()) {
        tracing::info!(step = ?state.step, "self-update: {}", state.reason);
        trigger = wait_for_round(ctx, &state.running, wait, &mut seen);
    }
}

/// One round of the follower: check, gate, and when every consent holds apply through
/// `self.update` and hand the server over. Returns the record written, or `None` when this
/// executable is no installation (and nothing is written).
pub(crate) fn follow_round(
    ctx: &Context,
    mode: &Mode,
    root: &std::path::Path,
    client_owned: bool,
    trigger: Option<String>,
) -> Option<FollowState> {
    let round = Round {
        mode,
        root,
        client_owned,
        dirty: follow::checkout_dirty(root),
        trigger,
        now: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default(),
    };
    round.run(&|input| report_of(ctx.execute_observed("self.update", input)))
}

/// What `self.update` answered, as its report; nothing when it refused or answered another
/// shape.
fn report_of(answer: Result<serde_json::Value, CapabilityError>) -> Option<UpdateReport> {
    match answer {
        Ok(v) => serde_json::from_value(v).ok(),
        Err(_) => None,
    }
}

/// What one round is given: the mode, the checkout it serves and whether a client owns its
/// server, the checkout's state, what started it early, and the clock. [`Round::run`] is the
/// round itself, with `self.update` passed in, so that every branch of it runs in a unit
/// test against a scripted `self.update`.
struct Round<'a> {
    mode: &'a Mode,
    root: &'a std::path::Path,
    client_owned: bool,
    dirty: Option<bool>,
    trigger: Option<String>,
    now: u64,
}

impl Round<'_> {
    fn run(
        self,
        update: &dyn Fn(serde_json::Value) -> Option<UpdateReport>,
    ) -> Option<FollowState> {
        let mode = self.mode;
        let (root, owned) = (self.root, self.client_owned);
        let report = update(serde_json::json!({}))?;
        let at = report.installation.clone()?;
        let mut state = follow::read_state(&at.prefix).unwrap_or_default();
        let target = report.stable.clone().unwrap_or_default();
        let facts = Facts {
            verdict: report.decision.verdict,
            target: target.clone(),
            installed: Ok(()),
            dirty: self.dirty,
            failed_before: state.failed.contains(&target),
        };
        let mut gated = follow::gate(mode, &facts);
        state.checked_at_unix = self.now;
        if gated.step == Step::Apply {
            if let Some(why) = follow::provenance_hold(
                &state,
                &target,
                state.checked_at_unix,
                mode.interval_seconds,
            ) {
                gated = follow::Gated {
                    step: Step::Hold,
                    reason: why,
                };
            }
        }
        state.triggered_by = self.trigger.map(|v| format!("a linked runtime runs v{v}"));
        state.running = report.running.clone();
        state.stable = report.stable.clone();
        state.step = gated.step;
        state.reason = gated.reason;
        state.installed = None;
        state.handover = None;
        // already installed by an earlier round, and this process is the old server still: what
        // is owed is the hand-over, not a second install
        let launched = self_update::read_back(&at.install_dir.join("majordomus"));
        if gated.step == Step::Apply && launched.as_deref() == Some(target.as_str()) {
            state.step = Step::Hold;
            state.reason = format!(
                "v{target} is installed and this server still runs v{}; handing it over",
                report.running
            );
            state.installed = Some(target.clone());
            state.handover = Some(hand_over(&at, root, owned));
        } else if gated.step == Step::Apply {
            // unattended: provenance is required, whatever the environment says (I4728); the
            // apply takes the installation's lock itself, so every applier is one at a time
            let applied = update(serde_json::json!({ "apply": true, "require_provenance": true }));
            let ran = applied.as_ref().and_then(|r| r.applied.clone());
            let read_back = ran
                .as_ref()
                .filter(|_| applied.as_ref().is_some_and(|r| r.exit_code == 0))
                .and_then(|a| a.installed.clone());
            match (read_back, ran) {
                (Some(v), ran) if v == target => {
                    state.reason = format!(
                        "v{v} installed through install.sh and read back ({})",
                        ran.and_then(|a| a.verified)
                            .unwrap_or_else(|| "verified provenance".into())
                    );
                    // an admission the update could not carry over is said where the round
                    // is read, with the commands that restore it (I5026)
                    if let Some(f) = applied.as_ref().and_then(|r| r.firewall.as_ref()) {
                        if f.state == crate::mesh::firewall::ReadmissionState::NeedsPerson {
                            state.reason.push_str(&format!("; firewall: {}", f.detail));
                        }
                    }
                    state.installed = Some(v);
                    state.provenance_refused = None;
                    state.handover = Some(hand_over(&at, root, owned));
                }
                (_, Some(a)) if a.provenance_refused => {
                    let why = a.output.join(" / ");
                    state.step = Step::Hold;
                    state.reason = format!(
                        "v{target} was not installed: its provenance could not be verified, and an \
                         unattended follower installs nothing on the checksum alone (I4728); it is \
                         tried again after {} intervals: {why}",
                        follow::PROVENANCE_RETRY_INTERVALS
                    );
                    state.provenance_refused = Some(follow::ProvenanceRefusal {
                        version: target.clone(),
                        at_unix: state.checked_at_unix,
                        why,
                    });
                }
                (_, Some(a)) => {
                    state.step = Step::Hold;
                    state.reason = format!(
                        "v{target} did not install, and is not retried here until a newer release \
                         is published: {}",
                        a.output.join(" / ")
                    );
                    // the gate holds a version that failed here before, so it is not listed yet
                    state.failed.push(target.clone());
                }
                // the installer never ran: another applier holds the installation, or the
                // installer could not be read; nothing failed, and the next round asks again
                (_, None) => {
                    state.step = Step::Hold;
                    state.reason = format!(
                        "v{target} was not applied this round: {}",
                        applied
                            .map(|r| r.decision.reason)
                            .unwrap_or_else(|| "the update did not run".into())
                    );
                }
            }
        }
        if let Err(e) = follow::write_state(&at.prefix, &state) {
            tracing::warn!("the self-update record could not be written: {e}");
        }
        Some(state)
    }
}

/// Wait out `wait`, or less when a linked runtime announces a version newer than `running`
/// that no round acted on yet: then that version is returned as the round's trigger. The
/// round still reads the stable pointer itself; the announcement only shortens the wait.
fn wait_for_round(
    ctx: &Context,
    running: &str,
    wait: std::time::Duration,
    seen: &mut Vec<String>,
) -> Option<String> {
    let tick = std::time::Duration::from_secs(5).min(wait);
    let until = std::time::Instant::now() + wait;
    while std::time::Instant::now() < until {
        std::thread::sleep(tick);
        let announced = linked_versions(ctx);
        if let Some(v) = follow::announced_newer(running, &announced, seen) {
            tracing::info!(
                "self-update: a linked runtime runs v{v}; checking the stable pointer now"
            );
            seen.push(v.clone());
            return Some(v);
        }
    }
    None
}

/// The versions the linked runtimes' cards name.
fn linked_versions(ctx: &Context) -> Vec<String> {
    ctx.mesh
        .cooperation()
        .map(|c| c.peers().into_iter().map(|p| p.version).collect())
        .unwrap_or_default()
}

/// The `self-update` check of `mesh doctor` (I2721, I2723), from what this process knows
/// without the network: the follow setting the declaration and this machine give, the
/// stable version the follower last read (`<prefix>/self-update.json`), and the version and
/// follow setting of every linked runtime from its card. The judgement is
/// [`follow::doctor_check`].
pub(crate) fn rollout_check(ctx: &Context) -> crate::mesh::doctor::DoctorCheck {
    let exe = std::env::current_exe().ok();
    let launcher = std::env::var_os("MAJORDOMUS_LAUNCHER").map(std::path::PathBuf::from);
    rollout_check_at(ctx, exe.as_deref(), launcher.as_deref())
}

/// [`rollout_check`] for the executable `exe` and the launcher it answers through.
fn rollout_check_at(
    ctx: &Context,
    exe: Option<&std::path::Path>,
    launcher: Option<&std::path::Path>,
) -> crate::mesh::doctor::DoctorCheck {
    let resolved = crate::capability::builtin::mesh::resolved_declaration(ctx);
    let own_follow = match resolved.declaration {
        None => Err("the repository declares no mesh".to_string()),
        Some(Err(e)) => Err(format!("the mesh declaration does not parse: {e}")),
        Some(Ok(c)) if !c.enabled => Err("the mesh declaration is disabled".to_string()),
        Some(Ok(c)) => Ok(Mode::resolve(&c.self_update, Override::from_env()).follow),
    };
    let at = exe.and_then(|e| Installation::locate(e, launcher).ok());
    let stable = at
        .as_ref()
        .and_then(|a| follow::read_state(&a.prefix))
        .and_then(|s| s.stable);
    let mut nodes = vec![follow::RolloutNode {
        name: "this runtime".into(),
        version: Some(
            at.as_ref()
                .map_or_else(|| crate::VERSION.to_string(), |a| a.version.clone()),
        ),
        follow: own_follow.as_ref().ok().map(|f| f.as_str().to_string()),
        this_node: true,
    }];
    if let Some(c) = ctx.mesh.cooperation() {
        nodes.extend(c.peers().into_iter().map(|p| follow::RolloutNode {
            name: shown_name(&p.name, &p.runtime),
            version: Some(p.version.clone()).filter(|v| !v.is_empty()),
            follow: follow::follow_of(&p.features),
            this_node: false,
        }));
    }
    follow::doctor_check(
        own_follow
            .as_ref()
            .map(|f| f.as_str())
            .map_err(String::clone),
        stable.as_deref(),
        &nodes,
    )
}

/// The name a runtime is shown by: its display name, or its runtime key when it has none.
fn shown_name(name: &str, runtime: &str) -> String {
    if name.is_empty() { runtime } else { name }.to_string()
}

/// Hand the running server over to the version just installed, by the mechanism that
/// already exists for it (I2127, I2163): the new launcher's `serve ensure` finds this
/// server older, starts its own and takes the lease; this one then retires from the mesh,
/// hands its sessions on and ends when the last has left. The journal, and with it every
/// claim, session and handover, is the checkout's and survives the change of process. A
/// server that runs until it is stopped is left to its service manager or operator (I2722).
fn hand_over(at: &Installation, root: &std::path::Path, client_owned: bool) -> String {
    if !client_owned {
        return "installed beside the running server, which runs until it is stopped: its \
                service manager or operator restarts it onto the new launcher (I2722)"
            .into();
    }
    let launcher = at.install_dir.join("majordomus");
    let run = std::process::Command::new(&launcher)
        .args(["serve", "ensure"])
        .current_dir(root)
        .env_remove("MAJORDOMUS_SHARE")
        .env_remove("MAJORDOMUS_BIN")
        .env_remove("MAJORDOMUS_LAUNCHER")
        .stdin(std::process::Stdio::null())
        .output();
    match run {
        Ok(o) if o.status.success() => format!(
            "{} serve ensure: {}",
            launcher.display(),
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .last()
                .unwrap_or("ready")
        ),
        Ok(o) => format!(
            "{} serve ensure exited {:?}; the next client of the new version replaces this \
             server instead",
            launcher.display(),
            o.status.code()
        ),
        Err(e) => format!("{} could not be run: {e}", launcher.display()),
    }
}

/// The `self` module's declaration: its one capability, `self.update`, exposed on the command
/// line as `majordomus self update` and on no other surface.
///
/// ```
/// let m = majordomus_cli::capability::builtin::self_update::module();
/// assert_eq!(m.id.as_str(), "self");
/// assert_eq!(m.capabilities.len(), 1);
/// ```
pub fn module() -> ModuleDescriptor {
    module! {
        id: "self",
        title: "Self-update",
        description: "An installation keeps itself at the published stable release through the one installer: the running version against the version the published metadata names, forward only and stable only, and an apply that re-runs install.sh with the installation's own prefix rather than a second implementation of download, verification and swap (ADR 0161).",
        stability: Stability::BehaviorallyVerified,
        capabilities: [
            capability! {
                id: "self.update",
                kind: CapabilityKind::Command,
                title: "Report or apply an upgrade to the stable release",
                description: "Reads the release metadata the installation's share/distribution.yaml names (releases/latest.json, or releases/<tag>.json for a named version; MAJORDOMUS_RELEASE_BASE_URL overrides the base as it does for install.sh) and judges it against the running version: an upgrade applies only to a newer, stable, listed release; a downgrade, a pre-release and an unlisted version are refused with the reason. Without --apply it writes nothing. With --apply it fetches install.sh from the same base and runs it with --version <tag>, --prefix and --install-dir of this installation, then reads the installed version back from the launcher. Exit 0 nothing to do or done, 10 refused or the installer failed, 12 not answered.",
                input: UpdateInput,
                output: UpdateReport,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: None,
                    http: None,
                    cli: Some(CliExposure { path: vec!["self".into(), "update".into()] }),
                },
                tags: ["distribution", "release", "install"],
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::ExternalDependency },
                handler: update,
            },
        ],
    }
}

/// The release base: the operator's override, as install.sh reads it, else the model's.
fn release_base(declared: &str) -> String {
    release_base_from(std::env::var("MAJORDOMUS_RELEASE_BASE_URL").ok(), declared)
}

/// [`release_base`], given the override the environment holds.
fn release_base_from(overridden: Option<String>, declared: &str) -> String {
    overridden
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| declared.to_string())
        .trim_end_matches('/')
        .to_string()
}

/// A base the metadata may be read from: https, or plain http only when the operator said so
/// with the installer's own switch (`MAJORDOMUS_INSECURE_BASE_URL=1`, meant for tests).
fn admit_base(base: &str, insecure: bool) -> Result<(), String> {
    crate::served::check_base(base)?;
    if base.starts_with("http://") && !insecure {
        return Err(format!(
            "{base} is plain http; set MAJORDOMUS_INSECURE_BASE_URL=1 as well if this is deliberate"
        ));
    }
    Ok(())
}

fn tag_of(word: &str) -> String {
    let w = word.trim();
    if w.starts_with('v') {
        w.to_string()
    } else {
        format!("v{w}")
    }
}

/// Where `self.update` runs: the executable and the launcher it answers through, whether
/// plain http was admitted, and the directory the installer is staged in. The process's own
/// in [`update`]; a test's own in the tests, so that every branch runs against a laid-out
/// installation without touching this process's environment.
struct Here<'a> {
    exe: Option<&'a std::path::Path>,
    launcher: Option<&'a std::path::Path>,
    insecure: bool,
    staging: std::path::PathBuf,
}

/// Write the installer into `dir`, a directory of this run's own, as `name`.
fn stage(dir: &std::path::Path, name: &str, body: &[u8]) -> std::io::Result<std::path::PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(name);
    std::fs::write(&path, body)?;
    Ok(path)
}

fn update(ctx: &Context, input: UpdateInput) -> Result<UpdateReport, CapabilityError> {
    let exe = std::env::current_exe().ok();
    let launcher = std::env::var_os("MAJORDOMUS_LAUNCHER").map(std::path::PathBuf::from);
    let here = Here {
        exe: exe.as_deref(),
        launcher: launcher.as_deref(),
        insecure: std::env::var("MAJORDOMUS_INSECURE_BASE_URL").as_deref() == Ok("1"),
        staging: std::env::temp_dir()
            .join(format!("majordomus-self-update.{}", std::process::id())),
    };
    update_at(ctx, input, &here)
}

fn update_at(
    ctx: &Context,
    input: UpdateInput,
    here: &Here<'_>,
) -> Result<UpdateReport, CapabilityError> {
    let model = ctx.index.distribution.as_ref().ok_or_else(|| {
        CapabilityError::NotFound(
            "this installation carries no share/distribution.yaml, so it names no release metadata"
                .into(),
        )
    })?;
    let base = match input.base_url.as_deref() {
        Some(b) => b.trim_end_matches('/').to_string(),
        None => release_base(&model.installer.base_url),
    };
    admit_base(&base, here.insecure).map_err(CapabilityError::InvalidInput)?;

    let located = here
        .exe
        .ok_or_else(|| "the path of this executable could not be read".to_string())
        .and_then(|e| Installation::locate(e, here.launcher));
    let running = match &located {
        Ok(at) => at.version.clone(),
        Err(_) => env!("CARGO_PKG_VERSION").to_string(),
    };
    let running_v = Version::parse(&running).ok_or_else(|| {
        CapabilityError::Internal(format!("the running version {running:?} is not a version"))
    })?;

    let fetch = Curl {
        max_seconds: input.timeout_seconds.unwrap_or(20),
    };
    let read = |url: &str| -> Result<Option<(String, String)>, String> {
        match fetch.fetch(url) {
            Fetched::Body(b) => {
                let v: serde_json::Value = serde_json::from_slice(&b)
                    .map_err(|e| format!("{url} is not release metadata: {e}"))?;
                let version = v["version"].as_str().unwrap_or_default().to_string();
                let tag = v["tag"].as_str().unwrap_or_default().to_string();
                if Version::parse(&version).is_none() || tag != format!("v{version}") {
                    return Err(format!(
                        "{url} names no usable version (version {version:?}, tag {tag:?})"
                    ));
                }
                Ok(Some((version, tag)))
            }
            // curl -f exits 22 on an HTTP error status: the project's answer that nothing is
            // published there, which is the unlisted refusal and not a failure to reach it
            Fetched::Unreachable(why) if why.contains("exited 22") => Ok(None),
            Fetched::Unreachable(why) => Err(why),
        }
    };

    let latest_url = format!("{base}/releases/latest.json");
    let unanswered = |metadata_url: String, reason: String| UpdateReport {
        running: running.clone(),
        stable: None,
        target: None,
        metadata_url,
        decision: Decision {
            verdict: Verdict::Unanswered,
            refusal: None,
            reason,
        },
        applies: false,
        installation: located.clone().ok(),
        not_installed: located.clone().err(),
        applied: None,
        firewall: None,
        follower: None,
        exit_code: 12,
    };
    let stable = match read(&latest_url) {
        Ok(found) => found.map(|(v, _)| v),
        Err(why) => {
            return Ok(unanswered(
                latest_url,
                format!("the stable pointer could not be read: {why}"),
            ))
        }
    };
    let (metadata_url, target) = match input.version.as_deref() {
        None => (latest_url.clone(), stable.clone()),
        Some(word) => {
            let url = format!("{base}/releases/{}.json", tag_of(word));
            match read(&url) {
                Ok(found) => (url, found.map(|(v, _)| v)),
                Err(why) => {
                    return Ok(unanswered(
                        url,
                        format!("the release metadata could not be read: {why}"),
                    ))
                }
            }
        }
    };
    let target_v = target.as_deref().and_then(Version::parse);
    let asked = input.version.as_deref().map(tag_of);
    let decision = self_update::decide(&running_v, target_v.as_ref(), asked.as_deref());
    let applies = decision.verdict == Verdict::Upgrade;

    let mut report = UpdateReport {
        running: running.clone(),
        stable,
        target: target.clone(),
        metadata_url,
        exit_code: match decision.verdict {
            Verdict::Refused => 10,
            _ => 0,
        },
        decision,
        applies,
        installation: located.clone().ok(),
        not_installed: located.clone().err(),
        applied: None,
        firewall: None,
        follower: (!input.apply).then(|| follower_view(ctx, located.as_ref().ok())),
    };
    if !input.apply || !applies {
        return Ok(report);
    }
    let Ok(at) = located else {
        report.exit_code = 12;
        return Ok(report);
    };
    // one applier per installation, whoever runs it: a person, the follower of a server, or
    // a hub's update service; a live holder is not waited on, and nothing is run
    let _lock = match follow::ApplyLock::take(&at.prefix) {
        Ok(lock) => lock,
        Err(why) => {
            report.exit_code = 12;
            report.decision.verdict = Verdict::Unanswered;
            report.decision.reason = format!("an update is being applied here already: {why}");
            return Ok(report);
        }
    };
    let tag = format!("v{}", target.unwrap_or_default());
    let installer_url = format!("{base}/{}", model.installer.script);
    let script = match fetch.fetch(&installer_url) {
        Fetched::Body(b) => b,
        Fetched::Unreachable(why) => {
            report.exit_code = 12;
            report.decision.verdict = Verdict::Unanswered;
            report.decision.reason = format!("the installer could not be read: {why}");
            return Ok(report);
        }
    };
    // the installer is written to a directory of this run's own and removed after it
    let dir = here.staging.clone();
    let path = stage(&dir, &model.installer.script, &script)
        .map_err(|e| CapabilityError::Internal(format!("{}: {e}", dir.display())))?;
    let applied = self_update::apply(&path, &tag, &at, input.require_provenance);
    let _ = std::fs::remove_dir_all(&dir);
    let wanted = tag.trim_start_matches('v');
    report.exit_code = match (applied.status, applied.installed.as_deref()) {
        (Some(0), Some(v)) if v == wanted => 0,
        _ => 10,
    };
    if report.exit_code == 0 {
        if let Some(previous) = here.exe {
            let name = previous.file_name().map_or_else(
                || "majordomus-cli".into(),
                |n| n.to_string_lossy().into_owned(),
            );
            let next = at.executable_of(wanted, &name);
            report.firewall = Some(crate::mesh::firewall::readmit(previous, &next));
        }
    }
    report.applied = Some(applied);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_is_spelled_with_its_v_once() {
        assert_eq!(tag_of("1.0.0"), "v1.0.0");
        assert_eq!(tag_of("v1.0.0"), "v1.0.0");
    }

    #[test]
    fn the_declaration_yields_the_projections_it_claims() {
        let m = module();
        assert_eq!(m.id.as_str(), "self");
        let ids: Vec<&str> = m
            .capabilities
            .iter()
            .map(|e| e.capability.id.as_str())
            .collect();
        assert_eq!(ids, vec!["self.update"]);
        let e = &m.capabilities[0].capability.exposure;
        assert!(
            e.mcp.is_none() && e.http.is_none(),
            "installing is the command line's alone"
        );
    }

    // ------------------------------------------------------------ a laid-out installation

    /// A release base served over a real local HTTP connection: each path its body, anything
    /// else 404, so curl -f exits 22 for it as it does for the site.
    fn serve(files: Vec<(&str, String)>) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let files: std::collections::HashMap<String, String> =
            files.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).into_owned();
                let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (status, body) = match files.get(&path) {
                    Some(b) => ("200 OK", b.clone()),
                    None => ("404 Not Found", "missing".to_string()),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        base
    }

    fn release(version: &str) -> String {
        serde_json::json!({ "version": version, "tag": format!("v{version}") }).to_string()
    }

    /// A stand-in install.sh: it writes a launcher that reports the version it was asked
    /// for, refuses as install.sh does when provenance is required, and says what it verified.
    const INSTALLER: &str = "set -e\nv=$2; dir=$6\n\
        if [ \"${MAJORDOMUS_REQUIRE_PROVENANCE:-0}\" = 1 ]; then\n\
          echo \"the archive's provenance could not be verified\" >&2; exit 1; fi\n\
        mkdir -p \"$dir\"\n\
        printf '#!/bin/sh\\necho \"majordomus %s\"\\n' \"${v#v}\" > \"$dir/majordomus\"\n\
        chmod 755 \"$dir/majordomus\"\n\
        printf 'Verified:\\n  checksum only — provenance not verified: a stand-in\\n'\n";

    /// A synthetic repository's context with no distribution model: `self.update` names no
    /// metadata in it, so nothing in a test that uses it ever reads the network.
    fn bare_context() -> (crate::synthetic::SyntheticRepository, Context) {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let mut index = repo.index().unwrap();
        index.distribution = None;
        let registry = capability::CapabilityRegistry::builder()
            .with_modules(vec![module()])
            .with_index(&index)
            .build()
            .unwrap();
        let ctx = Context::new(std::sync::Arc::new(index), std::sync::Arc::new(registry));
        (repo, ctx)
    }

    /// A synthetic repository's context, with the distribution model this crate ships.
    fn context() -> (crate::synthetic::SyntheticRepository, Context) {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let mut index = repo.index().unwrap();
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../share/distribution.yaml"),
        )
        .unwrap();
        index.distribution = Some(crate::distribution::Model::parse(&text).unwrap());
        let registry = capability::CapabilityRegistry::builder()
            .with_modules(vec![module()])
            .with_index(&index)
            .build()
            .expect("the registry builds");
        let ctx = Context::new(std::sync::Arc::new(index), std::sync::Arc::new(registry));
        (repo, ctx)
    }

    /// An installation of `version` as install.sh lays it out under `root`: the executable
    /// in `<prefix>/versions/<version>/libexec`, its version file, and the launcher's place.
    struct Laid {
        exe: std::path::PathBuf,
        launcher: std::path::PathBuf,
        prefix: std::path::PathBuf,
    }

    fn lay_out(root: &std::path::Path, version: &str) -> Laid {
        let prefix = root.join("prefix");
        let tree = prefix.join("versions").join(version);
        std::fs::create_dir_all(tree.join("libexec")).unwrap();
        std::fs::create_dir_all(tree.join("share")).unwrap();
        std::fs::write(
            tree.join("share/version.txt"),
            format!("version={version}\n"),
        )
        .unwrap();
        let exe = tree.join("libexec/majordomus-cli");
        std::fs::write(&exe, "").unwrap();
        Laid {
            exe,
            launcher: root.join("bin/majordomus"),
            prefix,
        }
    }

    fn here<'a>(laid: &'a Laid, staging: &std::path::Path) -> Here<'a> {
        Here {
            exe: Some(&laid.exe),
            launcher: Some(&laid.launcher),
            insecure: true,
            staging: staging.to_path_buf(),
        }
    }

    fn input(base: &str, apply: bool) -> UpdateInput {
        UpdateInput {
            apply,
            base_url: Some(base.to_string()),
            timeout_seconds: Some(5),
            ..UpdateInput::default()
        }
    }

    #[test]
    fn a_check_reports_and_an_apply_installs_through_the_installer_and_reads_it_back() {
        let (_repo, ctx) = context();
        let dir = tempfile::tempdir().unwrap();
        let laid = lay_out(dir.path(), "0.9.0");
        let base = serve(vec![
            ("/releases/latest.json", release("1.0.0")),
            ("/install.sh", INSTALLER.to_string()),
        ]);
        let staging = dir.path().join("staging");
        let checked = update_at(&ctx, input(&base, false), &here(&laid, &staging)).unwrap();
        assert_eq!(checked.decision.verdict, Verdict::Upgrade);
        assert!(checked.applies && checked.applied.is_none() && checked.exit_code == 0);
        let follower = checked.follower.expect("a check reports the follower");
        assert!(
            !follower.enabled,
            "the synthetic repository declares no mesh"
        );

        let applied = update_at(&ctx, input(&base, true), &here(&laid, &staging)).unwrap();
        assert_eq!(applied.exit_code, 0, "{:?}", applied.applied);
        let ran = applied.applied.unwrap();
        assert_eq!(ran.installed.as_deref(), Some("1.0.0"));
        assert!(self_update::checksum_only(ran.verified.as_deref()));
        assert!(
            !laid.prefix.join("self-update.lock").exists(),
            "the lock is released"
        );
        assert!(!staging.exists(), "the staged installer is removed");

        // required provenance that the installer cannot verify installs nothing
        let strict = UpdateInput {
            require_provenance: true,
            ..input(&base, true)
        };
        let refused = update_at(&ctx, strict, &here(&laid, &staging)).unwrap();
        assert_eq!(refused.exit_code, 10);
        assert!(refused.applied.unwrap().provenance_refused);
    }

    #[test]
    fn every_way_an_update_is_not_answered_says_why() {
        let (_repo, ctx) = context();
        let dir = tempfile::tempdir().unwrap();
        let laid = lay_out(dir.path(), "0.9.0");
        let staging = dir.path().join("staging");
        let at = here(&laid, &staging);
        // nothing listens: the pointer is not read
        let closed = update_at(&ctx, input("http://127.0.0.1:9", false), &at).unwrap();
        assert_eq!(
            (closed.exit_code, closed.decision.verdict),
            (12, Verdict::Unanswered)
        );
        assert!(closed
            .decision
            .reason
            .contains("stable pointer could not be read"));
        // a named version that cannot be read
        let named = UpdateInput {
            version: Some("1.0.0".into()),
            ..input("http://127.0.0.1:9", false)
        };
        let base = serve(vec![("/releases/latest.json", release("1.0.0"))]);
        let named = update_at(
            &ctx,
            UpdateInput {
                base_url: Some(base.clone()),
                ..named
            },
            &at,
        )
        .unwrap();
        assert_eq!(
            named.decision.verdict,
            Verdict::Refused,
            "unlisted: {named:?}"
        );
        // metadata that is not metadata, and a version and tag that disagree
        let garbage = serve(vec![("/releases/latest.json", "not json".to_string())]);
        let g = update_at(&ctx, input(&garbage, false), &at).unwrap();
        assert!(
            g.decision.reason.contains("is not release metadata"),
            "{g:?}"
        );
        let odd = serve(vec![(
            "/releases/latest.json",
            r#"{"version":"1.0.0","tag":"1.0.0"}"#.to_string(),
        )]);
        let o = update_at(&ctx, input(&odd, false), &at).unwrap();
        assert!(
            o.decision.reason.contains("names no usable version"),
            "{o:?}"
        );
        // a named version whose metadata is not metadata
        let bad_named = serve(vec![
            ("/releases/latest.json", release("1.0.0")),
            ("/releases/v1.0.0.json", "not json".to_string()),
        ]);
        let gone = update_at(
            &ctx,
            UpdateInput {
                version: Some("v1.0.0".into()),
                ..input(&bad_named, false)
            },
            &at,
        )
        .unwrap();
        assert!(gone
            .decision
            .reason
            .contains("release metadata could not be read"));
        // an installer that cannot be fetched
        let no_installer = serve(vec![("/releases/latest.json", release("1.0.0"))]);
        let n = update_at(&ctx, input(&no_installer, true), &at).unwrap();
        assert_eq!(n.exit_code, 12);
        assert!(
            n.decision.reason.contains("installer could not be read"),
            "{n:?}"
        );
        // a live holder of the installation's lock
        let base = serve(vec![
            ("/releases/latest.json", release("1.0.0")),
            ("/install.sh", INSTALLER.to_string()),
        ]);
        let held = follow::ApplyLock::take(&laid.prefix).unwrap();
        let h = update_at(&ctx, input(&base, true), &at).unwrap();
        drop(held);
        assert_eq!(h.exit_code, 12);
        assert!(h.decision.reason.contains("being applied here already"));
        // a staging directory that cannot be made
        std::fs::write(dir.path().join("a-file"), "").unwrap();
        let blocked = here(&laid, &dir.path().join("a-file/staging"));
        let e = update_at(&ctx, input(&base, true), &blocked);
        assert!(matches!(e, Err(CapabilityError::Internal(_))), "{e:?}");
        // an installer that fails
        let failing = serve(vec![
            ("/releases/latest.json", release("1.0.0")),
            (
                "/install.sh",
                "echo 'digest mismatch' >&2; exit 3\n".to_string(),
            ),
        ]);
        let f = update_at(&ctx, input(&failing, true), &at).unwrap();
        assert_eq!(f.exit_code, 10);
        // no installation to apply to: the running version is then the crate's own, so the
        // stable release must be newer than any crate version for the decision to be an
        // upgrade and reach the installation (1.0.0 is a downgrade, refused with 10, once
        // the crate is past it)
        let nowhere = Here {
            exe: None,
            launcher: None,
            insecure: true,
            staging: staging.clone(),
        };
        let ahead = serve(vec![
            ("/releases/latest.json", release("999.0.0")),
            ("/install.sh", INSTALLER.to_string()),
        ]);
        let x = update_at(&ctx, input(&ahead, true), &nowhere).unwrap();
        assert_eq!(x.exit_code, 12);
        assert!(x.not_installed.unwrap().contains("could not be read"));
    }

    #[test]
    fn what_cannot_be_asked_is_refused_before_anything_is_read() {
        let (_repo, ctx) = context();
        let dir = tempfile::tempdir().unwrap();
        let laid = lay_out(dir.path(), "0.9.0");
        let staging = dir.path().join("staging");
        let plain = Here {
            insecure: false,
            ..here(&laid, &staging)
        };
        let e = update_at(&ctx, input("http://127.0.0.1:9", false), &plain);
        assert!(matches!(e, Err(CapabilityError::InvalidInput(ref w)) if w.contains("plain http")));
        // a version file that states no version
        let odd = lay_out(dir.path(), "garbage");
        let e = update_at(
            &ctx,
            input("http://127.0.0.1:9", false),
            &here(&odd, &staging),
        );
        assert!(
            matches!(e, Err(CapabilityError::Internal(ref w)) if w.contains("is not a version"))
        );
        // a repository whose index carries no distribution names no metadata
        let (_bare_repo, bare) = bare_context();
        let e = update_at(&bare, UpdateInput::default(), &here(&laid, &staging));
        assert!(matches!(e, Err(CapabilityError::NotFound(_))));
        // the process's own update answers too: this test binary is no installation
        let own = update(
            &bare,
            UpdateInput {
                base_url: Some("https://127.0.0.1:9".into()),
                ..UpdateInput::default()
            },
        );
        assert!(own.is_err(), "no distribution, no metadata");
        assert_eq!(release_base("https://example.test/"), {
            std::env::var("MAJORDOMUS_RELEASE_BASE_URL")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "https://example.test".into())
                .trim_end_matches('/')
                .to_string()
        });
    }

    // ------------------------------------------------------------ one round, scripted

    fn report(verdict: Verdict, prefix: &std::path::Path) -> UpdateReport {
        UpdateReport {
            running: "1.2.0".into(),
            stable: Some("1.3.0".into()),
            target: Some("1.3.0".into()),
            metadata_url: "x".into(),
            decision: Decision {
                verdict,
                refusal: None,
                reason: "scripted".into(),
            },
            applies: verdict == Verdict::Upgrade,
            installation: Some(Installation {
                prefix: prefix.to_path_buf(),
                install_dir: prefix.join("bin"),
                tree: prefix.join("versions/1.2.0"),
                version: "1.2.0".into(),
            }),
            not_installed: None,
            applied: None,
            firewall: None,
            follower: None,
            exit_code: 0,
        }
    }

    fn applied(status: i32, installed: Option<&str>, provenance_refused: bool) -> Applied {
        Applied {
            argv: vec!["sh".into()],
            status: Some(status),
            output: vec!["the installer said so".into()],
            installed: installed.map(str::to_string),
            verified: installed.map(|_| "provenance (built by x) and checksum".to_string()),
            provenance_refused,
        }
    }

    /// Run one round against a scripted `self.update`: the check answers `check`, an apply
    /// answers `apply`; returns the record and how many applies were asked.
    fn round(
        prefix: &std::path::Path,
        dirty: Option<bool>,
        now: u64,
        check: Verdict,
        apply: Option<UpdateReport>,
    ) -> (Option<FollowState>, usize) {
        let mode = Mode::resolve(&follow::FollowConfig::default(), None);
        let asked = std::cell::Cell::new(0);
        let answer = |input: serde_json::Value| {
            if input["apply"] == serde_json::json!(true) {
                assert_eq!(
                    input["require_provenance"],
                    serde_json::json!(true),
                    "I4728"
                );
                asked.set(asked.get() + 1);
                apply.clone()
            } else {
                Some(report(check, prefix))
            }
        };
        let state = Round {
            mode: &mode,
            root: prefix,
            client_owned: false,
            dirty,
            trigger: Some("1.3.0".into()),
            now,
        }
        .run(&answer);
        (state, asked.get())
    }

    #[test]
    fn a_round_that_could_not_carry_the_firewall_admission_over_says_how_to_restore_it() {
        use crate::mesh::firewall::{Readmission, ReadmissionState};
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let mut done = report(Verdict::Upgrade, p);
        done.applied = Some(applied(0, Some("1.3.0"), false));
        done.firewall = Some(Readmission {
            state: ReadmissionState::NeedsPerson,
            detail: "the application firewall admitted the previous executable and not the new one; run `sudo majordomus mesh firewall apply`".into(),
            commands: vec!["sudo socketfilterfw --add /p/versions/1.3.0/libexec/majordomus-cli".into()],
            applied: Vec::new(),
        });
        let (s, _) = round(p, Some(false), 1, Verdict::Upgrade, Some(done.clone()));
        let s = s.unwrap();
        assert_eq!(s.installed.as_deref(), Some("1.3.0"));
        assert!(
            s.reason.contains("firewall: ")
                && s.reason.contains("sudo majordomus mesh firewall apply"),
            "{}",
            s.reason
        );
        // a release the update re-admitted itself is not a thing to tell anybody
        std::fs::remove_file(follow::state_path(p)).ok();
        done.firewall.as_mut().unwrap().state = ReadmissionState::Readmitted;
        let (s, _) = round(p, Some(false), 2, Verdict::Upgrade, Some(done));
        assert!(!s.unwrap().reason.contains("firewall"));
    }

    #[test]
    fn a_round_installs_records_and_holds_by_what_self_update_answered() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        // nothing to do, and a dirty checkout: no apply is asked
        let (s, asked) = round(p, Some(false), 1, Verdict::Current, None);
        assert_eq!((s.unwrap().step, asked), (Step::Hold, 0));
        let (s, asked) = round(p, Some(true), 1, Verdict::Upgrade, None);
        assert!(s.unwrap().reason.contains("uncommitted") && asked == 0);

        // the installer never ran (another applier): held, not failed
        let (s, _) = round(p, Some(false), 2, Verdict::Upgrade, None);
        let s = s.unwrap();
        assert!(s.reason.contains("the update did not run") && s.failed.is_empty());
        let mut busy = report(Verdict::Unanswered, p);
        busy.decision.reason = "an update is being applied here already".into();
        busy.exit_code = 12;
        let (s, _) = round(p, Some(false), 3, Verdict::Upgrade, Some(busy));
        let s = s.unwrap();
        assert!(s.reason.contains("being applied here already") && s.failed.is_empty());
        assert_eq!(
            s.triggered_by.as_deref(),
            Some("a linked runtime runs v1.3.0")
        );

        // provenance refused: recorded, not failed, and not asked again for twelve intervals
        let mut refused = report(Verdict::Upgrade, p);
        refused.applied = Some(applied(1, None, true));
        refused.exit_code = 10;
        let (s, asked) = round(p, Some(false), 100, Verdict::Upgrade, Some(refused.clone()));
        let s = s.unwrap();
        assert_eq!(asked, 1);
        assert_eq!(s.provenance_refused.as_ref().unwrap().version, "1.3.0");
        assert!(s.reason.contains("checksum alone") && s.failed.is_empty());
        let (s, asked) = round(p, Some(false), 101, Verdict::Upgrade, Some(refused));
        assert_eq!(asked, 0, "held back by the refusal");
        assert!(s.unwrap().reason.contains("tries again in"));

        // installed and read back, once the hold is over: handed over, refusal cleared
        let mut done = report(Verdict::Upgrade, p);
        done.applied = Some(applied(0, Some("1.3.0"), false));
        let later = 100 + 12 * follow::DEFAULT_CHECK_INTERVAL;
        let (s, asked) = round(p, Some(false), later, Verdict::Upgrade, Some(done));
        let s = s.unwrap();
        assert_eq!((asked, s.installed.as_deref()), (1, Some("1.3.0")));
        assert!(s.reason.contains("provenance (built by x)"), "{}", s.reason);
        assert!(s.provenance_refused.is_none());
        assert!(s.handover.unwrap().contains("runs until it is stopped"));

        // an installer that failed: recorded as failed, once
        let mut failed = report(Verdict::Upgrade, p);
        failed.applied = Some(applied(10, None, false));
        failed.exit_code = 10;
        for _ in 0..2 {
            std::fs::remove_file(follow::state_path(p)).ok();
            let (s, _) = round(
                p,
                Some(false),
                later,
                Verdict::Upgrade,
                Some(failed.clone()),
            );
            let s = s.unwrap();
            assert!(s.reason.contains("did not install"), "{}", s.reason);
            assert_eq!(s.failed, vec!["1.3.0".to_string()]);
        }
        // and a version that failed here is not asked again
        let (s, asked) = round(p, None, later, Verdict::Upgrade, Some(failed));
        assert_eq!(asked, 0);
        assert!(s.unwrap().reason.contains("failed to install here"));

        // already installed by an earlier round and this server is the old one: hand over
        std::fs::remove_file(follow::state_path(p)).ok();
        std::fs::create_dir_all(p.join("bin")).unwrap();
        std::fs::write(
            p.join("bin/majordomus"),
            "#!/bin/sh\necho 'majordomus 1.3.0'\n",
        )
        .unwrap();
        std::fs::set_permissions(
            p.join("bin/majordomus"),
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
        let (s, asked) = round(p, Some(false), later, Verdict::Upgrade, None);
        let s = s.unwrap();
        assert_eq!(asked, 0);
        assert!(s.reason.contains("handing it over"), "{}", s.reason);

        // no installation in the answer: nothing is recorded
        let mode = Mode::resolve(&follow::FollowConfig::default(), None);
        let nothing = Round {
            mode: &mode,
            root: p,
            client_owned: false,
            dirty: None,
            trigger: None,
            now: 0,
        }
        .run(&|_| None);
        assert!(nothing.is_none());
        // a record that cannot be written is said and the round still answers
        let unwritable = p.join("a-file");
        std::fs::write(&unwritable, "").unwrap();
        let mut odd = report(Verdict::Current, &unwritable);
        odd.installation.as_mut().unwrap().prefix = unwritable.join("below");
        let st = Round {
            mode: &mode,
            root: p,
            client_owned: false,
            dirty: Some(false),
            trigger: None,
            now: 0,
        }
        .run(&|_| Some(odd.clone()));
        assert!(st.is_some());
    }

    #[test]
    fn a_report_is_read_from_an_answer_and_nothing_from_a_refusal() {
        let (_repo, ctx) = bare_context();
        assert!(report_of(Err(CapabilityError::NotFound("x".into()))).is_none());
        assert!(report_of(Ok(serde_json::json!({"not": "a report"}))).is_none());
        let dir = tempfile::tempdir().unwrap();
        let v = serde_json::to_value(report(Verdict::Current, dir.path())).unwrap();
        assert_eq!(report_of(Ok(v)).unwrap().running, "1.2.0");
        // the process's own round: this test binary is no installation, so nothing is recorded
        let mode = Mode::resolve(&follow::FollowConfig::default(), None);
        assert!(follow_round(&ctx, &mode, dir.path(), false, None).is_none());
    }

    #[test]
    fn a_server_a_client_owns_is_handed_over_through_the_new_launcher() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let at = Installation {
            prefix: p.to_path_buf(),
            install_dir: p.join("bin"),
            tree: p.join("versions/1.3.0"),
            version: "1.3.0".into(),
        };
        assert!(hand_over(&at, p, false).contains("runs until it is stopped"));
        assert!(
            hand_over(&at, p, true).contains("could not be run"),
            "no launcher yet"
        );
        std::fs::create_dir_all(p.join("bin")).unwrap();
        let launcher = p.join("bin/majordomus");
        let write = |body: &str| {
            std::fs::write(&launcher, body).unwrap();
            std::fs::set_permissions(
                &launcher,
                std::os::unix::fs::PermissionsExt::from_mode(0o755),
            )
            .unwrap();
        };
        write("#!/bin/sh\necho \"ready http://127.0.0.1:1 ($1 $2)\"\n");
        let ok = hand_over(&at, p, true);
        assert!(
            ok.contains("serve ensure: ready http://127.0.0.1:1 (serve ensure)"),
            "{ok}"
        );
        write("#!/bin/sh\nexit 3\n");
        assert!(hand_over(&at, p, true).contains("exited Some(3)"));
        write("#!/bin/sh\nexit 0\n");
        assert!(hand_over(&at, p, true).ends_with("serve ensure: ready"));
    }

    #[test]
    fn a_wait_ends_early_only_for_a_newer_linked_runtime() {
        let (_repo, ctx) = context();
        let mut seen = Vec::new();
        // no cooperation: the wait is waited out
        let quiet = wait_for_round(
            &ctx,
            "1.0.0",
            std::time::Duration::from_millis(5),
            &mut seen,
        );
        assert!(quiet.is_none() && linked_versions(&ctx).is_empty());
        // a linked runtime that runs a newer version starts the round, once
        let net = std::sync::Arc::new(crate::mesh::testing::Net::default());
        let here = crate::mesh::testing::runtime(&net, "here:1");
        let _there = crate::mesh::testing::runtime_at_version(&net, "there:1", "9.9.9");
        here.dial(&["there:1".into()]).expect("linked");
        crate::mesh::testing::attach(&ctx, here);
        assert_eq!(linked_versions(&ctx), vec!["9.9.9".to_string()]);
        let wait = std::time::Duration::from_millis(50);
        assert_eq!(
            wait_for_round(&ctx, "1.0.0", wait, &mut seen).as_deref(),
            Some("9.9.9")
        );
        assert!(
            wait_for_round(&ctx, "1.0.0", wait, &mut seen).is_none(),
            "acted on once"
        );
    }

    /// A context whose index carries the mesh declaration `extra` completes, or none.
    fn mesh_context(
        extra: Option<serde_json::Value>,
    ) -> (crate::synthetic::SyntheticRepository, Context) {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let mut index = repo.index().unwrap();
        index.distribution = None;
        if let Some(extra) = extra {
            let mut metadata = serde_json::json!({
                "schema": "mesh/v1", "kind": "mesh-declaration", "id": "majordomus",
            });
            for (k, v) in extra.as_object().unwrap() {
                metadata[k] = v.clone();
            }
            index.objects.push(crate::model::Object {
                kind: crate::mesh::KIND.into(),
                identity: "majordomus".into(),
                uri: "majordomus://mesh-declaration/majordomus".into(),
                title: None,
                description: None,
                metadata,
                body: String::new(),
                content: String::new(),
                media_type: "application/yaml",
                provenance: crate::model::Provenance {
                    path: ".ai/repo/mesh/majordomus.yaml".into(),
                    directory: ".ai/repo/mesh".into(),
                    source_class: "mesh-declaration".into(),
                    section: None,
                    bytes: 0,
                    member: None,
                },
            });
        }
        let registry = capability::CapabilityRegistry::builder()
            .with_modules(vec![module()])
            .with_index(&index)
            .build()
            .unwrap();
        let ctx = Context::new(std::sync::Arc::new(index), std::sync::Arc::new(registry));
        (repo, ctx)
    }

    #[test]
    fn the_rollout_check_reads_the_declaration_and_every_linked_card() {
        let (_a, absent) = mesh_context(None);
        assert!(rollout_check(&absent).detail.contains("declares no mesh"));
        let (_b, off) = mesh_context(Some(serde_json::json!({"enabled": false})));
        assert!(
            rollout_check(&off).detail.contains("is disabled"),
            "{}",
            rollout_check(&off).detail
        );
        let (_c, broken) = mesh_context(Some(serde_json::json!({"enabled": "maybe"})));
        let b = rollout_check(&broken);
        assert!(b.detail.contains("does not parse"), "{}", b.detail);
        let (_d, on) = mesh_context(Some(serde_json::json!({"enabled": true})));
        let net = std::sync::Arc::new(crate::mesh::testing::Net::default());
        let here = crate::mesh::testing::runtime(&net, "here:1");
        let _old = crate::mesh::testing::runtime_at_version(&net, "old:1", "0.1.0");
        here.dial(&["old:1".into()]).expect("linked");
        crate::mesh::testing::attach(&on, here);
        let check = rollout_check(&on);
        assert!(
            check
                .detail
                .contains("this node follows the stable release"),
            "{}",
            check.detail
        );
        assert!(
            check.detail.contains("v0.1.0 is a major release behind"),
            "{}",
            check.detail
        );
    }

    #[test]
    fn a_follower_is_started_once_and_not_at_all_when_follow_is_off() {
        let (repo, ctx) = bare_context();
        let ctx = std::sync::Arc::new(ctx);
        // no mesh: no follower, and the card says off
        start_follower(std::sync::Arc::clone(&ctx), repo.root().to_path_buf());
        assert!(follower_mode(&ctx).is_err());
        // the loop itself, for a process that is no installation: one round, and it ends
        let mode = Mode {
            interval_seconds: 0,
            ..Mode::resolve(&follow::FollowConfig::default(), None)
        };
        follow_loop(&ctx, &mode, repo.root(), false);
    }

    /// The rounds run while a round returns a record, waiting between two of them, and end on
    /// the first round that returns nothing: in this process, so that the loop's body is
    /// measured by a copy whose profile no running thread can leave inconsistent.
    #[test]
    fn the_follower_rounds_run_until_a_round_returns_nothing() {
        let (_repo, ctx) = bare_context();
        let record = |reason: &str| FollowState {
            running: "1.0.0".into(),
            reason: reason.into(),
            ..FollowState::default()
        };
        let mut records = vec![record("second"), record("first")];
        let mut asked = Vec::new();
        follow_rounds(&ctx, std::time::Duration::ZERO, &mut |trigger| {
            asked.push(trigger);
            records.pop()
        });
        // two rounds with a record, the third with none; no linked runtime, so no trigger
        assert_eq!(asked, vec![None, None, None]);
        assert!(records.is_empty());
    }

    /// The follower runs only for an enabled declaration that does not switch it off, and
    /// otherwise says which of them kept it from running.
    #[test]
    fn the_follower_mode_names_what_keeps_it_off() {
        let (_a, broken) = mesh_context(Some(serde_json::json!({"enabled": "maybe"})));
        let why = follower_mode(&broken).unwrap_err();
        assert!(why.contains("does not parse"), "{why}");
        let (_b, disabled) = mesh_context(Some(serde_json::json!({"enabled": false})));
        assert_eq!(
            follower_mode(&disabled).unwrap_err(),
            "the mesh declaration is disabled"
        );
        let (_c, off) = mesh_context(Some(serde_json::json!({
            "enabled": true, "self_update": {"follow": "off"},
        })));
        let why = follower_mode(&off).unwrap_err();
        assert!(why.starts_with("follow is off ("), "{why}");
        let (_d, on) = mesh_context(Some(serde_json::json!({"enabled": true})));
        assert_eq!(follower_mode(&on).unwrap().follow, Follow::Stable);
    }

    /// An installer that reports no verification still installed what was read back: the
    /// record says the provenance was verified, which an unattended apply requires.
    #[test]
    fn an_install_read_back_without_a_report_of_its_verification_is_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let mut done = report(Verdict::Upgrade, dir.path());
        done.applied = Some(Applied {
            verified: None,
            ..applied(0, Some("1.3.0"), false)
        });
        let (s, asked) = round(dir.path(), Some(false), 1, Verdict::Upgrade, Some(done));
        let s = s.unwrap();
        assert_eq!(asked, 1);
        assert!(s.reason.contains("(verified provenance)"), "{}", s.reason);
        assert_eq!(s.installed.as_deref(), Some("1.3.0"));
    }

    /// The rollout check of an installed runtime: before any record, the newest version on
    /// the mesh is the bar; with one, the stable pointer the follower last read is.
    #[test]
    fn the_rollout_check_reads_an_installation_and_its_record() {
        let (_r, on) = mesh_context(Some(serde_json::json!({"enabled": true})));
        let dir = tempfile::tempdir().unwrap();
        let laid = lay_out(dir.path(), "1.2.0");
        let c = rollout_check_at(&on, Some(laid.exe.as_path()), Some(laid.launcher.as_path()));
        assert!(
            c.detail.contains("v1.2.0 (the newest version on the mesh"),
            "{}",
            c.detail
        );
        let record = FollowState {
            stable: Some("1.4.0".into()),
            ..FollowState::default()
        };
        follow::write_state(&laid.prefix, &record).unwrap();
        let c = rollout_check_at(&on, Some(laid.exe.as_path()), Some(laid.launcher.as_path()));
        assert!(
            c.detail
                .contains("v1.4.0 (the stable pointer) reached 0 of 1 known runtime(s)"),
            "{}",
            c.detail
        );
        assert!(
            c.detail
                .contains("this runtime v1.2.0 is 2 releases behind"),
            "{}",
            c.detail
        );
    }

    #[test]
    fn a_name_a_base_and_a_staged_installer_are_what_they_were_given() {
        assert_eq!(shown_name("", "abc:1"), "abc:1");
        assert_eq!(shown_name("hub", "abc:1"), "hub");
        assert_eq!(release_base_from(None, "https://m.dev/"), "https://m.dev");
        assert_eq!(
            release_base_from(Some("  ".into()), "https://m.dev"),
            "https://m.dev"
        );
        assert_eq!(
            release_base_from(Some("http://127.0.0.1:8/".into()), "https://m.dev"),
            "http://127.0.0.1:8"
        );
        let why = admit_base("ftp://x", true).unwrap_err();
        assert!(why.contains("not an http(s) URL"), "{why}");
        assert!(admit_base("http://x", false)
            .unwrap_err()
            .contains("plain http"));
        assert!(admit_base("https://x", false).is_ok());
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("install.sh")).unwrap();
        assert!(
            stage(dir.path(), "install.sh", b"echo").is_err(),
            "a directory is in the way"
        );
        let staged = stage(&dir.path().join("fresh"), "install.sh", b"echo").unwrap();
        assert_eq!(std::fs::read(staged).unwrap(), b"echo");
    }

    /// The follower's card for an enabled declaration that follows: on, with its mode and
    /// what it last recorded on this installation.
    #[test]
    fn the_follower_card_of_an_enabled_declaration_is_on_with_its_last_record() {
        let (_r, on) = mesh_context(Some(serde_json::json!({"enabled": true})));
        let dir = tempfile::tempdir().unwrap();
        let laid = lay_out(dir.path(), "1.2.0");
        let at = Installation::locate(&laid.exe, Some(&laid.launcher)).unwrap();
        let record = FollowState {
            stable: Some("1.4.0".into()),
            ..FollowState::default()
        };
        follow::write_state(&at.prefix, &record).unwrap();
        let view = follower_view(&on, Some(&at));
        assert!(view.enabled && view.why_not.is_none(), "{view:?}");
        assert_eq!(view.mode.unwrap().follow, Follow::Stable);
        assert_eq!(view.last.unwrap().stable.as_deref(), Some("1.4.0"));
    }

    /// A check that answers without an installation leaves the round nothing to record.
    #[test]
    fn a_round_whose_check_names_no_installation_records_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut nowhere = report(Verdict::Upgrade, dir.path());
        nowhere.installation = None;
        let mode = Mode::resolve(&follow::FollowConfig::default(), None);
        let state = Round {
            mode: &mode,
            root: dir.path(),
            client_owned: false,
            dirty: Some(false),
            trigger: None,
            now: 1,
        }
        .run(&|_| Some(nowhere.clone()));
        assert!(state.is_none());
        assert!(follow::read_state(dir.path()).is_none());
    }

    /// A check given no base reads the release metadata under the base the distribution
    /// declares, unless the environment overrides it.
    #[test]
    fn a_check_given_no_base_asks_the_base_the_distribution_declares() {
        let base = serve(vec![
            ("/releases/latest.json", release("1.0.0")),
            ("/install.sh", INSTALLER.to_string()),
        ]);
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let mut index = repo.index().unwrap();
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../share/distribution.yaml"),
        )
        .unwrap();
        let mut model = crate::distribution::Model::parse(&text).unwrap();
        model.installer.base_url = base.clone();
        index.distribution = Some(model);
        let registry = capability::CapabilityRegistry::builder()
            .with_modules(vec![module()])
            .with_index(&index)
            .build()
            .unwrap();
        let ctx = Context::new(std::sync::Arc::new(index), std::sync::Arc::new(registry));
        let dir = tempfile::tempdir().unwrap();
        let laid = lay_out(dir.path(), "0.9.0");
        let staging = dir.path().join("staging");
        // an override in this environment would send the check elsewhere
        if release_base(&base) == base.trim_end_matches('/') {
            let unnamed = UpdateInput {
                timeout_seconds: Some(5),
                ..UpdateInput::default()
            };
            let checked = update_at(&ctx, unnamed, &here(&laid, &staging)).unwrap();
            assert_eq!(checked.decision.verdict, Verdict::Upgrade);
        }
    }
}
