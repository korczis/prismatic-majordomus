//! Why a node the mesh lists as trusted and present has no link from this runtime (I3835).
//!
//! Discovery and linking are two layers: the registry says who is out there and whether
//! the trust policy admits them, the cooperation table says who this runtime exchanges
//! events with. On 2026-10-21 the two disagreed in silence — `mesh nodes` listed a node as
//! trusted and present, and a review request aimed at its runtime answered a bare
//! `not_found` — so the holder of an exclusive claim could not be reached, and no surface
//! said why. This module is the one judgement that joins the layers: for a runtime that is
//! trusted, present and of this repository, yet unlinked, it names the reason the link is
//! absent, and every surface that names such a runtime — `mesh nodes`, `mesh peers`,
//! `mesh peer`, `mesh doctor`, and the refusal of a request aimed at it — says the same
//! reason in the same words.
//!
//! The judgement is a pure function of what the cooperation runtime has recorded
//! ([`Standing`]), so it is tested without a network and cannot drift between surfaces.
//!
//! ```
//! use majordomus_cli::mesh::unlinked::{judge, Standing, UnlinkedReason};
//!
//! // a trusted, present runtime this one dials, and nothing has been tried against yet
//! let due = Standing { target: true, dials: true, ..Standing::default() };
//! let (reason, detail) = judge(&due);
//! assert_eq!(reason, UnlinkedReason::NeverDialed);
//! assert!(detail.contains("heartbeat"), "{detail}");
//!
//! // one whose every endpoint refused the connection
//! let (reason, _) = judge(&Standing {
//!     unreachable: Some("127.0.0.1:9: connection refused".into()),
//!     ..due
//! });
//! assert_eq!(reason, UnlinkedReason::Unreachable);
//! ```

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::link::LinkRefusal;
use super::registry::Presence;
use super::trust::TrustState;

/// Why a trusted, present runtime of this repository is not linked from here. The variants
/// are ordered by how much evidence stands behind them: a reason lower in the list is
/// chosen only when nothing above it applies, so the same recorded facts always name the
/// same reason.
///
/// ```rust
/// use majordomus_cli::mesh::unlinked::UnlinkedReason;
///
/// // the order is the precedence: an expired link outranks a dial that is merely due
/// assert!(UnlinkedReason::LinkExpired < UnlinkedReason::NeverDialed);
/// assert_eq!(serde_json::to_value(UnlinkedReason::HelloRefused).unwrap(), "hello_refused");
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum UnlinkedReason {
    /// There was a link, and no exchange within the expiry ended it.
    LinkExpired,
    /// This runtime refused the peer's hello: the refusal names the rule.
    HelloRefused,
    /// A dial reached the peer and one side refused the welcome: the refusal names the rule.
    DialRefused,
    /// A dial was made and no endpoint answered.
    Unreachable,
    /// The record advertises no endpoint this runtime could reach: none at all, or
    /// loopback alone on another machine.
    NoReachableEndpoint,
    /// A version-1 advertisement: it names no runtime slot, so there is nothing to link.
    NoRuntimeSlot,
    /// The runtime is beyond the number of one node's runtimes this runtime dials.
    NotATarget,
    /// Its key sorts below this runtime's, so it is the one that dials; nothing has arrived.
    WaitingForItsDial,
    /// Discovered, and the dialer has not reached it yet.
    NeverDialed,
}

