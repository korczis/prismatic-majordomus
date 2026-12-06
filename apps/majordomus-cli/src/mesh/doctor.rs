//! The mesh self-check: every prerequisite proved on this machine alone, no second node
//! required. Deterministic checks in a fixed order, each with its own verdict, so "why
//! is the mesh not working" has an answer that names the broken link instead of a
//! shrug — and, when a check fails or limits cooperation, what that means and what to do.
//! Read-only toward the repository; the sockets it probes are ephemeral and closed before
//! it answers.
//!
//! One check judges a decision rather than the machine. `runtime` reads what the mesh
//! runtime of the process it runs in decided: in a shared server, whether an enabled
//! declaration actually activated, and why not when it did not — the failure a declaration
//! that says on and a server that is off would otherwise be, silently (ADR 0059). In any
//! other process nothing activates the mesh, and the check reports that absence instead of
//! judging it; `majordomus mesh doctor` therefore asks the running server for the report
//! when one serves the checkout, so that the verdict is the server's.
//!
//! What this cannot see is whether the server's cooperation thread beats and whether its
//! peers answer. That is `mesh verify`, which asks the server for a live round.
//!
//! ```
//! use majordomus_cli::mesh::doctor::doctor;
//!
//! // No declaration is the default posture, and the self-check says so and runs on.
//! let report = doctor(None);
//! let declaration = report.checks.iter().find(|c| c.check == "declaration").unwrap();
//! assert!(declaration.ok);
//! assert!(declaration.detail.contains("default posture"));
//! ```

use std::net::{Ipv4Addr, UdpSocket};
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::config::MeshConfig;
use super::firewall;
use super::identity::{default_identity_path, NodeIdentity};
use super::manager::MeshStatus;
use super::protocol;
use super::provider::MeshProviderState;
use super::MeshError;

/// One check's verdict.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DoctorCheck {
    /// What was checked.
    pub check: String,
    /// Whether it holds.
    pub ok: bool,
    /// The evidence: a path, an address, an error.
    pub detail: String,
    /// What a failure or a limitation means for the mesh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impact: Option<String>,
    /// What to do about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
}

impl DoctorCheck {
    fn pass(check: &str, detail: impl Into<String>) -> Self {
        DoctorCheck {
            check: check.into(),
            ok: true,
            detail: detail.into(),
            impact: None,
            remediation: None,
        }
    }

    fn fail(check: &str, detail: impl Into<String>, impact: &str, remediation: &str) -> Self {
        DoctorCheck {
            check: check.into(),
            ok: false,
            detail: detail.into(),
            impact: Some(impact.into()),
            remediation: Some(remediation.into()),
        }
    }
}

/// The `trust-root` check: which copy of the declaration is obeyed, and every line of the
/// working tree's copy this runtime ignores because the trunk's copy does not say it
/// ([`super::root`]). `None` when there is no declaration to judge.
///
/// ```
/// use majordomus_cli::mesh::doctor::declaration_source;
/// use majordomus_cli::mesh::root::Resolved;
/// use majordomus_cli::mesh::MeshConfig;
/// let config = MeshConfig::from_metadata(
///     &serde_json::json!({"schema": "mesh/v1", "kind": "mesh-declaration", "id": "x"}), "x").unwrap();
/// let ignored = Resolved {
///     declaration: Some(Ok(config)),
///     trunk: Some("master".into()),
///     committed: true,
///     narrowed: vec!["trust.allow: bb is not on the trunk".into()],
/// };
/// let check = declaration_source(&ignored).unwrap();
/// assert!(!check.ok && check.detail.contains("bb is not on the trunk"));
/// let nothing = Resolved { declaration: None, trunk: None, committed: false, narrowed: vec![] };
/// assert!(declaration_source(&nothing).is_none());
/// ```
pub fn declaration_source(resolved: &super::root::Resolved) -> Option<DoctorCheck> {
    resolved.declaration.as_ref()?;
    let trunk = resolved.trunk.as_deref().unwrap_or("the trunk");
    if resolved.narrowed.is_empty() {
        let detail = if resolved.committed {
            format!("obeyed as {trunk} holds it; the working tree widens nothing")
        } else {
            format!("not committed on {trunk}; obeyed as written, since it widens nothing a committed copy would have to")
        };
        return Some(DoctorCheck::pass("trust-root", detail));
    }
    Some(DoctorCheck::fail(
        "trust-root",
        format!(
            "this checkout's runtime ignores {} line(s) of the working tree's declaration: {}",
            resolved.narrowed.len(),
            resolved.narrowed.join("; ")
        ),
        "a working tree may narrow trust and never widen it: a key, an address or a looser policy takes effect only once the trunk's copy says it",
        &format!("commit the change on {trunk} (merge it), or revert it here"),
    ))
}

/// The `journal` check: whether the cooperation journal's file holds what the journal
/// holds. A failed append keeps the event in memory and in replication, loses it from this
/// machine's disk and is not acknowledged as durable; an unreadable line is one the last
/// reload could not use; unread bytes lie beyond the reload bound.
///
/// ```
/// use majordomus_cli::mesh::doctor::journal_check;
/// use majordomus_cli::mesh::journal::JournalTallies;
/// assert!(journal_check(&JournalTallies::default()).ok);
/// let lost = JournalTallies { write_failures: 2, ..Default::default() };
/// let check = journal_check(&lost);
/// assert!(!check.ok && check.detail.contains("2 event(s)"));
/// let beyond = JournalTallies { unread_bytes: 4096, ..Default::default() };
/// let check = journal_check(&beyond);
/// assert!(!check.ok && check.detail.contains("4096 byte(s)"));
/// ```
pub fn journal_check(tallies: &super::journal::JournalTallies) -> DoctorCheck {
    if tallies.write_failures == 0 && tallies.unreadable == 0 && tallies.unread_bytes == 0 {
        return DoctorCheck::pass(
            "journal",
            format!(
                "{} event(s) held, every append synced to disk, the file reloaded whole with no unreadable line",
                tallies.events
            ),
        );
    }
    DoctorCheck::fail(
        "journal",
        format!(
            "{} event(s) did not reach the journal file and were not acknowledged as durable; {} line(s) of it did not read on reload; {} byte(s) of it lie beyond the {}-byte reload bound and were left on disk unread",
            tallies.write_failures,
            tallies.unreadable,
            tallies.unread_bytes,
            super::journal::MAX_RELOAD_BYTES
        ),
        "an event that is not on disk is lost to this machine when the runtime restarts, unless a peer still holds it; the events beyond the reload bound are not held, so this runtime neither folds nor relays them",
        "free disk space or fix the permissions of the mesh state directory; a torn line is left as one unreadable line, and the events after it read; a journal beyond the bound was not written by this executable's compaction — move it aside and let the peers refill it",
    )
}

