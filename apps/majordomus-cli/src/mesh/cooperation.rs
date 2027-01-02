//! Cooperation: the runtime that turns discovered, trusted runtimes of one repository into
//! linked peers and keeps their journal converged. It owns the one peer-link table, the
//! one journal of this runtime, the link handlers the HTTP surface answers, the dialers,
//! the heartbeat and the expiry — and the operations (sessions, claims, handovers,
//! reviews) every surface performs through it.
//!
//! The sequence one link goes through, and where each step is decided:
//!
//! ```text
//! candidate  a trusted registry record of the same repository, or a declared seed
//!    ↓
//! dial       hello → welcome  (link::)  signature, freshness, nonce, protocol,
//!                                        repository, self, trust — both directions
//!    ↓
//! connected  sync every heartbeat: marks + missing events, both ways, signed
//!    ↓        a failed round: degraded → unreachable (backoff, capped at the expiry)
//! expired    no exchange within the expiry: the link is dropped, the runtime's
//!    ↓        streams stop beating everywhere, its claims stop excluding
//! reconnect  the dialer says hello again; an unknown link id or a new instance is a
//!             re-handshake, never a second peer — the table is keyed by runtime
//! ```
//!
//! StreamLiveness has two layers and they are deliberately separate. A *link* is this runtime's
//! connection to one peer (connected, degraded, unreachable, expired). A *stream* is
//! alive while its beat keeps rising anywhere in the mesh — a runtime linked only through
//! a relay is still alive, and a runtime that crashed stops beating for everyone at once.
//! Claims follow streams, not links.
//!
//! The whole of it, two runtimes in one process. Only the socket is replaced: the
//! handshake, the signatures, the admission and the fold are the ones a LAN takes.
//!
//! ```
//! use std::collections::BTreeMap;
//! use std::sync::{Arc, Mutex, Weak};
//!
//! use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
//! use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
//! use majordomus_cli::mesh::identity::NodeIdentity;
//! use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
//! use majordomus_cli::mesh::link::{LinkReply, LinkTransport, Signed, HELLO_PATH};
//! use majordomus_cli::mesh::registry::MeshRegistry;
//! use majordomus_cli::mesh::repository::{of_root_commits, runtime_id};
//! use majordomus_cli::mesh::trust::TrustPolicy;
//!
//! #[derive(Default)]
//! struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
//!
//! impl LinkTransport for Net {
//!     fn post(&self, endpoint: &str, path: &str, m: &Signed) -> Result<LinkReply, String> {
//!         let peer = (self.0.lock().unwrap().get(endpoint).and_then(Weak::upgrade))
//!             .ok_or_else(|| format!("{endpoint}: nobody there"))?;
//!         Ok(if path == HELLO_PATH { peer.accept_hello(m) } else { peer.accept_sync(m) })
//!     }
//! }
//!
//! let net = Arc::new(Net::default());
//! let runtime = |endpoint: &str| {
//!     let c = Cooperation::new(CooperationSetup {
//!         identity: Arc::new(NodeIdentity::ephemeral().unwrap()),
//!         runtime: runtime_id(endpoint),
//!         repository: of_root_commits(&["root".into()]),
//!         endpoints: vec![endpoint.into()],
//!         version: "doc".into(),
//!         config: CooperationConfig::default(),
//!         trust: TrustConfig { policy: TrustPolicy::Tofu, allow: vec![] },
//!         journal_path: None,
//!         registry: Arc::new(MeshRegistry::new()),
//!         transport: Arc::clone(&net) as Arc<dyn LinkTransport>,
//!         board: None,
//!         checkout: CheckoutFacts::default(),
//!     })
//!     .unwrap();
//!     net.0.lock().unwrap().insert(endpoint.into(), Arc::downgrade(&c));
//!     c
//! };
//!
//! let (a, b) = (runtime("a:1"), runtime("b:1"));
//! let key = a.dial(&["b:1".into()]).expect("B welcomes A");
//! assert_eq!(key, b.runtime_key(), "the link is keyed by the peer's runtime");
//!
//! a.claim(&SessionInfo::named("s1", "cli"), vec!["apps".into()], None,
//!     ClaimMode::Exclusive, None).unwrap();
//! for _ in 0..2 {
//!     a.journal().beat_own();
//!     a.sync_with(&key).unwrap();
//! }
//! assert_eq!(b.state().claims.len(), 1, "the claim crossed the link");
//! assert_eq!(a.state().digest, b.state().digest, "one state, two runtimes");
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::config::{CooperationConfig, TrustConfig};
use super::identity::{node_id_of_key, NodeIdentity};
use super::journal::{
    ClaimMode, Durability, EventBody, HandoverBody, IngestReport, Journal, JournalTallies, Marks,
    MeshEvent, Rejection, SessionInfo, StreamId, StreamLiveness, HANDOVER_RETENTION,
};
use super::link::{
    fresh_token, negotiate, sign, verify_signed, Domain, Hello, LinkRefusal, LinkReply,
    LinkTransport, RefusalCode, RuntimeCard, Signed, SyncAnswer, SyncRequest, Welcome, FEATURES,
    HELLO_PATH, LINK_PROTOCOL_MAX, LINK_PROTOCOL_MIN, MAX_LINK_MESSAGE, MAX_LINK_SKEW_SECONDS,
    SYNC_EVENT_BUDGET, SYNC_PATH,
};
use super::records::{Admission, RecordConflict, RecordRefusal, RecordWrite, RecordWriteAnswer};
use super::registry::{MeshRegistry, NodeRecord, Presence};
use super::repository::MeshRepositoryIdentity;
use super::state::{
    admission_conflicts, fold, fold_with, scopes_meet, ClaimState, ClaimView, CooperationState,
    HandoverView,
};
use super::trust::{self, TrustState};

/// The most peers one runtime links to.
pub const MAX_PEERS: usize = 256;

/// The window session beats are counted over (I3990): an hour.
pub const SESSION_BEAT_WINDOW: Duration = Duration::from_secs(60 * 60);

/// How many sessions holding exclusive claims one runtime is sized to beat for at full rate
/// (I3990). A session beats at most once a quarter of its ttl, so one window holds at most
/// `ceil(window / (ttl / 4))` beats of it, and the runtime's limit per window is this many
/// times that — see [`session_beat_limit`]. A runtime whose exclusive holders outnumber it
/// stops writing beats until the window moves: their claims suspend, which frees scopes
/// rather than holding them, and it says so in the log and in `mesh doctor`. A total per run
/// that then wrote ttl 0 — the first version of this layer — turned the rule off in silence
/// after half an hour of a beater whose phase changed every second: the 5d incident again,
/// found by the review of 2026-10-23.
pub const SESSION_BEAT_SESSIONS: usize = 8;

/// The most session beats one runtime writes in one [`SESSION_BEAT_WINDOW`] for a progress
/// ttl of `ttl`: [`SESSION_BEAT_SESSIONS`] sessions, each at most once a quarter of the ttl.
///
/// ```
/// use std::time::Duration;
/// use majordomus_cli::mesh::cooperation::session_beat_limit;
/// // the default ten minutes: a beat every 150 s, 24 an hour, for eight sessions
/// assert_eq!(session_beat_limit(Duration::from_secs(600)), 8 * 24);
/// assert_eq!(session_beat_limit(Duration::from_secs(3600)), 8 * 4);
/// ```
pub fn session_beat_limit(ttl: Duration) -> usize {
    let interval = (ttl / 4).as_secs().max(1);
    let per_session = SESSION_BEAT_WINDOW.as_secs().div_ceil(interval);
    SESSION_BEAT_SESSIONS * per_session as usize
}

/// The reason a runtime gives when it releases a suspended exclusive claim at its holder's
/// next beat, because another session was admitted to its scope meanwhile (I3990).
pub const OVERTAKEN: &str =
    "suspended while its holder made no progress, and another session was admitted to its scope";

/// How long an expired peer stays listed before it leaves the table.
pub const PEER_RETENTION: Duration = Duration::from_secs(15 * 60);

/// The most hello nonces remembered for replay refusal.
const NONCE_CACHE: usize = 4096;

/// The stop check's slice while sleeping.
const SLICE: Duration = Duration::from_millis(100);

/// Everything one runtime needs before it can link to another, gathered in one place so
/// that the runtime never reaches for it later. Each field is a decision somebody else
/// already made — the declaration's policy, the checkout's identity, this process's key,
/// the socket to speak through — and passing them in is what lets a test replace any of
/// them without a fixture: a fake transport, an ephemeral key, a journal that never
/// touches the disk.
///
/// ```
/// use std::sync::Arc;
///
/// use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::link::HttpTransport;
/// use majordomus_cli::mesh::registry::MeshRegistry;
/// use majordomus_cli::mesh::repository::of_root_commits;
///
/// let setup = CooperationSetup {
///     identity: Arc::new(NodeIdentity::ephemeral().unwrap()),
///     runtime: "0000000000000001".into(),
///     repository: of_root_commits(&["root".into()]),
///     endpoints: vec!["127.0.0.1:9".into()],
///     version: "doc".into(),
///     config: CooperationConfig::default(),
///     trust: TrustConfig::default(),
///     journal_path: None,
///     registry: Arc::new(MeshRegistry::new()),
///     transport: Arc::new(HttpTransport),
///     board: None,
///     checkout: CheckoutFacts::default(),
/// };
///
/// let cooperation = Cooperation::new(setup).unwrap();
/// assert!(cooperation.runtime_key().ends_with("-0000000000000001"));
/// ```
pub struct CooperationSetup {
    /// This node's identity.
    pub identity: Arc<NodeIdentity>,
    /// This runtime's slot, 16 hex.
    pub runtime: String,
    /// The repository's mesh identity.
    pub repository: MeshRepositoryIdentity,
    /// Where this runtime answers.
    pub endpoints: Vec<String>,
    /// The executable version.
    pub version: String,
    /// The declaration's cooperation section.
    pub config: CooperationConfig,
    /// The declaration's trust section.
    pub trust: TrustConfig,
    /// Where the journal persists, when anywhere.
    pub journal_path: Option<PathBuf>,
    /// The discovery registry candidates come from.
    pub registry: Arc<MeshRegistry>,
    /// How link messages travel.
    pub transport: Arc<dyn LinkTransport>,
    /// The peer board of this process, projected into the journal every heartbeat: each
    /// attached session becomes a mesh session and each of its announcements an advisory
    /// claim, so a board announcement is visible on every linked runtime.
    pub board: Option<Arc<crate::peers::PeerBoard>>,
    /// Facts about this checkout the projected sessions carry.
    pub checkout: CheckoutFacts,
}

/// What the projected sessions say about the checkout they work in. Computed once at
/// start — branch and head are refreshed when a board session changes, never on a
/// heartbeat, so liveness never rescans the repository.
///
/// Both fields are optional because a runtime need not be in a checkout at all, and a
/// runtime that is says so once: the root is kept rather than the branch, so that a
/// session announced after a checkout moved carries where it is now and not where it was
/// when the process started.
///
/// ```
/// use majordomus_cli::mesh::cooperation::CheckoutFacts;
///
/// let unknown = CheckoutFacts::default();
/// assert!(unknown.root.is_none(), "a runtime outside a checkout claims no branch");
///
/// let here = CheckoutFacts { id: Some("c0ffee".into()), root: Some(".".into()) };
/// assert_eq!(here.id.as_deref(), Some("c0ffee"));
/// ```
#[derive(Debug, Clone, Default)]
pub struct CheckoutFacts {
    /// The checkout id (a digest).
    pub id: Option<String>,
    /// The checkout root, for reading the branch and the head when a session changes.
    pub root: Option<PathBuf>,
}

impl CheckoutFacts {
    fn git(&self, args: &[&str]) -> Option<String> {
        let root = self.root.as_ref()?;
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

#[derive(Default)]
struct Projected {
    info: SessionInfo,
    claims: BTreeMap<String, (String, Vec<String>, String)>,
}

/// A link's standing, from this runtime's side. It is a statement about a connection and
/// never about the peer: a runtime reachable only through a third party is `Expired` here
/// while its streams beat on everywhere, which is why claims follow streams and not this.
///
/// The variants are ordered by how far the link has fallen, so the worst link in a table
/// is the maximum and a reader never has to rank them by hand.
///
/// ```
/// use majordomus_cli::mesh::cooperation::LinkState;
///
/// let table = [LinkState::Connected, LinkState::Unreachable, LinkState::Degraded];
/// assert_eq!(table.iter().max(), Some(&LinkState::Unreachable), "the worst link shows");
/// assert_eq!(serde_json::to_value(LinkState::Connected).unwrap(), "connected");
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    /// Handshaking, or never yet exchanged.
    Connecting,
    /// An exchange within two heartbeats.
    Connected,
    /// Rounds are failing; the last exchange is under half the expiry old.
    Degraded,
    /// The last exchange is over half the expiry old; the link is about to expire.
    Unreachable,
    /// No exchange within the expiry: the link is dropped and will be re-dialed.
    Expired,
}

#[derive(Clone)]
struct Outbound {
    link: String,
    endpoint: String,
    /// The instance of the peer that welcomed this link: a runtime that runs as two
    /// processes answers one dialed endpoint from one of them (I3606).
    instance: String,
    /// The last exchange on this link, for the reason an [`Inbound`] keeps its own: the
    /// peer's `last_exchange` is refreshed by every instance of the runtime, so it cannot say
    /// that the dialed one stopped (I3606).
    last_exchange: Instant,
    counter: u64,
    remote_marks: Marks,
    /// What this runtime did with the events of the last round's answer: what
    /// [`Cooperation::verify`] reads to tell a round that carried nothing from one whose every
    /// event was refused.
    last_round: IngestReport,
}

#[derive(Clone)]
struct Inbound {
    link: String,
    counter: u64,
    /// The timestamp of the hello that made this link: an older hello cannot replace it.
    hello_ts: u64,
    /// Where the instance that said the hello answers, from its card.
    endpoints: Vec<String>,
    /// The last exchange on this link: what tells an instance that still beats from one
    /// that stopped while another instance of its runtime goes on (I3606).
    last_exchange: Instant,
}

struct PeerLink {
    card: RuntimeCard,
    trust: TrustState,
    proto: u32,
    outbound: Option<Outbound>,
    /// One inbound link per live instance of the peer's runtime, keyed by instance. One
    /// runtime is one checkout's server, so there is one entry — unless two processes serve
    /// that checkout at once, and then each keeps its own link instead of evicting the
    /// other's at every heartbeat (I3606).
    inbound: BTreeMap<String, Inbound>,
    last_exchange: Option<Instant>,
    linked_at: String,
    rtt: Option<Duration>,
    failures: u32,
    last_error: Option<String>,
    handshakes: u64,
    reconnects: u64,
    restarts: u64,
    expired: bool,
}

impl PeerLink {
    /// The instances of this peer's runtime that exchanged with this runtime within
    /// `expiry`, apart from `except`: every inbound link's instance, and the instance the
    /// outbound link reaches. Empty for an expired peer, because expiring a peer drops
    /// every link it had.
    fn live_instances(&self, expiry: Duration, except: &str) -> BTreeSet<String> {
        let mut live: BTreeSet<String> = self
            .inbound
            .iter()
            .filter(|(_, inbound)| inbound.last_exchange.elapsed() <= expiry)
            .map(|(instance, _)| instance.clone())
            .collect();
        if let Some(out) = &self.outbound {
            if out.last_exchange.elapsed() <= expiry {
                live.insert(out.instance.clone());
            }
        }
        live.remove(except);
        live
    }

    /// Has this runtime seen `instance` of the peer: its current card's, an inbound link's
    /// or the outbound link's?
    fn knows_instance(&self, instance: &str) -> bool {
        self.card.instance == instance
            || self.inbound.contains_key(instance)
            || self
                .outbound
                .as_ref()
                .is_some_and(|o| o.instance == instance)
    }

    /// Drop every inbound link, handing back their ids for the index.
    fn drop_inbound(&mut self) -> Vec<String> {
        std::mem::take(&mut self.inbound)
            .into_values()
            .map(|inbound| inbound.link)
            .collect()
    }
}

struct Refused {
    refusal: LinkRefusal,
    runtime: Option<String>,
    direction: &'static str,
    at: String,
}

#[derive(Default)]
struct Table {
    peers: BTreeMap<String, PeerLink>,
    /// Every inbound link this runtime issued: link id → (runtime key, instance).
    inbound_links: BTreeMap<String, (String, String)>,
    nonces: BTreeMap<(String, String), u64>,
    refused: BTreeMap<String, Refused>,
    workers: BTreeMap<String, Arc<AtomicBool>>,
}

#[derive(Default)]
struct Counters {
    handshakes_out: AtomicU64,
    handshakes_in: AtomicU64,
    dial_failures: AtomicU64,
    syncs_out: AtomicU64,
    syncs_failed: AtomicU64,
    syncs_in: AtomicU64,
    events_sent: AtomicU64,
    events_served: AtomicU64,
    reconnects: AtomicU64,
    restarts: AtomicU64,
    peers_expired: AtomicU64,
    claims_refused: AtomicU64,
    threads: AtomicU64,
    refused_in: Mutex<BTreeMap<RefusalCode, u64>>,
    refused_out: Mutex<BTreeMap<RefusalCode, u64>>,
}

/// One peer as every surface shows it: who it is, how this runtime reaches it, and what
/// the link has been through. The counters are carried per peer rather than only in the
/// totals because the question a person asks of a flapping mesh is which peer is flapping,
/// and `restarts` answers a different one from `reconnects` — a peer whose process keeps
/// dying, against a link that keeps dropping under a process that never did.
///
/// ```
/// # use std::collections::BTreeMap;
/// # use std::sync::{Arc, Mutex, Weak};
/// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// # use majordomus_cli::mesh::cooperation::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::{LinkReply, LinkTransport, Signed, HELLO_PATH};
/// # use majordomus_cli::mesh::registry::MeshRegistry;
/// # use majordomus_cli::mesh::repository::{of_root_commits, runtime_id};
/// # use majordomus_cli::mesh::trust::TrustPolicy;
/// # #[derive(Default)] struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
/// # impl LinkTransport for Net {
/// #   fn post(&self, e: &str, p: &str, m: &Signed) -> Result<LinkReply, String> {
/// #     let peer = (self.0.lock().unwrap().get(e).and_then(Weak::upgrade))
/// #         .ok_or_else(|| format!("{e}: nobody there"))?;
/// #     Ok(if p == HELLO_PATH { peer.accept_hello(m) } else { peer.accept_sync(m) }) } }
/// # let net = Arc::new(Net::default());
/// # let runtime = |endpoint: &str| { let c = Cooperation::new(CooperationSetup {
/// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: runtime_id(endpoint),
/// #     repository: of_root_commits(&["root".into()]), endpoints: vec![endpoint.into()],
/// #     version: "doc".into(), config: CooperationConfig::default(),
/// #     trust: TrustConfig { policy: TrustPolicy::Tofu, allow: vec![] }, journal_path: None,
/// #     registry: Arc::new(MeshRegistry::new()),
/// #     transport: Arc::clone(&net) as Arc<dyn LinkTransport>, board: None,
/// #     checkout: CheckoutFacts::default() }).unwrap();
/// #   net.0.lock().unwrap().insert(endpoint.into(), Arc::downgrade(&c)); c };
/// # let (a, b) = (runtime("a:1"), runtime("b:1"));
/// a.dial(&["b:1".into()]).unwrap();
///
/// let peer: &PeerView = &a.peers()[0];
/// assert_eq!(peer.runtime, b.runtime_key(), "the durable identity, not the endpoint");
/// assert!(peer.outbound, "this runtime dials it");
/// assert_eq!(peer.handshakes, 1);
/// assert_eq!(peer.restarts, 0, "the peer's process has not died under the link");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PeerView {
    /// `<node>-<runtime>`: the peer's durable identity.
    pub runtime: String,
    /// The node (machine key digest).
    pub node: String,
    /// The current instance.
    pub instance: String,
    /// The node's display name.
    pub name: String,
    /// The executable version.
    pub version: String,
    /// Whether the peer runs on this machine (the same node key).
    pub local: bool,
    /// The trust verdict the link was admitted under.
    pub trust: TrustState,
    /// The negotiated link protocol.
    pub protocol: u32,
    /// The link features the peer carries.
    pub features: Vec<String>,
    /// Where the peer answers.
    pub endpoints: Vec<String>,
    /// The link's standing.
    pub state: LinkState,
    /// Whether this runtime dials the peer.
    pub outbound: bool,
    /// Whether the peer dials this runtime.
    pub inbound: bool,
    /// The endpoint this runtime dials, when it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// Milliseconds since the last successful exchange in either direction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_exchange_ms: Option<u64>,
    /// The last round trip, milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_ms: Option<u64>,
    /// Consecutive failed rounds.
    pub failures: u32,
    /// The last failure, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// Handshakes completed with this peer.
    pub handshakes: u64,
    /// Handshakes after an expiry or a dropped link.
    pub reconnects: u64,
    /// New instances of the peer seen (its process restarted).
    pub restarts: u64,
    /// When the current link was established, RFC 3339.
    pub linked_at: String,
    /// Every instance of the peer's runtime this runtime holds a link with, in order. One
    /// runtime is one checkout's server, so this names one instance; two name two processes
    /// serving that checkout at once, each with the endpoints it answers on (I3606).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instances: Vec<InstanceView>,
}

/// One live instance of a peer's runtime: the process, and how this runtime is linked to it.
///
/// ```
/// use majordomus_cli::mesh::cooperation::InstanceView;
/// let one = InstanceView { instance: "i1".into(), endpoints: vec!["h:1".into()], inbound: true, outbound: false };
/// assert_eq!(serde_json::to_value(&one).unwrap()["endpoints"][0], "h:1");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InstanceView {
    /// The instance: one run of the runtime's server.
    pub instance: String,
    /// Where that process answers, from its card.
    pub endpoints: Vec<String>,
    /// Whether it dials this runtime.
    pub inbound: bool,
    /// Whether this runtime's outbound link reaches it.
    pub outbound: bool,
}

/// A runtime that more than one live process speaks for: the runtime, and each instance with
/// its endpoints. One checkout should run one server (runtime-lifecycle), so `mesh doctor`
/// fails while any is listed (I3606).
///
/// ```
/// use majordomus_cli::mesh::cooperation::{DoubledRuntime, InstanceView};
/// let d = DoubledRuntime { runtime: "n-r".into(), instances: vec![] };
/// assert!(d.instances.is_empty());
/// # let _ = InstanceView { instance: String::new(), endpoints: vec![], inbound: false, outbound: false };
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DoubledRuntime {
    /// `<node>-<runtime>`.
    pub runtime: String,
    /// Its live instances, in order.
    pub instances: Vec<InstanceView>,
}

/// A candidate that was refused, with the rule that refused it. A refusal is kept and
/// shown rather than logged and dropped, because the commonest mesh failure is a link that
/// never forms: a person who declared a seed and sees no peer needs the decision that was
/// made about it — the wrong repository, a key nobody allowed, a clock too far out — and
/// the direction says which side made it.
///
/// ```
/// # use std::collections::BTreeMap;
/// # use std::sync::{Arc, Mutex, Weak};
/// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// # use majordomus_cli::mesh::cooperation::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::{LinkReply, LinkTransport, RefusalCode, Signed, HELLO_PATH};
/// # use majordomus_cli::mesh::registry::MeshRegistry;
/// # use majordomus_cli::mesh::repository::{of_root_commits, runtime_id};
/// # use majordomus_cli::mesh::trust::TrustPolicy;
/// # #[derive(Default)] struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
/// # impl LinkTransport for Net {
/// #   fn post(&self, e: &str, p: &str, m: &Signed) -> Result<LinkReply, String> {
/// #     let peer = (self.0.lock().unwrap().get(e).and_then(Weak::upgrade))
/// #         .ok_or_else(|| format!("{e}: nobody there"))?;
/// #     Ok(if p == HELLO_PATH { peer.accept_hello(m) } else { peer.accept_sync(m) }) } }
/// # let net = Arc::new(Net::default());
/// # let runtime = |endpoint: &str, policy: TrustPolicy| {
/// #   let c = Cooperation::new(CooperationSetup {
/// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: runtime_id(endpoint),
/// #     repository: of_root_commits(&["root".into()]), endpoints: vec![endpoint.into()],
/// #     version: "doc".into(), config: CooperationConfig::default(),
/// #     trust: TrustConfig { policy, allow: vec![] }, journal_path: None,
/// #     registry: Arc::new(MeshRegistry::new()),
/// #     transport: Arc::clone(&net) as Arc<dyn LinkTransport>, board: None,
/// #     checkout: CheckoutFacts::default() }).unwrap();
/// #   net.0.lock().unwrap().insert(endpoint.into(), Arc::downgrade(&c)); c };
/// # let a = runtime("a:1", TrustPolicy::Tofu);
/// # let strict = runtime("s:1", TrustPolicy::DenyUnknown);
/// a.dial(&["s:1".into()]).expect_err("reachable, and not trusted");
///
/// let refused: &RefusedView = &strict.status().refused[0];
/// assert_eq!(refused.refusal.code, RefusalCode::Untrusted);
/// assert_eq!(refused.direction, "inbound", "this runtime refused the hello");
/// assert_eq!(refused.runtime.as_deref(), Some(a.runtime_key()));
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RefusedView {
    /// The endpoint dialed, or `inbound:<runtime>` for a refused hello.
    pub endpoint: String,
    /// `outbound` (this runtime refused the peer's welcome, or the peer refused this
    /// hello) or `inbound` (this runtime refused the peer's hello).
    pub direction: String,
    /// The peer's runtime key, when its card said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    /// The refusal.
    pub refusal: LinkRefusal,
    /// When, RFC 3339.
    pub at: String,
}

/// The link and replication counters since start: what this runtime did, not what it
/// holds. They are monotonic and never reset, so two readings a minute apart are a rate —
/// which is the only way to tell a mesh that is working from one that is retrying, since
/// both show the same peers in the same states.
///
/// The counts are split by direction throughout (`handshakes_out` against
/// `handshakes_in`, `refused_in` against `refused_out`) because a runtime that refuses
/// everyone and one that everyone refuses need opposite remedies.
///
/// ```
/// # use std::collections::BTreeMap;
/// # use std::sync::{Arc, Mutex, Weak};
/// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// # use majordomus_cli::mesh::cooperation::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::{LinkReply, LinkTransport, Signed, HELLO_PATH};
/// # use majordomus_cli::mesh::registry::MeshRegistry;
/// # use majordomus_cli::mesh::repository::{of_root_commits, runtime_id};
/// # use majordomus_cli::mesh::trust::TrustPolicy;
/// # #[derive(Default)] struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
/// # impl LinkTransport for Net {
/// #   fn post(&self, e: &str, p: &str, m: &Signed) -> Result<LinkReply, String> {
/// #     let peer = (self.0.lock().unwrap().get(e).and_then(Weak::upgrade))
/// #         .ok_or_else(|| format!("{e}: nobody there"))?;
/// #     Ok(if p == HELLO_PATH { peer.accept_hello(m) } else { peer.accept_sync(m) }) } }
/// # let net = Arc::new(Net::default());
/// # let runtime = |endpoint: &str| { let c = Cooperation::new(CooperationSetup {
/// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: runtime_id(endpoint),
/// #     repository: of_root_commits(&["root".into()]), endpoints: vec![endpoint.into()],
/// #     version: "doc".into(), config: CooperationConfig::default(),
/// #     trust: TrustConfig { policy: TrustPolicy::Tofu, allow: vec![] }, journal_path: None,
/// #     registry: Arc::new(MeshRegistry::new()),
/// #     transport: Arc::clone(&net) as Arc<dyn LinkTransport>, board: None,
/// #     checkout: CheckoutFacts::default() }).unwrap();
/// #   net.0.lock().unwrap().insert(endpoint.into(), Arc::downgrade(&c)); c };
/// # let (a, b) = (runtime("a:1"), runtime("b:1"));
/// let key = a.dial(&["b:1".into()]).unwrap();
/// a.sync_with(&key).unwrap();
///
/// let dialer: CooperationCounters = a.status().counters;
/// let answerer = b.status().counters;
/// assert_eq!((dialer.handshakes_out, dialer.syncs_out), (1, 1));
/// assert_eq!((answerer.handshakes_in, answerer.syncs_in), (1, 1), "the other side of it");
/// assert_eq!(answerer.handshakes_out, 0, "B never dialed anybody");
/// ```
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct CooperationCounters {
    /// Handshakes this runtime completed as the dialer.
    pub handshakes_out: u64,
    /// Handshakes this runtime accepted.
    pub handshakes_in: u64,
    /// Dials that reached no endpoint.
    pub dial_failures: u64,
    /// Sync rounds this runtime completed as the dialer.
    pub syncs_out: u64,
    /// Sync rounds that failed in transport.
    pub syncs_failed: u64,
    /// Sync rounds this runtime answered.
    pub syncs_in: u64,
    /// Events pushed in sync requests.
    pub events_sent: u64,
    /// Events served in sync answers.
    pub events_served: u64,
    /// Re-handshakes after an expiry or a dropped link.
    pub reconnects: u64,
    /// Peer restarts observed.
    pub restarts: u64,
    /// Links expired.
    pub peers_expired: u64,
    /// Claims refused for a conflict.
    pub claims_refused: u64,
    /// Cooperation threads alive now.
    pub threads: u64,
    /// Hellos and syncs this runtime refused, by code.
    pub refused_in: BTreeMap<RefusalCode, u64>,
    /// Refusals this runtime received or applied to a welcome, by code.
    pub refused_out: BTreeMap<RefusalCode, u64>,
}

/// The whole cooperation runtime, as every surface reports it: the command line, the HTTP
/// surface and MCP all render this one value, so that a person and an agent asking the same
/// question of the same runtime are never told different things.
///
/// It answers in one reading the three questions a mesh raises — is this runtime
/// cooperating at all, what does it speak, and who is it linked to — and it stays
/// answerable when the answer is no: an inactive runtime still reports its protocol range
/// and the reason, rather than an absence the caller has to interpret.
///
/// ```
/// # use std::sync::Arc;
/// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::HttpTransport;
/// # use majordomus_cli::mesh::registry::MeshRegistry;
/// # use majordomus_cli::mesh::repository::of_root_commits;
/// # let cooperation = Cooperation::new(CooperationSetup {
/// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
/// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
/// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
/// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
/// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
/// # }).unwrap();
/// use majordomus_cli::mesh::cooperation::CooperationStatus;
///
/// let running: CooperationStatus = cooperation.status();
/// assert_eq!(running.runtime.as_deref(), Some(cooperation.runtime_key()));
/// assert!(running.peers.is_empty(), "nothing is dialed until something dials");
///
/// // and where there is no runtime at all, the same shape says why
/// let none = CooperationStatus::inactive("the mesh declaration is disabled");
/// assert_eq!(none.protocol, running.protocol, "still answerable about what it speaks");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CooperationStatus {
    /// Whether cooperation runs in this process.
    pub active: bool,
    /// Why not, when it does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// This runtime, `<node>-<runtime>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    /// This runtime's current stream.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<StreamId>,
    /// The repository identity links are matched on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<MeshRepositoryIdentity>,
    /// The link protocol range spoken.
    pub protocol: (u32, u32),
    /// The link features carried.
    pub features: Vec<String>,
    /// Seconds between heartbeats.
    pub heartbeat_seconds: u64,
    /// Seconds of silence before expiry.
    pub expiry_seconds: u64,
    /// Where this runtime answers.
    pub endpoints: Vec<String>,
    /// The declared seeds.
    pub seeds: Vec<String>,
    /// Every linked peer, by runtime key.
    pub peers: Vec<PeerView>,
    /// Candidates refused, by endpoint.
    pub refused: Vec<RefusedView>,
    /// Counters.
    pub counters: CooperationCounters,
    /// The journal's tallies.
    pub journal: JournalTallies,
    /// When cooperation started, RFC 3339.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
}

impl CooperationStatus {
    /// The status of a runtime where cooperation is not running, and why.
    ///
    /// The protocol range and the features are still filled in, because what this
    /// executable would speak is knowable without a runtime and a person comparing two
    /// machines needs it precisely when one of them is not cooperating.
    ///
    /// ```
    /// use majordomus_cli::mesh::cooperation::CooperationStatus;
    ///
    /// let status = CooperationStatus::inactive("no mesh declaration in this repository");
    /// assert!(!status.active);
    /// assert!(status.reason.unwrap().contains("no mesh declaration"), "never a bare false");
    /// assert!(!status.features.is_empty(), "what it would speak is known without a runtime");
    /// ```
    pub fn inactive(reason: &str) -> Self {
        CooperationStatus {
            active: false,
            reason: Some(reason.into()),
            runtime: None,
            stream: None,
            repository: None,
            protocol: (LINK_PROTOCOL_MIN, LINK_PROTOCOL_MAX),
            features: FEATURES.iter().map(|f| f.to_string()).collect(),
            heartbeat_seconds: 0,
            expiry_seconds: 0,
            endpoints: Vec::new(),
            seeds: Vec::new(),
            peers: Vec::new(),
            refused: Vec::new(),
            counters: CooperationCounters::default(),
            journal: JournalTallies::default(),
            started_at: None,
        }
    }
}

/// Why a cooperation operation did not happen. Every variant is a decision rather than a
/// fault: nothing here is a transport failure or a bug, so a caller that sees one has been
/// told something true about the mesh and should say it to its user rather than retry.
///
/// `Conflict` carries the claims it met instead of a message about them, because the
/// worker being refused needs the other side's scope, session and runtime to go and talk
/// to whoever holds it.
///
/// ```
/// # use std::sync::Arc;
/// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::HttpTransport;
/// # use majordomus_cli::mesh::registry::MeshRegistry;
/// # use majordomus_cli::mesh::repository::of_root_commits;
/// # let cooperation = Cooperation::new(CooperationSetup {
/// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
/// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
/// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
/// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
/// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
/// # }).unwrap();
/// use majordomus_cli::mesh::cooperation::CooperationError;
/// use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
///
/// let held = SessionInfo::named("s1", "cli");
/// cooperation.claim(&held, vec!["apps".into()], None, ClaimMode::Exclusive, None).unwrap();
///
/// let latecomer = SessionInfo::named("s2", "cli");
/// let refused = cooperation
///     .claim(&latecomer, vec!["apps/cli".into()], None, ClaimMode::Exclusive, None)
///     .unwrap_err();
/// match &refused {
///     CooperationError::Conflict(claims) => assert_eq!(claims[0].scope, ["apps"]),
///     other => panic!("expected a conflict, got {other}"),
/// }
/// assert!(refused.to_string().contains("apps"), "the message names what it met");
/// ```
#[derive(Debug, Clone, thiserror::Error)]
pub enum CooperationError {
    /// An exclusive claim meets live exclusive claims of other sessions.
    #[error("the scope is claimed: {}", .0.iter().map(|c| format!("{} ({})", c.key, c.scope.join(", "))).collect::<Vec<_>>().join("; "))]
    Conflict(Vec<ClaimView>),
    /// The operation needs something this runtime wrote, and this was written elsewhere.
    #[error("{0}")]
    NotOwn(String),
    /// Nothing by that name.
    #[error("{0}")]
    NotFound(String),
    /// The peer lacks a feature the operation needs.
    #[error("{0}")]
    FeatureUnsupported(String),
    /// Out of bounds.
    #[error("{0}")]
    Invalid(String),
    /// A record revision named a revision that is no longer current (I4665).
    #[error("{why}; the current revision of {record} is {current}")]
    StaleRevision {
        /// The record's key.
        record: String,
        /// Its current revision: what the next revision names.
        current: u32,
        /// Why the read revision is stale.
        why: String,
    },
    /// A record's scope lies outside the writing session's live claims (I4665).
    #[error("{0}")]
    OutOfScope(String),
    /// A write under an exclusive claim another session has since been admitted over: the
    /// text names the current holder and its epoch (I3174).
    #[error("{0}")]
    StaleEpoch(String),
    /// A retry key that already wrote other content (I4665).
    #[error("{0}")]
    IdempotencyConflict(String),
}

impl CooperationError {
    /// A record write's refusal as the error every cooperation surface maps (I4665).
    fn of_record(refusal: RecordRefusal) -> Self {
        match refusal {
            RecordRefusal::Invalid(m) => CooperationError::Invalid(m),
            RecordRefusal::OutOfScope(m) => CooperationError::OutOfScope(m),
            RecordRefusal::StaleEpoch(m) => CooperationError::StaleEpoch(m),
            RecordRefusal::NotOwn(m) => CooperationError::NotOwn(m),
            RecordRefusal::Stale {
                record,
                current,
                why,
            } => CooperationError::StaleRevision {
                record,
                current,
                why,
            },
            RecordRefusal::NotFound(m) => CooperationError::NotFound(m),
            RecordRefusal::IdempotencyConflict(m) => CooperationError::IdempotencyConflict(m),
        }
    }
}

/// One verification check: what was checked, whether it holds, the evidence, and — when
/// something is wrong or limited — the impact and what to do about it.
///
/// The impact and the remedy are carried with the verdict rather than left to whoever
/// renders it, so that a failing check is actionable wherever it is read — in a terminal,
/// in a JSON answer, or by an agent that has never seen the mesh before. A check that
/// holds carries neither, because there is nothing to do.
///
/// ```
/// # use std::sync::Arc;
/// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::HttpTransport;
/// # use majordomus_cli::mesh::registry::MeshRegistry;
/// # use majordomus_cli::mesh::repository::of_root_commits;
/// # let cooperation = Cooperation::new(CooperationSetup {
/// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
/// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
/// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
/// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
/// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
/// # }).unwrap();
/// use majordomus_cli::mesh::cooperation::MeshVerifyCheck;
///
/// let report = cooperation.verify();
/// let first: &MeshVerifyCheck = &report.checks[0];
/// assert_eq!(first.check, "cooperation");
/// assert!(first.detail.contains(cooperation.runtime_key()), "the evidence, not a verdict");
/// assert!(first.remediation.is_none(), "a check that holds asks for nothing");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MeshVerifyCheck {
    /// What was checked.
    pub check: String,
    /// Whether it holds.
    pub ok: bool,
    /// The evidence.
    pub detail: String,
    /// What the failure or limitation means for cooperation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impact: Option<String>,
    /// What to do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
}