impl UnlinkedReason {
    /// The reason's wire word, as every surface prints it.
    ///
    /// ```rust
    /// use majordomus_cli::mesh::unlinked::UnlinkedReason;
    ///
    /// assert_eq!(UnlinkedReason::NoReachableEndpoint.as_str(), "no_reachable_endpoint");
    /// assert_eq!(UnlinkedReason::NeverDialed.as_str(), "never_dialed");
    /// ```
    pub fn as_str(&self) -> &'static str {
        match self {
            UnlinkedReason::LinkExpired => "link_expired",
            UnlinkedReason::HelloRefused => "hello_refused",
            UnlinkedReason::DialRefused => "dial_refused",
            UnlinkedReason::Unreachable => "unreachable",
            UnlinkedReason::NoReachableEndpoint => "no_reachable_endpoint",
            UnlinkedReason::NoRuntimeSlot => "no_runtime_slot",
            UnlinkedReason::NotATarget => "not_a_target",
            UnlinkedReason::WaitingForItsDial => "waiting_for_its_dial",
            UnlinkedReason::NeverDialed => "never_dialed",
        }
    }

    /// Whether the reason is a passing moment rather than a fault: a dial that is due, or a
    /// peer whose turn it is to dial. `mesh doctor` lists these and does not fail on them.
    ///
    /// ```rust
    /// use majordomus_cli::mesh::unlinked::UnlinkedReason;
    ///
    /// assert!(UnlinkedReason::NeverDialed.is_transient());
    /// assert!(UnlinkedReason::WaitingForItsDial.is_transient());
    /// assert!(!UnlinkedReason::DialRefused.is_transient(), "a refusal is a fault");
    /// ```
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            UnlinkedReason::NeverDialed | UnlinkedReason::WaitingForItsDial
        )
    }

    /// What to do about it, for the doctor's remediation.
    ///
    /// ```rust
    /// use majordomus_cli::mesh::unlinked::UnlinkedReason;
    ///
    /// assert!(UnlinkedReason::NoRuntimeSlot.remedy().contains("upgrade"));
    /// assert!(UnlinkedReason::NeverDialed.remedy().starts_with("nothing to do yet"));
    /// ```
    pub fn remedy(&self) -> &'static str {
        match self {
            UnlinkedReason::LinkExpired => "the peer stopped answering: is its server up, and does `mesh peers` there still list this runtime? the link is re-dialed within one expiry of it coming back",
            UnlinkedReason::HelloRefused => "read the refusal's code: untrusted means its key is not in trust.allow here; repository_mismatch means it serves another repository",
            UnlinkedReason::DialRefused => "read the refusal's code: untrusted means this machine's key is not in the peer's trust.allow (`majordomus mesh enrol` there, commit, and its server retrusts); protocol_unsupported means one executable is older",
            UnlinkedReason::Unreachable => "no advertised endpoint answered: the peer listens on loopback, a firewall drops the port (`majordomus mesh firewall` there), or the address it advertises is not routable from here",
            UnlinkedReason::NoReachableEndpoint => "the peer advertises no address this machine can dial: serve it beyond loopback (`majordomus serve --host 0.0.0.0`), or declare it in cooperation.seeds here",
            UnlinkedReason::NoRuntimeSlot => "the peer runs an executable older than discovery protocol 2: upgrade it",
            UnlinkedReason::NotATarget => "the peer's machine runs more servers than this runtime dials of one node; the ones it dials carry the same journal",
            UnlinkedReason::WaitingForItsDial => "nothing to do yet: the peer dials this runtime, and its dial is due within its heartbeat",
            UnlinkedReason::NeverDialed => "nothing to do yet: the dial is due within one heartbeat",
        }
    }
}

/// What this runtime has recorded about one trusted, present runtime it holds no link to:
/// the inputs of [`judge`], gathered under the cooperation table's lock and judged outside it.
///
/// ```rust
/// use majordomus_cli::mesh::unlinked::{judge, Standing, UnlinkedReason};
///
/// // nothing recorded at all: not a runtime this one dials
/// let nothing = Standing::default();
/// assert!(!nothing.target && !nothing.dials && nothing.expired.is_none());
/// assert_eq!(judge(&nothing).0, UnlinkedReason::NotATarget);
/// ```
#[derive(Debug, Clone, Default)]
pub struct Standing {
    /// The runtime had a link that expired: how long ago the last exchange was, and the
    /// last error the link recorded.
    pub expired: Option<(Option<u64>, Option<String>)>,
    /// A refusal recorded against the runtime, with the direction it was made in
    /// (`inbound`: this runtime refused its hello; `outbound`: the dial was refused).
    pub refused: Option<(String, LinkRefusal, String)>,
    /// A dial was made and no endpoint answered: the last transport error.
    pub unreachable: Option<String>,
    /// The record advertises no endpoint at all.
    pub no_endpoints: bool,
    /// The record advertises loopback alone, and the runtime is on another machine.
    pub loopback_only_remote: bool,
    /// The record names no runtime slot (a version-1 advertisement).
    pub no_runtime_slot: bool,
    /// The runtime is one this runtime dials by the registry's rule.
    pub target: bool,
    /// Whether this runtime is the side that dials, by the pair's key order.
    pub dials: bool,
}

