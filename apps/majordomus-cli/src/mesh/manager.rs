//! The discovery manager: provider lifecycle, the one verification path, and the one
//! registry. Providers hand raw bytes here; this thread parses, checks bounds and
//! staleness, verifies the signature, evaluates trust, and only then touches the
//! registry — in that order, for every transport alike. A provider cannot skip a step
//! because no provider ever parses.
//!
//! The runtime lives on the capability [`Context`](crate::capability::Context) from
//! process start, inactive, and a shared server activates it when the repository's mesh
//! declaration says so. Activation is idempotent, bounded, and never blocks startup:
//! sockets open on their own threads, and a provider that cannot start is a `Failed`
//! status, not a failed server.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::broadcast::BroadcastProvider;
use super::config::{BroadcastMode, MeshConfig, TrustConfig};
use super::cooperation::{Cooperation, CooperationStatus};
use super::identity::{NodeIdentity, PublicIdentity};
use super::multicast::MulticastProvider;
use super::protocol::{self, Refusal};
use super::provider::{Beacon, MeshProvider, Observation, ProviderContext, ProviderStatus};
use super::registry::{MeshRegistry, MeshSource, NodeRecord, Tallies};
use super::rendezvous::{RegisterAnswer, RendezvousProvider};
use super::tailscale::TailscaleProvider;
use super::trust;
use super::MeshError;

/// How often the manager thread checks the stop flag while nothing arrives.
const RECV_TIMEOUT: Duration = Duration::from_millis(500);

/// The most candidates one register answer carries.
const MAX_CANDIDATES: usize = 32;

/// Refused datagrams, by reason. The diagnosis of a hostile or misconfigured network:
/// a mesh that hears garbage says so, with numbers, instead of being quietly empty.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema)]
pub struct Refusals {
    /// Longer than the datagram bound.
    pub oversized: u64,
    /// Not an envelope.
    pub malformed: u64,
    /// A protocol version this executable does not read.
    pub version: u64,
    /// Out-of-bounds fields.
    pub bounds: u64,
    /// Outside the clock-skew window.
    pub stale: u64,
    /// A signature that does not verify.
    pub signature: u64,
    /// This node's own datagrams, heard back and skipped.
    pub self_heard: u64,
    /// Observations dropped because the queue to the registry was full: a flood, counted
    /// rather than held (I2133).
    #[serde(default)]
    pub overflow: u64,
}

#[derive(Default)]
struct RefusalCounters {
    oversized: AtomicU64,
    malformed: AtomicU64,
    version: AtomicU64,
    bounds: AtomicU64,
    stale: AtomicU64,
    signature: AtomicU64,
    self_heard: AtomicU64,
    /// Shared with the providers' queue, which counts its drops here.
    overflow: Arc<AtomicU64>,
}

impl RefusalCounters {
    fn count(&self, refusal: &Refusal) {
        let counter = match refusal {
            Refusal::Oversized => &self.oversized,
            Refusal::Malformed => &self.malformed,
            Refusal::Version => &self.version,
            Refusal::Bounds => &self.bounds,
            Refusal::Stale => &self.stale,
            Refusal::Signature => &self.signature,
        };
        counter.fetch_add(1, Ordering::Relaxed);
    }

    fn snapshot(&self) -> Refusals {
        Refusals {
            oversized: self.oversized.load(Ordering::Relaxed),
            malformed: self.malformed.load(Ordering::Relaxed),
            version: self.version.load(Ordering::Relaxed),
            bounds: self.bounds.load(Ordering::Relaxed),
            stale: self.stale.load(Ordering::Relaxed),
            signature: self.signature.load(Ordering::Relaxed),
            self_heard: self.self_heard.load(Ordering::Relaxed),
            overflow: self.overflow.load(Ordering::Relaxed),
        }
    }
}

/// The whole mesh, as every surface reports it.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MeshStatus {
    /// Whether the mesh is running in this process.
    pub active: bool,
    /// Why not, when it is not: no declaration, disabled, no identity, stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// This node, when the mesh has an identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<PublicIdentity>,
    /// The endpoints this node advertises: what a peer dials to reach it. The bound
    /// interface's addresses, or the one public URL a hosted hub is started with (ADR 0220).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub advertised: Vec<String>,
    /// The trust policy in force.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_policy: Option<String>,
    /// Every provider, canonical order (by id).
    pub providers: Vec<ProviderStatus>,
    /// The registry's tallies.
    pub tallies: Tallies,
    /// Refused datagrams, by reason.
    pub refusals: Refusals,
    /// When the mesh started, RFC 3339.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    /// What this server is on the mesh, and why, while the mesh is active (I4931).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<RoleChoice>,
    /// The work the declaration asks for that this server's role does not do, each with
    /// why: configured and not started, apart from `providers`, which started (I4931).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<Skipped>,
}

/// What a server is on the mesh (I4931). A node — a checkout's server, or a hub on the
/// owner's own network — runs every provider its declaration asks for. A hosted hub, a
/// server a hosting provider runs, does the hub's work only: its HTTP routes, the registry,
/// `mesh.register` and the links its trusted callers open. Multicast, broadcast, the tailnet
/// probe and rendezvous at a private or overlay address can reach nothing from a provider's
/// network, and each would be work and attack surface on a small instance.
///
/// ```
/// use majordomus_cli::mesh::manager::MeshRole;
/// assert_eq!(MeshRole::default(), MeshRole::Node);
/// assert_eq!(serde_json::to_value(MeshRole::Hub).unwrap(), serde_json::json!("hub"));
/// assert!(MeshRole::Node.projects_board() && !MeshRole::Hub.projects_board());
/// assert!(MeshRole::Node.offers_build_cache() && !MeshRole::Hub.offers_build_cache());
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MeshRole {
    /// Every provider the declaration asks for.
    #[default]
    Node,
    /// A hosted hub: the hub's work only.
    Hub,
}

impl MeshRole {
    /// Whether this role projects its own peer board into the journal. Nobody works in a
    /// hosted hub's checkout: its callers' boards travel from their own runtimes.
    ///
    /// ```
    /// use majordomus_cli::mesh::manager::MeshRole;
    /// assert!(MeshRole::Node.projects_board());
    /// assert!(!MeshRole::Hub.projects_board());
    /// ```
    pub fn projects_board(self) -> bool {
        self == MeshRole::Node
    }

    /// Whether this role offers a build cache it serves. A hosted hub builds nothing, and
    /// its disk is gone at every boot.
    ///
    /// ```
    /// use majordomus_cli::mesh::manager::MeshRole;
    /// assert!(MeshRole::Node.offers_build_cache());
    /// assert!(!MeshRole::Hub.offers_build_cache());
    /// ```
    pub fn offers_build_cache(self) -> bool {
        self == MeshRole::Node
    }
}

/// A role, with what decided it.
///
/// ```
/// use majordomus_cli::mesh::manager::{MeshRole, RoleChoice};
/// let node = RoleChoice::default();
/// assert_eq!(node.role, MeshRole::Node);
/// assert_eq!(serde_json::to_value(&node).unwrap(), serde_json::json!({ "role": "node" }));
/// let hub = RoleChoice::of_server(None, Some("SEED"));
/// assert_eq!(serde_json::to_value(&hub).unwrap()["role"], "hub");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RoleChoice {
    /// The role.
    pub role: MeshRole,
    /// What made it this role; absent for a node, which is what a server is by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub because: Option<String>,
}

impl RoleChoice {
    /// The role `serve` derives from how it was started: a hub when the deployment it binds
    /// names a hosting provider, or when its key is a deployment's secret
    /// (`--node-seed-env`); a node otherwise (I4931).
    ///
    /// ```
    /// use majordomus_cli::mesh::manager::{MeshRole, RoleChoice};
    /// let hub = RoleChoice::of_server(Some("gigalixir"), None);
    /// assert_eq!(hub.role, MeshRole::Hub);
    /// assert!(hub.because.unwrap().contains("gigalixir"));
    /// let seeded = RoleChoice::of_server(None, Some("SEED"));
    /// assert_eq!(seeded.role, MeshRole::Hub);
    /// assert!(seeded.because.unwrap().contains("--node-seed-env SEED"));
    /// assert_eq!(RoleChoice::of_server(None, None), RoleChoice::default());
    /// ```
    pub fn of_server(provider: Option<&str>, node_seed_env: Option<&str>) -> RoleChoice {
        let because = match (provider, node_seed_env) {
            (Some(provider), _) => {
                format!("the deployment it serves names the provider {provider}")
            }
            (None, Some(var)) => {
                format!("started with --node-seed-env {var}: its key is a deployment's secret")
            }
            (None, None) => return RoleChoice::default(),
        };
        RoleChoice {
            role: MeshRole::Hub,
            because: Some(because),
        }
    }
}