/// The `session_beats` check (I3990): whether this runtime wrote every session beat its
/// working exclusive holders were owed. A runtime withholds beats only when its limit per
/// window is reached; a withheld beat is never silent, because a session that is not beaten
/// for has its exclusive claims suspended — scopes freed that its worker still means to hold.
/// It fails while a beat was withheld within the last window, and passes, naming the count,
/// once the window has moved past the last one.
///
/// ```
/// use majordomus_cli::mesh::cooperation::SessionBeatTally;
/// use majordomus_cli::mesh::doctor::session_beats_check;
/// let quiet = SessionBeatTally { written: 12, limit: 192, window_seconds: 3600, ..Default::default() };
/// assert!(session_beats_check(&quiet).ok);
/// let biting = SessionBeatTally { withheld: 3, withheld_recently: true, ..quiet };
/// let check = session_beats_check(&biting);
/// assert!(!check.ok && check.detail.contains("3 session beat(s) withheld"), "{}", check.detail);
/// ```
pub fn session_beats_check(tally: &super::cooperation::SessionBeatTally) -> DoctorCheck {
    if !tally.withheld_recently {
        return DoctorCheck::pass(
            "session_beats",
            format!(
                "{} session beat(s) written, {} withheld since start, none within the last {} s (limit {} per window)",
                tally.written, tally.withheld, tally.window_seconds, tally.limit
            ),
        );
    }
    DoctorCheck::fail(
        "session_beats",
        format!(
            "{} session beat(s) withheld since start, one within the last {} s: this runtime reached its limit of {} per window",
            tally.withheld, tally.window_seconds, tally.limit
        ),
        "a working session this runtime could not beat for has its exclusive claims suspended: they refuse nobody, so another session may take a scope its worker still means to hold",
        "fewer sessions holding exclusive claims on this runtime, or a longer cooperation.session_ttl_seconds (a beat is written at most once a quarter of it); the window moves on its own within the hour",
    )
}

/// The `relay` check (I3189): the relays this runtime polls — whether each holds a mailbox for
/// it — and the links a relay carries, each with its hub, so the path a link took is read here
/// as on `mesh peers`. It fails only when a relay refused this runtime for something a person
/// fixes — an unlisted key, a signature, a clock — never for a full relay or an unreachable one,
/// which the runtime waits out on its own.
///
/// ```
/// use majordomus_cli::mesh::doctor::relay_check;
/// use majordomus_cli::mesh::hub_relay::{RelayClientState, RelayHubLink};
///
/// assert!(relay_check(&[], &[]).ok, "no relay declared is an answer, not a failure");
/// let polling = RelayHubLink { hub: "https://hub.example".into(), state: RelayClientState::Polling,
///     detail: None, polls: 3, frames: 1, sent: 2 };
/// let check = relay_check(&[polling.clone()], &[]);
/// assert!(check.ok && check.detail.contains("https://hub.example polling"), "{}", check.detail);
/// let unlisted = RelayHubLink { state: RelayClientState::Refused,
///     detail: Some("relay https://hub.example: untrusted: not listed".into()), ..polling };
/// assert!(!relay_check(&[unlisted], &[]).ok);
/// ```
pub fn relay_check(
    relays: &[super::hub_relay::RelayHubLink],
    peers: &[super::cooperation::PeerView],
) -> DoctorCheck {
    use super::hub_relay::RelayClientState;
    if relays.is_empty() {
        return DoctorCheck::pass(
            "relay",
            "no relay: the declaration names no TLS rendezvous endpoint, or MAJORDOMUS_MESH_PATHS=direct",
        );
    }
    let hubs: Vec<String> = relays
        .iter()
        .map(|r| {
            let state = match r.state {
                RelayClientState::Connecting => "connecting",
                RelayClientState::Polling => "polling",
                RelayClientState::Refused => "refused",
                RelayClientState::Unreachable => "unreachable",
            };
            let mut line = format!(
                "{} {state} ({} poll(s), {} frame(s) answered, {} sent)",
                r.hub, r.polls, r.frames, r.sent
            );
            if let Some(detail) = &r.detail {
                line.push_str(&format!(": {detail}"));
            }
            line
        })
        .collect();
    let relayed: Vec<String> = peers
        .iter()
        .filter_map(|p| {
            p.relay
                .as_ref()
                .map(|hub| format!("{} via {hub} ({})", p.runtime, link_state_word(p.state)))
        })
        .collect();
    let detail = format!(
        "{}; {} link(s) through a relay{}",
        hubs.join("; "),
        relayed.len(),
        if relayed.is_empty() {
            String::new()
        } else {
            format!(": {}", relayed.join(", "))
        }
    );
    let misconfigured = relays.iter().any(|r| {
        r.state == RelayClientState::Refused
            && r.detail.as_deref().is_some_and(|d| {
                [": untrusted:", ": signature:", ": stale:"]
                    .iter()
                    .any(|w| d.contains(w))
            })
    });
    if !misconfigured {
        return DoctorCheck::pass("relay", detail);
    }
    DoctorCheck::fail(
        "relay",
        detail,
        "a relay refused this runtime: nobody can reach it through that relay while it is refused",
        "list this machine's key in the trust.allow the relay's declaration holds (majordomus mesh identity prints it), or correct this machine's clock",
    )
}

fn link_state_word(state: super::cooperation::LinkState) -> String {
    serde_json::to_value(state)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The `build_host` check (I4343, `mesh doctor --build-host`): a build host observes its own
/// guard — `disk-guard.timer` and `build-host-observe.timer` active, the ballast present,
/// disk-guard's state no older than `max_state_age`, every declared critical-service drop-in
/// present and every declared tenant at or under its bound — and fails, naming each missing
/// item, while any of it is not so. Incident 1 of 2026-10-28 is this check's reason: nothing
/// ran it, so lundra's disk filled with no answer naming why.
///
/// ```
/// use std::time::Duration;
/// use majordomus_cli::mesh::BuildHostObserved;
/// use majordomus_cli::mesh::doctor::build_host_check;
///
/// let max_age = Duration::from_secs(900);
/// let whole = BuildHostObserved {
///     guard_timer_active: true,
///     observe_timer_active: true,
///     ballast_present: true,
///     state_age: Some(Duration::from_secs(60)),
///     missing_drop_ins: vec![],
///     tenants_over_bound: vec![],
/// };
/// assert!(build_host_check(&whole, max_age).ok);
///
/// let stale = BuildHostObserved { state_age: Some(Duration::from_secs(16 * 60)), ..whole.clone() };
/// let check = build_host_check(&stale, max_age);
/// assert!(!check.ok && check.detail.contains("16m old"), "{}", check.detail);
/// assert!(check.remediation.as_deref().unwrap().contains("mesh build-cache provision"));
///
/// let inactive = BuildHostObserved { guard_timer_active: false, ..whole };
/// assert!(!build_host_check(&inactive, max_age).ok);
/// ```
pub fn build_host_check(
    observed: &super::cache_provision::BuildHostObserved,
    max_state_age: std::time::Duration,
) -> DoctorCheck {
    if observed.ok(max_state_age) {
        return DoctorCheck::pass(
            "build_host",
            "disk-guard.timer and build-host-observe.timer are active, the ballast is present, the state is fresh, and every declared drop-in and tenant holds",
        );
    }
    let failing = observed.failing(max_state_age);
    DoctorCheck::fail(
        "build_host",
        failing.join("; "),
        "this build host's own guard has stopped guarding it: the root filesystem can fill unnoticed until the runners it serves go offline (incident 1 of 2026-10-28)",
        "run `mesh build-cache provision --apply` on the host to reinstall what is missing, then `systemctl status disk-guard.timer build-host-observe.timer`",
    )
}

/// The `transport` check: how each declared rendezvous endpoint and seed would be reached —
/// over TLS (`https://`), or in cleartext to an address that is loopback, private or an
/// overlay's — and every one the client refuses to dial, because it would carry the mesh in
/// cleartext across a public network (ADR 0220). Nothing is dialed; an http host name is
/// resolved, and one that does not resolve here is reported and judged again at every dial.
///
/// ```
/// use majordomus_cli::mesh::doctor::transport_check;
/// use majordomus_cli::mesh::MeshConfig;
/// let declare = |endpoints: serde_json::Value| -> MeshConfig {
///     serde_json::from_value(serde_json::json!({ "schema": "mesh/v1", "kind": "mesh-declaration",
///         "id": "x", "rendezvous": { "endpoints": endpoints } })).unwrap()
/// };
/// let held = transport_check(&declare(serde_json::json!(["https://hub.example", "http://10.0.0.2:8791"])));
/// assert!(held.ok && held.detail.starts_with("1 endpoint(s) over TLS, 1 in cleartext"), "{}", held.detail);
/// let refused = transport_check(&declare(serde_json::json!(["http://203.0.113.5:8791"])));
/// assert!(!refused.ok && refused.detail.contains("203.0.113.5 is a public address"));
/// ```
pub fn transport_check(config: &MeshConfig) -> DoctorCheck {
    use crate::mcp::bridge::{transport, Transport};
    let (mut tls, mut cleartext) = (0usize, 0usize);
    let (mut refused, mut unresolved) = (Vec::new(), Vec::new());
    for endpoint in config
        .rendezvous
        .endpoints
        .iter()
        .chain(&config.cooperation.seeds)
    {
        match transport(endpoint) {
            Ok(Transport::Tls) => tls += 1,
            Ok(Transport::Cleartext) => cleartext += 1,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                refused.push(e.to_string())
            }
            Err(e) => unresolved.push(format!("{endpoint}: {e}")),
        }
    }
    if refused.is_empty() {
        let mut detail = format!(
            "{tls} endpoint(s) over TLS, {cleartext} in cleartext to loopback, private or overlay addresses"
        );
        if !unresolved.is_empty() {
            detail.push_str(&format!(
                "; not resolved here, judged again at every dial: {}",
                unresolved.join("; ")
            ));
        }
        return DoctorCheck::pass("transport", detail);
    }
    DoctorCheck::fail(
        "transport",
        refused.join("; "),
        "the client refuses to dial these: no registration and no link is sent to them, so they neither discover nor cooperate with this node",
        "serve the hub over TLS and declare it as https://, or reach it at a private or overlay address (a tailnet)",
    )
}