/// The reason a runtime in `standing` is unlinked, and the detail a person reads beside it.
///
/// ```rust
/// use majordomus_cli::mesh::unlinked::{judge, Standing, UnlinkedReason};
///
/// // an expired link outranks every other fact recorded beside it
/// let (reason, detail) = judge(&Standing {
///     expired: Some((Some(42_000), Some("timed out".into()))),
///     unreachable: Some("connection refused".into()),
///     target: true,
///     dials: true,
///     ..Standing::default()
/// });
/// assert_eq!(reason, UnlinkedReason::LinkExpired);
/// assert_eq!(detail, "the link expired: last exchange 42s ago; last error: timed out");
///
/// // a target whose key sorts below this runtime's is the side that dials
/// let (reason, _) = judge(&Standing { target: true, ..Standing::default() });
/// assert_eq!(reason, UnlinkedReason::WaitingForItsDial);
/// ```
pub fn judge(standing: &Standing) -> (UnlinkedReason, String) {
    if let Some((age, error)) = &standing.expired {
        let since = age
            .map(|ms| format!("{:.0}s ago", ms as f64 / 1000.0))
            .unwrap_or_else(|| "with no exchange recorded".into());
        let error = error
            .as_deref()
            .map(|e| format!("; last error: {e}"))
            .unwrap_or_default();
        return (
            UnlinkedReason::LinkExpired,
            format!("the link expired: last exchange {since}{error}"),
        );
    }
    if let Some((direction, refusal, at)) = &standing.refused {
        return if direction == "inbound" {
            (
                UnlinkedReason::HelloRefused,
                format!(
                    "this runtime refused its hello at {at}: {}: {}",
                    refusal.code.as_str(),
                    refusal.detail
                ),
            )
        } else {
            (
                UnlinkedReason::DialRefused,
                format!(
                    "the dial at {at} was refused: {}: {}",
                    refusal.code.as_str(),
                    refusal.detail
                ),
            )
        };
    }
    if let Some(error) = &standing.unreachable {
        return (
            UnlinkedReason::Unreachable,
            format!("dialed, and no endpoint answered: {error}"),
        );
    }
    if standing.no_runtime_slot {
        return (
            UnlinkedReason::NoRuntimeSlot,
            "advertised with discovery protocol 1, which names no runtime slot to link".into(),
        );
    }
    if standing.no_endpoints {
        return (
            UnlinkedReason::NoReachableEndpoint,
            "it advertises no endpoint".into(),
        );
    }
    if standing.loopback_only_remote {
        return (
            UnlinkedReason::NoReachableEndpoint,
            "it advertises loopback alone, which is not loopback on this machine".into(),
        );
    }
    if !standing.target {
        return (
            UnlinkedReason::NotATarget,
            format!(
                "beyond the {} runtimes of its node this runtime dials",
                super::cooperation::MAX_TARGETS_PER_NODE
            ),
        );
    }
    if !standing.dials {
        return (
            UnlinkedReason::WaitingForItsDial,
            "its key sorts below this runtime's, so it dials here, and nothing has arrived from it yet".into(),
        );
    }
    (
        UnlinkedReason::NeverDialed,
        "discovered, and not dialed yet: the dial is due within one heartbeat".into(),
    )
}

/// One trusted, present runtime of this repository that this runtime holds no link to, with
/// the reason: what `mesh nodes`, `mesh peers`, `mesh peer` and `mesh doctor` list, and what
/// a request aimed at it is refused with.
///
/// ```rust
/// use majordomus_cli::mesh::registry::Presence;
/// use majordomus_cli::mesh::trust::TrustState;
/// use majordomus_cli::mesh::unlinked::{UnlinkedReason, UnlinkedView};
///
/// let view = UnlinkedView {
///     runtime: "5d81b5c94b02767fc07b181613a7fc71-b10f19aa2cd888a6".into(),
///     node: "5d81b5c94b02767fc07b181613a7fc71".into(),
///     name: "mbp".into(),
///     version: "1.5.0".into(),
///     trust: TrustState::Trusted("allowlist".into()),
///     presence: Presence::Present,
///     endpoints: vec!["10.0.0.7:8741".into()],
///     last_seen: "2026-10-21T21:49:55Z".into(),
///     reason: UnlinkedReason::Unreachable,
///     detail: "dialed, and no endpoint answered: connection refused".into(),
/// };
/// assert_eq!(serde_json::to_value(&view).unwrap()["reason"], "unreachable");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct UnlinkedView {
    /// `<node>-<runtime>`: the runtime's durable identity.
    pub runtime: String,
    /// The node (machine key digest).
    pub node: String,
    /// The node's display name, as it advertised.
    pub name: String,
    /// The executable version it advertised.
    pub version: String,
    /// The trust verdict the registry holds for its key: always trusted here, by definition.
    pub trust: TrustState,
    /// Whether it is answering now: always present here, by definition.
    pub presence: Presence,
    /// The endpoints it advertised.
    pub endpoints: Vec<String>,
    /// When discovery last saw it, RFC 3339.
    pub last_seen: String,
    /// Why there is no link.
    pub reason: UnlinkedReason,
    /// The reason, in words a person reads: what was tried, when, and what answered.
    pub detail: String,
}