/// Mesh work a declaration asks for and a role does not do, with why (I4931).
///
/// ```
/// use majordomus_cli::mesh::config::MeshConfig;
/// use majordomus_cli::mesh::manager::{MeshRole, ProviderPlan};
/// let config: MeshConfig = serde_json::from_value(serde_json::json!({
///     "schema": "mesh/v1", "kind": "mesh", "id": "m", "enabled": true,
///     "tailscale": { "enabled": false },
///     "rendezvous": { "endpoints": ["http://10.0.0.1:8791"] },
/// })).unwrap();
/// let skipped = ProviderPlan::of(&config, MeshRole::Hub, &[]).skipped;
/// let rendezvous = skipped.iter().find(|s| s.id == "rendezvous").unwrap();
/// assert_eq!(rendezvous.endpoint.as_deref(), Some("http://10.0.0.1:8791"));
/// assert!(rendezvous.reason.contains("a private address (RFC 1918)"));
/// assert!(skipped.iter().any(|s| s.id == "udp_multicast" && s.endpoint.is_none()));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Skipped {
    /// The provider's id (`udp_multicast`, `udp_broadcast`, `tailscale`, `rendezvous`), or
    /// the cooperation work skipped (`board_projection`, `build_cache_offer`).
    pub id: String,
    /// The one endpoint skipped, when the provider runs for the others or for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// Why this role does not do it.
    pub reason: String,
}

impl Skipped {
    fn new(id: &str, endpoint: Option<&str>, reason: &str) -> Skipped {
        Skipped {
            id: id.into(),
            endpoint: endpoint.map(str::to_string),
            reason: reason.into(),
        }
    }
}

/// The providers a role starts for a declaration, not yet started, and what it skips with
/// why: the whole difference between a node and a hosted hub, decided before any socket
/// opens (I4931). `own` is what this server advertises: a hub skips a rendezvous at its own
/// address, because registering with itself finds nobody.
///
/// ```
/// use majordomus_cli::mesh::config::MeshConfig;
/// use majordomus_cli::mesh::manager::{MeshRole, ProviderPlan};
/// let config: MeshConfig = serde_json::from_value(serde_json::json!({
///     "schema": "mesh/v1", "kind": "mesh", "id": "m", "enabled": true,
///     "multicast": { "enabled": false }, "tailscale": { "enabled": false },
///     "rendezvous": { "endpoints": ["https://hub.example"] },
/// })).unwrap();
/// let plan = ProviderPlan::of(&config, MeshRole::Hub, &[]);
/// let ids: Vec<&str> = plan.providers.iter().map(|p| p.id()).collect();
/// assert_eq!(ids, ["rendezvous"], "a public rendezvous is the hub's to register at");
/// assert_eq!(plan.skipped.len(), 2, "its board and its build cache");
/// ```
pub struct ProviderPlan {
    /// What starts, in the order it starts.
    pub providers: Vec<Box<dyn MeshProvider>>,
    /// What does not, with why.
    pub skipped: Vec<Skipped>,
}

impl ProviderPlan {
    /// The plan of `role` for `config`.
    ///
    /// ```
    /// use majordomus_cli::mesh::config::MeshConfig;
    /// use majordomus_cli::mesh::manager::{MeshRole, ProviderPlan};
    /// let config: MeshConfig = serde_json::from_value(serde_json::json!({
    ///     "schema": "mesh/v1", "kind": "mesh", "id": "m", "enabled": true,
    ///     "rendezvous": { "endpoints": ["http://192.168.1.2:8791", "https://hub.example"] },
    /// })).unwrap();
    /// let ids = |plan: &ProviderPlan| plan.providers.iter().map(|p| p.id()).collect::<Vec<_>>();
    /// let node = ProviderPlan::of(&config, MeshRole::Node, &[]);
    /// assert_eq!(ids(&node), ["udp_multicast", "rendezvous", "tailscale"]);
    /// assert!(node.skipped.is_empty());
    /// let hub = ProviderPlan::of(&config, MeshRole::Hub, &["https://hub.example".into()]);
    /// assert!(ids(&hub).is_empty(), "its own address and a private one: nothing to dial");
    /// assert_eq!(hub.skipped.len(), 6);
    /// ```
    pub fn of(config: &MeshConfig, role: MeshRole, own: &[String]) -> ProviderPlan {
        let hub = role == MeshRole::Hub;
        let mut providers: Vec<Box<dyn MeshProvider>> = Vec::new();
        let mut skipped = Vec::new();
        if config.multicast.enabled {
            match hub {
                true => skipped.push(Skipped::new(
                    "udp_multicast",
                    None,
                    "a hosted hub joins no multicast group: a provider's network carries no LAN, and a UDP listener in its instance would hear nothing and stand open",
                )),
                false => {
                    providers.push(Box::new(MulticastProvider::new(config.multicast.clone())))
                }
            }
        }
        if config.broadcast.mode != BroadcastMode::Disabled {
            match hub {
                true => skipped.push(Skipped::new(
                    "udp_broadcast",
                    None,
                    "a hosted hub broadcasts nothing: a provider's network carries no LAN to broadcast on",
                )),
                false => providers.push(Box::new(BroadcastProvider::new(
                    config.broadcast.clone(),
                    !config.multicast.enabled,
                ))),
            }
        }
        let mut endpoints = config.rendezvous.endpoints.clone();
        if hub {
            endpoints.retain(|endpoint| match hub_skips(endpoint, own) {
                Some(reason) => {
                    skipped.push(Skipped::new("rendezvous", Some(endpoint), &reason));
                    false
                }
                None => true,
            });
        }
        if !endpoints.is_empty() {
            providers.push(Box::new(RendezvousProvider::new(
                endpoints,
                config.rendezvous.interval_seconds,
            )));
        }
        // the tailnet's online peers are asked as rendezvous: a machine joining the tailnet
        // is found with no address written by hand (I2410)
        if config.tailscale.enabled {
            match hub {
                true => skipped.push(Skipped::new(
                    "tailscale",
                    None,
                    "a hosted hub runs no tailnet probe: a provider's instance is on no tailnet, and its peers' tailnet addresses are private to it",
                )),
                false => {
                    providers.push(Box::new(TailscaleProvider::new(config.tailscale.clone())))
                }
            }
        }
        if hub {
            skipped.push(Skipped::new(
                "board_projection",
                None,
                "a hosted hub projects no peer board of its own: nobody works in its checkout, and its callers' boards travel from their own runtimes",
            ));
            skipped.push(Skipped::new(
                "build_cache_offer",
                None,
                "a hosted hub offers no build cache: it builds nothing, and its disk is gone at every boot",
            ));
        }
        ProviderPlan { providers, skipped }
    }
}

/// Why a hosted hub does not register at the rendezvous `endpoint`, or `None` when it does:
/// an address no provider's network routes to — loopback, private, link-local, a tailnet's or
/// a carrier-grade NAT's, unique-local — a name only a LAN or a tailnet resolves, or the
/// hub's own advertised address (`own`). Judged on the text the declaration holds, before
/// anything is resolved or dialed; what a name resolves to at dial time is the transport's
/// to judge.
fn hub_skips(endpoint: &str, own: &[String]) -> Option<String> {
    let bare = |e: &str| e.trim_end_matches('/').to_ascii_lowercase();
    if own.iter().any(|o| bare(o) == bare(endpoint)) {
        return Some(
            "this hub's own advertised endpoint: registering with itself finds nobody".into(),
        );
    }
    let authority = endpoint
        .split_once("://")
        .map_or(endpoint, |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host = match authority.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => authority
            .rsplit_once(':')
            .map_or(authority, |(host, _)| host),
    };
    let class = match host.parse::<std::net::IpAddr>() {
        Ok(ip) => unroutable(ip),
        Err(_) => {
            let name = host.to_ascii_lowercase();
            let name = name.trim_end_matches('.');
            if name == "localhost" || name.ends_with(".localhost") {
                Some("a loopback name")
            } else if name.ends_with(".local") {
                Some("a name only a LAN resolves (mDNS .local)")
            } else if name.ends_with(".ts.net") {
                Some("a name only a tailnet resolves (.ts.net)")
            } else {
                None
            }
        }
    }?;
    Some(format!(
        "{host} is {class}: a hosting provider's network does not reach it"
    ))
}