/// What one sync round, run now rather than remembered, said about one peer. Verification
/// does not report the link's standing and stop there: it exchanges with the peer and says
/// whether the exchange worked and whether both sides ended holding the same marks, which
/// is the difference between a peer that answers and a peer that agrees.
///
/// `round_trip` and `converged` are optional because a peer this runtime does not dial is
/// not asked — an absent answer is not a failed one, and reporting `false` there would
/// make an inbound-only link look broken every time.
///
/// ```
/// # use std::collections::BTreeMap;
/// # use std::sync::{Arc, Mutex, Weak};
/// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// # use majordomus_cli::mesh::cooperation::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::{LinkReply, LinkTransport, Signed, HELLO_PATH};
/// # use majordomus_cli::mesh::registry::MeshRegistry;
/// # use majordomus_cli::mesh::repository::{of_root_commits, runtime_id};
/// # use majordomus_cli::mesh::trust::TrustPolicy;
/// # #[derive(Default)] struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
/// # impl LinkTransport for Net {
/// #   fn post(&self, e: &str, p: &str, m: &Signed) -> Result<LinkReply, String> {
/// #     let peer = (self.0.lock().unwrap().get(e).and_then(Weak::upgrade))
/// #         .ok_or_else(|| format!("{e}: nobody there"))?;
/// #     Ok(if p == HELLO_PATH { peer.accept_hello(m) } else { peer.accept_sync(m) }) } }
/// # let net = Arc::new(Net::default());
/// # let runtime = |endpoint: &str| { let c = Cooperation::new(CooperationSetup {
/// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: runtime_id(endpoint),
/// #     repository: of_root_commits(&["root".into()]), endpoints: vec![endpoint.into()],
/// #     version: "doc".into(), config: CooperationConfig::default(),
/// #     trust: TrustConfig { policy: TrustPolicy::Tofu, allow: vec![] }, journal_path: None,
/// #     registry: Arc::new(MeshRegistry::new()),
/// #     transport: Arc::clone(&net) as Arc<dyn LinkTransport>, board: None,
/// #     checkout: CheckoutFacts::default() }).unwrap();
/// #   net.0.lock().unwrap().insert(endpoint.into(), Arc::downgrade(&c)); c };
/// # let (a, b) = (runtime("a:1"), runtime("b:1"));
/// a.dial(&["b:1".into()]).unwrap();
///
/// let dialer: &PeerVerdict = &a.verify().peers[0];
/// assert_eq!(dialer.round_trip, Some(true), "asked, and answered");
///
/// let answerer = &b.verify().peers[0];
/// assert!(!answerer.dialed, "B does not dial A, so B asks nothing of it");
/// assert_eq!(answerer.round_trip, None, "and reports no verdict it did not earn");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PeerVerdict {
    /// The peer's runtime key.
    pub runtime: String,
    /// The link's standing after the round.
    pub state: LinkState,
    /// Whether this runtime dials the peer (and so ran a round with it now).
    pub dialed: bool,
    /// Whether the round succeeded; `None` when the peer dials this runtime instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_trip: Option<bool>,
    /// The round trip, milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_ms: Option<u64>,
    /// Whether both sides hold the same high-water mark of every stream after the round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converged: Option<bool>,
    /// What happened.
    pub detail: String,
}

/// What `mesh verify` found: the local checks, every peer's round, and the state digest
/// afterwards. The digest is what makes the report worth running on two machines — two
/// runtimes that print the same digest have the same sessions, claims, handovers and
/// reviews, and two that do not have something to reconcile, whatever their links say.
///
/// `ok` is the conjunction of everything below it, so a caller may act on the one field
/// and a person may read the rest to find out which part of it was false.
///
/// ```
/// # use std::sync::Arc;
/// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::HttpTransport;
/// # use majordomus_cli::mesh::registry::MeshRegistry;
/// # use majordomus_cli::mesh::repository::of_root_commits;
/// # let cooperation = Cooperation::new(CooperationSetup {
/// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
/// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
/// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
/// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
/// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
/// # }).unwrap();
/// use majordomus_cli::mesh::cooperation::MeshVerifyReport;
///
/// let report: MeshVerifyReport = cooperation.verify();
/// assert_eq!(report.runtime.as_deref(), Some(cooperation.runtime_key()));
/// assert_eq!(report.digest, Some(cooperation.state().digest), "what a peer is compared to");
/// assert_eq!(report.ok, report.checks.iter().all(|c| c.ok), "one field for every check");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MeshVerifyReport {
    /// Whether every check holds and every round succeeded.
    pub ok: bool,
    /// This runtime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    /// The checks, in the order they ran.
    pub checks: Vec<MeshVerifyCheck>,
    /// Every linked peer's verdict.
    pub peers: Vec<PeerVerdict>,
    /// The state digest after the rounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl MeshVerifyReport {
    /// The report of a runtime where cooperation does not run.
    ///
    /// Not running is a failing verification rather than an empty one: a person who asked
    /// whether the mesh works has been told no, and the single check carries the impact —
    /// nothing leaves or reaches this runtime — and the steps that would turn it on.
    ///
    /// ```
    /// use majordomus_cli::mesh::cooperation::MeshVerifyReport;
    ///
    /// let report = MeshVerifyReport::inactive("cooperation is disabled in the declaration");
    /// assert!(!report.ok, "a mesh that does not run has not been verified");
    /// let check = &report.checks[0];
    /// assert!(check.impact.is_some() && check.remediation.is_some(), "what it costs, and the fix");
    /// ```
    pub fn inactive(reason: &str) -> Self {
        MeshVerifyReport {
            ok: false,
            runtime: None,
            checks: vec![MeshVerifyCheck {
                check: "cooperation".into(),
                ok: false,
                detail: reason.into(),
                impact: Some("no session, claim, handover or review leaves or reaches this runtime".into()),
                remediation: Some("enable the mesh declaration (enabled: true), trust the peers' keys (trust.allow, from `majordomus mesh identity` on each machine), and restart the server: majordomus serve stop && majordomus serve ensure".into()),
            }],
            peers: Vec::new(),
            digest: None,
        }
    }
}

/// What an operation wrote, as its answer to the caller. Every mesh operation is an event
/// appended to this runtime's journal, and the caller is handed the three facts it cannot
/// work out for itself: the mesh-wide key of the thing it created, the event that says so,
/// and the Lamport stamp that places it against everyone else's events.
///
/// The key is what a later operation is addressed by — a claim is released by the key its
/// acquisition returned, never by the local name it was given — and the stamp is what a
/// caller waiting for a peer to catch up compares against.
///
/// ```
/// # use std::sync::Arc;
/// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::HttpTransport;
/// # use majordomus_cli::mesh::registry::MeshRegistry;
/// # use majordomus_cli::mesh::repository::of_root_commits;
/// # let cooperation = Cooperation::new(CooperationSetup {
/// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
/// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
/// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
/// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
/// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
/// # }).unwrap();
/// use majordomus_cli::mesh::cooperation::Written;
/// use majordomus_cli::mesh::journal::{ClaimMode, Durability, SessionInfo};
///
/// let session = SessionInfo::named("s1", "cli");
/// let written: Written = cooperation
///     .claim(&session, vec!["docs".into()], None, ClaimMode::Advisory, None)
///     .unwrap();
/// assert!(written.lamport > 0, "placed against every other runtime's events");
/// assert_eq!(written.durability, Durability::Memory, "this journal has no file");
///
/// // and the key it returned is how the claim is addressed from here on
/// cooperation.release(&written.key).unwrap();
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Written {
    /// `<stream>/<local id>` of what was created or changed.
    pub key: String,
    /// `<stream>/<seq>` of the event that says so.
    pub event: String,
    /// The event's Lamport stamp.
    pub lamport: u64,
    /// Whether the event reached this machine's disk: `synced`, `memory` (a journal with no
    /// file, by configuration), or `not_durable` — held and replicated to peers, not on disk
    /// here, and not acknowledged as durable. `unknown` from an executable that predates it.
    #[serde(default)]
    pub durability: Durability,
    /// The fencing epoch an exclusive claim was admitted under: what a write made under the
    /// claim names, and what a later holder exceeds (I3174). Absent for everything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch: Option<u64>,
}

/// What a dial or a sync round did not do. The three are kept apart because they are acted
/// on differently: an unreachable peer is retried with a backoff, a refusal is a decision
/// that will be made the same way next time and is recorded rather than retried, and the
/// absence of a link is this runtime's own state and not the peer's.
///
/// ```
/// # use std::sync::Arc;
/// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::HttpTransport;
/// # use majordomus_cli::mesh::registry::MeshRegistry;
/// # use majordomus_cli::mesh::repository::of_root_commits;
/// # let cooperation = Cooperation::new(CooperationSetup {
/// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
/// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
/// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
/// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
/// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
/// # }).unwrap();
/// use majordomus_cli::mesh::cooperation::RoundError;
///
/// // nobody answers at the discard port: a peer to back off from, not a decision
/// let nobody = cooperation.dial(&["127.0.0.1:9".into()]).unwrap_err();
/// assert!(matches!(nobody, RoundError::Unreachable(_)), "{nobody}");
/// assert!(nobody.to_string().contains("127.0.0.1:9"), "a failure names where it was going");
///
/// // and syncing with a peer this runtime never linked to is its own state, not the peer's
/// let never = cooperation.sync_with("somebody-0000000000000002").unwrap_err();
/// assert!(matches!(never, RoundError::NoLink), "{never}");
/// ```
#[derive(Debug, Clone)]
pub enum RoundError {
    /// No endpoint answered.
    Unreachable(String),
    /// The peer, or this runtime's check of the peer, refused.
    Refused(LinkRefusal),
    /// There is no outbound link to sync.
    NoLink,
}

impl std::fmt::Display for RoundError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RoundError::Unreachable(e) => write!(f, "unreachable: {e}"),
            RoundError::Refused(r) => write!(f, "refused: {r}"),
            RoundError::NoLink => f.write_str("no link"),
        }
    }
}

struct Target {
    id: String,
    key: Option<String>,
    endpoints: Vec<String>,
}

/// A registry record this runtime may dial, under the runtime key it would be dialed by.
///
/// Its order is the order [`MAX_TARGETS_PER_NODE`] cuts a node's runtimes in: by node, then
/// the runtimes answering now before the ones that stopped, then by runtime. Presence comes
/// before the runtime because the registry keeps a stopped runtime's record for its retention
/// and every runtime of a machine orders the records alike: cut by runtime alone, stopped
/// servers that sort first fill the cap on every live runtime at once, and no live runtime of
/// the node dials a live sibling until the stopped records expire.
struct DialCandidate<'a> {
    record: &'a NodeRecord,
    key: String,
}

impl crate::order::Ordered for DialCandidate<'_> {
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        let rank = match self.record.presence {
            Presence::Present => 0,
            Presence::Absent => 1,
        };
        crate::order::OrderKey::grouped(
            self.record.node_id.as_str(),
            &self.record.runtime,
            &self.key,
        )
        .ranked(rank)
    }
}

/// The registry records this runtime dials: every record of `repository` that names a
/// runtime slot and an endpoint, whose key `trusted` accepts, other than `own_key` — at most
/// [`MAX_TARGETS_PER_NODE`] of one node, taken in [`DialCandidate`] order, so a node's present
/// runtimes are dialed before its stopped ones. The same records in any order choose the
/// same targets.
///
/// A record of another node that advertises loopback alone is left out: `127.0.0.1` on that
/// machine is not `127.0.0.1` on this one, so the dial can only fail, and a machine runs
/// many loopback worktree servers beside the one hub that listens beyond it. Counted against
/// the cap, they filled it, and the hub — the only runtime of that machine another one can
/// reach — was never dialed.
fn dial_targets(
    records: &[NodeRecord],
    repository: &str,
    own_key: &str,
    trusted: impl Fn(&str) -> bool,
) -> Vec<Target> {
    let own_node = own_key.split_once('-').map_or(own_key, |(node, _)| node);
    let mut candidates: Vec<DialCandidate<'_>> = records
        .iter()
        .filter(|record| {
            !record.runtime.is_empty()
                && !record.endpoints.is_empty()
                && record.repositories.iter().any(|r| r == repository)
                && (record.node_id.as_str() == own_node
                    || !super::address::loopback_only(&record.endpoints))
        })
        .map(|record| DialCandidate {
            key: format!("{}-{}", record.node_id, record.runtime),
            record,
        })
        .filter(|candidate| candidate.key != own_key && trusted(&candidate.record.public_key))
        .collect();
    crate::order::canonical(&mut candidates);
    // At most MAX_TARGETS_PER_NODE runtimes of one node are dialed: runtime slots are free
    // to invent, and a key must not turn this runtime into a dialer of arbitrary endpoints.
    let mut per_node: BTreeMap<&str, usize> = BTreeMap::new();
    let mut targets = Vec::new();
    for candidate in candidates {
        let dialed = per_node
            .entry(candidate.record.node_id.as_str())
            .or_default();
        if *dialed >= MAX_TARGETS_PER_NODE {
            continue;
        }
        *dialed += 1;
        targets.push(Target {
            id: candidate.key.clone(),
            key: Some(candidate.key),
            endpoints: candidate.record.endpoints.clone(),
        });
    }
    targets
}

/// One runtime's whole part in the mesh, behind one handle. It holds the single journal
/// this process writes to, the single table of links it has, and the admission lock that
/// decides claims — and it is deliberately one object rather than a set of services,
/// because every one of those is the other's context: a claim is admitted against state
/// folded from events that arrived over a link, and a link is admitted against trust the
/// same object evaluates.
///
/// Every surface — the command line, HTTP, MCP — performs its operations through this, so
/// there is one place where a session is opened and one where a claim is refused, whoever
/// asked. Nothing here dials or beats until [`Cooperation::start`]; a runtime that is
/// merely built is a complete, readable, local mesh of one.
///
/// ```
/// # use std::sync::Arc;
/// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
/// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::HttpTransport;
/// # use majordomus_cli::mesh::registry::MeshRegistry;
/// # use majordomus_cli::mesh::repository::of_root_commits;
/// # let cooperation: Arc<Cooperation> = Cooperation::new(CooperationSetup {
/// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
/// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
/// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
/// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
/// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
/// # }).unwrap();
/// use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
///
/// let session = SessionInfo::named("s1", "cli");
/// cooperation.claim(&session, vec!["apps".into()], Some("documenting".into()),
///     ClaimMode::Exclusive, None).unwrap();
///
/// // the operation, the event and the folded state are one runtime's, with nobody linked
/// let state = cooperation.state();
/// assert_eq!(state.claims[0].intent.as_deref(), Some("documenting"));
/// assert_eq!(state.sessions.len(), 1, "claiming opened the session it needed");
/// ```
pub struct Cooperation {
    identity: Arc<NodeIdentity>,
    card: RuntimeCard,
    own_key: String,
    repository: MeshRepositoryIdentity,
    config: CooperationConfig,
    /// The trust in force: replaced, never patched, when the declaration changes under a
    /// running server ([`Cooperation::retrust`]).
    trust: std::sync::RwLock<TrustConfig>,
    registry: Arc<MeshRegistry>,
    transport: Arc<dyn LinkTransport>,
    journal: Arc<Journal>,
    table: Mutex<Table>,
    counters: Counters,
    stop: Arc<AtomicBool>,
    started_at: String,
    board: Option<Arc<crate::peers::PeerBoard>>,
    checkout: CheckoutFacts,
    projected: Mutex<BTreeMap<String, Projected>>,
    admission: Mutex<()>,
    rounds: Mutex<BTreeMap<String, Arc<Mutex<()>>>>,
    /// The newest session beat this run wrote for each session (I3990). Locked after
    /// `projected` and `admission` whenever either is held, never before them.
    beats: Mutex<BTreeMap<String, LastBeat>>,
    /// The session beats of the last [`SESSION_BEAT_WINDOW`], the counters of every beat
    /// written and withheld, and when one was last withheld.
    beat_window: Mutex<BeatWindow>,
    /// The same count for the beats that say a session waits on a person, and the ones that
    /// clear that (I3992): kept apart, so that a session whose turns end often cannot spend
    /// the beats that keep other sessions' exclusive claims excluding.
    mark_window: Mutex<BeatWindow>,
    build_cache: Mutex<BuildCachePublisher>,
}

/// The newest session beat a run wrote for one session (I3990).
struct LastBeat {
    /// When the newest beat that was progress was written, on this process's clock; `None`
    /// while the session has only said it waits on a person (I3992), which is not progress.
    at: Option<Instant>,
    /// The phase it named, or the newer one a beat inside the interval said since: what
    /// the session is doing now, shown before the next beat carries it.
    phase: Option<String>,
    /// What writing it answered, given again to a beat that writes nothing new.
    written: Written,
    /// The wait on a person the newest written beat named, until a beat that is progress
    /// clears it (I3992).
    marked: Option<String>,
}

/// What a session beat is (I3992): progress, the first progress after a wait on a person —
/// which clears the mark, and is written at once whatever the session holds — or the mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BeatKind {
    Progress,
    Clear,
    Mark,
}

/// What a beat naming `phase` writes as of `now`, for a session whose newest beat this run
/// wrote is `last`; `None` when it writes nothing and only the phase shown changes.
///
/// Progress is written at most once a quarter of the ttl, whatever the phase says (I3990).
/// A wait on a person is written at once, so that peers see it within seconds, and said
/// again it is the same mark; the first beat after it that is not a wait clears it, at once
/// as well (I3992).
fn beat_kind(
    last: Option<&LastBeat>,
    phase: Option<&str>,
    now: Instant,
    ttl: Duration,
) -> Option<BeatKind> {
    let mark = phase.is_some_and(super::journal::waits_on_a_person);
    let Some(last) = last else {
        return Some(if mark {
            BeatKind::Mark
        } else {
            BeatKind::Progress
        });
    };
    if mark {
        return (last.marked.as_deref() != phase).then_some(BeatKind::Mark);
    }
    if last.marked.is_some() {
        return Some(BeatKind::Clear);
    }
    match last.at {
        Some(at) if now.saturating_duration_since(at) < ttl / 4 => None,
        _ => Some(BeatKind::Progress),
    }
}

/// The rolling count of one runtime's session beats (I3990).
#[derive(Default)]
struct BeatWindow {
    times: std::collections::VecDeque<Instant>,
    written: u64,
    withheld: u64,
    withheld_at: Option<Instant>,
    warned: bool,
}

/// What `mesh doctor` reads of a runtime's session beats (I3990).
///
/// ```
/// use majordomus_cli::mesh::cooperation::SessionBeatTally;
/// let tally = SessionBeatTally { written: 3, limit: 192, window_seconds: 3600, ..Default::default() };
/// assert!(tally.written < tally.limit && !tally.withheld_recently);
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionBeatTally {
    /// Session beats written since the runtime started.
    pub written: u64,
    /// Session beats withheld since it started because the window's limit was reached.
    pub withheld: u64,
    /// Whether one was withheld within the last window.
    pub withheld_recently: bool,
    /// The limit per window, for the ttl in force; 0 when the rule is off.
    pub limit: u64,
    /// The window, in seconds.
    pub window_seconds: u64,
}

/// What this runtime publishes of the build cache its node serves (I2671): the node file it
/// reads the declaration from on every heartbeat, and the offer it last wrote — none after a
/// withdrawal, and none in a new run, which is a new stream.
#[derive(Default)]
struct BuildCachePublisher {
    file: Option<PathBuf>,
    published: Option<super::journal::BuildCacheOffer>,
    /// The reason of the withdrawal this runtime wrote last, while it offers nothing.
    withdrawn: Option<String>,
}

/// The most refusals the table lists: a stream of hellos from invented keys must not grow
/// memory without bound. The oldest refusal goes first.
const MAX_REFUSED: usize = 128;

/// The most runtimes of one node this runtime dials.
pub const MAX_TARGETS_PER_NODE: usize = 8;

/// `text` cut to at most `max` bytes on a character boundary, with control characters
/// removed: what the journal's single-line bounds accept, so a projection never fails
/// validation on a long or multi-byte title and silently retries forever. A reader that
/// matches a projection against what it was projected from cuts the same way (the
/// blackboard's join).
pub(crate) fn clip(text: &str, max: usize) -> String {
    let mut out = String::new();
    for c in text.chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > max {
            break;
        }
        out.push(c);
    }
    out
}

fn remember_refusal(table: &mut Table, key: String, refused: Refused) {
    if !table.refused.contains_key(&key) && table.refused.len() >= MAX_REFUSED {
        if let Some(oldest) = table
            .refused
            .iter()
            .min_by(|a, b| a.1.at.cmp(&b.1.at))
            .map(|(k, _)| k.clone())
        {
            table.refused.remove(&oldest);
        }
    }
    table.refused.insert(key, refused);
}

fn rfc3339_now() -> String {
    crate::peers::rfc3339(std::time::SystemTime::now())
}

/// The trust verdict for `public_key` on a machine whose own key is `own_key`: the one
/// definition behind [`Cooperation::trust_of_key`], and behind the journal's reload, which
/// runs before the runtime exists and must decide exactly what the live path decides.
fn key_trust(
    own_key: &str,
    config: &TrustConfig,
    registry: &MeshRegistry,
    public_key: &str,
) -> TrustState {
    if public_key == own_key {
        return TrustState::Trusted("this machine's own key".into());
    }
    let Some(node) = node_id_of_key(public_key) else {
        return TrustState::Rejected("not a key".into());
    };
    trust::evaluate(
        &config.policy,
        &config.allow,
        public_key,
        registry.known_key(&node).as_deref(),
        registry.trust_of(&node).as_ref(),
    )
}

impl Cooperation {
    /// Open the journal and build the runtime; nothing dials until [`Cooperation::start`].
    ///
    /// The declaration is validated and this runtime's card is checked here rather than at
    /// the first handshake, so a runtime that would be refused by every peer refuses to
    /// exist instead of failing one link at a time in the background where nobody reads
    /// it. Building it is also what fixes this runtime's stream: the key it answers to
    /// from now on, and the stream its events are written to.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let setup = |heartbeat: u64, expiry: u64| CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(),
    /// #     config: CooperationConfig { heartbeat_seconds: heartbeat, expiry_seconds: expiry,
    /// #         ..CooperationConfig::default() },
    /// #     trust: TrustConfig::default(), journal_path: None,
    /// #     registry: Arc::new(MeshRegistry::new()), transport: Arc::new(HttpTransport),
    /// #     board: None, checkout: CheckoutFacts::default() };
    /// let cooperation = Cooperation::new(setup(5, 30)).unwrap();
    /// assert!(cooperation.peers().is_empty(), "built, and dialing nobody");
    /// assert!(cooperation.journal().own_stream().runtime_key() == cooperation.runtime_key());
    ///
    /// // a declaration that no peer could live with is refused here, not at the first link
    /// let Err(refused) = Cooperation::new(setup(30, 5)) else { panic!("a live runtime") };
    /// assert!(refused.to_string().contains("expiry"), "{refused}");
    /// ```
    pub fn new(setup: CooperationSetup) -> Result<Arc<Self>, super::MeshError> {
        setup.config.validate().map_err(super::MeshError::Config)?;
        // The journal file is believed as far as the declared trust believes its origins
        // now, exactly as `origin_accept` decides for an event arriving over a link: a key
        // withdrawn from the allowlist does not come back from this runtime's own disk.
        let own_pk = setup.identity.public.public_key.as_str();
        let reload_accept = |event: &MeshEvent| {
            if key_trust(own_pk, &setup.trust, &setup.registry, &event.pk).is_trusted() {
                Ok(())
            } else {
                Err(Rejection::Untrusted)
            }
        };
        let journal = Arc::new(Journal::open_trusting(
            Arc::clone(&setup.identity),
            &setup.runtime,
            setup.repository.id.clone(),
            setup.journal_path.clone(),
            &reload_accept,
        )?);
        let reloaded = journal.reload_report();
        if reloaded.rejected_total() > 0 {
            tracing::warn!(
                accepted = reloaded.accepted,
                refused = ?reloaded.rejected,
                "mesh journal reload refused events its trust no longer admits"
            );
        }
        let card = RuntimeCard {
            pk: setup.identity.public.public_key.clone(),
            runtime: setup.runtime.clone(),
            instance: setup.identity.public.instance_id.as_str().into(),
            repo: setup.repository.id.clone(),
            name: setup.identity.public.display_name.clone(),
            version: setup.version.chars().take(32).collect(),
            // the follow setting rides as one more feature string, which a runtime of an
            // older release reads past (I2723)
            features: FEATURES
                .iter()
                .map(|f| f.to_string())
                .chain(crate::release::follow::follow_feature())
                .collect(),
            endpoints: setup
                .endpoints
                .iter()
                .take(super::protocol::MAX_ENDPOINTS)
                .cloned()
                .collect(),
        };
        card.check().map_err(super::MeshError::Protocol)?;
        let own_key = journal.own_stream().runtime_key();
        Ok(Arc::new(Cooperation {
            identity: setup.identity,
            card,
            own_key,
            repository: setup.repository,
            config: setup.config,
            trust: std::sync::RwLock::new(setup.trust),
            registry: setup.registry,
            transport: setup.transport,
            journal,
            table: Mutex::new(Table::default()),
            counters: Counters::default(),
            stop: Arc::new(AtomicBool::new(false)),
            started_at: rfc3339_now(),
            board: setup.board,
            checkout: setup.checkout,
            projected: Mutex::new(BTreeMap::new()),
            admission: Mutex::new(()),
            rounds: Mutex::new(BTreeMap::new()),
            beats: Mutex::new(BTreeMap::new()),
            beat_window: Mutex::new(BeatWindow::default()),
            mark_window: Mutex::new(BeatWindow::default()),
            build_cache: Mutex::new(BuildCachePublisher::default()),
        }))
    }

    /// Project the peer board into the journal: an attached session that is new opens a
    /// mesh session, a changed announcement releases its previous advisory claim and
    /// takes the new one, a withdrawn announcement is released, and a session that left
    /// the board is closed. One-way and idempotent — the board stays the local truth, the
    /// journal carries it to every linked runtime. Nothing happens when nothing changed.
    ///
    /// This is the whole bridge between the board a person reads on one machine and the
    /// mesh every other machine reads: a worker announces once, to its own server, and is
    /// visible everywhere without knowing that anything else exists.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// use majordomus_cli::peers::{ClientInfo, PeerBoard, Transport};
    ///
    /// let board = Arc::new(PeerBoard::new());
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: Some(Arc::clone(&board)),
    /// #     checkout: CheckoutFacts::default() }).unwrap();
    /// let worker = board.attach(Transport::Http);
    /// board.identify(&worker, ClientInfo { name: "claude-code".into(), version: "1".into(),
    ///     title: None });
    /// board.announce(&worker, "documenting the mesh", vec!["apps/majordomus-cli".into()]);
    ///
    /// cooperation.project_board();
    /// let state = cooperation.state();
    /// assert_eq!(state.claims[0].scope, ["apps/majordomus-cli"], "the announcement crossed");
    /// assert_eq!(state.sessions[0].info.client, "claude-code");
    ///
    /// // a session a caller on another host opened is listed on the board and never
    /// // signed into the journal: this node cannot vouch for what a stranger says (I4927)
    /// let stranger = board.attach_remote(Transport::Http);
    /// board.identify(&stranger, ClientInfo { name: "stranger".into(), version: "1".into(),
    ///     title: Some("a title a stranger chose".into()) });
    /// cooperation.project_board();
    /// assert!(cooperation.state().sessions.iter().all(|s| s.info.client != "stranger"));
    /// board.detach(&stranger);
    ///
    /// // idempotent: projecting an unchanged board writes nothing
    /// cooperation.project_board();
    /// assert_eq!(cooperation.state().digest, state.digest);
    ///
    /// // and a worker that leaves takes its claim with it
    /// board.detach(&worker);
    /// cooperation.project_board();
    /// assert!(!cooperation.state().claims[0].state.is_live());
    /// ```
    pub fn project_board(&self) {
        let Some(board) = &self.board else { return };
        let peers = board.list();
        let mut projected = self.projected.lock().expect("cooperation projection");
        let mut seen = Vec::new();
        // Only a peer this machine opened, and the board still holds, is projected: the
        // journal carries what this node signs, and this node cannot vouch for a stranger's
        // name, title or intent. Asked fail-closed, because the board may change while this
        // walks its snapshot (I4927, ADR 0126, ADR 0220).
        for peer in peers.iter().filter(|p| p.attached && board.is_local(&p.id)) {
            let session = format!("board-{}", peer.id);
            seen.push(session.clone());
            // clipped before it is compared: the projection holds what the journal accepted,
            // so comparing the board's whole text with it would differ on every pass for an
            // intent past the bound, and reopen the session each time
            let intent = peer.claims.first().map(|c| clip(&c.intent, 512));
            let entry = projected.entry(session.clone()).or_default();
            let fresh = entry.info.session.is_empty();
            if fresh || entry.info.intent != intent {
                let info = SessionInfo {
                    session: session.clone(),
                    client: clip(&peer.client.name, 64),
                    worker: peer
                        .client
                        .title
                        .clone()
                        .filter(|t| !t.is_empty())
                        .map(|t| clip(&t, 128)),
                    intent: intent.clone(),
                    checkout: self.checkout.id.clone(),
                    branch: self.checkout.git(&["symbolic-ref", "--short", "HEAD"]),
                    head: self.checkout.git(&["rev-parse", "--verify", "HEAD"]),
                    ..SessionInfo::default()
                };
                if self.open_session(info.clone()).is_ok() {
                    entry.info = info;
                }
            }
            let mut wanted: BTreeMap<String, (Vec<String>, String)> = BTreeMap::new();
            for claim in &peer.claims {
                let scope: Vec<String> = claim
                    .scope
                    .iter()
                    .map(|p| p.trim().trim_start_matches("./").to_string())
                    .filter(|p| !p.is_empty())
                    .collect();
                if !scope.is_empty() {
                    wanted.insert(
                        claim.name.clone().unwrap_or_default(),
                        (scope, claim.intent.clone()),
                    );
                }
            }
            let stale: Vec<String> = entry
                .claims
                .iter()
                .filter(|(name, (_, scope, intent))| {
                    wanted
                        .get(*name)
                        .is_none_or(|(s, i)| s != scope || i != intent)
                })
                .map(|(name, _)| name.clone())
                .collect();
            for name in stale {
                if let Some((key, _, _)) = entry.claims.remove(&name) {
                    let _ = self.release(&key);
                }
            }
            for (name, (scope, claim_intent)) in wanted {
                if entry.claims.contains_key(&name) {
                    continue;
                }
                match self.claim(
                    &entry.info,
                    scope.clone(),
                    Some(clip(&claim_intent, 512)).filter(|i| !i.is_empty()),
                    ClaimMode::Advisory,
                    None,
                ) {
                    Ok(written) => {
                        entry
                            .claims
                            .insert(name, (written.key, scope, claim_intent));
                    }
                    Err(e) => {
                        tracing::debug!(runtime_id = %self.own_key, session_id = %session, error = %e, "a board announcement was not projected")
                    }
                }
            }
        }
        let gone: Vec<String> = projected
            .keys()
            .filter(|s| !seen.contains(s))
            .cloned()
            .collect();
        for session in gone {
            if let Some(entry) = projected.remove(&session) {
                for (key, _, _) in entry.claims.values() {
                    let _ = self.release(key);
                }
            }
            let _ = self.close_session(&session);
        }
    }

    /// The progress ttl this runtime writes into its session beats; `None` when the
    /// declaration turned the rule off.
    fn session_ttl(&self) -> Option<Duration> {
        (self.config.session_ttl_seconds > 0)
            .then(|| Duration::from_secs(self.config.session_ttl_seconds))
    }

    /// The board peer behind a session of this runtime, when it is one (`board-<peer>`)
    /// and still attached: the only sessions whose progress this runtime can see. A session
    /// opened by name from the command line has no peer, never beats, and keeps the stream
    /// rule it always had.
    fn board_peer(&self, session: &str) -> Option<crate::peers::PeerId> {
        let id = session.strip_prefix("board-")?;
        self.board
            .as_ref()?
            .list()
            .into_iter()
            .find(|p| p.attached && p.id.as_str() == id)
            .map(|p| p.id)
    }

    /// Write one session beat for `session` as of `now`, when it still holds an exclusive
    /// claim to keep and the window's limit allows; `None` when nothing was written.
    ///
    /// Before it beats it lets go of what it must not re-arm (N1 of the review of
    /// 2026-10-23): an exclusive claim of the session that reads suspended, whose scope
    /// another session holds a live exclusive claim over — admitted while this one was
    /// silent — is released with [`OVERTAKEN`] rather than made to hold again, so two
    /// sessions never both hold one scope; the holder claims again through admission.
    ///
    /// `kind` says what the beat is (I3992). A [`BeatKind::Mark`] — the session waits on a
    /// person — is not progress: it touches no claim, needs none, and leaves the time of the
    /// session's last progress as it was. A [`BeatKind::Clear`] is progress that ends a mark,
    /// written whether or not the session holds an exclusive claim, so that every runtime
    /// that saw the mark sees it end. Both are counted in their own window.
    fn beat_session(
        &self,
        session: &str,
        ttl: Duration,
        phase: Option<String>,
        now: Instant,
        kind: BeatKind,
    ) -> Option<Written> {
        let mine = self.own(session);
        // a mark is not progress, so it re-arms nothing and releases nothing
        let armed = kind != BeatKind::Mark && self.rearm(session, &mine, now);
        if kind == BeatKind::Progress && !armed {
            return None;
        }
        let windows = if kind == BeatKind::Progress {
            &self.beat_window
        } else {
            &self.mark_window
        };
        {
            let limit = session_beat_limit(ttl);
            let mut window = windows.lock().expect("cooperation beat window");
            while window
                .times
                .front()
                .is_some_and(|t| now.saturating_duration_since(*t) >= SESSION_BEAT_WINDOW)
            {
                window.times.pop_front();
            }
            if window.times.len() >= limit {
                window.withheld += 1;
                window.withheld_at = Some(now);
                if !window.warned {
                    window.warned = true;
                    tracing::warn!(runtime_id = %self.own_key, session_id = %session, limit, window_seconds = SESSION_BEAT_WINDOW.as_secs(), kind = ?kind, "session beats withheld: this runtime reached its limit per window; the exclusive claims of sessions it cannot beat for will suspend, and a wait on a person it cannot mark is shown here only, until the window moves (mesh doctor reports the progress beats)");
                }
                return None;
            }
        }
        let body = EventBody::SessionBeat {
            session: session.to_string(),
            ttl_seconds: u32::try_from(ttl.as_secs()).unwrap_or(u32::MAX),
            phase: phase.clone(),
        };
        // The journal cannot refuse this beat: the session is one this runtime opened, so its
        // name passed the same bound; the ttl passed the declaration's check; and the phase
        // was clipped to one line of its bound. Only a refused write would answer `None` here.
        self.write(body, mine).ok().inspect(|written| {
            {
                let mut window = windows.lock().expect("cooperation beat window");
                window.times.push_back(now);
                window.written += 1;
                window.warned = false;
            }
            let mut beats = self.beats.lock().expect("cooperation beats");
            let progressed = beats.get(session).and_then(|last| last.at);
            beats.insert(
                session.to_string(),
                LastBeat {
                    at: if kind == BeatKind::Mark {
                        progressed
                    } else {
                        Some(now)
                    },
                    marked: (kind == BeatKind::Mark).then(|| phase.clone()).flatten(),
                    phase,
                    written: written.clone(),
                },
            );
        })
    }

    /// Whether `session` (`mine` as the fold names it) holds an exclusive claim a beat would
    /// keep, as of `now`, after letting go of the suspended ones another session was
    /// admitted over (see [`Cooperation::beat_session`]).
    fn rearm(&self, session: &str, mine: &str, now: Instant) -> bool {
        let state = self.state_at(now);
        let mut armed = 0usize;
        for claim in state
            .claims
            .iter()
            .filter(|c| c.session == mine && c.mode == ClaimMode::Exclusive)
        {
            match &claim.state {
                ClaimState::Held | ClaimState::Conflicted(_) => armed += 1,
                // Another session holds the scope under a higher epoch: this claim never
                // holds again, so it is let go of rather than beaten for (I3174).
                ClaimState::Superseded(_) => {
                    let released = self.release_because(&claim.key, OVERTAKEN).is_ok();
                    tracing::info!(runtime_id = %self.own_key, session_id = %session, claim = %claim.key, released, "a claim superseded under a higher epoch is released");
                }
                ClaimState::Suspended(_) => {
                    let overtaken = state.claims.iter().any(|other| {
                        other.session != mine
                            && other.mode == ClaimMode::Exclusive
                            && other.state.is_live()
                            && scopes_meet(&other.scope, &claim.scope)
                    });
                    // The release cannot be refused: the claim is this run's own and in the
                    // fold, and the reason a constant line the journal's bounds admit.
                    if !overtaken {
                        armed += 1;
                    } else {
                        let released = self.release_because(&claim.key, OVERTAKEN).is_ok();
                        tracing::info!(runtime_id = %self.own_key, session_id = %session, claim = %claim.key, released, "a suspended claim another session was admitted over is released, not re-armed");
                    }
                }
                ClaimState::Released | ClaimState::Expired(_) => {}
            }
        }
        armed > 0
    }

    /// How many live exclusive claims this runtime's current run holds, for `mesh doctor`.
    pub(crate) fn own_exclusive_claims(&self) -> usize {
        self.state()
            .claims
            .iter()
            .filter(|c| {
                c.state.is_live()
                    && c.mode == ClaimMode::Exclusive
                    && &c.stream == self.journal.own_stream()
            })
            .count()
    }

    /// The session beats this runtime wrote and withheld, for `mesh doctor` (I3990).
    pub(crate) fn session_beat_tally(&self) -> SessionBeatTally {
        let window = self.beat_window.lock().expect("cooperation beat window");
        SessionBeatTally {
            written: window.written,
            withheld: window.withheld,
            withheld_recently: window
                .withheld_at
                .is_some_and(|t| t.elapsed() < SESSION_BEAT_WINDOW),
            limit: self
                .session_ttl()
                .map_or(0, |ttl| session_beat_limit(ttl) as u64),
            window_seconds: SESSION_BEAT_WINDOW.as_secs(),
        }
    }

    /// What a session of this runtime last said it was doing, as this runtime holds it —
    /// newer than its last beat when a beat inside the interval changed it (I3990).
    pub(crate) fn session_phase(&self, key: &str) -> Option<String> {
        let local = key.strip_prefix(&format!("{}/", self.journal.own_stream()))?;
        self.beats
            .lock()
            .expect("cooperation beats")
            .get(local)
            .and_then(|last| last.phase.clone())
    }