impl UnlinkedView {
    /// The refusal a request aimed at this runtime carries: the runtime, its node, that it is
    /// present and trusted, and why it is unlinked — never a bare `not_found`.
    ///
    /// ```rust
    /// # use majordomus_cli::mesh::registry::Presence;
    /// # use majordomus_cli::mesh::trust::TrustState;
    /// use majordomus_cli::mesh::unlinked::{UnlinkedReason, UnlinkedView};
    ///
    /// # let view = UnlinkedView {
    /// #     runtime: "5d81b5c94b02767fc07b181613a7fc71-b10f19aa2cd888a6".into(),
    /// #     node: "5d81b5c94b02767fc07b181613a7fc71".into(),
    /// #     name: "mbp".into(),
    /// #     version: "1.5.0".into(),
    /// #     trust: TrustState::Trusted("allowlist".into()),
    /// #     presence: Presence::Present,
    /// #     endpoints: vec!["10.0.0.7:8741".into()],
    /// #     last_seen: "2026-10-21T21:49:55Z".into(),
    /// #     reason: UnlinkedReason::Unreachable,
    /// #     detail: "dialed, and no endpoint answered: connection refused".into(),
    /// # };
    /// assert_eq!(
    ///     view.refusal(),
    ///     "no linked peer 5d81b5c94b02767fc07b181613a7fc71-b10f19aa2cd888a6: mbp on node \
    ///      5d81b5c94b02767fc07b181613a7fc71 is present and trusted but unlinked — \
    ///      unreachable: dialed, and no endpoint answered: connection refused"
    /// );
    /// ```
    pub fn refusal(&self) -> String {
        format!(
            "no linked peer {}: {} on node {} is present and trusted but unlinked — {}: {}",
            self.runtime,
            self.name,
            self.node,
            self.reason.as_str(),
            self.detail
        )
    }