/// The class of an address no hosting provider's network routes to, or `None` for one it
/// may.
fn unroutable(ip: std::net::IpAddr) -> Option<&'static str> {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            if v4.is_loopback() {
                Some("a loopback address")
            } else if v4.is_unspecified() {
                Some("the unspecified address")
            } else if v4.is_private() {
                Some("a private address (RFC 1918)")
            } else if v4.is_link_local() {
                Some("a link-local address (169.254.0.0/16)")
            } else if a == 100 && (64..128).contains(&b) {
                Some("a tailnet or carrier-grade NAT address (100.64.0.0/10)")
            } else {
                None
            }
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return unroutable(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            if v6.is_loopback() {
                Some("a loopback address")
            } else if v6.is_unspecified() {
                Some("the unspecified address")
            } else if first & 0xfe00 == 0xfc00 {
                Some("a unique-local address (fc00::/7)")
            } else if first & 0xffc0 == 0xfe80 {
                Some("a link-local address (fe80::/10)")
            } else {
                None
            }
        }
    }
}

struct Active {
    beacon: Arc<Beacon>,
    tx: super::provider::ObservationSender,
    stop: Arc<AtomicBool>,
    providers: Vec<Box<dyn MeshProvider>>,
    trust: TrustConfig,
    started_at: String,
    role: RoleChoice,
    skipped: Vec<Skipped>,
}

/// What opens a runtime the trust list closed, once the declaration in force trusts its key
/// (I4571): the activation the server ran at start, run again over the generation of the
/// repository that is current now. The server that activated the runtime registers it;
/// nothing else can, because only the server knows what to activate with (its address, its
/// hosting, its version).
pub type Reopen = Arc<dyn Fn(&Arc<crate::capability::Context>) + Send + Sync>;

/// The runtime: the registry (always there, so a surface can answer before activation)
/// and the active machinery once a declaration switched it on.
pub struct MeshRuntime {
    registry: Arc<MeshRegistry>,
    refusals: Arc<RefusalCounters>,
    state: Mutex<Option<Active>>,
    /// Why the mesh is not active, when it is not.
    reason: Mutex<String>,
    /// The cooperation runtime, once a server attached one.
    cooperation: Mutex<Option<Arc<Cooperation>>>,
    /// Why cooperation is not running, when the mesh is but cooperation is not.
    cooperation_reason: Mutex<Option<String>>,
    /// Whether a shared server decided anything about this runtime: activated it, or
    /// declined with a reason. A runtime nobody decided on is the command line's, and its
    /// inactivity is an absence the doctor may not report as a verdict (ADR 0059).
    decided: AtomicBool,
    /// How to open this runtime when the trust list closed it, once the declaration trusts
    /// its key ([`Reopen`]); set by the server that activated it, cleared by
    /// [`MeshRuntime::stop`].
    reopen: Mutex<Option<Reopen>>,
}

impl Default for MeshRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl MeshRuntime {
    /// An inactive runtime: an empty registry and the reason "nothing activated it".
    pub fn new() -> Self {
        MeshRuntime {
            registry: Arc::new(MeshRegistry::new()),
            refusals: Arc::new(RefusalCounters::default()),
            state: Mutex::new(None),
            reason: Mutex::new(
                "not active: no shared server activated the mesh in this process".into(),
            ),
            cooperation: Mutex::new(None),
            cooperation_reason: Mutex::new(None),
            decided: AtomicBool::new(false),
            reopen: Mutex::new(None),
        }
    }

    /// The key this runtime is closed to, when the trust list closed it ([`closed_to`]):
    /// what a reload holds against the declaration in force (I4571). `None` while the mesh
    /// is active, and for every other reason it is not.
    ///
    /// ```
    /// use majordomus_cli::mesh::config::MeshConfig;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// let unlisted: MeshConfig = serde_json::from_value(serde_json::json!({
    ///     "schema": "mesh/v1", "kind": "mesh", "id": "m", "enabled": true })).unwrap();
    /// let identity = NodeIdentity::ephemeral().unwrap();
    /// let key = identity.public.public_key.clone();
    /// let mesh = MeshRuntime::new();
    /// assert_eq!(mesh.closed_key(), None, "nothing decided yet");
    /// mesh.activate(&unlisted, identity, vec![], vec![], "doc").unwrap();
    /// assert_eq!(mesh.closed_key(), Some(key));
    /// ```
    pub fn closed_key(&self) -> Option<String> {
        if self.state.lock().expect("mesh state").is_some() {
            return None;
        }
        let reason = self.reason.lock().expect("mesh reason");
        closed_key(&reason).map(str::to_string)
    }

    /// Register what opens this runtime once the declaration in force trusts the key it is
    /// closed to ([`Reopen`]). The server calls it whenever it activates the mesh, so that a
    /// runtime closed at start and one closed later by a withdrawn key open alike; a later
    /// registration replaces an earlier one.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::capability::Context;
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// let mesh = MeshRuntime::new();
    /// mesh.reopen_with(Arc::new(|_: &Arc<Context>| {}));
    /// assert!(mesh.reopens(), "registered");
    /// mesh.stop();
    /// assert!(!mesh.reopens(), "a stopped runtime is never opened again");
    /// ```
    pub fn reopen_with(&self, reopen: Reopen) {
        *self.reopen.lock().expect("mesh reopen") = Some(reopen);
    }

    /// Whether a server registered how to open this runtime again ([`Reopen`]) and has not
    /// stopped it: only such a runtime is closed and opened by the trust list while it runs.
    ///
    /// ```
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// // the command line's runtime, which no server activated, is never moved by trust
    /// assert!(!MeshRuntime::new().reopens());
    /// ```
    pub fn reopens(&self) -> bool {
        self.reopen.lock().expect("mesh reopen").is_some()
    }

    /// Close an active runtime because the declaration in force no longer trusts its own
    /// key, with `why` ([`closed_to`]'s reason) as its reason: its providers stop, its
    /// cooperation stops and ends its links, and what [`MeshRuntime::reopen_with`]
    /// registered stays, so that listing the key again opens it (I4571). `false` when it
    /// was not active.
    ///
    /// ```
    /// use majordomus_cli::mesh::config::MeshConfig;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::manager::{closed_to, MeshRuntime};
    ///
    /// let identity = NodeIdentity::ephemeral().unwrap();
    /// let key = identity.public.public_key.clone();
    /// let listed: MeshConfig = serde_json::from_value(serde_json::json!({
    ///     "schema": "mesh/v1", "kind": "mesh", "id": "m", "enabled": true,
    ///     "multicast": { "enabled": false }, "tailscale": { "enabled": false },
    ///     "trust": { "allow": [key.clone()] } })).unwrap();
    /// let mesh = MeshRuntime::new();
    /// mesh.activate(&listed, identity, vec![], vec![], "doc").unwrap();
    /// let mut withdrawn = listed.clone();
    /// withdrawn.trust.allow.clear();
    /// assert!(mesh.close(&closed_to(&withdrawn, &key).unwrap()));
    /// assert!(!mesh.status().active);
    /// assert_eq!(mesh.closed_key(), Some(key));
    /// assert!(!mesh.close("again"), "closed already");
    /// ```
    pub fn close(&self, why: &str) -> bool {
        // the state's lock is let go before cooperation's is taken: `stop` takes them in the
        // other order, and two holders of both would wait on each other
        let Some(active) = self.state.lock().expect("mesh state").take() else {
            return false;
        };
        active.stop.store(true, Ordering::SeqCst);
        if let Some(cooperation) = self.cooperation.lock().expect("mesh cooperation").as_ref() {
            cooperation.stop();
        }
        *self.reason.lock().expect("mesh reason") = why.to_string();
        *self
            .cooperation_reason
            .lock()
            .expect("mesh cooperation reason") = Some(why.to_string());
        true
    }

    /// What [`MeshRuntime::reopen_with`] registered, while this runtime is closed by the
    /// trust list and has not been stopped.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// let mesh = MeshRuntime::new();
    /// mesh.reopen_with(Arc::new(|_: &Arc<majordomus_cli::capability::Context>| {}));
    /// assert!(mesh.reopener().is_none(), "not closed by the trust list: nothing to reopen");
    /// ```
    pub fn reopener(&self) -> Option<Reopen> {
        self.closed_key()?;
        self.reopen.lock().expect("mesh reopen").clone()
    }