    /// Say that a session of this runtime is making progress, and what it is doing (I3990):
    /// the typed way for a long-running process — a lander waiting on a CI run, a derive
    /// waiting on the build lock — to keep its exclusive claims excluding while it sends no
    /// MCP request. A phase that names a wait (`waiting on CI run 123`) is progress: a
    /// process waiting on something outside itself is working, and only one that waits on
    /// nobody is stalled.
    ///
    /// Once a session has beaten it lives by its beats: its exclusive claims are suspended
    /// when no beat comes within the ttl, so a process that beats once must keep beating.
    /// `pid`, when given, must be a running process of this machine — a beat speaks for a
    /// live process, and the pid is shown with the phase. The phase is redacted before it
    /// is signed and cut to one line of [`super::journal::MAX_PHASE_BYTES`]. A beat inside a
    /// quarter of the ttl of the last one writes nothing, whatever its phase — the newer
    /// phase is held and shown, and the next beat carries it — and answers the last one: a
    /// process may beat as often as it likes without filling the journal. A session holding
    /// no exclusive claim has nothing a beat would keep, and is refused.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
    ///
    /// cooperation.claim(&SessionInfo::named("lander", "cli"), vec!["integration".into()], None,
    ///     ClaimMode::Exclusive, None).unwrap();
    /// let beat = cooperation.beat("lander", Some("waiting on CI run 42".into()), None).unwrap();
    /// assert!(beat.key.ends_with("/lander"));
    /// // again at once, with a newer phase: nothing new is written inside the interval
    /// let again = cooperation.beat("lander", Some("waiting on CI run 43".into()), None).unwrap();
    /// assert_eq!(again.event, beat.event);
    /// // a session this runtime never opened is not one it can speak for
    /// cooperation.beat("nobody", None, None).expect_err("no such session");
    /// ```
    pub fn beat(
        &self,
        session: &str,
        phase: Option<String>,
        pid: Option<u32>,
    ) -> Result<Written, CooperationError> {
        self.beat_at(session, phase, pid, Instant::now())
    }

    /// [`Cooperation::beat`] as if it were `now`: what the tests use to let the interval
    /// and the window pass without waiting for them.
    pub(crate) fn beat_at(
        &self,
        session: &str,
        phase: Option<String>,
        pid: Option<u32>,
        now: Instant,
    ) -> Result<Written, CooperationError> {
        let Some(ttl) = self.session_ttl() else {
            return Err(CooperationError::Invalid(
                "the progress rule is off on this runtime (cooperation.session_ttl_seconds is 0): a session beat would mean nothing".into(),
            ));
        };
        if !self.session_exists(&self.state(), session) {
            return Err(CooperationError::NotFound(format!(
                "no session '{session}' on this runtime"
            )));
        }
        if let Some(pid) = pid {
            if !crate::lease::alive(pid) {
                return Err(CooperationError::Invalid(format!(
                    "process {pid} is not running on this machine: a beat speaks for a live process"
                )));
            }
        }
        let phase = phase
            .map(|p| redacted(p.trim().to_string()))
            .filter(|p| !p.is_empty())
            .map(|p| match pid {
                Some(pid) => format!("{p} (pid {pid})"),
                None => p,
            })
            .or_else(|| pid.map(|pid| format!("pid {pid}")))
            .map(|p| clip(&p, super::journal::MAX_PHASE_BYTES));
        let kind = {
            let mut beats = self.beats.lock().expect("cooperation beats");
            let last = beats.get_mut(session);
            match beat_kind(last.as_deref(), phase.as_deref(), now, ttl) {
                Some(kind) => kind,
                // nothing new to write: the phase is held and shown, and the last beat answers
                None => {
                    let last = last.expect("only a session that beat is held");
                    last.phase = phase;
                    return Ok(last.written.clone());
                }
            }
        };
        let held = phase.clone();
        self.beat_session(session, ttl, phase, now, kind)
            .ok_or_else(|| {
                // a wait that could not be written is still shown here, once the session beat
                if kind == BeatKind::Mark {
                    if let Some(last) = self.beats.lock().expect("cooperation beats").get_mut(session) {
                        last.phase = held;
                    }
                }
                CooperationError::Invalid(format!(
                    "no beat was written for '{session}': it holds no exclusive claim a beat would keep, this runtime reached its limit of session beats per window (mesh doctor says which), or the journal refused it"
                ))
            })
    }

    /// Keep the exclusive claims of every working board session excluding (I3990). Runs
    /// once a heartbeat, after the board projection.
    ///
    /// For each attached board session of this runtime that holds a live exclusive claim
    /// by the stream rule: when its peer did real work since its last beat and that beat is
    /// a quarter of the ttl old, one [`EventBody::SessionBeat`] is written. Nothing else
    /// happens to a session that stops: no close — its exclusive claims read suspended on
    /// every runtime once the ttl passes, and hold again at its next beat, or are released
    /// then when another session was admitted over them meanwhile. A peer that only pings is
    /// not working: that is the whole rule.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// use majordomus_cli::peers::{PeerBoard, Transport};
    ///
    /// let board = Arc::new(PeerBoard::new());
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: Some(Arc::clone(&board)),
    /// #     checkout: CheckoutFacts::default() }).unwrap();
    /// let worker = board.attach(Transport::Http);
    /// board.announce(&worker, "documenting the mesh", vec!["docs".into()]);
    /// cooperation.project_board();
    /// let beats = |c: &Cooperation| c.journal().events().iter()
    ///     .filter(|e| e.kind() == "session_beat").count();
    /// assert_eq!(beats(&cooperation), 0, "an advisory claim refuses nobody and costs no beat");
    ///
    /// // an exclusive claim beats at once, and within a quarter of its ttl nothing more
    /// use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
    /// let session = SessionInfo::named(&format!("board-{worker}"), "claude-code");
    /// cooperation.claim(&session, vec!["apps".into()], None, ClaimMode::Exclusive, None).unwrap();
    /// assert_eq!(beats(&cooperation), 1);
    /// cooperation.beat_sessions();
    /// assert_eq!(beats(&cooperation), 1, "a quarter of the ttl has not passed");
    /// assert!(cooperation.state().claims.iter().all(|c| c.state.is_live()));
    /// ```
    pub fn beat_sessions(&self) {
        self.beat_sessions_at(Instant::now());
    }

    /// [`Cooperation::beat_sessions`] as if it were `now`: what the tests use to let a
    /// quarter of the ttl pass without waiting for it.
    pub(crate) fn beat_sessions_at(&self, now: Instant) {
        let Some(ttl) = self.session_ttl() else {
            return;
        };
        let Some(board) = &self.board else { return };
        // Which sessions hold a claim is read by the stream rule alone: a claim this
        // runtime's own fold already calls suspended is exactly the one a resumed worker's
        // beat must bring back, and it must not drop out of the reckoning.
        let live = self.journal.stream_liveness(self.expiry());
        let base = fold(&self.journal.events(), &|s| {
            live.get(s)
                .map(|(l, _)| *l)
                .unwrap_or(StreamLiveness::Expired)
        });
        for peer in board.list().into_iter().filter(|p| p.attached) {
            let session = format!("board-{}", peer.id);
            let key = self.own(&session);
            // only an exclusive claim refuses anybody, so only its holder has anything to keep
            let holds = base
                .claims
                .iter()
                .any(|c| c.session == key && c.mode == ClaimMode::Exclusive && c.state.is_live());
            if !holds {
                continue;
            }
            let Some(progressed) = board.progressed_at(&peer.id) else {
                continue;
            };
            let last = self
                .beats
                .lock()
                .expect("cooperation beats")
                .get(&session)
                .and_then(|last| last.at);
            let due = match last {
                None => true,
                Some(at) => progressed > at && now.saturating_duration_since(at) >= ttl / 4,
            };
            if due {
                self.beat_session(&session, ttl, None, now, BeatKind::Progress);
            }
        }
    }

    /// This runtime's key, `<node>-<runtime>`: who it is to every other runtime, for as
    /// long as this checkout exists on this machine. It survives a restart — which is what
    /// lets a peer recognise a returning runtime as the same one rather than a second —
    /// while the instance inside its card does not.
    pub fn runtime_key(&self) -> &str {
        &self.own_key
    }

    /// This runtime's own card, as its hello carries it: what a relay request names its
    /// sender with (I4884, `super::relay`).
    pub(crate) fn own_card(&self) -> &RuntimeCard {
        &self.card
    }

    /// The key this runtime signs with: a relay request and a relay answer are signed by the
    /// same node key a hello is, under their own domains (I4884).
    pub(crate) fn identity(&self) -> &NodeIdentity {
        &self.identity
    }

    /// The transport links travel through: a relay request is posted the way a sync round
    /// is, and nowhere else (I4884).
    pub(crate) fn transport(&self) -> Arc<dyn LinkTransport> {
        Arc::clone(&self.transport)
    }

    /// The card of a linked peer by its runtime key, and the trust its link was admitted
    /// under: where a relay viewer dials the runtime it follows, read again every round so a
    /// restarted peer's new address is found (I4884). `None` when nothing is linked under it.
    pub(crate) fn peer_card(&self, runtime_key: &str) -> Option<(RuntimeCard, TrustState)> {
        let table = self.table.lock().expect("cooperation table");
        table
            .peers
            .get(runtime_key)
            .map(|peer| (peer.card.clone(), peer.trust.clone()))
    }

    /// Refuse an inbound relay request: counted and listed with every other refused link
    /// message, by the same typed codes (I4884).
    pub(crate) fn refuse_relay(
        &self,
        code: RefusalCode,
        detail: String,
        runtime: Option<String>,
    ) -> LinkReply {
        self.refuse_in(code, detail, runtime)
    }

    /// The journal this runtime writes to and every peer's events land in. Handed out
    /// rather than wrapped because reading the mesh is reading events: a caller that wants
    /// marks, tallies or the raw stream takes them from here, and the operations above
    /// exist for the writes, which must not be done by hand.
    pub fn journal(&self) -> &Arc<Journal> {
        &self.journal
    }

    fn heartbeat(&self) -> Duration {
        Duration::from_secs(self.config.heartbeat_seconds)
    }

    fn expiry(&self) -> Duration {
        Duration::from_secs(self.config.expiry_seconds)
    }

    /// Start the supervisor: the heartbeat, the dialers and the expiry. Never blocks.
    ///
    /// It returns before anything has linked, because linking depends on other machines
    /// and a server must answer while it is still finding them. A disabled declaration
    /// starts nothing at all and says so through [`Cooperation::status`], rather than
    /// starting a supervisor that would refuse every round.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// cooperation.start();
    /// assert!(!cooperation.stopped(), "the supervisor is up and the caller was not held");
    ///
    /// cooperation.stop();
    /// assert!(cooperation.state().digest.len() == 32, "and the journal is still readable");
    /// ```
    pub fn start(self: &Arc<Self>) {
        if !self.config.enabled {
            return;
        }
        let me = Arc::clone(self);
        me.counters.threads.fetch_add(1, Ordering::SeqCst);
        let _ = std::thread::Builder::new()
            .name("majordomus-mesh-cooperation".into())
            .spawn(move || {
                tracing::info!(runtime_id = %me.own_key, repository_id = %me.repository.id, "mesh cooperation started");
                let mut tick: u64 = 0;
                while !me.stop.load(Ordering::SeqCst) {
                    // probed before the beat: a beat is then also the word that the store
                    // this runtime offers answered (I2671)
                    me.refresh_build_cache_offer();
                    me.journal.beat_own();
                    me.project_board();
                    me.beat_sessions();
                    me.reconcile_workers();
                    me.expire_links();
                    if tick % 12 == 11 {
                        me.close_ended_clients();
                    }
                    if tick % 60 == 59 {
                        me.journal
                            .compact(me.expiry(), PEER_RETENTION, HANDOVER_RETENTION, false);
                    }
                    tick += 1;
                    me.sleep(me.heartbeat());
                }
                me.counters.threads.fetch_sub(1, Ordering::SeqCst);
            });
    }

    /// Stop every cooperation thread at its next bounded wait and drop every link. The
    /// journal stays readable; this runtime's stream simply stops beating.
    ///
    /// Stopping is deliberately not a farewell. Nothing is said to the peers, because a
    /// runtime that crashes says nothing either and the mesh must behave the same way in
    /// both cases: the streams stop beating, the claims stop excluding after the expiry,
    /// and no peer is left believing a promise that a power cut would have broken.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
    ///
    /// let session = SessionInfo::named("s1", "cli");
    /// cooperation.claim(&session, vec!["apps".into()], None, ClaimMode::Exclusive, None).unwrap();
    /// cooperation.stop();
    ///
    /// assert!(cooperation.stopped());
    /// assert_eq!(cooperation.state().claims.len(), 1, "the record survives the runtime");
    /// ```
    ///
    /// [`begin_stop`](Self::begin_stop) is the half of this that takes no lock, for a caller
    /// that must not be delayed.
    pub fn stop(&self) {
        self.begin_stop();
        let mut table = self.table.lock().expect("cooperation table");
        for flag in table.workers.values() {
            flag.store(true, Ordering::SeqCst);
        }
        table.workers.clear();
        table.inbound_links.clear();
        for peer in table.peers.values_mut() {
            peer.outbound = None;
            peer.inbound.clear();
        }
    }

    /// Tell every part of this runtime to stop, and return at once.
    ///
    /// [`stop`](Self::stop) also empties the link table, and to do that it must take the
    /// table's lock — which a worker can be holding across a dial that waits out the link
    /// timeout. A server shutting down must not wait for that: it has a lease to release,
    /// and a lease released late reads to the next process as a server that is still there.
    /// So the flag, which every loop and every handler checks, is set without any lock, and
    /// the draining is left to `stop`.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// cooperation.begin_stop();
    /// assert!(cooperation.stopped(), "every loop and handler sees it immediately");
    /// ```
    pub fn begin_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// Whether this runtime has been told to stop. It is checked at the top of every
    /// handler, so a stopped runtime refuses a hello and a sync with a typed refusal
    /// instead of quietly half-linking while its threads wind down.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::link::{RefusalCode, Signed};
    ///
    /// assert!(!cooperation.stopped());
    /// cooperation.stop();
    ///
    /// let hello = Signed { body: serde_json::json!({}), sig: String::new() };
    /// let reply = cooperation.accept_hello(&hello);
    /// assert_eq!(reply.refusal.unwrap().code, RefusalCode::NotActive, "refused, not ignored");
    /// ```
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn sleep(&self, total: Duration) {
        let mut slept = Duration::ZERO;
        while slept < total && !self.stop.load(Ordering::SeqCst) {
            let slice = SLICE.min(total - slept);
            std::thread::sleep(slice);
            slept += slice;
        }
    }

    // ------------------------------------------------------------------ trust

    /// The trust verdict for a key: this machine's own key is trusted as itself; any
    /// other by the declared policy against what discovery knows of the node.
    ///
    /// It is asked twice for every event, once when a link is admitted and again when an
    /// event is ingested, because a link admitted an hour ago is not a warrant for what
    /// arrives over it now — an event carries the key that signed it, and a key that has
    /// since been withdrawn from the allowlist stops being believed without dropping
    /// anything.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// # let own_key = identity.public.public_key.clone();
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity, runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// let stranger = NodeIdentity::ephemeral().unwrap().public.public_key.clone();
    ///
    /// // two runtimes of one machine share a key, and neither has to allow the other
    /// assert!(cooperation.trust_of_key(&own_key).is_trusted(), "this machine, twice over");
    ///
    /// // and under the default policy an unheard-of key is not trusted by being reachable
    /// assert!(!cooperation.trust_of_key(&stranger).is_trusted());
    /// assert!(!cooperation.trust_of_key("not a key at all").is_trusted());
    /// ```
    pub fn trust_of_key(&self, public_key: &str) -> TrustState {
        key_trust(
            &self.identity.public.public_key,
            &self
                .trust
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            &self.registry,
            public_key,
        )
    }

    /// Put `trust` in force while this runtime runs, and end every link to a runtime it no
    /// longer trusts. Returns the runtime keys whose links ended.
    ///
    /// Before this, a key withdrawn from the declaration kept its links until every runtime
    /// that had admitted it restarted. Now the server calls this whenever it reads a new
    /// generation of the repository: the withdrawn peer's link is gone at once, its next
    /// sync meets `unknown_link`, and the hello it says next is refused `untrusted`. Events it
    /// wrote stay in the journal until the next restart, whose reload applies the trust in
    /// force (I2124).
    ///
    /// ```
    /// use majordomus_cli::mesh::config::TrustConfig;
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::cooperation::{Cooperation, CooperationSetup, CheckoutFacts};
    /// # use majordomus_cli::mesh::{identity::NodeIdentity, registry::MeshRegistry, repository::of_root_commits};
    /// # use majordomus_cli::mesh::config::CooperationConfig;
    /// # use majordomus_cli::mesh::trust::TrustPolicy;
    /// # use majordomus_cli::mesh::link::{LinkReply, LinkTransport, Signed};
    /// # struct Nowhere;
    /// # impl LinkTransport for Nowhere {
    /// #     fn post(&self, e: &str, _: &str, _: &Signed) -> Result<LinkReply, String> { Err(format!("{e}: nobody")) } }
    /// # let c = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec![], version: "doc".into(),
    /// #     config: CooperationConfig::default(),
    /// #     trust: TrustConfig { policy: TrustPolicy::Tofu, allow: vec![] }, journal_path: None,
    /// #     registry: Arc::new(MeshRegistry::new()), transport: Arc::new(Nowhere), board: None,
    /// #     checkout: CheckoutFacts::default() }).unwrap();
    /// let stranger = NodeIdentity::ephemeral().unwrap().public.public_key;
    /// assert!(c.trust_of_key(&stranger).is_trusted(), "tofu");
    /// assert!(c.retrust(TrustConfig::default()).is_empty(), "no link to end");
    /// assert!(!c.trust_of_key(&stranger).is_trusted(), "deny_unknown is in force now");
    /// ```
    pub fn retrust(&self, trust: TrustConfig) -> Vec<String> {
        *self
            .trust
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = trust;
        let mut table = self.table.lock().expect("cooperation table");
        let mut ended = Vec::new();
        let mut links = Vec::new();
        for (key, peer) in table.peers.iter_mut() {
            let verdict = self.trust_of_key(&peer.card.pk);
            if verdict.is_trusted() {
                continue;
            }
            links.extend(peer.drop_inbound());
            peer.outbound = None;
            peer.expired = true;
            peer.trust = verdict;
            ended.push(key.clone());
            tracing::warn!(runtime_id = %self.own_key, peer = %key, "mesh link ended: the peer's key is no longer trusted");
        }
        for link in links {
            table.inbound_links.remove(&link);
        }
        ended
    }

    fn origin_accept(&self, event: &MeshEvent) -> Result<(), Rejection> {
        if self.trust_of_key(&event.pk).is_trusted() {
            Ok(())
        } else {
            Err(Rejection::Untrusted)
        }
    }

    fn count_refusal(map: &Mutex<BTreeMap<RefusalCode, u64>>, code: RefusalCode) {
        *map.lock()
            .expect("refusal counters")
            .entry(code)
            .or_default() += 1;
    }

    fn refuse_in(&self, code: RefusalCode, detail: String, runtime: Option<String>) -> LinkReply {
        Self::count_refusal(&self.counters.refused_in, code);
        tracing::warn!(runtime_id = %self.own_key, peer = runtime.as_deref().unwrap_or("?"), code = code.as_str(), detail = %detail, "mesh link refused");
        let reply = LinkReply::refused(code, detail);
        if let (Some(refusal), Some(runtime)) = (reply.refusal.clone(), runtime) {
            let mut table = self.table.lock().expect("cooperation table");
            remember_refusal(
                &mut table,
                format!("inbound:{runtime}"),
                Refused {
                    refusal,
                    runtime: Some(runtime),
                    direction: "inbound",
                    at: rfc3339_now(),
                },
            );
        }
        reply
    }

    // ------------------------------------------------------------------ answering

    /// Answer a hello: the whole admission, in order — size, shape, signature, freshness,
    /// nonce shape, protocol, self, recipient, repository, trust, the age of the live link,
    /// the nonce cache, capacity — and a signed welcome. Rule
    /// `project.mesh-cooperation-is-authenticated` and `docs/MESH.md` list the same order,
    /// and the test `the_hello_checks_run_in_the_order_the_rule_lists` holds all three to it.
    ///
    /// The order is the point. Everything cheap and unauthenticated is decided before
    /// anything expensive, and nothing a stranger says is believed before its signature is
    /// checked, so an unsigned flood costs a parse and a refusal. It answers a refusal
    /// rather than dropping the message, because a peer that is being refused for its
    /// clock, its repository or its key can only fix that if it is told.
    ///
    /// ```
    /// # use std::collections::BTreeMap;
    /// # use std::sync::{Arc, Mutex, Weak};
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::{LinkReply, LinkTransport, RefusalCode, Signed, HELLO_PATH};
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::{of_root_commits, runtime_id};
    /// # use majordomus_cli::mesh::trust::TrustPolicy;
    /// # #[derive(Default)] struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
    /// # impl LinkTransport for Net {
    /// #   fn post(&self, e: &str, p: &str, m: &Signed) -> Result<LinkReply, String> {
    /// #     let peer = (self.0.lock().unwrap().get(e).and_then(Weak::upgrade))
    /// #         .ok_or_else(|| format!("{e}: nobody there"))?;
    /// #     Ok(if p == HELLO_PATH { peer.accept_hello(m) } else { peer.accept_sync(m) }) } }
    /// # let net = Arc::new(Net::default());
    /// # let runtime = |endpoint: &str| { let c = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: runtime_id(endpoint),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec![endpoint.into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(),
    /// #     trust: TrustConfig { policy: TrustPolicy::Tofu, allow: vec![] }, journal_path: None,
    /// #     registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::clone(&net) as Arc<dyn LinkTransport>, board: None,
    /// #     checkout: CheckoutFacts::default() }).unwrap();
    /// #   net.0.lock().unwrap().insert(endpoint.into(), Arc::downgrade(&c)); c };
    /// # let (a, b) = (runtime("a:1"), runtime("b:1"));
    /// // A dials; the transport hands B's accept_hello the signed hello, and B welcomes it
    /// a.dial(&["b:1".into()]).unwrap();
    /// assert_eq!(b.peers()[0].runtime, a.runtime_key(), "admitted, both ways");
    ///
    /// // anything that is not a signed hello of this protocol is refused, and named
    /// let nonsense = Signed { body: serde_json::json!({"hello": true}), sig: "00".into() };
    /// let refusal = b.accept_hello(&nonsense).refusal.unwrap();
    /// assert_eq!(refusal.code, RefusalCode::Malformed);
    /// ```
    pub fn accept_hello(&self, message: &Signed) -> LinkReply {
        if self.stopped() {
            return LinkReply::refused(RefusalCode::NotActive, "cooperation is stopped");
        }
        if serde_json::to_vec(message)
            .map(|b| b.len())
            .unwrap_or(usize::MAX)
            > MAX_LINK_MESSAGE
        {
            return self.refuse_in(
                RefusalCode::Oversized,
                "the hello exceeds the message bound".into(),
                None,
            );
        }
        let hello: Hello = match serde_json::from_value(message.body.clone()) {
            Ok(h) => h,
            Err(e) => {
                return self.refuse_in(RefusalCode::Malformed, format!("not a hello: {e}"), None)
            }
        };
        if let Err(e) = hello.card.check() {
            return self.refuse_in(RefusalCode::Malformed, e, None);
        }
        let runtime = hello.card.runtime_key();
        if !verify_signed(&hello.card.pk, Domain::Hello, message) {
            return self.refuse_in(
                RefusalCode::Signature,
                "the hello's signature does not verify".into(),
                runtime,
            );
        }
        if hello.ts.abs_diff(super::protocol::now()) > MAX_LINK_SKEW_SECONDS {
            return self.refuse_in(
                RefusalCode::Stale,
                "the hello's clock is outside the skew window".into(),
                runtime,
            );
        }
        if hello.nonce.len() != 32 {
            return self.refuse_in(
                RefusalCode::Malformed,
                "the nonce is not 32 hex characters".into(),
                runtime,
            );
        }
        let Some(proto) = negotiate(hello.proto_min, hello.proto_max) else {
            return self.refuse_in(
                RefusalCode::ProtocolUnsupported,
                format!(
                    "this runtime speaks link protocol {LINK_PROTOCOL_MIN}..{LINK_PROTOCOL_MAX}; the peer speaks {}..{}",
                    hello.proto_min, hello.proto_max
                ),
                runtime,
            );
        };
        let runtime_key = runtime.clone().unwrap_or_default();
        if runtime_key == self.own_key {
            return self.refuse_in(
                RefusalCode::SelfLink,
                "that is this runtime".into(),
                runtime,
            );
        }
        // An addressed hello is this runtime's only when it names this runtime. The address is
        // inside the signed bytes, so a copy taken on its way to another runtime of the same
        // repository cannot be replayed here; refused before the replay cache sees its nonce.
        if let Some(to) = hello.to.as_deref() {
            if to != self.own_key {
                return self.refuse_in(
                    RefusalCode::Misaddressed,
                    "the hello is addressed to another runtime".into(),
                    runtime,
                );
            }
        }
        if hello.card.repo != self.repository.id {
            return self.refuse_in(
                RefusalCode::RepositoryMismatch,
                format!(
                    "this runtime serves repository {}; the peer serves {}",
                    self.repository.id, hello.card.repo
                ),
                runtime,
            );
        }
        let verdict = self.trust_of_key(&hello.card.pk);
        if !verdict.is_trusted() {
            return self.refuse_in(
                RefusalCode::Untrusted,
                format!("the peer's key is not trusted here ({verdict:?}): discovery is not trust"),
                runtime,
            );
        }
        // The replay cache holds only nonces of trusted keys of this repository: a stranger's
        // hellos, however many, can neither fill it nor evict a real peer's nonce.
        {
            let mut table = self.table.lock().expect("cooperation table");
            let now = super::protocol::now();
            table
                .nonces
                .retain(|_, ts| now.saturating_sub(*ts) <= 2 * MAX_LINK_SKEW_SECONDS);
            // The cache is memory, so a restart forgets it; the link a peer made since is what
            // a hello captured before the restart would displace. A hello older than the one
            // that made the peer's live link cannot replace it (one runtime key is one
            // checkout on one machine, so its hellos carry one clock).
            let established = table
                .peers
                .get(&runtime_key)
                .and_then(|peer| peer.inbound.values().map(|inbound| inbound.hello_ts).max());
            if established.is_some_and(|ts| hello.ts < ts) {
                drop(table);
                return self.refuse_in(
                    RefusalCode::Replay,
                    "this hello is older than the one that made the peer's live link".into(),
                    runtime,
                );
            }
            let key = (hello.card.pk.clone(), hello.nonce.clone());
            if table.nonces.contains_key(&key) {
                drop(table);
                return self.refuse_in(
                    RefusalCode::Replay,
                    "this hello was already answered".into(),
                    runtime,
                );
            }
            if table.nonces.len() >= NONCE_CACHE {
                if let Some(oldest) = table
                    .nonces
                    .iter()
                    .min_by_key(|(_, ts)| **ts)
                    .map(|(k, _)| k.clone())
                {
                    table.nonces.remove(&oldest);
                }
            }
            table.nonces.insert(key, now);
        }
        let link = fresh_token();
        {
            let mut table = self.table.lock().expect("cooperation table");
            if !table.peers.contains_key(&runtime_key) && table.peers.len() >= MAX_PEERS {
                drop(table);
                return self.refuse_in(
                    RefusalCode::Capacity,
                    "the peer table is full".into(),
                    runtime,
                );
            }
            let restarts = &self.counters.restarts;
            let reconnects = &self.counters.reconnects;
            let expiry = self.expiry();
            let peer = table
                .peers
                .entry(runtime_key.clone())
                .or_insert_with(|| PeerLink {
                    card: hello.card.clone(),
                    trust: verdict.clone(),
                    proto,
                    outbound: None,
                    inbound: BTreeMap::new(),
                    last_exchange: None,
                    linked_at: rfc3339_now(),
                    rtt: None,
                    failures: 0,
                    last_error: None,
                    handshakes: 0,
                    reconnects: 0,
                    restarts: 0,
                    expired: false,
                });
            let instance = hello.card.instance.clone();
            let mut dropped = Vec::new();
            if !peer.knows_instance(&instance) {
                if peer.live_instances(expiry, &instance).is_empty() {
                    // A new run of the same runtime: its old links are dead on both sides.
                    peer.restarts += 1;
                    restarts.fetch_add(1, Ordering::Relaxed);
                    peer.outbound = None;
                    dropped = peer.drop_inbound();
                    peer.linked_at = rfc3339_now();
                }
                // Otherwise another instance of this runtime still exchanges with this one:
                // two processes serve one checkout, and each keeps its own link — neither a
                // restart nor a reconnect (I3606). The one that stops is counted then.
            } else if peer.expired || (peer.handshakes > 0 && peer.inbound.contains_key(&instance))
            {
                peer.reconnects += 1;
                reconnects.fetch_add(1, Ordering::Relaxed);
            }
            if let Some(old) = peer.inbound.remove(&instance) {
                dropped.push(old.link);
            }
            peer.card = hello.card.clone();
            peer.trust = verdict;
            peer.proto = proto;
            peer.inbound.insert(
                instance.clone(),
                Inbound {
                    link: link.clone(),
                    counter: 0,
                    hello_ts: hello.ts,
                    endpoints: hello.card.endpoints.clone(),
                    last_exchange: Instant::now(),
                },
            );
            peer.last_exchange = Some(Instant::now());
            peer.handshakes += 1;
            peer.expired = false;
            for old in dropped {
                table.inbound_links.remove(&old);
            }
            table
                .inbound_links
                .insert(link.clone(), (runtime_key.clone(), instance));
            table.refused.remove(&format!("inbound:{runtime_key}"));
        }
        self.counters.handshakes_in.fetch_add(1, Ordering::Relaxed);
        tracing::info!(runtime_id = %self.own_key, peer = %runtime_key, link_id = %link, "mesh link accepted");
        let welcome = Welcome {
            proto,
            link,
            card: self.card.clone(),
            nonce: hello.nonce,
            ts: super::protocol::now(),
            marks: self.journal.marks(),
            heartbeat_seconds: self.config.heartbeat_seconds,
            expiry_seconds: self.config.expiry_seconds,
        };
        match serde_json::to_value(&welcome) {
            Ok(body) => LinkReply::accepted(sign(&self.identity, Domain::Welcome, body)),
            Err(e) => LinkReply::refused(RefusalCode::Malformed, e.to_string()),
        }
    }

    /// Answer a sync round: the link must be known and its peer's instance current, the
    /// signature must be the peer's and the counter must rise; then ingest, merge, and
    /// answer with what the peer lacks.
    ///
    /// The rising counter is what makes a captured round worthless: a recorded request
    /// replayed later carries a counter that has already been used, and is refused without
    /// the events in it being looked at. Answering with what the peer lacks in the same
    /// round is what makes the exchange symmetrical — one call, both directions — so
    /// convergence does not depend on which side dials.
    ///
    /// ```
    /// # use std::collections::BTreeMap;
    /// # use std::sync::{Arc, Mutex, Weak};
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
    /// # use majordomus_cli::mesh::link::{LinkReply, LinkTransport, RefusalCode, Signed, HELLO_PATH};
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::{of_root_commits, runtime_id};
    /// # use majordomus_cli::mesh::trust::TrustPolicy;
    /// # #[derive(Default)] struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
    /// # impl LinkTransport for Net {
    /// #   fn post(&self, e: &str, p: &str, m: &Signed) -> Result<LinkReply, String> {
    /// #     let peer = (self.0.lock().unwrap().get(e).and_then(Weak::upgrade))
    /// #         .ok_or_else(|| format!("{e}: nobody there"))?;
    /// #     Ok(if p == HELLO_PATH { peer.accept_hello(m) } else { peer.accept_sync(m) }) } }
    /// # let net = Arc::new(Net::default());
    /// # let runtime = |endpoint: &str| { let c = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: runtime_id(endpoint),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec![endpoint.into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(),
    /// #     trust: TrustConfig { policy: TrustPolicy::Tofu, allow: vec![] }, journal_path: None,
    /// #     registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::clone(&net) as Arc<dyn LinkTransport>, board: None,
    /// #     checkout: CheckoutFacts::default() }).unwrap();
    /// #   net.0.lock().unwrap().insert(endpoint.into(), Arc::downgrade(&c)); c };
    /// # let (a, b) = (runtime("a:1"), runtime("b:1"));
    /// let key = a.dial(&["b:1".into()]).unwrap();
    /// b.claim(&SessionInfo::named("s1", "cli"), vec!["docs".into()], None,
    ///     ClaimMode::Advisory, None).unwrap();
    ///
    /// // A asks; B's answer carries B's own events back, so one round settles both sides
    /// a.sync_with(&key).unwrap();
    /// assert_eq!(a.state().claims.len(), 1, "B answered with what A lacked");
    /// assert_eq!(b.status().counters.syncs_in, 1);
    ///
    /// // a round under no link this runtime issued is refused before its events are read
    /// let stranger = Signed { body: serde_json::json!({"link": "ff", "counter": 1}), sig: "".into() };
    /// assert_eq!(b.accept_sync(&stranger).refusal.unwrap().code, RefusalCode::Malformed);
    /// ```
    pub fn accept_sync(&self, message: &Signed) -> LinkReply {
        if self.stopped() {
            return LinkReply::refused(RefusalCode::NotActive, "cooperation is stopped");
        }
        if serde_json::to_vec(message)
            .map(|b| b.len())
            .unwrap_or(usize::MAX)
            > MAX_LINK_MESSAGE
        {
            return self.refuse_in(
                RefusalCode::Oversized,
                "the sync exceeds the message bound".into(),
                None,
            );
        }
        let request: SyncRequest = match serde_json::from_value(message.body.clone()) {
            Ok(r) => r,
            Err(e) => {
                return self.refuse_in(
                    RefusalCode::Malformed,
                    format!("not a sync request: {e}"),
                    None,
                )
            }
        };
        let runtime_key = {
            let mut table = self.table.lock().expect("cooperation table");
            let Some((key, instance)) = table.inbound_links.get(&request.link).cloned() else {
                drop(table);
                Self::count_refusal(&self.counters.refused_in, RefusalCode::UnknownLink);
                return LinkReply::refused(
                    RefusalCode::UnknownLink,
                    "no such link here: say hello",
                );
            };
            let peer = table
                .peers
                .get_mut(&key)
                .expect("an indexed link has a peer");
            if instance != request.instance || !peer.inbound.contains_key(&instance) {
                drop(table);
                Self::count_refusal(&self.counters.refused_in, RefusalCode::UnknownLink);
                return LinkReply::refused(
                    RefusalCode::UnknownLink,
                    "the link belongs to a previous instance: say hello",
                );
            }
            if !verify_signed(&peer.card.pk, Domain::SyncRequest, message) {
                drop(table);
                return self.refuse_in(
                    RefusalCode::Signature,
                    "the sync's signature is not the linked peer's".into(),
                    Some(key),
                );
            }
            let inbound = peer
                .inbound
                .get_mut(&instance)
                .expect("an indexed link is inbound");
            if request.counter <= inbound.counter {
                drop(table);
                return self.refuse_in(
                    RefusalCode::Replay,
                    "the sync counter did not rise".into(),
                    Some(key),
                );
            }
            inbound.counter = request.counter;
            inbound.last_exchange = Instant::now();
            peer.last_exchange = Some(Instant::now());
            peer.expired = false;
            key
        };
        let report = self
            .journal
            .ingest(&request.events, &|e| self.origin_accept(e));
        self.journal.merge_marks(
            &request.marks,
            &|pk| self.trust_of_key(pk).is_trusted(),
            self.expiry(),
        );
        self.counters.syncs_in.fetch_add(1, Ordering::Relaxed);
        if report.accepted > 0 || report.rejected_total() > 0 {
            tracing::debug!(runtime_id = %self.own_key, peer = %runtime_key, accepted = report.accepted, duplicate = report.duplicate, rejected = report.rejected_total(), "mesh sync ingested");
        }
        let marks = self.journal.marks_for(&request.marks);
        let answer =
            self.sync_within_bound(Domain::SyncAnswer, &request.marks, |events| SyncAnswer {
                link: request.link.clone(),
                counter: request.counter,
                marks: marks.clone(),
                events,
                report: report.clone(),
            });
        match answer {
            Ok((signed, served)) => {
                self.counters
                    .events_served
                    .fetch_add(served as u64, Ordering::Relaxed);
                LinkReply::accepted(signed)
            }
            Err(e) => LinkReply::refused(RefusalCode::Oversized, e),
        }
    }

    /// Sign a sync message carrying as many of the events `peer` lacks as fit: the bytes
    /// left under [`MAX_LINK_MESSAGE`] once everything else in the message is serialized,
    /// and never more than [`SYNC_EVENT_BUDGET`]. Answers the message and how many events it
    /// carries.
    ///
    /// The event budget was a constant that ignored what the marks weigh: a journal at its
    /// stream bounds sends marks of hundreds of kilobytes, and those with a full budget of
    /// events made a message the peer refuses as oversized, round after round, so a busy
    /// journal stopped replicating (I2139). The size is checked on the message as signed,
    /// where it is built, and an event that would take it over is left for the next round.
    fn sync_within_bound<T: serde::Serialize>(
        &self,
        domain: Domain,
        peer: &Marks,
        message: impl Fn(Vec<MeshEvent>) -> T,
    ) -> Result<(Signed, usize), String> {
        let signed = |events: Vec<MeshEvent>| -> Result<(Signed, usize), String> {
            let body = serde_json::to_value(message(events)).map_err(json_text)?;
            let signed = sign(&self.identity, domain, body);
            // a message that cannot be written out is no message under the bound
            let size = serde_json::to_vec(&signed).map_or(usize::MAX, |b| b.len());
            Ok((signed, size))
        };
        let (bare, overhead) = signed(Vec::new())?;
        if overhead > MAX_LINK_MESSAGE {
            return Err(format!(
                "a sync message without events is {overhead} bytes, over the {MAX_LINK_MESSAGE}-byte link bound"
            ));
        }
        let budget = (MAX_LINK_MESSAGE - overhead).min(SYNC_EVENT_BUDGET);
        let mut events = self.journal.missing_for(peer, budget);
        // compact JSON puts the events in the empty array the bare message carries, one
        // comma between each two: the size is known before it is serialized again
        let sizes: Vec<usize> = events
            .iter()
            .map(|e| serde_json::to_vec(e).map_or(MAX_LINK_MESSAGE, |b| b.len()))
            .collect();
        let mut total = overhead + sizes.iter().sum::<usize>() + sizes.len().saturating_sub(1);
        while total > MAX_LINK_MESSAGE && !events.is_empty() {
            events.pop();
            total -= sizes[events.len()] + usize::from(!events.is_empty());
        }
        if events.is_empty() {
            return Ok((bare, 0));
        }
        loop {
            let count = events.len();
            let (message, size) = signed(events.clone())?;
            if size <= MAX_LINK_MESSAGE {
                return Ok((message, count));
            }
            // the budget does not count the separators, and one event always goes: drop
            // from the end until the message fits; the rest follow next round
            events.pop();
            if events.is_empty() {
                return Ok((bare, 0));
            }
        }
    }

    // ------------------------------------------------------------------ dialing

