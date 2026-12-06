//! The provider contract: a discovery mechanism is a source of observations and nothing
//! more. A provider watches one transport (a multicast group, a broadcast port, a
//! rendezvous endpoint set), hands every datagram it hears to the manager as raw bytes,
//! and answers for its own health. It parses nothing, verifies nothing, trusts nothing
//! and holds no peers — the manager owns the one verification path and the one registry,
//! which is what makes adding a provider a registration rather than a rewrite.
//!
//! ```
//! use std::sync::Arc;
//! use majordomus_cli::mesh::identity::NodeIdentity;
//! use majordomus_cli::mesh::provider::Beacon;
//!
//! // The beacon signs this node's advertisements with one rising sequence, so every
//! // transmitting provider shares the replay window.
//! let identity = NodeIdentity::ephemeral().unwrap();
//! let beacon = Beacon::new(Arc::new(identity), vec!["127.0.0.1:8741".into()],
//!     vec!["http".into()], vec![], "docs");
//! let first = beacon.next_envelope();
//! let second = beacon.next_envelope();
//! assert!(second.adv.seq > first.adv.seq, "the sequence only rises");
//! ```

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::identity::NodeIdentity;
use super::protocol::{advertise_as, Envelope};
use super::registry::MeshSource;
use super::MeshError;

/// One raw observation: where it came from, and the bytes as heard. Parsing and
/// verification happen once, in the manager, for every provider alike.
pub struct Observation {
    /// The provider kind that heard it.
    pub source: MeshSource,
    /// The network path, as text: a sender address, a rendezvous URL.
    pub path: String,
    /// The datagram, unparsed and untrusted.
    pub bytes: Vec<u8>,
}

/// Where a beacon reads its endpoints again before it signs: a server bound to every
/// interface is reachable at whatever addresses those interfaces hold now.
pub type EndpointSource = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// What this node says about itself: the signer plus the advertised facts, with one
/// monotonically increasing sequence shared by every transmitting provider — a reader
/// deduplicates by (instance, seq) regardless of which transport delivered first.
pub struct Beacon {
    identity: Arc<NodeIdentity>,
    runtime: String,
    seq: AtomicU64,
    endpoints: Mutex<Vec<String>>,
    source: Mutex<Option<EndpointSource>>,
    caps: Mutex<Vec<String>>,
    repos: Vec<String>,
    version: String,
}

impl Beacon {
    /// A beacon over this node's identity and advertised facts, for the node's unnamed
    /// runtime; [`Beacon::with_runtime`] names one.
    pub fn new(
        identity: Arc<NodeIdentity>,
        endpoints: Vec<String>,
        caps: Vec<String>,
        repos: Vec<String>,
        version: &str,
    ) -> Self {
        Beacon {
            identity,
            runtime: String::new(),
            seq: AtomicU64::new(0),
            endpoints: Mutex::new(endpoints),
            source: Mutex::new(None),
            caps: Mutex::new(caps),
            repos,
            version: version.into(),
        }
    }

    /// The same beacon, announcing one runtime slot of the node (16 hex). A node may run a
    /// server per checkout, and a listener that only heard the node could not tell those
    /// apart or address one of them; naming the runtime is what makes an advertisement
    /// answerable by the particular server that sent it. It is a builder step rather than
    /// an argument to [`Beacon::new`] because a node with a single unnamed runtime is a
    /// complete configuration.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::provider::Beacon;
    ///
    /// let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// let bare = Beacon::new(identity.clone(), vec![], vec![], vec![], "docs");
    /// assert_eq!(bare.runtime(), "", "a node may run one unnamed runtime");
    ///
    /// let named = Beacon::new(identity, vec![], vec![], vec![], "docs").with_runtime("0123456789abcdef");
    /// assert_eq!(named.runtime(), "0123456789abcdef");
    /// assert_eq!(named.next_envelope().adv.rt, "0123456789abcdef");
    /// ```
    pub fn with_runtime(mut self, runtime: &str) -> Self {
        self.runtime = runtime.into();
        self
    }

