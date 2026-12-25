//! A run followed from another computer, through the follower's own trusted node (I4884,
//! ADR 0244).
//!
//! The execution journal is a checkout's and is never replicated, and a browser on another
//! computer holds no credential this server could check (ADR 0126). So a person on another
//! computer follows a run through their own node: that node, a trusted runtime of the same
//! repository, reads the run from the runtime that holds it over the mesh's own authenticated
//! channel, keeps a mirror of it, and serves the mirror on its own loopback `/events`, its
//! own `executions.get` and `executions.events`, and its own run panel. The page on the second
//! computer reads its own node exactly as the page on the first reads the node that runs the
//! work, and both read the same events, in the same order, with the same sequences, ids and
//! timestamps.
//!
//! Two halves, one module:
//!
//! - **The origin** answers a [`RelayRequest`], posted to [`RELAY_PATH`] the way a sync round
//!   is posted to its route and signed by the requesting node's key under its own domain
//!   ([`Domain::RelayRequest`]). `Relays::accept` admits it only when every check of the
//!   handshake that applies to it holds — a well-formed card, the card's key's signature, a
//!   timestamp within the skew, addressed to this runtime, the same repository, a key the trust
//!   policy trusts — and a slot is free for the follower among the
//!   [`MAX_RELAYS_PER_EXECUTION`] one run admits. The first check that fails decides the
//!   refusal, by the link protocol's own typed codes, counted and listed with every other
//!   refused link message. The answer is a `RelayAnswer` signed by this runtime: the
//!   execution's snapshot and its events after the follower's cursor, read from the same
//!   store, through the same replay as the local `/events` (past the memory bound, from the
//!   journal, I4883). Nothing in a relay request starts, cancels or confirms anything: it is a
//!   read, and the only state it changes is its own slot.
//! - **The viewer** follows a run on another runtime when asked (`executions.follow`):
//!   `Relays::follow` resolves the runtime among the linked trusted peers, and a follower
//!   thread asks it round after round, from the last sequence the mirror holds, and applies
//!   what comes back to the `Mirror` only when the origin's signature verifies. A transport
//!   failure — the origin restarting — is retried, with the origin's address read again from
//!   the peer table every round, so a restarted origin is found where it now answers and the
//!   run resumes from the cursor through I4883's replay.
//!
//! Credentials never travel: the events and the snapshot are what the origin's store holds,
//! already scrubbed (`execution::redact`), and a node's key signs messages and never leaves it.
//!
//! What a viewer reads back about a run it follows, and the bound one run's relays are held to:
//!
//! ```
//! use majordomus_cli::mesh::relay::{FollowStanding, Following, MAX_RELAYS_PER_EXECUTION};
//! let standing: FollowStanding =
//!     serde_json::from_value(serde_json::json!({ "following": "ended" })).unwrap();
//! assert!(!standing.following.live(), "an ended run is not asked again");
//! assert!(MAX_RELAYS_PER_EXECUTION > 1, "a run admits more than one viewer");
//! ```

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::execution::{
    Delivery, DroppedRange, EventPage, EventPayload, Execution, ExecutionEvent, ExecutionId,
    ExecutionStore, Filter,
};

use super::cooperation::Cooperation;
use super::identity::node_id_of_key;
use super::link::{
    fresh_token, sign, verify_signed, Domain, LinkReply, RefusalCode, RuntimeCard, Signed,
    MAX_LINK_SKEW_SECONDS, RELAY_PATH, SYNC_EVENT_BUDGET,
};
use super::manager::MeshRuntime;

/// How many relays may follow one run here at once. A further one is refused `capacity`,
/// naming the bound: one run's events fan out to the local page and to every relay from the
/// same store, and the number of readers is bounded rather than grown with whoever asks.
pub const MAX_RELAYS_PER_EXECUTION: usize = 8;

/// How long a relay keeps its slot without asking again: about ten of its rounds.
pub const RELAY_LEASE: Duration = Duration::from_secs(30);

/// The longest an origin holds a relay request open waiting for the run's next event. Under
/// the link client's five-second silence bound (`link::REQUEST_TIMEOUT`), so a quiet run is a
/// short answer and never a transport failure.
pub const RELAY_WAIT: Duration = Duration::from_secs(3);

/// How many events one relay answer carries at most; the rest follow in the next round.
pub const RELAY_PAGE: usize = 200;

/// The bytes of events one relay answer carries at most, the sync round's own budget, so the
/// answer stays under the link message bound however long the run's lines are.
pub const RELAY_EVENT_BUDGET: usize = SYNC_EVENT_BUDGET;

/// The bytes a snapshot's input or output may take in a relay answer before it is withheld,
/// named and sized, rather than carried.
pub const RELAY_VALUE_BUDGET: usize = 64 * 1024;

/// How many runs one node follows on others at once.
pub const MAX_FOLLOWED: usize = 32;

/// How many events of one followed run the mirror keeps: the store's own default bound.
pub const MIRROR_EVENTS: usize = 2_000;

/// How many events a reader of the mirror may be behind before it is told to resynchronise.
const MIRROR_QUEUE: usize = 512;

/// How many rounds in a row the origin may answer that it holds no such run before the
/// follower stops asking.
const UNKNOWN_ROUNDS: u32 = 3;

/// The shortest and the longest pause between two failed rounds.
const RETRY_FLOOR: Duration = Duration::from_millis(250);
const RETRY_CEILING: Duration = Duration::from_secs(2);

/// A trusted node's read of one execution of the runtime it asks, signed by that node under
/// [`Domain::RelayRequest`].
///
/// ```
/// use majordomus_cli::mesh::relay::RelayRequest;
/// let wire = serde_json::json!({
///     "card": { "pk": "00", "runtime": "00", "instance": "00", "repo": "r" },
///     "to": "n-r", "execution": "x", "ts": 1, "nonce": "0",
/// });
/// let read: RelayRequest = serde_json::from_value(wire).unwrap();
/// assert_eq!((read.after, read.wait_ms), (0, 0), "from the first event, without waiting");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RelayRequest {
    /// The runtime that asks: its key signs this request.
    pub card: RuntimeCard,
    /// The runtime asked, `<node>-<runtime>`: a request captured on its way to another runtime
    /// of the repository is refused `misaddressed` here.
    pub to: String,
    /// The execution followed.
    pub execution: String,
    /// The last sequence the follower holds: the answer carries what comes after it.
    #[serde(default)]
    pub after: u64,
    /// How long the origin may wait for the next event when there is none yet, in
    /// milliseconds; bounded by [`RELAY_WAIT`].
    #[serde(default)]
    pub wait_ms: u64,
    /// Seconds since the epoch at signing: outside the skew, the request is `stale`.
    pub ts: u64,
    /// Echoed in the answer, so an answer is matched to the request it answers.
    pub nonce: String,
}

/// The runtime a relayed execution runs on: what a viewer's links name as the node serving it.
///
/// ```
/// use majordomus_cli::mesh::relay::RelayOrigin;
/// let origin = RelayOrigin { runtime: "n-r".into(), node: "n".into(), name: "a".into() };
/// assert_eq!(serde_json::to_value(&origin).unwrap()["runtime"], "n-r");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RelayOrigin {
    /// `<node>-<runtime>`: the runtime's durable identity on the mesh.
    pub runtime: String,
    /// The node: the digest of its key.
    pub node: String,
    /// The node's display name.
    #[serde(default)]
    pub name: String,
}

impl RelayOrigin {
    /// The origin a card names: its runtime key, the node its key digests to, and its display
    /// name. A card whose key does not parse names an empty runtime and node rather than failing,
    /// so a viewer's link still says which name it came from.
    pub(crate) fn of(card: &RuntimeCard) -> Self {
        RelayOrigin {
            runtime: card.runtime_key().unwrap_or_default(),
            node: node_id_of_key(&card.pk)
                .map(|n| n.as_str().to_string())
                .unwrap_or_default(),
            name: card.name.clone(),
        }
    }
}

/// The origin's answer to a [`RelayRequest`], signed by the origin under
/// [`Domain::RelayAnswer`]: the execution as it stands and its events after the cursor.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct RelayAnswer {
    /// The execution.
    pub execution: String,
    /// The runtime that answers: the one that holds the execution.
    pub origin: RelayOrigin,
    /// The request's nonce, echoed.
    pub nonce: String,
    /// Seconds since the epoch at signing.
    pub ts: u64,
    /// The execution as it stands; absent when the origin holds no such execution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<Execution>,
    /// The events after the cursor, oldest first, exactly as the origin's store holds them.
    #[serde(default)]
    pub events: Vec<ExecutionEvent>,
    /// The sequence of the last event here, or the cursor when there is none.
    #[serde(default)]
    pub last_sequence: u64,
    /// Whether more events follow this answer right now.
    #[serde(default)]
    pub more: bool,
    /// Whether events before this answer had already been dropped by the origin's bound.
    #[serde(default)]
    pub truncated: bool,
    /// Which events, by sequence, the origin's bound dropped before this answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dropped: Option<DroppedRange>,
    /// How many relays follow this run at the origin, this one included.
    #[serde(default)]
    pub relays: usize,
}