    /// Whether a shared server activated or declined this runtime. `false` in every process
    /// that is not a server — the command line, a test — where nothing activates the mesh
    /// and [`MeshRuntime::status`] reports an absence, not a decision.
    ///
    /// The distinction is what lets `mesh doctor` judge the server: an enabled declaration
    /// and an inactive mesh is a failure when a server decided it and nothing at all when
    /// nobody did.
    ///
    /// ```
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// let mesh = MeshRuntime::new();
    /// assert!(!mesh.decided(), "nothing has decided the command line's runtime");
    /// assert!(!mesh.status().active);
    ///
    /// // a server that could not activate the mesh says why, and that is a decision
    /// mesh.decline("the node identity did not load");
    /// assert!(mesh.decided());
    /// assert!(mesh.status().reason.unwrap().contains("did not load"));
    /// ```
    pub fn decided(&self) -> bool {
        self.decided.load(Ordering::SeqCst)
    }

    /// Attach the cooperation runtime a server built for this mesh. The runtime is
    /// already started; a second attachment replaces nothing.
    ///
    /// Discovery and cooperation are built separately — one finds runtimes, the other
    /// links to them — and this is where the surfaces find both behind one handle. The
    /// first attachment wins, so a second server in one process cannot quietly take over
    /// the journal the first one is already writing to.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
    /// # use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::HttpTransport;
    /// # use majordomus_cli::mesh::registry::MeshRegistry;
    /// # use majordomus_cli::mesh::repository::of_root_commits;
    /// # let built = |slot: &str| Cooperation::new(CooperationSetup {
    /// #     identity: Arc::new(NodeIdentity::ephemeral().unwrap()), runtime: slot.into(),
    /// #     repository: of_root_commits(&["root".into()]), endpoints: vec!["127.0.0.1:9".into()],
    /// #     version: "doc".into(), config: CooperationConfig::default(), trust: TrustConfig::default(),
    /// #     journal_path: None, registry: Arc::new(MeshRegistry::new()),
    /// #     transport: Arc::new(HttpTransport), board: None, checkout: CheckoutFacts::default(),
    /// # }).unwrap();
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// let mesh = MeshRuntime::new();
    /// let first = built("0000000000000001");
    /// mesh.attach_cooperation(Arc::clone(&first));
    /// mesh.attach_cooperation(built("0000000000000002"));
    ///
    /// let attached = mesh.cooperation().expect("a cooperation runtime");
    /// assert_eq!(attached.runtime_key(), first.runtime_key(), "the first one keeps the slot");
    /// ```
    pub fn attach_cooperation(&self, cooperation: Arc<Cooperation>) {
        let mut slot = self.cooperation.lock().expect("mesh cooperation");
        // a stopped one holds the slot for nobody: a runtime closed by the trust list and
        // opened again attaches the cooperation it starts then (I4571)
        if slot.as_ref().is_none_or(|held| held.stopped()) {
            *slot = Some(cooperation);
        }
    }

    /// Record why cooperation is not running while the mesh is.
    ///
    /// A mesh that discovers runtimes and links to none is the confusing case: everything
    /// looks switched on and nothing is shared. The server that decided not to start
    /// cooperation says so here, so the answer reaches whoever asks rather than living in
    /// the log of a process they cannot see.
    ///
    /// ```
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// let mesh = MeshRuntime::new();
    /// mesh.decline_cooperation("no endpoint to be dialed at");
    ///
    /// let status = mesh.cooperation_status();
    /// assert!(!status.active);
    /// assert_eq!(status.reason.as_deref(), Some("no endpoint to be dialed at"));
    /// ```
    pub fn decline_cooperation(&self, reason: &str) {
        *self
            .cooperation_reason
            .lock()
            .expect("mesh cooperation reason") = Some(reason.into());
    }

    /// The cooperation runtime, while one is still running. A stopped runtime is not
    /// handed out: a caller that got it would write to a journal nobody is replicating and
    /// believe it had told the mesh something. `None` here means the same to every caller
    /// — do this locally, or say it cannot be done — however cooperation came to be absent.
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
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// let mesh = MeshRuntime::new();
    /// assert!(mesh.cooperation().is_none(), "nothing has attached one");
    ///
    /// mesh.attach_cooperation(Arc::clone(&cooperation));
    /// assert!(mesh.cooperation().is_some());
    ///
    /// cooperation.stop();
    /// assert!(mesh.cooperation().is_none(), "a stopped runtime is not handed out");
    /// ```
    pub fn cooperation(&self) -> Option<Arc<Cooperation>> {
        self.cooperation
            .lock()
            .expect("mesh cooperation")
            .as_ref()
            .filter(|c| !c.stopped())
            .cloned()
    }

    /// Cooperation's status, or why there is none: the mesh's own reason when the mesh is
    /// off, cooperation's reason when only cooperation is.
    ///
    /// The two reasons are kept apart because they call for different acts. A mesh that was
    /// never switched on is a declaration to write; cooperation declined under a running
    /// mesh is something about this server — no endpoint, no trusted key — and the more
    /// specific reason is the one worth telling a person, so it wins when both exist.
    ///
    /// ```
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// let mesh = MeshRuntime::new();
    /// let untouched = mesh.cooperation_status();
    /// assert!(untouched.reason.unwrap().contains("no shared server"), "the mesh's reason");
    ///
    /// mesh.decline_cooperation("the declaration enables the mesh but not cooperation");
    /// let declined = mesh.cooperation_status();
    /// assert!(declined.reason.unwrap().contains("not cooperation"), "the nearer reason wins");
    /// assert!(declined.peers.is_empty(), "and the shape is the one a live runtime answers");
    /// ```
    pub fn cooperation_status(&self) -> CooperationStatus {
        if let Some(c) = self.cooperation() {
            return c.status();
        }
        let reason = self
            .cooperation_reason
            .lock()
            .expect("mesh cooperation reason")
            .clone()
            .unwrap_or_else(|| self.reason.lock().expect("mesh reason").clone());
        CooperationStatus::inactive(&reason)
    }

    /// The registry behind this runtime, for surfaces that project it directly.
    pub fn registry(&self) -> &Arc<MeshRegistry> {
        &self.registry
    }

    /// Record why the mesh is not running, without activating anything: a disabled or
    /// malformed declaration is an answer `mesh.status` must be able to give.
    pub fn decline(&self, reason: &str) {
        let state = self.state.lock().expect("mesh state");
        if state.is_none() {
            *self.reason.lock().expect("mesh reason") = format!("not active: {reason}");
        }
        self.decided.store(true, Ordering::SeqCst);
    }

    /// Activate the mesh from a declaration. Idempotent: a second activation of an
    /// active runtime is a no-op. A disabled declaration records the reason and starts
    /// nothing. Never blocks: every socket lives on its own thread.
    pub fn activate(
        &self,
        config: &MeshConfig,
        identity: NodeIdentity,
        endpoints: Vec<String>,
        repos: Vec<String>,
        version: &str,
    ) -> Result<(), MeshError> {
        self.activate_as(config, Arc::new(identity), "", endpoints, repos, version)
    }

    /// [`MeshRuntime::activate`] for one runtime slot of the node: what a shared server
    /// does, naming its checkout's runtime so that two servers of one machine announce,
    /// hear and link to each other as the two runtimes they are.
    ///
    /// Without the slot, two worktrees of one repository on one machine would announce
    /// under one identity and each would take the other's announcements for its own echo.
    /// The slot is what makes them two peers that cooperate, which is the ordinary case on
    /// a developer's machine and not an exotic one.
    ///
    /// ```
    /// use std::sync::Arc;
    ///
    /// use majordomus_cli::mesh::config::MeshConfig;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// // a declaration with every discovery mechanism off: nothing opens a socket
    /// let config: MeshConfig = serde_json::from_value(serde_json::json!({
    ///     "schema": "mesh/v1", "kind": "mesh", "id": "majordomus", "enabled": true,
    ///     "multicast": { "enabled": false },
    /// })).unwrap();
    ///
    /// let mesh = MeshRuntime::new();
    /// let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// // a machine whose key the declaration does not list stays closed (see `closed_to`)
    /// let mut config = config;
    /// config.trust.allow = vec![identity.public.public_key.clone()];
    /// mesh.activate_as(&config, Arc::clone(&identity), "0000000000000001",
    ///     vec!["127.0.0.1:8742".into()], vec!["root".into()], "doc").unwrap();
    ///
    /// let status = mesh.status();
    /// assert!(status.active);
    /// assert_eq!(status.identity.unwrap().node_id, identity.public.node_id);
    ///
    /// // idempotent: the second server of this process does not restart the first's mesh
    /// mesh.activate_as(&config, Arc::clone(&identity), "0000000000000002",
    ///     vec!["127.0.0.1:8743".into()], vec!["root".into()], "doc").unwrap();
    /// assert_eq!(mesh.status().started_at, status.started_at);
    /// ```
    pub fn activate_as(
        &self,
        config: &MeshConfig,
        identity: Arc<NodeIdentity>,
        runtime: &str,
        endpoints: Vec<String>,
        repos: Vec<String>,
        version: &str,
    ) -> Result<(), MeshError> {
        self.activate_in_role(
            config,
            identity,
            runtime,
            endpoints,
            repos,
            version,
            &RoleChoice::default(),
        )
    }