    fn refuse_out(
        &self,
        endpoint: &str,
        refusal: LinkRefusal,
        runtime: Option<String>,
    ) -> RoundError {
        Self::count_refusal(&self.counters.refused_out, refusal.code);
        tracing::warn!(runtime_id = %self.own_key, endpoint = %endpoint, code = refusal.code.as_str(), detail = %refusal.detail, "mesh link not established");
        remember_refusal(
            &mut self.table.lock().expect("cooperation table"),
            endpoint.to_string(),
            Refused {
                refusal: refusal.clone(),
                runtime,
                direction: "outbound",
                at: rfc3339_now(),
            },
        );
        RoundError::Refused(refusal)
    }

    /// Say hello at each endpoint in turn until one welcomes this runtime; verify the
    /// welcome as strictly as a hello is verified. Returns the peer's runtime key.
    ///
    /// A peer is dialed by its endpoints rather than by one address because a machine
    /// answers at several and only it knows which of them a caller can reach; the key that
    /// comes back is what the link is remembered by, so a peer that moves between
    /// addresses is still the same peer. Verifying the welcome as strictly as a hello is
    /// what keeps the trust decision symmetrical — dialing somebody is not a reason to
    /// believe what answers.
    ///
    /// ```
    /// # use std::collections::BTreeMap;
    /// # use std::sync::{Arc, Mutex, Weak};
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::{LinkReply, LinkTransport, Signed, HELLO_PATH};
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::{of_root_commits, runtime_id};
    /// # use majordomus_cli::mesh::trust::TrustPolicy;
    /// # #[derive(Default)] struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
    /// # impl LinkTransport for Net {
    /// #   fn post(&self, e: &str, p: &str, m: &Signed) -> Result<LinkReply, String> {
    /// #     let peer = (self.0.lock().unwrap().get(e).and_then(Weak::upgrade))
    /// #         .ok_or_else(|| format!("{e}: nobody there"))?;
    /// #     Ok(if p == HELLO_PATH { peer.accept_hello(m) } else { peer.accept_sync(m) }) } }
    /// # let net = Arc::new(Net::default());
    /// # let runtime = |endpoint: &str| { let c = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: runtime_id(endpoint),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec![endpoint.into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(),
    /// #     trust: TrustConfig { policy: TrustPolicy::Tofu, allow: vec![] }, journal_path: None,
    /// #     registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::clone(&net) as Arc<dyn LinkTransport>, board: None,
    /// #     checkout: CheckoutFacts::default() }).unwrap();
    /// #   net.0.lock().unwrap().insert(endpoint.into(), Arc::downgrade(&c)); c };
    /// # let (a, b) = (runtime("a:1"), runtime("b:1"));
    /// // the first address is dead, the second answers: one peer, found at the one that works
    /// let key = a.dial(&["nowhere:1".into(), "b:1".into()]).unwrap();
    /// assert_eq!(key, b.runtime_key());
    /// assert_eq!(a.peers()[0].endpoint.as_deref(), Some("b:1"));
    ///
    /// // dialing this runtime's own endpoint is a refusal, not a link to itself
    /// a.dial(&["a:1".into()]).expect_err("a runtime does not cooperate with itself");
    /// ```
    pub fn dial(&self, endpoints: &[String]) -> Result<String, RoundError> {
        self.dial_to(None, endpoints)
    }

    /// [`Cooperation::dial`], addressed: when the dialer knows the runtime key it means to
    /// reach, the hello names it inside its signed bytes, and any other runtime that receives
    /// a copy refuses it as `misaddressed`.
    pub(crate) fn dial_to(
        &self,
        to: Option<&str>,
        endpoints: &[String],
    ) -> Result<String, RoundError> {
        let hello = Hello {
            proto_min: LINK_PROTOCOL_MIN,
            proto_max: LINK_PROTOCOL_MAX,
            card: self.card.clone(),
            nonce: fresh_token(),
            ts: super::protocol::now(),
            to: to.map(str::to_string),
        };
        let body =
            serde_json::to_value(&hello).map_err(|e| RoundError::Unreachable(e.to_string()))?;
        let message = sign(&self.identity, Domain::Hello, body);
        let mut last = "no endpoint".to_string();
        for endpoint in endpoints {
            let started = Instant::now();
            let reply = match self.transport.post(endpoint, HELLO_PATH, &message) {
                Ok(reply) => reply,
                Err(e) => {
                    last = e;
                    continue;
                }
            };
            if let Some(refusal) = reply.refusal {
                return Err(self.refuse_out(endpoint, refusal, None));
            }
            let Some(signed) = reply.signed else {
                return Err(self.refuse_out(
                    endpoint,
                    LinkRefusal::new(RefusalCode::Malformed, "an empty reply"),
                    None,
                ));
            };
            let welcome: Welcome = match serde_json::from_value(signed.body.clone()) {
                Ok(w) => w,
                Err(e) => {
                    return Err(self.refuse_out(
                        endpoint,
                        LinkRefusal::new(RefusalCode::Malformed, format!("not a welcome: {e}")),
                        None,
                    ))
                }
            };
            if let Err(e) = welcome.card.check() {
                return Err(self.refuse_out(
                    endpoint,
                    LinkRefusal::new(RefusalCode::Malformed, e),
                    None,
                ));
            }
            let runtime = welcome.card.runtime_key();
            let check = if !verify_signed(&welcome.card.pk, Domain::Welcome, &signed) {
                Some((
                    RefusalCode::Signature,
                    "the welcome's signature does not verify".to_string(),
                ))
            } else if welcome.nonce != hello.nonce {
                Some((
                    RefusalCode::Replay,
                    "the welcome answers another hello".into(),
                ))
            } else if welcome.ts.abs_diff(super::protocol::now()) > MAX_LINK_SKEW_SECONDS {
                Some((
                    RefusalCode::Stale,
                    "the welcome's clock is outside the skew window".into(),
                ))
            } else if negotiate(welcome.proto, welcome.proto).is_none() {
                Some((
                    RefusalCode::ProtocolUnsupported,
                    format!("the peer chose protocol {}", welcome.proto),
                ))
            } else if runtime.as_deref() == Some(self.own_key.as_str()) {
                Some((
                    RefusalCode::SelfLink,
                    "that endpoint is this runtime".into(),
                ))
            } else if welcome.card.repo != self.repository.id {
                Some((
                    RefusalCode::RepositoryMismatch,
                    format!("the peer serves repository {}", welcome.card.repo),
                ))
            } else if !self.trust_of_key(&welcome.card.pk).is_trusted() {
                Some((
                    RefusalCode::Untrusted,
                    "the peer's key is not trusted here: discovery is not trust".into(),
                ))
            } else {
                None
            };
            if let Some((code, detail)) = check {
                return Err(self.refuse_out(endpoint, LinkRefusal::new(code, detail), runtime));
            }
            let key = runtime.expect("a checked card has a runtime key");
            let verdict = self.trust_of_key(&welcome.card.pk);
            let mut table = self.table.lock().expect("cooperation table");
            if !table.peers.contains_key(&key) && table.peers.len() >= MAX_PEERS {
                drop(table);
                return Err(self.refuse_out(
                    endpoint,
                    LinkRefusal::new(RefusalCode::Capacity, "the peer table is full"),
                    Some(key),
                ));
            }
            let expiry = self.expiry();
            let peer = table.peers.entry(key.clone()).or_insert_with(|| PeerLink {
                card: welcome.card.clone(),
                trust: verdict.clone(),
                proto: welcome.proto,
                outbound: None,
                inbound: BTreeMap::new(),
                last_exchange: None,
                linked_at: rfc3339_now(),
                rtt: None,
                failures: 0,
                last_error: None,
                handshakes: 0,
                reconnects: 0,
                restarts: 0,
                expired: false,
            });
            let instance = welcome.card.instance.clone();
            if !peer.knows_instance(&instance) {
                // a new instance while another of its runtime still exchanges with this one
                // is a second process of one checkout, not a restart (I3606)
                if peer.live_instances(expiry, &instance).is_empty() {
                    peer.restarts += 1;
                    self.counters.restarts.fetch_add(1, Ordering::Relaxed);
                    peer.linked_at = rfc3339_now();
                }
            } else if peer.handshakes > 0 {
                peer.reconnects += 1;
                self.counters.reconnects.fetch_add(1, Ordering::Relaxed);
            }
            peer.card = welcome.card.clone();
            peer.trust = verdict;
            peer.proto = welcome.proto;
            peer.outbound = Some(Outbound {
                link: welcome.link.clone(),
                endpoint: endpoint.clone(),
                instance,
                last_exchange: Instant::now(),
                counter: 0,
                remote_marks: welcome.marks.clone(),
                last_round: IngestReport::default(),
            });
            peer.last_exchange = Some(Instant::now());
            peer.rtt = Some(started.elapsed());
            peer.failures = 0;
            peer.last_error = None;
            peer.handshakes += 1;
            peer.expired = false;
            table.refused.remove(endpoint);
            drop(table);
            self.journal.merge_marks(
                &welcome.marks,
                &|pk| self.trust_of_key(pk).is_trusted(),
                self.expiry(),
            );
            self.counters.handshakes_out.fetch_add(1, Ordering::Relaxed);
            tracing::info!(runtime_id = %self.own_key, peer = %key, endpoint = %endpoint, link_id = %welcome.link, "mesh link established");
            return Ok(key);
        }
        self.counters.dial_failures.fetch_add(1, Ordering::Relaxed);
        Err(RoundError::Unreachable(last))
    }