/// Where a followed run stands, as the follower says it.
///
/// ```
/// use majordomus_cli::mesh::relay::Following;
/// assert_eq!(serde_json::to_value(Following::Retrying).unwrap(), "retrying");
/// assert!(Following::Following.live() && Following::Retrying.live());
/// assert!(!Following::Ended.live() && !Following::Refused.live());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Following {
    /// The last round was answered and applied.
    Following,
    /// The last round failed and the next is coming: the origin restarting, unlinked for now,
    /// or a bound full there.
    Retrying,
    /// The run reached its end at the origin and the mirror holds it all.
    Ended,
    /// The origin refused the follower, or answered what it could not believe; nothing more is
    /// asked.
    Refused,
}

impl Following {
    /// Whether the follower is still asking the origin: following, or retrying after a failed
    /// round. An ended or refused follower asks nothing more, and a second request to follow the
    /// same run may start a new one in its place.
    ///
    /// ```
    /// use majordomus_cli::mesh::relay::Following;
    /// let live: Vec<bool> = [Following::Following, Following::Retrying, Following::Ended]
    ///     .into_iter()
    ///     .map(Following::live)
    ///     .collect();
    /// assert_eq!(live, [true, true, false]);
    /// ```
    pub fn live(self) -> bool {
        matches!(self, Following::Following | Following::Retrying)
    }
}

/// What a follower says about the run it follows: where it stands, and why when it is not
/// simply following.
///
/// ```
/// use majordomus_cli::mesh::relay::{FollowStanding, Following};
/// let wire = serde_json::json!({ "following": "retrying", "detail": "origin restarting" });
/// let standing: FollowStanding = serde_json::from_value(wire).unwrap();
/// assert_eq!(standing.following, Following::Retrying);
/// let quiet = FollowStanding { following: Following::Following, detail: None };
/// assert!(serde_json::to_value(&quiet).unwrap().get("detail").is_none(), "no detail, no key");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FollowStanding {
    /// Where it stands.
    pub following: Following,
    /// Why, when it retries or was refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// What asking to follow a run answers: `executions.follow` returns it, beside this node's own
/// links to the run.
///
/// ```
/// use majordomus_cli::mesh::relay::{FollowAnswer, FollowStanding, Following, RelayOrigin};
/// let answer = FollowAnswer {
///     execution: "x-20261201T000000Z-0a1b2c3d".into(),
///     origin: RelayOrigin { runtime: "n-r".into(), node: "n".into(), name: "a".into() },
///     started: true,
///     standing: FollowStanding { following: Following::Following, detail: None },
/// };
/// let wire = serde_json::to_value(&answer).unwrap();
/// assert_eq!(wire["origin"]["runtime"], "n-r");
/// assert_eq!(wire["started"], true);
/// assert_eq!(wire["standing"]["following"], "following");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FollowAnswer {
    /// The execution followed.
    pub execution: String,
    /// The runtime it runs on.
    pub origin: RelayOrigin,
    /// Whether this request started the follower; `false` when it was already following.
    pub started: bool,
    /// Where the follower stands.
    pub standing: FollowStanding,
}

/// Why a run cannot be followed.
///
/// ```
/// use majordomus_cli::mesh::relay::FollowError;
/// let e = FollowError::NotFound("no runtime 'x' is linked here".into());
/// assert_eq!(e.to_string(), "no runtime 'x' is linked here");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FollowError {
    /// The mesh does not run here.
    #[error("{0}")]
    NotActive(String),
    /// No linked runtime answers to the name given.
    #[error("{0}")]
    NotFound(String),
    /// Following is refused: the bound is full, or another runtime's run holds the id.
    #[error("{0}")]
    Refused(String),
}

/// The relays of one node: the slots of the runs trusted nodes read here, the mirror of the
/// runs this node follows elsewhere, and its followers.
#[derive(Default)]
pub(crate) struct Relays {
    slots: Mutex<BTreeMap<ExecutionId, BTreeMap<String, Instant>>>,
    mirror: Arc<Mirror>,
    followers: Mutex<BTreeMap<ExecutionId, Arc<Follower>>>,
    stopped: AtomicBool,
}

impl Relays {
    /// The mirror of the runs this node follows on others.
    pub(crate) fn mirror(&self) -> &Arc<Mirror> {
        &self.mirror
    }

    /// Stop every follower at its next round; nothing new is followed.
    pub(crate) fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        for follower in self.followers.lock().expect("relay followers").values() {
            follower.stop.store(true, Ordering::SeqCst);
        }
    }

    /// Where the follower of `id` stands, when this node follows it: what a test waits on.
    /// Every surface reads the standing from the answer that started the follower.
    #[cfg(test)]
    pub(crate) fn standing(&self, id: &ExecutionId) -> Option<FollowStanding> {
        let followers = self.followers.lock().expect("relay followers");
        followers.get(id).map(|f| f.standing())
    }

    /// Answer a relay request: the origin's half (see the module's documentation for the
    /// order of the checks).
    pub(crate) fn accept(
        &self,
        cooperation: &Cooperation,
        store: &ExecutionStore,
        message: &Signed,
    ) -> LinkReply {
        let refuse =
            |code, detail: String, runtime| cooperation.refuse_relay(code, detail, runtime);
        let request: RelayRequest = match serde_json::from_value(message.body.clone()) {
            Ok(request) => request,
            Err(e) => {
                return refuse(
                    RefusalCode::Malformed,
                    format!("not a relay request: {e}"),
                    None,
                )
            }
        };
        if let Err(e) = request.card.check() {
            return refuse(RefusalCode::Malformed, e, None);
        }
        let follower = request.card.runtime_key().unwrap_or_default();
        if !verify_signed(&request.card.pk, Domain::RelayRequest, message) {
            return refuse(
                RefusalCode::Signature,
                "the relay request is not signed by the key its card names".into(),
                Some(follower),
            );
        }
        if request.ts.abs_diff(super::protocol::now()) > MAX_LINK_SKEW_SECONDS {
            return refuse(
                RefusalCode::Stale,
                format!(
                    "the relay request's timestamp is more than {MAX_LINK_SKEW_SECONDS} s from this runtime's clock"
                ),
                Some(follower),
            );
        }
        if request.to != cooperation.runtime_key() {
            return refuse(
                RefusalCode::Misaddressed,
                format!(
                    "the relay request is addressed to {}, and this runtime is {}",
                    request.to,
                    cooperation.runtime_key()
                ),
                Some(follower),
            );
        }
        if request.card.repo != cooperation.own_card().repo {
            return refuse(
                RefusalCode::RepositoryMismatch,
                "the relay request comes from a runtime of another repository".into(),
                Some(follower),
            );
        }
        if !cooperation.trust_of_key(&request.card.pk).is_trusted() {
            return refuse(
                RefusalCode::Untrusted,
                "the key that signed this relay request is not trusted here: a run is read from \
                 another host only by a node this repository's trust.allow lists (ADR 0244)"
                    .into(),
                Some(follower),
            );
        }
        let Some(id) = ExecutionId::parse(&request.execution) else {
            return refuse(
                RefusalCode::Malformed,
                format!("'{}' is not an execution id", request.execution),
                Some(follower),
            );
        };
        let origin = RelayOrigin::of(cooperation.own_card());
        let mut answer = RelayAnswer {
            execution: id.to_string(),
            origin,
            nonce: request.nonce.clone(),
            ts: super::protocol::now(),
            snapshot: None,
            events: Vec::new(),
            last_sequence: request.after,
            more: false,
            truncated: false,
            dropped: None,
            relays: 0,
        };
        // a run this store does not hold takes no slot, and is answered as not held
        if store.get(&id).is_some() {
            answer.relays = match self.admit(&id, &follower) {
                Ok(held) => held,
                Err(held) => {
                    return refuse(
                        RefusalCode::Capacity,
                        format!(
                            "{id} is followed by {held} relays, the most one run admits here \
                             (MAX_RELAYS_PER_EXECUTION); a slot is freed when its relay has not \
                             asked for {} s",
                            RELAY_LEASE.as_secs()
                        ),
                        Some(follower),
                    )
                }
            };
            let wait = Duration::from_millis(request.wait_ms).min(RELAY_WAIT);
            let page = read(store, &id, request.after, wait);
            answer.snapshot = store.get(&id).map(bounded_snapshot);
            answer.fill(page);
        }
        let body = serde_json::to_value(&answer).unwrap_or(Value::Null);
        LinkReply::accepted(sign(cooperation.identity(), Domain::RelayAnswer, body))
    }

    /// Take or keep `follower`'s slot on `id`: how many relays then follow it, or how many
    /// already do when the bound is full.
    fn admit(&self, id: &ExecutionId, follower: &str) -> Result<usize, usize> {
        let mut slots = self.slots.lock().expect("relay slots");
        slots.retain(|_, held| {
            held.retain(|_, at| at.elapsed() < RELAY_LEASE);
            !held.is_empty()
        });
        let held = slots.entry(id.clone()).or_default();
        if !held.contains_key(follower) && held.len() >= MAX_RELAYS_PER_EXECUTION {
            return Err(held.len());
        }
        held.insert(follower.to_string(), Instant::now());
        Ok(held.len())
    }

    /// Follow `id` on the linked runtime `node` names — its runtime key, or its node id when
    /// one runtime of that node is linked: the viewer's half.
    pub(crate) fn follow(
        self: &Arc<Self>,
        mesh: &Arc<MeshRuntime>,
        node: &str,
        id: ExecutionId,
    ) -> Result<FollowAnswer, FollowError> {
        let cooperation = mesh
            .cooperation()
            .filter(|_| !self.stopped.load(Ordering::SeqCst));
        let Some(cooperation) = cooperation else {
            return Err(FollowError::NotActive(
                "the mesh's cooperation does not run in this process: a run on another node is \
                 followed through this node's own mesh (docs/MESH.md)"
                    .into(),
            ));
        };
        // a link is admitted only under trust, and a retrust ends the link of a key no longer
        // trusted, so every linked runtime is a trusted one
        let linked: Vec<String> = cooperation
            .peers()
            .into_iter()
            .filter(|p| p.runtime == node || p.node == node)
            .map(|p| p.runtime)
            .collect();
        let origin = match linked.as_slice() {
            [one] => cooperation
                .peer_card(one)
                .map(|(card, _)| RelayOrigin::of(&card)),
            _ => None,
        };
        let Some(origin) = origin else {
            return Err(FollowError::NotFound(format!(
                "'{node}' names {} linked runtime(s) here{}; a run is followed on one linked \
                 runtime, named by its runtime key or by a node that has one runtime linked \
                 (mesh.cooperation lists them)",
                linked.len(),
                if linked.is_empty() {
                    String::new()
                } else {
                    format!(": {}", linked.join(", "))
                }
            )));
        };
        let mut followers = self.followers.lock().expect("relay followers");
        let held_by = followers
            .get(&id)
            .map(|f| f.origin.runtime.clone())
            .or_else(|| self.mirror.origin_of(&id).map(|o| o.runtime));
        if let Some(other) = held_by.filter(|r| *r != origin.runtime) {
            return Err(FollowError::Refused(format!(
                "{id} is already followed here from {other}; one id is one run on one runtime"
            )));
        }
        if let Some(live) = followers.get(&id).filter(|f| f.standing().following.live()) {
            return Ok(FollowAnswer {
                execution: id.to_string(),
                origin,
                started: false,
                standing: live.standing(),
            });
        }
        let live = followers
            .values()
            .filter(|f| f.standing().following.live())
            .count();
        if live >= MAX_FOLLOWED {
            return Err(FollowError::Refused(format!(
                "this node follows {live} runs on others, the most it follows at once \
                 (MAX_FOLLOWED); one ends when its run does"
            )));
        }
        // the oldest records of followers that ended make room; a live one never does. Fewer
        // than MAX_FOLLOWED are live (checked above, under this lock), so there are enough
        let excess = (followers.len() + 1).saturating_sub(MAX_FOLLOWED);
        let ended: Vec<_> = followers
            .iter()
            .filter(|(_, f)| !f.standing().following.live())
            .map(|(k, _)| k.clone())
            .take(excess)
            .collect();
        for k in ended {
            followers.remove(&k);
        }
        let follower = Arc::new(Follower::new(origin.clone()));
        followers.insert(id.clone(), Arc::clone(&follower));
        drop(followers);
        let (relays, mesh, run) = (Arc::clone(self), Arc::clone(mesh), id.clone());
        std::thread::Builder::new()
            .name("mesh-relay".into())
            .spawn(move || follower.run(&relays, &mesh, &run))
            .expect("spawn a relay follower");
        Ok(FollowAnswer {
            execution: id.to_string(),
            standing: FollowStanding {
                following: Following::Following,
                detail: None,
            },
            origin,
            started: true,
        })
    }
}