/// The whole self-check.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MeshDoctorReport {
    /// Whether every check holds.
    pub ok: bool,
    /// The checks, in the order they ran.
    pub checks: Vec<DoctorCheck>,
}

/// Run the self-check against the declaration as parsed (or its absence, or its error),
/// in a process no shared server runs in. Deterministic order, no second node required, no
/// repository writes.
pub fn doctor(declaration: Option<Result<MeshConfig, MeshError>>) -> MeshDoctorReport {
    doctor_at(declaration, None, None)
}

/// [`doctor`] for the repository at `root`, in the process whose mesh runtime decided
/// `runtime`: adds whether the repository has a mesh identity cooperation can match on, and
/// judges what the runtime decided about the declaration.
///
/// Discovery works without a repository identity — two nodes can hear each other while
/// belonging to different repositories — but a link does not, so a report that omits this
/// check can say every prerequisite holds while cooperation is unreachable. `root` is
/// optional because the caller may have no repository at hand, and then the check is not
/// run rather than failed.
///
/// `runtime` is the status of a runtime a shared server decided on — activated, or declined
/// with a reason — and `None` in any process no server runs in
/// ([`MeshRuntime::decided`](super::manager::MeshRuntime::decided)). The `runtime` check
/// fails exactly when the declaration is enabled and a server's mesh is not active.
///
/// ```
/// use majordomus_cli::mesh::doctor::doctor_at;
/// use majordomus_cli::mesh::manager::MeshRuntime;
/// use majordomus_cli::mesh::MeshConfig;
///
/// // a directory holding no history has no identity to match on, and the check says so
/// let nowhere = tempfile::tempdir().unwrap();
/// let report = doctor_at(None, Some(nowhere.path()), None);
/// let repository = report.checks.iter().find(|c| c.check == "repository").unwrap();
/// assert!(!repository.ok);
/// assert!(repository.remediation.as_deref().unwrap().contains("cooperation.repository"));
///
/// // with no root to ask about, the question is not asked at all
/// assert!(doctor_at(None, None, None).checks.iter().all(|c| c.check != "repository"));
///
/// // an enabled declaration a server declined is the runtime's failure, with the reason
/// let enabled: MeshConfig = serde_json::from_value(serde_json::json!({
///     "schema": "mesh/v1", "kind": "mesh-declaration", "id": "doc", "enabled": true,
/// })).unwrap();
/// let server = MeshRuntime::new();
/// server.decline("the node identity did not load");
/// let report = doctor_at(Some(Ok(enabled)), None, Some(&server.status()));
/// let runtime = report.checks.iter().find(|c| c.check == "runtime").unwrap();
/// assert!(!runtime.ok && !report.ok);
/// assert!(runtime.detail.ends_with("the node identity did not load"));
/// ```
pub fn doctor_at(
    declaration: Option<Result<MeshConfig, MeshError>>,
    root: Option<&Path>,
    runtime: Option<&MeshStatus>,
) -> MeshDoctorReport {
    let mut checks = Vec::new();

    // The declaration: present, parseable, and what it says.
    match &declaration {
        None => checks.push(DoctorCheck::pass(
            "declaration",
            "absent: the mesh is off, which is the default posture",
        )),
        Some(Err(e)) => checks.push(DoctorCheck::fail(
            "declaration",
            e.to_string(),
            "the mesh stays off: no discovery socket opens and no link is made",
            "fix the declaration under .ai/repo/mesh/ (majordomus check names the schema violation), then restart the server",
        )),
        Some(Ok(config)) => checks.push(DoctorCheck::pass(
            "declaration",
            format!(
                "{}: enabled={}, multicast={}, broadcast={}, rendezvous endpoints={}, trust={} ({} allowed key(s)), cooperation={} (heartbeat {}s, expiry {}s, {} seed(s))",
                config.id,
                config.enabled,
                config.multicast.enabled,
                config.broadcast.mode != super::config::BroadcastMode::Disabled,
                config.rendezvous.endpoints.len(),
                config.trust.policy.as_str(),
                config.trust.allow.len(),
                config.cooperation.enabled,
                config.cooperation.heartbeat_seconds,
                config.cooperation.expiry_seconds,
                config.cooperation.seeds.len()
            ),
        )),
    }

    // The transport: how each declared hub and seed would be reached, and which the client
    // refuses to dial.
    if let Some(Ok(config)) = &declaration {
        checks.push(transport_check(config));
    }

    // The identity: where it lives, and whether what is there loads.
    let identity = match default_identity_path() {
        None => {
            checks.push(DoctorCheck::fail(
                "identity",
                "no HOME and no XDG_STATE_HOME: this process has nowhere to keep a node identity",
                "the mesh cannot activate: a node without a key cannot be told apart from an impostor",
                "run the server with HOME or XDG_STATE_HOME set",
            ));
            None
        }
        Some(path) if path.is_file() => match NodeIdentity::load_or_create(&path) {
            Ok(identity) => {
                checks.push(DoctorCheck::pass(
                    "identity",
                    format!("{} at {}", identity.public.node_id, path.display()),
                ));
                Some(identity)
            }
            Err(e) => {
                checks.push(DoctorCheck::fail(
                    "identity",
                    e.to_string(),
                    "the mesh cannot activate with a broken identity, and replacing it silently would make this machine a new node every peer distrusts",
                    "restore the file from a backup, or remove it deliberately — a new key is a new node, and every allowlist naming the old key must be updated",
                ));
                None
            }
        },
        Some(path) => {
            checks.push(DoctorCheck::pass(
                "identity",
                format!("absent; created at first activation at {}", path.display()),
            ));
            None
        }
    };

    // Trust: under an allowlist-shaped declaration, is this machine's own key listed? An
    // unlisted machine keeps the mesh closed (`manager::closed_to`), so this is the check
    // that names why and what to do.
    if let (Some(Ok(config)), Some(identity)) = (&declaration, &identity) {
        if config.enabled && config.trust.policy != super::trust::TrustPolicy::Tofu {
            let listed = config.trust.allow.contains(&identity.public.public_key);
            checks.push(if listed {
                DoctorCheck::pass("trust", "this machine's key is on the allowlist")
            } else {
                DoctorCheck::fail(
                    "trust",
                    format!(
                        "this machine's key {} is not among the {} allowed",
                        identity.public.public_key,
                        config.trust.allow.len()
                    ),
                    "the mesh stays closed on this machine: it neither announces nor dials, and no other machine links to it",
                    "add the key above to trust.allow in the mesh declaration and commit it",
                )
            });
        }
    }

    // The repository's mesh identity: what links are matched on.
    if let Some(root) = root {
        let declared = declaration
            .as_ref()
            .and_then(|d| d.as_ref().ok())
            .and_then(|c| c.cooperation.repository.clone());
        checks.push(match super::repository::resolve(root, declared.as_deref()) {
            Ok(identity) => DoctorCheck::pass(
                "repository",
                format!(
                    "{} from {:?}: {}",
                    identity.id, identity.basis, identity.detail
                ),
            ),
            Err(e) => DoctorCheck::fail(
                "repository",
                e.to_string(),
                "cooperation stays off: without a repository identity no peer can be matched to this repository",
                "declare cooperation.repository in the mesh declaration, or fetch the full history (git fetch --unshallow)",
            ),
        });
    }

    // A UDP socket at all.
    checks.push(match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) {
        Ok(socket) => DoctorCheck::pass(
            "udp",
            format!(
                "ephemeral bind ok ({})",
                socket
                    .local_addr()
                    .map(|a| a.to_string())
                    .unwrap_or_else(|_| "?".into())
            ),
        ),
        Err(e) => DoctorCheck::fail(
            "udp",
            format!("cannot bind an ephemeral UDP socket: {e}"),
            "multicast and broadcast discovery cannot run; seeds and rendezvous still can",
            "allow UDP for this process (a sandbox or a firewall is refusing it), or declare cooperation.seeds",
        ),
    });

    // Multicast capability, against the declared (or default) group.
    let group_text = declaration
        .as_ref()
        .and_then(|d| d.as_ref().ok())
        .map(|c| c.multicast.group.clone())
        .unwrap_or_else(|| super::config::DEFAULT_GROUP.into());
    checks.push(match multicast_probe(&group_text) {
        Ok(()) => DoctorCheck::pass(
            "multicast",
            format!("joined and left {group_text} on an ephemeral socket"),
        ),
        Err(e) => DoctorCheck::fail(
            "multicast",
            e.to_string(),
            "runtimes on this segment will not hear each other by multicast",
            "check the interface's multicast route, or declare cooperation.seeds or rendezvous endpoints instead",
        ),
    });

    // Broadcast capability.
    checks.push(
        match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|s| s.set_broadcast(true)) {
            Ok(()) => DoctorCheck::pass("broadcast", "the broadcast flag sets"),
            Err(e) => DoctorCheck::fail(
                "broadcast",
                format!("cannot enable broadcast: {e}"),
                "the broadcast fallback cannot run",
                "leave broadcast disabled and rely on multicast, seeds or rendezvous",
            ),
        },
    );

    // The discovery protocol, end to end in memory: sign, encode, parse, verify.
    checks.push(match protocol_probe() {
        Ok(detail) => DoctorCheck::pass("protocol", detail),
        Err(e) => DoctorCheck::fail(
            "protocol",
            e,
            "no advertisement this executable writes would verify anywhere",
            "this is a defect of the executable: reinstall it and report the detail",
        ),
    });

    // The link protocol, end to end in memory: a hello signed, verified, refused when
    // tampered — the handshake's own cryptography, with no peer.
    checks.push(match link_probe() {
        Ok(detail) => DoctorCheck::pass("link", detail),
        Err(e) => DoctorCheck::fail(
            "link",
            e,
            "no link this executable opens would be admitted anywhere",
            "this is a defect of the executable: reinstall it and report the detail",
        ),
    });

    // The host firewall: what the declaration implies this machine must admit, and whether
    // the host does. Every check above is a fact of the process; this one is a fact of the
    // host, and the one that was missing when a declared hub dropped every registration
    // at the kernel while the doctor said every check held.
    checks.push(firewall_check(&declaration));

    // The runtime: what the process's mesh runtime decided about the declaration, when
    // anything decided. Every check above says the machine could run a mesh; this one says
    // whether the server did.
    checks.push(runtime_check(&declaration, runtime));

    MeshDoctorReport {
        ok: checks.iter().all(|c| c.ok),
        checks,
    }
}