    /// One sync round with a peer this runtime dials: push what the peer lacks, take what
    /// this runtime lacks, in one exchange.
    ///
    /// Only the dialing side runs rounds, so a link has one driver and one counter however
    /// many threads hold it; an inbound-only peer is synced by its own side. A round is
    /// bounded by an event budget rather than by time, so a runtime that has been away for
    /// a day catches up over several rounds instead of one that never finishes.
    ///
    /// ```
    /// # use std::collections::BTreeMap;
    /// # use std::sync::{Arc, Mutex, Weak};
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
    /// # use majordomus_cli::mesh::link::{LinkReply, LinkTransport, Signed, HELLO_PATH};
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::{of_root_commits, runtime_id};
    /// # use majordomus_cli::mesh::trust::TrustPolicy;
    /// # #[derive(Default)] struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
    /// # impl LinkTransport for Net {
    /// #   fn post(&self, e: &str, p: &str, m: &Signed) -> Result<LinkReply, String> {
    /// #     let peer = (self.0.lock().unwrap().get(e).and_then(Weak::upgrade))
    /// #         .ok_or_else(|| format!("{e}: nobody there"))?;
    /// #     Ok(if p == HELLO_PATH { peer.accept_hello(m) } else { peer.accept_sync(m) }) } }
    /// # let net = Arc::new(Net::default());
    /// # let runtime = |endpoint: &str| { let c = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: runtime_id(endpoint),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec![endpoint.into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(),
    /// #     trust: TrustConfig { policy: TrustPolicy::Tofu, allow: vec![] }, journal_path: None,
    /// #     registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::clone(&net) as Arc<dyn LinkTransport>, board: None,
    /// #     checkout: CheckoutFacts::default() }).unwrap();
    /// #   net.0.lock().unwrap().insert(endpoint.into(), Arc::downgrade(&c)); c };
    /// # let (a, b) = (runtime("a:1"), runtime("b:1"));
    /// let key = a.dial(&["b:1".into()]).unwrap();
    /// a.claim(&SessionInfo::named("s1", "cli"), vec!["apps".into()], None,
    ///     ClaimMode::Exclusive, None).unwrap();
    ///
    /// for _ in 0..2 {
    ///     a.journal().beat_own();
    ///     a.sync_with(&key).unwrap();
    /// }
    /// assert_eq!(a.state().digest, b.state().digest, "the two now hold one state");
    ///
    /// // B's own claims come back over the same rounds, without B dialing anybody
    /// b.claim(&SessionInfo::named("s2", "cli"), vec!["docs".into()], None,
    ///     ClaimMode::Exclusive, None).unwrap();
    /// b.journal().beat_own();
    /// a.sync_with(&key).unwrap();
    /// assert_eq!(a.state().claims.len(), 2);
    /// ```
    pub fn sync_with(&self, runtime_key: &str) -> Result<(), RoundError> {
        // One round per link at a time: a verification and a worker (or two workers for one
        // peer) racing on the counter would refuse each other's rounds as replays.
        let round = {
            let mut rounds = self.rounds.lock().expect("sync rounds");
            Arc::clone(rounds.entry(runtime_key.to_string()).or_default())
        };
        let _round = round.lock().expect("sync round");
        let (out, pk) = {
            let mut table = self.table.lock().expect("cooperation table");
            let Some(peer) = table.peers.get_mut(runtime_key) else {
                return Err(RoundError::NoLink);
            };
            let Some(out) = peer.outbound.as_mut() else {
                return Err(RoundError::NoLink);
            };
            out.counter += 1;
            (out.clone(), peer.card.pk.clone())
        };
        let marks = self.journal.marks_for(&out.remote_marks);
        let (message, sent) = self
            .sync_within_bound(Domain::SyncRequest, &out.remote_marks, |events| {
                SyncRequest {
                    link: out.link.clone(),
                    counter: out.counter,
                    instance: self.card.instance.clone(),
                    marks: marks.clone(),
                    events,
                }
            })
            .map_err(RoundError::Unreachable)?;
        let sent = sent as u64;
        // The push is counted as the request leaves, not when its answer returns. The peer
        // holds these events from the moment it ingests them, before its answer is written,
        // so a count taken on the answer trails every reading of the peer: in between, the
        // events are held there and not yet sent here, and the count that lands a moment
        // later reads as an event that travelled twice. The peer counts what it serves the
        // same way, as it forms the answer. A round that fails after this has still put its
        // events on the wire, and a round that sends them again counts them again.
        self.counters.events_sent.fetch_add(sent, Ordering::Relaxed);
        let started = Instant::now();
        let failed = |why: String| {
            self.counters.syncs_failed.fetch_add(1, Ordering::Relaxed);
            let mut table = self.table.lock().expect("cooperation table");
            if let Some(peer) = table.peers.get_mut(runtime_key) {
                peer.failures += 1;
                peer.last_error = Some(why.clone());
            }
            why
        };
        let reply = match self.transport.post(&out.endpoint, SYNC_PATH, &message) {
            Ok(reply) => reply,
            Err(e) => return Err(RoundError::Unreachable(failed(e))),
        };
        if let Some(refusal) = reply.refusal {
            failed(refusal.to_string());
            if refusal.code == RefusalCode::UnknownLink {
                let mut table = self.table.lock().expect("cooperation table");
                if let Some(peer) = table.peers.get_mut(runtime_key) {
                    peer.outbound = None;
                }
            }
            Self::count_refusal(&self.counters.refused_out, refusal.code);
            return Err(RoundError::Refused(refusal));
        }
        let Some(signed) = reply.signed else {
            return Err(RoundError::Unreachable(failed(
                "an empty sync reply".into(),
            )));
        };
        let answer: SyncAnswer = match serde_json::from_value(signed.body.clone()) {
            Ok(a) => a,
            Err(e) => {
                return Err(RoundError::Unreachable(failed(format!(
                    "not a sync answer: {e}"
                ))))
            }
        };
        if !verify_signed(&pk, Domain::SyncAnswer, &signed)
            || answer.link != out.link
            || answer.counter != out.counter
        {
            return Err(RoundError::Refused(LinkRefusal::new(
                RefusalCode::Signature,
                failed("the sync answer is not the linked peer's answer to this round".into()),
            )));
        }
        let round = self
            .journal
            .ingest(&answer.events, &|e| self.origin_accept(e));
        self.journal.merge_marks(
            &answer.marks,
            &|pk| self.trust_of_key(pk).is_trusted(),
            self.expiry(),
        );
        {
            let mut table = self.table.lock().expect("cooperation table");
            if let Some(peer) = table.peers.get_mut(runtime_key) {
                if let Some(o) = peer.outbound.as_mut() {
                    o.remote_marks = answer.marks;
                    o.last_round = round;
                    o.last_exchange = Instant::now();
                }
                peer.last_exchange = Some(Instant::now());
                peer.rtt = Some(started.elapsed());
                peer.failures = 0;
                peer.last_error = None;
                peer.expired = false;
            }
        }
        self.counters.syncs_out.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    // ------------------------------------------------------------------ supervision

    fn targets(&self) -> Vec<Target> {
        let mut targets: Vec<Target> = self
            .config
            .seeds
            .iter()
            .map(|seed| Target {
                id: format!("seed:{seed}"),
                key: None,
                endpoints: vec![seed.trim_start_matches("http://").to_string()],
            })
            .collect();
        targets.extend(dial_targets(
            &self.registry.list(),
            &self.repository.id,
            &self.own_key,
            |public_key| self.trust_of_key(public_key).is_trusted(),
        ));
        targets
    }

    fn reconcile_workers(self: &Arc<Self>) {
        let targets = self.targets();
        let mut table = self.table.lock().expect("cooperation table");
        let wanted: Vec<String> = targets.iter().map(|t| t.id.clone()).collect();
        table.workers.retain(|id, flag| {
            let keep = wanted.contains(id);
            if !keep {
                flag.store(true, Ordering::SeqCst);
            }
            keep
        });
        for target in targets {
            if table.workers.contains_key(&target.id) {
                continue;
            }
            let flag = Arc::new(AtomicBool::new(false));
            table.workers.insert(target.id.clone(), Arc::clone(&flag));
            let me = Arc::clone(self);
            me.counters.threads.fetch_add(1, Ordering::SeqCst);
            let _ = std::thread::Builder::new()
                .name("majordomus-mesh-link".into())
                .spawn(move || {
                    me.work(target, flag);
                    me.counters.threads.fetch_sub(1, Ordering::SeqCst);
                });
        }
    }

    /// Whether this runtime should dial a known peer: the lower runtime key dials, and
    /// the higher one dials only when nothing has arrived from the peer lately — so a
    /// pair keeps one link when both can reach each other, and two when only one can.
    fn should_dial(&self, key: &str) -> bool {
        if self.own_key.as_str() < key {
            return true;
        }
        let table = self.table.lock().expect("cooperation table");
        let quiet = 3 * self.heartbeat();
        !table.peers.get(key).is_some_and(|p| {
            !p.inbound.is_empty() && p.last_exchange.is_some_and(|t| t.elapsed() <= quiet)
        })
    }

    fn outbound_key(&self, key: &str) -> bool {
        let table = self.table.lock().expect("cooperation table");
        table.peers.get(key).is_some_and(|p| p.outbound.is_some())
    }

    fn work(&self, target: Target, flag: Arc<AtomicBool>) {
        let mut learned = target.key.clone();
        let mut failures: u32 = 0;
        // An answerer that restarted forgets the link and answers `unknown_link` once; the
        // dialer says hello again at once. One that keeps answering it is retried no faster
        // than a heartbeat, or a peer that welcomes and refuses every sync drives a busy loop.
        let mut unknown_in_a_row: u32 = 0;
        while !self.stopped() && !flag.load(Ordering::SeqCst) {
            let linked = learned
                .as_deref()
                .filter(|k| self.outbound_key(k))
                .map(str::to_string);
            let outcome = match linked {
                Some(key) => self.sync_with(&key),
                None => {
                    let may = target.key.as_deref().is_none_or(|k| self.should_dial(k));
                    if !may {
                        self.sleep(self.heartbeat());
                        continue;
                    }
                    // addressed whenever the runtime behind the endpoints is known
                    let to = learned.as_deref().or(target.key.as_deref());
                    match self.dial_to(to, &target.endpoints) {
                        Ok(key) => {
                            learned = Some(key.clone());
                            // A fresh link syncs at once: the peer should see this
                            // runtime's state now, not a heartbeat from now.
                            self.sync_with(&key)
                        }
                        Err(e) => Err(e),
                    }
                }
            };
            let delay = self.after_round(&outcome, &mut failures, &mut unknown_in_a_row);
            self.sleep(delay);
        }
    }

    /// How long [`Self::work`] waits after a round that ended in `outcome`, with the counts of
    /// failed rounds and of `unknown_link` answers in a row carried from round to round.
    fn after_round(
        &self,
        outcome: &Result<(), RoundError>,
        failures: &mut u32,
        unknown_in_a_row: &mut u32,
    ) -> Duration {
        match outcome {
            Ok(()) => {
                *failures = 0;
                *unknown_in_a_row = 0;
                self.heartbeat()
            }
            Err(RoundError::Refused(r)) if r.code == RefusalCode::UnknownLink => {
                *failures = 0;
                *unknown_in_a_row = unknown_in_a_row.saturating_add(1);
                if *unknown_in_a_row == 1 {
                    Duration::ZERO
                } else {
                    self.heartbeat()
                }
            }
            Err(RoundError::Refused(_)) => {
                *failures = failures.saturating_add(3).min(6);
                self.backoff(*failures)
            }
            Err(_) => {
                *failures = failures.saturating_add(1).min(6);
                self.backoff(*failures)
            }
        }
    }

    /// Heartbeat × 2^failures, never beyond the expiry: an unreachable peer is asked less
    /// and less, and still within one expiry of coming back.
    fn backoff(&self, failures: u32) -> Duration {
        let factor = 1u32 << failures.min(6);
        (self.heartbeat() * factor).min(self.expiry().max(self.heartbeat()))
    }

    fn expire_links(&self) {
        let expiry = self.expiry();
        let mut table = self.table.lock().expect("cooperation table");
        let mut dropped_links = Vec::new();
        let mut gone = Vec::new();
        for (key, peer) in table.peers.iter_mut() {
            let age = peer.last_exchange.map(|t| t.elapsed());
            // an instance that stopped while another of its runtime goes on: its links are
            // dropped, and the stop is the restart its successor's hello did not count (I3606).
            // An instance heard on either link is live, so a quiet inbound link beside an
            // outbound one that carries its rounds is no stop.
            let live = peer.live_instances(expiry, "");
            if !live.is_empty() {
                let mut stopped: BTreeSet<String> = peer.inbound.keys().cloned().collect();
                stopped.extend(peer.outbound.iter().map(|o| o.instance.clone()));
                for instance in stopped.difference(&live) {
                    dropped_links.extend(peer.inbound.remove(instance).map(|i| i.link));
                    peer.outbound.take_if(|o| o.instance == *instance);
                    peer.restarts += 1;
                    self.counters.restarts.fetch_add(1, Ordering::Relaxed);
                    tracing::info!(runtime_id = %self.own_key, peer = %key, instance = %instance, "mesh link of a stopped instance dropped: another instance of the runtime goes on");
                }
            }
            if age.is_some_and(|a| a > expiry) && !peer.expired {
                peer.expired = true;
                dropped_links.extend(peer.drop_inbound());
                peer.outbound = None;
                self.counters.peers_expired.fetch_add(1, Ordering::Relaxed);
                tracing::warn!(runtime_id = %self.own_key, peer = %key, "mesh link expired: no exchange within the expiry");
            }
            if age.is_some_and(|a| a > expiry + PEER_RETENTION) {
                gone.push(key.clone());
            }
        }
        for link in dropped_links {
            table.inbound_links.remove(&link);
        }
        for key in gone {
            table.peers.remove(&key);
        }
    }

    fn state_of(&self, peer: &PeerLink) -> LinkState {
        let Some(age) = peer.last_exchange.map(|t| t.elapsed()) else {
            return LinkState::Connecting;
        };
        let expiry = self.expiry();
        if peer.expired || age > expiry {
            LinkState::Expired
        } else if age <= 2 * self.heartbeat() + Duration::from_secs(1) {
            LinkState::Connected
        } else if age <= expiry / 2 {
            LinkState::Degraded
        } else {
            LinkState::Unreachable
        }
    }

    // ------------------------------------------------------------------ reading

    /// Every peer this runtime has a link to, including the ones that have expired and not
    /// yet been forgotten. An expired peer is kept for a retention window rather than
    /// dropped on the spot, because "the peer I had is gone" is the answer a person needs
    /// when a machine stops answering, and a list that silently shrinks tells them nothing.
    ///
    /// ```
    /// # use std::collections::BTreeMap;
    /// # use std::sync::{Arc, Mutex, Weak};
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::{LinkReply, LinkTransport, Signed, HELLO_PATH};
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::{of_root_commits, runtime_id};
    /// # use majordomus_cli::mesh::trust::TrustPolicy;
    /// # #[derive(Default)] struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
    /// # impl LinkTransport for Net {
    /// #   fn post(&self, e: &str, p: &str, m: &Signed) -> Result<LinkReply, String> {
    /// #     let peer = (self.0.lock().unwrap().get(e).and_then(Weak::upgrade))
    /// #         .ok_or_else(|| format!("{e}: nobody there"))?;
    /// #     Ok(if p == HELLO_PATH { peer.accept_hello(m) } else { peer.accept_sync(m) }) } }
    /// # let net = Arc::new(Net::default());
    /// # let runtime = |endpoint: &str| { let c = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: runtime_id(endpoint),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec![endpoint.into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(),
    /// #     trust: TrustConfig { policy: TrustPolicy::Tofu, allow: vec![] }, journal_path: None,
    /// #     registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::clone(&net) as Arc<dyn LinkTransport>, board: None,
    /// #     checkout: CheckoutFacts::default() }).unwrap();
    /// #   net.0.lock().unwrap().insert(endpoint.into(), Arc::downgrade(&c)); c };
    /// # let (a, b, c) = (runtime("a:1"), runtime("b:1"), runtime("c:1"));
    /// a.dial(&["b:1".into()]).unwrap();
    /// a.dial(&["c:1".into()]).unwrap();
    ///
    /// let keys: Vec<String> = a.peers().into_iter().map(|p| p.runtime).collect();
    /// assert_eq!(keys.len(), 2, "one entry per runtime, whoever dialed whom");
    /// assert!(keys.iter().any(|k| k == b.runtime_key()), "B is one of them");
    /// assert!(keys.iter().any(|k| k == c.runtime_key()), "and C is the other");
    /// assert_eq!(b.peers().len(), 1, "B was dialed once and holds one peer");
    /// ```
    pub fn peers(&self) -> Vec<PeerView> {
        let table = self.table.lock().expect("cooperation table");
        let own_node = self.identity.public.node_id.as_str();
        table
            .peers
            .iter()
            .map(|(key, peer)| PeerView {
                runtime: key.clone(),
                node: key[..32].to_string(),
                instance: peer.card.instance.clone(),
                name: peer.card.name.clone(),
                version: peer.card.version.clone(),
                local: &key[..32] == own_node,
                trust: peer.trust.clone(),
                protocol: peer.proto,
                features: peer.card.features.clone(),
                endpoints: peer.card.endpoints.clone(),
                state: self.state_of(peer),
                outbound: peer.outbound.is_some(),
                inbound: !peer.inbound.is_empty(),
                endpoint: peer.outbound.as_ref().map(|o| o.endpoint.clone()),
                last_exchange_ms: peer.last_exchange.map(|t| t.elapsed().as_millis() as u64),
                rtt_ms: peer.rtt.map(|d| d.as_millis() as u64),
                failures: peer.failures,
                last_error: peer.last_error.clone(),
                handshakes: peer.handshakes,
                reconnects: peer.reconnects,
                restarts: peer.restarts,
                linked_at: peer.linked_at.clone(),
                instances: instances_of(peer),
            })
            .collect()
    }

    /// Every runtime whose link table holds more than one live instance — two processes
    /// serving one checkout — with each instance's endpoints; and every runtime the journal
    /// hears beating as more than one instance, with the endpoints the link table knows of
    /// each. What `mesh doctor`'s `instances` check reads (I3606).
    ///
    /// A runtime alone in the mesh is no doubled instance:
    ///
    /// ```
    /// use std::sync::Arc;
    ///
    /// use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::link::HttpTransport;
    /// use majordomus_cli::mesh::registry::MeshRegistry;
    /// use majordomus_cli::mesh::repository::of_root_commits;
    ///
    /// let cooperation = Cooperation::new(CooperationSetup {
    ///     identity: Arc::new(NodeIdentity::ephemeral().unwrap()),
    ///     runtime: "0000000000000001".into(),
    ///     repository: of_root_commits(&["root".into()]),
    ///     endpoints: vec!["127.0.0.1:9".into()],
    ///     version: "doc".into(),
    ///     config: CooperationConfig::default(),
    ///     trust: TrustConfig::default(),
    ///     journal_path: None,
    ///     registry: Arc::new(MeshRegistry::new()),
    ///     transport: Arc::new(HttpTransport),
    ///     board: None,
    ///     checkout: CheckoutFacts::default(),
    /// })
    /// .unwrap();
    /// assert!(cooperation.doubled_instances().is_empty());
    /// ```
    pub fn doubled_instances(&self) -> Vec<DoubledRuntime> {
        let expiry = self.expiry();
        // Keyed by runtime, then by instance: the map orders both, so no sort is needed.
        let mut doubled: BTreeMap<String, BTreeMap<String, InstanceView>> = BTreeMap::new();
        let table = self.table.lock().expect("cooperation table");
        for (key, peer) in &table.peers {
            let live = peer.live_instances(expiry, "");
            if live.len() > 1 {
                let instances = instances_of(peer)
                    .into_iter()
                    .filter(|i| live.contains(&i.instance))
                    .map(|i| (i.instance.clone(), i))
                    .collect();
                doubled.insert(key.clone(), instances);
            }
        }
        drop(table);
        merge_doubled(doubled, doubled_runtimes(&self.streams()))
    }

    /// Everything a person or an agent can ask about this runtime, in one reading: what it
    /// is, what it speaks, who it is linked to, what it refused, and what it has done.
    ///
    /// It is one call rather than several because the parts are only meaningful together —
    /// a peer count means nothing without the refusals beside it — and because two calls
    /// would be two moments, and a mesh changes between them.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let repository = of_root_commits(&["root".into()]);
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: repository.clone(), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// let status = cooperation.status();
    /// assert!(status.active, "this process is cooperating");
    /// assert_eq!(status.repository.unwrap().id, repository.id, "what links are matched on");
    /// assert_eq!(status.endpoints, ["127.0.0.1:9"], "where a peer would dial it");
    /// assert!(status.started_at.is_some(), "and since when");
    /// ```
    pub fn status(&self) -> CooperationStatus {
        let refused = {
            let table = self.table.lock().expect("cooperation table");
            table
                .refused
                .iter()
                .map(|(endpoint, r)| RefusedView {
                    endpoint: endpoint.clone(),
                    direction: r.direction.into(),
                    runtime: r.runtime.clone(),
                    refusal: r.refusal.clone(),
                    at: r.at.clone(),
                })
                .collect()
        };
        let c = &self.counters;
        let load = |a: &AtomicU64| a.load(Ordering::Relaxed);
        CooperationStatus {
            active: !self.stopped() && self.config.enabled,
            reason: if self.stopped() {
                Some("stopped".into())
            } else if !self.config.enabled {
                Some("cooperation is disabled in the mesh declaration".into())
            } else {
                None
            },
            runtime: Some(self.own_key.clone()),
            stream: Some(self.journal.own_stream().clone()),
            repository: Some(self.repository.clone()),
            protocol: (LINK_PROTOCOL_MIN, LINK_PROTOCOL_MAX),
            features: self.card.features.clone(),
            heartbeat_seconds: self.config.heartbeat_seconds,
            expiry_seconds: self.config.expiry_seconds,
            endpoints: self.card.endpoints.clone(),
            seeds: self.config.seeds.clone(),
            peers: self.peers(),
            refused,
            counters: CooperationCounters {
                handshakes_out: load(&c.handshakes_out),
                handshakes_in: load(&c.handshakes_in),
                dial_failures: load(&c.dial_failures),
                syncs_out: load(&c.syncs_out),
                syncs_failed: load(&c.syncs_failed),
                syncs_in: load(&c.syncs_in),
                events_sent: load(&c.events_sent),
                events_served: load(&c.events_served),
                reconnects: load(&c.reconnects),
                restarts: load(&c.restarts),
                peers_expired: load(&c.peers_expired),
                claims_refused: load(&c.claims_refused),
                threads: c.threads.load(Ordering::SeqCst),
                refused_in: c.refused_in.lock().expect("counters").clone(),
                refused_out: c.refused_out.lock().expect("counters").clone(),
            },
            journal: self.journal.tallies(),
            started_at: Some(self.started_at.clone()),
        }
    }

    /// The folded state, liveness judged on this runtime's clock now.
    ///
    /// It is computed on every call rather than kept, because the answer changes with the
    /// clock and not only with the events: nothing has to happen for a claim to expire, so
    /// a cached state would go quietly wrong while nothing was arriving. Two runtimes that
    /// hold the same events and agree about who is alive fold the same state, which is what
    /// the digest is for.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
    ///
    /// let empty = cooperation.state();
    /// assert!(empty.claims.is_empty());
    ///
    /// let session = SessionInfo::named("s1", "cli");
    /// let claim = cooperation
    ///     .claim(&session, vec!["apps".into()], None, ClaimMode::Exclusive, None)
    ///     .unwrap();
    /// let taken = cooperation.state();
    /// assert!(taken.claims[0].state.is_live());
    /// assert_ne!(taken.digest, empty.digest, "the digest is what a peer is compared to");
    ///
    /// cooperation.release(&claim.key).unwrap();
    /// assert!(!cooperation.state().claims[0].state.is_live(), "released, not forgotten");
    /// ```
    pub fn state(&self) -> CooperationState {
        self.state_at(Instant::now())
    }

    /// [`Cooperation::state`] with sessions' progress judged as if it were `now`: what the
    /// tests use to let a progress ttl pass without waiting for it.
    pub(crate) fn state_at(&self, now: Instant) -> CooperationState {
        let live = self.journal.stream_liveness(self.expiry());
        // A session's progress is judged by the ttl its own beat carries, plus the stream
        // expiry for another runtime's: the beat reached this one up to a round late (I3990).
        let grace = self.expiry();
        let mut state = fold_with(
            &self.journal.events(),
            &|s| {
                live.get(s)
                    .map(|(l, _)| *l)
                    .unwrap_or(StreamLiveness::Expired)
            },
            &|session| self.journal.session_progress_at(session, grace, now),
        );
        // A record's lease is read on this machine's clock, as a stream's beat is (I4665).
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        super::state::judge_record_leases(&mut state, unix);
        state
    }

    /// Write a typed coordination record, or a revision of one of this session's own
    /// (I4665), into this runtime's journal.
    ///
    /// Admission and the append happen under the claim admission lock, against the state
    /// folded now, and every refusal fails closed: a malformed record (`Invalid`), a path
    /// outside the session's live claims (`OutOfScope`), a revision of another session's
    /// record (`NotOwn` — supersede it instead), a revision that is not the current one
    /// (`StaleRevision`, naming the current one), an unknown record (`NotFound`), and a
    /// retry key reused for other content (`IdempotencyConflict`). A retry with the same key
    /// and content answers the first write and writes nothing. Conflicting plans and
    /// decisions of other authors are written and reported in the answer.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
    /// use majordomus_cli::mesh::records::{RecordKind, RecordWrite};
    ///
    /// let s1 = SessionInfo::named("s1", "cli");
    /// cooperation.claim(&s1, vec!["docs".into()], None, ClaimMode::Advisory, None).unwrap();
    /// let plan = RecordWrite { kind: Some(RecordKind::Plan), task: "I1".into(),
    ///     scope: vec!["docs/MESH.md".into()], title: "document records".into(),
    ///     ..RecordWrite::default() };
    /// let first = cooperation.write_record("s1", plan.clone()).unwrap();
    /// assert_eq!(first.revision, 1);
    ///
    /// // a revision names the revision it read
    /// let revised = RecordWrite { record: Some(first.key.clone()), revision: Some(1),
    ///     title: "document records and leases".into(), ..plan.clone() };
    /// assert_eq!(cooperation.write_record("s1", revised.clone()).unwrap().revision, 2);
    /// cooperation.write_record("s1", revised).expect_err("revision 1 is stale now");
    ///
    /// // and a scope nobody claimed is refused
    /// let outside = RecordWrite { scope: vec!["apps".into()], ..plan };
    /// cooperation.write_record("s1", outside).expect_err("apps is not claimed by s1");
    /// ```
    pub fn write_record(
        &self,
        session: &str,
        write: RecordWrite,
    ) -> Result<RecordWriteAnswer, CooperationError> {
        // Free text is where a pasted credential arrives: it is redacted before admission,
        // so a retry of the same text digests the same, and before anything is signed
        // (`.ai/repo/ci/mesh-event-fields.yaml`, `EventBody.RecordWritten.record`).
        let write = redacted_record(write);
        let _admission = self.admission.lock().expect("claim admission");
        let state = self.state();
        let fresh = format!("r-{}", &fresh_token()[..12]);
        let admitted = super::records::admit(
            &state.records,
            &state.claims,
            self.journal.own_stream(),
            session,
            write,
            &fresh,
            rfc3339_now(),
        )
        .map_err(CooperationError::of_record)?;
        let contended = |key: &str, conflicts: Vec<RecordConflict>| -> Vec<RecordConflict> {
            conflicts
                .into_iter()
                .filter(|c| c.first == key || c.second == key)
                .collect()
        };
        match admitted {
            Admission::Repeat { key, revision } => Ok(RecordWriteAnswer {
                conflicts: contended(&key, state.record_conflicts),
                key,
                revision: revision.revision,
                event: revision.event,
                lamport: revision.lamport,
                durability: Durability::Unknown,
                evidence: revision.evidence,
                repeated: true,
            }),
            Admission::Append(body) => {
                let key = self.own(&body.id);
                let (revision, evidence) = (body.revision, body.evidence());
                self.write(EventBody::RecordWritten { record: *body }, key.clone())
                    .map(|written| RecordWriteAnswer {
                        conflicts: contended(&key, self.state().record_conflicts),
                        key,
                        revision,
                        event: written.event,
                        lamport: written.lamport,
                        durability: written.durability,
                        evidence,
                        repeated: false,
                    })
            }
        }
    }

    /// Every stream's liveness and the milliseconds since its beat rose — the layer claims
    /// actually follow, which is not the layer links live on.
    ///
    /// A runtime this one has no link to is alive here as long as its beat keeps arriving
    /// through somebody else, and a runtime with a healthy link is dead here the moment it
    /// stops beating. That is what makes exclusivity survive a relay and a crash alike, and
    /// it is why this is worth reading beside [`Cooperation::peers`] rather than instead
    /// of it.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::StreamLiveness;
    ///
    /// cooperation.journal().beat_own();
    /// let streams = cooperation.streams();
    /// let (id, liveness, age) = &streams[0];
    ///
    /// assert_eq!(id, cooperation.journal().own_stream(), "a runtime hears itself first");
    /// assert_eq!(*liveness, StreamLiveness::Own, "never judged against its own clock");
    /// assert!(age.is_some(), "and it knows when it last beat");
    /// ```
    pub fn streams(&self) -> Vec<(StreamId, StreamLiveness, Option<u64>)> {
        self.journal
            .stream_liveness(self.expiry())
            .into_iter()
            .map(|(id, (l, age))| (id, l, age.map(|a| a.as_millis() as u64)))
            .collect()
    }

    /// Offer the build cache the node file at `file` declares, from the next heartbeat on;
    /// `None` offers nothing, and withdraws at the next heartbeat what was offered.
    pub(crate) fn serve_build_cache_from(&self, file: Option<PathBuf>) {
        self.build_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .file = file;
    }

    /// Probe this node's store and write the build-cache record that changed, if one did:
    /// an offer of a healthy store not offered yet or offered differently, a withdrawal of one
    /// that stopped answering or is no longer declared (`mesh::build_cache::offer`). Called on
    /// every heartbeat before the beat; the probe is bounded by
    /// [`super::build_cache::PROBE_BUDGET`].
    pub(crate) fn refresh_build_cache_offer(&self) -> Option<MeshEvent> {
        use super::build_cache::offer;
        let mut publisher = self
            .build_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = offer::current(
            publisher.file.as_deref(),
            self.journal.own_stream().node(),
            self.expiry(),
            super::build_cache::PROBE_BUDGET,
        );
        let body = offer::next_event(publisher.published.as_ref(), now.clone())
            .or_else(|| offer::refined_withdrawal(publisher.withdrawn.as_deref(), &now))?;
        self.write_build_cache_record(&mut publisher, body)
    }

    /// Append the build-cache record `body`; the offer is remembered as published only when
    /// the journal took it, so a refused record is tried again at the next heartbeat.
    fn write_build_cache_record(
        &self,
        publisher: &mut BuildCachePublisher,
        body: EventBody,
    ) -> Option<MeshEvent> {
        let (offered, withdrawn) = match &body {
            EventBody::BuildCacheOffered { offer } => (Some(offer.clone()), None),
            EventBody::BuildCacheWithdrawn { reason } => (None, Some(reason.clone())),
            _ => (None, None),
        };
        match self.journal.append_own(body) {
            Ok(event) => {
                publisher.published = offered;
                publisher.withdrawn = withdrawn;
                Some(event)
            }
            Err(e) => {
                tracing::warn!(runtime_id = %self.own_key, error = %e, "mesh build-cache record not written");
                None
            }
        }
    }

    /// The build-cache offers of the mesh as this runtime reads them now: each stream's newest
    /// record, read as an offer only when its signature verifies, the trust in force trusts
    /// its key, and its stream beat within the offer's lifetime and this runtime's expiry
    /// (`mesh::build_cache::offer::read`). What `mesh::build_cache::select` takes.
    pub(crate) fn build_cache_offers(&self) -> super::build_cache::offer::OfferReading {
        let ages = self.journal.stream_liveness(self.expiry());
        let records: Vec<MeshEvent> = self
            .journal
            .events()
            .into_iter()
            .filter(|e| super::build_cache::offer::KINDS.contains(&e.kind()))
            .collect();
        super::build_cache::offer::read(
            &records,
            &|pk| self.trust_of_key(pk).is_trusted(),
            &|s| ages.get(s).and_then(|(_, age)| *age),
            self.expiry(),
        )
    }

    /// Verify cooperation now: the local checks, then one sync round with every peer this
    /// runtime dials, and whether both sides hold the same marks afterwards.
    ///
    /// It acts rather than reports. Everything else here answers from what happened to
    /// arrive; this goes and asks, because the failure it exists to catch is the one where
    /// every counter looks reasonable and no traffic is actually crossing. It is therefore
    /// safe to run and not free: it writes nothing, but it costs a round per peer.
    ///
    /// ```
    /// # use std::collections::BTreeMap;
    /// # use std::sync::{Arc, Mutex, Weak};
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::{LinkReply, LinkTransport, Signed, HELLO_PATH};
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::{of_root_commits, runtime_id};
    /// # use majordomus_cli::mesh::trust::TrustPolicy;
    /// # #[derive(Default)] struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
    /// # impl LinkTransport for Net {
    /// #   fn post(&self, e: &str, p: &str, m: &Signed) -> Result<LinkReply, String> {
    /// #     let peer = (self.0.lock().unwrap().get(e).and_then(Weak::upgrade))
    /// #         .ok_or_else(|| format!("{e}: nobody there"))?;
    /// #     Ok(if p == HELLO_PATH { peer.accept_hello(m) } else { peer.accept_sync(m) }) } }
    /// # let net = Arc::new(Net::default());
    /// # let runtime = |endpoint: &str| { let c = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: runtime_id(endpoint),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec![endpoint.into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(),
    /// #     trust: TrustConfig { policy: TrustPolicy::Tofu, allow: vec![] }, journal_path: None,
    /// #     registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::clone(&net) as Arc<dyn LinkTransport>, board: None,
    /// #     checkout: CheckoutFacts::default() }).unwrap();
    /// #   net.0.lock().unwrap().insert(endpoint.into(), Arc::downgrade(&c)); c };
    /// # let (a, b) = (runtime("a:1"), runtime("b:1"));
    /// a.dial(&["b:1".into()]).unwrap();
    ///
    /// a.journal().beat_own();
    /// let report = a.verify();
    /// assert!(report.ok, "every check held and every round went through");
    /// assert_eq!(report.peers[0].converged, Some(true), "and the two hold the same marks");
    /// assert_eq!(report.digest, Some(b.state().digest), "which is one state, seen twice");
    /// ```
    pub fn verify(&self) -> MeshVerifyReport {
        let mut checks = Vec::new();
        let heartbeat = self.heartbeat();
        checks.push(MeshVerifyCheck {
            check: "cooperation".into(),
            ok: !self.stopped() && self.config.enabled,
            detail: format!(
                "runtime {} — heartbeat {}s, expiry {}s, link protocol {LINK_PROTOCOL_MIN}..{LINK_PROTOCOL_MAX}",
                self.own_key, self.config.heartbeat_seconds, self.config.expiry_seconds
            ),
            impact: None,
            remediation: None,
        });
        checks.push(MeshVerifyCheck {
            check: "repository".into(),
            ok: true,
            detail: format!(
                "{} from {:?}: {}",
                self.repository.id, self.repository.basis, self.repository.detail
            ),
            impact: None,
            remediation: None,
        });
        let loopback = super::address::loopback_only(&self.card.endpoints);
        checks.push(MeshVerifyCheck {
            check: "endpoints".into(),
            ok: true,
            detail: self.card.endpoints.join(", "),
            impact: loopback.then(|| {
                "only runtimes on this machine can dial this one; this runtime can still dial remote runtimes, and a link works in both directions once dialed".into()
            }),
            remediation: loopback.then(|| {
                "to be dialed from other machines, serve beyond loopback: majordomus serve --host 0.0.0.0 (or a deployment object), on a private network or an overlay".into()
            }),
        });
        let own_age = self
            .journal
            .stream_liveness(self.expiry())
            .get(self.journal.own_stream())
            .and_then(|(_, age)| *age);
        let beating = own_age.is_some_and(|a| a <= 2 * heartbeat + Duration::from_secs(1));
        checks.push(MeshVerifyCheck {
            check: "heartbeat".into(),
            ok: beating,
            detail: match own_age {
                Some(a) => format!("this runtime's beat rose {}ms ago", a.as_millis()),
                None => "this runtime has not beaten yet".into(),
            },
            impact: (!beating).then(|| "linked runtimes will expire this one and stop honouring its claims".into()),
            remediation: (!beating).then(|| "the cooperation thread is not running: restart the server (majordomus serve stop && majordomus serve ensure)".into()),
        });
        let tallies = self.journal.tallies();
        checks.push(MeshVerifyCheck {
            check: "journal".into(),
            ok: tallies.pending == 0,
            detail: format!(
                "{} events in {} streams; {} received, {} duplicates absorbed, {} rejected, {} pending, {} opaque",
                tallies.events, tallies.streams, tallies.received, tallies.duplicates, tallies.rejected, tallies.pending, tallies.opaque
            ),
            impact: (tallies.pending > 0).then(|| "events after a gap are held until the gap arrives; the state lags the stream they belong to".into()),
            remediation: (tallies.pending > 0).then(|| "a peer relays a partial stream: run mesh verify on the peers and compare their marks".into()),
        });
        checks.push(instances_check(&doubled_runtimes(&self.streams())));
        let refused = self.status().refused;
        let suspicious: Vec<&RefusedView> = refused
            .iter()
            .filter(|r| {
                matches!(
                    r.refusal.code,
                    RefusalCode::Untrusted
                        | RefusalCode::ProtocolUnsupported
                        | RefusalCode::Signature
                )
            })
            .collect();
        checks.push(MeshVerifyCheck {
            check: "refusals".into(),
            // A runtime of this repository refused for trust, protocol or signature is a
            // misconfiguration or an attack, never a healthy mesh. A repository mismatch is
            // isolation working and does not fail the verification.
            ok: suspicious.is_empty(),
            detail: if refused.is_empty() {
                "no candidate refused".into()
            } else {
                refused
                    .iter()
                    .map(|r| format!("{} {}: {}", r.endpoint, r.refusal.code.as_str(), r.refusal.detail))
                    .collect::<Vec<_>>()
                    .join("; ")
            },
            impact: (!suspicious.is_empty()).then(|| {
                "a runtime of this repository may be refused for trust, protocol or signature: it cooperates with nobody here".into()
            }),
            remediation: (!suspicious.is_empty()).then(|| {
                "untrusted: add its key (majordomus mesh identity on that machine) to trust.allow; protocol: upgrade the older executable; signature: that peer's identity file changed or the traffic is tampered".into()
            }),
        });

        let mut peers = Vec::new();
        // The rounds just run whose answer carried events and had every one refused: the
        // peer keeps offering what this runtime keeps refusing, and nothing crosses (I2825).
        let mut storms: Vec<(String, Rejection, u64, u64)> = Vec::new();
        for peer in self.peers() {
            if peer.outbound {
                let outcome = self.sync_with(&peer.runtime);
                let after = self.peers().into_iter().find(|p| p.runtime == peer.runtime);
                let (remote, round) = {
                    let table = self.table.lock().expect("cooperation table");
                    let out = table
                        .peers
                        .get(&peer.runtime)
                        .and_then(|p| p.outbound.as_ref());
                    (
                        out.map(|o| o.remote_marks.clone()),
                        out.map(|o| o.last_round.clone()),
                    )
                };
                if let Some(round) = round.filter(|_| outcome.is_ok()) {
                    storms.extend(storm_of(&peer.runtime, &round));
                }
                let converged = remote.map(|remote| {
                    let local = self.journal.marks();
                    local.keys().chain(remote.keys()).all(|s| {
                        local.get(s).map(|m| m.seq).unwrap_or(0)
                            == remote.get(s).map(|m| m.seq).unwrap_or(0)
                    })
                });
                peers.push(PeerVerdict {
                    runtime: peer.runtime.clone(),
                    state: after
                        .as_ref()
                        .map(|p| p.state)
                        .unwrap_or(LinkState::Expired),
                    dialed: true,
                    round_trip: Some(outcome.is_ok()),
                    rtt_ms: after.and_then(|p| p.rtt_ms),
                    converged,
                    detail: match outcome {
                        Ok(()) => "one sync round, signed both ways".into(),
                        Err(e) => e.to_string(),
                    },
                });
            } else {
                let fresh = peer.state == LinkState::Connected;
                peers.push(PeerVerdict {
                    runtime: peer.runtime.clone(),
                    state: peer.state,
                    dialed: false,
                    round_trip: None,
                    rtt_ms: peer.rtt_ms,
                    converged: None,
                    detail: match peer.last_exchange_ms {
                        Some(ms) if fresh => {
                            format!("the peer dials this runtime; last exchange {ms}ms ago")
                        }
                        Some(ms) => {
                            format!("the peer dials this runtime and has been silent {ms}ms")
                        }
                        None => "the peer has not exchanged anything yet".into(),
                    },
                });
            }
        }
        checks.push(rejections_check(&storms));
        // Declared seeds say that peers exist: a runtime with seeds and no connected peer has
        // verified nothing, however clean its local checks are.
        let connected = peers
            .iter()
            .filter(|p| p.state == LinkState::Connected)
            .count();
        let expected = self.config.seeds.len();
        let starved = expected > 0 && connected == 0;
        checks.push(MeshVerifyCheck {
            check: "links".into(),
            ok: !starved,
            detail: format!(
                "{connected} connected of {} linked peer(s); {expected} seed(s) declared",
                peers.len()
            ),
            impact: starved.then(|| {
                "the seeds this repository declares cooperate with nobody here: no claim, handover or review crosses".into()
            }),
            remediation: starved.then(|| {
                "read the refusals above; an unreachable seed is a network or bind problem — is the peer served beyond loopback?".into()
            }),
        });
        // An expired peer is listed with its state and does not fail the verification: a
        // peer that shut down cleanly is gone, not broken. A round that fails does.
        let ok = checks.iter().all(|c| c.ok)
            && peers
                .iter()
                .all(|p| p.state == LinkState::Expired || p.round_trip != Some(false));
        MeshVerifyReport {
            ok,
            runtime: Some(self.own_key.clone()),
            checks,
            peers,
            digest: Some(self.state().digest),
        }
    }

    // ------------------------------------------------------------------ operations

    fn write(&self, body: EventBody, key: String) -> Result<Written, CooperationError> {
        let appended = self
            .journal
            .append_acknowledged(body)
            .map_err(|e| CooperationError::Invalid(e.to_string()))?;
        Ok(Written {
            key,
            event: appended.event.id(),
            lamport: appended.event.lamport,
            durability: appended.durability,
            epoch: None,
        })
    }

    fn own(&self, local: &str) -> String {
        format!("{}/{local}", self.journal.own_stream())
    }

    fn session_exists(&self, state: &CooperationState, session: &str) -> bool {
        let key = self.own(session);
        state.sessions.iter().any(|s| s.key == key)
    }

    /// Open a session of this runtime, or say again what an open one is doing. One call
    /// serves both because a session is identified by its name and described by the rest:
    /// announcing a new intent under an existing name is an update every runtime folds the
    /// same way, and nothing has to be told apart from what came before.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::SessionInfo;
    ///
    /// let opened = cooperation.open_session(SessionInfo::named("s1", "claude-code")).unwrap();
    /// assert!(opened.key.ends_with("/s1"), "qualified by the stream that wrote it");
    ///
    /// let with_intent = SessionInfo { intent: Some("documenting the mesh".into()),
    ///     ..SessionInfo::named("s1", "claude-code") };
    /// cooperation.open_session(with_intent).unwrap();
    ///
    /// let sessions = cooperation.state().sessions;
    /// assert_eq!(sessions.len(), 1, "said again, not opened twice");
    /// assert_eq!(sessions[0].info.intent.as_deref(), Some("documenting the mesh"));
    /// ```
    pub fn open_session(&self, info: SessionInfo) -> Result<Written, CooperationError> {
        let key = self.own(&info.session);
        self.write(EventBody::SessionOpened { info }, key)
    }

    /// Close a session of this runtime; its claims end with it.
    ///
    /// Claims end with the session rather than having to be released one by one, because
    /// the commonest way for a worker to stop is not an orderly one: what a session held
    /// must be recoverable from the fact that it is over. Only this runtime may close its
    /// own sessions — a session on another runtime is closed by that runtime, or expires
    /// when it stops beating.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
    /// use majordomus_cli::mesh::state::SessionState;
    ///
    /// let session = SessionInfo::named("s1", "cli");
    /// cooperation.claim(&session, vec!["apps".into()], None, ClaimMode::Exclusive, None).unwrap();
    /// cooperation.close_session("s1").unwrap();
    ///
    /// let state = cooperation.state();
    /// assert_eq!(state.sessions[0].state, SessionState::Closed);
    /// assert!(!state.claims[0].state.is_live(), "nobody had to release it");
    ///
    /// // and a name this runtime never opened is not something it can close
    /// cooperation.close_session("s9").expect_err("no such session here");
    /// ```
    pub fn close_session(&self, session: &str) -> Result<Written, CooperationError> {
        let state = self.state();
        if !self.session_exists(&state, session) {
            return Err(CooperationError::NotFound(format!(
                "no session '{session}' on this runtime"
            )));
        }
        self.write(
            EventBody::SessionClosed {
                session: session.into(),
            },
            self.own(session),
        )
    }

    /// Close every open session of this runtime whose client process has ended, and answer
    /// the ids it closed (I3810).
    ///
    /// A session says goodbye in its client's end hook, and a client that crashes or is
    /// killed never runs it: the session stayed active for as long as this runtime beat, and
    /// every exclusive claim under it blocked every other worker. A session that named its
    /// client process (`client_pid`, `client_started`) is closed here once that process is
    /// gone — or once its pid belongs to a process that started at another time. A session
    /// that named none is left exactly as before. Only this runtime's own sessions are
    /// judged: the process belongs to this machine, and so does the clock it is read on.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::SessionInfo;
    ///
    /// let gone = SessionInfo { client_pid: Some(41), client_started: Some("then".into()),
    ///     ..SessionInfo::named("gone", "claude-code") };
    /// let here = SessionInfo { client_pid: Some(42), client_started: Some("now".into()),
    ///     ..SessionInfo::named("here", "claude-code") };
    /// cooperation.open_session(gone).unwrap();
    /// cooperation.open_session(here).unwrap();
    /// cooperation.open_session(SessionInfo::named("unnamed", "cli")).unwrap();
    ///
    /// let alive = |pid: u32, started: Option<&str>| pid == 42 && started == Some("now");
    /// assert_eq!(cooperation.close_ended_clients_with(&alive), ["gone"]);
    /// assert!(cooperation.close_ended_clients_with(&alive).is_empty(), "closed once");
    /// ```
    pub fn close_ended_clients_with(
        &self,
        alive: &dyn Fn(u32, Option<&str>) -> bool,
    ) -> Vec<String> {
        let state = self.state();
        let ended: Vec<String> = state
            .sessions
            .iter()
            .filter(|s| s.state == super::state::SessionState::Active)
            .filter(|s| s.key == self.own(&s.info.session))
            .filter(|s| {
                s.info
                    .client_pid
                    .is_some_and(|pid| !alive(pid, s.info.client_started.as_deref()))
            })
            .map(|s| s.info.session.clone())
            .collect();
        ended
            .into_iter()
            .filter(|session| {
                // a session the supervisor found is one the state holds under that name, so
                // closing it is not refused; what it answered is logged either way
                let closed = self.close_session(session);
                tracing::info!(runtime_id = %self.own_key, session_id = %session, closed = closed.is_ok(), error = ?closed.as_ref().err(), "a mesh session whose client process has ended");
                closed.is_ok()
            })
            .collect()
    }

    /// [`Self::close_ended_clients_with`], judged by this machine's process table.
    pub(crate) fn close_ended_clients(&self) -> Vec<String> {
        self.close_ended_clients_with(&|pid, started| {
            process_facts(pid).is_some_and(|p| started.is_none_or(|s| s == p.started))
        })
    }

    /// Claim a scope for a session of this runtime. An exclusive claim that meets a live
    /// exclusive claim of another session — on any runtime this one has heard — is
    /// refused with the claims it meets; the session is opened first if it is new.
    ///
    /// This is where exclusion actually happens. Admission is checked against the folded
    /// state of every runtime this one has heard from, under a lock, so two callers here
    /// cannot both be told yes; and an advisory claim is never refused, because its purpose
    /// is to make two workers visible to each other rather than to stop either.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
    ///
    /// let first = SessionInfo::named("s1", "cli");
    /// cooperation.claim(&first, vec!["apps/majordomus-cli".into()],
    ///     Some("the mesh module".into()), ClaimMode::Exclusive, Some("#184".into())).unwrap();
    ///
    /// // a scope under a held one is the same place, and another session is refused it
    /// let second = SessionInfo::named("s2", "cli");
    /// cooperation.claim(&second, vec!["apps/majordomus-cli/src".into()], None,
    ///     ClaimMode::Exclusive, None).expect_err("the scope is claimed");
    ///
    /// // announcing the same work advisedly is always allowed: it informs, it does not exclude
    /// cooperation.claim(&second, vec!["apps/majordomus-cli/src".into()], None,
    ///     ClaimMode::Advisory, None).unwrap();
    /// assert_eq!(cooperation.state().overlaps.len(), 1, "two workers, told about each other");
    /// ```
    pub fn claim(
        &self,
        session: &SessionInfo,
        scope: Vec<String>,
        intent: Option<String>,
        mode: ClaimMode,
        issue: Option<String>,
    ) -> Result<Written, CooperationError> {
        // Check and append under one lock: two callers of this runtime must not both pass
        // admission for one scope and leave the fold to name a conflict it could prevent.
        let _admission = self.admission.lock().expect("claim admission");
        let state = self.state();
        let conflicts = admission_conflicts(&state, &self.own(&session.session), &scope, mode);
        if !conflicts.is_empty() {
            self.counters.claims_refused.fetch_add(1, Ordering::Relaxed);
            let conflicts: Vec<ClaimView> = conflicts.into_iter().cloned().collect();
            tracing::info!(runtime_id = %self.own_key, session_id = %session.session, conflicts = conflicts.len(), "mesh claim refused: the scope is claimed");
            return Err(CooperationError::Conflict(conflicts));
        }
        if !self.session_exists(&state, &session.session) {
            self.open_session(session.clone())?;
        }
        let claim = format!("c-{}", &fresh_token()[..12]);
        let epoch = (mode == ClaimMode::Exclusive)
            .then(|| super::state::next_epoch(&state, &scope, self.journal.epoch_floor()));
        let mut written = self.write(
            EventBody::ClaimAcquired {
                claim: claim.clone(),
                session: session.session.clone(),
                scope,
                intent,
                mode,
                issue,
                epoch: epoch.unwrap_or(0),
            },
            self.own(&claim),
        )?;
        written.epoch = epoch;
        // A board session's exclusive claim lives by its worker's progress from the moment it
        // is taken: one beat now — unless one inside the interval already covers it — and
        // more only while the worker keeps working. An advisory claim refuses nobody and
        // costs no beat (I3990).
        if let Some(ttl) = self.session_ttl() {
            let now = Instant::now();
            let covered = self
                .beats
                .lock()
                .expect("cooperation beats")
                .get(&session.session)
                .and_then(|last| last.at)
                .is_some_and(|at| now.saturating_duration_since(at) < ttl / 4);
            if mode == ClaimMode::Exclusive
                && !covered
                && self.board_peer(&session.session).is_some()
            {
                self.beat_session(&session.session, ttl, None, now, BeatKind::Progress);
            }
        }
        Ok(written)
    }

    /// Release a claim this runtime took in its current run.
    ///
    /// Only the holder releases: a claim is a statement by one runtime about what it is
    /// doing, and letting another runtime withdraw it would make the record say something
    /// its author never said. A dead holder is not a problem this needs to solve — its
    /// stream stops beating and its claims stop excluding on every runtime at once.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::{ClaimMode, SessionInfo};
    ///
    /// let mine = SessionInfo::named("s1", "cli");
    /// let held = cooperation
    ///     .claim(&mine, vec!["apps".into()], None, ClaimMode::Exclusive, None)
    ///     .unwrap();
    /// cooperation.release(&held.key).unwrap();
    ///
    /// // the scope is free again, for anybody
    /// let other = SessionInfo::named("s2", "cli");
    /// cooperation.claim(&other, vec!["apps".into()], None, ClaimMode::Exclusive, None).unwrap();
    ///
    /// // a claim of another runtime is not this one's to withdraw
    /// cooperation.release("somebody-0000000000000002/c-abc").expect_err("not its author");
    /// ```
    pub fn release(&self, claim_key: &str) -> Result<Written, CooperationError> {
        self.release_with(claim_key, None)
    }

    /// Release a claim of this runtime's current run, saying why the runtime and not its
    /// session decided it (I3990).
    fn release_because(&self, claim_key: &str, reason: &str) -> Result<Written, CooperationError> {
        self.release_with(claim_key, Some(reason.to_string()))
    }

    fn release_with(
        &self,
        claim_key: &str,
        reason: Option<String>,
    ) -> Result<Written, CooperationError> {
        let own_prefix = format!("{}/", self.journal.own_stream());
        let Some(local) = claim_key.strip_prefix(&own_prefix) else {
            return Err(CooperationError::NotOwn(format!(
                "{claim_key} was not claimed by this runtime's current run; only its holder releases a claim, and a dead holder's claim expires on its own"
            )));
        };
        let state = self.state();
        if !state.claims.iter().any(|c| c.key == claim_key) {
            return Err(CooperationError::NotFound(format!("no claim {claim_key}")));
        }
        self.write(
            EventBody::ClaimReleased {
                claim: local.into(),
                reason,
            },
            claim_key.into(),
        )
    }

    /// Publish a handover for every linked runtime to pick up.
    ///
    /// A handover is identified by the digest of what it says, so publishing the same
    /// continuity twice — by a retry, or by two runtimes that both saw it — leaves one
    /// handover rather than a choice between duplicates for whoever comes to take it.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::HandoverBody;
    ///
    /// let body = "# Objective\nfinish the mesh docs\n".to_string();
    /// let handover = HandoverBody { id: HandoverBody::digest_of(&body), task: None, issue: None,
    ///     milestone: None, branch: Some("feature/mesh".into()), head: None, created_at: None,
    ///     name: None, body };
    ///
    /// let written = cooperation.publish_handover(handover.clone()).unwrap();
    /// assert_eq!(written.key, handover.id, "addressed by what it says");
    ///
    /// cooperation.publish_handover(handover).unwrap();
    /// assert_eq!(cooperation.state().handovers.len(), 1, "published twice, and still one");
    /// ```
    pub fn publish_handover(&self, handover: HandoverBody) -> Result<Written, CooperationError> {
        let id = handover.id.clone();
        self.write(EventBody::HandoverPublished { handover }, id)
    }

    /// Take a handover: return its body and record, for everyone, that this session took
    /// it. The record is the point. Two workers picking up the same continuity is the
    /// failure this prevents, and it can only be prevented by the taking being visible —
    /// so reading a handover and consuming it are one operation, and a second worker sees
    /// who was there before it decides.
    ///
    /// Taking one already taken is not refused, because a handover may legitimately be
    /// picked up again; the record simply names everybody who has.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::journal::HandoverBody;
    ///
    /// let body = "# Objective\nfinish the mesh docs\n".to_string();
    /// let id = HandoverBody::digest_of(&body);
    /// cooperation.publish_handover(HandoverBody { id: id.clone(), task: None, issue: None,
    ///     milestone: None, branch: None, head: None, created_at: None, name: None, body }).unwrap();
    ///
    /// let (taken, _written) = cooperation.consume_handover(&id, "s1").unwrap();
    /// assert!(taken.handover.body.contains("mesh docs"), "the continuity itself");
    /// assert_eq!(cooperation.state().handovers[0].consumed_by.len(), 1, "and who took it");
    ///
    /// cooperation.consume_handover("no-such-handover", "s1").expect_err("nothing to take");
    /// ```
    pub fn consume_handover(
        &self,
        id: &str,
        session: &str,
    ) -> Result<(HandoverView, Written), CooperationError> {
        let state = self.state();
        let Some(view) = state.handovers.into_iter().find(|h| h.id == id) else {
            return Err(CooperationError::NotFound(format!(
                "no handover {id} in this runtime's journal"
            )));
        };
        let written = self.write(
            EventBody::HandoverConsumed {
                handover: id.into(),
                session: session.into(),
            },
            id.into(),
        )?;
        Ok((view, written))
    }

    /// Ask for a review; a named reviewer must be a linked peer carrying `reviews`.
    ///
    /// A request may name nobody, and then it is an offer to the whole mesh — which is the
    /// useful shape when a worker wants a second opinion and does not care whose. Naming a
    /// reviewer is checked here rather than left to fail silently later: a request
    /// addressed to a runtime that is not linked, or to one whose executable does not do
    /// reviews, would otherwise sit unanswered and look like indifference.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::state::ReviewState;
    ///
    /// cooperation.request_review("s1", "feature/mesh-cooperation".into(),
    ///     vec!["apps/majordomus-cli/src/mesh".into()], Some("#184".into()), None, None).unwrap();
    ///
    /// let review = &cooperation.state().reviews[0];
    /// assert_eq!(review.subject, "feature/mesh-cooperation");
    /// assert_eq!(review.state, ReviewState::Open, "asked of anybody, answered by nobody yet");
    ///
    /// // a reviewer nobody is linked to is refused now, not left waiting
    /// cooperation.request_review("s1", "feature/x".into(), vec![], None,
    ///     Some("somebody-0000000000000002".into()), None).expect_err("no such peer");
    /// ```
    pub fn request_review(
        &self,
        session: &str,
        subject: String,
        scope: Vec<String>,
        issue: Option<String>,
        reviewer: Option<String>,
        body: Option<String>,
    ) -> Result<Written, CooperationError> {
        if let Some(target) = &reviewer {
            if *target != self.own_key {
                let table = self.table.lock().expect("cooperation table");
                match table.peers.get(target) {
                    None => {
                        return Err(CooperationError::NotFound(format!(
                            "no linked peer {target}"
                        )))
                    }
                    Some(peer) if !peer.card.supports("reviews") => {
                        return Err(CooperationError::FeatureUnsupported(format!(
                            "{target} does not carry the reviews feature (it carries: {})",
                            peer.card.features.join(", ")
                        )))
                    }
                    Some(_) => {}
                }
            }
        }
        let review = format!("r-{}", &fresh_token()[..12]);
        self.write(
            EventBody::ReviewRequested {
                review: review.clone(),
                session: session.into(),
                subject: redacted(subject),
                scope,
                issue,
                reviewer,
                body: body.map(redacted),
            },
            self.own(&review),
        )
    }

    /// Answer a review request — anybody's, on any runtime, except the session that asked.
    ///
    /// The one refusal here is self-review, because a verdict from the session under review
    /// is not a second pair of eyes and a record that allowed it would make every review in
    /// the mesh worth less. Several sessions may answer one request and their verdicts all
    /// stand: the disagreement is the information.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::state::ReviewState;
    ///
    /// let asked = cooperation
    ///     .request_review("s1", "feature/mesh-cooperation".into(), vec![], None, None, None)
    ///     .unwrap();
    ///
    /// cooperation.answer_review(&asked.key, "s2", "approved".into(),
    ///     Some("the examples run".into())).unwrap();
    /// let review = &cooperation.state().reviews[0];
    /// assert_eq!(review.state, ReviewState::Answered);
    /// assert_eq!(review.answers[0].verdict, "approved");
    ///
    /// // the session under review does not get a vote on itself
    /// cooperation.answer_review(&asked.key, "s1", "approved".into(), None)
    ///     .expect_err("a review is another session's verdict");
    /// ```
    pub fn answer_review(
        &self,
        request: &str,
        session: &str,
        verdict: String,
        note: Option<String>,
    ) -> Result<Written, CooperationError> {
        let state = self.state();
        let Some(review) = state.reviews.iter().find(|r| r.key == request) else {
            return Err(CooperationError::NotFound(format!(
                "no review request {request}"
            )));
        };
        if review.session == self.own(session) {
            return Err(CooperationError::Invalid(format!(
                "session {session} requested review {request} and cannot answer it: a review is another session's verdict"
            )));
        }
        self.write(
            EventBody::ReviewAnswered {
                request: request.into(),
                session: session.into(),
                verdict: redacted(verdict),
                note: note.map(redacted),
            },
            request.into(),
        )
    }

    /// End a review request this runtime asked for: done, void or superseded, with an
    /// optional result the request then carries. Any session of the asking runtime may —
    /// an MCP session is one connection, and the asker that reconnects is another session
    /// of the same runtime — and no other runtime may: a withdrawal is the requester's own
    /// record, never a verdict, so it does not count as an answer.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let cooperation = Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: "0000000000000001".into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::state::ReviewState;
    ///
    /// let asked = cooperation
    ///     .request_review("s1", "pre-flight of #919".into(), vec![], None, None,
    ///         Some("structure job and own cases, hook environment unset".into()))
    ///     .unwrap();
    ///
    /// // a request of another runtime cannot be ended here
    /// cooperation.withdraw_review("other-0000000000000009/r-1", "s1", None)
    ///     .expect_err("not this runtime's request");
    ///
    /// cooperation.withdraw_review(&asked.key, "s1", Some("clean: 45 gates, 12 cases".into()))
    ///     .unwrap();
    /// let review = &cooperation.state().reviews[0];
    /// assert_eq!(review.state, ReviewState::Withdrawn);
    /// assert_eq!(review.result.as_deref(), Some("clean: 45 gates, 12 cases"));
    /// assert!(review.answers.is_empty(), "a result is not an answer");
    /// ```
    pub fn withdraw_review(
        &self,
        request: &str,
        session: &str,
        note: Option<String>,
    ) -> Result<Written, CooperationError> {
        let state = self.state();
        let Some(review) = state.reviews.iter().find(|r| r.key == request) else {
            return Err(CooperationError::NotFound(format!(
                "no review request {request}"
            )));
        };
        if !review
            .key
            .starts_with(&format!("{}/", self.journal.own_stream()))
        {
            return Err(CooperationError::Invalid(format!(
                "review {request} was asked by {}, and only the runtime that asked may withdraw it",
                review.session
            )));
        }
        self.write(
            EventBody::ReviewWithdrawn {
                request: request.into(),
                session: session.into(),
                note: note.map(redacted),
            },
            request.into(),
        )
    }
}

/// Free text of a review as it is signed: every credential shape replaced by the marker that
/// names it, through the one rule set (`redaction::redact_secrets`), as a handover body is.
///
/// A review's subject, body, verdict and notes are typed by a session and replicated in clear
/// to every linked runtime, so a pasted credential would otherwise travel with them (I2708).
/// The entries of `.ai/repo/ci/mesh-event-fields.yaml` that say `redacted` name these fields.
fn redacted(text: String) -> String {
    crate::redaction::redact_secrets(&text).text
}

/// A record write with every free-text field redacted (I4665): the title, the body, a
/// handoff's parts and a tool source's command and result pass through the one rule set, as a
/// review's text does. Identifiers, paths, commits and the fixed vocabularies are left as
/// they are; their bounds already refuse anything else.
fn redacted_record(mut write: RecordWrite) -> RecordWrite {
    use super::records::RecordSource;
    write.title = redacted(write.title);
    write.body = write.body.map(redacted);
    if let Some(h) = write.handoff.as_mut() {
        h.objective = redacted(std::mem::take(&mut h.objective));
        h.current_state = redacted(std::mem::take(&mut h.current_state));
        h.next_action = redacted(std::mem::take(&mut h.next_action));
        h.evidence = std::mem::take(&mut h.evidence)
            .into_iter()
            .map(redacted)
            .collect();
        h.blockers = h
            .blockers
            .take()
            .map(|b| b.into_iter().map(redacted).collect());
    }
    for source in &mut write.sources {
        if let RecordSource::Tool {
            command, result, ..
        } = source
        {
            *command = redacted(std::mem::take(command));
            *result = redacted(std::mem::take(result));
        }
    }
    write
}

/// A JSON error as the text a refusal or a round error carries.
fn json_text(error: serde_json::Error) -> String {
    error.to_string()
}

/// The dominant reason and its count when a round refused events and accepted none, which is
/// what a peer re-offering what this runtime keeps refusing looks like from one round; `None`
/// for a round that carried nothing or let anything in. Ties go to the first reason in
/// [`Rejection`]'s order, so the answer does not depend on the map's iteration.
fn refused_round(round: &IngestReport) -> Option<(Rejection, u64)> {
    if round.accepted > 0 || round.rejected_total() == 0 {
        return None;
    }
    round
        .rejected
        .iter()
        .fold(None, |best: Option<(Rejection, u64)>, (r, n)| match best {
            Some((_, m)) if m >= *n => best,
            _ => Some((*r, *n)),
        })
}

/// The instances of a peer's runtime this runtime holds a link with, in order: each inbound
/// link's, and the outbound link's.
fn instances_of(peer: &PeerLink) -> Vec<InstanceView> {
    let mut by_instance: BTreeMap<String, InstanceView> = BTreeMap::new();
    for (instance, inbound) in &peer.inbound {
        by_instance.insert(
            instance.clone(),
            InstanceView {
                instance: instance.clone(),
                endpoints: inbound.endpoints.clone(),
                inbound: true,
                outbound: false,
            },
        );
    }
    if let Some(out) = &peer.outbound {
        let view = by_instance
            .entry(out.instance.clone())
            .or_insert_with(|| InstanceView {
                instance: out.instance.clone(),
                endpoints: if peer.card.instance == out.instance {
                    peer.card.endpoints.clone()
                } else {
                    vec![out.endpoint.clone()]
                },
                inbound: false,
                outbound: true,
            });
        view.outbound = true;
    }
    by_instance.into_values().collect()
}

/// The runtimes the link table holds as doubled, with each instance's endpoints, joined with
/// the runtimes the journal hears beating as more than one instance: an instance only the
/// journal hears is named with no endpoint, because no link of this runtime reaches it.
fn merge_doubled(
    mut doubled: BTreeMap<String, BTreeMap<String, InstanceView>>,
    journal: Vec<(String, Vec<String>)>,
) -> Vec<DoubledRuntime> {
    for (runtime, instances) in journal {
        let known = doubled.entry(runtime).or_default();
        for instance in instances {
            known.entry(instance.clone()).or_insert(InstanceView {
                instance,
                endpoints: vec![],
                inbound: false,
                outbound: false,
            });
        }
    }
    doubled
        .into_iter()
        .map(|(runtime, instances)| DoubledRuntime {
            runtime,
            instances: instances.into_values().collect(),
        })
        .collect()
}

/// The runtimes that beat as more than one instance at once, each with its live instances in
/// order. A runtime is a checkout's server; a restart is a new instance and the old one falls
/// silent, so two that beat together are two processes speaking for one checkout. On
/// 2026-10-19 a 0.21.0 server started on 2026-10-15 still answered for the primary checkout
/// beside every server that had taken its lease since, and its peers' links flapped between
/// the two on every round (I2825).
fn doubled_runtimes(
    streams: &[(StreamId, StreamLiveness, Option<u64>)],
) -> Vec<(String, Vec<String>)> {
    let mut live: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, liveness, _) in streams {
        if matches!(liveness, StreamLiveness::Live | StreamLiveness::Own) {
            live.entry(id.runtime_key())
                .or_default()
                .push(id.instance().to_string());
        }
    }
    live.into_iter()
        .filter(|(_, instances)| instances.len() > 1)
        .map(|(runtime, mut instances)| {
            crate::order::canonical_strings(&mut instances);
            (runtime, instances)
        })
        .collect()
}

/// A rejection reason as its wire word (`capacity`, `untrusted`), the word a counter and a
/// JSON report carry.
fn rejection_word(reason: Rejection) -> String {
    serde_json::to_value(reason)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default()
}