/// The events of `id` after `after`; when there are none yet and the run is still going,
/// held open up to `wait` for the next.
fn read(store: &ExecutionStore, id: &ExecutionId, after: u64, wait: Duration) -> Option<EventPage> {
    let page = store.events(id, after, RELAY_PAGE)?;
    let settled = store.get(id).is_none_or(|e| e.state.is_final());
    if !page.events.is_empty() || wait.is_zero() || settled {
        return Some(page);
    }
    let (subscriber, rx) = store.subscribe(Filter::Only(vec![id.clone()]));
    // subscribe, then read again: an event published between the two reads is read now and
    // not waited for
    let quiet = store
        .events(id, after, RELAY_PAGE)
        .is_some_and(|p| p.events.is_empty());
    let _ = quiet.then(|| rx.recv_timeout(wait));
    store.unsubscribe(subscriber);
    store.events(id, after, RELAY_PAGE)
}

/// A value too large for a relay answer, replaced by what it was and where it is read whole:
/// the origin's own snapshot, on the origin.
fn withheld(value: &Value, limit: usize) -> Option<Value> {
    let bytes = serde_json::to_vec(value).map_or(0, |b| b.len());
    (bytes > limit).then(|| json!({ "withheld": "too_large", "bytes": bytes, "limit": limit }))
}

/// The snapshot with an input or output too large for an answer withheld.
fn bounded_snapshot(mut snapshot: Execution) -> Execution {
    if let Some(lighter) = withheld(&snapshot.input, RELAY_VALUE_BUDGET) {
        snapshot.input = lighter;
    }
    if let Some(lighter) = snapshot
        .output
        .as_ref()
        .and_then(|o| withheld(o, RELAY_VALUE_BUDGET))
    {
        snapshot.output = Some(lighter);
    }
    snapshot
}

/// The event with the one unbounded value a payload can carry withheld, when it would not fit
/// an answer on its own.
fn bounded_event(event: &ExecutionEvent) -> ExecutionEvent {
    let limit = RELAY_EVENT_BUDGET / 2;
    let payload = match &event.payload {
        EventPayload::Completed { output } => {
            withheld(output, limit).map(|output| EventPayload::Completed { output })
        }
        EventPayload::Created {
            capability,
            title,
            input,
        } => withheld(input, limit).map(|input| EventPayload::Created {
            capability: capability.clone(),
            title: title.clone(),
            input,
        }),
        _ => None,
    };
    match payload {
        Some(payload) => ExecutionEvent {
            payload,
            ..event.clone()
        },
        None => event.clone(),
    }
}

impl RelayAnswer {
    /// Carry `page`'s events up to the byte budget, and what the page says about the rest.
    fn fill(&mut self, page: Option<EventPage>) {
        let Some(page) = page else { return };
        let mut spent = 0usize;
        let mut cut = false;
        for event in &page.events {
            let event = bounded_event(event);
            let size = serde_json::to_vec(&event).map_or(0, |b| b.len());
            if !self.events.is_empty() && spent + size > RELAY_EVENT_BUDGET {
                cut = true;
                break;
            }
            spent += size;
            self.events.push(event);
        }
        self.more = page.more || cut;
        self.last_sequence = self
            .events
            .last()
            .map_or(page.last_sequence, |e| e.sequence);
        self.truncated = page.truncated;
        self.dropped = page.dropped;
    }
}

/// One follower: the runtime it asks, whether it should stop, and where it stands.
struct Follower {
    origin: RelayOrigin,
    stop: AtomicBool,
    standing: Mutex<FollowStanding>,
}

/// What one round of a follower came to.
#[derive(Debug, PartialEq, Eq)]
enum Round {
    /// An answer was applied; `ended` when the run is over and the mirror holds all of it.
    Applied { ended: bool },
    /// Nothing was applied, and the next round may do better.
    Retry(String),
    /// The origin holds no such execution.
    Unknown,
    /// The origin refused, or answered what cannot be believed: nothing more is asked.
    Refused(String),
}

impl Follower {
    fn new(origin: RelayOrigin) -> Self {
        Follower {
            origin,
            stop: AtomicBool::new(false),
            standing: Mutex::new(FollowStanding {
                following: Following::Following,
                detail: None,
            }),
        }
    }

    fn standing(&self) -> FollowStanding {
        self.standing.lock().expect("relay standing").clone()
    }

    fn stand(&self, following: Following, detail: Option<String>) {
        *self.standing.lock().expect("relay standing") = FollowStanding { following, detail };
    }