/// The `firewall` verdict: the admissions the declaration implies on this host, derived
/// by [`firewall::plan`] from the declaration and this machine's addresses, against what
/// the host's firewall says and what the kernel logged it dropping. It fails when a rule
/// is observed missing or when the kernel logged drops toward the mesh's ports in the
/// last five minutes; a firewall that cannot be asked without root, with nothing logged, holds —
/// an absence, not a verdict — and says how to ask as root.
fn firewall_check(declaration: &Option<Result<MeshConfig, MeshError>>) -> DoctorCheck {
    let config = declaration.as_ref().and_then(|d| d.as_ref().ok());
    let local: Vec<std::net::Ipv4Addr> = super::address::interfaces()
        .into_iter()
        .map(|(_, ip)| ip)
        .collect();
    firewall_verdict(&firewall::report(config, &local, None))
}

/// The `firewall` check of a report already built. Apart from [`firewall_check`] so that
/// the verdict is a function of the report alone: which firewall a machine runs, and
/// whether it admits the mesh, is a fact of that machine, and the failing verdict has to
/// be held on every machine, not only on one whose firewall happens to drop the mesh.
fn firewall_verdict(report: &firewall::FirewallReport) -> DoctorCheck {
    let detail = if report.plan.rules.is_empty() {
        report.verdict.clone()
    } else {
        format!(
            "{} ({}): needs {}; {}",
            report.backend.as_str(),
            report.platform,
            report
                .plan
                .rules
                .iter()
                .map(firewall::FirewallRule::label)
                .collect::<Vec<_>>()
                .join(", "),
            report.verdict
        )
    };
    if report.ok {
        DoctorCheck::pass("firewall", detail)
    } else {
        DoctorCheck::fail(
            "firewall",
            detail,
            "what the firewall drops never reaches the socket: a declared hub that drops registrations is a hub nobody can register with, and a machine that drops the multicast group hears no peer on its segment, while every other check holds",
            "run `majordomus mesh firewall` for the rules and the commands that admit them, and `sudo majordomus mesh firewall apply` to admit them",
        )
    }
}

/// What the declaration says about the mesh, as far as the `runtime` verdict needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Declared {
    /// No mesh-declaration object in the layer.
    Absent,
    /// An object that does not parse.
    Broken,
    /// `enabled: false`.
    Disabled,
    /// `enabled: true`.
    Enabled,
}

fn declared(declaration: &Option<Result<MeshConfig, MeshError>>) -> Declared {
    match declaration {
        None => Declared::Absent,
        Some(Err(_)) => Declared::Broken,
        Some(Ok(config)) if config.enabled => Declared::Enabled,
        Some(Ok(_)) => Declared::Disabled,
    }
}