/// A round whose every event `runtime` offered was refused: the peer, the dominant reason,
/// how many it refused, and how many were refused in all. `None` for any other round.
fn storm_of(runtime: &str, round: &IngestReport) -> Option<(String, Rejection, u64, u64)> {
    refused_round(round)
        .map(|(reason, most)| (runtime.to_string(), reason, most, round.rejected_total()))
}

/// `mesh verify`'s `instances` check over the runtimes that beat as more than one instance
/// (`doubled_runtimes`): two processes speaking for one checkout (I2825).
fn instances_check(doubled: &[(String, Vec<String>)]) -> MeshVerifyCheck {
    MeshVerifyCheck {
        check: "instances".into(),
        ok: doubled.is_empty(),
        detail: if doubled.is_empty() {
            "every runtime beats as one instance".into()
        } else {
            doubled
                .iter()
                .map(|(runtime, instances)| {
                    format!("{runtime} beats as {} instances: {}", instances.len(), instances.join(", "))
                })
                .collect::<Vec<_>>()
                .join("; ")
        },
        impact: (!doubled.is_empty()).then(|| {
            "two processes speak for one checkout: each claims and releases in its own stream, and a session attached to one is invisible to the other's board; a peer keeps a link with each, but one running an older executable keeps replacing one link with the other (handshakes rise with reconnects)".into()
        }),
        remediation: (!doubled.is_empty()).then(|| {
            "one of them is a server that never left the mesh when another took its lease — an executable older than v0.27.0 does not: find the checkout's server processes (pgrep -fl 'majordomus (serve|mcp)'), keep the one `majordomus serve status` names, and stop the other by its pid".into()
        }),
    }
}

/// `mesh verify`'s `rejections` check over the rounds whose every event was refused
/// (`storm_of`): a peer offering what this runtime keeps refusing (I2825).
fn rejections_check(storms: &[(String, Rejection, u64, u64)]) -> MeshVerifyCheck {
    let capacity = storms.iter().any(|s| s.1 == Rejection::Capacity);
    MeshVerifyCheck {
        check: "rejections".into(),
        ok: storms.is_empty(),
        detail: if storms.is_empty() {
            "no round had its every event refused".into()
        } else {
            storms
                .iter()
                .map(|(runtime, reason, most, all)| {
                    format!(
                        "{runtime}: 0 accepted, {all} refused, {most} of them {}",
                        rejection_word(*reason)
                    )
                })
                .collect::<Vec<_>>()
                .join("; ")
        },
        impact: (!storms.is_empty()).then(|| {
            "a peer keeps offering what this runtime refuses: claims, releases and handovers from it stop arriving, and the counters grow without anything crossing".into()
        }),
        remediation: (!storms.is_empty()).then(|| {
            if capacity {
                "capacity: a node fills its event quota, usually with dead streams of its own machine; count the journal's events per node (jq -r '.stream|split(\"-\")[0]' .ai/local/state/mesh/journal.jsonl | sort | uniq -c), and run an executable that compacts a node at three quarters of its quota (I2825); when that node holds few events, the refused runtime may be an older server of the same node (one started by hand on another port, serving a stale checkout): read the version every runtime runs in `majordomus mesh peers` and stop the one that is not the installed release".into()
            } else {
                "read the reason: untrusted or identity means a key this runtime does not trust, version an older or newer executable, clock_ahead a runtime whose clock ran away".into()
            }
        }),
    }
}

/// One process of this machine as its process table reports it.
///
/// Two readings are one process exactly when they are equal: a pid the system handed to
/// a later process carries another start time (I3810).
///
/// ```
/// use majordomus_cli::mesh::cooperation::{process_facts, ProcessFacts};
///
/// let me: ProcessFacts = process_facts(std::process::id()).expect("this process exists");
/// let reused = ProcessFacts { started: "Mon Jan  1 00:00:00 1990".into(), ..me.clone() };
/// assert_ne!(me, reused, "the same pid, another process");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessFacts {
    /// Its parent's pid.
    pub ppid: u32,
    /// When it started, as `ps -o lstart=` prints it in the C locale: an identity compared
    /// for equality on this machine, never a time compared with another clock.
    pub started: String,
    /// What it runs, as `ps -o comm=` prints it.
    pub command: String,
}

/// The process `pid` of this machine, or `None` when there is no such process.
///
/// Read through `ps`, which macOS and Linux both carry with the same columns, so that the
/// session that names its client and the runtime that later asks whether that client is
/// still there read the start time with one instrument and the same format.
///
/// ```
/// use majordomus_cli::mesh::cooperation::process_facts;
///
/// let me = process_facts(std::process::id()).expect("this process exists");
/// assert!(!me.started.is_empty() && me.ppid > 0);
/// assert_eq!(process_facts(std::process::id()), Some(me), "the same reading twice");
/// ```
pub fn process_facts(pid: u32) -> Option<ProcessFacts> {
    let out = std::process::Command::new("ps")
        .env("LC_ALL", "C")
        .args(["-o", "ppid=,lstart=,comm=", "-p", &pid.to_string()])
        .output()
        .ok()
        .filter(|out| out.status.success())?;
    parse_process_line(&String::from_utf8_lossy(&out.stdout))
}

/// `"  412 Tue Oct 21 04:23:01 2026 /usr/local/bin/claude"`: the parent, the five words of
/// the start and the rest as the command.
fn parse_process_line(line: &str) -> Option<ProcessFacts> {
    let mut words = line.split_whitespace();
    let ppid = words.next()?.parse().ok()?;
    let started: Vec<&str> = words.by_ref().take(5).collect();
    if started.len() < 5 {
        return None;
    }
    let command = words.collect::<Vec<_>>().join(" ");
    Some(ProcessFacts {
        ppid,
        started: started.join(" "),
        command,
    })
}

/// The commands that stand between a client and the executable it ran: shells and
/// Majordomus' own launchers. The client is the first ancestor that is none of them.
const CLIENT_WRAPPERS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "ksh",
    "fish",
    "env",
    "nice",
    "nohup",
    "timeout",
    "gtimeout",
    "direnv",
    "majordomus",
    "majordomus-cli",
    "majordomus-mcp",
];

/// The client this executable was started for, `(pid, started)`: the nearest ancestor that
/// is not a shell or a Majordomus launcher (`CLIENT_WRAPPERS`). A session hook is run by
/// its client through a shell and `bin/majordomus`, so this is the Claude Code, Codex or
/// Gemini process whose end should close the session it opened. `None` when the walk
/// reaches the system's first process without meeting one.
///
/// ```
/// use majordomus_cli::mesh::cooperation::{client_process, process_facts};
///
/// // whatever runs this test is an ancestor that is no shell: cargo, or the harness
/// if let Some((pid, started)) = client_process() {
///     assert_eq!(process_facts(pid).map(|p| p.started), Some(started));
/// }
/// ```
pub fn client_process() -> Option<(u32, String)> {
    client_of(std::process::id(), &process_facts)
}