    /// Read the endpoints from `source` before every envelope from now on, instead of
    /// keeping the ones the beacon was built with. A server bound to `0.0.0.0` advertised
    /// the interface addresses it had when it started; when DHCP moved the machine's
    /// address, it went on advertising one nobody answered at, and no other machine could
    /// dial it until it was restarted. An empty answer keeps the last endpoints, because a
    /// moment with no interface up is not a reason to advertise nothing.
    ///
    /// ```
    /// use std::sync::{Arc, Mutex};
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::provider::Beacon;
    ///
    /// let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// let beacon = Beacon::new(identity, vec!["10.0.0.1:1".into()], vec![], vec![], "docs");
    /// let now = Arc::new(Mutex::new(vec!["10.0.0.2:1".to_string()]));
    /// let read = Arc::clone(&now);
    /// beacon.follow(Arc::new(move || read.lock().unwrap().clone()));
    /// assert_eq!(beacon.next_envelope().adv.ep, ["10.0.0.2:1"]);
    /// *now.lock().unwrap() = vec![];
    /// assert_eq!(beacon.next_envelope().adv.ep, ["10.0.0.2:1"], "nothing up keeps the last");
    /// assert_eq!(beacon.endpoints(), ["10.0.0.2:1"]);
    /// ```
    pub fn follow(&self, source: EndpointSource) {
        *self.source.lock().expect("beacon source") = Some(source);
    }

    /// The next signed envelope, sequence advanced.
    pub fn next_envelope(&self) -> Envelope {
        let source = self.source.lock().expect("beacon source").clone();
        let mut endpoints = self.endpoints.lock().expect("beacon endpoints");
        if let Some(fresh) = source.map(|read| read()).filter(|e| !e.is_empty()) {
            *endpoints = fresh;
        }
        let seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let caps = self.caps.lock().expect("beacon caps").clone();
        advertise_as(
            &self.identity,
            &self.runtime,
            seq,
            &endpoints,
            &caps,
            &self.repos,
            &self.version,
        )
    }

    /// Advertise `cap` from the next envelope on, or stop advertising it: what a capability
    /// that comes and goes with the runtime's state is announced through — a relay that holds a
    /// mailbox for this runtime (I3189). Idempotent either way.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::provider::Beacon;
    ///
    /// let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// let beacon = Beacon::new(identity, vec![], vec!["http".into()], vec![], "docs");
    /// beacon.set_cap("relay", true);
    /// beacon.set_cap("relay", true);
    /// assert_eq!(beacon.next_envelope().adv.caps, ["http", "relay"]);
    /// beacon.set_cap("relay", false);
    /// assert_eq!(beacon.next_envelope().adv.caps, ["http"]);
    /// ```
    pub fn set_cap(&self, cap: &str, on: bool) {
        let mut caps = self.caps.lock().expect("beacon caps");
        caps.retain(|c| c != cap);
        if on {
            caps.push(cap.to_string());
        }
    }

    /// The public identity behind the beacon.
    pub fn identity(&self) -> &NodeIdentity {
        &self.identity
    }

    /// The runtime slot this beacon announces; empty for the unnamed runtime.
    pub fn runtime(&self) -> &str {
        &self.runtime
    }

    /// The `host:port` authorities the next advertisement this beacon signs will carry.
    /// One beacon signs for every transport, so every transport announces the same
    /// reachability and a listener never has to reconcile two accounts of where one node
    /// answers; [`Beacon::follow`] lets that one account move with the machine.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::provider::Beacon;
    ///
    /// let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// let beacon = Beacon::new(identity, vec!["10.0.0.1:1".into()], vec![], vec![], "docs");
    /// assert_eq!(beacon.endpoints(), ["10.0.0.1:1"]);
    /// beacon.follow(Arc::new(|| vec!["10.0.0.2:1".to_string()]));
    /// assert_eq!(beacon.endpoints(), ["10.0.0.2:1"], "what the next envelope carries");
    /// ```
    pub fn endpoints(&self) -> Vec<String> {
        let source = self.source.lock().expect("beacon source").clone();
        source
            .map(|read| read())
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| self.endpoints.lock().expect("beacon endpoints").clone())
    }
}

/// The provider's health, as every surface reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MeshProviderState {
    /// Threads up, socket bound (where the provider has one).
    Running,
    /// The provider could not start or died; `ProviderStatus::detail` says why. One
    /// provider failing never stops another — failure isolation is the contract.
    Failed,
    /// Stopped by the manager.
    Stopped,
}

/// One provider's status: state, why, and its counters.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ProviderStatus {
    /// The provider id: `udp_multicast`, `udp_broadcast`, `rendezvous`, `synthetic`.
    pub id: String,
    /// The state.
    pub state: MeshProviderState,
    /// Why, when `Failed`; what it watches, when `Running`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Advertisements transmitted.
    pub sent: u64,
    /// Datagrams heard and handed to the manager.
    pub received: u64,
}