    /// [`MeshRuntime::activate_as`] in the role `role` names: a node starts every provider
    /// the declaration asks for, a hosted hub only the ones [`ProviderPlan::of`] leaves it,
    /// and `mesh.status` names the role and every skipped provider with its reason (I4931).
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::config::MeshConfig;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::manager::{MeshRole, MeshRuntime, RoleChoice};
    ///
    /// let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// // multicast and a LAN rendezvous, asked for: a hub starts neither and says why
    /// let config: MeshConfig = serde_json::from_value(serde_json::json!({
    ///     "schema": "mesh/v1", "kind": "mesh", "id": "m", "enabled": true,
    ///     "tailscale": { "enabled": false },
    ///     "rendezvous": { "endpoints": ["http://192.168.0.1:8791"] },
    ///     "trust": { "allow": [identity.public.public_key.clone()] } })).unwrap();
    /// let mesh = MeshRuntime::new();
    /// let hub = RoleChoice::of_server(Some("gigalixir"), None);
    /// mesh.activate_in_role(&config, identity, "0000000000000001",
    ///     vec!["https://hub.example".into()], vec![], "doc", &hub).unwrap();
    /// let status = mesh.status();
    /// assert!(status.active && status.providers.is_empty());
    /// assert_eq!(status.role.unwrap().role, MeshRole::Hub);
    /// assert_eq!(status.skipped.len(), 4, "multicast, the rendezvous, board, build cache");
    /// mesh.stop();
    /// ```
    #[allow(clippy::too_many_arguments)]
    pub fn activate_in_role(
        &self,
        config: &MeshConfig,
        identity: Arc<NodeIdentity>,
        runtime: &str,
        endpoints: Vec<String>,
        repos: Vec<String>,
        version: &str,
        role: &RoleChoice,
    ) -> Result<(), MeshError> {
        self.decided.store(true, Ordering::SeqCst);
        let mut state = self.state.lock().expect("mesh state");
        if state.is_some() {
            return Ok(());
        }
        if !config.enabled {
            *self.reason.lock().expect("mesh reason") =
                "not active: the mesh declaration is disabled".into();
            return Ok(());
        }
        if let Some(why) = closed_to(config, &identity.public.public_key) {
            *self.reason.lock().expect("mesh reason") = why;
            return Ok(());
        }
        let beacon = Arc::new(
            Beacon::new(
                identity,
                endpoints,
                vec!["http".into(), "mcp".into(), "ws".into()],
                repos,
                version,
            )
            .with_runtime(runtime),
        );
        let (tx, rx) = super::provider::ObservationSender::counting(
            super::provider::OBSERVATION_QUEUE,
            Arc::clone(&self.refusals.overflow),
        );
        let stop = Arc::new(AtomicBool::new(false));
        let ctx = ProviderContext {
            tx: tx.clone(),
            stop: Arc::clone(&stop),
            beacon: Arc::clone(&beacon),
        };

        // The providers the declaration asks for, as far as the role starts them. Each
        // failure is that provider's status; the loop never stops on one.
        let ProviderPlan {
            mut providers,
            skipped,
        } = ProviderPlan::of(config, role.role, &beacon.endpoints());
        for provider in providers.iter_mut() {
            if let Err(e) = provider.start(&ctx) {
                tracing::warn!(provider = provider.id(), error = %e, "mesh provider did not start; the others run on");
            }
        }

        // The manager thread: the one verification path.
        {
            let registry = Arc::clone(&self.registry);
            let refusals = Arc::clone(&self.refusals);
            let stop = Arc::clone(&stop);
            let own = (
                beacon.identity().public.node_id.clone(),
                beacon.runtime().to_string(),
            );
            let trust = config.trust.clone();
            let _ = std::thread::Builder::new()
                .name("majordomus-mesh".into())
                .spawn(move || {
                    while !stop.load(Ordering::SeqCst) {
                        let observation = match rx.recv_timeout(RECV_TIMEOUT) {
                            Ok(o) => o,
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                        };
                        ingest(&registry, &refusals, &trust, &own, &observation);
                    }
                });
        }

        *state = Some(Active {
            beacon,
            tx,
            stop,
            providers,
            trust: config.trust.clone(),
            started_at: crate::peers::rfc3339(std::time::SystemTime::now()),
            role: role.clone(),
            skipped,
        });
        Ok(())
    }

    /// Attach one more provider to an active mesh. This is the entire registration a
    /// new discovery mechanism needs: no surface, consumer or registry changes with it.
    pub fn attach(&self, mut provider: Box<dyn MeshProvider>) -> Result<(), MeshError> {
        let mut state = self.state.lock().expect("mesh state");
        let Some(active) = state.as_mut() else {
            return Err(MeshError::Provider("the mesh is not active".into()));
        };
        let ctx = ProviderContext {
            tx: active.tx.clone(),
            stop: Arc::clone(&active.stop),
            beacon: Arc::clone(&active.beacon),
        };
        let outcome = provider.start(&ctx);
        active.providers.push(provider);
        outcome
    }

    /// Tell the mesh to stop, without waiting for anything: every loop and handler reads the
    /// flag at once, and the draining that needs locks is left to [`stop`](Self::stop). A
    /// process that is shutting down calls this first, does the work that must not be
    /// delayed — closing its listeners, releasing its lease — and only then drains.
    ///
    /// ```
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// // a mesh that never activated has nothing to tell, and says so rather than failing:
    /// // a shutdown path must not care whether the thing it is stopping ever started
    /// let mesh = MeshRuntime::new();
    /// mesh.begin_stop();
    /// assert!(!mesh.status().active);
    /// ```
    pub fn begin_stop(&self) {
        if let Some(cooperation) = self.cooperation.lock().expect("mesh cooperation").as_ref() {
            cooperation.begin_stop();
        }
        if let Some(active) = self.state.lock().expect("mesh state").as_ref() {
            active.stop.store(true, Ordering::SeqCst);
        }
    }

    /// Stop the mesh. Every provider thread and the manager end at their next bounded
    /// wait; the registry keeps what it saw for whoever still asks.
    pub fn stop(&self) {
        // a stopped runtime is never reopened: the server that registered it is going away
        *self.reopen.lock().expect("mesh reopen") = None;
        if let Some(cooperation) = self.cooperation.lock().expect("mesh cooperation").as_ref() {
            cooperation.stop();
        }
        let mut state = self.state.lock().expect("mesh state");
        if let Some(active) = state.take() {
            active.stop.store(true, Ordering::SeqCst);
            *self.reason.lock().expect("mesh reason") = "not active: stopped".into();
        }
    }

    /// Advertise what `source` answers from now on, read again before every beacon (see
    /// [`Beacon::follow`]). Does nothing while the mesh is not active.
    ///
    /// ```
    /// use std::sync::Arc;
    ///
    /// use majordomus_cli::mesh::config::MeshConfig;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::manager::MeshRuntime;
    ///
    /// let mut config: MeshConfig = serde_json::from_value(serde_json::json!({
    ///     "schema": "mesh/v1", "kind": "mesh", "id": "majordomus", "enabled": true,
    ///     "multicast": { "enabled": false },
    /// })).unwrap();
    /// let mesh = MeshRuntime::new();
    /// let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// config.trust.allow = vec![identity.public.public_key.clone()];
    ///
    /// mesh.follow_endpoints(Arc::new(|| vec!["10.0.0.9:8791".to_string()]));
    /// assert!(mesh.status().advertised.is_empty(), "nothing to follow before activation");
    ///
    /// mesh.activate_as(&config, identity, "0000000000000001",
    ///     vec!["192.168.100.96:8791".into()], vec!["root".into()], "doc").unwrap();
    /// mesh.follow_endpoints(Arc::new(|| vec!["192.168.100.100:8791".to_string()]));
    /// assert_eq!(mesh.status().advertised, ["192.168.100.100:8791"]);
    /// ```
    pub fn follow_endpoints(&self, source: super::provider::EndpointSource) {
        if let Some(active) = self.state.lock().expect("mesh state").as_ref() {
            active.beacon.follow(source);
        }
    }