    /// One line, as the command line lists it.
    ///
    /// ```rust
    /// # use majordomus_cli::mesh::registry::Presence;
    /// # use majordomus_cli::mesh::trust::TrustState;
    /// use majordomus_cli::mesh::unlinked::{UnlinkedReason, UnlinkedView};
    ///
    /// # let view = UnlinkedView {
    /// #     runtime: "5d81b5c94b02767fc07b181613a7fc71-b10f19aa2cd888a6".into(),
    /// #     node: "5d81b5c94b02767fc07b181613a7fc71".into(),
    /// #     name: "mbp".into(),
    /// #     version: "1.5.0".into(),
    /// #     trust: TrustState::Trusted("allowlist".into()),
    /// #     presence: Presence::Present,
    /// #     endpoints: vec![],
    /// #     last_seen: "2026-10-21T21:49:55Z".into(),
    /// #     reason: UnlinkedReason::NoReachableEndpoint,
    /// #     detail: "it advertises no endpoint".into(),
    /// # };
    /// assert_eq!(
    ///     view.line(),
    ///     "5d81b5c94b02767fc07b181613a7fc71-b10f19aa2cd888a6 mbp present, trusted, unlinked — \
    ///      no_reachable_endpoint: it advertises no endpoint"
    /// );
    /// ```
    pub fn line(&self) -> String {
        format!(
            "{} {} present, trusted, unlinked — {}: {}",
            self.runtime,
            self.name,
            self.reason.as_str(),
            self.detail
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::link::RefusalCode;

    #[test]
    fn the_reason_with_the_most_evidence_wins_in_the_declared_order() {
        let mut standing = Standing {
            expired: Some((Some(42_000), Some("timed out".into()))),
            refused: Some((
                "outbound".into(),
                LinkRefusal::new(RefusalCode::Untrusted, "not trusted there"),
                "2026-10-21T21:49:55Z".into(),
            )),
            unreachable: Some("nobody there".into()),
            no_endpoints: true,
            loopback_only_remote: true,
            no_runtime_slot: true,
            target: false,
            dials: false,
        };
        let expect = |standing: &Standing, reason: UnlinkedReason, word: &str| {
            let (judged, detail) = judge(standing);
            assert_eq!(judged, reason);
            assert!(detail.contains(word), "{reason:?}: {detail}");
            assert_eq!(serde_json::to_value(reason).unwrap(), reason.as_str());
        };
        expect(
            &standing,
            UnlinkedReason::LinkExpired,
            "42s ago; last error: timed out",
        );
        standing.expired = None;
        expect(
            &standing,
            UnlinkedReason::DialRefused,
            "untrusted: not trusted there",
        );
        standing.refused.as_mut().unwrap().0 = "inbound".into();
        expect(
            &standing,
            UnlinkedReason::HelloRefused,
            "refused its hello at 2026-10-21T21:49:55Z",
        );
        standing.refused = None;
        expect(&standing, UnlinkedReason::Unreachable, "nobody there");
        standing.unreachable = None;
        expect(&standing, UnlinkedReason::NoRuntimeSlot, "protocol 1");
        standing.no_runtime_slot = false;
        expect(
            &standing,
            UnlinkedReason::NoReachableEndpoint,
            "no endpoint",
        );
        standing.no_endpoints = false;
        expect(
            &standing,
            UnlinkedReason::NoReachableEndpoint,
            "loopback alone",
        );
        standing.loopback_only_remote = false;
        expect(&standing, UnlinkedReason::NotATarget, "beyond the");
        standing.target = true;
        expect(
            &standing,
            UnlinkedReason::WaitingForItsDial,
            "it dials here",
        );
        standing.dials = true;
        expect(
            &standing,
            UnlinkedReason::NeverDialed,
            "within one heartbeat",
        );
    }

    #[test]
    fn only_a_due_dial_is_transient_and_every_reason_has_a_remedy() {
        let all = [
            UnlinkedReason::LinkExpired,
            UnlinkedReason::HelloRefused,
            UnlinkedReason::DialRefused,
            UnlinkedReason::Unreachable,
            UnlinkedReason::NoReachableEndpoint,
            UnlinkedReason::NoRuntimeSlot,
            UnlinkedReason::NotATarget,
            UnlinkedReason::WaitingForItsDial,
            UnlinkedReason::NeverDialed,
        ];
        for reason in all {
            assert!(!reason.remedy().is_empty());
            assert_eq!(
                reason.is_transient(),
                matches!(
                    reason,
                    UnlinkedReason::NeverDialed | UnlinkedReason::WaitingForItsDial
                )
            );
        }
    }

    #[test]
    fn the_refusal_names_the_runtime_the_node_and_the_reason() {
        let view = UnlinkedView {
            runtime: "5d81b5c94b02767fc07b181613a7fc71-b10f19aa2cd888a6".into(),
            node: "5d81b5c94b02767fc07b181613a7fc71".into(),
            name: "mbp".into(),
            version: "1.5.0".into(),
            trust: TrustState::Trusted("allowlist".into()),
            presence: Presence::Present,
            endpoints: vec!["127.0.0.1:8741".into()],
            last_seen: "2026-10-21T21:49:55Z".into(),
            reason: UnlinkedReason::NoReachableEndpoint,
            detail: "it advertises loopback alone, which is not loopback on this machine".into(),
        };
        let refusal = view.refusal();
        assert!(refusal.starts_with(
            "no linked peer 5d81b5c94b02767fc07b181613a7fc71-b10f19aa2cd888a6: mbp on node 5d81b5c94b02767fc07b181613a7fc71 is present and trusted but unlinked — no_reachable_endpoint: "
        ), "{refusal}");
        assert!(view
            .line()
            .contains("present, trusted, unlinked — no_reachable_endpoint"));
    }
}