/// A provider id is unique in a mesh, so it is both what a reader looks for and the
/// identity that makes the status list total.
impl crate::order::Ordered for ProviderStatus {
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        crate::order::OrderKey::plain(&self.id, &self.id)
    }
}

/// The counters a provider's threads share with its status.
#[derive(Default)]
pub struct Counters {
    /// Advertisements transmitted.
    pub sent: AtomicU64,
    /// Datagrams heard.
    pub received: AtomicU64,
}

/// How many observations wait for the manager at most. A flood beyond it is dropped at the
/// provider and counted, so a segment shouting datagrams costs this process a bounded queue
/// and one counter, never memory without end (I2133).
pub const OBSERVATION_QUEUE: usize = 1024;

/// The providers' half of the bounded queue to the manager: a send that would wait is a drop,
/// counted in the counter the manager reports as `overflow`.
///
/// ```
/// use majordomus_cli::mesh::provider::{Observation, ObservationSender};
/// use majordomus_cli::mesh::MeshSource;
/// let (tx, rx) = ObservationSender::bounded(1);
/// let seen = || Observation { source: MeshSource::UdpMulticast, path: "x".into(), bytes: vec![] };
/// assert!(tx.send(seen()));
/// assert!(!tx.send(seen()), "the queue is full: dropped");
/// assert_eq!(tx.dropped(), 1);
/// assert!(rx.try_recv().is_ok());
/// ```
#[derive(Clone)]
pub struct ObservationSender {
    tx: std::sync::mpsc::SyncSender<Observation>,
    dropped: Arc<AtomicU64>,
}

impl ObservationSender {
    /// A queue of `capacity`, with a counter of its own.
    ///
    /// ```
    /// use majordomus_cli::mesh::provider::{Observation, ObservationSender};
    /// use majordomus_cli::mesh::MeshSource;
    /// let (tx, rx) = ObservationSender::bounded(2);
    /// assert!(tx.send(Observation { source: MeshSource::UdpMulticast, path: "a".into(), bytes: vec![] }));
    /// assert!(rx.try_recv().is_ok());
    /// ```
    pub fn bounded(capacity: usize) -> (Self, std::sync::mpsc::Receiver<Observation>) {
        Self::counting(capacity, Arc::new(AtomicU64::new(0)))
    }

    /// A queue of `capacity` whose drops land in `dropped`.
    ///
    /// ```
    /// use majordomus_cli::mesh::provider::{Observation, ObservationSender};
    /// use majordomus_cli::mesh::MeshSource;
    /// use std::sync::{atomic::{AtomicU64, Ordering}, Arc};
    /// let counter = Arc::new(AtomicU64::new(0));
    /// let (tx, _rx) = ObservationSender::counting(0, Arc::clone(&counter));
    /// tx.send(Observation { source: MeshSource::UdpMulticast, path: "a".into(), bytes: vec![] });
    /// assert_eq!(counter.load(Ordering::Relaxed), 1, "a queue of none drops everything, counted");
    /// ```
    pub fn counting(
        capacity: usize,
        dropped: Arc<AtomicU64>,
    ) -> (Self, std::sync::mpsc::Receiver<Observation>) {
        let (tx, rx) = std::sync::mpsc::sync_channel(capacity);
        (ObservationSender { tx, dropped }, rx)
    }

    /// Hand one observation over without waiting; false when it was dropped or nobody reads.
    ///
    /// ```
    /// use majordomus_cli::mesh::provider::{Observation, ObservationSender};
    /// use majordomus_cli::mesh::MeshSource;
    /// let (tx, rx) = ObservationSender::bounded(1);
    /// drop(rx);
    /// assert!(!tx.send(Observation { source: MeshSource::UdpMulticast, path: "a".into(), bytes: vec![] }));
    /// assert_eq!(tx.dropped(), 0, "nobody reading is not a drop");
    /// ```
    pub fn send(&self, observation: Observation) -> bool {
        match self.tx.try_send(observation) {
            Ok(()) => true,
            Err(std::sync::mpsc::TrySendError::Full(_)) => {
                self.dropped
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                false
            }
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => false,
        }
    }