/// [`client_process`] over any process table.
fn client_of(from: u32, table: &dyn Fn(u32) -> Option<ProcessFacts>) -> Option<(u32, String)> {
    let mut pid = table(from)?.ppid;
    for _ in 0..32 {
        if pid <= 1 {
            return None;
        }
        let facts = table(pid)?;
        let name = facts
            .command
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .trim_start_matches('-');
        if !CLIENT_WRAPPERS.contains(&name) {
            return Some((pid, facts.started));
        }
        pid = facts.ppid;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(accepted: u64, refused: &[(Rejection, u64)]) -> IngestReport {
        IngestReport {
            accepted,
            rejected: refused.iter().copied().collect(),
            ..IngestReport::default()
        }
    }

    /// The storm of 2026-10-19 (I2825): every event a peer offered was refused for capacity,
    /// 1 207 768 of them against 26 158 received, and mesh verify still said ok.
    #[test]
    fn a_round_whose_every_event_is_refused_names_its_dominant_reason() {
        let storm = round(0, &[(Rejection::Capacity, 40), (Rejection::Untrusted, 2)]);
        assert_eq!(refused_round(&storm), Some((Rejection::Capacity, 40)));
        assert_eq!(rejection_word(Rejection::Capacity), "capacity");
        assert_eq!(rejection_word(Rejection::ClockAhead), "clock_ahead");
        // a tie goes to the first reason in the enum's order, whatever the map holds
        let tie = round(0, &[(Rejection::Untrusted, 3), (Rejection::Capacity, 3)]);
        assert_eq!(refused_round(&tie), Some((Rejection::Untrusted, 3)));
    }

    /// What `mesh verify` reports for the storm and the flapping, each way: the check fails,
    /// says which runtime, and names the remediation that fits the reason.
    #[test]
    fn verify_names_a_storm_and_a_doubled_runtime() {
        assert_eq!(storm_of("b", &round(3, &[(Rejection::Capacity, 9)])), None);
        let storm = storm_of(
            "b",
            &round(0, &[(Rejection::Capacity, 40), (Rejection::Untrusted, 2)]),
        )
        .expect("every event refused");
        assert_eq!(storm, ("b".to_string(), Rejection::Capacity, 40, 42));

        let quiet = rejections_check(&[]);
        assert!(quiet.ok && quiet.impact.is_none() && quiet.remediation.is_none());
        let capacity = rejections_check(&[storm]);
        assert!(!capacity.ok);
        assert_eq!(
            capacity.detail,
            "b: 0 accepted, 42 refused, 40 of them capacity"
        );
        assert!(capacity.impact.is_some());
        let remedy = capacity.remediation.unwrap();
        assert!(remedy.starts_with("capacity:"));
        // An older server of the refused node is the other cause: on 2026-11-29 a stale
        // runtime of one node held 6 events, so counting the journal did not find it.
        assert!(remedy.contains("older server of the same node") && remedy.contains("mesh peers"));
        let untrusted = rejections_check(&[("c".into(), Rejection::Untrusted, 5, 5)]);
        assert!(untrusted
            .remediation
            .unwrap()
            .starts_with("read the reason"));

        let one = instances_check(&[]);
        assert!(one.ok && one.impact.is_none() && one.remediation.is_none());
        let two = instances_check(&[("n-r".into(), vec!["i1".into(), "i2".into()])]);
        assert!(!two.ok);
        assert_eq!(two.detail, "n-r beats as 2 instances: i1, i2");
        assert!(two.impact.is_some() && two.remediation.unwrap().contains("by its pid"));
    }

    /// `verify` reads the round it just ran with every peer it dials, and a round that
    /// refused nothing leaves the rejections check ok (I2825).
    #[test]
    fn verify_reads_every_dialled_round_and_a_clean_one_is_no_storm() {
        use super::super::repository::{of_root_commits, runtime_id};
        use super::super::trust::TrustPolicy;
        use std::sync::Weak;

        #[derive(Default)]
        struct Net(Mutex<BTreeMap<String, Weak<Cooperation>>>);
        impl LinkTransport for Net {
            fn post(&self, e: &str, p: &str, m: &Signed) -> Result<LinkReply, String> {
                let peer = (self.0.lock().unwrap().get(e).and_then(Weak::upgrade))
                    .ok_or_else(|| format!("{e}: nobody there"))?;
                Ok(if p == HELLO_PATH {
                    peer.accept_hello(m)
                } else {
                    peer.accept_sync(m)
                })
            }
        }
        let net = Arc::new(Net::default());
        let runtime = |endpoint: &str| {
            let c = Cooperation::new(CooperationSetup {
                identity: Arc::new(NodeIdentity::ephemeral().unwrap()),
                runtime: runtime_id(endpoint),
                repository: of_root_commits(&["root".into()]),
                endpoints: vec![endpoint.into()],
                version: "test".into(),
                config: CooperationConfig::default(),
                trust: TrustConfig {
                    policy: TrustPolicy::Tofu,
                    allow: vec![],
                },
                journal_path: None,
                registry: Arc::new(MeshRegistry::new()),
                transport: Arc::clone(&net) as Arc<dyn LinkTransport>,
                board: None,
                checkout: CheckoutFacts::default(),
            })
            .unwrap();
            net.0
                .lock()
                .unwrap()
                .insert(endpoint.into(), Arc::downgrade(&c));
            c
        };
        let (a, b) = (runtime("a:1"), runtime("b:1"));
        a.dial(&["b:1".into()]).unwrap();
        a.journal().beat_own();

        let report = a.verify();
        assert_eq!(report.peers[0].round_trip, Some(true));
        let rejections = |r: &MeshVerifyReport| {
            r.checks
                .iter()
                .find(|c| c.check == "rejections")
                .is_some_and(|c| c.ok)
        };
        assert!(rejections(&report), "{:?}", report.checks);
        assert!(report.ok, "every check held: {:?}", report.checks);

        // A round that did not go through is no evidence of a storm either way.
        drop(b);
        let gone = a.verify();
        assert_eq!(gone.peers[0].round_trip, Some(false));
        assert!(rejections(&gone), "{:?}", gone.checks);
    }

    /// The flapping of 2026-10-19 (I2825): the primary checkout's runtime beat as two
    /// instances, a 0.21.0 server that never left the mesh and the lease's holder.
    #[test]
    fn a_runtime_that_beats_as_two_instances_is_named_with_both() {
        let id = |runtime: char, instance: char| {
            StreamId::parse(&format!(
                "{}-{}-{}",
                "a".repeat(32),
                runtime.to_string().repeat(16),
                instance.to_string().repeat(16)
            ))
            .unwrap()
        };
        let streams = vec![
            (id('b', '8'), StreamLiveness::Live, Some(900)),
            (id('b', '7'), StreamLiveness::Own, Some(10)),
            (id('b', '1'), StreamLiveness::Expired, None),
            (id('c', '2'), StreamLiveness::Live, Some(40)),
        ];
        let doubled = doubled_runtimes(&streams);
        assert_eq!(
            doubled.len(),
            1,
            "one runtime twice; the expired run is a restart, not a twin"
        );
        assert_eq!(doubled[0].0, id('b', '7').runtime_key());
        assert_eq!(doubled[0].1, vec!["7".repeat(16), "8".repeat(16)]);
        assert!(doubled_runtimes(&streams[2..]).is_empty());
    }

    #[test]
    fn a_round_that_let_anything_in_or_carried_nothing_is_no_storm() {
        assert_eq!(refused_round(&round(1, &[(Rejection::Capacity, 99)])), None);
        assert_eq!(refused_round(&round(0, &[])), None, "an idle round");
        let duplicates = IngestReport {
            duplicate: 5,
            ..IngestReport::default()
        };
        assert_eq!(refused_round(&duplicates), None, "at-least-once delivery");
    }
    use crate::mesh::repository::of_root_commits;
    use crate::mesh::trust::TrustPolicy;
    use std::sync::Weak;

    /// Two or more runtimes in one process, linked through this transport: the protocol
    /// under test is the real one; only the socket is replaced. Real sockets are the
    /// integration tests' (tests/mesh_cooperation.rs).
    #[derive(Default)]
    struct InProcess {
        runtimes: Mutex<BTreeMap<String, Weak<Cooperation>>>,
        cut: Mutex<Vec<String>>,
        /// Run after a peer has answered a sync and before the answer reaches the dialer:
        /// the window a slow machine stretches, held still.
        answered: Mutex<Option<Answered>>,
    }

    type Answered = Box<dyn Fn() + Send>;

    /// The one trust definition the live path and the reload share: this machine's own key
    /// is trusted, and a value that is not a key is rejected before any policy is asked —
    /// whatever the policy, even one that trusts on first use.
    #[test]
    fn a_value_that_is_not_a_key_is_rejected_by_every_policy() {
        let registry = MeshRegistry::new();
        let own = NodeIdentity::ephemeral().unwrap().public.public_key.clone();
        for policy in [TrustPolicy::Tofu, TrustPolicy::DenyUnknown] {
            let config = TrustConfig {
                policy,
                allow: vec!["not-a-key".into()],
            };
            assert!(key_trust(&own, &config, &registry, &own).is_trusted());
            assert_eq!(
                key_trust(&own, &config, &registry, "not-a-key"),
                TrustState::Rejected("not a key".into())
            );
        }
    }

    impl LinkTransport for InProcess {
        fn post(&self, endpoint: &str, path: &str, message: &Signed) -> Result<LinkReply, String> {
            if self.cut.lock().unwrap().iter().any(|c| c == endpoint) {
                return Err(format!("{endpoint}: partitioned"));
            }
            let target = self
                .runtimes
                .lock()
                .unwrap()
                .get(endpoint)
                .and_then(Weak::upgrade)
                .ok_or_else(|| format!("{endpoint}: connection refused"))?;
            let reply = match path {
                HELLO_PATH => target.accept_hello(message),
                SYNC_PATH => target.accept_sync(message),
                other => return Err(format!("no route {other}")),
            };
            if path == SYNC_PATH {
                if let Some(answered) = self.answered.lock().unwrap().as_ref() {
                    answered();
                }
            }
            Ok(reply)
        }
    }

    fn runtime(
        net: &Arc<InProcess>,
        endpoint: &str,
        repo: &str,
        policy: TrustPolicy,
    ) -> Arc<Cooperation> {
        let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
        let c = Cooperation::new(CooperationSetup {
            identity,
            runtime: crate::mesh::repository::runtime_id(endpoint),
            repository: of_root_commits(&[repo.into()]),
            endpoints: vec![endpoint.into()],
            version: "test".into(),
            config: CooperationConfig {
                heartbeat_seconds: 1,
                expiry_seconds: 3,
                ..CooperationConfig::default()
            },
            trust: TrustConfig {
                policy,
                allow: vec![],
            },
            journal_path: None,
            registry: Arc::new(MeshRegistry::new()),
            transport: Arc::clone(net) as Arc<dyn LinkTransport>,
            board: None,
            checkout: CheckoutFacts::default(),
        })
        .unwrap();
        net.runtimes
            .lock()
            .unwrap()
            .insert(endpoint.into(), Arc::downgrade(&c));
        c
    }

    fn session(name: &str) -> SessionInfo {
        SessionInfo::named(name, "test")
    }

    /// One process of the runtime slot `r:1` of one node, listening on `endpoint`: every call
    /// is another instance of the same runtime, as a second server of one checkout is.
    fn slot_instance(net: &Arc<InProcess>, endpoint: &str) -> Arc<Cooperation> {
        let identity = Arc::new(NodeIdentity::from_seed_hex(&"17".repeat(32), "test").unwrap());
        let c = Cooperation::new(CooperationSetup {
            identity,
            runtime: crate::mesh::repository::runtime_id("r:1"),
            repository: of_root_commits(&["root".into()]),
            endpoints: vec![endpoint.into()],
            version: "test".into(),
            config: CooperationConfig {
                heartbeat_seconds: 1,
                expiry_seconds: 3,
                ..CooperationConfig::default()
            },
            trust: TrustConfig {
                policy: TrustPolicy::Tofu,
                allow: vec![],
            },
            journal_path: None,
            registry: Arc::new(MeshRegistry::new()),
            transport: Arc::clone(net) as Arc<dyn LinkTransport>,
            board: None,
            checkout: CheckoutFacts::default(),
        })
        .unwrap();
        net.runtimes
            .lock()
            .unwrap()
            .insert(endpoint.into(), Arc::downgrade(&c));
        c
    }

    /// The same two processes seen from the side that dials one of them: the peer dials x,
    /// then y says hello. y is a second instance beside a live outbound link, so neither
    /// side counts a restart, and the peer names x by the endpoint it dialed and y by its
    /// card. When y goes quiet while the dialed x carries its rounds, y's link is dropped as
    /// one restart. When everything goes quiet the peer expires with its links dropped, and a
    /// third instance dialed after that is a restart, because nothing of the runtime is live
    /// any more (I3606).
    #[test]
    fn a_dialed_instance_and_a_calling_one_keep_their_links_test() {
        let net = Arc::new(InProcess::default());
        let p = runtime(&net, "p:1", "root", TrustPolicy::Tofu);
        let (x, y) = (slot_instance(&net, "r:1"), slot_instance(&net, "r:2"));
        let kx = p.dial(&["r:1".into()]).unwrap();
        p.sync_with(&kx).expect("the dialed link holds");
        let ky = y.dial(&["p:1".into()]).unwrap();
        y.sync_with(&ky).expect("the calling link holds");
        p.sync_with(&kx).expect("the dialed link still holds");
        assert_eq!(
            p.counters.restarts.load(Ordering::Relaxed),
            0,
            "y beside x is no restart"
        );
        assert_eq!(p.counters.reconnects.load(Ordering::Relaxed), 0);

        let peer = &p.peers()[0];
        let named: Vec<(String, Vec<String>, bool, bool)> = peer
            .instances
            .iter()
            .map(|i| {
                (
                    i.instance.clone(),
                    i.endpoints.clone(),
                    i.inbound,
                    i.outbound,
                )
            })
            .collect();
        let mut expected = vec![
            (
                x.card.instance.clone(),
                vec!["r:1".to_string()],
                false,
                true,
            ),
            (
                y.card.instance.clone(),
                vec!["r:2".to_string()],
                true,
                false,
            ),
        ];
        expected.sort();
        assert_eq!(named, expected, "x by the endpoint dialed, y by its card");
        let doubled = p.doubled_instances();
        assert_eq!(doubled.len(), 1, "{doubled:?}");
        assert!(!crate::mesh::doctor::instances_check(&doubled).ok);

        // the side with the larger key does not dial a peer that calls it and is heard
        if p.runtime_key() > x.runtime_key() {
            assert!(!p.should_dial(x.runtime_key()), "y calls and is heard");
        } else {
            assert!(!x.should_dial(p.runtime_key()), "p calls and is heard");
        }

        // y goes quiet while the dialed x carries its rounds
        let quiet_at = Instant::now();
        while quiet_at.elapsed() < p.expiry() + Duration::from_millis(1500) {
            p.sync_with(&kx).expect("x's link holds while y is silent");
            std::thread::sleep(Duration::from_millis(400));
        }
        p.expire_links();
        assert_eq!(
            p.counters.restarts.load(Ordering::Relaxed),
            1,
            "the quiet calling instance is one restart"
        );
        assert_eq!(
            p.peers()[0].instances.len(),
            1,
            "only the dialed x is linked"
        );

        // y calls again, then everything goes quiet: the peer expires with its links dropped
        let ky = y.dial(&["p:1".into()]).unwrap();
        y.sync_with(&ky).expect("the calling link holds again");
        std::thread::sleep(p.expiry() + Duration::from_millis(500));
        assert!(
            p.doubled_instances().is_empty(),
            "a link past the expiry is not live, before any expiry pass"
        );
        p.expire_links();
        assert_eq!(p.counters.peers_expired.load(Ordering::Relaxed), 1);
        assert!(
            p.peers()[0].instances.is_empty(),
            "no link outlives the expiry"
        );
        assert!(p.doubled_instances().is_empty());

        // a third process of the runtime, dialed once nothing of it is live, is a restart
        let z = slot_instance(&net, "r:3");
        p.dial(&["r:3".into()]).unwrap();
        assert_eq!(
            p.counters.restarts.load(Ordering::Relaxed),
            2,
            "z after silence"
        );
        assert_eq!(p.peers()[0].instances[0].instance, z.card.instance);
    }

    /// The other order of the same two processes: y calls the peer first, then the peer
    /// dials x. x is a new instance beside y's live inbound link, so dialing it is no
    /// restart, and the peer names both (I3606).
    #[test]
    fn an_instance_dialed_beside_a_calling_one_is_no_restart_test() {
        let net = Arc::new(InProcess::default());
        let p = runtime(&net, "p:1", "root", TrustPolicy::Tofu);
        let (x, y) = (slot_instance(&net, "r:1"), slot_instance(&net, "r:2"));
        let ky = y.dial(&["p:1".into()]).unwrap();
        y.sync_with(&ky).expect("the calling link holds");
        let kx = p.dial(&["r:1".into()]).unwrap();
        p.sync_with(&kx).expect("the dialed link holds");
        assert_eq!(
            p.counters.restarts.load(Ordering::Relaxed),
            0,
            "x dialed beside a calling y is no restart"
        );
        let mut named: Vec<String> = p.peers()[0]
            .instances
            .iter()
            .map(|i| i.instance.clone())
            .collect();
        named.sort();
        let mut expected = vec![x.card.instance.clone(), y.card.instance.clone()];
        expected.sort();
        assert_eq!(named, expected, "both instances are linked");
    }

    /// The dialed instance stops and the calling one goes on: its exchanges keep the peer
    /// fresh, and must not keep the dialed instance alive with it. The link that reached the
    /// stopped process is dropped at its own expiry as one restart, and the check that named
    /// both passes (I3606).
    #[test]
    fn a_dialed_instance_that_stops_beside_a_calling_one_is_one_restart_test() {
        let net = Arc::new(InProcess::default());
        let p = runtime(&net, "p:1", "root", TrustPolicy::Tofu);
        let (x, y) = (slot_instance(&net, "r:1"), slot_instance(&net, "r:2"));
        let kx = p.dial(&["r:1".into()]).unwrap();
        p.sync_with(&kx).expect("the dialed link holds");
        let ky = y.dial(&["p:1".into()]).unwrap();
        y.sync_with(&ky).expect("the calling link holds");
        assert_eq!(p.doubled_instances().len(), 1, "both live");

        // x stops: its endpoint refuses, and only y is heard from here on
        drop(x);
        let stopped_at = Instant::now();
        while stopped_at.elapsed() < p.expiry() + Duration::from_millis(1500) {
            p.sync_with(&kx)
                .expect_err("nobody answers at x's endpoint");
            y.sync_with(&ky).expect("y's link holds while x is gone");
            std::thread::sleep(Duration::from_millis(400));
        }
        p.expire_links();
        assert_eq!(
            p.counters.restarts.load(Ordering::Relaxed),
            1,
            "the dialed instance that stopped is one restart"
        );
        let peer = &p.peers()[0];
        assert!(!peer.outbound, "the link to the stopped process is gone");
        assert_eq!(peer.instances.len(), 1, "{:?}", peer.instances);
        assert_eq!(peer.instances[0].instance, y.card.instance);
        let check = crate::mesh::doctor::instances_check(&p.doubled_instances());
        assert!(check.ok, "one process serves the runtime: {}", check.detail);
    }

    /// A restart seen by the side that dials: the new process answers at the old endpoint
    /// within the expiry of the old link, does not know that link, and is dialed again at
    /// once. That is one restart and no reconnect, not a second live instance (I3606).
    #[test]
    fn a_restart_at_the_dialed_endpoint_is_one_restart_test() {
        let net = Arc::new(InProcess::default());
        let p = runtime(&net, "p:1", "root", TrustPolicy::Tofu);
        let old = slot_instance(&net, "r:1");
        let key = p.dial(&["r:1".into()]).unwrap();
        p.sync_with(&key).expect("the dialed link holds");
        drop(old);
        let new = slot_instance(&net, "r:1");
        assert!(
            matches!(p.sync_with(&key), Err(RoundError::Refused(ref r)) if r.code == RefusalCode::UnknownLink),
            "the new process does not know the old link"
        );
        p.dial(&["r:1".into()]).unwrap();
        p.sync_with(&key).expect("the new link holds");
        p.expire_links();
        assert_eq!(p.counters.restarts.load(Ordering::Relaxed), 1);
        assert_eq!(p.counters.reconnects.load(Ordering::Relaxed), 0);
        let instances = &p.peers()[0].instances;
        assert_eq!(instances.len(), 1, "{instances:?}");
        assert_eq!(instances[0].instance, new.card.instance);
    }

    /// An outbound link that has not exchanged within the expiry does not make its instance
    /// live: a new instance that calls after the dialed one went quiet is a restart, even
    /// before the quiet link is expired (I3606).
    #[test]
    fn a_quiet_dialed_instance_is_not_live_test() {
        let net = Arc::new(InProcess::default());
        let p = runtime(&net, "p:1", "root", TrustPolicy::Tofu);
        let (_x, y) = (slot_instance(&net, "r:1"), slot_instance(&net, "r:2"));
        let kx = p.dial(&["r:1".into()]).unwrap();
        p.sync_with(&kx).expect("the dialed link holds");
        std::thread::sleep(p.expiry() + Duration::from_millis(500));
        let ky = y.dial(&["p:1".into()]).unwrap();
        y.sync_with(&ky).expect("the calling link holds");
        assert_eq!(
            p.counters.restarts.load(Ordering::Relaxed),
            1,
            "y after the dialed x went quiet is a restart"
        );
    }

    /// An instance the journal hears beating but no link of this runtime reaches is named
    /// beside the linked ones with no endpoint, and a runtime only the journal hears as
    /// doubled is named too; the check says which endpoints are not linked here (I3606).
    #[test]
    fn the_journal_names_what_no_link_reaches_test() {
        let view = |instance: &str, endpoint: &str| InstanceView {
            instance: instance.into(),
            endpoints: vec![endpoint.into()],
            inbound: true,
            outbound: false,
        };
        let links = BTreeMap::from([(
            "rt-a".to_string(),
            BTreeMap::from([
                ("i1".to_string(), view("i1", "a:1")),
                ("i2".to_string(), view("i2", "a:2")),
            ]),
        )]);
        let journal = vec![
            ("rt-a".to_string(), vec!["i2".to_string(), "i3".to_string()]),
            ("rt-b".to_string(), vec!["j1".to_string(), "j2".to_string()]),
        ];
        let doubled = merge_doubled(links, journal);
        let named: Vec<(&str, Vec<&str>)> = doubled
            .iter()
            .map(|d| {
                (
                    d.runtime.as_str(),
                    d.instances.iter().map(|i| i.instance.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            named,
            vec![("rt-a", vec!["i1", "i2", "i3"]), ("rt-b", vec!["j1", "j2"])]
        );
        assert_eq!(
            doubled[0].instances[1].endpoints,
            vec!["a:2"],
            "the link's endpoint stays"
        );
        assert!(doubled[0].instances[2].endpoints.is_empty());
        let check = crate::mesh::doctor::instances_check(&doubled);
        assert!(!check.ok);
        assert!(
            check.detail.contains("i3 (endpoints not linked here)"),
            "{}",
            check.detail
        );
        assert!(check.detail.contains("i1 at a:1"), "{}", check.detail);
    }

    /// Two live processes of one runtime slot — one node key, one runtime id, two instances
    /// on two endpoints — both dial one peer. Each keeps its own link for ten rounds with no
    /// `unknown_link`, reconnect or restart on any side; `mesh peers` lists the runtime once
    /// with both instances and their endpoints, and `mesh doctor`'s `instances` check fails
    /// naming both. Once one stops, its link is dropped at the expiry as one restart, the
    /// other goes on, and the check passes (I3606).
    #[test]
    fn two_instances_keep_their_links_test() {
        let net = Arc::new(InProcess::default());
        let p = runtime(&net, "p:1", "root", TrustPolicy::Tofu);
        let (x, y) = (slot_instance(&net, "r:1"), slot_instance(&net, "r:2"));
        assert_eq!(x.runtime_key(), y.runtime_key(), "one runtime slot");
        assert_ne!(x.card.instance, y.card.instance, "two processes");
        let kx = x.dial(&["p:1".into()]).unwrap();
        let ky = y.dial(&["p:1".into()]).unwrap();
        for _ in 0..10 {
            x.sync_with(&kx).expect("x's link holds");
            y.sync_with(&ky).expect("y's link holds");
        }
        let unknown = |c: &Cooperation| {
            c.counters
                .refused_in
                .lock()
                .unwrap()
                .get(&RefusalCode::UnknownLink)
                .copied()
                .unwrap_or(0)
        };
        for (side, c) in [("p", &p), ("x", &x), ("y", &y)] {
            assert_eq!(unknown(c), 0, "{side}: an unknown_link refusal");
            assert_eq!(
                c.counters.reconnects.load(Ordering::Relaxed),
                0,
                "{side}: a reconnect"
            );
            assert_eq!(
                c.counters.restarts.load(Ordering::Relaxed),
                0,
                "{side}: a restart"
            );
        }
        let peers = p.peers();
        assert_eq!(peers.len(), 1, "the runtime is listed once: {peers:?}");
        let named: Vec<(String, Vec<String>)> = peers[0]
            .instances
            .iter()
            .map(|i| (i.instance.clone(), i.endpoints.clone()))
            .collect();
        let mut expected = vec![
            (x.card.instance.clone(), vec!["r:1".to_string()]),
            (y.card.instance.clone(), vec!["r:2".to_string()]),
        ];
        expected.sort();
        assert_eq!(named, expected, "both instances, each with its endpoints");
        let check = crate::mesh::doctor::instances_check(&p.doubled_instances());
        assert!(!check.ok, "{}", check.detail);
        for word in [
            x.runtime_key(),
            x.card.instance.as_str(),
            y.card.instance.as_str(),
            "r:1",
            "r:2",
        ] {
            assert!(
                check.detail.contains(word),
                "{word} unnamed: {}",
                check.detail
            );
        }

        // x stops; y goes on beating past the expiry
        let stopped_at = Instant::now();
        while stopped_at.elapsed() < p.expiry() + Duration::from_millis(1500) {
            y.sync_with(&ky).expect("y's link holds while x is silent");
            std::thread::sleep(Duration::from_millis(400));
        }
        p.expire_links();
        assert_eq!(
            p.counters.restarts.load(Ordering::Relaxed),
            1,
            "the instance that stopped is one restart"
        );
        assert_eq!(p.peers()[0].instances.len(), 1, "only y is linked");
        assert_eq!(p.peers()[0].state, LinkState::Connected);
        y.sync_with(&ky).expect("y's link survived x's stop");
        assert!(
            crate::mesh::doctor::instances_check(&p.doubled_instances()).ok,
            "one process serves the runtime again"
        );
    }

    #[test]
    fn a_gone_clients_mesh_session_is_closed_test() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let mut client = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .expect("a stand-in client");
        let started = process_facts(client.id()).expect("it runs").started;
        let named = SessionInfo {
            client_pid: Some(client.id()),
            client_started: Some(started),
            ..SessionInfo::named("claude-code-x", "claude-code")
        };
        a.open_session(named.clone()).unwrap();
        a.claim(
            &named,
            vec!["apps".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        // a session that named no client is left exactly as before
        a.open_session(SessionInfo::named("unnamed", "cli"))
            .unwrap();

        // the client is alive: nothing is closed, the claim holds
        assert!(a.close_ended_clients().is_empty());
        assert!(a.state().claims[0].state.is_live());

        // the client ends without a word: its session is closed once, and its claim ends
        client.kill().unwrap();
        client.wait().unwrap();
        assert_eq!(a.close_ended_clients(), ["claude-code-x"]);
        assert!(a.close_ended_clients().is_empty(), "closed once");
        let state = a.state();
        assert!(
            !state.claims[0].state.is_live(),
            "{:?}",
            state.claims[0].state
        );
        let unnamed = state
            .sessions
            .iter()
            .find(|s| s.info.session == "unnamed")
            .unwrap();
        assert_eq!(unnamed.state, crate::mesh::state::SessionState::Active);

        // a pid the system gave to another process is not the client
        let reused = SessionInfo {
            client_pid: Some(std::process::id()),
            client_started: Some("Mon Jan  1 00:00:00 1990".into()),
            ..SessionInfo::named("reused", "claude-code")
        };
        a.open_session(reused).unwrap();
        assert_eq!(a.close_ended_clients(), ["reused"]);
    }

    #[test]
    fn the_client_is_the_first_ancestor_that_is_no_shell() {
        let line = parse_process_line(" 412 Tue Oct  1 04:23:01 2026 /usr/local/bin/claude\n");
        assert_eq!(
            line,
            Some(ProcessFacts {
                ppid: 412,
                started: "Tue Oct 1 04:23:01 2026".into(),
                command: "/usr/local/bin/claude".into(),
            })
        );
        assert_eq!(parse_process_line(""), None);
        assert_eq!(parse_process_line("12 Tue Oct"), None, "a start cut short");

        let table = |pid: u32| {
            let (ppid, command) = match pid {
                50 => (40, "/opt/homebrew/bin/majordomus-cli"),
                40 => (30, "bash"),
                30 => (20, "/bin/sh"),
                20 => (10, "/opt/claude/claude"),
                10 => (1, "-zsh"),
                _ => return None,
            };
            Some(ProcessFacts {
                ppid,
                started: format!("start of {pid}"),
                command: command.into(),
            })
        };
        assert_eq!(client_of(50, &table), Some((20, "start of 20".into())));
        // nothing but shells up to the first process: no client
        let shells = |pid: u32| {
            table(pid).map(|facts| match pid {
                20 => ProcessFacts {
                    ppid: 1,
                    command: "zsh".into(),
                    ..facts
                },
                _ => facts,
            })
        };
        assert_eq!(client_of(50, &shells), None);
    }

    /// A line whose parent is not a number is no process, and a walk finds no client when
    /// the table lacks where it starts, lacks a process on the way, or never ends.
    #[test]
    fn a_walk_with_a_gap_or_without_an_end_finds_no_client() {
        assert_eq!(
            parse_process_line("init Tue Oct  1 04:23:01 2026 /sbin/launchd"),
            None
        );
        let table = |pid: u32| {
            (pid == 50).then(|| ProcessFacts {
                ppid: 40,
                started: "start of 50".into(),
                command: "bash".into(),
            })
        };
        assert_eq!(client_of(7, &table), None, "the start is not in the table");
        assert_eq!(
            client_of(50, &table),
            None,
            "its parent is not in the table"
        );
        let looping = |pid: u32| {
            Some(ProcessFacts {
                ppid: if pid == 60 { 61 } else { 60 },
                started: format!("start of {pid}"),
                command: "/bin/sh".into(),
            })
        };
        assert_eq!(
            client_of(60, &looping),
            None,
            "two shells that parent each other"
        );
    }

    /// The client of this test process is an ancestor read from this machine's process
    /// table: never this process itself, and named with the start `ps` reports for it.
    #[test]
    fn the_client_of_this_process_is_an_ancestor_named_with_its_start() {
        if let Some((pid, started)) = client_process() {
            assert_ne!(pid, std::process::id());
            assert_eq!(process_facts(pid).map(|p| p.started), Some(started));
        }
    }

    /// The supervisor closes a session whose client has ended on its own, every twelfth
    /// beat, with nobody asking it to.
    #[test]
    fn the_supervisor_closes_a_session_whose_client_has_ended() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        a.open_session(SessionInfo {
            client_pid: Some(std::process::id()),
            client_started: Some("Mon Jan  1 00:00:00 1990".into()),
            ..SessionInfo::named("ended", "claude-code")
        })
        .unwrap();
        let closed = |c: &Cooperation| {
            c.state().sessions.iter().any(|s| {
                s.info.session == "ended" && s.state == crate::mesh::state::SessionState::Closed
            })
        };
        assert!(!closed(&a));
        a.start();
        let deadline = Instant::now() + Duration::from_secs(40);
        while !closed(&a) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        a.stop();
        assert!(closed(&a), "{:?}", a.state().sessions);
    }

    #[test]
    fn retrust_ends_a_link_this_runtime_dialed_as_well_as_one_it_answered() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        b.dial(&["a:1".into()]).expect("linked under tofu");
        // B dialed: it holds A outbound only, and A's key loses its trust all the same
        let ended = b.retrust(TrustConfig::default());
        assert_eq!(ended, vec![a.runtime_key().to_string()]);
        let synced = b.sync_with(a.runtime_key());
        assert!(matches!(synced, Err(RoundError::NoLink)), "{synced:?}");
    }

    /// A body whose serialization fails once it carries an event.
    struct RefusesEvents(usize);

    impl Serialize for RefusesEvents {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            if self.0 > 0 {
                return Err(serde::ser::Error::custom("no events here"));
            }
            serializer.serialize_unit()
        }
    }

    #[test]
    fn a_sync_message_over_the_bound_or_unwritable_is_an_error_and_a_heavy_one_drops_events() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        for name in ["s1", "s2"] {
            a.open_session(session(name)).unwrap();
        }
        let nothing = Marks::new();
        let over = a.sync_within_bound(Domain::SyncRequest, &nothing, |_| {
            "x".repeat(MAX_LINK_MESSAGE)
        });
        assert!(over.unwrap_err().contains("link bound"), "no event fits");
        let refused = a.sync_within_bound(Domain::SyncRequest, &nothing, |events| {
            RefusesEvents(events.len())
        });
        assert_eq!(refused.unwrap_err(), "no events here");
        let bare = a.sync_within_bound(Domain::SyncRequest, &nothing, |_| RefusesEvents(1));
        assert_eq!(
            bare.unwrap_err(),
            "no events here",
            "not even the bare message"
        );
        // a message that grows faster than its events loses events from the end until it fits
        let half = MAX_LINK_MESSAGE / 2;
        let (_, kept) = a
            .sync_within_bound(Domain::SyncRequest, &nothing, |events| {
                "x".repeat(events.len() * half)
            })
            .unwrap();
        assert_eq!(kept, 1, "one event fits beside its padding");
        let (bare, kept) = a
            .sync_within_bound(Domain::SyncRequest, &nothing, |events| {
                "x".repeat(events.len() * MAX_LINK_MESSAGE)
            })
            .unwrap();
        assert_eq!(kept, 0, "not one event fits, and the bare message goes");
        assert_eq!(bare.body, serde_json::json!(""));
    }

    #[test]
    fn a_sync_over_the_link_bound_is_unreachable_and_an_answer_over_it_is_refused() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        let key = a.dial(&["b:1".into()]).unwrap();
        a.sync_with(&key).unwrap();
        b.open_session(session("s1")).unwrap();
        let link = {
            let mut table = a.table.lock().unwrap();
            let out = table
                .peers
                .get_mut(&key)
                .unwrap()
                .outbound
                .as_mut()
                .unwrap();
            std::mem::replace(&mut out.link, "x".repeat(MAX_LINK_MESSAGE))
        };
        let synced = a.sync_with(&key);
        assert!(
            matches!(synced, Err(RoundError::Unreachable(ref e)) if e.contains("link bound")),
            "{synced:?}"
        );
        // a request exactly at the bound whose answer, carrying B's marks, is over it
        let request = |link: String| SyncRequest {
            link,
            counter: 1_000_000,
            instance: a.card.instance.clone(),
            marks: Marks::new(),
            events: vec![],
        };
        let signed = |r: &SyncRequest| {
            sign(
                &a.identity,
                Domain::SyncRequest,
                serde_json::to_value(r).unwrap(),
            )
        };
        let base = serde_json::to_vec(&signed(&request(String::new())))
            .unwrap()
            .len();
        let long = "y".repeat(MAX_LINK_MESSAGE - base);
        let message = signed(&request(long.clone()));
        assert_eq!(
            serde_json::to_vec(&message).unwrap().len(),
            MAX_LINK_MESSAGE
        );
        {
            let mut table = b.table.lock().unwrap();
            let peer = table.inbound_links[&link].clone();
            table.inbound_links.insert(long, peer);
        }
        let reply = b.accept_sync(&message);
        assert_eq!(
            reply.refusal.map(|r| r.code),
            Some(RefusalCode::Oversized),
            "the answer cannot be built under the bound"
        );
    }

    #[test]
    fn a_round_s_outcome_sets_the_pause_before_the_next() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let refusal = |code| {
            Err(RoundError::Refused(LinkRefusal {
                code,
                detail: "test".into(),
                proto_min: LINK_PROTOCOL_MIN,
                proto_max: LINK_PROTOCOL_MAX,
            }))
        };
        let (mut failures, mut unknown) = (0u32, 0u32);
        let beat = a.heartbeat();
        let unknown_link = refusal(RefusalCode::UnknownLink);
        assert_eq!(
            a.after_round(&unknown_link, &mut failures, &mut unknown),
            Duration::ZERO,
            "a restarted answerer is greeted again at once"
        );
        assert_eq!(
            a.after_round(&unknown_link, &mut failures, &mut unknown),
            beat,
            "and no faster than a heartbeat after that"
        );
        assert_eq!(unknown, 2);
        let replay = refusal(RefusalCode::Replay);
        assert_eq!(
            a.after_round(&replay, &mut failures, &mut unknown),
            a.backoff(3)
        );
        assert_eq!(
            a.after_round(&Err(RoundError::NoLink), &mut failures, &mut unknown),
            a.backoff(4)
        );
        assert_eq!(failures, 4);
        assert_eq!(a.after_round(&Ok(()), &mut failures, &mut unknown), beat);
        assert_eq!((failures, unknown), (0, 0));
    }

    #[test]
    fn a_hello_links_both_ways_and_a_claim_crosses_the_link() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        let key = a.dial(&["b:1".into()]).expect("B welcomes A");
        assert_eq!(key, b.runtime_key());
        assert_eq!(
            b.peers()[0].runtime,
            a.runtime_key(),
            "B holds A as its inbound peer"
        );

        a.claim(
            &session("s1"),
            vec!["apps".into()],
            None,
            ClaimMode::Exclusive,
            Some("#184".into()),
        )
        .unwrap();
        a.sync_with(&key).unwrap();
        a.journal.beat_own();
        a.sync_with(&key).unwrap();
        let at_b = b.state();
        assert_eq!(at_b.claims.len(), 1, "B sees A's claim");
        let refused = b.claim(
            &session("s9"),
            vec!["apps/majordomus-cli".into()],
            None,
            ClaimMode::Exclusive,
            None,
        );
        assert!(
            matches!(refused, Err(CooperationError::Conflict(ref c)) if c.len() == 1),
            "{refused:?}"
        );
        assert_eq!(
            a.state().digest,
            b.state().digest,
            "one state, two runtimes"
        );
    }

    #[test]
    fn a_withdrawn_key_loses_its_link_without_a_restart() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        b.dial(&["a:1".into()]).expect("linked under tofu");
        assert_eq!(a.peers().len(), 1);
        // A's declaration now trusts nobody it does not list, and lists nobody
        let ended = a.retrust(TrustConfig::default());
        assert_eq!(ended, vec![b.runtime_key().to_string()], "B's link ended");
        // the link B already holds is gone on A's side: a sync over it is not served
        let synced = b.sync_with(a.runtime_key());
        assert!(
            matches!(synced, Err(RoundError::Refused(ref r)) if r.code == RefusalCode::UnknownLink),
            "{synced:?}"
        );
        // B's next sync meets a link A no longer knows, and its hello is refused
        let reply = b.dial(&["a:1".into()]);
        assert!(
            matches!(reply, Err(RoundError::Refused(ref r)) if r.code == RefusalCode::Untrusted),
            "{reply:?}"
        );
        // and a trust that admits B again lets it link again
        a.retrust(TrustConfig {
            policy: TrustPolicy::DenyUnknown,
            allow: vec![b.identity.public.public_key.clone()],
        });
        assert!(
            b.dial(&["a:1".into()]).is_ok(),
            "trusted again, linked again"
        );
    }

    #[test]
    fn a_hello_addressed_to_one_runtime_is_refused_by_another() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        let c = runtime(&net, "c:1", "root", TrustPolicy::Tofu);
        let addressed = |to: Option<String>| {
            let hello = Hello {
                proto_min: LINK_PROTOCOL_MIN,
                proto_max: LINK_PROTOCOL_MAX,
                card: a.card.clone(),
                nonce: fresh_token(),
                ts: crate::mesh::protocol::now(),
                to,
            };
            sign(
                &a.identity,
                Domain::Hello,
                serde_json::to_value(&hello).unwrap(),
            )
        };
        // a hello on its way to B, captured and replayed to C: refused, and C links nobody
        let to_b = addressed(Some(b.runtime_key().to_string()));
        let refusal = c.accept_hello(&to_b).refusal.expect("refused");
        assert_eq!(refusal.code, RefusalCode::Misaddressed);
        assert!(c.peers().is_empty(), "the replay changed no link of C");
        // the same hello is B's to accept
        assert!(
            b.accept_hello(&to_b).refusal.is_none(),
            "B accepts what was meant for it"
        );
        // a hello that names nobody is still accepted: a seed, a first contact, an older release
        assert!(c.accept_hello(&addressed(None)).refusal.is_none());
        // and the dialer addresses what it knows: a dial to B by key reaches B
        assert_eq!(
            a.dial_to(Some(b.runtime_key()), &["b:1".into()]).unwrap(),
            b.runtime_key()
        );
        let wrong = a.dial_to(Some(c.runtime_key()), &["b:1".into()]);
        assert!(
            matches!(wrong, Err(RoundError::Refused(ref r)) if r.code == RefusalCode::Misaddressed),
            "{wrong:?}"
        );
    }

    #[test]
    fn a_hello_replayed_after_a_restart_cannot_displace_the_link_a_newer_one_made() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        // a hello B addressed to A thirty seconds ago, captured on its way: inside the skew
        // window, and A answers it once
        let captured = sign(
            &b.identity,
            Domain::Hello,
            serde_json::to_value(&Hello {
                proto_min: LINK_PROTOCOL_MIN,
                proto_max: LINK_PROTOCOL_MAX,
                card: b.card.clone(),
                nonce: fresh_token(),
                ts: crate::mesh::protocol::now() - 30,
                to: Some(a.runtime_key().to_string()),
            })
            .unwrap(),
        );
        assert!(a.accept_hello(&captured).refusal.is_none());
        // A restarts: the same key and runtime, and a replay cache that remembers nothing
        let identity = Arc::clone(&a.identity);
        drop(a);
        let a = Cooperation::new(CooperationSetup {
            identity,
            runtime: crate::mesh::repository::runtime_id("a:1"),
            repository: of_root_commits(&["root".into()]),
            endpoints: vec!["a:1".into()],
            version: "test".into(),
            config: CooperationConfig::default(),
            trust: TrustConfig {
                policy: TrustPolicy::Tofu,
                allow: vec![],
            },
            journal_path: None,
            registry: Arc::new(MeshRegistry::new()),
            transport: Arc::clone(&net) as Arc<dyn LinkTransport>,
            board: None,
            checkout: CheckoutFacts::default(),
        })
        .unwrap();
        net.runtimes
            .lock()
            .unwrap()
            .insert("a:1".into(), Arc::downgrade(&a));
        // B links to the restarted A with a fresh hello, and the link carries a sync
        b.dial_to(Some(a.runtime_key()), &["a:1".into()])
            .expect("linked again");
        assert!(b.sync_with(a.runtime_key()).is_ok());
        let reconnects = a.counters.reconnects.load(Ordering::Relaxed);
        // the captured hello, replayed: A's cache has never seen its nonce, and it is refused
        // all the same, because it is older than the hello that made the link it would replace
        let refusal = a.accept_hello(&captured).refusal.expect("refused");
        assert_eq!(refusal.code, RefusalCode::Replay, "{refusal:?}");
        // and the link B holds is the one A still serves
        assert!(
            b.sync_with(a.runtime_key()).is_ok(),
            "the established link was not displaced"
        );
        assert_eq!(a.counters.reconnects.load(Ordering::Relaxed), reconnects);
        assert_eq!(a.peers().len(), 1);
    }

    /// The checks `accept_hello` runs, in its order, each with the refusal it answers and a
    /// word of that refusal's detail: two checks share `malformed` and two share `replay`,
    /// and the detail tells them apart.
    const HELLO_CHECKS: [(HelloFault, RefusalCode, &str); 14] = [
        (HelloFault::Stopped, RefusalCode::NotActive, "stopped"),
        (
            HelloFault::Oversized,
            RefusalCode::Oversized,
            "message bound",
        ),
        (HelloFault::Shape, RefusalCode::Malformed, "not a hello"),
        (HelloFault::Signature, RefusalCode::Signature, "signature"),
        (HelloFault::Stale, RefusalCode::Stale, "skew window"),
        (HelloFault::NonceShape, RefusalCode::Malformed, "32 hex"),
        (
            HelloFault::Protocol,
            RefusalCode::ProtocolUnsupported,
            "link protocol",
        ),
        (HelloFault::SelfLink, RefusalCode::SelfLink, "this runtime"),
        (
            HelloFault::Misaddressed,
            RefusalCode::Misaddressed,
            "another runtime",
        ),
        (
            HelloFault::Repository,
            RefusalCode::RepositoryMismatch,
            "serves repository",
        ),
        (HelloFault::Untrusted, RefusalCode::Untrusted, "not trusted"),
        (HelloFault::OlderThanLink, RefusalCode::Replay, "older than"),
        (
            HelloFault::NonceAnswered,
            RefusalCode::Replay,
            "already answered",
        ),
        (HelloFault::Capacity, RefusalCode::Capacity, "full"),
    ];

    /// One way a hello can fail, made so that it breaks no check before its own.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum HelloFault {
        Stopped,
        Oversized,
        Shape,
        Signature,
        Stale,
        NonceShape,
        Protocol,
        SelfLink,
        Misaddressed,
        Repository,
        Untrusted,
        OlderThanLink,
        NonceAnswered,
        Capacity,
    }

    /// What a fresh answerer says to one hello carrying every fault in `faults`, and to
    /// nothing else: each fault is laid on the same well-formed, addressed, trusted hello.
    fn refusal_of(faults: &[HelloFault]) -> LinkRefusal {
        use HelloFault::*;
        let has = |f: HelloFault| faults.contains(&f);
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        let now = crate::mesh::protocol::now();
        let hello_of = |identity: &NodeIdentity, card: &RuntimeCard, nonce: &str, ts: u64| {
            let hello = Hello {
                proto_min: LINK_PROTOCOL_MIN,
                proto_max: LINK_PROTOCOL_MAX,
                card: card.clone(),
                nonce: nonce.into(),
                ts,
                to: Some(b.runtime_key().to_string()),
            };
            sign(
                identity,
                Domain::Hello,
                serde_json::to_value(&hello).unwrap(),
            )
        };
        let admitted = |message: &Signed| {
            let reply = b.accept_hello(message);
            assert!(reply.refusal.is_none(), "setup: {:?}", reply.refusal);
        };
        // the history the replay and capacity faults need, made of hellos B admits
        let answered = fresh_token();
        if has(NonceAnswered) {
            admitted(&hello_of(&a.identity, &a.card, &answered, now - 30));
        }
        if has(OlderThanLink) {
            admitted(&hello_of(&a.identity, &a.card, &fresh_token(), now));
        }
        let mut card = a.card.clone();
        if has(Capacity) {
            // runtime slots of A's key B has never linked, until B's table is full; the
            // faulty hello comes from one more slot of the same key, so a nonce A's own slot
            // spent is spent for it too
            assert!(
                !has(OlderThanLink),
                "a peer B knows is never refused for capacity"
            );
            let mut slot = 1u64;
            while b.peers().len() < MAX_PEERS {
                let other = RuntimeCard {
                    runtime: format!("{slot:016x}"),
                    ..a.card.clone()
                };
                admitted(&hello_of(&a.identity, &other, &fresh_token(), now));
                slot += 1;
            }
            card.runtime = format!("{slot:016x}");
        }
        // the hello itself
        let mut identity = Arc::clone(&a.identity);
        if has(SelfLink) {
            identity = Arc::clone(&b.identity);
            card = RuntimeCard {
                repo: card.repo.clone(),
                ..b.card.clone()
            };
        }
        if has(Untrusted) {
            // B stops trusting A's key without ending A's link, so the link the age check
            // reads is still there
            *b.trust.write().unwrap() = TrustConfig {
                policy: TrustPolicy::DenyUnknown,
                allow: vec![],
            };
        }
        if has(Repository) {
            card.repo = of_root_commits(&["another-root".into()]).id;
        }
        let mut hello = Hello {
            proto_min: LINK_PROTOCOL_MIN,
            proto_max: LINK_PROTOCOL_MAX,
            card,
            nonce: if has(NonceAnswered) {
                answered
            } else {
                fresh_token()
            },
            ts: if has(OlderThanLink) { now - 30 } else { now },
            to: Some(b.runtime_key().to_string()),
        };
        if has(Misaddressed) {
            hello.to = Some(a.runtime_key().to_string());
        }
        if has(Protocol) {
            (hello.proto_min, hello.proto_max) = (LINK_PROTOCOL_MAX + 1, LINK_PROTOCOL_MAX + 5);
        }
        if has(NonceShape) {
            hello.nonce = "0123".into();
        }
        if has(Stale) {
            hello.ts = now - MAX_LINK_SKEW_SECONDS - 60;
        }
        if has(Signature) {
            identity = Arc::new(NodeIdentity::ephemeral().unwrap());
        }
        let mut message = sign(
            &identity,
            Domain::Hello,
            serde_json::to_value(&hello).unwrap(),
        );
        if has(Shape) {
            message.body.as_object_mut().unwrap().remove("card");
        }
        if has(Oversized) {
            message.sig = "0".repeat(MAX_LINK_MESSAGE);
        }
        if has(Stopped) {
            b.stop();
        }
        b.accept_hello(&message)
            .refusal
            .unwrap_or_else(|| panic!("{faults:?}: admitted"))
    }

    /// The refusal codes of the checks in order, as a document spells them: the numbered
    /// list that follows `start` in `text`, each item ending in its refusal in backticks.
    fn listed_order(text: &str, start: &str) -> Vec<String> {
        let from = text.find(start).unwrap_or_else(|| panic!("no {start:?}"));
        let mut items: Vec<String> = Vec::new();
        for line in text[from..]
            .lines()
            .skip(1)
            .map(str::trim_start)
            .skip_while(|l| !l.starts_with("1. "))
            .take_while(|l| !l.is_empty())
        {
            if line
                .split_once(". ")
                .is_some_and(|(n, _)| n.parse::<u32>().is_ok())
            {
                items.push(line.to_string());
            } else if let Some(item) = items.last_mut() {
                item.push(' ');
                item.push_str(line);
            }
        }
        items
            .iter()
            .map(|item| {
                let (_, code) = item.rsplit_once("(`").expect("an item names its refusal");
                code.trim_end_matches(['`', ')', ';', '.']).to_string()
            })
            .collect()
    }

    /// The order the rule lists is the order the code runs: a hello failing one check is
    /// refused by it, and a hello failing two adjacent checks is refused by the earlier, so
    /// moving a check in `accept_hello` fails here; the rule and docs/MESH.md are read and
    /// must list the same refusals in the same order, so editing either alone fails too.
    #[test]
    fn the_hello_checks_run_in_the_order_the_rule_lists() {
        for (fault, code, word) in HELLO_CHECKS {
            let refusal = refusal_of(&[fault]);
            assert_eq!(refusal.code, code, "{fault:?} alone: {refusal:?}");
            assert!(
                refusal.detail.contains(word),
                "{fault:?} alone: {refusal:?}"
            );
        }
        for pair in HELLO_CHECKS.windows(2) {
            let ((earlier, code, word), (later, _, _)) = (pair[0], pair[1]);
            let refusal = refusal_of(&[earlier, later]);
            assert_eq!(
                refusal.code, code,
                "{earlier:?} before {later:?}: {refusal:?}"
            );
            assert!(
                refusal.detail.contains(word),
                "{earlier:?} before {later:?}: {refusal:?}"
            );
        }
        let codes: Vec<String> = HELLO_CHECKS
            .iter()
            .map(|(_, code, _)| serde_json::to_value(code).unwrap().as_str().unwrap().into())
            .collect();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: &str| std::fs::read_to_string(root.join(path)).expect(path);
        let rule = read(".ai/repo/rules/project/mesh-cooperation-is-authenticated.v2.md");
        assert_eq!(
            listed_order(&rule, "The hello checks, in the order"),
            codes,
            "the rule"
        );
        let mesh = read("docs/MESH.md");
        assert_eq!(
            listed_order(&mesh, "admits it only if, in the order the code checks"),
            codes,
            "docs/MESH.md"
        );
    }

    #[test]
    fn isolation_version_trust_and_replay_are_typed_refusals() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let other_repo = runtime(&net, "x:1", "another-root", TrustPolicy::Tofu);
        let strict = runtime(&net, "s:1", "root", TrustPolicy::DenyUnknown);

        let code = |r: Result<String, RoundError>| match r {
            Err(RoundError::Refused(refusal)) => refusal.code,
            other => panic!("expected a refusal, got {other:?}"),
        };
        assert_eq!(
            code(a.dial(&["x:1".into()])),
            RefusalCode::RepositoryMismatch
        );
        assert!(
            other_repo.peers().is_empty(),
            "no cooperative relationship formed"
        );
        assert_eq!(code(a.dial(&["s:1".into()])), RefusalCode::Untrusted);
        assert!(strict.peers().is_empty());
        assert_eq!(code(a.dial(&["a:1".into()])), RefusalCode::SelfLink);

        // A hello from a future protocol range, properly signed.
        let future = Hello {
            proto_min: LINK_PROTOCOL_MAX + 1,
            proto_max: LINK_PROTOCOL_MAX + 5,
            card: a.card.clone(),
            nonce: fresh_token(),
            ts: crate::mesh::protocol::now(),
            to: None,
        };
        let signed = sign(
            &a.identity,
            Domain::Hello,
            serde_json::to_value(&future).unwrap(),
        );
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        let reply = b.accept_hello(&signed);
        let refusal = reply.refusal.expect("refused");
        assert_eq!(refusal.code, RefusalCode::ProtocolUnsupported);
        assert_eq!(
            (refusal.proto_min, refusal.proto_max),
            (LINK_PROTOCOL_MIN, LINK_PROTOCOL_MAX)
        );

        // A replayed hello. (A fresh nonce first: the refused future hello's nonce is
        // already spent, which is exactly the replay rule.)
        let hello = Hello {
            proto_min: 1,
            proto_max: 1,
            nonce: fresh_token(),
            ..future
        };
        let signed = sign(
            &a.identity,
            Domain::Hello,
            serde_json::to_value(&hello).unwrap(),
        );
        assert!(b.accept_hello(&signed).signed.is_some());
        assert_eq!(
            b.accept_hello(&signed).refusal.unwrap().code,
            RefusalCode::Replay
        );

        // Garbage, a forged signature, and an oversized message.
        let garbage = Signed {
            body: serde_json::json!({"nope": true}),
            sig: "00".into(),
        };
        assert_eq!(
            b.accept_hello(&garbage).refusal.unwrap().code,
            RefusalCode::Malformed
        );
        let mut forged = sign(
            &a.identity,
            Domain::Hello,
            serde_json::to_value(&Hello {
                nonce: fresh_token(),
                ..hello.clone()
            })
            .unwrap(),
        );
        forged.body["card"]["name"] = serde_json::json!("impostor");
        assert_eq!(
            b.accept_hello(&forged).refusal.unwrap().code,
            RefusalCode::Signature
        );
        let huge = Signed {
            body: serde_json::json!({"x": "y".repeat(MAX_LINK_MESSAGE)}),
            sig: String::new(),
        };
        assert_eq!(
            b.accept_hello(&huge).refusal.unwrap().code,
            RefusalCode::Oversized
        );
        assert!(b.status().counters.refused_in.len() >= 4);
    }

    #[test]
    fn a_sync_under_an_unknown_link_or_a_replayed_counter_is_refused() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        let key = a.dial(&["b:1".into()]).unwrap();
        a.sync_with(&key).unwrap();
        let replay = {
            let table = a.table.lock().unwrap();
            let out = table.peers[&key].outbound.clone().unwrap();
            SyncRequest {
                link: out.link,
                counter: out.counter,
                instance: a.card.instance.clone(),
                marks: Marks::new(),
                events: vec![],
            }
        };
        let signed = sign(
            &a.identity,
            Domain::SyncRequest,
            serde_json::to_value(&replay).unwrap(),
        );
        assert_eq!(
            b.accept_sync(&signed).refusal.unwrap().code,
            RefusalCode::Replay
        );
        let unknown = SyncRequest {
            link: fresh_token(),
            counter: 99,
            ..replay
        };
        let signed = sign(
            &a.identity,
            Domain::SyncRequest,
            serde_json::to_value(&unknown).unwrap(),
        );
        assert_eq!(
            b.accept_sync(&signed).refusal.unwrap().code,
            RefusalCode::UnknownLink
        );
    }

    #[test]
    fn three_runtimes_in_a_line_converge_without_loops_or_duplicates() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        let c = runtime(&net, "c:1", "root", TrustPolicy::Tofu);
        let ab = a.dial(&["b:1".into()]).unwrap();
        let cb = c.dial(&["b:1".into()]).unwrap();
        a.claim(
            &session("sa"),
            vec!["apps".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        c.claim(
            &session("sc"),
            vec!["docs".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        for _ in 0..3 {
            for j in [&a, &b, &c] {
                j.journal.beat_own();
            }
            a.sync_with(&ab).unwrap();
            c.sync_with(&cb).unwrap();
        }
        let digests: Vec<String> = [&a, &b, &c].iter().map(|r| r.state().digest).collect();
        assert!(
            digests.windows(2).all(|w| w[0] == w[1]),
            "A, B and C converge: {digests:?}"
        );
        let state = c.state();
        assert_eq!(state.claims.len(), 2);
        assert_eq!(
            c.journal.events().len(),
            4,
            "two sessions and two claims, each once"
        );
        // More rounds carry nothing: replication stopped, no event loops back.
        let before = b.status().counters.events_served;
        a.sync_with(&ab).unwrap();
        c.sync_with(&cb).unwrap();
        assert_eq!(
            b.status().counters.events_served,
            before,
            "nothing left to serve"
        );
        assert_eq!(
            a.status().journal.duplicates + c.status().journal.duplicates,
            0
        );
    }

    #[test]
    fn a_send_is_counted_before_the_peer_can_be_seen_holding_it() {
        // The three-runtime integration test reads the counters once every runtime holds
        // every event, and asserts that quiet rounds add nothing. On a slow runner that
        // reading fell between a peer ingesting a push and the push's answer reaching the
        // dialer, which counted the push only then: the send landed after the reading and
        // passed for an event travelling twice. The transport here stops in that window.
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        let key = a.dial(&["b:1".into()]).unwrap();
        for (r, name, scope) in [(&a, "sa", "apps"), (&b, "sb", "docs")] {
            r.claim(
                &session(name),
                vec![scope.into()],
                None,
                ClaimMode::Exclusive,
                None,
            )
            .unwrap();
        }
        let seen: Arc<Mutex<Vec<(usize, u64, u64)>>> = Arc::default();
        let (dialer, peer, log) = (Arc::downgrade(&a), Arc::downgrade(&b), Arc::clone(&seen));
        *net.answered.lock().unwrap() = Some(Box::new(move || {
            let (Some(dialer), Some(peer)) = (dialer.upgrade(), peer.upgrade()) else {
                return;
            };
            let held = peer
                .journal
                .events()
                .iter()
                .filter(|e| &e.stream == dialer.journal.own_stream())
                .count();
            log.lock().unwrap().push((
                held,
                dialer.status().counters.events_sent,
                peer.status().counters.events_served,
            ));
        }));
        a.sync_with(&key).unwrap();
        a.sync_with(&key).unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            vec![(2, 2, 2), (2, 2, 2)],
            "while the answer is on its way the peer holds the dialer's session and claim, \
             and both sides already count what they sent; the quiet round adds nothing"
        );
        assert_eq!(
            a.status().counters.events_sent,
            2,
            "and the answer adds nothing"
        );
        assert_eq!(
            a.status().journal.duplicates + b.status().journal.duplicates,
            0
        );
    }

    /// I3444: a release written while no round gets through waits in the journal, and the next
    /// round delivers it with everything written before it, in order: the far side never goes
    /// on reading the claim as held once the rounds are back. Meanwhile the doctor says that
    /// what this runtime writes reaches nobody.
    #[test]
    fn test_a_release_reaches_every_linked_runtime() {
        use crate::mesh::doctor::replication_check;
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        let key = a.dial(&["b:1".into()]).unwrap();
        let take = |scope: &str| {
            a.claim(
                &session("s1"),
                vec![scope.into()],
                None,
                ClaimMode::Exclusive,
                None,
            )
            .unwrap()
            .key
        };
        let on_b = |claim: &str| {
            b.state()
                .claims
                .iter()
                .find(|c| c.key == claim)
                .map(|c| c.state.clone())
        };
        let exchange = || {
            a.journal.beat_own();
            b.journal.beat_own();
            a.sync_with(&key)
        };
        let (first, second) = (take("apps"), take("docs"));
        exchange().unwrap();
        a.release(&first).unwrap();
        exchange().unwrap();
        assert_eq!(
            on_b(&first),
            Some(ClaimState::Released),
            "while replicating"
        );
        assert_eq!(a.own_exclusive_claims(), 1);
        assert!(replication_check(a.runtime_key(), 1, &a.peers()).ok);

        net.cut.lock().unwrap().push("b:1".into());
        let late = take("site");
        a.release(&second).expect("written, and not yet delivered");
        assert!(matches!(exchange(), Err(RoundError::Unreachable(_))));
        assert_eq!(on_b(&second), Some(ClaimState::Held), "b has not heard it");
        let mut cut_off = a.peers();
        cut_off[0].state = LinkState::Unreachable;
        let check = replication_check(a.runtime_key(), 1, &cut_off);
        assert!(!check.ok, "{}", check.detail);
        assert!(
            check.detail.contains(a.runtime_key()) && check.detail.contains(b.runtime_key()),
            "{}",
            check.detail
        );
        cut_off[0].last_error = None;
        assert!(!replication_check(a.runtime_key(), 1, &cut_off).ok);
        assert!(replication_check(a.runtime_key(), 0, &cut_off).ok);
        cut_off[0].state = LinkState::Expired;
        assert!(
            replication_check(a.runtime_key(), 1, &cut_off).ok,
            "a runtime that ended is not a broken link"
        );

        net.cut.lock().unwrap().clear();
        exchange().unwrap();
        assert_eq!(on_b(&second), Some(ClaimState::Released));
        assert_eq!(on_b(&late), Some(ClaimState::Held));
        let of_a = |c: &Cooperation| -> Vec<u64> {
            let own = a.journal.own_stream();
            let events = c.journal.events();
            events
                .iter()
                .filter(|e| &e.stream == own)
                .map(|e| e.seq)
                .collect()
        };
        assert_eq!(of_a(&a), of_a(&b), "no event lost or reordered");
        b.claim(
            &session("s2"),
            vec!["docs".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .expect("the released scope is free on the other runtime");
    }

    #[test]
    fn a_partition_expires_the_far_side_and_healing_reconciles_to_one_winner() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        let key = a.dial(&["b:1".into()]).unwrap();
        a.journal.beat_own();
        b.journal.beat_own();
        a.sync_with(&key).unwrap();

        // Partition: both sides claim the same scope, as each is allowed to.
        net.cut.lock().unwrap().push("b:1".into());
        assert!(matches!(a.sync_with(&key), Err(RoundError::Unreachable(_))));
        assert!(a.peers()[0].failures >= 1);
        a.claim(
            &session("s1"),
            vec!["apps".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(3200));
        b.claim(
            &session("s2"),
            vec!["apps".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .expect("A's stream has expired at B, so nothing there refuses B");

        // Heal: one round each way, and both name the same single winner.
        net.cut.lock().unwrap().clear();
        a.journal.beat_own();
        b.journal.beat_own();
        match a.sync_with(&key) {
            Ok(()) => {}
            Err(RoundError::Refused(r)) if r.code == RefusalCode::UnknownLink => {
                let key = a.dial(&["b:1".into()]).unwrap();
                a.sync_with(&key).unwrap();
            }
            Err(e) => panic!("{e}"),
        }
        let (sa, sb) = (a.state(), b.state());
        assert_eq!(sa.digest, sb.digest, "the partition healed into one state");
        let held = sa
            .claims
            .iter()
            .filter(|c| c.state == crate::mesh::state::ClaimState::Held)
            .count();
        let conflicted = sa
            .claims
            .iter()
            .filter(|c| matches!(c.state, crate::mesh::state::ClaimState::Conflicted(_)))
            .count();
        assert_eq!(
            (held, conflicted),
            (1, 1),
            "one winner, one named conflict — never two holders"
        );
    }

    #[test]
    fn a_reviewer_must_carry_the_feature_and_stop_ends_every_thread() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let b = runtime(&net, "b:1", "root", TrustPolicy::Tofu);
        let key = a.dial(&["b:1".into()]).unwrap();
        a.table
            .lock()
            .unwrap()
            .peers
            .get_mut(&key)
            .unwrap()
            .card
            .features = vec!["claims".into()];
        let refused = a.request_review(
            "s1",
            "feature/x".into(),
            vec![],
            None,
            Some(key.clone()),
            None,
        );
        assert!(
            matches!(refused, Err(CooperationError::FeatureUnsupported(_))),
            "{refused:?}"
        );
        assert!(matches!(
            a.request_review(
                "s1",
                "feature/x".into(),
                vec![],
                None,
                Some("nobody".into()),
                None
            ),
            Err(CooperationError::NotFound(_))
        ));
        assert!(a
            .request_review("s1", "feature/x".into(), vec![], None, None, None)
            .is_ok());

        a.start();
        b.start();
        std::thread::sleep(Duration::from_millis(300));
        assert!(a.status().counters.threads >= 1);
        a.stop();
        b.stop();
        let deadline = Instant::now() + Duration::from_secs(3);
        while (a.status().counters.threads > 0 || b.status().counters.threads > 0)
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            a.status().counters.threads,
            0,
            "stop leaves no cooperation thread behind"
        );
        assert_eq!(
            a.accept_hello(&Signed {
                body: serde_json::json!({}),
                sig: String::new()
            })
            .refusal
            .unwrap()
            .code,
            RefusalCode::NotActive
        );
    }

    #[test]
    fn the_board_is_projected_into_sessions_and_advisory_claims_and_withdrawn_with_it() {
        let net = Arc::new(InProcess::default());
        let board = Arc::new(crate::peers::PeerBoard::new());
        let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
        let a = Cooperation::new(CooperationSetup {
            identity,
            runtime: "00000000000000a1".into(),
            repository: of_root_commits(&["root".into()]),
            endpoints: vec!["a:1".into()],
            version: "test".into(),
            config: CooperationConfig::default(),
            trust: TrustConfig::default(),
            journal_path: None,
            registry: Arc::new(MeshRegistry::new()),
            transport: Arc::clone(&net) as Arc<dyn LinkTransport>,
            board: Some(Arc::clone(&board)),
            checkout: CheckoutFacts::default(),
        })
        .unwrap();
        let p = board.attach(crate::peers::Transport::Http);
        board.announce(&p, "implement the mesh", vec!["apps/majordomus-cli".into()]);
        a.project_board();
        a.project_board();
        let state = a.state();
        assert_eq!(state.sessions.len(), 1);
        assert_eq!(
            state.sessions[0].info.intent.as_deref(),
            Some("implement the mesh")
        );
        assert_eq!(state.claims.len(), 1, "projecting twice claims once");
        assert_eq!(state.claims[0].mode, ClaimMode::Advisory);

        board.announce(&p, "write the docs", vec!["docs".into()]);
        a.project_board();
        let state = a.state();
        let live: Vec<_> = state.claims.iter().filter(|c| c.state.is_live()).collect();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].scope, vec!["docs".to_string()]);

        // an intent past the journal's bound is projected once, clipped, and then left alone:
        // compared unclipped it differed from the projection on every pass and reopened the
        // session each time (986 of 1000 journal events on 2026-10-10)
        let long = format!("relay the train {}", "x".repeat(600));
        board.announce(&p, &long, vec!["docs".into()]);
        a.project_board();
        let once = a.state();
        assert_eq!(
            once.sessions[0].info.intent.as_deref().map(str::len),
            Some(512),
            "clipped to the bound"
        );
        let events = a.journal().events().len();
        a.project_board();
        a.project_board();
        assert_eq!(
            a.journal().events().len(),
            events,
            "an unchanged long intent writes nothing"
        );
        assert_eq!(a.state().digest, once.digest);

        board.detach(&p);
        a.project_board();
        let state = a.state();
        assert!(
            state.claims.iter().all(|c| !c.state.is_live()),
            "a departed session holds nothing"
        );
    }

    /// The 5d incident (2026-10-22), in one runtime: a worker took the lease exclusively
    /// and then sat on a dialog while its server beat on. Once the ttl passes without real
    /// work its exclusive claim reads suspended and refuses nobody, its advisory claim and
    /// its session are untouched, and nothing was written to make it so; when the worker
    /// works again, one beat makes the claim hold again (I3990).
    #[test]
    fn a_stalled_board_session_s_exclusive_claim_is_suspended_and_holds_again_on_progress() {
        use crate::mesh::state::{admission_conflicts, ClaimState, SessionState};
        let net = Arc::new(InProcess::default());
        let board = Arc::new(crate::peers::PeerBoard::new());
        let a = Cooperation::new(CooperationSetup {
            identity: Arc::new(NodeIdentity::ephemeral().unwrap()),
            runtime: "00000000000000a1".into(),
            repository: of_root_commits(&["root".into()]),
            endpoints: vec!["a:1".into()],
            version: "test".into(),
            config: CooperationConfig {
                heartbeat_seconds: 1,
                expiry_seconds: 3,
                session_ttl_seconds: 8,
                ..CooperationConfig::default()
            },
            trust: TrustConfig::default(),
            journal_path: None,
            registry: Arc::new(MeshRegistry::new()),
            transport: Arc::clone(&net) as Arc<dyn LinkTransport>,
            board: Some(Arc::clone(&board)),
            checkout: CheckoutFacts::default(),
        })
        .unwrap();
        let beats = |c: &Cooperation| {
            c.journal()
                .events()
                .iter()
                .filter(|e| e.kind() == "session_beat")
                .count()
        };
        let p = board.attach(crate::peers::Transport::Http);
        board.announce(&p, "land the train", vec!["docs".into()]);
        a.project_board();
        let worker = SessionInfo::named(&format!("board-{p}"), "test");
        a.claim(
            &worker,
            vec!["integration".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        assert_eq!(
            beats(&a),
            1,
            "an exclusive claim of a board session beats at once; its advisory one does not"
        );
        let start = Instant::now();
        let mine = format!("{}/board-{p}", a.journal().own_stream());
        let exclusive = |s: &CooperationState| {
            s.claims
                .iter()
                .find(|c| c.mode == ClaimMode::Exclusive)
                .unwrap()
                .state
                .clone()
        };
        let advisory = |s: &CooperationState| {
            s.claims
                .iter()
                .find(|c| c.mode == ClaimMode::Advisory)
                .unwrap()
                .state
                .clone()
        };

        // within the ttl nothing happens, and nothing is written while nothing is worked
        a.beat_sessions_at(start + Duration::from_secs(3));
        assert_eq!(beats(&a), 1);
        assert_eq!(
            exclusive(&a.state_at(start + Duration::from_secs(3))),
            ClaimState::Held
        );

        // past it: the exclusive claim is suspended and admits another; nothing else moved
        let events = a.journal().events().len();
        a.beat_sessions_at(start + Duration::from_secs(9));
        assert_eq!(a.journal().events().len(), events, "a stall writes nothing");
        let stalled = a.state_at(start + Duration::from_secs(9));
        assert!(matches!(
            exclusive(&stalled),
            ClaimState::Suspended(why) if why.contains("stopped making progress")
        ));
        assert_eq!(
            advisory(&stalled),
            ClaimState::Held,
            "advisory claims are untouched"
        );
        let view = stalled.sessions.iter().find(|s| s.key == mine).unwrap();
        assert_eq!(
            view.state,
            SessionState::Active,
            "an idle session is not closed"
        );
        let other = format!("{}/s2", a.journal().own_stream());
        assert!(
            admission_conflicts(
                &stalled,
                &other,
                &["integration".into()],
                ClaimMode::Exclusive
            )
            .is_empty(),
            "the lease is free for the next claimant"
        );

        // a peer that only pings writes nothing
        board.touch(&p);
        a.project_board();
        a.beat_sessions_at(start + Duration::from_secs(20));
        assert_eq!(a.journal().events().len(), events, "a ping is not progress");

        // real work: one beat, and the claim holds again
        board.progress(&p);
        a.beat_sessions_at(start + Duration::from_secs(20));
        assert_eq!(beats(&a), 2);
        assert_eq!(exclusive(&a.state()), ClaimState::Held);

        // and a long-running process may speak for a session with a phase
        let phase = "waiting on CI run 42";
        let written = a
            .beat_at(
                &format!("board-{p}"),
                Some(phase.into()),
                None,
                start + Duration::from_secs(40),
            )
            .unwrap();
        assert!(written.key.ends_with(&format!("/board-{p}")));
        let (_, said) = a.journal().session_beat_age(&mine).unwrap();
        assert_eq!(said.as_deref(), Some(phase));
        let dead = u32::MAX - 1;
        assert!(
            a.beat(&format!("board-{p}"), None, Some(dead)).is_err(),
            "a dead pid beats nothing"
        );
    }

    /// A runtime with a progress ttl of `ttl` seconds, a heartbeat of one, and `board`.
    fn progress_runtime(ttl: u64, board: Option<Arc<crate::peers::PeerBoard>>) -> Arc<Cooperation> {
        Cooperation::new(CooperationSetup {
            identity: Arc::new(NodeIdentity::ephemeral().unwrap()),
            runtime: "00000000000000a1".into(),
            repository: of_root_commits(&["root".into()]),
            endpoints: vec!["a:1".into()],
            version: "test".into(),
            config: CooperationConfig {
                heartbeat_seconds: 1,
                expiry_seconds: 3,
                session_ttl_seconds: ttl,
                ..CooperationConfig::default()
            },
            trust: TrustConfig::default(),
            journal_path: None,
            registry: Arc::new(MeshRegistry::new()),
            transport: Arc::new(InProcess::default()) as Arc<dyn LinkTransport>,
            board,
            checkout: CheckoutFacts::default(),
        })
        .unwrap()
    }

    fn session_beats(c: &Cooperation) -> Vec<MeshEvent> {
        c.journal()
            .events()
            .into_iter()
            .filter(|e| e.kind() == "session_beat")
            .collect()
    }

    /// B1 of the review of 2026-10-23: a script that beats every second with a phase that
    /// changes every second ("waiting on CI (13s)") writes at most one beat a quarter of the
    /// ttl — the newer phase is held and shown, not written — so it cannot spend the
    /// runtime's beats.
    #[test]
    fn a_phase_changing_beater_writes_at_most_one_beat_a_quarter_of_the_ttl() {
        let a = progress_runtime(8, None);
        let lander = SessionInfo::named("lander", "cli");
        a.claim(
            &lander,
            vec!["integration".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        assert!(
            session_beats(&a).is_empty(),
            "a command-line claim beats nothing by itself"
        );
        let start = Instant::now();
        let span = 120u64;
        for second in 0..span {
            a.beat_at(
                "lander",
                Some(format!("waiting on CI ({second}s)")),
                None,
                start + Duration::from_secs(second),
            )
            .unwrap();
        }
        let interval = 8 / 4;
        let written = session_beats(&a).len() as u64;
        assert!(
            written <= span.div_ceil(interval),
            "{written} beats in {span} s with a {interval} s interval"
        );
        assert!(written >= span / interval - 1, "and it did beat: {written}");
        let key = format!("{}/lander", a.journal().own_stream());
        assert_eq!(
            a.session_phase(&key).as_deref(),
            Some("waiting on CI (119s)"),
            "the newest phase is shown though it was not written"
        );
    }

    /// B1: only a session holding a live exclusive claim is beaten for. A worker that only
    /// announces holds advisory claims, which refuse nobody, and costs no beat however hard
    /// it works; a mesh beat for it writes nothing and says why.
    #[test]
    fn an_advisory_only_session_writes_no_beats() {
        let board = Arc::new(crate::peers::PeerBoard::new());
        let a = progress_runtime(8, Some(Arc::clone(&board)));
        let p = board.attach(crate::peers::Transport::Http);
        board.announce(&p, "document the mesh", vec!["docs".into()]);
        a.project_board();
        let start = Instant::now();
        for second in [3, 6, 9, 12] {
            board.progress(&p);
            a.beat_sessions_at(start + Duration::from_secs(second));
        }
        assert!(session_beats(&a).is_empty(), "{:?}", session_beats(&a));
        let refused = a
            .beat_at(&format!("board-{p}"), Some("working".into()), None, start)
            .expect_err("nothing a beat would keep");
        assert!(
            refused.to_string().contains("no exclusive claim"),
            "{refused}"
        );
    }

    /// I3992: what a beat writes, by what the session's newest written beat was.
    #[test]
    fn a_beat_is_progress_a_mark_or_the_clear_of_one() {
        let ttl = Duration::from_secs(8);
        let now = Instant::now();
        let written = Written {
            key: "s/k".into(),
            event: "s/1".into(),
            lamport: 1,
            durability: Durability::default(),
            epoch: None,
        };
        let last = |at: Option<Instant>, marked: Option<&str>| LastBeat {
            at,
            phase: marked.map(str::to_string),
            written: written.clone(),
            marked: marked.map(str::to_string),
        };
        let dialog = Some("blocked: permission dialog");
        // a first beat
        assert_eq!(beat_kind(None, None, now, ttl), Some(BeatKind::Progress));
        assert_eq!(beat_kind(None, dialog, now, ttl), Some(BeatKind::Mark));
        // progress inside a quarter of the ttl writes nothing; past it, it does
        let worked = last(Some(now), None);
        assert_eq!(beat_kind(Some(&worked), Some("x"), now, ttl), None);
        let later = now + ttl / 4;
        assert_eq!(
            beat_kind(Some(&worked), None, later, ttl),
            Some(BeatKind::Progress)
        );
        // a wait is written at once, and said again it is the same mark
        assert_eq!(
            beat_kind(Some(&worked), dialog, now, ttl),
            Some(BeatKind::Mark)
        );
        let waiting = last(Some(now), dialog);
        assert_eq!(beat_kind(Some(&waiting), dialog, now, ttl), None);
        let input = Some("blocked: awaiting input");
        assert_eq!(
            beat_kind(Some(&waiting), input, now, ttl),
            Some(BeatKind::Mark)
        );
        // the first beat after it that is not a wait clears it at once
        assert_eq!(
            beat_kind(Some(&waiting), None, now, ttl),
            Some(BeatKind::Clear)
        );
        let only_waited = last(None, dialog);
        assert_eq!(
            beat_kind(Some(&only_waited), None, now, ttl),
            Some(BeatKind::Clear)
        );
    }

    /// I3992: a wait on a person is written at once, whatever the interval and whether or
    /// not the session holds an exclusive claim, and is no progress: it re-arms nothing,
    /// moves no clock and spends none of the progress beats; the next real work clears it
    /// at once, and progress keeps its interval after that.
    #[test]
    fn a_wait_on_a_person_is_written_at_once_and_spends_no_progress_beat() {
        let a = progress_runtime(8, None);
        a.claim(
            &SessionInfo::named("lander", "cli"),
            vec!["integration".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        a.beat_at("lander", Some("waiting on CI".into()), None, at(0))
            .unwrap();
        assert_eq!(session_beats(&a).len(), 1);
        let dialog = "blocked: permission dialog";
        a.beat_at("lander", Some(dialog.into()), None, at(500))
            .unwrap();
        assert_eq!(session_beats(&a).len(), 2, "inside the interval, at once");
        a.beat_at("lander", Some(dialog.into()), None, at(600))
            .unwrap();
        assert_eq!(session_beats(&a).len(), 2, "the same wait said again");
        let key = format!("{}/lander", a.journal().own_stream());
        let (age, phase) = a.journal().session_beat_age(&key).unwrap();
        assert_eq!(phase.as_deref(), Some(dialog));
        assert!(age.is_some(), "the clock the progress started still runs");
        assert_eq!(
            a.beats.lock().unwrap().get("lander").unwrap().at,
            Some(at(0)),
            "the mark is not progress"
        );
        assert_eq!(a.session_beat_tally().written, 1, "no progress beat spent");
        // the next real work clears it at once, and is progress
        a.beat_at("lander", None, None, at(700)).unwrap();
        assert_eq!(session_beats(&a).len(), 3);
        assert_eq!(a.journal().session_beat_age(&key).unwrap().1, None);
        assert_eq!(a.session_phase(&key), None);
        assert_eq!(
            a.beats.lock().unwrap().get("lander").unwrap().at,
            Some(at(700))
        );
        a.beat_at("lander", Some("editing".into()), None, at(800))
            .unwrap();
        assert_eq!(session_beats(&a).len(), 3, "progress keeps its interval");

        // a session holding nothing is marked and cleared, and beats nothing else
        a.open_session(SessionInfo::named("claude-code-s1", "claude-code"))
            .unwrap();
        a.beat_at(
            "claude-code-s1",
            Some("blocked: awaiting input".into()),
            None,
            at(0),
        )
        .expect("a wait needs no claim");
        a.beat_at("claude-code-s1", None, None, at(100))
            .expect("nor does its clear");
        assert_eq!(session_beats(&a).len(), 5);
        a.beat_at("claude-code-s1", None, None, at(5000))
            .expect_err("then nothing a beat would keep");
        assert_eq!(session_beats(&a).len(), 5);
    }

    /// I3992: the waits on a person have a window of their own; past its limit a wait is
    /// withheld and still shown by the runtime that holds it, and the progress beats are
    /// untouched.
    #[test]
    fn waits_past_their_limit_are_withheld_and_still_shown() {
        let ttl = 3600;
        let a = progress_runtime(ttl, None);
        a.open_session(SessionInfo::named("s", "cli")).unwrap();
        let limit = session_beat_limit(Duration::from_secs(ttl));
        let start = Instant::now();
        for n in 0..limit {
            let phase = if n % 2 == 0 {
                Some("blocked: awaiting input".to_string())
            } else {
                None
            };
            a.beat_at("s", phase, None, start + Duration::from_secs(n as u64))
                .unwrap();
        }
        assert_eq!(session_beats(&a).len(), limit);
        let past = start + Duration::from_secs(limit as u64);
        a.beat_at("s", Some("blocked: permission dialog".into()), None, past)
            .expect_err("the window is spent");
        assert_eq!(session_beats(&a).len(), limit);
        let key = format!("{}/s", a.journal().own_stream());
        assert_eq!(
            a.session_phase(&key).as_deref(),
            Some("blocked: permission dialog"),
            "shown by the runtime that holds it"
        );
        let tally = a.session_beat_tally();
        assert_eq!(
            (tally.written, tally.withheld),
            (0, 0),
            "no progress beat spent"
        );
    }

    /// I3992: a first wait of a session that never beat, withheld past the limit, has no beat
    /// to be shown beside: it is refused, and nothing is shown for the session until it
    /// beats.
    #[test]
    fn a_first_wait_past_the_limit_is_withheld_and_shown_nowhere() {
        let ttl = 3600;
        let a = progress_runtime(ttl, None);
        a.open_session(SessionInfo::named("s", "cli")).unwrap();
        a.open_session(SessionInfo::named("t", "cli")).unwrap();
        let limit = session_beat_limit(Duration::from_secs(ttl));
        let start = Instant::now();
        for n in 0..limit {
            let phase = if n % 2 == 0 {
                Some("blocked: awaiting input".to_string())
            } else {
                None
            };
            a.beat_at("s", phase, None, start + Duration::from_secs(n as u64))
                .unwrap();
        }
        let past = start + Duration::from_secs(limit as u64);
        a.beat_at("t", Some("blocked: permission dialog".into()), None, past)
            .expect_err("the window is spent");
        assert!(!a.beats.lock().unwrap().contains_key("t"));
        let key = format!("{}/t", a.journal().own_stream());
        assert_eq!(a.session_phase(&key), None);
    }

    /// B1: past its limit per window a runtime withholds beats — never a ttl-0 beat that
    /// turns the rule off — warns once, and fails `mesh doctor`'s session_beats check; the
    /// window moving lets it beat again.
    #[test]
    fn a_runtime_past_its_beat_limit_withholds_beats_and_says_so() {
        let ttl = 3600;
        let a = progress_runtime(ttl, None);
        let limit = session_beat_limit(Duration::from_secs(ttl));
        assert_eq!(limit, SESSION_BEAT_SESSIONS * 4);
        for n in 0..=limit {
            a.claim(
                &SessionInfo::named(&format!("s{n}"), "cli"),
                vec![format!("d{n}")],
                None,
                ClaimMode::Exclusive,
                None,
            )
            .unwrap();
        }
        let start = Instant::now();
        for n in 0..limit {
            a.beat_at(&format!("s{n}"), None, None, start).unwrap();
        }
        let over = format!("s{limit}");
        assert!(
            a.beat_at(&over, None, None, start).is_err(),
            "the limit holds"
        );
        assert_eq!(session_beats(&a).len(), limit);
        assert!(
            session_beats(&a).iter().all(|e| matches!(
                e.body(),
                Some(EventBody::SessionBeat { ttl_seconds, .. }) if ttl_seconds == 3600
            )),
            "nothing turns the rule off"
        );
        let tally = a.session_beat_tally();
        assert_eq!((tally.written, tally.withheld), (limit as u64, 1));
        assert!(tally.withheld_recently);
        let check = crate::mesh::doctor::session_beats_check(&tally);
        assert!(
            !check.ok && check.detail.contains("1 session beat(s) withheld"),
            "{}",
            check.detail
        );
        // asked again inside the window it is withheld again, and counted, though the
        // warning was said once
        assert!(a.beat_at(&over, None, None, start).is_err());
        assert_eq!(a.session_beat_tally().withheld, 2);
        assert_eq!(session_beats(&a).len(), limit);
        // an hour on, the window has moved
        a.beat_at(&over, None, None, start + SESSION_BEAT_WINDOW)
            .expect("the window moved");
    }

    /// N1 of the review of 2026-10-23: a holder that resumes after another session was
    /// admitted over its suspended exclusive claim does not get the scope back. Its next beat
    /// is preceded by the release of that claim, saying why, and it must claim again through
    /// admission — which the newcomer now refuses. Two sessions never both hold one scope.
    #[test]
    fn a_resumed_holder_releases_a_claim_another_session_was_admitted_over() {
        let board = Arc::new(crate::peers::PeerBoard::new());
        let a = progress_runtime(8, Some(Arc::clone(&board)));
        let p = board.attach(crate::peers::Transport::Http);
        board.progress(&p);
        let worker = SessionInfo::named(&format!("board-{p}"), "test");
        a.claim(
            &worker,
            vec!["integration".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        assert_eq!(session_beats(&a).len(), 1);
        let start = Instant::now();
        // while it is silent another session is admitted over it (admission read it
        // suspended at that moment; the journal holds what it then wrote)
        a.journal()
            .append_own(EventBody::ClaimAcquired {
                claim: "c-newcomer".into(),
                session: "s2".into(),
                scope: vec!["integration".into()],
                intent: None,
                mode: ClaimMode::Exclusive,
                issue: None,
                epoch: 0,
            })
            .unwrap();
        let silent = a.state_at(start + Duration::from_secs(9));
        let mine = format!("{}/board-{p}", a.journal().own_stream());
        let held_by = |s: &CooperationState, session: &str| {
            s.claims
                .iter()
                .find(|c| c.session == session)
                .map(|c| c.state.clone())
                .unwrap()
        };
        assert!(matches!(held_by(&silent, &mine), ClaimState::Suspended(_)));
        let newcomer = format!("{}/s2", a.journal().own_stream());
        assert_eq!(held_by(&silent, &newcomer), ClaimState::Held);

        // the worker comes back
        board.progress(&p);
        a.beat_sessions_at(start + Duration::from_secs(20));
        let now = a.state();
        assert_eq!(held_by(&now, &mine), ClaimState::Released, "not re-armed");
        assert_eq!(
            held_by(&now, &newcomer),
            ClaimState::Held,
            "one holder, the newcomer"
        );
        assert_eq!(session_beats(&a).len(), 1, "nothing was left to beat for");
        let reason = a.journal().events().iter().find_map(|e| match e.body() {
            Some(EventBody::ClaimReleased { reason, .. }) => reason,
            _ => None,
        });
        assert_eq!(reason.as_deref(), Some(OVERTAKEN));
        assert!(
            matches!(
                a.claim(
                    &worker,
                    vec!["integration".into()],
                    None,
                    ClaimMode::Exclusive,
                    None
                ),
                Err(CooperationError::Conflict(_))
            ),
            "it claims again through admission, which the newcomer's claim refuses"
        );
    }

    /// I3174: a session whose exclusive claim another session was admitted over under a higher
    /// epoch lets that claim go, saying it was overtaken, the next time it beats; it is not
    /// beaten for again, and the newcomer keeps the scope.
    #[test]
    fn a_beat_releases_an_own_claim_superseded_under_a_higher_epoch() {
        let a = progress_runtime(8, None);
        let old = a
            .claim(
                &SessionInfo::named("s1", "cli"),
                vec!["docs".into()],
                None,
                ClaimMode::Exclusive,
                None,
            )
            .unwrap();
        assert_eq!(old.epoch, Some(1));
        a.journal()
            .append_own(EventBody::ClaimAcquired {
                claim: "c-new".into(),
                session: "s2".into(),
                scope: vec!["docs".into()],
                intent: None,
                mode: ClaimMode::Exclusive,
                issue: None,
                epoch: 2,
            })
            .unwrap();
        let state_of = |key: &str| {
            a.state()
                .claims
                .into_iter()
                .find(|c| c.key == key)
                .map(|c| c.state)
                .unwrap()
        };
        assert!(matches!(state_of(&old.key), ClaimState::Superseded(_)));
        let beats = session_beats(&a).len();
        let _ = a.beat_at("s1", None, None, Instant::now());
        assert_eq!(state_of(&old.key), ClaimState::Released);
        let newcomer = format!("{}/c-new", a.journal().own_stream());
        assert_eq!(state_of(&newcomer), ClaimState::Held);
        assert_eq!(
            session_beats(&a).len(),
            beats,
            "nothing was left to beat for"
        );
        let reason = a.journal().events().iter().find_map(|e| match e.body() {
            Some(EventBody::ClaimReleased { reason, .. }) => reason,
            _ => None,
        });
        assert_eq!(reason.as_deref(), Some(OVERTAKEN));
    }

    /// I3174: a holder whose claim another session was admitted over writes nothing under it —
    /// not when it names its old epoch, and not when it names none — and is told who holds the
    /// scope now. A write under the current epoch is admitted and carries it. Letting the old
    /// claim go and claiming anew, once the scope is free, is the way back.
    #[test]
    fn case_a_stale_epoch_is_refused() {
        use crate::mesh::records::{RecordKind, RecordWrite};
        let a = progress_runtime(0, None);
        let take = |session: &str| {
            a.claim(
                &SessionInfo::named(session, "cli"),
                vec!["docs".into()],
                None,
                ClaimMode::Exclusive,
                None,
            )
        };
        let completion = |epoch: Option<u64>| RecordWrite {
            kind: Some(RecordKind::Outcome),
            task: "I3174".into(),
            scope: vec!["docs/MESH.md".into()],
            title: "done".into(),
            epoch,
            ..RecordWrite::default()
        };
        let old = take("s1").unwrap();
        assert_eq!(old.epoch, Some(1));
        let done = a.write_record("s1", completion(None)).unwrap();
        let written = |key: &str| a.state().records.into_iter().find(|r| r.key == key);
        assert_eq!(written(&done.key).unwrap().epoch, Some(1), "carried");

        // another session was admitted while s1 was not heard
        a.journal()
            .append_own(EventBody::ClaimAcquired {
                claim: "c-new".into(),
                session: "s2".into(),
                scope: vec!["docs".into()],
                intent: None,
                mode: ClaimMode::Exclusive,
                issue: None,
                epoch: 2,
            })
            .unwrap();
        let holder = format!("{}/s2", a.journal().own_stream());
        for named in [None, Some(1)] {
            let refused = a.write_record("s1", completion(named)).unwrap_err();
            assert!(
                matches!(&refused, CooperationError::StaleEpoch(m)
                    if m.contains(&holder) && m.contains("epoch 2")),
                "{named:?}: {refused}"
            );
        }
        a.write_record("s2", completion(Some(2)))
            .expect("the current holder writes");
        assert!(matches!(
            a.write_record("s2", completion(Some(7))),
            Err(CooperationError::StaleEpoch(_))
        ));

        assert!(matches!(take("s1"), Err(CooperationError::Conflict(_))));
        a.release(&old.key).expect("a lost claim can be let go of");
        a.release(&format!("{}/c-new", a.journal().own_stream()))
            .unwrap();
        assert_eq!(take("s1").unwrap().epoch, Some(3));
        a.write_record("s1", completion(Some(3)))
            .expect("the claim taken anew is current");
    }

    /// With the progress rule turned off (`session_ttl_seconds: 0`) nothing beats: a board
    /// session's exclusive claim costs no beat, the heartbeat beats for nobody, and a beat
    /// asked for is refused, saying the rule is off — its claims live by the stream rule
    /// alone (I3990).
    #[test]
    fn a_runtime_with_the_progress_rule_off_beats_for_nobody() {
        let board = Arc::new(crate::peers::PeerBoard::new());
        let a = progress_runtime(0, Some(Arc::clone(&board)));
        let p = board.attach(crate::peers::Transport::Http);
        board.progress(&p);
        let session = format!("board-{p}");
        a.claim(
            &SessionInfo::named(&session, "test"),
            vec!["integration".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        board.progress(&p);
        a.beat_sessions_at(Instant::now() + Duration::from_secs(3600));
        assert!(session_beats(&a).is_empty(), "{:?}", session_beats(&a));
        let refused = a
            .beat(&session, Some("working".into()), None)
            .expect_err("the rule is off");
        assert!(
            refused.to_string().contains("the progress rule is off"),
            "{refused}"
        );
        assert_eq!(a.session_beat_tally().limit, 0);
        assert!(a.state().claims.iter().all(|c| c.state.is_live()));
    }

    /// A beat speaks for a session this runtime opened, and for a live process when it names
    /// one: the pid is shown with the phase, or alone when the phase is blank (I3990).
    #[test]
    fn a_beat_names_its_live_process_beside_its_phase() {
        let a = progress_runtime(8, None);
        assert!(matches!(
            a.beat("nobody", None, None),
            Err(CooperationError::NotFound(_))
        ));
        a.claim(
            &SessionInfo::named("lander", "cli"),
            vec!["integration".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        let pid = std::process::id();
        let key = format!("{}/lander", a.journal().own_stream());
        let start = Instant::now();
        a.beat_at(
            "lander",
            Some("waiting on CI run 42".into()),
            Some(pid),
            start,
        )
        .unwrap();
        assert_eq!(
            a.session_phase(&key),
            Some(format!("waiting on CI run 42 (pid {pid})"))
        );
        // a quarter of the ttl on, a blank phase names the process alone, and is written
        a.beat_at(
            "lander",
            Some("  ".into()),
            Some(pid),
            start + Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(a.session_phase(&key), Some(format!("pid {pid}")));
        assert_eq!(
            a.session_phase("another-stream/lander"),
            None,
            "this runtime holds the phases of its own sessions alone"
        );
        let (_, written) = a.journal().session_beat_age(&key).unwrap();
        assert_eq!(written, Some(format!("pid {pid}")));
        assert_eq!(session_beats(&a).len(), 2);
    }

    /// A runtime without a board has no board peer to speak for: a session named like one is
    /// beaten for when it asks, never at its claim or by the heartbeat (I3990).
    #[test]
    fn a_board_named_session_without_a_board_beats_only_when_it_asks() {
        let a = progress_runtime(8, None);
        a.claim(
            &SessionInfo::named("board-p1", "test"),
            vec!["integration".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        assert!(session_beats(&a).is_empty(), "no peer behind it");
        a.beat_sessions_at(Instant::now() + Duration::from_secs(4));
        assert!(
            session_beats(&a).is_empty(),
            "no board to read progress from"
        );
        a.beat("board-p1", None, None).expect("it asks");
        assert_eq!(session_beats(&a).len(), 1);
    }

    /// A released exclusive claim keeps nothing: a session left with released claims alone
    /// is refused a beat, and one that claims again beats for the claim it holds (I3990).
    #[test]
    fn a_released_claim_arms_no_beat() {
        let a = progress_runtime(8, None);
        let lander = SessionInfo::named("lander", "cli");
        let first = a
            .claim(
                &lander,
                vec!["docs".into()],
                None,
                ClaimMode::Exclusive,
                None,
            )
            .unwrap();
        a.release(&first.key).unwrap();
        assert!(
            a.beat("lander", None, None).is_err(),
            "a released claim is nothing to keep"
        );
        a.claim(
            &lander,
            vec!["integration".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        a.beat("lander", None, None)
            .expect("the held claim is kept");
        assert_eq!(session_beats(&a).len(), 1);
    }

    /// The heartbeat beats for a board session only on its worker's real work: one holding an
    /// exclusive claim that never worked is left to suspend, and one whose claim reached the
    /// journal without a beat is beaten for at its first work (I3990).
    #[test]
    fn the_heartbeat_beats_for_a_board_session_only_on_its_workers_progress() {
        let board = Arc::new(crate::peers::PeerBoard::new());
        let a = progress_runtime(8, Some(Arc::clone(&board)));
        let p = board.attach(crate::peers::Transport::Http);
        let session = format!("board-{p}");
        a.open_session(SessionInfo::named(&session, "test"))
            .unwrap();
        a.journal()
            .append_own(EventBody::ClaimAcquired {
                claim: "c-1".into(),
                session: session.clone(),
                scope: vec!["integration".into()],
                intent: None,
                mode: ClaimMode::Exclusive,
                issue: None,
                epoch: 0,
            })
            .unwrap();
        let start = Instant::now();
        a.beat_sessions_at(start);
        assert!(session_beats(&a).is_empty(), "no work, no beat");
        board.progress(&p);
        a.beat_sessions_at(start + Duration::from_secs(1));
        assert_eq!(
            session_beats(&a).len(),
            1,
            "its first work is beaten for at once"
        );
    }

    /// A board session that takes a second exclusive claim inside a quarter of the ttl of
    /// its last beat writes no second beat: the beat it has keeps both claims (I3990).
    #[test]
    fn a_second_exclusive_claim_inside_the_interval_is_kept_by_the_last_beat() {
        let board = Arc::new(crate::peers::PeerBoard::new());
        let a = progress_runtime(8, Some(Arc::clone(&board)));
        let p = board.attach(crate::peers::Transport::Http);
        let worker = SessionInfo::named(&format!("board-{p}"), "test");
        for path in ["integration", "docs"] {
            a.claim(&worker, vec![path.into()], None, ClaimMode::Exclusive, None)
                .unwrap();
        }
        assert_eq!(session_beats(&a).len(), 1);
        let state = a.state();
        assert_eq!(state.claims.len(), 2);
        assert!(state.claims.iter().all(|c| c.state.is_live()));
    }

    /// A claim the journal refuses — a scope that leaves the repository — is refused to its
    /// caller, and no claim is left behind to beat for.
    #[test]
    fn a_claim_over_a_path_outside_the_repository_is_refused_and_leaves_no_claim() {
        let a = progress_runtime(8, None);
        let refused = a
            .claim(
                &SessionInfo::named("s1", "cli"),
                vec!["../etc".into()],
                None,
                ClaimMode::Exclusive,
                None,
            )
            .unwrap_err();
        assert!(matches!(refused, CooperationError::Invalid(_)), "{refused}");
        assert!(a.state().claims.is_empty());
        assert!(session_beats(&a).is_empty());
    }

    #[test]
    fn a_release_is_the_holders_and_a_session_close_ends_its_claims() {
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let w = a
            .claim(
                &session("s1"),
                vec!["apps".into()],
                None,
                ClaimMode::Exclusive,
                None,
            )
            .unwrap();
        assert!(matches!(
            a.release("someone-else/c-1"),
            Err(CooperationError::NotOwn(_))
        ));
        a.release(&w.key).unwrap();
        let w2 = a
            .claim(
                &session("s1"),
                vec!["docs".into()],
                None,
                ClaimMode::Exclusive,
                None,
            )
            .unwrap();
        a.close_session("s1").unwrap();
        let state = a.state();
        let second = state.claims.iter().find(|c| c.key == w2.key).unwrap();
        assert!(matches!(
            second.state,
            crate::mesh::state::ClaimState::Expired(_)
        ));
    }

    /// A registry record of node `node` (as a 32-hex node id) for the dial selection: the
    /// runtime slot `runtime`, one endpoint, repository `root`, public key `key`.
    fn record(node: usize, runtime: &str, presence: Presence, key: &str) -> NodeRecord {
        NodeRecord {
            node_id: serde_json::from_value(serde_json::json!(format!("{node:032x}"))).unwrap(),
            runtime: runtime.into(),
            public_key: key.into(),
            display_name: format!("node-{node}"),
            instance_id: serde_json::from_value(serde_json::json!("0000000000000001")).unwrap(),
            trust: TrustState::Observed,
            presence,
            endpoints: vec![format!("{runtime}:1")],
            capabilities: vec![],
            repositories: vec!["root".into()],
            protocol_version: 2,
            version: "test".into(),
            sources: vec![],
            first_seen: String::new(),
            last_seen: String::new(),
            restarts: 0,
        }
    }

    fn ids(targets: &[Target]) -> Vec<String> {
        targets.iter().map(|t| t.id.clone()).collect()
    }

    /// The registry keeps a stopped runtime's record for its retention, fifteen minutes, and
    /// every runtime of a machine lists the registry in one order. Twenty stopped worktree
    /// servers whose keys sort before the five that run filled the per-node cap with the
    /// dead: no live runtime dialed a live sibling, and the machine's worktrees shared no
    /// claims until the stopped records expired.
    #[test]
    fn a_node_s_present_runtimes_are_dialed_before_the_stopped_ones() {
        let mut records: Vec<NodeRecord> = (0..20)
            .map(|i| record(1, &format!("{i:016}"), Presence::Absent, "trusted"))
            .collect();
        records.extend(
            (100..105).map(|i| record(1, &format!("{i:016}"), Presence::Present, "trusted")),
        );
        let key = |r: &NodeRecord| format!("{}-{}", r.node_id, r.runtime);
        let live: Vec<String> = records[20..].iter().map(key).collect();
        let own = live[0].clone();

        let chosen = ids(&dial_targets(&records, "root", &own, |k| k == "trusted"));

        assert_eq!(chosen.len(), MAX_TARGETS_PER_NODE, "the cap still holds");
        assert!(!chosen.contains(&own), "a runtime never dials itself");
        let siblings: Vec<&String> = live[1..].iter().filter(|k| chosen.contains(k)).collect();
        assert_eq!(
            siblings.len(),
            live.len() - 1,
            "every live sibling is dialed; chosen: {chosen:?}"
        );
    }

    /// On 2026-10-23 two MacBooks shared no claim for hours: each ran a dozen loopback
    /// worktree servers and one hub bound beyond loopback, the loopback records sorted first
    /// and filled the per-node cap, and neither machine ever dialed the other's hub.
    #[test]
    fn another_node_s_loopback_runtimes_are_not_dialed_and_its_hub_is() {
        let mut records: Vec<NodeRecord> = (0..12)
            .map(|i| {
                let mut r = record(1, &format!("{i:016}"), Presence::Present, "trusted");
                r.endpoints = vec![format!("127.0.0.1:{}", 9000 + i)];
                r
            })
            .collect();
        let mut hub = record(1, "ffffffffffffffff", Presence::Present, "trusted");
        hub.endpoints = vec!["192.168.100.100:8791".into(), "127.0.0.1:8791".into()];
        records.push(hub);
        let mut sibling = record(0, "0000000000000002", Presence::Present, "trusted");
        sibling.endpoints = vec!["127.0.0.1:9454".into()];
        records.push(sibling);
        let own = format!("{:032x}-{:016x}", 0, 1);

        let chosen = ids(&dial_targets(&records, "root", &own, |k| k == "trusted"));

        assert_eq!(
            chosen,
            vec![
                format!("{:032x}-0000000000000002", 0),
                format!("{:032x}-ffffffffffffffff", 1),
            ],
            "this node's loopback sibling and the other node's hub, nothing it cannot reach"
        );
    }

    use proptest::strategy::{Just, Strategy};

    proptest::proptest! {
        /// For any registry: of a node with present runtimes, min(cap, present) of them are
        /// dialed; of every node, min(cap, eligible); and the choice does not depend on the
        /// order the records arrive in.
        #[test]
        fn the_dial_selection_takes_present_runtimes_first_whatever_the_order(
            (mix, order) in proptest::collection::vec(
                (0usize..3, proptest::bool::ANY, 0usize..4),
                0..48,
            )
            .prop_flat_map(|mix| {
                let order: Vec<usize> = (0..mix.len()).collect();
                (Just(mix), Just(order).prop_shuffle())
            })
        ) {
            let records: Vec<NodeRecord> = mix
                .iter()
                .enumerate()
                .map(|(i, (node, present, kind))| {
                    let presence = if *present { Presence::Present } else { Presence::Absent };
                    let key = if *kind == 0 { "stranger" } else { "trusted" };
                    record(*node, &format!("{i:016x}"), presence, key)
                })
                .collect();
            let shuffled: Vec<NodeRecord> = order.iter().map(|&i| records[i].clone()).collect();
            let own = format!("{:032x}-{:016x}", 0, 0);
            let trusted = |k: &str| k == "trusted";

            let chosen = ids(&dial_targets(&records, "root", &own, trusted));
            proptest::prop_assert_eq!(
                &chosen,
                &ids(&dial_targets(&shuffled, "root", &own, trusted)),
                "the same records in another order choose the same targets"
            );
            for node in 0..3 {
                let prefix = format!("{node:032x}-");
                let eligible: Vec<(String, bool)> = records
                    .iter()
                    .filter(|r| r.node_id.as_str() == format!("{node:032x}"))
                    .filter(|r| trusted(&r.public_key))
                    .map(|r| {
                        let key = format!("{}-{}", r.node_id, r.runtime);
                        (key, r.presence == Presence::Present)
                    })
                    .filter(|(k, _)| *k != own)
                    .collect();
                let present = eligible.iter().filter(|(_, p)| *p).count();
                let of_node: Vec<&String> =
                    chosen.iter().filter(|k| k.starts_with(&prefix)).collect();
                let present_chosen = of_node
                    .iter()
                    .filter(|k| eligible.iter().any(|(e, p)| *p && e == **k))
                    .count();
                let cap = MAX_TARGETS_PER_NODE;
                proptest::prop_assert_eq!(of_node.len(), eligible.len().min(cap));
                proptest::prop_assert_eq!(present_chosen, present.min(cap));
            }
        }
    }

    #[test]
    fn a_build_cache_record_the_journal_refuses_is_not_remembered_as_published() {
        use crate::mesh::build_cache::Scope;
        use crate::mesh::journal::BuildCacheOffer;
        let net = Arc::new(InProcess::default());
        let a = runtime(&net, "a:1", "root", TrustPolicy::Tofu);
        let offer = BuildCacheOffer {
            protocol: "s3".into(),
            provider: "minio".into(),
            scope: Scope::Lan,
            endpoint: "http://192.0.2.10:9000".into(),
            bucket: "majordomus-build-cache".into(),
            priority: 0,
            headroom_gib: None,
            lifetime_seconds: 30,
        };
        let mut publisher = BuildCachePublisher::default();
        // user information is where a key would ride: the journal refuses it
        let smuggled = BuildCacheOffer {
            endpoint: "http://k:s@192.0.2.10:9000".into(),
            ..offer.clone()
        };
        let refused = a.write_build_cache_record(
            &mut publisher,
            EventBody::BuildCacheOffered { offer: smuggled },
        );
        assert!(refused.is_none());
        assert!(
            publisher.published.is_none(),
            "so the next heartbeat tries again"
        );
        let written = a.write_build_cache_record(
            &mut publisher,
            EventBody::BuildCacheOffered {
                offer: offer.clone(),
            },
        );
        assert_eq!(written.unwrap().body["kind"], "build_cache_offered");
        assert_eq!(publisher.published, Some(offer));
        let withdrawn = a.write_build_cache_record(
            &mut publisher,
            EventBody::BuildCacheWithdrawn {
                reason: "its own probe says unhealthy".into(),
            },
        );
        assert!(withdrawn.is_some());
        assert!(
            publisher.published.is_none(),
            "a withdrawal forgets the offer"
        );
        assert_eq!(
            publisher.withdrawn.as_deref(),
            Some("its own probe says unhealthy"),
            "and remembers why, so an uncertain reason can be refined"
        );
        let other = a.write_build_cache_record(
            &mut publisher,
            EventBody::SessionClosed {
                session: "s".into(),
            },
        );
        assert!(other.is_some());
        assert!(
            publisher.published.is_none() && publisher.withdrawn.is_none(),
            "a record that is neither an offer nor a withdrawal leaves nothing to refine"
        );
    }
}