    /// The status, as every surface answers it.
    pub fn status(&self) -> MeshStatus {
        let state = self.state.lock().expect("mesh state");
        let mut status = match state.as_ref() {
            Some(active) => {
                let mut providers: Vec<ProviderStatus> =
                    active.providers.iter().map(|p| p.status()).collect();
                crate::order::canonical(&mut providers);
                MeshStatus {
                    active: true,
                    reason: None,
                    identity: Some(active.beacon.identity().public.clone()),
                    advertised: active.beacon.endpoints(),
                    trust_policy: Some(active.trust.policy.as_str().into()),
                    providers,
                    tallies: Tallies::default(),
                    refusals: Refusals::default(),
                    started_at: Some(active.started_at.clone()),
                    role: Some(active.role.clone()),
                    skipped: active.skipped.clone(),
                }
            }
            None => MeshStatus {
                active: false,
                reason: Some(self.reason.lock().expect("mesh reason").clone()),
                identity: None,
                advertised: Vec::new(),
                trust_policy: None,
                providers: Vec::new(),
                tallies: Tallies::default(),
                refusals: Refusals::default(),
                started_at: None,
                role: None,
                skipped: Vec::new(),
            },
        };
        status.tallies = self.registry.tallies();
        status.refusals = self.refusals.snapshot();
        status
    }

    /// Every observed node, in the registry's canonical node-id order.
    pub fn nodes(&self) -> Vec<NodeRecord> {
        self.registry.list()
    }

    /// Handle one rendezvous registration: verify the presented envelope exactly as a
    /// datagram, record it, and answer with this node's envelope and the candidates the
    /// registry holds. Registration grants nothing — the caller becomes a record, not a
    /// peer with rights.
    pub fn register(&self, envelope: &serde_json::Value, path: &str) -> RegisterAnswer {
        let state = self.state.lock().expect("mesh state");
        let Some(active) = state.as_ref() else {
            return RegisterAnswer {
                accepted: false,
                refusal: Some("the mesh is not active on this node".into()),
                candidates: Vec::new(),
            };
        };
        let own = (
            active.beacon.identity().public.node_id.clone(),
            active.beacon.runtime().to_string(),
        );
        let trust = active.trust.clone();
        let own_envelope = active.beacon.next_envelope();
        drop(state);

        let bytes = serde_json::to_vec(envelope).unwrap_or_default();
        let mut caller_trusted = false;
        let refusal = match ingest(
            &self.registry,
            &self.refusals,
            &trust,
            &own,
            &Observation {
                source: MeshSource::Rendezvous,
                path: path.into(),
                bytes,
            },
        ) {
            Ingest::Accepted { trusted } => {
                caller_trusted = trusted;
                None
            }
            Ingest::Own => Some("that is this node's own envelope".into()),
            Ingest::Replay => Some("replayed".into()),
            Ingest::Refused(r) => Some(r.to_string()),
        };
        // A refused caller is answered with the refusal alone: it learns nothing of this
        // node's peers. An admitted one learns this node; only a caller the trust policy
        // trusts also learns the trusted nodes of its own repositories (I2133). A stranger
        // with a valid signature is recorded and told who this hub is, never who trusts it
        // (ADR 0220 decision 5): a hub reachable from anywhere must not hand out the map.
        let mut candidates = Vec::with_capacity(MAX_CANDIDATES + 1);
        if refusal.is_none() {
            candidates.extend(serde_json::to_value(&own_envelope).ok());
        }
        if refusal.is_none() && caller_trusted {
            let repos: Vec<String> = envelope
                .get("repos")
                .and_then(|r| r.as_array())
                .map(|r| {
                    r.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            candidates.extend(self.registry.candidates_for(MAX_CANDIDATES, &repos));
        }
        let candidates = candidates
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect();
        RegisterAnswer {
            accepted: refusal.is_none(),
            refusal,
            candidates,
        }
    }
}

enum Ingest {
    /// Recorded; `trusted` is whether the trust policy trusts the sender's key.
    Accepted {
        trusted: bool,
    },
    Own,
    Replay,
    Refused(Refusal),
}

/// The one verification path: bounds, shape, version, staleness, signature, identity,
/// trust, registry — in that order, for every provider alike.
fn ingest(
    registry: &MeshRegistry,
    refusals: &RefusalCounters,
    trust: &TrustConfig,
    own: &(super::identity::NodeId, String),
    observation: &Observation,
) -> Ingest {
    let envelope = match protocol::parse(&observation.bytes) {
        Ok(e) => e,
        Err(refusal) => {
            refusals.count(&refusal);
            return Ingest::Refused(refusal);
        }
    };
    let Some(node_id) = envelope.adv.node_id() else {
        // Unreachable after a verified parse, but hostile input earns no unwrap.
        refusals.count(&Refusal::Signature);
        return Ingest::Refused(Refusal::Signature);
    };
    // Only this very runtime is "own": another server of the same machine carries the
    // same key under another runtime slot, and is a runtime to hear, not an echo.
    if node_id == own.0 && envelope.adv.rt == own.1 {
        refusals.self_heard.fetch_add(1, Ordering::Relaxed);
        return Ingest::Own;
    }
    let known_key = registry.known_key(&node_id);
    let previous = registry.trust_of(&node_id);
    let verdict = trust::evaluate(
        &trust.policy,
        &trust.allow,
        &envelope.adv.pk,
        known_key.as_deref(),
        previous.as_ref(),
    );
    let trusted = verdict.is_trusted();
    let raw = serde_json::to_value(&envelope).unwrap_or(serde_json::Value::Null);
    if registry.observe(
        &envelope.adv,
        node_id,
        verdict,
        observation.source,
        &observation.path,
        raw,
    ) {
        Ingest::Accepted { trusted }
    } else {
        Ingest::Replay
    }
}

/// Why the mesh stays closed on a machine the declaration does not name, or `None` when
/// it may open. Under `deny_unknown` and `allowlist` a machine joins only when its own
/// public key is in `trust.allow`: an unlisted machine — a contributor's clone of a public
/// repository, a new machine nobody enrolled — would otherwise announce itself on its
/// network and dial whatever endpoints the repository commits, trusted by nobody. It
/// opens no socket instead, and says which key to list. `tofu` trusts whoever answers
/// first, so it never closes on this ground.
///
/// ```
/// use majordomus_cli::mesh::config::MeshConfig;
/// use majordomus_cli::mesh::manager::closed_to;
///
/// let declared = |allow: &[&str], policy: &str| -> MeshConfig {
///     serde_json::from_value(serde_json::json!({
///         "schema": "mesh/v1", "kind": "mesh", "id": "m", "enabled": true,
///         "trust": { "policy": policy, "allow": allow },
///     })).unwrap()
/// };
/// let key = "ab".repeat(32);
/// assert!(closed_to(&declared(&[], "deny_unknown"), &key).unwrap().starts_with("closed: "));
/// assert!(closed_to(&declared(&["cd"], "allowlist"), &key).is_some());
/// assert_eq!(closed_to(&declared(&[&key], "deny_unknown"), &key), None, "listed: it opens");
/// assert_eq!(closed_to(&declared(&[], "tofu"), &key), None);
/// ```
pub fn closed_to(config: &MeshConfig, public_key: &str) -> Option<String> {
    if config.trust.policy == trust::TrustPolicy::Tofu
        || config.trust.allow.iter().any(|k| k == public_key)
    {
        return None;
    }
    Some(format!(
        "{CLOSED_TO_KEY}{public_key} is not in trust.allow of the {} declaration, so it neither announces nor dials; to join, list the key there (`majordomus mesh identity` prints it) and commit",
        config.id
    ))
}

/// How every reason [`closed_to`] gives begins, up to the key it names.
const CLOSED_TO_KEY: &str = "closed: this machine's key ";

/// The key a runtime was closed to, read back from the reason [`closed_to`] gave it, or
/// `None` when the reason is not that one. The reason is the only place a closed runtime
/// keeps the key it judged — its status carries no identity, because nothing opened — and
/// it is the key that matters: the one the server loaded, not the one a later reader
/// would. `mesh doctor` holds it against the declaration in force now, which may list it
/// although it did not when the server decided (I4572).
///
/// ```
/// use majordomus_cli::mesh::config::MeshConfig;
/// use majordomus_cli::mesh::manager::{closed_key, closed_to};
///
/// let config: MeshConfig = serde_json::from_value(serde_json::json!({
///     "schema": "mesh/v1", "kind": "mesh", "id": "m", "enabled": true })).unwrap();
/// let key = "ab".repeat(32);
/// let reason = closed_to(&config, &key).unwrap();
/// assert_eq!(closed_key(&reason), Some(key.as_str()));
/// assert_eq!(closed_key("the node identity did not load"), None);
/// ```
pub fn closed_key(reason: &str) -> Option<&str> {
    let rest = reason.strip_prefix(CLOSED_TO_KEY)?;
    // `split` always yields a first piece, so no `?` here: an early return that can never be
    // taken is a region no test can cover (coverage-differential)
    let key = rest.split(' ').next().unwrap_or(rest);
    (!key.is_empty()).then_some(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::config::{MeshConfig, MulticastConfig};
    use crate::mesh::identity::NodeIdentity;
    use crate::mesh::protocol::advertise;

    fn identity_in(dir: &tempfile::TempDir, name: &str) -> NodeIdentity {
        NodeIdentity::load_or_create(&dir.path().join(name)).unwrap()
    }

    /// [`quiet_config`] with `identity`'s key listed: an unlisted machine stays closed.
    fn listed(identity: &NodeIdentity) -> MeshConfig {
        let mut config = quiet_config();
        config.trust.allow = vec![identity.public.public_key.clone()];
        config
    }

    fn quiet_config() -> MeshConfig {
        // Enabled, but with every transport off: what unit tests want.
        MeshConfig {
            schema: "mesh/v1".into(),
            kind: "mesh-declaration".into(),
            id: "test".into(),
            enabled: true,
            multicast: MulticastConfig {
                enabled: false,
                ..MulticastConfig::default()
            },
            broadcast: Default::default(),
            rendezvous: Default::default(),
            tailscale: crate::mesh::config::TailscaleConfig {
                enabled: false,
                ..Default::default()
            },
            trust: Default::default(),
            cooperation: Default::default(),
            self_update: Default::default(),
        }
    }

    /// The synthetic provider of the zero-registration test: implemented here, in a
    /// test, through the public contract alone. It proves a new mechanism needs no
    /// change to the registry, the manager's verification, or any surface.
    struct SyntheticProvider {
        datagrams: Vec<Vec<u8>>,
    }

    impl MeshProvider for SyntheticProvider {
        fn id(&self) -> &'static str {
            "synthetic"
        }
        fn start(&mut self, ctx: &ProviderContext) -> Result<(), MeshError> {
            for bytes in self.datagrams.drain(..) {
                let _ = ctx.tx.send(Observation {
                    source: MeshSource::Synthetic,
                    path: "test".into(),
                    bytes,
                });
            }
            Ok(())
        }
        fn status(&self) -> ProviderStatus {
            ProviderStatus {
                id: "synthetic".into(),
                state: crate::mesh::provider::MeshProviderState::Running,
                detail: None,
                sent: 0,
                received: 0,
            }
        }
    }

    fn wait_for<F: Fn() -> bool>(what: &str, check: F) {
        for _ in 0..100 {
            if check() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("timed out waiting for {what}");
    }

    #[test]
    fn a_synthetic_provider_reaches_the_registry_with_zero_registration() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = MeshRuntime::new();
        runtime
            .activate(
                &listed(&identity_in(&dir, "self.json")),
                identity_in(&dir, "self.json"),
                vec![],
                vec![],
                "0.5.0",
            )
            .unwrap();
        let other = identity_in(&dir, "other.json");
        let envelope = advertise(
            &other,
            1,
            &["127.0.0.1:1".into()],
            &["http".into()],
            &[],
            "0.5.0",
        );
        let bytes = serde_json::to_vec(&envelope).unwrap();
        runtime
            .attach(Box::new(SyntheticProvider {
                datagrams: vec![bytes],
            }))
            .unwrap();
        wait_for("the observation to land", || runtime.nodes().len() == 1);
        let nodes = runtime.nodes();
        assert_eq!(nodes[0].node_id, other.public.node_id);
        assert!(
            !nodes[0].trust.is_trusted(),
            "deny_unknown observes, never trusts"
        );
        runtime.stop();
    }

    #[test]
    fn own_datagrams_are_skipped_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = MeshRuntime::new();
        let own = identity_in(&dir, "self.json");
        let own_envelope = advertise(&own, 1, &[], &[], &[], "0.5.0");
        runtime
            .activate(&listed(&own), own, vec![], vec![], "0.5.0")
            .unwrap();
        let bytes = serde_json::to_vec(&own_envelope).unwrap();
        runtime
            .attach(Box::new(SyntheticProvider {
                datagrams: vec![bytes],
            }))
            .unwrap();
        wait_for("the self-heard counter", || {
            runtime.status().refusals.self_heard == 1
        });
        assert!(runtime.nodes().is_empty());
        runtime.stop();
    }

    #[test]
    fn garbage_from_a_provider_is_counted_and_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = MeshRuntime::new();
        runtime
            .activate(
                &listed(&identity_in(&dir, "self.json")),
                identity_in(&dir, "self.json"),
                vec![],
                vec![],
                "0.5.0",
            )
            .unwrap();
        runtime
            .attach(Box::new(SyntheticProvider {
                datagrams: vec![b"garbage".to_vec(), vec![0xff; 2000]],
            }))
            .unwrap();
        wait_for("both refusals", || {
            let r = runtime.status().refusals;
            r.malformed == 1 && r.oversized == 1
        });
        assert!(runtime.nodes().is_empty());
        runtime.stop();
    }