/// The `runtime` verdict. `None` is a runtime nobody decided on — the command line's, a
/// test's — whose inactivity is an absence and never a failure. A decided runtime is
/// active (a degraded one names its failed providers, and fails only when no provider
/// runs at all), off as declared, off because there is nothing to activate, or off under
/// an enabled declaration, carrying the server's reason — a failure, except when the
/// runtime is closed to a key the declaration does not list, which the `trust` check
/// carries. Closed to a key the declaration in force *does* list, it fails again: the
/// server decided before the key was listed and has not read the change yet (I4572); it
/// opens at the next generation it reads (I4571).
/// The `runtime` verdict alone: what a server decided about the declaration, judged as
/// `mesh doctor` judges it. Health reads this one check rather than running the doctor's
/// probes, which open sockets.
///
/// ```
/// use majordomus_cli::mesh::doctor::runtime_verdict;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::manager::MeshRuntime;
/// use majordomus_cli::mesh::MeshConfig;
/// let enabled: MeshConfig = serde_json::from_value(serde_json::json!({
///     "schema": "mesh/v1", "kind": "mesh-declaration", "id": "x", "enabled": true })).unwrap();
/// let server = MeshRuntime::new();
/// server.decline("the node identity did not load");
/// assert!(!runtime_verdict(Some(Ok(enabled.clone())), Some(&server.status())).ok);
/// assert!(runtime_verdict(None, Some(&server.status())).ok, "no declaration, nothing owed");
///
/// // closed to an unlisted key: the trust check carries it, and this one holds
/// let identity = NodeIdentity::ephemeral().unwrap();
/// let key = identity.public.public_key.clone();
/// let closed = MeshRuntime::new();
/// closed.activate(&enabled, identity, vec![], vec![], "doc").unwrap();
/// assert!(runtime_verdict(Some(Ok(enabled.clone())), Some(&closed.status())).ok);
/// // the key listed since, the server still closed: stale, and the runtime check says so
/// let mut listed = enabled;
/// listed.trust.allow = vec![key];
/// let stale = runtime_verdict(Some(Ok(listed)), Some(&closed.status()));
/// assert!(!stale.ok && stale.remediation.unwrap().contains("majordomus serve stop"));
/// ```
pub fn runtime_verdict(
    declaration: Option<Result<MeshConfig, MeshError>>,
    runtime: Option<&MeshStatus>,
) -> DoctorCheck {
    runtime_check(&declaration, runtime)
}

/// The `runtime` check of a runtime closed to `why`'s key, under an enabled declaration.
/// Closed to a key the declaration in force does not open to, it holds: the `trust` check
/// fails with the key and the remedy, once. Closed to a key it does open to — listed since
/// the server decided, or a policy that no longer closes — it fails, because no other check
/// can: `trust` reads the declaration in force and passes, and the server announces nothing
/// although everything it obeys lets it (I4572).
fn closed_runtime_check(config: Option<&MeshConfig>, why: &str) -> DoctorCheck {
    let opened = config
        .zip(super::manager::closed_key(why))
        .and_then(|(config, key)| {
            super::manager::closed_to(config, key)
                .is_none()
                .then_some(key)
        });
    match opened {
        None => DoctorCheck::pass("runtime", why.to_string()),
        Some(key) => DoctorCheck::fail(
            "runtime",
            format!(
                "stale: the declaration in force now trusts this machine's key {key}, and this server's mesh is still closed, as it decided before the key was trusted — {why}"
            ),
            "this checkout's server announces nothing, hears nobody and links to no peer, while the declaration it obeys lets it: every other check holds and `mesh verify` finds no cooperation",
            "the server opens it when it next reads the repository (I4571); if it stays closed, restart it so that it decides again on the declaration in force: `majordomus serve stop && majordomus serve ensure`",
        ),
    }
}

fn runtime_check(
    declaration: &Option<Result<MeshConfig, MeshError>>,
    runtime: Option<&MeshStatus>,
) -> DoctorCheck {
    let declared = declared(declaration);
    let Some(status) = runtime else {
        return DoctorCheck::pass(
            "runtime",
            match declared {
                Declared::Enabled => {
                    "not decided in this process: the mesh lives in the shared server, and `majordomus mesh doctor` asks the server when one serves this checkout"
                }
                Declared::Disabled => {
                    "not decided in this process, and nothing to decide: the declaration is disabled"
                }
                Declared::Broken => {
                    "not decided in this process, and nothing to decide: the declaration does not parse"
                }
                Declared::Absent => {
                    "not decided in this process, and nothing to decide: the repository declares no mesh"
                }
            },
        );
    };
    let reason = status.reason.as_deref().unwrap_or("no reason recorded");
    let why = reason.strip_prefix("not active: ").unwrap_or(reason);
    if !status.active {
        return match declared {
            // closed by the trust list: the trust check carries the failure and the remedy,
            // unless the declaration in force has trusted the key since the server decided
            Declared::Enabled if why.starts_with("closed: ") => closed_runtime_check(
                declaration.as_ref().and_then(|d| d.as_ref().ok()),
                why,
            ),
            Declared::Enabled => DoctorCheck::fail(
                "runtime",
                format!("the declaration is enabled and this server's mesh is not active — {why}"),
                "this checkout's server announces nothing, hears nobody and links to no peer, while the committed declaration says the fleet sees it",
                "fix what the reason names, then restart the server (`majordomus serve stop && majordomus serve ensure`)",
            ),
            Declared::Disabled => DoctorCheck::pass("runtime", format!("off, as declared — {why}")),
            Declared::Broken => DoctorCheck::pass(
                "runtime",
                format!("off: the declaration does not parse, so nothing was activated — {why}"),
            ),
            Declared::Absent => DoctorCheck::pass(
                "runtime",
                format!("off: the repository declares no mesh — {why}"),
            ),
        };
    }
    let running = status
        .providers
        .iter()
        .filter(|p| matches!(p.state, MeshProviderState::Running))
        .count();
    let failed: Vec<String> = status
        .providers
        .iter()
        .filter(|p| matches!(p.state, MeshProviderState::Failed))
        .map(|p| format!("{} ({})", p.id, p.detail.as_deref().unwrap_or("no detail")))
        .collect();
    let node = status
        .identity
        .as_ref()
        .map(|i| i.node_id.to_string())
        .unwrap_or_else(|| "?".into());
    let mut detail = format!(
        "active as {node} since {}: {running} of {} provider(s) running; {} node(s) known, {} trusted, {} present",
        status.started_at.as_deref().unwrap_or("?"),
        status.providers.len(),
        status.tallies.nodes,
        status.tallies.trusted,
        status.tallies.present
    );
    if !failed.is_empty() {
        detail.push_str(&format!("; failed: {}", failed.join(", ")));
    }
    // A provider that failed beside one that runs is a degraded mesh, named and holding;
    // every declared transport failed is a mesh that hears nothing and is heard by nobody.
    if failed.is_empty() || running > 0 {
        DoctorCheck::pass("runtime", detail)
    } else {
        DoctorCheck::fail(
            "runtime",
            detail,
            "the mesh is active and every discovery transport it declares has failed: it hears nothing and is heard by nobody",
            "read each failed provider's detail (`majordomus mesh status`), fix what it names, then restart the server",
        )
    }
}

fn multicast_probe(group_text: &str) -> Result<(), MeshError> {
    let group: Ipv4Addr = group_text
        .parse()
        .map_err(|_| MeshError::Provider(format!("'{group_text}' is not an IPv4 group")))?;
    if !group.is_multicast() {
        return Err(MeshError::Provider(format!(
            "{group} is not a multicast address"
        )));
    }
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .map_err(|e| MeshError::Provider(format!("cannot bind: {e}")))?;
    socket
        .join_multicast_v4(&group, &Ipv4Addr::UNSPECIFIED)
        .map_err(|e| MeshError::Provider(format!("cannot join {group}: {e}")))?;
    let _ = socket.leave_multicast_v4(&group, &Ipv4Addr::UNSPECIFIED);
    Ok(())
}