    /// Observations dropped because the queue was full.
    ///
    /// ```
    /// use majordomus_cli::mesh::provider::{Observation, ObservationSender};
    /// use majordomus_cli::mesh::MeshSource;
    /// let (tx, _rx) = ObservationSender::bounded(1);
    /// assert_eq!(tx.dropped(), 0);
    /// ```
    pub fn dropped(&self) -> u64 {
        self.dropped.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// What a provider gets to work with: the channel to the manager, the shared stop flag,
/// and the beacon it announces.
pub struct ProviderContext {
    /// Where observations go: a bounded queue whose overflow is counted.
    pub tx: ObservationSender,
    /// Set once by the manager; every provider thread ends at its next bounded wait.
    pub stop: Arc<AtomicBool>,
    /// What this node announces.
    pub beacon: Arc<Beacon>,
}

/// A discovery mechanism. Implementing this — and handing an instance to the manager —
/// is the whole registration: no consumer, surface or registry learns provider names.
pub trait MeshProvider: Send {
    /// The provider id, stable, snake_case: the word status listings and sighting
    /// provenance carry for this mechanism.
    fn id(&self) -> &'static str;
    /// Start the provider's threads. An `Err` marks this provider `Failed` and starts
    /// the others regardless.
    fn start(&mut self, ctx: &ProviderContext) -> Result<(), MeshError>;
    /// The current status: state, the reason or subject, and this provider's counters.
    fn status(&self) -> ProviderStatus;
}

/// A deterministic small jitter in `0..bound` milliseconds, from OS entropy; zero when
/// entropy is unavailable — jitter is a nicety, never a dependency.
pub fn jitter_ms(bound: u64) -> u64 {
    if bound == 0 {
        return 0;
    }
    let mut b = [0u8; 8];
    if getrandom::getrandom(&mut b).is_err() {
        return 0;
    }
    u64::from_le_bytes(b) % bound
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn the_beacon_signs_with_one_rising_sequence() {
        let identity = crate::mesh::identity::NodeIdentity::ephemeral().unwrap();
        let node = identity.public.node_id.clone();
        let beacon = Beacon::new(Arc::new(identity), vec![], vec![], vec![], "test");
        let a = beacon.next_envelope();
        let b = beacon.next_envelope();
        assert_eq!(a.adv.seq + 1, b.adv.seq);
        assert_eq!(a.adv.node_id(), Some(node));
    }

    #[test]
    fn a_full_queue_counts_its_drop_and_a_closed_one_does_not() {
        let observation = || Observation {
            source: MeshSource::UdpMulticast,
            path: "a".into(),
            bytes: vec![],
        };
        let (tx, rx) = ObservationSender::bounded(1);
        assert!(tx.send(observation()));
        assert!(!tx.send(observation()), "the queue holds one");
        assert_eq!(tx.dropped(), 1);
        drop(rx);
        assert!(!tx.send(observation()));
        assert_eq!(tx.dropped(), 1, "nobody reading is not a drop");
    }

    #[test]
    fn jitter_stays_under_its_bound_and_zero_is_zero() {
        assert_eq!(jitter_ms(0), 0);
        for _ in 0..32 {
            assert!(jitter_ms(50) < 50);
        }
    }

    #[test]
    fn a_followed_source_replaces_the_endpoints_and_an_empty_answer_keeps_the_last() {
        let identity = Arc::new(crate::mesh::identity::NodeIdentity::ephemeral().unwrap());
        let beacon = Beacon::new(identity, vec!["10.0.0.1:1".into()], vec![], vec![], "t");
        assert_eq!(
            beacon.endpoints(),
            ["10.0.0.1:1"],
            "no source: the declared ones"
        );
        let now = Arc::new(Mutex::new(vec!["10.0.0.2:1".to_string()]));
        let read = Arc::clone(&now);
        beacon.follow(Arc::new(move || read.lock().unwrap().clone()));
        assert_eq!(beacon.endpoints(), ["10.0.0.2:1"]);
        assert_eq!(beacon.next_envelope().adv.ep, ["10.0.0.2:1"]);
        *now.lock().unwrap() = vec![];
        assert_eq!(
            beacon.next_envelope().adv.ep,
            ["10.0.0.2:1"],
            "nothing up keeps the last"
        );
        assert_eq!(
            beacon.endpoints(),
            ["10.0.0.2:1"],
            "an empty source falls back to the last"
        );
    }
}