    /// Ask round after round until the run ends, the origin refuses, or this node stops.
    fn run(&self, relays: &Relays, mesh: &MeshRuntime, id: &ExecutionId) {
        let mut pause = RETRY_FLOOR;
        let mut unknown = 0u32;
        while !self.stop.load(Ordering::SeqCst) {
            let round = match mesh.cooperation() {
                Some(cooperation) => self.round(&cooperation, &relays.mirror, id),
                None => Round::Retry("the mesh's cooperation is not running here now".into()),
            };
            match round {
                Round::Applied { ended } => {
                    pause = RETRY_FLOOR;
                    unknown = 0;
                    if ended {
                        self.stand(Following::Ended, None);
                        return;
                    }
                    self.stand(Following::Following, None);
                    continue;
                }
                Round::Unknown if unknown + 1 >= UNKNOWN_ROUNDS => {
                    let why = format!("{} holds no execution {id}", self.origin.runtime);
                    self.stand(Following::Refused, Some(why));
                    return;
                }
                Round::Unknown => {
                    unknown += 1;
                    let why = format!("{} holds no execution {id} now", self.origin.runtime);
                    self.stand(Following::Retrying, Some(why));
                }
                Round::Retry(why) => self.stand(Following::Retrying, Some(why)),
                Round::Refused(why) => {
                    tracing::warn!(execution = %id, origin = %self.origin.runtime, %why, "a relay was refused");
                    self.stand(Following::Refused, Some(why));
                    return;
                }
            }
            std::thread::sleep(pause);
            pause = (pause * 2).min(RETRY_CEILING);
        }
    }

    /// One round: ask the origin for what comes after the mirror's cursor, and apply what a
    /// verified answer carries.
    fn round(&self, cooperation: &Cooperation, mirror: &Mirror, id: &ExecutionId) -> Round {
        // the card is read every round: a restarted origin answers where its new card says
        let Some((card, _)) = cooperation.peer_card(&self.origin.runtime) else {
            return Round::Retry(format!("{} is not linked here now", self.origin.runtime));
        };
        let request = RelayRequest {
            card: cooperation.own_card().clone(),
            to: self.origin.runtime.clone(),
            execution: id.to_string(),
            after: mirror.cursor(id),
            wait_ms: RELAY_WAIT.as_millis() as u64,
            ts: super::protocol::now(),
            nonce: fresh_token(),
        };
        let body = serde_json::to_value(&request).unwrap_or(Value::Null);
        let signed = sign(cooperation.identity(), Domain::RelayRequest, body);
        let transport = cooperation.transport();
        let mut failures = Vec::new();
        let reply = card.endpoints.iter().find_map(|endpoint| {
            transport
                .post(endpoint, RELAY_PATH, &signed)
                .map_err(|e| failures.push(e))
                .ok()
        });
        let Some(reply) = reply else {
            return Round::Retry(format!(
                "{} is unreachable: {}",
                self.origin.runtime,
                failures.join("; ")
            ));
        };
        if let Some(refusal) = reply.refusal {
            return match refusal.code {
                RefusalCode::Capacity | RefusalCode::NotActive | RefusalCode::Stale => {
                    Round::Retry(refusal.to_string())
                }
                _ => Round::Refused(refusal.to_string()),
            };
        }
        let Some(signed) = reply
            .signed
            .filter(|s| verify_signed(&card.pk, Domain::RelayAnswer, s))
        else {
            return Round::Refused(format!(
                "the answer is not signed by {}: nothing of it is shown",
                self.origin.runtime
            ));
        };
        let answer: RelayAnswer = match serde_json::from_value(signed.body) {
            Ok(answer) => answer,
            Err(e) => return Round::Retry(format!("not a relay answer: {e}")),
        };
        if answer.nonce != request.nonce || answer.execution != request.execution {
            return Round::Retry("an answer to another request".into());
        }
        let Some(state) = answer.snapshot.as_ref().map(|s| s.state) else {
            return Round::Unknown;
        };
        let more = answer.more;
        let last = answer.snapshot.as_ref().map_or(0, |s| s.last_sequence);
        mirror.apply(&self.origin, answer);
        // the origin reads the snapshot after the page: a run that ended between the two
        // reads is answered final with a page that stops before its last event, and `more`
        // false. It is over here only once the mirror holds the snapshot's last event.
        let ended = state.is_final() && !more && mirror.cursor(id) >= last;
        Round::Applied { ended }
    }
}

/// The runs this node follows on others, as their origins answered them: the snapshot, and
/// the events exactly as the origin holds them, served to this node's own readers.
#[derive(Default)]
pub(crate) struct Mirror {
    inner: Mutex<MirrorInner>,
    next: AtomicU64,
}

#[derive(Default)]
struct MirrorInner {
    runs: BTreeMap<ExecutionId, Mirrored>,
    subscribers: Vec<MirrorSubscriber>,
}

struct Mirrored {
    origin: RelayOrigin,
    snapshot: Execution,
    events: VecDeque<Arc<ExecutionEvent>>,
    /// The sequence of the oldest event held; what came before was dropped by a bound.
    first_kept: u64,
    /// The sequence of the newest event held; 0 while none is.
    last: u64,
    /// When the mirror first held it, for listing newest first.
    order: u64,
}

/// A mirrored run is listed newest first: by when the mirror first held it, descending, then
/// by its capability and its id, so two runs held in the same instant keep one order.
impl crate::order::Ordered for Mirrored {
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        crate::order::OrderKey::plain(&self.snapshot.capability, self.snapshot.id.as_str())
            .descending(self.order)
    }
}

struct MirrorSubscriber {
    id: u64,
    filter: Filter,
    tx: SyncSender<Delivery>,
    dropped: u64,
}

impl Mirror {
    /// Does the mirror hold `id`?
    pub(crate) fn holds(&self, id: &ExecutionId) -> bool {
        self.lock().runs.contains_key(id)
    }

    /// The runtime `id` was relayed from.
    pub(crate) fn origin_of(&self, id: &ExecutionId) -> Option<RelayOrigin> {
        self.lock().runs.get(id).map(|r| r.origin.clone())
    }

    /// The snapshot of `id` as its origin last answered it, and where it runs.
    pub(crate) fn get(&self, id: &ExecutionId) -> Option<(Execution, RelayOrigin)> {
        let inner = self.lock();
        inner
            .runs
            .get(id)
            .map(|r| (r.snapshot.clone(), r.origin.clone()))
    }

    /// Every run held, newest first, of `capability` when one is named.
    pub(crate) fn list(&self, capability: Option<&str>) -> Vec<(Execution, RelayOrigin)> {
        let inner = self.lock();
        let mut runs: Vec<&Mirrored> = inner
            .runs
            .values()
            .filter(|r| capability.is_none_or(|c| r.snapshot.capability == c))
            .collect();
        crate::order::canonical(&mut runs);
        runs.into_iter()
            .map(|r| (r.snapshot.clone(), r.origin.clone()))
            .collect()
    }

    /// The last sequence held of `id`: where the next round starts.
    pub(crate) fn cursor(&self, id: &ExecutionId) -> u64 {
        self.lock().runs.get(id).map_or(0, |r| r.last)
    }

    /// Apply an answer of `origin`: its snapshot, and each of its events after what is held,
    /// in order, stopping at a gap (the next round asks from before it). How many were applied.
    pub(crate) fn apply(&self, origin: &RelayOrigin, answer: RelayAnswer) -> usize {
        let (Some(id), Some(snapshot)) = (ExecutionId::parse(&answer.execution), answer.snapshot)
        else {
            return 0;
        };
        let order = self.next.fetch_add(1, Ordering::Relaxed);
        let mut inner = self.lock();
        let run = inner.runs.entry(id.clone()).or_insert_with(|| Mirrored {
            origin: origin.clone(),
            snapshot: snapshot.clone(),
            events: VecDeque::new(),
            first_kept: 1,
            last: 0,
            order,
        });
        run.snapshot = snapshot;
        let mut applied = Vec::new();
        for event in answer.events {
            if event.sequence <= run.last {
                continue;
            }
            if run.last == 0 {
                // the first held: what the origin's bound dropped before it is never seen here
                run.first_kept = event.sequence;
            } else if event.sequence != run.last + 1 {
                break;
            }
            run.last = event.sequence;
            let event = Arc::new(event);
            run.events.push_back(Arc::clone(&event));
            while run.events.len() > MIRROR_EVENTS {
                run.events.pop_front();
                run.first_kept += 1;
            }
            applied.push(event);
        }
        for event in &applied {
            inner.fan_out(&id, event);
        }
        applied.len()
    }

    /// Listen to the mirrored runs `filter` wants, as a reader of the store listens.
    pub(crate) fn subscribe(&self, filter: Filter) -> (u64, Receiver<Delivery>) {
        let (tx, rx) = std::sync::mpsc::sync_channel(MIRROR_QUEUE);
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.lock().subscribers.push(MirrorSubscriber {
            id,
            filter,
            tx,
            dropped: 0,
        });
        (id, rx)
    }

    /// Stop listening.
    pub(crate) fn unsubscribe(&self, subscriber: u64) {
        self.lock().subscribers.retain(|s| s.id != subscriber);
    }