fn protocol_probe() -> Result<String, String> {
    let identity = NodeIdentity::ephemeral().map_err(|e| e.to_string())?;
    let envelope = protocol::advertise_as(
        &identity,
        "0000000000000001",
        1,
        &["127.0.0.1:1".into()],
        &["http".into()],
        &[],
        "self-check",
    );
    let bytes = protocol::encode(&envelope).map_err(|e| e.to_string())?;
    let parsed = protocol::parse(&bytes).map_err(|r| format!("a fresh envelope refused: {r}"))?;
    if parsed.adv.node_id() != Some(identity.public.node_id.clone()) {
        return Err("the parsed envelope proves a different node".into());
    }
    Ok(format!(
        "sign → encode ({} bytes) → parse → verify, protocol {}",
        bytes.len(),
        protocol::PROTOCOL_VERSION
    ))
}

fn link_probe() -> Result<String, String> {
    use super::link::{sign, verify_signed, Domain, LINK_PROTOCOL_MAX, LINK_PROTOCOL_MIN};
    let identity = NodeIdentity::ephemeral().map_err(|e| e.to_string())?;
    let mut signed = sign(
        &identity,
        Domain::Hello,
        serde_json::json!({"probe": super::link::fresh_token()}),
    );
    if !verify_signed(&identity.public.public_key, Domain::Hello, &signed) {
        return Err("a fresh hello does not verify".into());
    }
    signed.body = serde_json::json!({"probe": "tampered"});
    if verify_signed(&identity.public.public_key, Domain::Hello, &signed) {
        return Err("a tampered hello verifies".into());
    }
    Ok(format!(
        "hello signed → verified → tampered copy refused, link protocol {LINK_PROTOCOL_MIN}..{LINK_PROTOCOL_MAX}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The relay check words every state of a relay, lists the links a relay carries, and
    /// fails only for a refusal a person fixes (I3189).
    #[test]
    fn the_relay_check_reads_every_relay_state_and_fails_only_what_a_person_fixes() {
        use super::super::cooperation::{LinkPath, LinkState, PeerView};
        use super::super::hub_relay::{RelayClientState, RelayHubLink};
        let link = |state, detail: Option<&str>| RelayHubLink {
            hub: "https://hub.example".into(),
            state,
            detail: detail.map(str::to_string),
            polls: 1,
            frames: 0,
            sent: 0,
        };
        let peer: PeerView = serde_json::from_value(serde_json::json!({
            "runtime": "aa-bb", "node": "aa", "instance": "i", "name": "n", "version": "v",
            "local": false, "trust": {"state": "observed"}, "protocol": 1, "features": [],
            "endpoints": [], "state": "connected", "outbound": true, "inbound": false,
            "failures": 0, "handshakes": 1, "reconnects": 0, "restarts": 0, "linked_at": "",
        }))
        .unwrap();
        let relayed = PeerView {
            path: LinkPath::Relay,
            relay: Some("https://hub.example".into()),
            state: LinkState::Connected,
            ..peer.clone()
        };
        let check = relay_check(
            &[
                link(RelayClientState::Connecting, None),
                link(RelayClientState::Unreachable, Some("connection refused")),
                link(
                    RelayClientState::Refused,
                    Some("relay https://hub.example: bound: full"),
                ),
            ],
            &[relayed, peer],
        );
        assert!(
            check.ok,
            "a full or unreachable relay is waited out: {}",
            check.detail
        );
        for word in [
            "connecting",
            "unreachable (1 poll(s), 0 frame(s) answered, 0 sent): connection refused",
            "refused",
            "1 link(s) through a relay: aa-bb via https://hub.example (connected)",
        ] {
            assert!(check.detail.contains(word), "{word}: {}", check.detail);
        }
        for why in ["untrusted", "signature", "stale"] {
            let detail = format!("relay https://hub.example: {why}: x");
            let check = relay_check(&[link(RelayClientState::Refused, Some(&detail))], &[]);
            assert!(!check.ok && check.remediation.is_some(), "{why}");
        }
        let no_detail = relay_check(&[link(RelayClientState::Refused, None)], &[]);
        assert!(no_detail.ok);
        let none = relay_check(&[], &[]);
        assert!(none.ok && none.detail.starts_with("no relay"));
    }

    /// A build host whose guard holds passes; one whose guard does not fails, naming every
    /// missing item in its detail, and says what it risks and how to reinstall the guard.
    #[test]
    fn the_build_host_check_passes_a_held_guard_and_names_what_a_broken_one_lacks() {
        use super::super::cache_provision::BuildHostObserved;
        let max_age = std::time::Duration::from_secs(15 * 60);
        let held = BuildHostObserved {
            guard_timer_active: true,
            observe_timer_active: true,
            ballast_present: true,
            state_age: Some(std::time::Duration::from_secs(60)),
            ..Default::default()
        };
        let pass = build_host_check(&held, max_age);
        assert_eq!(pass.check, "build_host");
        assert!(pass.ok, "{pass:?}");
        assert!(pass.remediation.is_none(), "{pass:?}");

        let broken = BuildHostObserved {
            ballast_present: false,
            missing_drop_ins: vec!["sshd".into()],
            ..held
        };
        let fail = build_host_check(&broken, max_age);
        assert_eq!(fail.check, "build_host");
        assert!(!fail.ok);
        assert_eq!(
            fail.detail,
            "the ballast is missing; the drop-in of sshd is missing"
        );
        assert!(
            fail.impact
                .as_deref()
                .is_some_and(|i| i.contains("incident 1")),
            "{fail:?}"
        );
        assert!(
            fail.remediation
                .as_deref()
                .is_some_and(|r| r.contains("mesh build-cache provision --apply")),
            "{fail:?}"
        );
    }

    #[test]
    fn the_runtime_verdict_judges_what_a_server_decided_about_the_declaration() {
        let enabled: MeshConfig = serde_json::from_value(serde_json::json!({
            "schema": "mesh/v1", "kind": "mesh-declaration", "id": "x", "enabled": true,
        }))
        .unwrap();
        let server = super::super::manager::MeshRuntime::new();
        server.decline("the node identity did not load");
        let declined = runtime_verdict(Some(Ok(enabled)), Some(&server.status()));
        assert_eq!(declined.check, "runtime");
        assert!(
            !declined.ok,
            "a declared mesh the server declined is owed: {declined:?}"
        );
        let undeclared = runtime_verdict(None, Some(&server.status()));
        assert!(
            undeclared.ok,
            "no declaration, nothing owed: {undeclared:?}"
        );
    }

    #[test]
    fn the_self_check_runs_without_a_declaration_and_without_a_network() {
        let report = doctor(None);
        let names: Vec<&str> = report.checks.iter().map(|c| c.check.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "declaration",
                "identity",
                "udp",
                "multicast",
                "broadcast",
                "protocol",
                "link",
                "firewall",
                "runtime"
            ]
        );
        for check in ["protocol", "link", "firewall", "runtime"] {
            let c = report.checks.iter().find(|c| c.check == check).unwrap();
            assert!(c.ok, "{}", c.detail);
        }
    }

    #[test]
    fn a_parsed_declaration_is_summarised_in_the_verdict() {
        let config: MeshConfig = serde_json::from_value(serde_json::json!({
            "schema": "mesh/v1", "kind": "mesh-declaration", "id": "docs", "enabled": true
        }))
        .unwrap();
        let report = doctor(Some(Ok(config)));
        let declaration = report
            .checks
            .iter()
            .find(|c| c.check == "declaration")
            .unwrap();
        assert!(declaration.ok);
        assert!(
            declaration.detail.contains("enabled=true"),
            "{}",
            declaration.detail
        );
        assert!(declaration.detail.contains("trust=deny_unknown"));
        assert!(declaration.detail.contains("cooperation=true"));
    }

    #[test]
    fn a_broken_declaration_is_one_failed_check_with_its_impact_and_remedy() {
        let report = doctor(Some(Err(MeshError::Config("bad".into()))));
        let declaration = report
            .checks
            .iter()
            .find(|c| c.check == "declaration")
            .unwrap();
        assert!(!declaration.ok);
        assert!(declaration.impact.is_some() && declaration.remediation.is_some());
        assert!(!report.ok);
    }

    #[test]
    fn a_repository_without_an_identity_is_named_with_the_remedy() {
        let dir = tempfile::tempdir().unwrap();
        assert!(std::process::Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success());
        let report = doctor_at(None, Some(dir.path()), None);
        let repository = report
            .checks
            .iter()
            .find(|c| c.check == "repository")
            .unwrap();
        assert!(!repository.ok, "an empty repository has no root commit");
        assert!(repository
            .remediation
            .as_deref()
            .unwrap_or_default()
            .contains("cooperation.repository"));
    }

    fn config(enabled: bool) -> MeshConfig {
        serde_json::from_value(serde_json::json!({
            "schema": "mesh/v1", "kind": "mesh-declaration", "id": "docs", "enabled": enabled
        }))
        .unwrap()
    }

    fn check<'a>(report: &'a MeshDoctorReport, name: &str) -> &'a DoctorCheck {
        report.checks.iter().find(|c| c.check == name).unwrap()
    }

    #[test]
    fn an_enabled_declaration_nobody_decided_on_is_an_absence_not_a_failure() {
        let report = doctor_at(Some(Ok(config(true))), None, None);
        let runtime = check(&report, "runtime");
        assert!(runtime.ok, "{}", runtime.detail);
        assert!(
            runtime.detail.starts_with("not decided in this process")
                && runtime.detail.contains("asks the server"),
            "{}",
            runtime.detail
        );
    }

    #[test]
    fn an_enabled_declaration_a_server_declined_fails_with_the_servers_reason_and_the_remedy() {
        let server = super::super::MeshRuntime::new();
        server.decline("the node identity did not load: permission denied");
        let report = doctor_at(Some(Ok(config(true))), None, Some(&server.status()));
        let runtime = check(&report, "runtime");
        assert!(!runtime.ok);
        assert_eq!(
            runtime.detail,
            "the declaration is enabled and this server's mesh is not active — the node identity did not load: permission denied"
        );
        assert!(runtime.impact.is_some());
        assert!(runtime
            .remediation
            .as_deref()
            .unwrap_or_default()
            .contains("majordomus serve ensure"));
        assert!(!report.ok);
    }

    /// A firewall report as [`firewall::report`] builds one, for a host this suite does
    /// not run on: ufw on Linux, asked `status`, with the multicast group the one rule an
    /// enabled declaration with no hub implies. The report is assembled from the module's
    /// own pure functions, so no firewall is asked and none is needed.
    fn firewall_report(declared: bool, status: &str) -> firewall::FirewallReport {
        let config = config(declared);
        let plan = firewall::plan(Some(&config), &[Ipv4Addr::new(10, 0, 0, 2)], None);
        let observation = firewall::judge_ufw(status, &plan);
        let ok = observation.state != firewall::FirewallObservationState::Missing;
        firewall::FirewallReport {
            ok,
            platform: "linux".into(),
            backend: firewall::Backend::Ufw,
            executable: None,
            commands: firewall::render(firewall::Backend::Ufw, &plan, None),
            plan,
            verdict: format!("what ufw said: {}", observation.detail),
            observation,
            window_seconds: firewall::BLOCK_WINDOW_SECONDS,
            blocked_recently: None,
        }
    }

    #[test]
    fn a_firewall_that_drops_the_mesh_fails_the_check_with_its_impact_and_the_command_to_run() {
        let dropping = firewall_report(true, "Status: active\n");
        let check = firewall_verdict(&dropping);
        assert_eq!(check.check, "firewall");
        assert!(!check.ok);
        assert_eq!(
            check.detail,
            "ufw (linux): needs udp/7741 to 239.255.77.77 from any; what ufw said: 1 of 1 rule(s) not admitted: udp/7741 to 239.255.77.77 from any"
        );
        let impact = check.impact.as_deref().unwrap_or_default();
        assert!(
            impact.contains("never reaches the socket") && impact.contains("every other check"),
            "{impact}"
        );
        let remedy = check.remediation.as_deref().unwrap_or_default();
        assert!(
            remedy.contains("`majordomus mesh firewall`")
                && remedy.contains("`sudo majordomus mesh firewall apply`"),
            "{remedy}"
        );
    }

    #[test]
    fn a_firewall_that_admits_the_mesh_holds_and_names_the_rules_it_was_asked_about() {
        let admitting = firewall_report(
            true,
            "Status: active\n239.255.77.77 7741/udp     ALLOW IN    Anywhere\n",
        );
        let check = firewall_verdict(&admitting);
        assert!(check.ok, "{}", check.detail);
        assert_eq!(
            check.detail,
            "ufw (linux): needs udp/7741 to 239.255.77.77 from any; what ufw said: every rule of the plan is admitted (1 rule(s))"
        );
        assert!(check.impact.is_none() && check.remediation.is_none());
    }

    #[test]
    fn a_mesh_that_needs_nothing_admitted_is_reported_by_the_verdict_alone() {
        // A disabled declaration derives no rule, so there is no backend and no rule to
        // name beside the verdict: the sentence is the whole detail.
        let nothing = firewall_report(false, "Status: active\n");
        assert!(nothing.plan.rules.is_empty());
        let check = firewall_verdict(&nothing);
        assert!(check.ok);
        assert_eq!(check.detail, nothing.verdict);
        // and the check the doctor runs on this host is that verdict over the real report
        let here = firewall_check(&Some(Ok(config(false))));
        assert!(here.ok, "{}", here.detail);
        assert!(
            here.detail.contains("needs no inbound admission"),
            "{}",
            here.detail
        );
    }

    #[test]
    fn a_disabled_declaration_a_server_declined_is_off_as_declared() {
        let server = super::super::MeshRuntime::new();
        server.decline("the mesh declaration is disabled");
        let report = doctor_at(Some(Ok(config(false))), None, Some(&server.status()));
        let runtime = check(&report, "runtime");
        assert!(runtime.ok, "{}", runtime.detail);
        assert_eq!(
            runtime.detail,
            "off, as declared — the mesh declaration is disabled"
        );
    }

    #[test]
    fn a_broken_or_absent_declaration_is_not_the_runtimes_failure() {
        let server = super::super::MeshRuntime::new();
        server.decline("the declaration does not parse: bad");
        let broken = doctor_at(
            Some(Err(MeshError::Config("bad".into()))),
            None,
            Some(&server.status()),
        );
        let runtime = check(&broken, "runtime");
        assert!(
            runtime.ok,
            "the declaration check carries that failure, once"
        );
        assert!(runtime
            .detail
            .starts_with("off: the declaration does not parse"));
        assert!(!check(&broken, "declaration").ok);
        let absent = doctor_at(None, None, None);
        assert!(check(&absent, "runtime")
            .detail
            .ends_with("the repository declares no mesh"));
    }

    #[test]
    fn a_server_that_activated_its_mesh_is_active_and_every_provider_failing_is_a_failure() {
        let server = super::super::MeshRuntime::new();
        let dir = tempfile::tempdir().unwrap();
        let identity = NodeIdentity::load_or_create(&dir.path().join("node.json")).unwrap();
        let mut quiet = config(true);
        quiet.multicast.enabled = false;
        quiet.trust.allow = vec![identity.public.public_key.clone()];
        quiet.tailscale.enabled = false;
        server
            .activate(&quiet, identity, vec![], vec![], "test")
            .unwrap();
        let mut status = server.status();
        server.stop();
        let active = doctor_at(Some(Ok(config(true))), None, Some(&status));
        let runtime = check(&active, "runtime");
        assert!(runtime.ok, "{}", runtime.detail);
        assert!(
            runtime.detail.starts_with("active as ")
                && runtime.detail.contains(": 0 of 0 provider(s) running;"),
            "{}",
            runtime.detail
        );
        status.providers.push(super::super::ProviderStatus {
            id: "udp_multicast".into(),
            state: MeshProviderState::Failed,
            detail: Some("address in use".into()),
            sent: 0,
            received: 0,
        });
        let deaf = doctor_at(Some(Ok(config(true))), None, Some(&status));
        let runtime = check(&deaf, "runtime");
        assert!(!runtime.ok);
        assert!(
            runtime
                .detail
                .contains("failed: udp_multicast (address in use)"),
            "{}",
            runtime.detail
        );
    }

    /// A server that decided on `config` under `identity`, its mesh closed when the
    /// declaration does not list the key. Nothing opens a socket: a closed runtime starts
    /// no provider.
    fn closed_server(config: &MeshConfig, identity: NodeIdentity) -> MeshStatus {
        let server = super::super::MeshRuntime::new();
        server
            .activate(config, identity, vec![], vec![], "test")
            .unwrap();
        let status = server.status();
        assert!(!status.active, "an unlisted key keeps the mesh closed");
        status
    }

    #[test]
    fn a_runtime_closed_to_a_key_the_declaration_does_not_list_is_the_trust_checks_failure() {
        let identity = NodeIdentity::ephemeral().unwrap();
        let mut unlisted = config(true);
        unlisted.trust.allow = vec!["cd".repeat(32)];
        let status = closed_server(&unlisted, identity);
        let report = doctor_at(Some(Ok(unlisted)), None, Some(&status));
        let runtime = check(&report, "runtime");
        assert!(runtime.ok, "the trust check carries it, once: {runtime:?}");
        assert!(runtime.detail.starts_with("closed: "), "{}", runtime.detail);
        assert!(runtime.remediation.is_none());
    }

    #[test]
    fn a_runtime_closed_to_a_key_the_declaration_now_lists_fails_naming_the_stale_server() {
        // I4572: the key was enrolled on the trunk after the server decided; the trust
        // check reads the declaration in force and passes, so this check is the one left
        let identity = NodeIdentity::ephemeral().unwrap();
        let key = identity.public.public_key.clone();
        let status = closed_server(&config(true), identity);
        let mut listed = config(true);
        listed.trust.allow = vec!["cd".repeat(32), key.clone()];
        let report = doctor_at(Some(Ok(listed.clone())), None, Some(&status));
        let runtime = check(&report, "runtime");
        assert!(!runtime.ok && !report.ok, "{runtime:?}");
        assert!(
            runtime.detail.starts_with("stale: ")
                && runtime.detail.contains(&key)
                && runtime.detail.contains("still closed"),
            "{}",
            runtime.detail
        );
        assert!(runtime.impact.is_some());
        assert_eq!(
            runtime.remediation.as_deref(),
            Some("the server opens it when it next reads the repository (I4571); if it stays closed, restart it so that it decides again on the declaration in force: `majordomus serve stop && majordomus serve ensure`")
        );
        // and health reads the same verdict through runtime_verdict
        let verdict = runtime_verdict(Some(Ok(listed)), Some(&status));
        assert!(!verdict.ok && verdict.detail == runtime.detail);
        // a policy that no longer closes on this ground opens to every key alike
        let mut tofu = config(true);
        tofu.trust.policy = super::super::trust::TrustPolicy::Tofu;
        assert!(!runtime_verdict(Some(Ok(tofu)), Some(&status)).ok);
        // a declaration disabled since is off, as declared, whatever the server decided
        assert!(runtime_verdict(Some(Ok(config(false))), Some(&status)).ok);
    }

    #[test]
    fn an_active_runtime_under_a_listing_declaration_holds_as_before() {
        let identity = NodeIdentity::ephemeral().unwrap();
        let mut listed = config(true);
        listed.multicast.enabled = false;
        listed.tailscale.enabled = false;
        listed.trust.allow = vec![identity.public.public_key.clone()];
        let server = super::super::MeshRuntime::new();
        server
            .activate(&listed, identity, vec![], vec![], "test")
            .unwrap();
        let status = server.status();
        server.stop();
        assert!(status.active);
        let verdict = runtime_verdict(Some(Ok(listed)), Some(&status));
        assert!(verdict.ok, "{}", verdict.detail);
        assert!(
            verdict.detail.starts_with("active as "),
            "{}",
            verdict.detail
        );
    }

    #[test]
    fn the_transport_check_counts_tls_and_private_cleartext_and_refuses_public_cleartext() {
        let declare = |endpoints: serde_json::Value, seeds: serde_json::Value| -> MeshConfig {
            serde_json::from_value(serde_json::json!({
                "schema": "mesh/v1", "kind": "mesh-declaration", "id": "x",
                "rendezvous": { "endpoints": endpoints }, "cooperation": { "seeds": seeds }
            }))
            .unwrap()
        };
        let none = transport_check(&declare(serde_json::json!([]), serde_json::json!([])));
        assert!(none.ok);
        assert_eq!(
            none.detail,
            "0 endpoint(s) over TLS, 0 in cleartext to loopback, private or overlay addresses"
        );
        let held = transport_check(&declare(
            serde_json::json!(["https://hub.example", "http://100.92.246.32:8791"]),
            serde_json::json!(["http://127.0.0.1:8742", "http://bad..name:8742"]),
        ));
        assert!(held.ok, "{}", held.detail);
        assert!(
            held.detail
                .starts_with("1 endpoint(s) over TLS, 2 in cleartext"),
            "{}",
            held.detail
        );
        assert!(
            held.detail
                .contains("not resolved here, judged again at every dial: http://bad..name:8742"),
            "{}",
            held.detail
        );
        let refused = transport_check(&declare(
            serde_json::json!(["http://192.168.1.2:8791", "http://203.0.113.5:8791"]),
            serde_json::json!(["http://198.51.100.7:8742"]),
        ));
        assert!(!refused.ok);
        assert!(
            refused
                .detail
                .contains("http://203.0.113.5:8791 was not dialed"),
            "{}",
            refused.detail
        );
        assert!(
            refused.detail.contains("198.51.100.7 is a public address"),
            "{}",
            refused.detail
        );
        assert!(
            !refused.detail.contains("192.168.1.2"),
            "{}",
            refused.detail
        );
        assert!(refused.remediation.unwrap().contains("https://"));
        // and the self-check carries it, right after the declaration it judges
        let report = doctor(Some(Ok(declare(
            serde_json::json!(["http://203.0.113.5:8791"]),
            serde_json::json!([]),
        ))));
        assert_eq!(report.checks[1].check, "transport");
        assert!(!report.ok);
    }
}