    #[test]
    fn registration_records_and_answers_with_own_envelope() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = MeshRuntime::new();
        let own = identity_in(&dir, "self.json");
        let own_node = own.public.node_id.clone();
        runtime
            .activate(&listed(&own), own, vec![], vec![], "0.5.0")
            .unwrap();
        let caller = identity_in(&dir, "caller.json");
        let envelope = advertise(&caller, 1, &["127.0.0.1:2".into()], &[], &[], "0.5.0");
        let answer = runtime.register(&serde_json::to_value(&envelope).unwrap(), "test");
        assert!(answer.accepted, "{:?}", answer.refusal);
        assert_eq!(
            answer.candidates[0].adv.node_id(),
            Some(own_node),
            "the answering node's own envelope leads the candidates"
        );
        assert_eq!(runtime.nodes().len(), 1);
        runtime.stop();
    }

    #[test]
    fn a_stranger_learns_this_hub_and_never_who_trusts_it() {
        // ADR 0220 decision 5: a hub reachable from anywhere records a validly signed
        // stranger and tells it who the hub is; only a trusted caller learns the trusted
        // nodes of its repositories.
        let dir = tempfile::tempdir().unwrap();
        let runtime = MeshRuntime::new();
        let own = identity_in(&dir, "self.json");
        let own_node = own.public.node_id.clone();
        let friend = identity_in(&dir, "friend.json");
        let colleague = identity_in(&dir, "colleague.json");
        let stranger = identity_in(&dir, "stranger.json");
        let mut config = listed(&own);
        config.trust.allow.push(friend.public.public_key.clone());
        config.trust.allow.push(colleague.public.public_key.clone());
        runtime
            .activate(&config, own, vec![], vec![], "0.5.0")
            .unwrap();
        let repos = vec!["repo-1".to_string()];
        let friend_env = advertise(&friend, 1, &["127.0.0.1:3".into()], &[], &repos, "0.5.0");
        let first = runtime.register(&serde_json::to_value(&friend_env).unwrap(), "test");
        assert!(first.accepted, "{:?}", first.refusal);

        let stranger_env = advertise(&stranger, 1, &["127.0.0.1:4".into()], &[], &repos, "0.5.0");
        let told = runtime.register(&serde_json::to_value(&stranger_env).unwrap(), "test");
        assert!(
            told.accepted,
            "a valid stranger is recorded: {:?}",
            told.refusal
        );
        let nodes: Vec<_> = told.candidates.iter().map(|c| c.adv.node_id()).collect();
        assert_eq!(
            nodes,
            vec![Some(own_node.clone())],
            "a stranger learns the hub alone"
        );

        let colleague_env = advertise(&colleague, 1, &["127.0.0.1:5".into()], &[], &repos, "0.5.0");
        let shared = runtime.register(&serde_json::to_value(&colleague_env).unwrap(), "test");
        let nodes: Vec<_> = shared.candidates.iter().map(|c| c.adv.node_id()).collect();
        assert_eq!(nodes.first(), Some(&Some(own_node)));
        assert!(
            nodes.contains(&Some(friend.public.node_id.clone())),
            "a trusted caller learns the trusted nodes of its repositories: {nodes:?}"
        );
        assert!(!nodes.contains(&Some(stranger.public.node_id.clone())));
        runtime.stop();
    }

    #[test]
    fn registration_refuses_garbage_and_an_inactive_mesh_says_so() {
        let inactive = MeshRuntime::new();
        let answer = inactive.register(&serde_json::json!({"v": 1}), "test");
        assert!(!answer.accepted);
        let dir = tempfile::tempdir().unwrap();
        let runtime = MeshRuntime::new();
        runtime
            .activate(
                &listed(&identity_in(&dir, "self.json")),
                identity_in(&dir, "self.json"),
                vec![],
                vec![],
                "0.5.0",
            )
            .unwrap();
        let answer = runtime.register(&serde_json::json!({"v": 1}), "test");
        assert!(!answer.accepted);
        assert_eq!(answer.refusal.as_deref(), Some("malformed"));
        runtime.stop();
    }

    #[test]
    fn the_key_a_runtime_was_closed_to_reads_back_from_its_reason_and_nothing_else_does() {
        // what `mesh doctor` holds against the declaration in force (I4572)
        let config: MeshConfig = serde_json::from_value(serde_json::json!({
            "schema": "mesh/v1", "kind": "mesh", "id": "m", "enabled": true,
        }))
        .unwrap();
        let key = "ab".repeat(32);
        let reason = closed_to(&config, &key).expect("an unlisted key is closed to");
        assert_eq!(closed_key(&reason), Some(key.as_str()), "round trip");
        // the prefix with no key after it names no key
        assert_eq!(closed_key(CLOSED_TO_KEY), None);
        assert_eq!(
            closed_key(&format!("{CLOSED_TO_KEY} is not in trust.allow")),
            None
        );
        // a reason closed_to did not write names none either
        assert_eq!(
            closed_key("not active: the node identity did not load"),
            None
        );
        assert_eq!(closed_key("closed: something else entirely"), None);
    }

    #[test]
    fn closing_stops_the_cooperation_and_a_stopped_one_gives_up_its_attach_slot() {
        use crate::mesh::config::CooperationConfig;
        use crate::mesh::cooperation::{CheckoutFacts, CooperationSetup};
        let built = |slot: &str| {
            Cooperation::new(CooperationSetup {
                identity: Arc::new(NodeIdentity::ephemeral().unwrap()),
                runtime: slot.into(),
                repository: crate::mesh::repository::of_root_commits(&["root".into()]),
                endpoints: vec!["127.0.0.1:9".into()],
                version: "test".into(),
                config: CooperationConfig::default(),
                trust: TrustConfig::default(),
                journal_path: None,
                registry: Arc::new(MeshRegistry::new()),
                transport: Arc::new(crate::mesh::link::HttpTransport),
                board: None,
                checkout: CheckoutFacts::default(),
            })
            .unwrap()
        };
        let runtime = MeshRuntime::new();
        let dir = tempfile::tempdir().unwrap();
        let own = identity_in(&dir, "self.json");
        runtime
            .activate(&listed(&own), own, vec![], vec![], "0.5.0")
            .unwrap();
        let first = built("0000000000000001");
        runtime.attach_cooperation(Arc::clone(&first));
        // a running one keeps the slot
        runtime.attach_cooperation(built("0000000000000002"));
        assert_eq!(
            runtime.cooperation().unwrap().runtime_key(),
            first.runtime_key()
        );
        // closing stops it, and a second close finds nothing to close
        assert!(runtime.close("closed: withdrawn in the test"));
        assert!(first.stopped() && runtime.cooperation().is_none());
        assert!(!runtime.close("closed: again"));
        // the stopped one gives the slot to the cooperation of the next opening
        let next = built("0000000000000003");
        runtime.attach_cooperation(Arc::clone(&next));
        assert_eq!(
            runtime.cooperation().unwrap().runtime_key(),
            next.runtime_key()
        );
        next.stop();
    }

    #[test]
    fn an_unlisted_machine_keeps_the_mesh_closed_and_starts_no_provider() {
        let runtime = MeshRuntime::new();
        let dir = tempfile::tempdir().unwrap();
        let mut config = quiet_config();
        config.multicast.enabled = true;
        config.rendezvous.endpoints = vec!["http://127.0.0.1:9".into()];
        config.trust.allow = vec!["cd".repeat(32)];
        let own = identity_in(&dir, "self.json");
        let key = own.public.public_key.clone();
        runtime
            .activate(&config, own, vec![], vec![], "0.5.0")
            .unwrap();
        let status = runtime.status();
        assert!(
            !status.active,
            "an unlisted machine announces and dials nothing"
        );
        assert!(
            status.providers.is_empty(),
            "no provider started: {:?}",
            status.providers
        );
        let reason = status.reason.unwrap();
        assert!(
            reason.starts_with("closed: ") && reason.contains(&key),
            "{reason}"
        );
        assert!(runtime.decided(), "closed is a decision, not an absence");
        // listed, the same declaration opens
        let open = MeshRuntime::new();
        config.multicast.enabled = false;
        config.rendezvous.endpoints.clear();
        config.trust.allow.push(key);
        open.activate(
            &config,
            identity_in(&dir, "self.json"),
            vec![],
            vec![],
            "0.5.0",
        )
        .unwrap();
        assert!(open.status().active);
        open.stop();
    }

    #[test]
    fn a_disabled_declaration_activates_nothing_and_says_why() {
        let runtime = MeshRuntime::new();
        let dir = tempfile::tempdir().unwrap();
        let mut config = quiet_config();
        config.enabled = false;
        runtime
            .activate(
                &config,
                identity_in(&dir, "self.json"),
                vec![],
                vec![],
                "0.5.0",
            )
            .unwrap();
        let status = runtime.status();
        assert!(!status.active);
        assert!(status.reason.unwrap().contains("disabled"));
        assert!(
            runtime.decided(),
            "a server that read a disabled declaration decided: off"
        );
    }

    #[test]
    fn a_runtime_is_decided_by_an_activation_and_by_nothing_else_that_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = MeshRuntime::new();
        let _ = runtime.status();
        let _ = runtime.nodes();
        let _ = runtime.cooperation_status();
        assert!(!runtime.decided(), "reading a runtime decides nothing");
        runtime
            .activate(
                &listed(&identity_in(&dir, "a.json")),
                identity_in(&dir, "a.json"),
                vec![],
                vec![],
                "0.5.0",
            )
            .unwrap();
        assert!(runtime.decided());
        runtime.stop();
        assert!(runtime.decided(), "a stopped mesh was still decided on");
    }

    #[test]
    fn activation_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = MeshRuntime::new();
        let config = listed(&identity_in(&dir, "a.json"));
        runtime
            .activate(
                &config,
                identity_in(&dir, "a.json"),
                vec![],
                vec![],
                "0.5.0",
            )
            .unwrap();
        runtime
            .activate(
                &config,
                identity_in(&dir, "b.json"),
                vec![],
                vec![],
                "0.5.0",
            )
            .unwrap();
        let status = runtime.status();
        assert!(status.active);
        runtime.stop();
    }

    #[test]
    fn a_followed_source_moves_the_advertised_endpoints_of_an_active_mesh() {
        let dir = tempfile::tempdir().unwrap();
        let identity = Arc::new(identity_in(&dir, "self.json"));
        let runtime = MeshRuntime::new();
        runtime.follow_endpoints(Arc::new(|| vec!["10.0.0.9:8791".to_string()]));
        assert!(
            runtime.status().advertised.is_empty(),
            "nothing is followed before an activation"
        );
        runtime
            .activate_as(
                &listed(&identity),
                Arc::clone(&identity),
                "0000000000000001",
                vec!["192.168.100.96:8791".into()],
                vec![],
                "0.5.0",
            )
            .unwrap();
        assert_eq!(runtime.status().advertised, ["192.168.100.96:8791"]);
        runtime.follow_endpoints(Arc::new(|| vec!["192.168.100.100:8791".to_string()]));
        assert_eq!(runtime.status().advertised, ["192.168.100.100:8791"]);
        runtime.stop();
    }
}