    /// A page of `id`'s held events after `after`, as the store pages its own.
    pub(crate) fn events(&self, id: &ExecutionId, after: u64, limit: usize) -> Option<EventPage> {
        let inner = self.lock();
        let run = inner.runs.get(id)?;
        let all: Vec<Arc<ExecutionEvent>> = run
            .events
            .iter()
            .filter(|e| e.sequence > after)
            .cloned()
            .collect();
        let more = all.len() > limit;
        let events: Vec<Arc<ExecutionEvent>> = all.into_iter().take(limit).collect();
        let truncated = after + 1 < run.first_kept;
        Some(EventPage {
            last_sequence: events.last().map_or(after.max(run.last), |e| e.sequence),
            more,
            truncated,
            dropped: truncated.then(|| DroppedRange {
                from: after + 1,
                to: run.first_kept - 1,
            }),
            events,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MirrorInner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl MirrorInner {
    /// Hand one event to every reader that wants it: a slow reader is told it lagged, as the
    /// store tells its own, and never holds the follower up.
    fn fan_out(&mut self, id: &ExecutionId, event: &Arc<ExecutionEvent>) {
        let mut gone = Vec::new();
        for subscriber in self.subscribers.iter_mut().filter(|s| s.filter.wants(id)) {
            if subscriber.dropped > 0 {
                let lagged = Delivery::Lagged {
                    dropped: subscriber.dropped,
                };
                match subscriber.tx.try_send(lagged) {
                    Ok(()) => subscriber.dropped = 0,
                    Err(TrySendError::Full(_)) => {
                        subscriber.dropped += 1;
                        continue;
                    }
                    Err(TrySendError::Disconnected(_)) => {
                        gone.push(subscriber.id);
                        continue;
                    }
                }
            }
            match subscriber.tx.try_send(Delivery::Event(Arc::clone(event))) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) => subscriber.dropped += 1,
                Err(TrySendError::Disconnected(_)) => gone.push(subscriber.id),
            }
        }
        self.subscribers.retain(|s| !gone.contains(&s.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::{Actor, ActorKind, ExecutionState, Limits, RepositoryRef, Seed};
    use crate::mesh::config::{CooperationConfig, TrustConfig};
    use crate::mesh::cooperation::{CheckoutFacts, CooperationSetup};
    use crate::mesh::identity::NodeIdentity;
    use crate::mesh::link::{LinkTransport, HELLO_PATH, SYNC_PATH};
    use crate::mesh::registry::MeshRegistry;
    use crate::mesh::repository::{of_root_commits, runtime_id};
    use crate::mesh::trust::TrustPolicy;
    use std::sync::Weak;

    /// What the origin of these tests answers a relay with, when it is not its own `accept`.
    type Scripted = Box<dyn Fn(&Signed) -> Result<LinkReply, String> + Send + Sync>;

    /// Runtimes of one process linked through the real protocol, and an origin whose relay
    /// route is its real `accept` over a real store, unless a test scripts it.
    #[derive(Default)]
    struct Net {
        runtimes: Mutex<BTreeMap<String, Weak<Cooperation>>>,
        origin: Mutex<Option<(Arc<Relays>, Arc<ExecutionStore>)>>,
        script: Mutex<Option<Scripted>>,
    }

    impl LinkTransport for Net {
        fn post(&self, endpoint: &str, path: &str, m: &Signed) -> Result<LinkReply, String> {
            let peer = self
                .runtimes
                .lock()
                .unwrap()
                .get(endpoint)
                .and_then(Weak::upgrade);
            let peer = peer.ok_or_else(|| format!("{endpoint}: nobody there"))?;
            match path {
                HELLO_PATH => Ok(peer.accept_hello(m)),
                SYNC_PATH => Ok(peer.accept_sync(m)),
                _ => {
                    if let Some(script) = self.script.lock().unwrap().as_ref() {
                        return script(m);
                    }
                    let origin = self.origin.lock().unwrap();
                    let (relays, store) = origin.as_ref().expect("an origin");
                    Ok(relays.accept(&peer, store, m))
                }
            }
        }
    }

    fn runtime(
        net: &Arc<Net>,
        endpoint: &str,
        identity: NodeIdentity,
        allow: Vec<String>,
    ) -> Arc<Cooperation> {
        let c = Cooperation::new(CooperationSetup {
            identity: Arc::new(identity),
            runtime: runtime_id(endpoint),
            repository: of_root_commits(&["root".into()]),
            endpoints: vec![endpoint.into()],
            version: "test".into(),
            config: CooperationConfig::default(),
            trust: TrustConfig {
                policy: TrustPolicy::DenyUnknown,
                allow,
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

    /// An origin and a viewer, each trusting the other, linked; and a store with one run.
    struct Pair {
        net: Arc<Net>,
        origin: Arc<Cooperation>,
        viewer: Arc<Cooperation>,
        relays: Arc<Relays>,
        store: Arc<ExecutionStore>,
        run: ExecutionId,
    }

    fn pair() -> Pair {
        let net = Arc::new(Net::default());
        let (a, b) = (
            NodeIdentity::ephemeral().unwrap(),
            NodeIdentity::ephemeral().unwrap(),
        );
        let keys = vec![a.public.public_key.clone(), b.public.public_key.clone()];
        let origin = runtime(&net, "origin:1", a, keys.clone());
        let viewer = runtime(&net, "viewer:1", b, keys);
        viewer.dial(&["origin:1".into()]).expect("linked");
        let store = Arc::new(ExecutionStore::new(Limits::default()));
        let run = ExecutionId::fresh();
        store.create_once(run.clone(), seed(), None).unwrap();
        let relays = Arc::new(Relays::default());
        *net.origin.lock().unwrap() = Some((Arc::clone(&relays), Arc::clone(&store)));
        Pair {
            net,
            origin,
            viewer,
            relays,
            store,
            run,
        }
    }

    fn seed() -> Seed<'static> {
        Seed {
            capability: "executions.demonstrate",
            title: "Demonstrate an execution",
            input: json!({ "steps": 1 }),
            cancellable: true,
            actor: Actor::of(ActorKind::Http),
            repository: RepositoryRef {
                name: "r".into(),
                id: "r".into(),
                branch: None,
            },
        }
    }

    fn request(p: &Pair, signer: &Cooperation, edit: impl FnOnce(&mut RelayRequest)) -> Signed {
        let mut request = RelayRequest {
            card: signer.own_card().clone(),
            to: p.origin.runtime_key().to_string(),
            execution: p.run.to_string(),
            after: 0,
            wait_ms: 0,
            ts: super::super::protocol::now(),
            nonce: fresh_token(),
        };
        edit(&mut request);
        sign(
            signer.identity(),
            Domain::RelayRequest,
            serde_json::to_value(request).unwrap(),
        )
    }

    fn refusal(reply: LinkReply) -> RefusalCode {
        reply.refusal.expect("a refusal").code
    }

    fn answer(reply: LinkReply) -> RelayAnswer {
        serde_json::from_value(reply.signed.expect("an answer").body).unwrap()
    }

    #[test]
    fn a_trusted_node_reads_the_run_and_every_other_request_is_refused_by_its_rule() {
        let p = pair();
        let accept = |m: &Signed| p.relays.accept(&p.origin, &p.store, m);
        let read = answer(accept(&request(&p, &p.viewer, |_| {})));
        assert_eq!(read.events.len(), 1, "the run's `created`");
        assert_eq!(read.snapshot.unwrap().state, ExecutionState::Queued);
        assert_eq!(
            (read.relays, read.origin.runtime.as_str()),
            (1, p.origin.runtime_key())
        );

        let malformed = Signed {
            body: json!({ "to": 1 }),
            sig: String::new(),
        };
        assert_eq!(refusal(accept(&malformed)), RefusalCode::Malformed);
        let bad_card = request(&p, &p.viewer, |r| r.card.runtime = "zz".into());
        assert_eq!(refusal(accept(&bad_card)), RefusalCode::Malformed);
        let mut forged = request(&p, &p.viewer, |_| {});
        forged.body["after"] = json!(5);
        assert_eq!(refusal(accept(&forged)), RefusalCode::Signature);
        let stale = request(&p, &p.viewer, |r| r.ts -= MAX_LINK_SKEW_SECONDS + 10);
        assert_eq!(refusal(accept(&stale)), RefusalCode::Stale);
        let elsewhere = request(&p, &p.viewer, |r| r.to = "someone-else".into());
        assert_eq!(refusal(accept(&elsewhere)), RefusalCode::Misaddressed);
        let other_repo = request(&p, &p.viewer, |r| r.card.repo = "f".repeat(32));
        assert_eq!(
            refusal(accept(&other_repo)),
            RefusalCode::RepositoryMismatch
        );
        let stranger = runtime(
            &p.net,
            "stranger:1",
            NodeIdentity::ephemeral().unwrap(),
            vec![],
        );
        assert_eq!(
            refusal(accept(&request(&p, &stranger, |_| {}))),
            RefusalCode::Untrusted,
            "a key trust.allow does not list reads nothing"
        );
        let not_an_id = request(&p, &p.viewer, |r| r.execution = "x".into());
        assert_eq!(refusal(accept(&not_an_id)), RefusalCode::Malformed);
        let unknown = request(&p, &p.viewer, |r| {
            r.execution = ExecutionId::fresh().to_string()
        });
        let unknown = answer(accept(&unknown));
        assert!(
            unknown.snapshot.is_none() && unknown.relays == 0,
            "not held, and no slot taken"
        );
        // every refusal is listed with the other refused link messages
        assert!(!p.origin.status().refused.is_empty());
    }

    #[test]
    fn one_run_admits_a_bounded_number_of_relays_and_the_next_is_told_why() {
        let p = pair();
        for n in 0..MAX_RELAYS_PER_EXECUTION {
            let slot = request(&p, &p.viewer, |r| r.card.runtime = format!("{n:016x}"));
            assert_eq!(
                answer(p.relays.accept(&p.origin, &p.store, &slot)).relays,
                n + 1
            );
        }
        let again = request(&p, &p.viewer, |r| r.card.runtime = format!("{:016x}", 0));
        assert_eq!(
            answer(p.relays.accept(&p.origin, &p.store, &again)).relays,
            MAX_RELAYS_PER_EXECUTION,
            "a relay that holds a slot keeps it"
        );
        let one_more = request(&p, &p.viewer, |r| {
            r.card.runtime = "00000000000000ff".into()
        });
        let refused = p
            .relays
            .accept(&p.origin, &p.store, &one_more)
            .refusal
            .unwrap();
        assert_eq!(refused.code, RefusalCode::Capacity);
        assert!(
            refused.detail.contains("MAX_RELAYS_PER_EXECUTION"),
            "{}",
            refused.detail
        );
    }

    #[test]
    fn a_quiet_run_is_waited_for_and_a_published_event_answers_at_once() {
        let p = pair();
        let (store, run) = (Arc::clone(&p.store), p.run.clone());
        let publisher = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            store.publish(&run, EventPayload::Started);
        });
        let started = Instant::now();
        let waited = request(&p, &p.viewer, |r| {
            r.after = 1;
            r.wait_ms = 10_000;
        });
        let read = answer(p.relays.accept(&p.origin, &p.store, &waited));
        publisher.join().unwrap();
        assert_eq!(
            read.events.len(),
            1,
            "the `started` published while it waited"
        );
        assert!(
            started.elapsed() < RELAY_WAIT,
            "answered when it came, not at the bound"
        );
        // a quiet run is answered empty at the bound
        let quiet = request(&p, &p.viewer, |r| {
            r.after = 2;
            r.wait_ms = 100;
        });
        assert!(answer(p.relays.accept(&p.origin, &p.store, &quiet))
            .events
            .is_empty());
    }

    #[test]
    fn an_answer_stays_within_its_budget_and_withholds_what_cannot_fit() {
        let p = pair();
        let huge = json!("x".repeat(RELAY_EVENT_BUDGET));
        p.store.publish(&p.run, EventPayload::Started);
        for _ in 0..3 {
            p.store.publish(
                &p.run,
                EventPayload::Log {
                    stream: crate::execution::LogStream::Stdout,
                    message: "y".repeat(1_000),
                },
            );
        }
        p.store
            .publish(&p.run, EventPayload::Completed { output: huge });
        let read = answer(
            p.relays
                .accept(&p.origin, &p.store, &request(&p, &p.viewer, |_| {})),
        );
        let completed = read.events.last().unwrap();
        assert!(
            matches!(&completed.payload, EventPayload::Completed { output } if output["withheld"] == "too_large"),
            "an output larger than half the budget is withheld: {:?}",
            completed.payload
        );
        assert_eq!(
            read.snapshot.unwrap().output.unwrap()["withheld"],
            "too_large"
        );
        let mut answer = RelayAnswer {
            execution: p.run.to_string(),
            origin: read.origin,
            nonce: String::new(),
            ts: 0,
            snapshot: None,
            events: Vec::new(),
            last_sequence: 0,
            more: false,
            truncated: false,
            dropped: None,
            relays: 0,
        };
        let big = Arc::new(ExecutionEvent::new(
            p.run.clone(),
            1,
            EventPayload::Failed {
                error: crate::execution::ExecutionError {
                    code: "internal".into(),
                    message: "z".repeat(RELAY_EVENT_BUDGET / 2 + 10),
                    suggestion: None,
                    correlation_id: String::new(),
                },
            },
        ));
        answer.fill(Some(EventPage {
            events: vec![Arc::clone(&big), big],
            last_sequence: 2,
            more: false,
            truncated: false,
            dropped: None,
        }));
        assert_eq!(answer.events.len(), 1, "the second would pass the budget");
        assert!(
            answer.more && answer.last_sequence == 1,
            "and follows in the next round"
        );
        let created = bounded_event(&ExecutionEvent::new(
            p.run.clone(),
            1,
            EventPayload::Created {
                capability: "c".into(),
                title: "t".into(),
                input: json!("i".repeat(RELAY_EVENT_BUDGET)),
            },
        ));
        assert!(
            matches!(created.payload, EventPayload::Created { input, .. } if input["withheld"] == "too_large")
        );
        let mut snapshot = p.store.get(&p.run).unwrap();
        snapshot.input = json!("i".repeat(RELAY_VALUE_BUDGET + 1));
        assert_eq!(bounded_snapshot(snapshot).input["withheld"], "too_large");
    }

    #[test]
    fn a_follower_round_applies_a_verified_answer_and_names_every_other_outcome() {
        let p = pair();
        let follower = Follower::new(RelayOrigin::of(p.origin.own_card()));
        let mirror = Mirror::default();
        assert_eq!(
            follower.round(&p.viewer, &mirror, &p.run),
            Round::Applied { ended: false }
        );
        assert_eq!(mirror.cursor(&p.run), 1);
        p.store.publish(&p.run, EventPayload::Started);
        p.store
            .publish(&p.run, EventPayload::Completed { output: json!(1) });
        assert_eq!(
            follower.round(&p.viewer, &mirror, &p.run),
            Round::Applied { ended: true }
        );
        let origin_events = p.store.events(&p.run, 0, 10).unwrap().events;
        let mirrored = mirror.events(&p.run, 0, 10).unwrap().events;
        assert_eq!(
            mirrored, origin_events,
            "the same events, ids, sequences and timestamps"
        );

        let unknown = ExecutionId::fresh();
        assert_eq!(follower.round(&p.viewer, &mirror, &unknown), Round::Unknown);

        let script = |reply: Result<LinkReply, String>| {
            let reply = Mutex::new(Some(reply));
            *p.net.script.lock().unwrap() = Some(Box::new(move |_: &Signed| {
                reply.lock().unwrap().take().unwrap()
            }));
        };
        script(Err("connection refused".into()));
        assert!(
            matches!(follower.round(&p.viewer, &mirror, &p.run), Round::Retry(why) if why.contains("unreachable"))
        );
        script(Ok(LinkReply::refused(RefusalCode::Capacity, "full")));
        assert!(
            matches!(follower.round(&p.viewer, &mirror, &p.run), Round::Retry(why) if why.starts_with("capacity"))
        );
        script(Ok(LinkReply::refused(RefusalCode::Untrusted, "not listed")));
        assert!(
            matches!(follower.round(&p.viewer, &mirror, &p.run), Round::Refused(why) if why.starts_with("untrusted"))
        );
        // an answer the origin did not sign is not believed
        script(Ok(LinkReply::accepted(sign(
            p.viewer.identity(),
            Domain::RelayAnswer,
            json!({}),
        ))));
        assert!(
            matches!(follower.round(&p.viewer, &mirror, &p.run), Round::Refused(why) if why.contains("not signed"))
        );
        script(Ok(LinkReply::accepted(sign(
            p.origin.identity(),
            Domain::RelayAnswer,
            json!({}),
        ))));
        assert!(
            matches!(follower.round(&p.viewer, &mirror, &p.run), Round::Retry(why) if why.starts_with("not a relay answer"))
        );
        let stray = RelayAnswer {
            execution: p.run.to_string(),
            origin: RelayOrigin::of(p.origin.own_card()),
            nonce: "another".into(),
            ts: 0,
            snapshot: None,
            events: Vec::new(),
            last_sequence: 0,
            more: false,
            truncated: false,
            dropped: None,
            relays: 0,
        };
        let stray = serde_json::to_value(stray).unwrap();
        script(Ok(LinkReply::accepted(sign(
            p.origin.identity(),
            Domain::RelayAnswer,
            stray,
        ))));
        assert_eq!(
            follower.round(&p.viewer, &mirror, &p.run),
            Round::Retry("an answer to another request".into())
        );
        let unlinked = Follower::new(RelayOrigin {
            runtime: "nobody-0000000000000001".into(),
            node: "nobody".into(),
            name: String::new(),
        });
        assert!(
            matches!(unlinked.round(&p.viewer, &mirror, &p.run), Round::Retry(why) if why.contains("not linked"))
        );
    }

    /// A run that ends between the origin's read of its page and of its snapshot is answered
    /// final with a page short of the last event: the follower asks again rather than ending
    /// with a mirror that never shows the run complete.
    #[test]
    fn a_page_older_than_its_snapshot_does_not_end_the_follower() {
        let p = pair();
        let follower = Follower::new(RelayOrigin::of(p.origin.own_card()));
        let mirror = Mirror::default();
        p.store.publish(&p.run, EventPayload::Started);
        p.store
            .publish(&p.run, EventPayload::Completed { output: json!(1) });
        let snapshot = p.store.get(&p.run).unwrap();
        assert!(snapshot.state.is_final() && snapshot.last_sequence == 3);
        let early: Vec<ExecutionEvent> = p.store.events(&p.run, 0, 2).unwrap().events[..2]
            .iter()
            .map(|e| (**e).clone())
            .collect();
        // the script is cleared below, so the origin it holds is not kept alive by its net
        let (origin, run) = (Arc::clone(&p.origin), p.run.to_string());
        let card = RelayOrigin::of(p.origin.own_card());
        *p.net.script.lock().unwrap() = Some(Box::new(move |request: &Signed| {
            let answer = RelayAnswer {
                execution: run.clone(),
                origin: card.clone(),
                nonce: request.body["nonce"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                ts: 0,
                snapshot: Some(snapshot.clone()),
                events: early.clone(),
                last_sequence: 2,
                more: false,
                truncated: false,
                dropped: None,
                relays: 1,
            };
            let body = serde_json::to_value(answer).unwrap();
            Ok(LinkReply::accepted(sign(
                origin.identity(),
                Domain::RelayAnswer,
                body,
            )))
        }));
        assert_eq!(
            follower.round(&p.viewer, &mirror, &p.run),
            Round::Applied { ended: false },
            "final, but the mirror lacks the last event"
        );
        assert_eq!(mirror.cursor(&p.run), 2);
        *p.net.script.lock().unwrap() = None;
        assert_eq!(
            follower.round(&p.viewer, &mirror, &p.run),
            Round::Applied { ended: true },
            "the next round brings it, and ends"
        );
        assert_eq!(mirror.cursor(&p.run), 3);
    }

    #[test]
    fn the_mirror_holds_events_in_order_and_feeds_its_readers_as_the_store_does() {
        let mirror = Mirror::default();
        let origin = RelayOrigin {
            runtime: "n-r".into(),
            node: "n".into(),
            name: "a".into(),
        };
        let store = ExecutionStore::new(Limits::default());
        let id = ExecutionId::fresh();
        store.create_once(id.clone(), seed(), None).unwrap();
        for _ in 0..4 {
            store.publish(
                &id,
                EventPayload::Log {
                    stream: crate::execution::LogStream::Handler,
                    message: "a line".into(),
                },
            );
        }
        let all = store.events(&id, 0, 10).unwrap().events;
        let held = |events: &[Arc<ExecutionEvent>]| RelayAnswer {
            execution: id.to_string(),
            origin: origin.clone(),
            nonce: String::new(),
            ts: 0,
            snapshot: store.get(&id),
            events: events.iter().map(|e| (**e).clone()).collect(),
            last_sequence: 0,
            more: false,
            truncated: false,
            dropped: None,
            relays: 1,
        };
        let (reader, rx) = mirror.subscribe(Filter::Only(vec![id.clone()]));
        // the first held is the oldest the origin kept: what came before is named dropped
        assert_eq!(mirror.apply(&origin, held(&all[1..3])), 2);
        let page = mirror.events(&id, 0, 10).unwrap();
        assert_eq!(page.dropped, Some(DroppedRange { from: 1, to: 1 }));
        // after a gap nothing is applied: the next round asks from before it
        assert_eq!(mirror.apply(&origin, held(&all[4..])), 0);
        assert_eq!(
            mirror.apply(&origin, held(&all[2..])),
            2,
            "one held already, two new"
        );
        assert_eq!(mirror.cursor(&id), 5);
        let paged = mirror.events(&id, 1, 2).unwrap();
        assert!(paged.more && paged.last_sequence == 3);
        assert_eq!(
            rx.try_iter().count(),
            4,
            "every applied event reached the reader"
        );
        assert!(mirror.holds(&id) && mirror.origin_of(&id) == Some(origin.clone()));
        assert_eq!(mirror.get(&id).unwrap().1, origin);
        assert_eq!(mirror.list(Some("executions.demonstrate")).len(), 1);
        assert!(mirror.list(Some("other")).is_empty());
        assert_eq!(
            mirror.apply(
                &origin,
                RelayAnswer {
                    snapshot: None,
                    ..held(&all)
                }
            ),
            0
        );
        // a reader that does not read is told it lagged, and a gone one is forgotten
        for n in 6..(6 + MIRROR_QUEUE as u64 + 2) {
            let event = ExecutionEvent::new(id.clone(), n, EventPayload::Started);
            let mut more = held(&[]);
            more.events = vec![event];
            mirror.apply(&origin, more);
        }
        let delivered: Vec<Delivery> = rx.try_iter().collect();
        assert!(delivered.len() == MIRROR_QUEUE);
        let event = ExecutionEvent::new(
            id.clone(),
            6 + MIRROR_QUEUE as u64 + 2,
            EventPayload::Started,
        );
        mirror.apply(
            &origin,
            RelayAnswer {
                events: vec![event],
                ..held(&[])
            },
        );
        assert!(matches!(rx.try_recv(), Ok(Delivery::Lagged { dropped }) if dropped > 0));
        mirror.unsubscribe(reader);
        let (_, gone) = mirror.subscribe(Filter::All);
        drop(gone);
        let event = ExecutionEvent::new(
            id.clone(),
            7 + MIRROR_QUEUE as u64 + 2,
            EventPayload::Started,
        );
        mirror.apply(
            &origin,
            RelayAnswer {
                events: vec![event],
                ..held(&[])
            },
        );
        assert!(mirror.lock().subscribers.is_empty());
        assert!(mirror.events(&ExecutionId::fresh(), 0, 1).is_none());
    }

    #[test]
    fn a_full_reader_is_told_it_lagged_before_it_is_handed_more() {
        let mirror = Mirror::default();
        let origin = RelayOrigin {
            runtime: "n-r".into(),
            node: "n".into(),
            name: String::new(),
        };
        let store = ExecutionStore::new(Limits::default());
        let id = ExecutionId::fresh();
        store.create_once(id.clone(), seed(), None).unwrap();
        let one = |n: u64| RelayAnswer {
            execution: id.to_string(),
            origin: origin.clone(),
            nonce: String::new(),
            ts: 0,
            snapshot: store.get(&id),
            events: vec![ExecutionEvent::new(id.clone(), n, EventPayload::Started)],
            last_sequence: n,
            more: false,
            truncated: false,
            dropped: None,
            relays: 1,
        };
        let (_reader, rx) = mirror.subscribe(Filter::All);
        let full = MIRROR_QUEUE as u64;
        for n in 1..=full + 2 {
            mirror.apply(&origin, one(n));
        }
        // the queue is full and two were dropped: the lag cannot be said yet either
        mirror.apply(&origin, one(full + 3));
        let _ = rx.recv().unwrap();
        mirror.apply(&origin, one(full + 4));
        let tail: Vec<Delivery> = rx.try_iter().collect();
        assert!(matches!(
            tail.last(),
            Some(Delivery::Lagged { dropped: 3 }) | Some(Delivery::Event(_))
        ));
        assert!(
            tail.iter().any(|d| matches!(d, Delivery::Lagged { .. })),
            "{tail:?}"
        );
        drop(rx);
        mirror.apply(&origin, one(full + 5));
        assert!(
            mirror.lock().subscribers.is_empty(),
            "a gone reader is forgotten"
        );
        assert_eq!(mirror.events(&id, 0, 1).unwrap().events.len(), 1);
        // the mirror keeps its bound
        for n in full + 6..=(MIRROR_EVENTS as u64 + 10) {
            mirror.apply(&origin, one(n));
        }
        assert_eq!(mirror.lock().runs[&id].events.len(), MIRROR_EVENTS);
    }

    #[test]
    fn a_followed_run_ends_and_a_stopped_node_follows_nothing() {
        let p = pair();
        let mesh = Arc::new(MeshRuntime::new());
        let relays = Arc::clone(mesh.relays());
        assert!(matches!(
            relays.follow(&mesh, p.origin.runtime_key(), p.run.clone()),
            Err(FollowError::NotActive(_))
        ));
        mesh.attach_cooperation(Arc::clone(&p.viewer));
        let missing = relays.follow(&mesh, "nobody", p.run.clone()).unwrap_err();
        assert!(
            matches!(&missing, FollowError::NotFound(why) if why.contains("0 linked")),
            "{missing}"
        );
        let started = relays
            .follow(&mesh, p.origin.runtime_key(), p.run.clone())
            .unwrap();
        assert!(started.started);
        let again = relays
            .follow(&mesh, p.origin.runtime_key(), p.run.clone())
            .unwrap();
        assert!(!again.started, "one follower per run");
        p.store.publish(&p.run, EventPayload::Started);
        p.store
            .publish(&p.run, EventPayload::Completed { output: json!(1) });
        let deadline = Instant::now() + Duration::from_secs(20);
        while relays.standing(&p.run).unwrap().following != Following::Ended {
            assert!(Instant::now() < deadline, "{:?}", relays.standing(&p.run));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(relays.mirror().cursor(&p.run), 3);
        // the same id from another runtime is refused; an ended one is followed again
        let other = ExecutionId::fresh();
        relays.mirror().apply(
            &RelayOrigin {
                runtime: "elsewhere".into(),
                node: "e".into(),
                name: String::new(),
            },
            RelayAnswer {
                execution: other.to_string(),
                origin: RelayOrigin::of(p.origin.own_card()),
                nonce: String::new(),
                ts: 0,
                snapshot: p.store.get(&p.run),
                events: Vec::new(),
                last_sequence: 0,
                more: false,
                truncated: false,
                dropped: None,
                relays: 0,
            },
        );
        let held = relays
            .follow(&mesh, p.origin.runtime_key(), other)
            .unwrap_err();
        assert!(matches!(held, FollowError::Refused(why) if why.contains("elsewhere")));
        assert!(
            relays
                .follow(&mesh, p.origin.runtime_key(), p.run.clone())
                .unwrap()
                .started
        );
        // the bound: no further run is followed while it is full of live ones, and an ended
        // follower's record makes room
        let origin = RelayOrigin::of(p.origin.own_card());
        let fillers: Vec<ExecutionId> = (0..MAX_FOLLOWED).map(|_| ExecutionId::fresh()).collect();
        {
            let mut followers = relays.followers.lock().unwrap();
            followers.clear();
            for id in &fillers {
                followers.insert(id.clone(), Arc::new(Follower::new(origin.clone())));
            }
        }
        let full = relays
            .follow(&mesh, p.origin.runtime_key(), ExecutionId::fresh())
            .unwrap_err();
        assert!(matches!(full, FollowError::Refused(why) if why.contains("MAX_FOLLOWED")));
        relays.followers.lock().unwrap()[&fillers[0]].stand(Following::Ended, None);
        assert!(
            relays
                .follow(&mesh, p.origin.runtime_key(), p.run.clone())
                .unwrap()
                .started
        );
        assert!(!relays.followers.lock().unwrap().contains_key(&fillers[0]));
        mesh.stop();
        assert!(matches!(
            relays.follow(&mesh, p.origin.runtime_key(), ExecutionId::fresh()),
            Err(FollowError::NotActive(_))
        ));
    }

    #[test]
    fn a_follower_retries_while_its_origin_is_gone_and_gives_up_on_a_run_it_never_held() {
        let p = pair();
        let mesh = MeshRuntime::new();
        let relays = Relays::default();
        let follower = Follower::new(RelayOrigin::of(p.origin.own_card()));
        // no cooperation here: it retries, and a stop ends it at the next round
        let idle = Arc::new(Follower::new(follower.origin.clone()));
        let asking = Arc::clone(&idle);
        let t = std::thread::spawn(move || {
            asking.run(
                &Relays::default(),
                &MeshRuntime::new(),
                &ExecutionId::fresh(),
            )
        });
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(idle.standing().following, Following::Retrying);
        idle.stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        mesh.attach_cooperation(Arc::clone(&p.viewer));
        follower.run(&relays, &mesh, &ExecutionId::fresh());
        let standing = follower.standing();
        assert_eq!(standing.following, Following::Refused);
        assert!(standing.detail.unwrap().contains("holds no execution"));
        // a refusal ends it at once
        *p.net.script.lock().unwrap() = Some(Box::new(|_: &Signed| {
            Ok(LinkReply::refused(RefusalCode::Untrusted, "withdrawn"))
        }));
        let refused = Follower::new(follower.origin.clone());
        refused.run(&relays, &mesh, &p.run);
        assert_eq!(refused.standing().following, Following::Refused);
        drop(p.net.script.lock().unwrap().take());
        // a quiet run keeps the follower following until it is stopped
        let live = Arc::new(Follower::new(follower.origin.clone()));
        let (l, mesh) = (Arc::clone(&live), Arc::new(mesh));
        let m = Arc::clone(&mesh);
        let run = p.run.clone();
        let t = std::thread::spawn(move || l.run(&Relays::default(), &m, &run));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(live.standing().following, Following::Following);
        live.stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
    }

    /// A node id that two linked runtimes share names no one run's origin: the follow is
    /// refused not found, listing both runtimes so the caller can name one by its key.
    #[test]
    fn a_node_with_two_linked_runtimes_is_not_followed_by_its_node_id() {
        let net = Arc::new(Net::default());
        let seed = "07".repeat(32);
        let shared = || NodeIdentity::from_seed_hex(&seed, "test").unwrap();
        let own = NodeIdentity::ephemeral().unwrap();
        let keys = vec![
            shared().public.public_key.clone(),
            own.public.public_key.clone(),
        ];
        let first = runtime(&net, "origin:1", shared(), keys.clone());
        let second = runtime(&net, "origin:2", shared(), keys.clone());
        let viewer = runtime(&net, "viewer:1", own, keys);
        viewer
            .dial(&["origin:1".into()])
            .expect("linked to the first");
        viewer
            .dial(&["origin:2".into()])
            .expect("linked to the second");
        let peers = viewer.peers();
        assert_eq!(peers.len(), 2, "two runtimes of one node");
        assert_eq!(peers[0].node, peers[1].node);
        let mesh = Arc::new(MeshRuntime::new());
        mesh.attach_cooperation(Arc::clone(&viewer));
        let e = mesh
            .relays()
            .follow(&mesh, &peers[0].node, ExecutionId::fresh())
            .unwrap_err();
        let why = match e {
            FollowError::NotFound(why) => why,
            other => panic!("not refused as not found: {other}"),
        };
        assert!(why.contains("names 2 linked runtime(s) here: "), "{why}");
        assert!(why.contains(first.runtime_key()), "{why}");
        assert!(why.contains(second.runtime_key()), "{why}");
        mesh.stop();
    }

    /// A read of a run the origin's store does not hold answers no page, at once, however
    /// long the request may wait.
    #[test]
    fn a_read_of_a_run_the_store_does_not_hold_answers_nothing_without_waiting() {
        let store = ExecutionStore::new(Limits::default());
        let started = Instant::now();
        assert!(read(&store, &ExecutionId::fresh(), 0, RELAY_WAIT).is_none());
        assert!(started.elapsed() < RELAY_WAIT, "it did not wait");
        assert_eq!(store.subscribers(), 0, "nothing was subscribed");
    }

    /// An answer filled from no page carries no event, keeps the follower's cursor as its last
    /// sequence, and says nothing more follows.
    #[test]
    fn an_answer_filled_from_no_page_carries_nothing_and_keeps_the_cursor() {
        let id = ExecutionId::fresh();
        let mut answer = RelayAnswer {
            execution: id.to_string(),
            origin: RelayOrigin {
                runtime: "n-r".into(),
                node: "n".into(),
                name: String::new(),
            },
            nonce: String::new(),
            ts: 0,
            snapshot: None,
            events: Vec::new(),
            last_sequence: 7,
            more: false,
            truncated: false,
            dropped: None,
            relays: 0,
        };
        answer.fill(None);
        assert!(answer.events.is_empty());
        assert_eq!(answer.last_sequence, 7);
        assert!(!answer.more && !answer.truncated && answer.dropped.is_none());
    }

    /// The mirror lists the runs it holds newest first: the run it first held last comes
    /// first, whatever their ids and capabilities say.
    #[test]
    fn the_mirror_lists_the_run_it_held_last_first() {
        let mirror = Mirror::default();
        let origin = RelayOrigin {
            runtime: "n-r".into(),
            node: "n".into(),
            name: "a".into(),
        };
        let store = ExecutionStore::new(Limits::default());
        let held: Vec<ExecutionId> = (0..3)
            .map(|_| {
                let id = ExecutionId::fresh();
                store.create_once(id.clone(), seed(), None).unwrap();
                let answer = RelayAnswer {
                    execution: id.to_string(),
                    origin: origin.clone(),
                    nonce: String::new(),
                    ts: 0,
                    snapshot: store.get(&id),
                    events: Vec::new(),
                    last_sequence: 0,
                    more: false,
                    truncated: false,
                    dropped: None,
                    relays: 1,
                };
                mirror.apply(&origin, answer);
                id
            })
            .collect();
        let listed: Vec<ExecutionId> = mirror.list(None).into_iter().map(|(e, _)| e.id).collect();
        let newest_first: Vec<ExecutionId> = held.into_iter().rev().collect();
        assert_eq!(listed, newest_first);
    }
}
