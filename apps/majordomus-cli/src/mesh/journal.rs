//! The cooperation journal: the one replicated record of what the runtimes of a repository
//! said to each other. Discovery ([`super::registry`]) answers "which runtimes exist";
//! the journal answers "what are they doing" — sessions, claims, handovers, reviews —
//! as signed events that every linked runtime stores, relays and folds into the same
//! state ([`super::state`]).
//!
//! The guarantees are exactly these, and the tests hold each one:
//!
//! - **Identity.** An event is written by one *stream* — one run of one runtime of one
//!   node ([`StreamId`]) — and numbered densely from 1 within it. `(stream, seq)` is the
//!   event's identity everywhere.
//! - **Authenticity end to end.** The origin signs every event with its node key; a relay
//!   forwards the bytes and vouches for nothing, so a relay cannot forge, alter or
//!   re-attribute an event.
//! - **At-least-once delivery, idempotent application.** An event received twice is a
//!   counted duplicate and changes nothing; the application order within a stream is its
//!   sequence, never the arrival order — an early arrival waits (bounded) for its gap.
//! - **No loops.** Replication is a comparison of high-water marks, not a flood: a
//!   runtime sends a peer only what the peer's marks say it lacks, so an event reaches
//!   every runtime once per link and stops.
//! - **StreamLiveness without shared clocks.** Each stream carries a beat its origin raises on
//!   every heartbeat; a mark relays the beat with how long ago the sender saw it rise.
//!   A runtime computes freshness on its own monotonic clock — no two machines' wall
//!   clocks are ever compared.
//!
//! What it does not promise: exactly-once delivery, a global order across streams beyond
//! the Lamport stamp, or consistency under partition. Two sides of a partition may both
//! act; the fold makes the result deterministic and names the conflict (ADR 0067).
//!
//! ```
//! use majordomus_cli::mesh::identity::NodeIdentity;
//! use majordomus_cli::mesh::journal::{EventBody, Journal, SessionInfo};
//! use std::sync::Arc;
//!
//! let a = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
//!     "repo".into(), None).unwrap();
//! let b = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000002",
//!     "repo".into(), None).unwrap();
//! a.append_own(EventBody::SessionOpened { info: SessionInfo::named("s1", "docs") }).unwrap();
//!
//! // replication: B tells A what it has, A answers with what B lacks, B ingests it
//! let missing = a.missing_for(&b.marks(), 1 << 20);
//! let report = b.ingest(&missing, &|_| Ok(()));
//! assert_eq!(report.accepted, 1);
//! // delivered again, it is a duplicate and nothing changes
//! assert_eq!(b.ingest(&missing, &|_| Ok(())).duplicate, 1);
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::identity::{node_id_of_key, verify, NodeIdentity};
use super::MeshError;

/// The event format version this executable writes and reads.
pub const EVENT_VERSION: u32 = 1;

/// The largest event, serialized, in bytes. A handover body is the largest payload and
/// is bounded below this.
pub const MAX_EVENT_BYTES: usize = 48 * 1024;

/// The largest handover body an event carries, in bytes.
pub const MAX_HANDOVER_BYTES: usize = 32 * 1024;

/// The most events one journal holds before dead streams are compacted away.
pub const MAX_EVENTS: usize = 20_000;

/// The most streams one journal tracks.
pub const MAX_STREAMS: usize = 1024;

/// The most out-of-order events held per stream while their gap is open.
pub const MAX_PENDING: usize = 256;

/// The most paths one claim or review names.
pub const MAX_SCOPE_PATHS: usize = 64;

/// The longest a session beat may keep its claims alive without another, in seconds: an
/// hour. A session that waits longer than that on a person has stopped as far as the mesh
/// is concerned, and a bound is what keeps one beat from holding a scope for a day.
pub const MAX_SESSION_TTL_SECONDS: u32 = 3600;

/// The longest phase a session beat carries, in bytes: one line naming what a session waits
/// on, never a log.
pub const MAX_PHASE_BYTES: usize = 160;

/// How a phase opens when it names a wait on a person — `blocked: permission dialog`,
/// `blocked: awaiting input` — rather than work (I3992).
pub const BLOCKED_PHASE_PREFIX: &str = "blocked:";

/// Whether a session beat's phase says the session waits on a person (I3992): it opens
/// with [`BLOCKED_PHASE_PREFIX`]. Such a beat is a mark and not progress — it never moves
/// the session's progress clock, so a session waiting on a dialog is still judged by the
/// last time it worked, and its exclusive claims suspend by the ttl exactly as they would
/// without the mark. A wait on anything else (`waiting on CI run 123`) is progress.
///
/// ```
/// use majordomus_cli::mesh::journal::waits_on_a_person;
/// assert!(waits_on_a_person("blocked: permission dialog"));
/// assert!(waits_on_a_person("  blocked: awaiting input (pid 42)"));
/// assert!(!waits_on_a_person("waiting on CI run 123"), "a wait on a machine is work");
/// assert!(!waits_on_a_person("unblocked: resumed"));
/// ```
pub fn waits_on_a_person(phase: &str) -> bool {
    phase.trim_start().starts_with(BLOCKED_PHASE_PREFIX)
}

/// The reason a phase gives for waiting on a person — what follows `blocked:` — or `None`
/// when the phase names work (I3992).
///
/// ```
/// use majordomus_cli::mesh::journal::blocked_reason;
/// assert_eq!(blocked_reason(Some("blocked: permission dialog")).as_deref(), Some("permission dialog"));
/// assert_eq!(blocked_reason(Some("blocked:")).as_deref(), Some("a person"), "a wait with no reason");
/// assert_eq!(blocked_reason(Some("waiting on CI run 123")), None);
/// assert_eq!(blocked_reason(None), None);
/// ```
pub fn blocked_reason(phase: Option<&str>) -> Option<String> {
    let phase = phase?.trim_start();
    if !waits_on_a_person(phase) {
        return None;
    }
    let reason = phase[BLOCKED_PHASE_PREFIX.len()..].trim();
    Some(
        if reason.is_empty() {
            "a person"
        } else {
            reason
        }
        .to_string(),
    )
}

/// The most streams one node may occupy: runtime and instance ids are free to invent, so a
/// single trusted key must not be able to fill the stream table.
pub const MAX_STREAMS_PER_NODE: usize = 64;

/// How many streams of one node make its dead streams due for compaction: three quarters of
/// [`MAX_STREAMS_PER_NODE`]. Every worktree of a machine signs with the machine's one key
/// and every server restart opens a new stream, so a machine reaches its quota by running,
/// not by misbehaving — and one node alone never reaches the journal-wide bounds that
/// otherwise start a compaction. Compacting the node at three quarters keeps the last
/// quarter free for the runs to come.
pub const NODE_COMPACTION_STREAMS: usize = MAX_STREAMS_PER_NODE * 3 / 4;

/// How long past its retention a dead stream is kept for a handover it published that nobody
/// has taken: a day. A handover is continuity meant to outlive the run that wrote it, so it
/// holds its stream longer than anything else does, but only this long: a stream held is a
/// slot of its node's quota ([`MAX_STREAMS_PER_NODE`]), and a machine whose runs each handed
/// over something nobody took would otherwise fill its quota with the dead and have every
/// later run refused. A handover somebody has taken holds nothing. One that lapses is still
/// its author's record, and publishing it again offers it again under the same id.
///
/// The day is counted twice, and either count lapses the offer: on this runtime's clock,
/// from when it last heard the stream or loaded it, and on the author's, from the signed
/// time the handover was published. The first alone restarts with every server: on
/// 2026-10-19 a stream dead for five days, holding 18 521 events for two untaken handovers,
/// was reloaded by every restart as freshly learned and never lapsed anywhere (I2825).
pub const HANDOVER_RETENTION: Duration = Duration::from_secs(24 * 60 * 60);

/// The most bytes of the journal file a reload reads: 64 MiB.
///
/// The journal holds at most [`MAX_EVENTS`] events in memory, and compaction rewrites the
/// file from what it holds, so a file kept by this executable stays far below the bound. A
/// file beyond it was written by something else, or grew while compaction could not
/// replace it; reading it whole would put an unbounded file into memory before a single
/// bound is checked. A reload reads the first `MAX_RELOAD_BYTES` up to the last whole
/// line, and the rest is left on disk, counted in [`JournalTallies::unread_bytes`] and
/// named by `mesh doctor` — never dropped in silence, and kept by compaction.
pub const MAX_RELOAD_BYTES: u64 = 64 * 1024 * 1024;

/// The most events (held and pending) one node may occupy.
pub const MAX_EVENTS_PER_NODE: usize = 20_000;

/// How many events of one node make its dead streams due for compaction: three quarters of
/// [`MAX_EVENTS_PER_NODE`], for the reason [`NODE_COMPACTION_STREAMS`] gives for streams.
/// The journal-wide bound ([`MAX_EVENTS`]) is no larger than one node's quota, so a node
/// alone fills its quota before the journal is over its bound: past the quota every event
/// of that node is refused, a release among them, and without this nothing would ever
/// compact the dead streams that fill it (I2825).
pub const NODE_COMPACTION_EVENTS: usize = MAX_EVENTS_PER_NODE * 3 / 4;

/// The most out-of-order events the whole journal holds at once.
pub const MAX_PENDING_TOTAL: usize = 4096;

/// The byte budget of a journal whose memory is not declared and not limited: a local node.
/// [`MAX_EVENTS`] events of up to [`MAX_EVENT_BYTES`] each would be about 940 MiB, more than
/// a small hosted instance has (I4934); the budget bounds what is held by its bytes as well.
pub const DEFAULT_JOURNAL_BYTE_BUDGET: usize = 256 * 1024 * 1024;

/// The smallest byte budget a declared memory can give: room for a few hundred events of the
/// largest size, so that a tiny declaration still leaves a working journal.
pub const MIN_JOURNAL_BYTE_BUDGET: usize = 256 * MAX_EVENT_BYTES;

/// The share of an instance's memory the journal may hold: one part in this many. The rest
/// is the executable, its server, its folds and copies of what the journal holds.
pub const JOURNAL_MEMORY_SHARE: u64 = 4;

/// The environment variable that declares the memory of the instance a runtime serves on,
/// in MiB: what a deployment's `resources.memory_mb` declares. Without it the instance's
/// cgroup memory limit is read, and without either the journal is a local node's.
pub const MEMORY_MB_ENV: &str = "MAJORDOMUS_MEMORY_MB";

/// The cgroup files that hold the memory limit the platform enforces on this process: v2,
/// then v1. A limit of `max` (or a v1 limit as large as the machine) is no limit.
const CGROUP_MEMORY_LIMITS: [&str; 2] = [
    "/sys/fs/cgroup/memory.max",
    "/sys/fs/cgroup/memory/memory.limit_in_bytes",
];

/// The memory in bytes an instance has, from its declaration (`declared`, MiB, the value of
/// [`MEMORY_MB_ENV`]) or, when that is absent or not a positive number, from the cgroup
/// limits read (`limits`, in the order of preference). `None` when nothing declares or
/// limits it.
///
/// ```
/// use majordomus_cli::mesh::journal::memory_bytes_from;
/// assert_eq!(memory_bytes_from(Some("256"), &[]), Some(256 << 20));
/// assert_eq!(memory_bytes_from(Some("x"), &[Some("1048576\n".into())]), Some(1 << 20));
/// assert_eq!(memory_bytes_from(None, &[Some("max\n".into()), None]), None);
/// ```
pub fn memory_bytes_from(declared: Option<&str>, limits: &[Option<String>]) -> Option<u64> {
    let declared = declared
        .and_then(|mb| mb.trim().parse::<u64>().ok())
        .filter(|mb| *mb > 0)
        .map(|mb| mb.saturating_mul(1 << 20));
    declared.or_else(|| {
        limits
            .iter()
            .flatten()
            .find_map(|limit| limit.trim().parse::<u64>().ok().filter(|b| *b > 0))
    })
}

/// The byte budget a journal gets on an instance of `memory` bytes: a
/// [`JOURNAL_MEMORY_SHARE`] part of it, no less than [`MIN_JOURNAL_BYTE_BUDGET`] and no more
/// than [`DEFAULT_JOURNAL_BYTE_BUDGET`]; the default when the memory is unknown.
///
/// ```
/// use majordomus_cli::mesh::journal::{byte_budget_for, DEFAULT_JOURNAL_BYTE_BUDGET};
/// // the hosted hub's declaration: 256 MiB of memory, a 64 MiB journal
/// assert_eq!(byte_budget_for(Some(256 << 20)), 64 << 20);
/// assert_eq!(byte_budget_for(None), DEFAULT_JOURNAL_BYTE_BUDGET);
/// ```
pub fn byte_budget_for(memory: Option<u64>) -> usize {
    match memory {
        None => DEFAULT_JOURNAL_BYTE_BUDGET,
        Some(bytes) => usize::try_from(bytes / JOURNAL_MEMORY_SHARE)
            .unwrap_or(usize::MAX)
            .clamp(MIN_JOURNAL_BYTE_BUDGET, DEFAULT_JOURNAL_BYTE_BUDGET),
    }
}

/// The byte budget of a journal opened in this process: [`byte_budget_for`] the memory
/// [`MEMORY_MB_ENV`] declares, or the cgroup limits.
pub fn byte_budget_of_this_instance() -> usize {
    let declared = std::env::var(MEMORY_MB_ENV).ok();
    let limits = CGROUP_MEMORY_LIMITS.map(|path| std::fs::read_to_string(path).ok());
    byte_budget_for(memory_bytes_from(declared.as_deref(), &limits))
}

/// The bytes one event occupies in the journal's budget: its serialized length.
fn held_size(event: &MeshEvent) -> usize {
    serde_json::to_vec(event)
        .map(|b| b.len())
        .unwrap_or(usize::MAX)
}

/// How far ahead of this runtime's Lamport clock a received event's stamp may be: 2^32.
///
/// A Lamport stamp is what its writer says about itself, and every receiver raises its own
/// clock to the highest stamp it stores. Unbounded, one event from a trusted key stamped
/// near `u64::MAX` would drag every clock in the mesh to the end of its range in a single
/// round, after which every event written anywhere carries the same saturated stamp and the
/// fold no longer orders them causally. A legitimate stamp is never further ahead than the
/// number of events written in the repository's whole history — each event rises one above
/// what its writer had seen — so the bound is far above anything a real mesh reaches, a
/// fresh runtime joining at clock zero included. What it changes is the cost of the attack:
/// the clock rises at most this much per event stored, so exhausting it takes 2^32 signed,
/// stored events rather than one. An event past the bound is refused
/// [`Rejection::ClockAhead`], on arrival and from a reloaded file alike.
///
/// ```
/// use std::sync::Arc;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::journal::{EventBody, Journal, Rejection, MAX_LAMPORT_LEAD};
///
/// let writer = Arc::new(NodeIdentity::ephemeral().unwrap());
/// let a = Journal::open(Arc::clone(&writer), "0000000000000001", "repo".into(), None).unwrap();
/// let b = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000002",
///     "repo".into(), None).unwrap();
/// let mut event = a.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
///
/// // signed by a key B trusts, and stamped further ahead of B's clock than the bound allows
/// event.lamport = MAX_LAMPORT_LEAD + 1;
/// event.sig = writer.sign(&event.signing_bytes());
/// let report = b.ingest(&[event.clone()], &|_| Ok(()));
/// assert_eq!(report.rejected[&Rejection::ClockAhead], 1);
/// assert_eq!(b.tallies().lamport, 0, "and B's clock did not move");
///
/// // exactly at the bound it is an ordinary event
/// event.lamport = MAX_LAMPORT_LEAD;
/// event.sig = writer.sign(&event.signing_bytes());
/// assert_eq!(b.ingest(&[event], &|_| Ok(())).accepted, 1);
/// ```
pub const MAX_LAMPORT_LEAD: u64 = 1 << 32;

/// The domain separator of an event signature: a signature over an event can never be
/// replayed as a signature over an advertisement or a link message.
const SIGNING_DOMAIN: &[u8] = b"majordomus-mesh-event/v1\n";

/// One stream: a run of one runtime of one node. `<node 32 hex>-<runtime 16 hex>-<instance
/// 16 hex>`. The node is the machine's key, the runtime is one checkout's server on that
/// machine, the instance is one process run of that server — so two worktrees on one
/// machine are two streams, and a restart is a new stream of the same runtime.
///
/// Numbering events within a stream rather than globally is what makes replication cheap
/// and unambiguous: a gap in one stream is visible without coordinating with anyone, and
/// `(stream, seq)` identifies an event on every machine that holds it.
///
/// ```
/// use majordomus_cli::mesh::journal::StreamId;
///
/// let id = StreamId::new(&"a".repeat(32), &"b".repeat(16), &"c".repeat(16)).unwrap();
/// assert_eq!(id.node(), "a".repeat(32));
/// assert_eq!(id.runtime(), "b".repeat(16));
///
/// // a restart is a new stream, and the same runtime
/// let after = StreamId::new(&"a".repeat(32), &"b".repeat(16), &"d".repeat(16)).unwrap();
/// assert_ne!(after, id);
/// assert_eq!(after.runtime_key(), id.runtime_key());
/// ```
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
pub struct StreamId(String);

/// A stream id off the wire is parsed, never trusted: every accessor slices at fixed
/// widths, so an unparsed id would be a panic waiting in a peer's marks.
impl TryFrom<String> for StreamId {
    type Error = String;
    fn try_from(text: String) -> Result<Self, Self::Error> {
        StreamId::parse(&text).ok_or_else(|| format!("'{text}' is not a stream id"))
    }
}

impl From<StreamId> for String {
    fn from(id: StreamId) -> String {
        id.0
    }
}

impl StreamId {
    /// A stream id from its three parts; `None` unless each is lowercase hex of its width.
    ///
    /// The widths are checked here rather than trusted, because every accessor slices the
    /// text at fixed offsets: an id built from a part of the wrong length would be a panic
    /// waiting in a peer's marks, and the parts often come from another machine.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::StreamId;
    ///
    /// assert!(StreamId::new(&"a".repeat(32), &"b".repeat(16), &"c".repeat(16)).is_some());
    /// assert!(StreamId::new("short", &"b".repeat(16), &"c".repeat(16)).is_none());
    /// assert!(StreamId::new(&"A".repeat(32), &"b".repeat(16), &"c".repeat(16)).is_none(),
    ///     "one spelling only: lowercase hex");
    /// ```
    pub fn new(node: &str, runtime: &str, instance: &str) -> Option<Self> {
        Self::parse(&format!("{node}-{runtime}-{instance}"))
    }

    /// Parse a stream id, refusing anything that is not exactly the three hex parts.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::StreamId;
    /// assert!(StreamId::parse("nope").is_none());
    /// let id = format!("{}-{}-{}", "a".repeat(32), "b".repeat(16), "c".repeat(16));
    /// assert_eq!(StreamId::parse(&id).unwrap().runtime_key(), format!("{}-{}", "a".repeat(32), "b".repeat(16)));
    /// ```
    pub fn parse(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.split('-').collect();
        let ok = parts.len() == 3
            && parts[0].len() == 32
            && parts[1].len() == 16
            && parts[2].len() == 16
            && parts.iter().all(|p| {
                p.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            });
        ok.then(|| StreamId(text.to_string()))
    }

    /// The node (machine key digest) part: which machine's key signs everything this
    /// stream carries. Two streams that share a node are two servers of one machine, and
    /// the per-node bounds of the journal are counted against this.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::StreamId;
    ///
    /// let id = StreamId::new(&"a".repeat(32), &"b".repeat(16), &"c".repeat(16)).unwrap();
    /// let sibling = StreamId::new(&"a".repeat(32), &"e".repeat(16), &"f".repeat(16)).unwrap();
    /// assert_eq!(id.node(), sibling.node(), "two runtimes of one machine");
    /// assert_ne!(id.runtime_key(), sibling.runtime_key());
    /// ```
    pub fn node(&self) -> &str {
        &self.0[..32]
    }

    /// The runtime part: which server of that machine — one per checkout — so two
    /// worktrees of one clone are told apart and can claim against each other.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::StreamId;
    ///
    /// let id = StreamId::new(&"a".repeat(32), &"b".repeat(16), &"c".repeat(16)).unwrap();
    /// assert_eq!(id.runtime(), "b".repeat(16));
    /// assert_eq!(id.runtime_key(), format!("{}-{}", id.node(), id.runtime()));
    /// ```
    pub fn runtime(&self) -> &str {
        &self.0[33..49]
    }

    /// The instance part: which run of that server. It is what makes a restart visible —
    /// the same runtime with a new instance has a fresh sequence, so a peer knows to say
    /// hello again rather than resume a link whose counters no longer mean anything.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::StreamId;
    ///
    /// let before = StreamId::new(&"a".repeat(32), &"b".repeat(16), &"c".repeat(16)).unwrap();
    /// let after = StreamId::new(&"a".repeat(32), &"b".repeat(16), &"d".repeat(16)).unwrap();
    /// assert_ne!(before.instance(), after.instance(), "a restart is a new run");
    /// assert_eq!(before.runtime(), after.runtime(), "of the same server");
    /// ```
    pub fn instance(&self) -> &str {
        &self.0[50..66]
    }

    /// `<node>-<runtime>`: the durable identity of a runtime across its restarts. It is
    /// what the peer table, a claim key and `mesh peer` are all keyed by, because a worker
    /// cares which server it is talking to and not which run of it.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::StreamId;
    ///
    /// let before = StreamId::new(&"a".repeat(32), &"b".repeat(16), &"c".repeat(16)).unwrap();
    /// let after = StreamId::new(&"a".repeat(32), &"b".repeat(16), &"d".repeat(16)).unwrap();
    /// assert_eq!(before.runtime_key(), after.runtime_key(), "one peer, two runs");
    /// assert_eq!(before.runtime_key().len(), 49);
    /// ```
    pub fn runtime_key(&self) -> String {
        self.0[..49].to_string()
    }

    /// The id as text, in the one spelling every surface carries: a map key, a mark, a
    /// claim's prefix and a log line all print this, so an id read anywhere can be compared
    /// with an id read anywhere else.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for StreamId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a session tells the mesh about itself. Every field is a public fact about work in
/// progress; none is a path on the author's disk, a secret or a credential.
///
/// Almost everything here is optional, and that is the design: a session says what it
/// knows, and a field it leaves out is omitted rather than carried empty, so a reader can
/// tell "no task" from "a task called nothing". Opening the same session id again replaces
/// this record, which is how a session that learns its branch later tells the mesh.
///
/// ```
/// use majordomus_cli::mesh::journal::SessionInfo;
///
/// let mut info = SessionInfo::named("s1", "claude-code");
/// assert_eq!(info.task, None);
/// assert!(serde_json::to_value(&info).unwrap().get("task").is_none(), "unsaid, not empty");
///
/// info.branch = Some("feature/mesh-cooperation".into());
/// assert_eq!(serde_json::to_value(&info).unwrap()["branch"], "feature/mesh-cooperation");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionInfo {
    /// The session's id within its stream.
    pub session: String,
    /// The client: `claude-code`, `codex`, `cli`, ...
    pub client: String,
    /// The worker's own name for itself, when it gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker: Option<String>,
    /// What the session says it is doing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<String>,
    /// The task id (`t-...`) the session works under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// The issue (`I0001`, `#184`) the work belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// The milestone the work belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<String>,
    /// The checkout id (a digest, never a path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
    /// The branch checked out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The commit checked out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// Whether the working tree had uncommitted changes when this was said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dirty: Option<bool>,
    /// The context revision the session works from (a digest the context compiler names).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// The client process the session belongs to, on the machine of the runtime holding it.
    /// A client that crashes never says goodbye, so this is what lets that runtime close the
    /// session for it once the process is gone (I3810).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_pid: Option<u32>,
    /// When that process started, as the machine's process table reports it. Compared only
    /// for equality and only on that machine, so a pid the system handed to another process
    /// is never taken for the client, and no two clocks are ever compared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_started: Option<String>,
}

impl SessionInfo {
    /// A session with only an id and a client: what a test or an example needs. The two
    /// arguments are the two facts a session cannot be without — something to refer to it
    /// by, and what kind of worker it is — and everything else is filled in afterwards by
    /// whoever knows it.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::SessionInfo;
    ///
    /// let info = SessionInfo::named("s1", "codex");
    /// assert_eq!((info.session.as_str(), info.client.as_str()), ("s1", "codex"));
    /// assert_eq!(info.worker, None, "the rest is the session's to say later");
    /// ```
    pub fn named(session: &str, client: &str) -> Self {
        SessionInfo {
            session: session.into(),
            client: client.into(),
            ..SessionInfo::default()
        }
    }
}

/// Whether a claim excludes others or only tells them. Both are useful and they answer
/// different questions: an exclusive claim is a worker saying "do not edit this while I
/// am", an advisory one is saying "I am here". Exclusive is the default because a claim
/// taken without a thought about the mode is a claim somebody expects to be respected.
///
/// ```
/// use majordomus_cli::mesh::journal::ClaimMode;
///
/// assert_eq!(ClaimMode::default(), ClaimMode::Exclusive);
/// assert_eq!(serde_json::to_value(ClaimMode::Advisory).unwrap(), serde_json::json!("advisory"));
/// ```
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ClaimMode {
    /// Exclusive: a second exclusive claim meeting this scope is refused while this one
    /// lives, on every runtime that knows of it.
    #[default]
    Exclusive,
    /// Advisory: an announcement, like the peer board's. Overlaps are reported, never
    /// refused.
    Advisory,
}

/// A handover as the mesh carries it: the record's facts and its body, bounded.
///
/// What travels is the writing, plus the few facts that let a receiver file it — the task,
/// the issue, the branch, the commit. No path of the author's disk is among them, because
/// the checkout that reads this is somewhere else and a path from another machine is at
/// best noise. Identity is the digest of the body, so a handover published twice by a
/// retry or by two runtimes is one handover everywhere.
///
/// ```
/// use majordomus_cli::mesh::journal::HandoverBody;
///
/// let body = "# Objective\nship the mesh\n".to_string();
/// let handover = HandoverBody {
///     id: HandoverBody::digest_of(&body),
///     task: Some("t-1".into()),
///     issue: Some("#184".into()),
///     milestone: None,
///     branch: Some("feature/mesh-cooperation".into()),
///     head: None,
///     created_at: None,
///     name: None,
///     body,
/// };
/// assert_eq!(handover.id, HandoverBody::digest_of(&handover.body));
///
/// let wire = serde_json::to_value(&handover).unwrap();
/// assert!(wire.get("milestone").is_none(), "what it does not say is omitted");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HandoverBody {
    /// The content digest (32 hex): the same handover published twice is one handover.
    pub id: String,
    /// The task the handover closes or continues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// The issue it belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// The milestone it belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<String>,
    /// The branch it was written on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The commit it was written at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// When it was written, RFC 3339, as its author's clock said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    /// The record's file name at its origin, informational.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The Markdown body (`# Objective`, `# Current State`, `# Next Action`, ...).
    pub body: String,
}

impl HandoverBody {
    /// The content digest a handover body is identified by. Identifying a handover by what
    /// it says rather than by who published it is what makes publication idempotent across
    /// the mesh: a retry, a relay and a second publisher all produce the same id, and the
    /// fold keeps one handover with one list of consumers.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::HandoverBody;
    ///
    /// let body = "# Objective\nship\n";
    /// assert_eq!(HandoverBody::digest_of(body).len(), 32);
    /// assert_eq!(HandoverBody::digest_of(body), HandoverBody::digest_of(body));
    /// assert_ne!(HandoverBody::digest_of(body), HandoverBody::digest_of("# Objective\nwait\n"));
    /// ```
    pub fn digest_of(body: &str) -> String {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(body.as_bytes());
        digest.iter().take(16).map(|b| format!("{b:02x}")).collect()
    }
}

/// What an event says. One vocabulary for every runtime; an event of a kind this
/// executable does not know is stored and relayed but not interpreted, so a newer peer
/// never breaks an older one's replication.
///
/// The vocabulary is small on purpose: everything the mesh coordinates is a session, a
/// claim, a handover or a review, a node's offer of the build cache it serves (ADR 0157
/// agreed that one, I2671), and a typed coordination record (the owner's decision of
/// 2026-11-20, I4665); an event that would need another kind is a feature that has not been
/// agreed. The `kind` tag is what goes on the wire, so it is protocol —
/// two executables of different ages read the same word for the same event.
///
/// ```
/// use majordomus_cli::mesh::journal::{EventBody, SessionInfo, KNOWN_KINDS};
///
/// let opened = EventBody::SessionOpened { info: SessionInfo::named("s1", "cli") };
/// assert_eq!(opened.kind(), "session_opened");
/// assert!(KNOWN_KINDS.contains(&opened.kind()));
/// assert_eq!(serde_json::to_value(&opened).unwrap()["kind"], "session_opened");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventBody {
    /// A session began, or said something new about itself (the latest wins).
    SessionOpened {
        /// The session.
        info: SessionInfo,
    },
    /// A session ended. Its claims end with it.
    SessionClosed {
        /// The session id within the stream.
        session: String,
    },
    /// A session made progress, and its exclusive claims keep excluding for `ttl_seconds`
    /// more on the clock of whoever reads this (I3990).
    ///
    /// The runtime's own beat proves the runtime is alive, and nothing more: a worker stuck
    /// on a permission dialog, hung or crashed behind a live server kept every exclusive
    /// claim it held for as long as that server ran — the 5d executor held the integration
    /// lease for hours and never answered (2026-10-22). A session beat is the second layer:
    /// written only while the holder does real work — an MCP request other than `ping`, an
    /// announcement, a claim, or an explicit `mesh beat` from a long-running process that
    /// says what it is waiting on — it lets every runtime suspend the exclusive claims of a
    /// session that stopped. It is aged on the reader's monotonic clock from the moment the
    /// reader stored it, like a stream's beat, so no two wall clocks are compared.
    /// `ttl_seconds` 0 says "judge me by the stream alone", which is how a session that
    /// never beat is judged; this executable never writes it, because a beat that turns the
    /// rule off in silence is the 5d incident again. A runtime older than the kind stores
    /// and relays it opaque and keeps judging by the stream.
    SessionBeat {
        /// The session id within the stream.
        session: String,
        /// Seconds the session's claims live past this beat without another; 0 for none.
        ttl_seconds: u32,
        /// What the session is doing, when it said: `waiting on CI run 123`, `holding the
        /// build lock`. A phase is progress too — a process that waits on something
        /// outside itself is working — and every surface shows it beside the session. The
        /// one exception is a wait on a person (`blocked: permission dialog`, see
        /// [`waits_on_a_person`]): a mark that moves no progress clock (I3992).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        phase: Option<String>,
    },
    /// A session claimed a scope.
    ClaimAcquired {
        /// The claim id within the stream.
        claim: String,
        /// The holding session within the stream.
        session: String,
        /// Repository-relative paths.
        scope: Vec<String>,
        /// What the claim is for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        intent: Option<String>,
        /// Exclusive or advisory.
        #[serde(default)]
        mode: ClaimMode,
        /// The issue the claim is for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        issue: Option<String>,
    },
    /// A claim was released by its holder.
    ClaimReleased {
        /// The claim id within the stream.
        claim: String,
        /// Why its runtime released it, when the runtime and not the session decided: a
        /// suspended exclusive claim whose scope another session was admitted to while it
        /// was silent is released at its holder's next beat rather than re-armed, so two
        /// sessions never both hold one scope (I3990). A runtime older than the field reads
        /// the release without it, which is all it needs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// A handover was published for other runtimes to consume.
    HandoverPublished {
        /// The handover.
        handover: HandoverBody,
    },
    /// A session consumed a handover (on any runtime).
    HandoverConsumed {
        /// The handover's content digest.
        handover: String,
        /// The consuming session within the stream.
        session: String,
    },
    /// A session asked for a review.
    ReviewRequested {
        /// The review id within the stream.
        review: String,
        /// The requesting session within the stream.
        session: String,
        /// What is to be reviewed: a branch, a commit, a pull request.
        subject: String,
        /// Paths the review covers.
        #[serde(default)]
        scope: Vec<String>,
        /// The issue.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        issue: Option<String>,
        /// The runtime asked (`<node>-<runtime>`), when one was.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reviewer: Option<String>,
        /// What the reviewer needs beyond the subject line: the evidence, the commands, the
        /// question. Up to [`REVIEW_BODY_MAX`] bytes. A runtime older than the field reads
        /// the request without it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<String>,
    },
    /// A session answered a review request (on any runtime).
    ReviewAnswered {
        /// The request: `<stream>/<review>`.
        request: String,
        /// The answering session within the stream.
        session: String,
        /// `approved`, `changes_requested`, `commented`.
        verdict: String,
        /// The answer's note.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// The runtime that asked for a review ended its request: done, void, or superseded.
    /// Only the asking runtime writes it — from any of its sessions — so it is never a
    /// verdict; its note is the requester's own result, shown with the request.
    ReviewWithdrawn {
        /// The request: `<stream>/<review>`.
        request: String,
        /// The withdrawing session within the stream.
        session: String,
        /// The requester's result or reason, up to [`REVIEW_BODY_MAX`] bytes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// A node offers the build cache it serves, its own probe having found the store healthy
    /// (ADR 0157 decision 2). Fresh while the writing stream beats within the offer's
    /// lifetime; read by `mesh::build_cache::offer`, not folded.
    BuildCacheOffered {
        /// The offer.
        offer: BuildCacheOffer,
    },
    /// The node's offer ended: its probe stopped passing, or it no longer serves a store.
    BuildCacheWithdrawn {
        /// Why, from a fixed vocabulary: one line, never a path or an endpoint.
        reason: String,
    },
    /// A build host observed its own guard, every five minutes (I4343): whether
    /// disk-guard.timer is active, the ballast is present, its state is fresh and every
    /// declared drop-in and tenant bound holds. Not folded; read by `mesh events` and
    /// `monitor` as the host's latest word on itself.
    BuildHostObserved {
        /// Every item checked.
        ok: bool,
        /// What is missing or over its bound, one line each; empty when `ok`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        failing: Vec<String>,
    },
    /// A session wrote a typed coordination record, or a revision of its own (I4665): an
    /// observation, hypothesis, plan, decision, blocker, handoff or outcome about a task and
    /// a scope, with its sources, its revision and the record it supersedes. The owner
    /// decided on 2026-11-20 that these records live here, in the journal, and nowhere else.
    /// Its author is the event's stream and the session within it; the fold
    /// (`mesh::records`) applies a revision only from that author, in order. A runtime older
    /// than the kind stores and relays it opaque, as it does every kind it does not know.
    RecordWritten {
        /// The record at this revision.
        record: crate::mesh::records::RecordBody,
    },
}

/// The longest lifetime a build-cache offer may state, in seconds: an hour. An offer lives
/// past its runtime's last beat for at most its lifetime, and the runtime writes the
/// cooperation expiry there, so anything longer is a record nobody should keep believing.
pub const BUILD_CACHE_LIFETIME_MAX: u64 = 3600;

/// A node's offer of the build cache it serves, as the journal carries it (ADR 0157 decision
/// 2, I2671): what a client needs to reach the store and rank it, and how long past its
/// runtime's last beat it holds. No field holds a credential, and the endpoint is a scheme
/// and an address alone, so none can ride in it.
///
/// ```
/// use majordomus_cli::mesh::build_cache::Scope;
/// use majordomus_cli::mesh::journal::BuildCacheOffer;
///
/// let offer = BuildCacheOffer { protocol: "s3".into(), provider: "minio".into(),
///     scope: Scope::Lan, endpoint: "http://192.0.2.10:9000".into(),
///     bucket: "majordomus-build-cache".into(), priority: 0, headroom_gib: None,
///     lifetime_seconds: 30 };
/// assert!(offer.validate().is_ok());
/// // user information is where a key would ride: refused before anything is signed
/// let smuggled = BuildCacheOffer { endpoint: "http://k:s@192.0.2.10:9000".into(), ..offer };
/// assert!(smuggled.validate().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BuildCacheOffer {
    /// The protocol the store speaks (`s3`).
    pub protocol: String,
    /// What serves it (`minio`, `garage`, ...): data, not a code path.
    pub provider: String,
    /// How far the endpoint is meant to be reached.
    pub scope: super::build_cache::Scope,
    /// `http://` or `https://` and an address: no user information, path, query or fragment.
    pub endpoint: String,
    /// The bucket, by S3's naming rules.
    pub bucket: String,
    /// The node's preference, higher first.
    #[serde(default)]
    pub priority: i32,
    /// Free space on the store's data path, in GiB, when the node said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headroom_gib: Option<u64>,
    /// How long past its runtime's last beat the offer holds, in seconds: 1 to
    /// [`BUILD_CACHE_LIFETIME_MAX`].
    pub lifetime_seconds: u64,
}

impl BuildCacheOffer {
    /// Check the offer's bounds. A refusal names the field and the rule, never the value: a
    /// value refused here may be a credential somebody put in the wrong place.
    ///
    /// ```
    /// use majordomus_cli::mesh::build_cache::Scope;
    /// use majordomus_cli::mesh::journal::BuildCacheOffer;
    ///
    /// let offer = BuildCacheOffer { protocol: "s3".into(), provider: "minio".into(),
    ///     scope: Scope::Mesh, endpoint: "https://[2001:db8::1]:9000".into(),
    ///     bucket: "build.cache-1".into(), priority: 5, headroom_gib: Some(9),
    ///     lifetime_seconds: 30 };
    /// assert!(offer.validate().is_ok());
    /// let queried = BuildCacheOffer { endpoint: "http://192.0.2.1:9000/?X-Amz-Signature=s".into(),
    ///     ..offer.clone() };
    /// assert!(!queried.validate().unwrap_err().contains("Signature"));
    /// let forever = BuildCacheOffer { lifetime_seconds: 0, ..offer };
    /// assert!(forever.validate().is_err());
    /// ```
    pub fn validate(&self) -> Result<(), String> {
        let word = |name: &str, value: &str, max: usize| {
            let ok = !value.is_empty()
                && value.len() <= max
                && value
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            if ok {
                Ok(())
            } else {
                Err(format!("{name} is not 1-{max} of [a-z0-9-]"))
            }
        };
        word("protocol", &self.protocol, 16)?;
        word("provider", &self.provider, 32)?;
        let address = self
            .endpoint
            .strip_prefix("http://")
            .or_else(|| self.endpoint.strip_prefix("https://"));
        let addressed = self.endpoint.len() <= 256
            && address.is_some_and(|a| {
                !a.is_empty()
                    && a.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b))
            });
        if !addressed {
            return Err(
                "the endpoint is not http:// or https:// and an address alone \
                 (no user information, path, query or fragment)"
                    .into(),
            );
        }
        let b = self.bucket.as_bytes();
        let named = (3..=63).contains(&b.len())
            && b.iter()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b".-".contains(c))
            && b[0].is_ascii_alphanumeric()
            && b[b.len() - 1].is_ascii_alphanumeric();
        if !named {
            return Err(
                "the bucket is not 3-63 of [a-z0-9.-], beginning and ending with a \
                 letter or a digit"
                    .into(),
            );
        }
        if !(1..=BUILD_CACHE_LIFETIME_MAX).contains(&self.lifetime_seconds) {
            return Err(format!(
                "a lifetime of {} s is not 1-{BUILD_CACHE_LIFETIME_MAX}",
                self.lifetime_seconds
            ));
        }
        Ok(())
    }
}

/// The most a review request's body, or a requester's result note, carries: room for the
/// evidence a reviewer needs without a second channel, and far under the link's bound.
pub const REVIEW_BODY_MAX: usize = 8 * 1024;

/// The event kinds this executable interprets: the cooperation fold reads the first nine
/// and `record_written` (I4665), `mesh::build_cache::offer` the build-cache two. An event
/// naming another kind is stored and relayed, never interpreted.
pub const KNOWN_KINDS: &[&str] = &[
    "session_opened",
    "session_closed",
    "session_beat",
    "claim_acquired",
    "claim_released",
    "handover_published",
    "handover_consumed",
    "review_requested",
    "review_answered",
    "review_withdrawn",
    "build_cache_offered",
    "build_cache_withdrawn",
    "build_host_observed",
    "record_written",
];

impl EventBody {
    /// The kind's wire word: the same snake-case spelling the serialized event carries, so
    /// a counter, a log line and a peer's JSON all name an event the same way. It is
    /// written out rather than derived from the variant name, because the word is protocol
    /// and renaming a variant must not change what another runtime reads.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::{EventBody, KNOWN_KINDS};
    ///
    /// let released = EventBody::ClaimReleased { claim: "c1".into(), reason: None };
    /// assert_eq!(released.kind(), "claim_released");
    /// assert_eq!(serde_json::to_value(&released).unwrap()["kind"], released.kind());
    /// assert!(KNOWN_KINDS.contains(&released.kind()));
    /// ```
    pub fn kind(&self) -> &'static str {
        match self {
            EventBody::SessionOpened { .. } => "session_opened",
            EventBody::SessionClosed { .. } => "session_closed",
            EventBody::SessionBeat { .. } => "session_beat",
            EventBody::ClaimAcquired { .. } => "claim_acquired",
            EventBody::ClaimReleased { .. } => "claim_released",
            EventBody::HandoverPublished { .. } => "handover_published",
            EventBody::HandoverConsumed { .. } => "handover_consumed",
            EventBody::ReviewRequested { .. } => "review_requested",
            EventBody::ReviewAnswered { .. } => "review_answered",
            EventBody::ReviewWithdrawn { .. } => "review_withdrawn",
            EventBody::BuildCacheOffered { .. } => "build_cache_offered",
            EventBody::BuildCacheWithdrawn { .. } => "build_cache_withdrawn",
            EventBody::BuildHostObserved { .. } => "build_host_observed",
            EventBody::RecordWritten { .. } => "record_written",
        }
    }

    /// Check the body's bounds: short identifiers, repository-relative scopes, a bounded
    /// handover. A body out of bounds is refused before it is signed or stored.
    ///
    /// It runs on both sides: on the writer, so a runtime never signs something its peers
    /// will refuse, and on the reader, so nothing a peer sends is stored unchecked. The
    /// bounds are not arbitrary — a scope must be repository-relative because a claim over
    /// `/etc` means nothing on another machine, a handover's id must be the digest of its
    /// body or identity would be forgeable, and the fields that become front matter where
    /// a handover is consumed must be single lines.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::{EventBody, HandoverBody, SessionInfo};
    ///
    /// assert!(EventBody::SessionOpened { info: SessionInfo::named("s1", "cli") }.validate().is_ok());
    ///
    /// // a scope that is not repository-relative is refused
    /// let escaping = EventBody::ClaimAcquired { claim: "c1".into(), session: "s1".into(),
    ///     scope: vec!["../../etc".into()], intent: None, mode: Default::default(), issue: None };
    /// assert!(escaping.validate().is_err());
    ///
    /// // and a handover whose id is not the digest of its body is not that handover
    /// let body = "# Objective\nship\n".to_string();
    /// let lying = EventBody::HandoverPublished { handover: HandoverBody {
    ///     id: HandoverBody::digest_of("something else"), task: None, issue: None,
    ///     milestone: None, branch: None, head: None, created_at: None, name: None, body } };
    /// assert!(lying.validate().is_err());
    /// ```
    pub fn validate(&self) -> Result<(), String> {
        match self {
            EventBody::SessionOpened { info } => {
                ident("session", &info.session)?;
                text("client", &info.client, 64)?;
                for (name, value, max) in [
                    ("worker", &info.worker, 128),
                    ("intent", &info.intent, 512),
                    ("task", &info.task, 64),
                    ("issue", &info.issue, 64),
                    ("milestone", &info.milestone, 64),
                    ("checkout", &info.checkout, 64),
                    ("branch", &info.branch, 256),
                    ("head", &info.head, 64),
                    ("context", &info.context, 128),
                ] {
                    if let Some(v) = value {
                        line(name, v, max)?;
                    }
                }
                Ok(())
            }
            EventBody::SessionClosed { session } => ident("session", session),
            EventBody::SessionBeat {
                session,
                ttl_seconds,
                phase,
            } => {
                ident("session", session)?;
                if *ttl_seconds > MAX_SESSION_TTL_SECONDS {
                    return Err(format!(
                        "a session beat ttl of {ttl_seconds} s exceeds {MAX_SESSION_TTL_SECONDS}"
                    ));
                }
                if let Some(v) = phase {
                    line("phase", v, MAX_PHASE_BYTES)?;
                }
                Ok(())
            }
            EventBody::ClaimAcquired {
                claim,
                session,
                scope,
                intent,
                issue,
                ..
            } => {
                ident("claim", claim)?;
                ident("session", session)?;
                paths(scope, true)?;
                if let Some(v) = intent {
                    text("intent", v, 512)?;
                }
                if let Some(v) = issue {
                    text("issue", v, 64)?;
                }
                Ok(())
            }
            EventBody::ClaimReleased { claim, reason } => {
                ident("claim", claim)?;
                if let Some(v) = reason {
                    line("reason", v, 256)?;
                }
                Ok(())
            }
            EventBody::HandoverPublished { handover } => {
                if handover.id != HandoverBody::digest_of(&handover.body) {
                    return Err("the handover id is not the digest of its body".into());
                }
                if handover.body.len() > MAX_HANDOVER_BYTES {
                    return Err(format!(
                        "a handover body of {} bytes exceeds {MAX_HANDOVER_BYTES}",
                        handover.body.len()
                    ));
                }
                for (name, value, max) in [
                    ("task", &handover.task, 64),
                    ("issue", &handover.issue, 64),
                    ("milestone", &handover.milestone, 64),
                    ("branch", &handover.branch, 256),
                    ("head", &handover.head, 64),
                    ("created_at", &handover.created_at, 64),
                    ("name", &handover.name, 256),
                ] {
                    // These become front matter and a file name wherever the handover is
                    // consumed: one line each, never a place to smuggle a key or a path.
                    if let Some(v) = value {
                        line(name, v, max)?;
                    }
                }
                Ok(())
            }
            EventBody::HandoverConsumed { handover, session } => {
                ident("handover", handover)?;
                ident("session", session)
            }
            EventBody::ReviewRequested {
                review,
                session,
                subject,
                scope,
                issue,
                reviewer,
                body,
            } => {
                ident("review", review)?;
                ident("session", session)?;
                text("subject", subject, 256)?;
                paths(scope, false)?;
                if let Some(v) = issue {
                    text("issue", v, 64)?;
                }
                if let Some(v) = reviewer {
                    text("reviewer", v, 64)?;
                }
                if let Some(v) = body {
                    text("body", v, REVIEW_BODY_MAX)?;
                }
                Ok(())
            }
            EventBody::ReviewAnswered {
                request,
                session,
                verdict,
                note,
            } => {
                text("request", request, 128)?;
                ident("session", session)?;
                if !["approved", "changes_requested", "commented"].contains(&verdict.as_str()) {
                    return Err(format!(
                        "verdict '{verdict}' is not approved, changes_requested or commented"
                    ));
                }
                if let Some(v) = note {
                    text("note", v, 2048)?;
                }
                Ok(())
            }
            EventBody::ReviewWithdrawn {
                request,
                session,
                note,
            } => {
                text("request", request, 128)?;
                ident("session", session)?;
                if let Some(v) = note {
                    text("note", v, REVIEW_BODY_MAX)?;
                }
                Ok(())
            }
            EventBody::BuildCacheOffered { offer } => offer.validate(),
            EventBody::BuildCacheWithdrawn { reason } => line("reason", reason, 256),
            EventBody::BuildHostObserved { failing, .. } => {
                if failing.len() > 16 {
                    return Err("more than 16 failing items".into());
                }
                for item in failing {
                    line("failing", item, 256)?;
                }
                Ok(())
            }
            EventBody::RecordWritten { record } => record.validate(),
        }
    }
}

pub(crate) fn ident(name: &str, value: &str) -> Result<(), String> {
    let ok = !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-#".contains(&b));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{name} '{value}' is not an identifier (1-64 of [A-Za-z0-9._:#-])"
        ))
    }
}

pub(crate) fn text(name: &str, value: &str, max: usize) -> Result<(), String> {
    if value.len() > max || value.chars().any(|c| c.is_control() && c != '\n') {
        return Err(format!(
            "{name} is over {max} bytes or carries control characters"
        ));
    }
    Ok(())
}

pub(crate) fn line(name: &str, value: &str, max: usize) -> Result<(), String> {
    if value.len() > max || value.chars().any(char::is_control) {
        return Err(format!(
            "{name} is over {max} bytes or is not a single line"
        ));
    }
    Ok(())
}

pub(crate) fn paths(scope: &[String], required: bool) -> Result<(), String> {
    if required && scope.is_empty() {
        return Err("a claim names at least one path".into());
    }
    if scope.len() > MAX_SCOPE_PATHS {
        return Err(format!("more than {MAX_SCOPE_PATHS} paths"));
    }
    for path in scope {
        if path.is_empty()
            || path.len() > 256
            || path.starts_with('/')
            || path.split('/').any(|s| s == "..")
            || path.chars().any(|c| c.is_control())
        {
            return Err(format!(
                "'{path}' is not a repository-relative path (no leading '/', no '..')"
            ));
        }
    }
    Ok(())
}

/// One event as the wire and the store carry it. The body is kept as JSON so that an
/// event of an unknown kind survives storage and relay byte-for-byte; [`MeshEvent::body`]
/// interprets it.
///
/// Every field above the signature is covered by it, which is what makes a relay harmless:
/// a runtime that forwards an event cannot alter its stream, its sequence, its repository
/// or its body without the next reader noticing, and so vouches for nothing. The wall
/// clock is the one field nothing is decided by — freshness is measured with beats and
/// monotonic clocks, never by comparing two machines' idea of the time.
///
/// ```
/// use std::sync::Arc;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::journal::{EventBody, Journal, MeshEvent};
///
/// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
///     "repo".into(), None).unwrap();
/// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
///
/// let event: &MeshEvent = &j.events()[0];
/// assert_eq!(event.seq, 1, "dense from 1 within its stream");
/// assert_eq!(event.kind(), "session_closed");
/// assert_eq!(event.id(), format!("{}/1", event.stream));
///
/// // a relayed byte changed anywhere under the signature is a different event
/// let mut tampered = event.clone();
/// tampered.repo = "another-repository".into();
/// assert_ne!(tampered.signing_bytes(), event.signing_bytes());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MeshEvent {
    /// The event format version.
    pub v: u32,
    /// The stream that wrote it.
    pub stream: StreamId,
    /// Dense from 1 within the stream.
    pub seq: u64,
    /// The Lamport stamp: above every stamp its writer had seen.
    pub lamport: u64,
    /// The writer's wall clock, seconds since the Unix epoch. Informational only: nothing
    /// is decided by comparing it with another machine's clock.
    pub at: u64,
    /// The mesh repository id the event belongs to.
    pub repo: String,
    /// The writer's Ed25519 public key, hex; its digest is the stream's node.
    pub pk: String,
    /// The body, `kind` tagged.
    pub body: Value,
    /// Ed25519 over the canonical bytes of everything above, hex.
    pub sig: String,
}

/// The causal position of an event: its Lamport stamp, then its stream, then its sequence.
///
/// One definition, because every runtime must apply the same events in the same sequence
/// for the fold to converge, and two comparators that drift apart would be two different
/// states with one name. Collections key a `BTreeMap` by it rather than sorting themselves.
///
/// ```
/// use majordomus_cli::mesh::journal::{causal_key, EventBody, Journal};
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use std::sync::Arc;
///
/// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
///     "repo".into(), None).unwrap();
/// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
/// let event = &j.events()[0];
/// assert_eq!(causal_key(event), (event.lamport, event.stream.clone(), event.seq));
/// ```
pub fn causal_key(event: &MeshEvent) -> (u64, StreamId, u64) {
    (event.lamport, event.stream.clone(), event.seq)
}

/// Where a walk of the journal stands: the run of the runtime that answered it and the last
/// arrival number it returned ([`Journal::events_since`]). It is written `<instance>:<n>`,
/// the instance being the 16 hex digits of that run, so it fits a command line and a query
/// string however many streams the journal holds.
///
/// ```
/// use majordomus_cli::mesh::journal::Cursor;
///
/// let c: Cursor = "0123456789abcdef:42".parse().unwrap();
/// assert_eq!(c.arrival(), 42);
/// assert_eq!(c.to_string(), "0123456789abcdef:42");
/// assert!("42".parse::<Cursor>().is_err(), "a Lamport stamp is not a cursor");
/// assert!("0123456789ABCDEF:1".parse::<Cursor>().is_err(), "lowercase hex only");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    instance: String,
    arrival: u64,
}

impl Cursor {
    /// The last arrival number the walk returned.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::Cursor;
    ///
    /// assert_eq!("0123456789abcdef:7".parse::<Cursor>().unwrap().arrival(), 7);
    /// ```
    pub fn arrival(&self) -> u64 {
        self.arrival
    }
}

impl std::fmt::Display for Cursor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.instance, self.arrival)
    }
}

impl std::str::FromStr for Cursor {
    type Err = CursorError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let malformed = || CursorError::Malformed(s.to_string());
        let (instance, arrival) = s.split_once(':').ok_or_else(malformed)?;
        if instance.len() != 16
            || !instance
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(malformed());
        }
        let arrival = arrival.parse().map_err(|_| malformed())?;
        Ok(Cursor {
            instance: instance.to_string(),
            arrival,
        })
    }
}

/// Why a cursor was not walked.
///
/// ```
/// use majordomus_cli::mesh::journal::{Cursor, CursorError};
///
/// let e = "nope".parse::<Cursor>().unwrap_err();
/// assert!(matches!(e, CursorError::Malformed(_)));
/// assert!(e.to_string().contains("nope"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CursorError {
    /// Not `<16 lowercase hex>:<number>`.
    Malformed(String),
    /// Issued by another run: its arrival numbers name nothing in this one. The reader
    /// starts again from the beginning, or from a Lamport stamp.
    Stale {
        /// The run that issued the cursor.
        issued_by: String,
        /// The run answering now.
        current: String,
    },
}

impl std::fmt::Display for CursorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CursorError::Malformed(s) => {
                write!(
                    f,
                    "'{s}' is not a cursor: expected <16 hex digits>:<arrival>"
                )
            }
            CursorError::Stale { issued_by, current } => write!(
                f,
                "stale_cursor: the cursor was issued by run {issued_by} and this is run \
                 {current}; walk again from the beginning, or from a Lamport stamp with after"
            ),
        }
    }
}

impl std::error::Error for CursorError {}

/// The canonical bytes of a JSON value: object keys sorted at every depth, no whitespace.
/// Signer and verifier compute it identically regardless of how either parser orders keys.
///
/// ```
/// use majordomus_cli::mesh::journal::canonical_json;
/// let a = serde_json::json!({"b": 1, "a": [{"d": 2, "c": 3}]});
/// assert_eq!(canonical_json(&a), br#"{"a":[{"c":3,"d":2}],"b":1}"#.to_vec());
/// ```
pub fn canonical_json(value: &Value) -> Vec<u8> {
    // one implementation, the portable core's, which a browser runs as wasm32 (ADR 0170)
    majordomus_core::canonical_json(value)
}

impl MeshEvent {
    /// The bytes the signature covers: a domain separator, then the canonical JSON of
    /// every field of the event except the signature itself. Canonical, so that signer and
    /// verifier agree however their JSON parsers order keys; domain-separated, so that a
    /// signature over an event can never be presented as one over an advertisement or a
    /// link message.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// let event = j.events()[0].clone();
    ///
    /// // the signature is not part of what it covers, so re-signing changes nothing here
    /// let mut resigned = event.clone();
    /// resigned.sig = "00".repeat(64);
    /// assert_eq!(resigned.signing_bytes(), event.signing_bytes());
    ///
    /// // the body is
    /// let mut edited = event.clone();
    /// edited.body = serde_json::json!({ "kind": "session_closed", "session": "s2" });
    /// assert_ne!(edited.signing_bytes(), event.signing_bytes());
    /// ```
    pub fn signing_bytes(&self) -> Vec<u8> {
        let core = serde_json::json!({
            "v": self.v,
            "stream": self.stream,
            "seq": self.seq,
            "lamport": self.lamport,
            "at": self.at,
            "repo": self.repo,
            "pk": self.pk,
            "body": self.body,
        });
        let mut bytes = SIGNING_DOMAIN.to_vec();
        bytes.extend(canonical_json(&core));
        bytes
    }

    /// `<stream>/<seq>`: the event's identity everywhere. It is the pair rather than a
    /// digest because it is also the address replication works with — a peer's marks name
    /// a stream and a sequence, and what is missing is arithmetic rather than a search.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// j.append_own(EventBody::SessionClosed { session: "s2".into() }).unwrap();
    ///
    /// let events = j.events();
    /// assert_eq!(events[0].id(), format!("{}/1", events[0].stream));
    /// assert_ne!(events[0].id(), events[1].id());
    /// ```
    pub fn id(&self) -> String {
        format!("{}/{}", self.stream, self.seq)
    }

    /// The interpreted body; `None` for a kind this executable does not know. An event
    /// this version cannot read is still stored and relayed byte-for-byte, so an older
    /// runtime in a mesh with newer ones carries their traffic instead of breaking it —
    /// the fold counts what it could not interpret rather than dropping it silently.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// let event = j.events()[0].clone();
    /// assert!(matches!(event.body(), Some(EventBody::SessionClosed { .. })));
    ///
    /// // a kind from a newer peer: unreadable here, and still an event
    /// let mut newer = event.clone();
    /// newer.body = serde_json::json!({ "kind": "telepathy_offered" });
    /// assert!(newer.body().is_none());
    /// assert_eq!(newer.kind(), "telepathy_offered");
    /// ```
    pub fn body(&self) -> Option<EventBody> {
        serde_json::from_value(self.body.clone()).ok()
    }

    /// The body's `kind` word, known or not. It reads the tag out of the stored JSON
    /// rather than going through [`MeshEvent::body`], so that an event this executable
    /// cannot interpret can still be counted and shown by name.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// j.append_own(EventBody::SessionOpened {
    ///     info: majordomus_cli::mesh::journal::SessionInfo::named("s1", "cli"),
    /// })
    /// .unwrap();
    /// assert_eq!(j.events()[0].kind(), "session_opened");
    /// ```
    pub fn kind(&self) -> &str {
        self.body.get("kind").and_then(Value::as_str).unwrap_or("")
    }
}

/// Why an event was not stored. A journal that silently drops what it is sent is a journal
/// nobody can debug, so every refusal is counted under one of these reasons and shown: a
/// mesh whose runtimes will not converge can be diagnosed from the numbers, because the
/// reasons distinguish a misconfiguration (`Repository`, `Untrusted`) from an attack
/// (`Signature`, `Identity`) from a limit reached (`Capacity`, `Oversized`).
///
/// ```
/// use majordomus_cli::mesh::journal::Rejection;
///
/// // the wire word is what a counter and a JSON report both carry
/// assert_eq!(serde_json::to_value(Rejection::Untrusted).unwrap(), serde_json::json!("untrusted"));
/// assert_ne!(Rejection::Untrusted, Rejection::Repository);
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Rejection {
    /// Over [`MAX_EVENT_BYTES`].
    Oversized,
    /// An event format version this executable does not read.
    Version,
    /// The stream id, the key, or the key-to-node binding does not hold.
    Identity,
    /// The signature does not verify.
    Signature,
    /// Another repository's event.
    Repository,
    /// The origin is not trusted by this runtime's policy.
    Untrusted,
    /// A known kind whose body is out of bounds.
    Bounds,
    /// The journal's stream or pending bound is full, or its byte budget is: the event
    /// stays with the peer that sent it, and [`JournalTallies::over_budget`] counts the
    /// refusals the byte budget made.
    Capacity,
    /// The Lamport stamp is more than [`MAX_LAMPORT_LEAD`] ahead of this runtime's clock.
    ClockAhead,
}

/// What one ingest did: how many events were stored, how many were deliveries of something
/// already held, how many are waiting for a gap ahead of them, and what was refused and
/// why. Every event handed in is accounted for in exactly one of those, which is what makes
/// a sync round auditable — a peer that sends ten events and is told about ten knows
/// nothing went missing between the wire and the store.
///
/// ```
/// use std::sync::Arc;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::journal::{EventBody, IngestReport, Journal, SessionInfo};
///
/// let a = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
///     "repo".into(), None).unwrap();
/// let b = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000002",
///     "repo".into(), None).unwrap();
/// a.append_own(EventBody::SessionOpened { info: SessionInfo::named("s1", "cli") }).unwrap();
///
/// let events = a.missing_for(&b.marks(), 1 << 20);
/// let first: IngestReport = b.ingest(&events, &|_| Ok(()));
/// assert_eq!((first.accepted, first.duplicate, first.rejected_total()), (1, 0, 0));
///
/// // at-least-once delivery: the same event again is absorbed, and changes nothing
/// let second = b.ingest(&events, &|_| Ok(()));
/// assert_eq!((second.accepted, second.duplicate), (0, 1));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IngestReport {
    /// Newly stored and applied, in stream order.
    pub accepted: u64,
    /// Already held: at-least-once delivery, absorbed.
    pub duplicate: u64,
    /// Held back until the gap before them arrives.
    pub pending: u64,
    /// Refused, by reason.
    pub rejected: BTreeMap<Rejection, u64>,
}

impl IngestReport {
    fn reject(&mut self, why: Rejection) {
        *self.rejected.entry(why).or_default() += 1;
    }

    /// Every refused event, summed over reasons.
    pub fn rejected_total(&self) -> u64 {
        self.rejected.values().sum()
    }
}

/// What a runtime knows of one stream: the contiguous high-water sequence, the highest
/// beat with its origin's signature, and how long ago that beat was seen to rise (`None`
/// when never).
///
/// A mark is both halves of replication in one value. The sequence is what a peer compares
/// to decide what to send, which is why replication is a comparison rather than a flood.
/// The beat is how liveness crosses machines without comparing clocks: the origin signs it,
/// a relay forwards the signature and adds how long ago *it* saw the beat rise, and the
/// reader converts that to freshness on its own monotonic clock. Because only the origin
/// can sign its beat, a relay can carry a stream's liveness without being able to invent it.
///
/// ```
/// use std::sync::Arc;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::journal::{EventBody, Journal, StreamMark};
///
/// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
///     "repo".into(), None).unwrap();
/// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
/// j.beat_own();
///
/// let marks = j.marks();
/// let mark: &StreamMark = &marks[&j.own_stream()];
/// assert_eq!(mark.seq, 1, "every event up to here is held");
/// assert!(mark.beat > 0 && mark.sig.is_some(), "the beat is the origin's signed statement");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StreamMark {
    /// Every event up to and including this sequence is held.
    pub seq: u64,
    /// The highest beat heard.
    pub beat: u64,
    /// Milliseconds since that beat rose, on the sender's monotonic clock. Clamped by the
    /// reader to its expiry: a relay can report a beat stale, never older than dead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub age_ms: Option<u64>,
    /// The origin's public key, hex: the beat is its statement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pk: Option<String>,
    /// The origin's signature over the stream and the beat, hex. A relay forwards it
    /// verbatim; only the origin can raise its own beat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sig: Option<String>,
}

/// The bytes a beat signature covers.
fn beat_bytes(stream: &StreamId, beat: u64) -> Vec<u8> {
    format!("majordomus-mesh-beat/v1\n{stream}\n{beat}").into_bytes()
}

/// Every stream's mark: what a sync request and answer carry.
pub type Marks = BTreeMap<StreamId, StreamMark>;

/// Whether a stream is speaking now, on this runtime's clock. It is a verdict about a
/// stream and not about a link: a runtime reachable only through a relay is alive, and a
/// runtime that crashed stops beating for everyone at once. `Own` is kept apart from `Live`
/// because a runtime's own stream needs no evidence — it is the thing doing the beating.
///
/// ```
/// use majordomus_cli::mesh::journal::StreamLiveness;
///
/// assert!(StreamLiveness::Own.is_alive() && StreamLiveness::Live.is_alive());
/// assert!(!StreamLiveness::Expired.is_alive());
/// assert_eq!(
///     serde_json::to_value(StreamLiveness::Expired).unwrap(),
///     serde_json::json!("expired"),
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StreamLiveness {
    /// This runtime's own current stream.
    Own,
    /// Its beat rose within the expiry.
    Live,
    /// Its beat has not risen within the expiry, or was never heard.
    Expired,
}

impl StreamLiveness {
    /// Whether the stream counts as alive: its claims hold, its sessions are present. The
    /// two living verdicts are collapsed here because everything downstream treats them
    /// alike — a claim of this runtime's own and a claim of a peer that still beats both
    /// exclude — while the distinction is kept in the enum for anything that reports it.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::StreamLiveness;
    ///
    /// assert!(StreamLiveness::Own.is_alive(), "no evidence needed for one's own stream");
    /// assert!(StreamLiveness::Live.is_alive());
    /// assert!(!StreamLiveness::Expired.is_alive(), "its claims end without anyone releasing them");
    /// ```
    pub fn is_alive(self) -> bool {
        !matches!(self, StreamLiveness::Expired)
    }
}

/// Whether a session still makes progress, on this runtime's clock: the second layer of
/// liveness, under [`StreamLiveness`] (I3990). A stream that beats proves its runtime is
/// up; a session beat proves the worker behind one of its sessions is still sending real
/// work. `Unreported` is every session that never beat, or whose newest beat carries ttl
/// 0 — it is judged by its stream alone, as every session was before this layer, which is
/// what keeps a command-line claim that never beats and an older runtime's claim exactly as
/// they were.
///
/// ```
/// use std::time::Duration;
/// use majordomus_cli::mesh::journal::SessionProgress;
///
/// assert!(SessionProgress::Unreported.holds() && SessionProgress::Within.holds());
/// let silent = SessionProgress::Silent { ttl_seconds: 600, age: Duration::from_secs(601) };
/// assert!(!silent.holds(), "its exclusive claims are suspended though its runtime beats");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionProgress {
    /// The session never beat, or asked to be judged by its stream (ttl 0).
    Unreported,
    /// Its newest beat is within its ttl.
    Within,
    /// Its newest beat is older than its ttl (plus the grace a foreign stream is given).
    Silent {
        /// The ttl the beat carried.
        ttl_seconds: u32,
        /// How long ago this runtime stored the beat.
        age: Duration,
    },
}

impl SessionProgress {
    /// Whether the session's claims still hold as far as progress goes.
    ///
    /// ```
    /// use std::time::Duration;
    /// use majordomus_cli::mesh::journal::SessionProgress;
    ///
    /// assert!(SessionProgress::Within.holds());
    /// let silent = SessionProgress::Silent { ttl_seconds: 8, age: Duration::from_secs(9) };
    /// assert!(!silent.holds());
    /// ```
    pub fn holds(self) -> bool {
        !matches!(self, SessionProgress::Silent { .. })
    }
}

/// The journal's counters since start: how much it holds, how much it has written,
/// received, absorbed, refused, held back and compacted away. They are what makes a
/// replication problem diagnosable from one machine — a runtime whose `received` never
/// rises is not linked, one whose `rejected` rises is being sent something it will not
/// take, and one whose `pending` stays high is missing an event ahead of what it has.
///
/// ```
/// use std::sync::Arc;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::journal::{EventBody, Journal, JournalTallies};
///
/// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
///     "repo".into(), None).unwrap();
/// let before: JournalTallies = j.tallies();
/// assert_eq!((before.written, before.events), (0, 0));
///
/// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
/// let after = j.tallies();
/// assert_eq!((after.written, after.events, after.streams), (1, 1, 1));
/// assert!(after.lamport > before.lamport);
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JournalTallies {
    /// Streams tracked.
    pub streams: usize,
    /// Events held.
    pub events: usize,
    /// Events written by this runtime since start.
    pub written: u64,
    /// Events received and stored.
    pub received: u64,
    /// Duplicate deliveries absorbed.
    pub duplicates: u64,
    /// Events refused.
    pub rejected: u64,
    /// Events held for a gap right now.
    pub pending: usize,
    /// Events dropped by compaction since start.
    pub compacted: u64,
    /// Events of a kind this executable does not interpret, held and relayed.
    pub opaque: usize,
    /// The highest Lamport stamp seen.
    pub lamport: u64,
    /// Appends to the journal file that failed since start: the events were held in memory
    /// and replicated, and are not on this machine's disk. Nonzero fails `mesh doctor`.
    #[serde(default)]
    pub write_failures: u64,
    /// Lines of the journal file the last reload could not read: torn, corrupt, or written
    /// by something that is not this journal. Counted, never silently dropped.
    #[serde(default)]
    pub unreadable: u64,
    /// Bytes of the journal file the last reload left unread because they lie beyond
    /// [`MAX_RELOAD_BYTES`]: on disk and kept by compaction, and not in memory. Nonzero fails
    /// `mesh doctor`.
    #[serde(default)]
    pub unread_bytes: u64,
    /// Bytes held in memory right now: the serialized size of every event held or pending.
    /// Never more than `byte_budget` (I4934).
    #[serde(default)]
    pub held_bytes: usize,
    /// The journal's byte budget: what it may hold, derived from the instance's declared
    /// memory ([`byte_budget_of_this_instance`]).
    #[serde(default)]
    pub byte_budget: usize,
    /// Events refused since start because holding them would pass the byte budget: a
    /// received event is refused [`Rejection::Capacity`] and stays with its sender, an own
    /// append is an error. Compaction is due while the journal holds three quarters of its
    /// budget, and frees the dead streams nothing needs.
    #[serde(default)]
    pub over_budget: u64,
}

/// Whether an event this runtime wrote reached this machine's disk: what an append
/// acknowledges, and the only thing a caller may say about it.
///
/// ```
/// use majordomus_cli::mesh::journal::Durability;
/// assert_eq!(serde_json::to_value(Durability::NotDurable).unwrap(), "not_durable");
/// assert_eq!(Durability::default(), Durability::Unknown, "an answer that did not say");
/// assert!(Durability::Synced.is_on_disk() && !Durability::NotDurable.is_on_disk());
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Durability {
    /// Appended to the journal file and synced (`fsync` of its data) before the append
    /// returned.
    Synced,
    /// The journal has no file: it lives in memory and its peers, by configuration.
    Memory,
    /// The write to the journal file failed. The event is held in memory and replicated to
    /// peers, and is lost to this machine when the runtime restarts unless a peer still holds
    /// it. It is not acknowledged as durable.
    NotDurable,
    /// Not reported: an answer from an executable that predates this field.
    #[default]
    Unknown,
}

impl Durability {
    /// Whether the event is on this machine's disk: only an append that was synced is.
    ///
    /// ```
    /// use majordomus_cli::mesh::journal::Durability;
    /// assert!(Durability::Synced.is_on_disk());
    /// for not in [Durability::Memory, Durability::NotDurable, Durability::Unknown] {
    ///     assert!(!not.is_on_disk(), "{not:?} is not on disk");
    /// }
    /// ```
    pub fn is_on_disk(self) -> bool {
        self == Durability::Synced
    }
}

/// An event this runtime wrote, with what its append acknowledges about the disk.
///
/// ```
/// use std::sync::Arc;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::journal::{Appended, Durability, EventBody, Journal};
///
/// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
///     "repo".into(), None).unwrap();
/// let appended: Appended =
///     j.append_acknowledged(EventBody::SessionClosed { session: "s1".into() }).unwrap();
/// assert_eq!(appended.event.seq, 1);
/// assert_eq!(appended.durability, Durability::Memory);
/// ```
#[derive(Debug, Clone)]
pub struct Appended {
    /// The event, signed and stamped, held and offered to peers.
    pub event: MeshEvent,
    /// Whether it reached this machine's disk.
    pub durability: Durability,
}

struct StreamLog {
    events: BTreeMap<u64, MeshEvent>,
    pending: BTreeMap<u64, MeshEvent>,
    /// The serialized bytes of `events` and `pending`: what the stream holds of the budget.
    bytes: usize,
    beat: u64,
    beat_pk: Option<String>,
    beat_sig: Option<String>,
    fresh_at: Option<Instant>,
    /// When this journal first held the stream: a stream whose beat has never been heard
    /// here has been silent since then, not since forever.
    learned_at: Instant,
    /// Each session's newest [`EventBody::SessionBeat`]: when this journal stored it, on
    /// its own clock, the ttl it carried and the phase it named. Set where the event is stored — written,
    /// received or reloaded — exactly as `learned_at` is, so a beat is aged from the moment
    /// this runtime held it and never from its author's wall clock (I3990).
    session_beats: BTreeMap<String, (Instant, u32, Option<String>)>,
}

impl StreamLog {
    fn new() -> Self {
        StreamLog {
            events: BTreeMap::new(),
            pending: BTreeMap::new(),
            bytes: 0,
            beat: 0,
            beat_pk: None,
            beat_sig: None,
            fresh_at: None,
            learned_at: Instant::now(),
            session_beats: BTreeMap::new(),
        }
    }

    /// Remember a session beat the stream carries, if `event` is one, as stored now.
    ///
    /// A beat whose phase waits on a person ([`waits_on_a_person`]) is a mark, not progress
    /// (I3992): it replaces the phase and leaves the clock where the session's last progress
    /// put it, and a session with no clock gets none — ttl 0, judged by its stream as before.
    fn note_session_beat(&mut self, event: &MeshEvent) {
        if event.kind() != "session_beat" {
            return;
        }
        if let Some(EventBody::SessionBeat {
            session,
            ttl_seconds,
            phase,
        }) = event.body()
        {
            let mark = phase.as_deref().is_some_and(waits_on_a_person);
            match self.session_beats.get_mut(&session) {
                Some(entry) if mark => entry.2 = phase,
                None if mark => {
                    self.session_beats
                        .insert(session, (Instant::now(), 0, phase));
                }
                _ => {
                    self.session_beats
                        .insert(session, (Instant::now(), ttl_seconds, phase));
                }
            }
        }
    }

    fn high_water(&self) -> u64 {
        self.events.keys().next_back().copied().unwrap_or(0)
    }

    /// How long ago, on its author's clock, this stream published its newest handover:
    /// `now` is unix seconds. `None` when it published none, or when the stamp is ahead of
    /// `now` (a skewed clock then lapses nothing early; this runtime's own count still runs).
    fn handover_age(&self, now: u64) -> Option<Duration> {
        self.events
            .values()
            .rev()
            .find(|e| e.kind() == "handover_published")
            .and_then(|e| now.checked_sub(e.at))
            .map(Duration::from_secs)
    }

    /// How long the stream has been silent on this runtime's clock: since its beat last
    /// rose, or — never heard — since the journal learned of it. A reloaded journal learns
    /// every stream at its start, so a restart does not make a running sibling look dead.
    fn silent_for(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.fresh_at.unwrap_or(self.learned_at))
    }
}

/// What is left of a stream compacted away: how far it got, and the beat it was last heard
/// at. The sequence is advertised as its mark, so a peer that still holds the stream does not
/// send it again; the beat is what the stream must rise above to be heard again.
#[derive(Clone, Copy)]
struct Tombstone {
    seq: u64,
    beat: u64,
}

struct Inner {
    /// The bytes of the journal file the last reload left unread, as `start..end` offsets in
    /// the file as it is now: beyond [`MAX_RELOAD_BYTES`]. Compaction copies them into the
    /// file it writes instead of dropping them.
    unread_tail: Option<std::ops::Range<u64>>,
    /// Streams compacted away. A stream is here or in `streams`, never in both.
    tombstones: BTreeMap<StreamId, Tombstone>,
    streams: BTreeMap<StreamId, StreamLog>,
    lamport: u64,
    tallies: JournalTallies,
    /// Every held event by the order this run applied it, `(stream, seq)` under its arrival
    /// number: what a [`Cursor`] walks. An event gets its number when it is applied to its
    /// stream, not when it is received, so one waiting for its gap is numbered after it.
    arrivals: BTreeMap<u64, (StreamId, u64)>,
    /// The last arrival number given; numbers are never reused within a run.
    arrived: u64,
    /// The most bytes the streams may hold together (I4934).
    byte_budget: usize,
}

impl Inner {
    /// The bytes every stream holds, held and pending.
    fn held_bytes(&self) -> usize {
        self.streams.values().map(|l| l.bytes).sum()
    }

    /// Whether `size` more bytes stay within the budget; a refusal is counted.
    fn admits(&mut self, size: usize) -> bool {
        let fits = self.held_bytes().saturating_add(size) <= self.byte_budget;
        if !fits {
            self.tallies.over_budget += 1;
        }
        fits
    }

    fn arrive(&mut self, stream: &StreamId, seq: u64) {
        self.arrived += 1;
        self.arrivals.insert(self.arrived, (stream.clone(), seq));
    }
}

/// The journal of one runtime. `Mutex<BTreeMap>`: a handful of events a second, and a
/// deterministic order falls out for free.
///
/// One journal holds every stream this runtime knows of, not only its own: what arrives
/// from a peer is stored beside what this runtime wrote, which is what lets it relay. It
/// is the only thing in the mesh that writes, and everything a surface shows about
/// cooperation is a fold of what it holds.
///
/// ```
/// use std::sync::Arc;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::journal::{EventBody, Journal, SessionInfo};
///
/// let a = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
///     "repo".into(), None).unwrap();
/// let b = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000002",
///     "repo".into(), None).unwrap();
/// a.append_own(EventBody::SessionOpened { info: SessionInfo::named("s1", "cli") }).unwrap();
///
/// // what B receives is held beside what B writes, so B can relay A's stream onwards
/// b.ingest(&a.missing_for(&b.marks(), 1 << 20), &|_| Ok(()));
/// assert_eq!(b.tallies().streams, 2, "B's own stream, and the one it heard from A");
/// assert!(b.events().iter().any(|e| &e.stream == a.own_stream()));
/// ```
pub struct Journal {
    identity: Arc<NodeIdentity>,
    own: StreamId,
    repo: String,
    path: Option<PathBuf>,
    inner: Mutex<Inner>,
    rotation: std::sync::atomic::AtomicUsize,
    reloaded: IngestReport,
    /// Failed appends; outside `inner`, because an append runs with `inner` held.
    write_failures: std::sync::atomic::AtomicU64,
    /// Unreadable lines of the last reload.
    unreadable: std::sync::atomic::AtomicU64,
}

impl Journal {
    /// Open the journal of this runtime: the own stream is `<node>-<runtime>-<instance>` of
    /// the identity given, and `path`, when given, is the JSONL file events persist to and
    /// are reloaded from. Reloaded events keep their streams; none of them is fresh until
    /// a beat is heard again, so a restart never resurrects anybody's ownership.
    ///
    /// That last part is the reason persistence is safe here: reloading events would
    /// otherwise bring back claims whose holders are long gone, and a restarted runtime
    /// would refuse work on behalf of machines that are not running. Persistence is
    /// optional because a journal without a path is a complete journal — it simply starts
    /// empty and refills from its peers.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use std::time::Duration;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal, StreamLiveness};
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let path = dir.path().join("journal.jsonl");
    ///
    /// let before = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()),
    ///     "0000000000000001", "repo".into(), Some(path.clone())).unwrap();
    /// before.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    ///
    /// // another runtime opens the same file: the events are back, and whoever wrote them
    /// // is not alive here until a beat is heard again
    /// let after = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()),
    ///     "0000000000000002", "repo".into(), Some(path)).unwrap();
    /// assert_eq!(after.events().len(), 1);
    /// assert_eq!(
    ///     after.liveness(before.own_stream(), Duration::from_secs(30)),
    ///     StreamLiveness::Expired,
    /// );
    ///
    /// // a runtime slot that is not 16 hex is not a runtime
    /// let ephemeral = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// assert!(Journal::open(ephemeral, "nope", "repo".into(), None).is_err());
    /// ```
    ///
    /// This opening believes every origin the file holds, which is what a journal without a
    /// trust policy of its own can do. A runtime that has one opens with
    /// [`Journal::open_trusting`], so that a key withdrawn from its allowlist is not
    /// believed again from its own disk.
    pub fn open(
        identity: Arc<NodeIdentity>,
        runtime: &str,
        repo: String,
        path: Option<PathBuf>,
    ) -> Result<Self, MeshError> {
        Self::open_trusting(identity, runtime, repo, path, &|_| Ok(()))
    }

    /// [`Journal::open`], with the trust decision the live path makes applied to every
    /// event reloaded from `path`.
    ///
    /// A journal file is input, the same as a sync round: it holds whatever was trusted
    /// when it was written, and the policy may have changed since. A key removed from the
    /// allowlist and a runtime restarted would otherwise bring that key's sessions, claims
    /// and handovers back from disk — events the live path would refuse the moment they
    /// arrived over a link. So every reloaded event passes the same checks as a received
    /// one and then `accept`, the same predicate the caller hands to [`Journal::ingest`];
    /// an event signed by this node's own key is accepted without asking, because the key
    /// is the machine's own and a restarted runtime of it is the same machine. What is
    /// refused is not dropped silently: it is in [`Journal::reload_report`], by reason.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal, Rejection};
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let path = dir.path().join("journal.jsonl");
    /// let machine = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// let peer = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()),
    ///     "0000000000000001", "repo".into(), None).unwrap();
    /// let peers_event = peer.append_own(EventBody::SessionClosed { session: "p".into() })
    ///     .unwrap();
    ///
    /// // this machine stores a peer's event and one of its own
    /// let before = Journal::open(Arc::clone(&machine), "0000000000000002", "repo".into(),
    ///     Some(path.clone())).unwrap();
    /// before.ingest(&[peers_event], &|_| Ok(()));
    /// before.append_own(EventBody::SessionClosed { session: "own".into() }).unwrap();
    ///
    /// // the peer is no longer trusted when another server of this machine — the same key,
    /// // another stream, as a restart is — opens the file
    /// let after = Journal::open_trusting(Arc::clone(&machine), "0000000000000003",
    ///     "repo".into(), Some(path), &|_| Err(Rejection::Untrusted)).unwrap();
    /// assert_eq!(after.events().len(), 1, "the machine's own event, and only it");
    /// assert_eq!(after.reload_report().rejected[&Rejection::Untrusted], 1);
    /// ```
    pub fn open_trusting(
        identity: Arc<NodeIdentity>,
        runtime: &str,
        repo: String,
        path: Option<PathBuf>,
        accept: &dyn Fn(&MeshEvent) -> Result<(), Rejection>,
    ) -> Result<Self, MeshError> {
        let budget = byte_budget_of_this_instance();
        Self::open_budgeted(identity, runtime, repo, path, accept, budget)
    }

    /// [`Journal::open_trusting`] with the byte budget given rather than derived from the
    /// instance's memory ([`byte_budget_of_this_instance`]).
    ///
    /// The journal never holds more than `byte_budget` bytes of events (I4934): an event
    /// that would pass it is refused on admission — received, [`Rejection::Capacity`],
    /// counted in [`JournalTallies::over_budget`] and left with the peer that still holds
    /// it; written by this runtime, an error — and a reload reads no more of the file than
    /// the budget, leaving the rest on disk, counted and kept ([`MAX_RELOAD_BYTES`]).
    /// Compaction is due while the journal holds three quarters of the budget
    /// ([`Journal::compact`]), so the dead streams nothing needs make room in the order they
    /// always have.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open_budgeted(Arc::new(NodeIdentity::ephemeral().unwrap()),
    ///     "0000000000000001", "repo".into(), None, &|_| Ok(()), 1024).unwrap();
    /// while j.append_own(EventBody::SessionClosed { session: "s".into() }).is_ok() {}
    /// let tallies = j.tallies();
    /// assert!(tallies.held_bytes <= 1024 && tallies.over_budget == 1);
    /// ```
    pub fn open_budgeted(
        identity: Arc<NodeIdentity>,
        runtime: &str,
        repo: String,
        path: Option<PathBuf>,
        accept: &dyn Fn(&MeshEvent) -> Result<(), Rejection>,
        byte_budget: usize,
    ) -> Result<Self, MeshError> {
        let reload_limit = MAX_RELOAD_BYTES.min(byte_budget as u64);
        Self::open_limited(
            identity,
            runtime,
            repo,
            path,
            accept,
            reload_limit,
            byte_budget,
        )
    }

    /// [`Journal::open_trusting`] with the reload bound given: what the tests use to prove
    /// the bound without writing [`MAX_RELOAD_BYTES`] to disk.
    #[cfg(test)]
    pub(crate) fn open_bounded(
        identity: Arc<NodeIdentity>,
        runtime: &str,
        repo: String,
        path: Option<PathBuf>,
        accept: &dyn Fn(&MeshEvent) -> Result<(), Rejection>,
        reload_limit: u64,
    ) -> Result<Self, MeshError> {
        let budget = DEFAULT_JOURNAL_BYTE_BUDGET;
        Self::open_limited(identity, runtime, repo, path, accept, reload_limit, budget)
    }

    fn open_limited(
        identity: Arc<NodeIdentity>,
        runtime: &str,
        repo: String,
        path: Option<PathBuf>,
        accept: &dyn Fn(&MeshEvent) -> Result<(), Rejection>,
        reload_limit: u64,
        byte_budget: usize,
    ) -> Result<Self, MeshError> {
        let own = StreamId::new(
            identity.public.node_id.as_str(),
            runtime,
            identity.public.instance_id.as_str(),
        )
        .ok_or_else(|| {
            MeshError::Protocol(format!("runtime '{runtime}' is not 16 hex characters"))
        })?;
        let mut streams = BTreeMap::new();
        streams.insert(own.clone(), StreamLog::new());
        let mut journal = Journal {
            identity,
            own,
            repo,
            path,
            inner: Mutex::new(Inner {
                unread_tail: None,
                tombstones: BTreeMap::new(),
                streams,
                lamport: 0,
                tallies: JournalTallies::default(),
                arrivals: BTreeMap::new(),
                arrived: 0,
                byte_budget,
            }),
            rotation: std::sync::atomic::AtomicUsize::new(0),
            reloaded: IngestReport::default(),
            write_failures: std::sync::atomic::AtomicU64::new(0),
            unreadable: std::sync::atomic::AtomicU64::new(0),
        };
        if let Some(path) = journal.path.clone() {
            journal.reloaded = journal.reload(&path, accept, reload_limit);
        }
        Ok(journal)
    }

    fn reload(
        &self,
        path: &Path,
        accept: &dyn Fn(&MeshEvent) -> Result<(), Rejection>,
        limit: u64,
    ) -> IngestReport {
        let mut report = IngestReport::default();
        let Some((bytes, unread_tail)) = read_bounded(path, limit) else {
            return report;
        };
        if let Some(tail) = &unread_tail {
            tracing::warn!(
                path = %path.display(),
                unread_bytes = tail.end - tail.start,
                limit,
                "mesh journal: the file is larger than the reload bound; the rest is left on disk unread"
            );
        }
        self.inner.lock().expect("journal lock").unread_tail = unread_tail;
        // Line by line, and a line that does not read is counted rather than dropped in
        // silence: a torn tail after a crash, or bytes that are not this journal's.
        let mut events: Vec<MeshEvent> = Vec::new();
        let mut unreadable = 0u64;
        for line in bytes.split(|b| *b == b'\n') {
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            match serde_json::from_slice::<MeshEvent>(line) {
                Ok(event) => events.push(event),
                Err(_) => unreadable += 1,
            }
        }
        if unreadable > 0 {
            tracing::warn!(
                path = %path.display(),
                unreadable,
                "mesh journal: lines that do not read were skipped on reload"
            );
        }
        self.unreadable
            .store(unreadable, std::sync::atomic::Ordering::SeqCst);
        // Reloaded events pass the same checks and the same trust decision as received
        // ones: a file is input too, written under a policy that may have changed since.
        // This node's own key is its own, whatever the policy says of other keys.
        let own_key = self.identity.public.public_key.as_str();
        let trusted = |event: &MeshEvent| {
            if event.pk == own_key {
                Ok(())
            } else {
                accept(event)
            }
        };
        let mut inner = self.inner.lock().expect("journal lock");
        for event in events {
            self.ingest_locked(&mut inner, event, &trusted, &mut report, false);
        }
        inner.tallies.received = 0;
        inner.tallies.duplicates = 0;
        report
    }

    /// What reloading the journal file did when this journal was opened: how many events
    /// came back, and how many were refused and why — a key no longer trusted is refused
    /// [`Rejection::Untrusted`] here rather than believed again from disk. Empty for a
    /// journal without a file, or one whose file did not exist yet.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::Journal;
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// assert_eq!(j.reload_report().accepted + j.reload_report().rejected_total(), 0);
    /// ```
    pub fn reload_report(&self) -> &IngestReport {
        &self.reloaded
    }

    /// This runtime's own stream: the one stream this journal may write to, and the prefix
    /// every claim, session and review key it creates carries. Nothing else in the journal
    /// is this runtime's to number or to sign.
    pub fn own_stream(&self) -> &StreamId {
        &self.own
    }

    /// The mesh repository id this journal belongs to.
    pub fn repository(&self) -> &str {
        &self.repo
    }

    /// Sign, store and persist an event of this runtime. The body's bounds are checked
    /// first: nothing out of bounds is ever signed.
    ///
    /// The sequence is dense from 1 and the Lamport stamp rises above every stamp this
    /// runtime has seen, so a peer can tell from the numbers alone whether it is missing
    /// something, and every runtime folds concurrent events in the same order. Writing is
    /// the only way an event enters the mesh; a relay never creates one.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// let first = j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// let second = j.append_own(EventBody::SessionClosed { session: "s2".into() }).unwrap();
    /// assert_eq!((first.seq, second.seq), (1, 2), "dense from 1");
    /// assert!(second.lamport > first.lamport);
    /// assert_eq!(first.stream, *j.own_stream());
    ///
    /// // out of bounds is refused before anything is signed or stored
    /// let escaping = EventBody::ClaimAcquired { claim: "c1".into(), session: "s1".into(),
    ///     scope: vec!["/etc".into()], intent: None, mode: Default::default(), issue: None };
    /// assert!(j.append_own(escaping).is_err());
    /// assert_eq!(j.events().len(), 2, "and nothing was written");
    /// ```
    ///
    /// This answers the event and not what happened on disk; a caller that reports the
    /// write to anyone uses [`Journal::append_acknowledged`], which says.
    pub fn append_own(&self, body: EventBody) -> Result<MeshEvent, MeshError> {
        self.append_acknowledged(body)
            .map(|appended| appended.event)
    }

    /// [`Journal::append_own`], answering whether the event reached this machine's disk.
    ///
    /// An event whose write failed is still held and replicated — a peer that receives it
    /// is the only copy left once this runtime restarts — and is answered
    /// [`Durability::NotDurable`]: the append is not acknowledged as durable, the failure is
    /// counted in [`JournalTallies::write_failures`], and `mesh doctor` fails on it.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{Durability, EventBody, Journal};
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let on_disk = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()),
    ///     "0000000000000001", "repo".into(), Some(dir.path().join("journal.jsonl"))).unwrap();
    /// let written = on_disk.append_acknowledged(EventBody::SessionClosed { session: "s1".into() })
    ///     .unwrap();
    /// assert_eq!(written.durability, Durability::Synced);
    ///
    /// let in_memory = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()),
    ///     "0000000000000002", "repo".into(), None).unwrap();
    /// let held = in_memory.append_acknowledged(EventBody::SessionClosed { session: "s1".into() })
    ///     .unwrap();
    /// assert_eq!(held.durability, Durability::Memory, "no file, by configuration");
    /// ```
    pub fn append_acknowledged(&self, body: EventBody) -> Result<Appended, MeshError> {
        body.validate().map_err(MeshError::Protocol)?;
        let body = serde_json::to_value(&body).map_err(|e| MeshError::Protocol(e.to_string()))?;
        let mut inner = self.inner.lock().expect("journal lock");
        let log = inner
            .streams
            .entry(self.own.clone())
            .or_insert_with(StreamLog::new);
        let seq = log.high_water().saturating_add(1);
        let lamport = inner.lamport.saturating_add(1);
        let mut event = MeshEvent {
            v: EVENT_VERSION,
            stream: self.own.clone(),
            seq,
            lamport,
            at: super::protocol::now(),
            repo: self.repo.clone(),
            pk: self.identity.public.public_key.clone(),
            body,
            sig: String::new(),
        };
        event.sig = self.identity.sign(&event.signing_bytes());
        let size = serde_json::to_vec(&event)
            .map(|b| b.len())
            .unwrap_or(usize::MAX);
        if size > MAX_EVENT_BYTES {
            return Err(MeshError::Protocol(format!(
                "an event of {size} bytes exceeds the {MAX_EVENT_BYTES}-byte bound"
            )));
        }
        if !inner.admits(size) {
            return Err(MeshError::Protocol(format!(
                "the journal holds {} of its {}-byte budget; an event of {size} bytes would pass it",
                inner.held_bytes(),
                inner.byte_budget
            )));
        }
        inner.lamport = lamport;
        let log = inner.streams.get_mut(&self.own).expect("own stream");
        log.bytes += size;
        log.note_session_beat(&event);
        log.events.insert(seq, event.clone());
        inner.arrive(&self.own, seq);
        inner.tallies.written += 1;
        let durability = self.persist(std::slice::from_ref(&event));
        crate::change::BLACKBOARD.advance();
        Ok(Appended { event, durability })
    }

    /// Raise this runtime's own beat: one heartbeat, signed, so that no relay can raise it.
    ///
    /// The beat is how a runtime says "still here" without writing an event for it — it
    /// travels in marks, which every sync round carries anyway, so liveness costs nothing
    /// extra. The signature is what makes a relay safe: a runtime can pass on somebody
    /// else's beat and cannot invent one, so a crashed runtime stops being alive for
    /// everybody at once and its claims end on their own.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::Journal;
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// j.beat_own();
    /// let first = j.marks()[j.own_stream()].clone();
    /// j.beat_own();
    /// let second = j.marks()[j.own_stream()].clone();
    ///
    /// assert!(second.beat > first.beat, "the beat only rises");
    /// assert_ne!(second.sig, first.sig, "each beat is its own signed statement");
    /// ```
    pub fn beat_own(&self) {
        let mut inner = self.inner.lock().expect("journal lock");
        let log = inner
            .streams
            .entry(self.own.clone())
            .or_insert_with(StreamLog::new);
        log.beat += 1;
        log.beat_sig = Some(self.identity.sign(&beat_bytes(&self.own, log.beat)));
        log.beat_pk = Some(self.identity.public.public_key.clone());
        log.fresh_at = Some(Instant::now());
    }

    /// Every stream's mark, own included, ages measured now. This is the whole of what a
    /// runtime tells a peer about its state: a sequence per stream and a beat per stream,
    /// from which the peer computes what to send. Nothing is asked for and nothing is
    /// flooded, which is why an event reaches every runtime once per link and stops.
    ///
    /// The ages are measured at the moment of the call rather than stored, because an age
    /// is only meaningful relative to when it was taken.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// assert_eq!(j.marks()[j.own_stream()].seq, 0, "nothing written yet");
    ///
    /// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// j.beat_own();
    /// let mark = j.marks()[j.own_stream()].clone();
    /// assert_eq!(mark.seq, 1);
    /// assert!(mark.age_ms.is_some(), "a beat has been heard, and how long ago");
    /// ```
    pub fn marks(&self) -> Marks {
        let now = Instant::now();
        let inner = self.inner.lock().expect("journal lock");
        inner
            .streams
            .iter()
            .map(|(id, log)| {
                (
                    id.clone(),
                    StreamMark {
                        seq: log.high_water(),
                        beat: log.beat,
                        age_ms: log
                            .fresh_at
                            .map(|t| now.saturating_duration_since(t).as_millis() as u64),
                        pk: log.beat_pk.clone(),
                        sig: log.beat_sig.clone(),
                    },
                )
            })
            .chain(inner.tombstones.iter().map(|(id, tombstone)| {
                (
                    id.clone(),
                    StreamMark {
                        seq: tombstone.seq,
                        ..StreamMark::default()
                    },
                )
            }))
            .collect()
    }

    /// The marks to tell one peer, whose own marks are `peer`: every stream this runtime
    /// holds, and a compacted stream's tombstone only when the peer holds that stream.
    ///
    /// A tombstone is in the marks to stop a peer re-sending a stream this runtime dropped,
    /// so it says something only to a peer that has the stream to send. Told to everyone,
    /// the up to four tombstones per stream slot weighed as much as the live marks, and
    /// together with a full event budget they took a sync message past the link bound
    /// (I2139). A peer whose marks are not known yet is told no tombstone; what it then
    /// sends of a dropped stream is absorbed by the tombstone, once, and its marks are known
    /// from that round on.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use std::time::Duration;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal, Marks, HANDOVER_RETENTION};
    ///
    /// let open = |n: &str| Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), n,
    ///     "repo".into(), None).unwrap();
    /// let (a, b) = (open("0000000000000001"), open("0000000000000002"));
    /// a.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// b.ingest(&a.missing_for(&b.marks(), 1 << 20), &|_| Ok(()));
    /// let zero = Duration::ZERO;
    /// assert_eq!(b.compact(zero, zero, HANDOVER_RETENTION, true), 1);
    ///
    /// // a peer that holds the dropped stream is told how far it got, so it sends nothing
    /// assert_eq!(b.marks_for(&a.marks())[a.own_stream()].seq, 1);
    /// // a peer that does not is told nothing about it
    /// assert!(!b.marks_for(&Marks::new()).contains_key(a.own_stream()));
    /// // and the streams b holds are told to every peer
    /// assert!(b.marks_for(&Marks::new()).contains_key(b.own_stream()));
    /// ```
    pub fn marks_for(&self, peer: &Marks) -> Marks {
        let mut marks = self.marks();
        let inner = self.inner.lock().expect("journal lock");
        marks.retain(|id, _| !inner.tombstones.contains_key(id) || peer.contains_key(id));
        marks
    }

    /// Merge a peer's marks. Only a higher beat carrying its origin's valid signature, from
    /// an origin `trusted` accepts, makes a stream fresher here — a relay forwards beats and
    /// cannot mint one — and the relayed age is clamped to the expiry, so a stale report can
    /// age a stream but never hold a dead one alive past one expiry after its last real beat.
    /// Sequences are not merged: only events move high-water marks. A stream is created from
    /// a mark only when the mark verifies, only within the stream quotas, and only when the
    /// beat it carries is fresh: a mark that can only report a stream dead — a relay still
    /// advertising a stream this runtime has compacted — gives the journal nothing to hold,
    /// and must not take a slot of its node's quota.
    ///
    /// A stream this runtime has compacted comes back the same way, and only on a beat above
    /// the one it was compacted at: a laptop that slept past the retention wakes as the same
    /// stream and beats again, while a relay replaying the old beat is remembering the
    /// stream, not hearing it. Heard again, the stream's tombstone is lifted and its mark
    /// falls to what is held of it — nothing — so the peers send it again from its first
    /// event. The whole stream, not the part after the tombstone's mark: what it said before
    /// it was compacted (a claim it still holds, a session still open) is live again with
    /// it, and a suffix would leave this runtime admitting claims that conflict with it.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use std::time::Duration;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{Journal, StreamLiveness};
    ///
    /// let a = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// let b = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000002",
    ///     "repo".into(), None).unwrap();
    /// a.beat_own();
    ///
    /// // B learns that A is beating, because A signed the beat
    /// b.merge_marks(&a.marks(), &|_| true, Duration::from_secs(30));
    /// assert_eq!(b.liveness(a.own_stream(), Duration::from_secs(30)), StreamLiveness::Live);
    ///
    /// // an untrusted origin's beat tells B nothing, however well signed
    /// let c = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000003",
    ///     "repo".into(), None).unwrap();
    /// c.beat_own();
    /// b.merge_marks(&c.marks(), &|_| false, Duration::from_secs(30));
    /// assert_eq!(b.liveness(c.own_stream(), Duration::from_secs(30)), StreamLiveness::Expired);
    ///
    /// // a trusted beat heard a minute ago says only that C is dead: B holds nothing for it
    /// let mut stale = c.marks();
    /// stale.get_mut(c.own_stream()).unwrap().age_ms = Some(60_000);
    /// b.merge_marks(&stale, &|_| true, Duration::from_secs(30));
    /// assert_eq!(b.tallies().streams, 2, "B's own stream and A's");
    /// ```
    pub fn merge_marks(&self, marks: &Marks, trusted: &dyn Fn(&str) -> bool, expiry: Duration) {
        let now = Instant::now();
        let ceiling = (expiry + Duration::from_secs(1)).as_millis() as u64;
        let mut inner = self.inner.lock().expect("journal lock");
        for (id, mark) in marks {
            if *id == self.own || mark.beat == 0 {
                continue;
            }
            let (Some(pk), Some(sig)) = (&mark.pk, &mark.sig) else {
                continue;
            };
            if node_id_of_key(pk).map(|n| n.as_str().to_string()) != Some(id.node().to_string())
                || !verify(pk, &beat_bytes(id, mark.beat), sig)
                || !trusted(pk)
            {
                continue;
            }
            let tombstone = inner.tombstones.get(id).copied();
            if tombstone.is_some_and(|t| mark.beat <= t.beat) {
                continue;
            }
            if !inner.streams.contains_key(id) {
                if !mark
                    .age_ms
                    .is_some_and(|age| Duration::from_millis(age) <= expiry)
                {
                    continue;
                }
                let of_node = inner
                    .streams
                    .keys()
                    .filter(|s| s.node() == id.node())
                    .count();
                if inner.streams.len() >= MAX_STREAMS || of_node >= MAX_STREAMS_PER_NODE {
                    continue;
                }
            }
            if tombstone.is_some() {
                // Compacted as dead, and beating again: it is fetched again from its first event.
                inner.tombstones.remove(id);
            }
            let log = inner
                .streams
                .entry(id.clone())
                .or_insert_with(StreamLog::new);
            if mark.beat > log.beat {
                log.beat = mark.beat;
                log.beat_pk = Some(pk.clone());
                log.beat_sig = Some(sig.clone());
                log.fresh_at = mark
                    .age_ms
                    .map(|age| age.min(ceiling))
                    .and_then(|age| now.checked_sub(Duration::from_millis(age)));
            }
        }
    }

    /// The events a peer lacks by its marks, in stream-then-sequence order, at most
    /// `budget` serialized bytes (always at least one event when any is missing).
    ///
    /// This is the half of replication that decides what travels, and it decides it from
    /// the peer's own marks rather than from a request: a runtime sends what the peer says
    /// it lacks and nothing else, so an event crosses each link once and stops. The budget
    /// keeps one round bounded, and the streams are visited from a rotating start, so a
    /// stream a peer keeps refusing cannot spend the whole budget round after round and
    /// starve the streams behind it.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let a = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// let b = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000002",
    ///     "repo".into(), None).unwrap();
    /// a.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// a.append_own(EventBody::SessionClosed { session: "s2".into() }).unwrap();
    ///
    /// // B has nothing, so both events are missing for it
    /// let missing = a.missing_for(&b.marks(), 1 << 20);
    /// assert_eq!(missing.len(), 2);
    ///
    /// // once B holds them, its marks say so and nothing is sent again
    /// b.ingest(&missing, &|_| Ok(()));
    /// assert!(a.missing_for(&b.marks(), 1 << 20).is_empty());
    ///
    /// // a budget of nothing still moves one event: progress is never zero
    /// assert_eq!(a.missing_for(&Default::default(), 0).len(), 1);
    /// ```
    pub fn missing_for(&self, peer: &Marks, budget: usize) -> Vec<MeshEvent> {
        let inner = self.inner.lock().expect("journal lock");
        let mut out = Vec::new();
        let mut spent = 0usize;
        // Start at a different stream each round, so that one stream a peer refuses — and
        // keeps lacking — cannot spend the whole budget round after round and starve the
        // streams behind it.
        let count = inner.streams.len().max(1);
        let start = self
            .rotation
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            % count;
        let order = inner
            .streams
            .iter()
            .skip(start)
            .chain(inner.streams.iter().take(start));
        for (id, log) in order {
            let have = peer.get(id).map(|m| m.seq).unwrap_or(0);
            let Some(from) = have.checked_add(1) else {
                continue;
            };
            for (_, event) in log.events.range(from..) {
                let size = serde_json::to_vec(event).map(|b| b.len()).unwrap_or(0);
                if !out.is_empty() && spent + size > budget {
                    return out;
                }
                spent += size;
                out.push(event.clone());
            }
        }
        out
    }

    /// Verify and store received events. `accept` is the trust decision for an event's
    /// origin, made above the journal; everything else — size, version, identity,
    /// signature, repository, bounds, order, duplicates — is decided here, once, for every
    /// transport and relay alike.
    ///
    /// Trust is the caller's because it is policy, and everything else is decided here
    /// because it must be decided the same way for every arrival: a datagram, a sync round
    /// and a file reloaded from disk are all input, and none of them is believed. Events
    /// are applied in stream order, so one that arrives ahead of its gap waits rather than
    /// being applied out of turn, and one that arrives twice is counted and changes nothing.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal, Rejection};
    ///
    /// let a = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// let b = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000002",
    ///     "repo".into(), None).unwrap();
    /// let first = a.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// let second = a.append_own(EventBody::SessionClosed { session: "s2".into() }).unwrap();
    ///
    /// // the second event alone arrives first: it waits for the gap ahead of it
    /// let report = b.ingest(&[second.clone()], &|_| Ok(()));
    /// assert_eq!((report.accepted, report.pending), (0, 1));
    ///
    /// // the first arrives and both are applied, in the stream's order
    /// let report = b.ingest(&[first], &|_| Ok(()));
    /// assert_eq!(report.accepted, 2);
    /// assert_eq!(b.events().len(), 2);
    ///
    /// // an untrusted origin is refused, with the reason the caller gave
    /// let c = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000003",
    ///     "repo".into(), None).unwrap();
    /// let theirs = c.append_own(EventBody::SessionClosed { session: "s9".into() }).unwrap();
    /// let report = b.ingest(&[theirs], &|_| Err(Rejection::Untrusted));
    /// assert_eq!(report.rejected[&Rejection::Untrusted], 1);
    /// ```
    pub fn ingest(
        &self,
        events: &[MeshEvent],
        accept: &dyn Fn(&MeshEvent) -> Result<(), Rejection>,
    ) -> IngestReport {
        let mut report = IngestReport::default();
        let mut stored = Vec::new();
        {
            let mut inner = self.inner.lock().expect("journal lock");
            for event in events {
                let before = inner.tallies.received;
                if let Some(applied) =
                    self.ingest_locked(&mut inner, event.clone(), accept, &mut report, true)
                {
                    stored.extend(applied);
                }
                debug_assert!(inner.tallies.received >= before);
            }
        }
        self.persist(&stored);
        if !stored.is_empty() {
            crate::change::BLACKBOARD.advance();
        }
        report
    }

    /// One event under the lock. Returns the events it made contiguous (itself and any
    /// pending successors), which the caller persists.
    fn ingest_locked(
        &self,
        inner: &mut Inner,
        event: MeshEvent,
        accept: &dyn Fn(&MeshEvent) -> Result<(), Rejection>,
        report: &mut IngestReport,
        count: bool,
    ) -> Option<Vec<MeshEvent>> {
        let refuse = |inner: &mut Inner, report: &mut IngestReport, why: Rejection| {
            report.reject(why);
            if count {
                inner.tallies.rejected += 1;
            }
            None
        };
        let size = held_size(&event);
        if size > MAX_EVENT_BYTES {
            return refuse(inner, report, Rejection::Oversized);
        }
        if event.v != EVENT_VERSION {
            return refuse(inner, report, Rejection::Version);
        }
        if StreamId::parse(event.stream.as_str()).is_none()
            || node_id_of_key(&event.pk).map(|n| n.as_str().to_string())
                != Some(event.stream.node().to_string())
            || event.seq == 0
        {
            return refuse(inner, report, Rejection::Identity);
        }
        if !verify(&event.pk, &event.signing_bytes(), &event.sig) {
            return refuse(inner, report, Rejection::Signature);
        }
        if event.repo != self.repo {
            return refuse(inner, report, Rejection::Repository);
        }
        if let Some(body) = event.body() {
            if body.validate().is_err() {
                return refuse(inner, report, Rejection::Bounds);
            }
        } else if KNOWN_KINDS.contains(&event.kind()) || event.kind().is_empty() {
            // A kind this executable knows, in a shape it does not: out of bounds, not new.
            return refuse(inner, report, Rejection::Bounds);
        }
        if let Err(why) = accept(&event) {
            return refuse(inner, report, why);
        }
        if event.lamport > inner.lamport.saturating_add(MAX_LAMPORT_LEAD) {
            // A trusted key's stamp, but further ahead of this clock than any history
            // reaches: storing it would carry every clock that hears it towards u64::MAX.
            return refuse(inner, report, Rejection::ClockAhead);
        }
        if event.stream == self.own {
            // Our own events coming back through a relay: we hold them already, or they
            // are from a future we did not write — either way, nothing to store.
            report.duplicate += 1;
            if count {
                inner.tallies.duplicates += 1;
            }
            return None;
        }
        if let Some(tombstone) = inner.tombstones.get_mut(&event.stream) {
            // Compacted away as dead. A late copy of what was held changes nothing, and neither
            // does an event the stream wrote after: until the stream beats again this runtime
            // holds nothing of it, and when it does the stream is fetched again from its first
            // event. The mark rises over a later event, so a relay holding it stops offering it.
            tombstone.seq = tombstone.seq.max(event.seq);
            report.duplicate += 1;
            if count {
                inner.tallies.duplicates += 1;
            }
            return None;
        }
        if !inner.streams.contains_key(&event.stream) && inner.streams.len() >= MAX_STREAMS {
            return refuse(inner, report, Rejection::Capacity);
        }
        // Quotas per node: stream, runtime and instance ids cost nothing to invent, so one
        // key — even a trusted one — gets a bounded share of the journal.
        let node = event.stream.node().to_string();
        if !inner.streams.contains_key(&event.stream)
            && inner.streams.keys().filter(|s| s.node() == node).count() >= MAX_STREAMS_PER_NODE
        {
            return refuse(inner, report, Rejection::Capacity);
        }
        let held_by_node: usize = inner
            .streams
            .iter()
            .filter(|(s, _)| s.node() == node)
            .map(|(_, l)| l.events.len() + l.pending.len())
            .sum();
        if held_by_node >= MAX_EVENTS_PER_NODE {
            return refuse(inner, report, Rejection::Capacity);
        }
        let pending_total: usize = inner.streams.values().map(|l| l.pending.len()).sum();
        let lamport = event.lamport;
        let log = inner
            .streams
            .entry(event.stream.clone())
            .or_insert_with(StreamLog::new);
        let high = log.high_water();
        if event.seq <= high || log.pending.contains_key(&event.seq) {
            report.duplicate += 1;
            if count {
                inner.tallies.duplicates += 1;
            }
            return None;
        }
        if event.seq > high + 1
            && (log.pending.len() >= MAX_PENDING || pending_total >= MAX_PENDING_TOTAL)
        {
            return refuse(inner, report, Rejection::Capacity);
        }
        // The byte budget, on admission: what is refused stays with the peer that sent it,
        // which offers it again once compaction has made room (I4934).
        if !inner.admits(size) {
            return refuse(inner, report, Rejection::Capacity);
        }
        let log = inner.streams.get_mut(&event.stream).expect("entered above");
        log.bytes += size;
        if event.seq > high + 1 {
            log.pending.insert(event.seq, event);
            report.pending += 1;
            return None;
        }
        let mut applied = vec![event.clone()];
        log.note_session_beat(&event);
        log.events.insert(event.seq, event);
        let mut next = high + 2;
        while let Some(successor) = log.pending.remove(&next) {
            applied.push(successor.clone());
            log.note_session_beat(&successor);
            log.events.insert(next, successor);
            next += 1;
        }
        let max_lamport = applied.iter().map(|e| e.lamport).max().unwrap_or(lamport);
        inner.lamport = inner.lamport.max(max_lamport);
        for e in &applied {
            inner.arrive(&e.stream, e.seq);
        }
        report.accepted += applied.len() as u64;
        if count {
            inner.tallies.received += applied.len() as u64;
        }
        Some(applied)
    }

    /// Append `events` to the journal file and sync it, answering whether they reached the
    /// disk. A failure is counted and logged here, once, whoever asked.
    fn persist(&self, events: &[MeshEvent]) -> Durability {
        let Some(path) = &self.path else {
            return Durability::Memory;
        };
        if events.is_empty() {
            return Durability::Synced;
        }
        // An event that does not serialise is left out of the append and counted as lost with
        // the ones a failed write loses.
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| serde_json::to_string(event).ok())
            .collect();
        let unserialised = events.len() - lines.len();
        let mut text = String::new();
        for line in &lines {
            text.push_str(line);
            text.push('\n');
        }
        let written = append_synced(path, &text);
        if written.is_ok() && unserialised == 0 {
            return Durability::Synced;
        }
        let lost = written
            .as_ref()
            .err()
            .map_or(unserialised, |_| events.len());
        self.write_failures
            .fetch_add(lost as u64, std::sync::atomic::Ordering::SeqCst);
        let error = written
            .err()
            .map_or("an event did not serialise".to_string(), |e| e.to_string());
        tracing::warn!(
            path = %path.display(),
            error = %error,
            events = lost,
            "mesh journal: an append did not reach the disk; the events are held in memory and replicated only"
        );
        Durability::NotDurable
    }

    /// A stream's liveness on this runtime's clock, against `expiry`. The measurement is
    /// local and monotonic — how long since this process saw the beat rise — so two
    /// machines never compare wall clocks and a machine with a wrong clock cannot hold a
    /// dead runtime's claims alive. A stream nobody has ever beaten for is expired, which
    /// is the right answer for a stream learned from a relay that has not heard from it.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use std::time::Duration;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{Journal, StreamLiveness};
    ///
    /// let a = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// let b = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000002",
    ///     "repo".into(), None).unwrap();
    /// let expiry = Duration::from_secs(30);
    ///
    /// assert_eq!(a.liveness(a.own_stream(), expiry), StreamLiveness::Own);
    /// assert_eq!(a.liveness(b.own_stream(), expiry), StreamLiveness::Expired, "never heard of");
    ///
    /// b.beat_own();
    /// a.merge_marks(&b.marks(), &|_| true, expiry);
    /// assert_eq!(a.liveness(b.own_stream(), expiry), StreamLiveness::Live);
    /// ```
    pub fn liveness(&self, stream: &StreamId, expiry: Duration) -> StreamLiveness {
        if *stream == self.own {
            return StreamLiveness::Own;
        }
        let now = Instant::now();
        let inner = self.inner.lock().expect("journal lock");
        match inner.streams.get(stream).and_then(|l| l.fresh_at) {
            Some(t) if now.saturating_duration_since(t) <= expiry => StreamLiveness::Live,
            _ => StreamLiveness::Expired,
        }
    }

    /// Every stream's liveness and time since its beat rose, in stream order. The age
    /// travels with the verdict because "expired" alone is not diagnosable: a stream whose
    /// beat rose a minute ago is a runtime that stopped, and one whose beat was never heard
    /// is a runtime this one has only been told about.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use std::time::Duration;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{Journal, StreamLiveness};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// let all = j.stream_liveness(Duration::from_secs(30));
    /// let (liveness, age) = all[j.own_stream()];
    /// assert_eq!(liveness, StreamLiveness::Own);
    /// assert_eq!(age, None, "no beat has been raised yet");
    ///
    /// j.beat_own();
    /// assert!(j.stream_liveness(Duration::from_secs(30))[j.own_stream()].1.is_some());
    /// ```
    pub fn stream_liveness(
        &self,
        expiry: Duration,
    ) -> BTreeMap<StreamId, (StreamLiveness, Option<Duration>)> {
        let now = Instant::now();
        let inner = self.inner.lock().expect("journal lock");
        inner
            .streams
            .iter()
            .map(|(id, log)| {
                let age = log.fresh_at.map(|t| now.saturating_duration_since(t));
                let liveness = if *id == self.own {
                    StreamLiveness::Own
                } else if age.is_some_and(|a| a <= expiry) {
                    StreamLiveness::Live
                } else {
                    StreamLiveness::Expired
                };
                (id.clone(), (liveness, age))
            })
            .collect()
    }

    /// Whether the session `key` (`<stream>/<session>`, as the fold names it) still makes
    /// progress, on this runtime's clock (I3990). The holder's own runtime judges its own
    /// sessions by their ttl alone; every other runtime adds `grace` — the stream expiry —
    /// because the beat reached it later than it was written, by up to a sync round and a
    /// relay. The holder therefore always reads the claim suspended first.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use std::time::Duration;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal, SessionProgress};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// let key = format!("{}/s1", j.own_stream());
    /// assert_eq!(j.session_progress(&key, Duration::ZERO), SessionProgress::Unreported);
    ///
    /// j.append_own(EventBody::SessionBeat { session: "s1".into(), ttl_seconds: 600, phase: None }).unwrap();
    /// assert_eq!(j.session_progress(&key, Duration::ZERO), SessionProgress::Within);
    ///
    /// // ttl 0: judge me by my stream, as before
    /// j.append_own(EventBody::SessionBeat { session: "s1".into(), ttl_seconds: 0, phase: None }).unwrap();
    /// assert_eq!(j.session_progress(&key, Duration::ZERO), SessionProgress::Unreported);
    /// ```
    pub fn session_progress(&self, key: &str, grace: Duration) -> SessionProgress {
        self.session_progress_at(key, grace, Instant::now())
    }

    /// How long ago, on this runtime's clock, it stored the newest session beat of `key`
    /// (`<stream>/<session>`) that was progress, and the phase its newest beat named; `None`
    /// when the session never beat. What a surface shows as a session's progress (I3990).
    /// The age is `None` for a session that only ever said it waits on a person (I3992): a
    /// mark is not progress, so it starts no clock.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// let key = format!("{}/s1", j.own_stream());
    /// assert!(j.session_beat_age(&key).is_none());
    /// j.append_own(EventBody::SessionBeat { session: "s1".into(), ttl_seconds: 600,
    ///     phase: Some("blocked: permission dialog".into()) }).unwrap();
    /// let (age, phase) = j.session_beat_age(&key).unwrap();
    /// assert_eq!((age, phase.as_deref()), (None, Some("blocked: permission dialog")));
    /// j.append_own(EventBody::SessionBeat { session: "s1".into(), ttl_seconds: 600,
    ///     phase: Some("waiting on CI".into()) }).unwrap();
    /// let (age, phase) = j.session_beat_age(&key).unwrap();
    /// assert!(age.is_some());
    /// assert_eq!(phase.as_deref(), Some("waiting on CI"));
    /// ```
    pub fn session_beat_age(&self, key: &str) -> Option<(Option<Duration>, Option<String>)> {
        let (stream, session) = key.split_once('/')?;
        let stream = StreamId::parse(stream)?;
        let inner = self.inner.lock().expect("journal lock");
        let (stored, ttl, phase) = inner.streams.get(&stream)?.session_beats.get(session)?;
        Some(((*ttl > 0).then(|| stored.elapsed()), phase.clone()))
    }

    /// [`Journal::session_progress`] measured at `now`: what the tests use to age a beat
    /// without sleeping.
    pub(crate) fn session_progress_at(
        &self,
        key: &str,
        grace: Duration,
        now: Instant,
    ) -> SessionProgress {
        let Some((stream, session)) = key
            .split_once('/')
            .and_then(|(s, session)| Some((StreamId::parse(s)?, session)))
        else {
            return SessionProgress::Unreported;
        };
        let inner = self.inner.lock().expect("journal lock");
        let Some((stored, ttl)) = inner.streams.get(&stream).and_then(|log| {
            log.session_beats
                .get(session)
                .map(|(at, ttl, _)| (*at, *ttl))
        }) else {
            return SessionProgress::Unreported;
        };
        if ttl == 0 {
            return SessionProgress::Unreported;
        }
        let grace = if stream == self.own {
            Duration::ZERO
        } else {
            grace
        };
        let age = now.saturating_duration_since(stored);
        if age <= Duration::from_secs(u64::from(ttl)) + grace {
            SessionProgress::Within
        } else {
            SessionProgress::Silent {
                ttl_seconds: ttl,
                age,
            }
        }
    }

    /// Every held event, in stream-then-sequence order. Events waiting for a gap are not
    /// here: what this returns is what the journal is prepared to stand behind, and the
    /// fold takes it whole, which is why the order it comes out in does not matter to the
    /// result.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let a = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// let b = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000002",
    ///     "repo".into(), None).unwrap();
    /// let first = a.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// let second = a.append_own(EventBody::SessionClosed { session: "s2".into() }).unwrap();
    ///
    /// // an event still waiting for the gap ahead of it is not yet held
    /// b.ingest(&[second], &|_| Ok(()));
    /// assert!(b.events().is_empty());
    /// b.ingest(&[first], &|_| Ok(()));
    /// assert_eq!(b.events().len(), 2);
    /// assert_eq!(b.events()[0].seq, 1, "stream order, whatever the arrival order was");
    /// ```
    pub fn events(&self) -> Vec<MeshEvent> {
        let inner = self.inner.lock().expect("journal lock");
        inner
            .streams
            .values()
            .flat_map(|log| log.events.values().cloned())
            .collect()
    }

    /// Held events whose Lamport stamp is above `after`, in Lamport order, at most `limit`.
    ///
    /// The Lamport stamp is what a reader can resume from: it rises with causality rather
    /// than with anybody's clock, so a caller that remembers the last stamp it saw reads
    /// each event once however the machines involved disagree about the time. This is what
    /// `mesh events --after` is.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// let first = j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// j.append_own(EventBody::SessionClosed { session: "s2".into() }).unwrap();
    ///
    /// assert_eq!(j.events_after(0, 100).len(), 2, "from the beginning");
    /// let rest = j.events_after(first.lamport, 100);
    /// assert_eq!(rest.len(), 1, "resumed where the reader left off");
    /// assert!(rest[0].lamport > first.lamport);
    /// assert_eq!(j.events_after(0, 1).len(), 1, "one page");
    /// ```
    pub fn events_after(&self, after: u64, limit: usize) -> Vec<MeshEvent> {
        let ordered: Vec<MeshEvent> = self
            .events()
            .into_iter()
            .filter(|e| e.lamport > after)
            .map(|e| (causal_key(&e), e))
            .collect::<BTreeMap<_, _>>()
            .into_values()
            .collect();
        // A page never ends inside a run of equal stamps: the next page resumes after the
        // last stamp this one carries, so an event that shares it and was cut off would never
        // be read. Such a run is as long as the streams that wrote concurrently, not unbounded.
        let mut page = limit.min(ordered.len());
        if let Some(last) = page.checked_sub(1).map(|i| ordered[i].lamport) {
            while page < ordered.len() && ordered[page].lamport == last {
                page += 1;
            }
        }
        ordered.into_iter().take(page).collect()
    }

    /// At most `limit` events this run applied after `cursor`, in Lamport order, and the
    /// cursor of the next page; the whole journal from the beginning when `cursor` is `None`.
    ///
    /// The walk is by arrival, not by stamp, and that is what makes it complete: a runtime
    /// partitioned away keeps stamping with its own clock, so when the link returns its
    /// events arrive stamped at or below a position a stamp walk already passed
    /// ([`Journal::events_after`] never returns them). Every event is numbered when it is
    /// applied to its stream, and a duplicate is never applied twice, so a walk resumed from
    /// each answered cursor returns every event of the journal exactly once, the late ones
    /// included. Numbers belong to this run: a cursor another run issued is refused with
    /// [`CursorError::Stale`], never read as a position it does not name.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// j.append_own(EventBody::SessionClosed { session: "s2".into() }).unwrap();
    ///
    /// let (first, cursor) = j.events_since(None, 1).unwrap();
    /// assert_eq!(first.len(), 1, "one page");
    /// let (rest, end) = j.events_since(Some(&cursor), 100).unwrap();
    /// assert_eq!(rest.len(), 1, "resumed where the reader left off");
    /// assert!(j.events_since(Some(&end), 100).unwrap().0.is_empty(), "and nothing twice");
    /// ```
    pub fn events_since(
        &self,
        cursor: Option<&Cursor>,
        limit: usize,
    ) -> Result<(Vec<MeshEvent>, Cursor), CursorError> {
        self.events_since_shown(cursor, limit, |_| true)
    }

    /// [`Journal::events_since`] of only the events `shown` keeps: an event it leaves out
    /// moves the cursor past it without counting toward `limit`, so a page is short only at
    /// the end of the journal and a walk resumed from each cursor still misses none. This is
    /// how `mesh.events` leaves the session beats out of a walk by cursor (I3990).
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal, MeshEvent};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// j.append_own(EventBody::SessionBeat { session: "s1".into(), ttl_seconds: 60,
    ///     phase: None }).unwrap();
    /// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    ///
    /// let no_beats = |e: &MeshEvent| e.kind() != "session_beat";
    /// let (first, cursor) = j.events_since_shown(None, 1, no_beats).unwrap();
    /// assert_eq!(first.len(), 1, "the beat is passed over, not counted");
    /// assert_eq!(first[0].kind(), "session_closed");
    /// assert!(j.events_since_shown(Some(&cursor), 100, no_beats).unwrap().0.is_empty());
    /// ```
    pub fn events_since_shown(
        &self,
        cursor: Option<&Cursor>,
        limit: usize,
        shown: impl Fn(&MeshEvent) -> bool,
    ) -> Result<(Vec<MeshEvent>, Cursor), CursorError> {
        let instance = self.own.instance();
        let from = match cursor {
            Some(c) if c.instance != instance => {
                return Err(CursorError::Stale {
                    issued_by: c.instance.clone(),
                    current: instance.to_string(),
                });
            }
            Some(c) => c.arrival,
            None => 0,
        };
        let inner = self.inner.lock().expect("journal lock");
        let mut last = from;
        let mut page = Vec::new();
        for (&arrival, (stream, seq)) in inner.arrivals.range(from.saturating_add(1)..) {
            if page.len() >= limit {
                break;
            }
            page.extend(
                inner
                    .streams
                    .get(stream)
                    .and_then(|l| l.events.get(seq))
                    .filter(|e| shown(e))
                    .cloned(),
            );
            last = arrival;
        }
        page.sort_by_cached_key(causal_key);
        let next = Cursor {
            instance: instance.to_string(),
            arrival: last,
        };
        Ok((page, next))
    }

    /// The cursor that names everything this run has applied so far: where a reader who has
    /// just read the journal as it stands resumes, so that only what comes next is returned.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// let head = j.head_cursor();
    /// assert!(j.events_since(Some(&head), 100).unwrap().0.is_empty());
    /// ```
    pub fn head_cursor(&self) -> Cursor {
        Cursor {
            instance: self.own.instance().to_string(),
            arrival: self.inner.lock().expect("journal lock").arrived,
        }
    }

    /// Drop every stream that has been expired for longer than `retention` and that nothing
    /// still needs, when the journal is over its bound — [`MAX_EVENTS`] events, three
    /// quarters of [`MAX_STREAMS`] streams or three quarters of its byte budget
    /// ([`Journal::open_budgeted`]) — or `force` is set; the file is
    /// rewritten to what remains. Only dead streams go, so no live claim can lose its
    /// release to compaction.
    ///
    /// A node that holds [`NODE_COMPACTION_STREAMS`] streams or [`NODE_COMPACTION_EVENTS`]
    /// events is due on its own, whatever the journal's size: its dead streams go by the same
    /// rule, the other nodes' stay. One machine's worktrees share its key and every server
    /// restart is a new stream, so without this a machine's own runs would fill its quota and
    /// nothing would ever free it — the journal-wide bounds are out of one node's reach — and
    /// every later event of a sibling would be refused here, its claims and their releases
    /// with it.
    ///
    /// What makes dropping events safe is what is kept. Only a stream that has been silent
    /// well past its expiry goes, so no claim can lose the release that would have ended it.
    /// A dead stream stays while it holds a published handover nobody has taken, because a
    /// handover is continuity somebody may still be waiting to pick up — for at most
    /// `handovers` past the retention ([`HANDOVER_RETENTION`] in a running server), counted on
    /// this runtime's clock or from the handover's signed publication time, whichever lapses
    /// first, or its node's quota would fill with the dead. And a dead stream stays while it holds the
    /// taking of a handover or the answer to a review that stays, so that a handover that is
    /// still offered never looks untaken again and an answered review never opens again.
    /// Who took what and who answered what are read by the fold ([`super::state::fold`]),
    /// the one reading every surface shows.
    ///
    /// A stream whose beat was never heard here counts as silent from when this journal
    /// learned of it, so the streams a restart reloads are not taken for dead before their
    /// runtimes could be heard. What is dropped leaves a tombstone carrying the sequence it
    /// reached, so a peer that still holds the stream is not sent it all over again, and the
    /// beat it was last heard at, which a stream that returns must rise above
    /// ([`Journal::merge_marks`]).
    ///
    /// ```
    /// use std::sync::Arc;
    /// use std::time::Duration;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, HandoverBody, Journal, HANDOVER_RETENTION};
    ///
    /// let a = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// let b = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000002",
    ///     "repo".into(), None).unwrap();
    /// a.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    /// b.ingest(&a.missing_for(&b.marks(), 1 << 20), &|_| Ok(()));
    /// assert_eq!(b.events().len(), 1);
    ///
    /// // under its bounds, compaction does nothing unless it is asked
    /// let zero = Duration::ZERO;
    /// assert_eq!(b.compact(zero, zero, HANDOVER_RETENTION, false), 0);
    ///
    /// // asked, the silent stream goes, and its mark stays so it is not re-sent
    /// assert_eq!(b.compact(zero, zero, HANDOVER_RETENTION, true), 1);
    /// assert!(b.events().is_empty());
    /// assert_eq!(b.marks()[a.own_stream()].seq, 1, "the tombstone remembers how far it got");
    ///
    /// // a handover nobody has taken keeps its stream, until the handover retention passes
    /// let c = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000003",
    ///     "repo".into(), None).unwrap();
    /// let body = "# Objective\nship\n".to_string();
    /// let handover = HandoverBody { id: HandoverBody::digest_of(&body), task: None, issue: None,
    ///     milestone: None, branch: None, head: None, created_at: None, name: None, body };
    /// c.append_own(EventBody::HandoverPublished { handover }).unwrap();
    /// b.ingest(&c.missing_for(&b.marks(), 1 << 20), &|_| Ok(()));
    /// assert_eq!(b.compact(zero, zero, HANDOVER_RETENTION, true), 0);
    /// assert_eq!(b.compact(zero, zero, zero, true), 1);
    /// ```
    pub fn compact(
        &self,
        expiry: Duration,
        retention: Duration,
        handovers: Duration,
        force: bool,
    ) -> u64 {
        let now = Instant::now();
        let mut inner = self.inner.lock().expect("journal lock");
        let total: usize = inner.streams.values().map(|l| l.events.len()).sum();
        let over = force
            || total > MAX_EVENTS
            || inner.streams.len() > MAX_STREAMS * 3 / 4
            || inner.held_bytes() > inner.byte_budget / 4 * 3;
        // streams and events (held and pending, as the quota counts them) per node
        let mut per_node: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for (id, log) in &inner.streams {
            let node = per_node.entry(id.node()).or_default();
            node.0 += 1;
            node.1 += log.events.len() + log.pending.len();
        }
        let crowded: Vec<String> = per_node
            .into_iter()
            .filter(|(_, (streams, events))| {
                *streams >= NODE_COMPACTION_STREAMS || *events >= NODE_COMPACTION_EVENTS
            })
            .map(|(node, _)| node.to_string())
            .collect();
        if !over && crowded.is_empty() {
            return 0;
        }
        let due: BTreeSet<StreamId> = inner
            .streams
            .iter()
            .filter(|(id, log)| {
                **id != self.own
                    && (over || crowded.iter().any(|node| node == id.node()))
                    && log.silent_for(now) > expiry + retention
            })
            .map(|(id, _)| id.clone())
            .collect();
        // Either clock lapses the offer: this runtime's restarts with every server, the
        // author's signed publication time does not (HANDOVER_RETENTION).
        let lapse = expiry + retention + handovers;
        let wall = super::protocol::now();
        let offer_lapsed = |log: &StreamLog| {
            log.silent_for(now) > lapse || log.handover_age(wall).is_some_and(|age| age > lapse)
        };
        let dead = unneeded(&inner.streams, due, &offer_lapsed);
        let mut dropped = 0u64;
        let gone: BTreeSet<StreamId> = dead.iter().cloned().collect();
        inner
            .arrivals
            .retain(|_, (stream, _)| !gone.contains(stream));
        for id in dead {
            if let Some(log) = inner.streams.remove(&id) {
                dropped += log.events.len() as u64;
                if inner.tombstones.len() >= MAX_STREAMS * 4 {
                    if let Some(first) = inner.tombstones.keys().next().cloned() {
                        inner.tombstones.remove(&first);
                    }
                }
                let tombstone = Tombstone {
                    seq: log.high_water(),
                    beat: log.beat,
                };
                inner.tombstones.insert(id.clone(), tombstone);
            }
        }
        inner.tallies.compacted += dropped;
        if dropped > 0 {
            if let Some(path) = &self.path {
                let mut text = String::new();
                for event in inner.streams.values().flat_map(|l| l.events.values()) {
                    if let Ok(line) = serde_json::to_string(event) {
                        text.push_str(&line);
                        text.push('\n');
                    }
                }
                // A new file, synced, renamed over the old one: a crash leaves the old journal
                // or the new one, never a mix of both. What the reload left unread beyond its
                // bound is copied into the new file, byte for byte, rather than dropped.
                let tmp = path.with_extension("jsonl.tmp");
                let tail = inner.unread_tail.clone();
                let replaced = match &tail {
                    None => write_synced(&tmp, &text),
                    Some(range) => write_synced_with_tail(&tmp, &text, path, range.clone()),
                }
                .and_then(|()| std::fs::rename(&tmp, path));
                match replaced {
                    Ok(()) => {
                        sync_parent(path);
                        inner.unread_tail = tail.map(|range| {
                            let start = text.len() as u64;
                            start..start + (range.end - range.start)
                        });
                    }
                    Err(e) => {
                        let _ = std::fs::remove_file(&tmp);
                        tracing::warn!(path = %path.display(), error = %e, "mesh journal: compaction could not replace the file; the old one stands");
                    }
                }
            }
        }
        dropped
    }

    /// The tallies now: a snapshot of the counters, taken under the lock so that the
    /// numbers in one answer are consistent with each other rather than read one at a time
    /// while the journal moves. This is what `mesh status` and the cooperation status show.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::journal::{EventBody, Journal};
    ///
    /// let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
    ///     "repo".into(), None).unwrap();
    /// j.append_own(EventBody::SessionClosed { session: "s1".into() }).unwrap();
    ///
    /// let snapshot = j.tallies();
    /// assert_eq!(snapshot.written, 1);
    /// assert_eq!(snapshot.events, j.events().len());
    /// assert_eq!(snapshot.received, 0, "nothing came from a peer");
    /// ```
    pub fn tallies(&self) -> JournalTallies {
        let inner = self.inner.lock().expect("journal lock");
        let mut tallies = inner.tallies;
        tallies.streams = inner.streams.len();
        tallies.events = inner.streams.values().map(|l| l.events.len()).sum();
        tallies.pending = inner.streams.values().map(|l| l.pending.len()).sum();
        tallies.opaque = inner
            .streams
            .values()
            .flat_map(|l| l.events.values())
            .filter(|e| e.body().is_none())
            .count();
        tallies.lamport = inner.lamport;
        tallies.held_bytes = inner.held_bytes();
        tallies.byte_budget = inner.byte_budget;
        tallies.write_failures = self
            .write_failures
            .load(std::sync::atomic::Ordering::SeqCst);
        tallies.unreadable = self.unreadable.load(std::sync::atomic::Ordering::SeqCst);
        tallies.unread_bytes = inner
            .unread_tail
            .as_ref()
            .map_or(0, |range| range.end - range.start);
        tallies
    }
}

/// The first `limit` bytes of the journal at `path`, cut after the last whole line, and the
/// byte range left unread when the file is larger: `None` when the file cannot be read. Only
/// what is kept is held in memory; the rest is measured by the file's length, not read.
fn read_bounded(path: &Path, limit: u64) -> Option<(Vec<u8>, Option<std::ops::Range<u64>>)> {
    use std::io::Read;
    let (file, len) = std::fs::File::open(path)
        .and_then(|file| file.metadata().map(|meta| (file, meta.len())))
        .ok()?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).ok()?;
    if len <= limit {
        return Some((bytes, None));
    }
    // A line that straddles the bound is not half-read into an unreadable line: it is the
    // first line of what is left on disk.
    let kept = bytes
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |at| at + 1);
    bytes.truncate(kept);
    Some((bytes, Some(kept as u64..len)))
}

/// [`write_synced`] of `text`, followed by the bytes `range` of `source` copied as they are:
/// the part of the journal a bounded reload left on disk, kept by the compaction that
/// replaces the file. Fails when fewer bytes than the range could be copied.
fn write_synced_with_tail(
    path: &Path,
    text: &str,
    source: &Path,
    range: std::ops::Range<u64>,
) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = owner_only(
        std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true),
    )
    .open(path)?;
    file.write_all(text.as_bytes())?;
    let mut from = std::fs::File::open(source)?;
    from.seek(SeekFrom::Start(range.start))?;
    let want = range.end - range.start;
    let copied = std::io::copy(&mut from.take(want), &mut file)?;
    if copied != want {
        return Err(std::io::Error::other(format!(
            "copied {copied} of the {want} unread byte(s)"
        )));
    }
    file.sync_all()
}

/// Open a journal file for writing as its owner alone: it holds other runtimes' events and
/// handover bodies, which are nobody else's to read on this machine.
fn owner_only(options: &mut std::fs::OpenOptions) -> &mut std::fs::OpenOptions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

/// Append `text` to the journal at `path` and sync it. A file whose last byte is not a
/// newline — the tail a crash tore — gets one first, so the torn line stays one unreadable
/// line and the events appended after it read.
fn append_synced(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = owner_only(
        std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .append(true),
    )
    .open(path)?;
    append_mended(&mut file, text).and_then(|()| file.sync_data())
}

/// Append `text` to `file`, open for reading and appending, after a newline first when its
/// last byte is not one: the torn tail [`append_synced`] mends.
fn append_mended<F>(file: &mut F, text: &str) -> std::io::Result<()>
where
    F: std::io::Read + std::io::Write + std::io::Seek,
{
    use std::io::SeekFrom;
    if file.seek(SeekFrom::End(0))? > 0 {
        let mut last = [0u8; 1];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last[0] != b'\n' {
            file.write_all(b"\n")?;
        }
    }
    file.write_all(text.as_bytes())
}

/// Write `text` to a new file at `path`, owner-only, and sync it before it is renamed anywhere.
fn write_synced(path: &Path, text: &str) -> std::io::Result<()> {
    let mut file = owner_only(
        std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true),
    )
    .open(path)?;
    file.write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
}

/// Sync the directory holding `path`, so a rename into it survives a crash too.
fn sync_parent(path: &Path) {
    if let Some(dir) = path.parent() {
        if let Ok(handle) = std::fs::File::open(dir) {
            let _ = handle.sync_all();
        }
    }
}

/// Of the streams `due` for compaction, the ones nothing still needs. A due stream is needed
/// while it offers a handover nobody has taken and its offer has not lapsed
/// (`offer_lapsed`), while it holds a typed record still open and not superseded (I4665),
/// and while it holds the taking of a handover or the answer to a review
/// whose own stream is needed or not due — to a fixed point, because keeping one stream can
/// keep the stream that answered it. Who took what and who answered what is the fold's
/// reading, so that compaction and every surface agree on it.
fn unneeded(
    streams: &BTreeMap<StreamId, StreamLog>,
    due: BTreeSet<StreamId>,
    offer_lapsed: &dyn Fn(&StreamLog) -> bool,
) -> Vec<StreamId> {
    if due.is_empty() {
        return Vec::new();
    }
    let held: Vec<MeshEvent> = streams
        .values()
        .flat_map(|log| log.events.values().cloned())
        .collect();
    let state = super::state::fold(&held, &|_| StreamLiveness::Expired);
    let mut publishers: BTreeMap<String, Vec<StreamId>> = BTreeMap::new();
    for (id, log) in streams {
        let published = log
            .events
            .values()
            .filter(|e| e.kind() == "handover_published");
        for event in published {
            if let Some(EventBody::HandoverPublished { handover }) = event.body() {
                publishers.entry(handover.id).or_default().push(id.clone());
            }
        }
    }
    let stream_of = |key: &str| key.split_once('/').and_then(|(s, _)| StreamId::parse(s));
    // What each taking and each answer refers to: the streams holding its handover or review.
    let mut refers: Vec<(StreamId, Vec<StreamId>)> = Vec::new();
    let mut kept: BTreeSet<StreamId> = streams
        .keys()
        .filter(|id| !due.contains(*id))
        .cloned()
        .collect();
    for handover in &state.handovers {
        let by = publishers.get(&handover.id).cloned().unwrap_or_default();
        if handover.consumed_by.is_empty() {
            let offering = by.iter().filter(|id| due.contains(*id));
            kept.extend(offering.filter(|id| !offer_lapsed(&streams[*id])).cloned());
        }
        for taker in handover.consumed_by.iter().filter_map(|key| stream_of(key)) {
            refers.push((taker, by.clone()));
        }
    }
    // A typed record still in force is flagged when its author is gone, never deleted
    // (I4665): its stream stays until the record is resolved, withdrawn or superseded.
    let in_force = state.records.iter().filter(|r| {
        r.status == crate::mesh::records::RecordStatus::Open && r.superseded_by.is_empty()
    });
    kept.extend(
        in_force
            .filter_map(|r| stream_of(&r.key))
            .filter(|id| due.contains(id)),
    );
    for review in &state.reviews {
        let Some(asked) = stream_of(&review.key) else {
            continue;
        };
        for answerer in review.answers.iter().filter_map(|a| stream_of(&a.session)) {
            refers.push((answerer, vec![asked.clone()]));
        }
    }
    loop {
        let more: Vec<StreamId> = refers
            .iter()
            .filter(|(from, to)| !kept.contains(from) && to.iter().any(|t| kept.contains(t)))
            .map(|(from, _)| from.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        kept.extend(more);
    }
    due.into_iter().filter(|id| !kept.contains(id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file in memory whose `fail_at`-th seek, read or write fails, counted from one.
    struct Faulty {
        inner: std::io::Cursor<Vec<u8>>,
        ops: usize,
        fail_at: usize,
    }

    impl Faulty {
        fn new(content: &[u8], fail_at: usize) -> Self {
            Self {
                inner: std::io::Cursor::new(content.to_vec()),
                ops: 0,
                fail_at,
            }
        }

        fn step(&mut self) -> std::io::Result<()> {
            self.ops += 1;
            if self.ops == self.fail_at {
                return Err(std::io::Error::other(format!(
                    "operation {} fails",
                    self.ops
                )));
            }
            Ok(())
        }
    }

    impl std::io::Read for Faulty {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.step()?;
            self.inner.read(buf)
        }
    }

    impl std::io::Write for Faulty {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.step()?;
            self.inner.write(buf)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl std::io::Seek for Faulty {
        fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
            self.step()?;
            self.inner.seek(to)
        }
    }

    #[test]
    fn a_torn_tail_is_mended_before_the_append_and_every_failing_step_is_an_error() {
        let mut empty = Faulty::new(b"", 0);
        append_mended(&mut empty, "a\n").unwrap();
        std::io::Write::flush(&mut empty).unwrap();
        assert_eq!(
            empty.inner.get_ref(),
            b"a\n",
            "an empty file takes the text as it is"
        );
        let mut whole = Faulty::new(b"a\n", 0);
        append_mended(&mut whole, "b\n").unwrap();
        assert_eq!(
            whole.inner.get_ref(),
            b"a\nb\n",
            "a whole last line needs no newline"
        );
        let mut torn = Faulty::new(b"a\n{\"to", 0);
        append_mended(&mut torn, "b\n").unwrap();
        assert_eq!(
            torn.inner.get_ref(),
            b"a\n{\"to\nb\n",
            "the torn line stays one line"
        );
        // the length, the last byte's seek, its read, the mending newline, the text
        for step in 1..=5 {
            let mut file = Faulty::new(b"torn", step);
            let failed = append_mended(&mut file, "b\n").expect_err("the step fails");
            assert_eq!(failed.to_string(), format!("operation {step} fails"));
        }
    }

    #[test]
    fn a_journal_path_that_cannot_be_written_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, "x").unwrap();
        // a parent that is a file cannot be created
        assert!(append_synced(&file.join("sub").join("journal"), "a\n").is_err());
        // a path without a parent is opened as it is, and the empty path does not open
        assert!(append_synced(Path::new(""), "a\n").is_err());
        assert!(write_synced(&dir.path().join("missing").join("snapshot"), "a").is_err());
        // a path without a parent has no directory to sync, and that is not an error
        sync_parent(Path::new(""));
        let written = dir.path().join("snapshot");
        write_synced(&written, "a").unwrap();
        sync_parent(&written);
        assert_eq!(std::fs::read_to_string(&written).unwrap(), "a");
        let appended = dir.path().join("journal");
        append_synced(&appended, "a").unwrap();
        append_synced(&appended, "b\n").unwrap();
        assert_eq!(std::fs::read_to_string(&appended).unwrap(), "a\nb\n");
    }

    fn journal(runtime: &str) -> Journal {
        Journal::open(
            Arc::new(NodeIdentity::ephemeral().unwrap()),
            runtime,
            "repo".into(),
            None,
        )
        .unwrap()
    }

    fn opened(j: &Journal, session: &str) -> MeshEvent {
        j.append_own(EventBody::SessionOpened {
            info: SessionInfo::named(session, "test"),
        })
        .unwrap()
    }

    fn accept_all(_: &MeshEvent) -> Result<(), Rejection> {
        Ok(())
    }

    /// A session beat crosses a link as any event does, and each runtime ages it from the
    /// moment it stored it, on its own clock: the writer judges it by its ttl alone, a
    /// reader by its ttl and the grace a relayed beat is owed. A beat over the bound is
    /// refused on both sides, and the phase a beat names travels with it (I3990).
    #[test]
    fn a_session_beat_round_trips_and_is_aged_on_the_readers_clock() {
        let a = journal("0000000000000001");
        let b = journal("0000000000000002");
        a.append_own(EventBody::SessionBeat {
            session: "board-p1".into(),
            ttl_seconds: 8,
            phase: Some("waiting on CI run 42".into()),
        })
        .unwrap();
        let report = b.ingest(&a.missing_for(&b.marks(), 1 << 20), &accept_all);
        assert_eq!(report.accepted, 1, "a known kind, stored and folded");
        let beat = &b.events()[0];
        assert_eq!(beat.kind(), "session_beat");
        assert!(matches!(
            beat.body(),
            Some(EventBody::SessionBeat { ttl_seconds: 8, .. })
        ));
        let (_, phase) = b
            .session_beat_age(&format!("{}/board-p1", a.own_stream()))
            .unwrap();
        assert_eq!(phase.as_deref(), Some("waiting on CI run 42"));

        let key = format!("{}/board-p1", a.own_stream());
        let grace = Duration::from_secs(30);
        let now = Instant::now();
        assert_eq!(
            a.session_progress_at(&key, grace, now),
            SessionProgress::Within
        );
        assert_eq!(
            b.session_progress_at(&key, grace, now),
            SessionProgress::Within
        );
        // nine seconds on: past the ttl for the writer, within ttl and grace for the reader
        let later = now + Duration::from_secs(9);
        assert!(matches!(
            a.session_progress_at(&key, grace, later),
            SessionProgress::Silent { ttl_seconds: 8, .. }
        ));
        assert_eq!(
            b.session_progress_at(&key, grace, later),
            SessionProgress::Within
        );
        // and past both
        let gone = now + Duration::from_secs(39);
        assert!(!b.session_progress_at(&key, grace, gone).holds());
        // a session that never beat is judged by its stream alone
        let other = format!("{}/board-p2", a.own_stream());
        assert_eq!(
            b.session_progress_at(&other, grace, gone),
            SessionProgress::Unreported
        );

        let unbounded = EventBody::SessionBeat {
            session: "s1".into(),
            ttl_seconds: MAX_SESSION_TTL_SECONDS + 1,
            phase: None,
        };
        assert!(unbounded.validate().is_err());
        assert!(a.append_own(unbounded).is_err());
        let rambling = EventBody::SessionBeat {
            session: "s1".into(),
            ttl_seconds: 8,
            phase: Some("waiting\non two lines".into()),
        };
        assert!(rambling.validate().is_err(), "a phase is one line");
        // the field is optional on the wire: a beat without it reads, and says no phase
        let bare = serde_json::json!({ "kind": "session_beat", "session": "s1", "ttl_seconds": 8 });
        assert_eq!(
            serde_json::from_value::<EventBody>(bare).unwrap(),
            EventBody::SessionBeat {
                session: "s1".into(),
                ttl_seconds: 8,
                phase: None
            }
        );
    }

    /// I3992: a beat that says the session waits on a person replaces the phase on the
    /// writer and on every reader, and moves no progress clock — a session that only ever
    /// said it waits gets none, and is judged by its stream as before. The next beat that
    /// is progress clears the mark and restarts the clock.
    #[test]
    fn a_wait_on_a_person_is_shown_and_is_not_progress() {
        let a = journal("0000000000000001");
        let b = journal("0000000000000002");
        let beat = |session: &str, phase: Option<&str>| EventBody::SessionBeat {
            session: session.into(),
            ttl_seconds: 8,
            phase: phase.map(str::to_string),
        };
        let worker = format!("{}/worker", a.own_stream());
        let idle = format!("{}/idle", a.own_stream());
        a.append_own(beat("worker", Some("editing"))).unwrap();
        std::thread::sleep(Duration::from_millis(30));
        a.append_own(beat("worker", Some("blocked: permission dialog")))
            .unwrap();
        a.append_own(beat("idle", Some("blocked: awaiting input")))
            .unwrap();
        b.ingest(&a.missing_for(&b.marks(), 1 << 20), &accept_all);
        for j in [&a, &b] {
            let (age, phase) = j.session_beat_age(&worker).unwrap();
            assert_eq!(phase.as_deref(), Some("blocked: permission dialog"));
            if std::ptr::eq(j, &a) {
                assert!(
                    age.unwrap() >= Duration::from_millis(30),
                    "the mark did not move the clock the progress set"
                );
            }
            let (age, phase) = j.session_beat_age(&idle).unwrap();
            assert_eq!(
                (age, phase.as_deref()),
                (None, Some("blocked: awaiting input"))
            );
            assert_eq!(
                j.session_progress(&idle, Duration::ZERO),
                SessionProgress::Unreported,
                "a mark starts no clock"
            );
        }
        // the next real work clears the mark and is progress again
        a.append_own(beat("worker", None)).unwrap();
        let (age, phase) = a.session_beat_age(&worker).unwrap();
        assert!(age.unwrap() < Duration::from_millis(30));
        assert_eq!(phase, None);
        a.append_own(beat("idle", None)).unwrap();
        assert_eq!(
            a.session_progress(&idle, Duration::ZERO),
            SessionProgress::Within
        );
    }

    /// A beat names its session by the identifier the session opened under, and a release
    /// its claim by the claim's: neither is free text. The reason a runtime gives for a
    /// release it decided is one bounded line (I3990), and the typed body's kind is the
    /// wire word a peer reads.
    #[test]
    fn a_beat_and_a_release_name_identifiers_and_a_release_reason_is_one_line() {
        let beat = EventBody::SessionBeat {
            session: "board-p1".into(),
            ttl_seconds: 8,
            phase: None,
        };
        assert_eq!(beat.kind(), "session_beat");
        assert!(KNOWN_KINDS.contains(&beat.kind()));
        assert!(beat.validate().is_ok());
        let unnamed = EventBody::SessionBeat {
            session: "two words".into(),
            ttl_seconds: 8,
            phase: None,
        };
        let refused = unnamed.validate().unwrap_err();
        assert!(
            refused.contains("session 'two words' is not an identifier"),
            "{refused}"
        );

        let released = |claim: &str, reason: Option<&str>| EventBody::ClaimReleased {
            claim: claim.into(),
            reason: reason.map(Into::into),
        };
        assert!(released("c-1", Some("overtaken while silent"))
            .validate()
            .is_ok());
        let unclaimed = released("not/a claim", None).validate().unwrap_err();
        assert!(
            unclaimed.contains("claim 'not/a claim' is not an identifier"),
            "{unclaimed}"
        );
        let two_lines = released("c-1", Some("overtaken\nwhile silent"))
            .validate()
            .unwrap_err();
        assert!(
            two_lines.contains("reason is over 256 bytes"),
            "{two_lines}"
        );
        let long = "x".repeat(257);
        assert!(released("c-1", Some(&long)).validate().is_err());
    }

    /// Progress is read of a session key `<stream>/<session>` alone: a key without a stream,
    /// with one that is not a stream id, of a stream this journal never heard or of a session
    /// that never beat has no beat age and is unreported — judged by its stream, as before
    /// I3990 — and only a silent session's claims stop holding.
    #[test]
    fn a_key_that_names_no_beaten_session_is_unreported_and_has_no_beat_age() {
        let j = journal("0000000000000001");
        j.append_own(EventBody::SessionBeat {
            session: "s1".into(),
            ttl_seconds: 600,
            phase: Some("waiting on CI".into()),
        })
        .unwrap();
        let own = format!("{}/s1", j.own_stream());
        assert_eq!(
            j.session_progress(&own, Duration::ZERO),
            SessionProgress::Within
        );
        assert!(j.session_beat_age(&own).is_some());
        let stranger = journal("0000000000000002");
        let elsewhere = format!("{}/s1", stranger.own_stream());
        for key in [
            "s1".to_string(),
            "not-a-stream/s1".to_string(),
            elsewhere,
            format!("{}/s2", j.own_stream()),
        ] {
            assert_eq!(
                j.session_progress(&key, Duration::ZERO),
                SessionProgress::Unreported,
                "{key}"
            );
            assert!(j.session_beat_age(&key).is_none(), "{key}");
        }
        assert!(SessionProgress::Within.holds());
        assert!(
            SessionProgress::Unreported.holds(),
            "the stream rule decides"
        );
        let silent = SessionProgress::Silent {
            ttl_seconds: 8,
            age: Duration::from_secs(9),
        };
        assert!(!silent.holds());
    }

    #[test]
    fn own_events_are_dense_signed_and_lamport_stamped() {
        let j = journal("0000000000000001");
        let a = opened(&j, "s1");
        let b = opened(&j, "s2");
        assert_eq!((a.seq, b.seq), (1, 2));
        assert!(b.lamport > a.lamport);
        assert!(verify(&a.pk, &a.signing_bytes(), &a.sig));
        assert_eq!(j.marks()[j.own_stream()].seq, 2);
    }

    #[test]
    fn replication_sends_only_what_the_peer_lacks() {
        let a = journal("0000000000000001");
        let b = journal("0000000000000002");
        opened(&a, "s1");
        opened(&a, "s2");
        let first = a.missing_for(&b.marks(), usize::MAX);
        assert_eq!(first.len(), 2);
        assert_eq!(b.ingest(&first, &accept_all).accepted, 2);
        assert!(
            a.missing_for(&b.marks(), usize::MAX).is_empty(),
            "nothing left to send: marks converge, so replication stops"
        );
    }

    #[test]
    fn a_relay_carries_events_it_cannot_forge() {
        let a = journal("0000000000000001");
        let b = journal("0000000000000002");
        let c = journal("0000000000000003");
        opened(&a, "s1");
        b.ingest(&a.missing_for(&b.marks(), usize::MAX), &accept_all);
        // B relays A's event to C: C verifies A's signature, not B's word.
        let relayed = b.missing_for(&c.marks(), usize::MAX);
        assert_eq!(relayed.len(), 1);
        assert_eq!(relayed[0].stream, *a.own_stream());
        assert_eq!(c.ingest(&relayed, &accept_all).accepted, 1);
        // A tampering relay is caught at the consumer.
        let mut forged = relayed[0].clone();
        forged.body = serde_json::json!({"kind": "session_closed", "session": "s1"});
        let d = journal("0000000000000004");
        let report = d.ingest(&[forged], &accept_all);
        assert_eq!(report.rejected.get(&Rejection::Signature), Some(&1));
    }

    #[test]
    fn out_of_order_delivery_waits_for_the_gap() {
        let a = journal("0000000000000001");
        let b = journal("0000000000000002");
        let e1 = opened(&a, "s1");
        let e2 = opened(&a, "s2");
        let e3 = opened(&a, "s3");
        let report = b.ingest(&[e3.clone(), e2.clone()], &accept_all);
        assert_eq!((report.accepted, report.pending), (0, 2));
        assert_eq!(b.marks()[a.own_stream()].seq, 0, "a gap holds the mark");
        let report = b.ingest(&[e1], &accept_all);
        assert_eq!(
            report.accepted, 3,
            "the gap closes and its successors apply"
        );
        assert_eq!(b.marks()[a.own_stream()].seq, 3);
    }

    #[test]
    fn hostile_events_are_refused_by_reason() {
        let a = journal("0000000000000001");
        let b = journal("0000000000000002");
        let good = opened(&a, "s1");

        let mut other_repo = good.clone();
        other_repo.repo = "elsewhere".into();
        other_repo.sig = String::new();
        let wrong_version = MeshEvent {
            v: 2,
            ..good.clone()
        };
        let mut stolen_stream = good.clone();
        stolen_stream.stream = b.own_stream().clone();
        let mut huge = good.clone();
        huge.body = serde_json::json!({"kind": "future", "blob": "x".repeat(MAX_EVENT_BYTES)});

        let r = b.ingest(
            &[other_repo, wrong_version, stolen_stream, huge],
            &accept_all,
        );
        assert_eq!(r.rejected.get(&Rejection::Signature), Some(&1));
        assert_eq!(r.rejected.get(&Rejection::Version), Some(&1));
        assert_eq!(r.rejected.get(&Rejection::Identity), Some(&1));
        assert_eq!(r.rejected.get(&Rejection::Oversized), Some(&1));
        let untrusted = b.ingest(&[good], &|_| Err(Rejection::Untrusted));
        assert_eq!(untrusted.rejected.get(&Rejection::Untrusted), Some(&1));
        assert!(b.events().is_empty());
    }

    #[test]
    fn a_repository_mismatch_is_refused_even_when_signed() {
        let foreign = Journal::open(
            Arc::new(NodeIdentity::ephemeral().unwrap()),
            "0000000000000001",
            "another-repository".into(),
            None,
        )
        .unwrap();
        let e = opened(&foreign, "s1");
        let ours = journal("0000000000000002");
        let r = ours.ingest(&[e], &accept_all);
        assert_eq!(r.rejected.get(&Rejection::Repository), Some(&1));
    }

    #[test]
    fn an_unknown_kind_is_held_and_relayed_but_a_bad_known_kind_is_refused() {
        let a = journal("0000000000000001");
        let b = journal("0000000000000002");
        // A future executable's event, signed properly.
        let mut future = opened(&a, "s1");
        future.body = serde_json::json!({"kind": "vote_cast", "ballot": 7});
        future.seq = 1;
        future.sig = a.identity.sign(&future.signing_bytes());
        assert_eq!(b.ingest(&[future], &accept_all).accepted, 1);
        assert_eq!(b.tallies().opaque, 1);

        let mut bad = opened(&a, "s2");
        bad.body = serde_json::json!({"kind": "claim_acquired", "claim": "c", "session": "s", "scope": ["/etc/passwd"]});
        bad.sig = a.identity.sign(&bad.signing_bytes());
        let r = b.ingest(&[bad], &accept_all);
        assert_eq!(r.rejected.get(&Rejection::Bounds), Some(&1));
    }

    #[test]
    fn bounds_are_checked_before_signing() {
        let j = journal("0000000000000001");
        let err = j.append_own(EventBody::ClaimAcquired {
            claim: "c1".into(),
            session: "s1".into(),
            scope: vec!["../outside".into()],
            intent: None,
            mode: ClaimMode::Exclusive,
            issue: None,
        });
        assert!(err.is_err());
        assert!(j.events().is_empty());
    }

    #[test]
    fn beats_relay_freshness_without_comparing_clocks() {
        let a = journal("0000000000000001");
        let b = journal("0000000000000002");
        let c = journal("0000000000000003");
        let expiry = Duration::from_secs(30);
        assert_eq!(
            b.liveness(a.own_stream(), expiry),
            StreamLiveness::Expired,
            "never heard"
        );
        a.beat_own();
        b.merge_marks(&a.marks(), &|_| true, expiry);
        assert_eq!(b.liveness(a.own_stream(), expiry), StreamLiveness::Live);
        // C hears A only through B.
        c.merge_marks(&b.marks(), &|_| true, expiry);
        assert_eq!(c.liveness(a.own_stream(), expiry), StreamLiveness::Live);
        // An old beat relayed with a huge age is clamped to the expiry, never fresh.
        let d = journal("0000000000000004");
        let mut stale = b.marks();
        stale.get_mut(a.own_stream()).unwrap().age_ms = Some(u64::MAX);
        d.merge_marks(&stale, &|_| true, expiry);
        assert_eq!(d.liveness(a.own_stream(), expiry), StreamLiveness::Expired);
        assert_eq!(d.liveness(d.own_stream(), expiry), StreamLiveness::Own);
    }

    #[test]
    fn a_relay_cannot_mint_a_beat_and_an_untrusted_origin_is_not_heard() {
        let a = journal("0000000000000001");
        let b = journal("0000000000000002");
        let expiry = Duration::from_secs(30);
        a.beat_own();
        let genuine = a.marks();
        // A relay raises A's beat to the ceiling: the signature no longer covers it.
        let mut forged = genuine.clone();
        forged.get_mut(a.own_stream()).unwrap().beat = u64::MAX;
        b.merge_marks(&forged, &|_| true, expiry);
        assert_eq!(b.liveness(a.own_stream(), expiry), StreamLiveness::Expired);
        // An unsigned mark is ignored, and creates no stream.
        let mut unsigned = genuine.clone();
        unsigned.get_mut(a.own_stream()).unwrap().sig = None;
        b.merge_marks(&unsigned, &|_| true, expiry);
        assert_eq!(b.tallies().streams, 1, "only B's own stream exists");
        // A genuine beat from an origin the policy does not trust is not heard.
        b.merge_marks(&genuine, &|_| false, expiry);
        assert_eq!(b.liveness(a.own_stream(), expiry), StreamLiveness::Expired);
        // And the genuine, trusted beat is.
        b.merge_marks(&genuine, &|_| true, expiry);
        assert_eq!(b.liveness(a.own_stream(), expiry), StreamLiveness::Live);
        // A later beat after the original one cannot be replayed backwards.
        a.beat_own();
        b.merge_marks(&a.marks(), &|_| true, expiry);
        b.merge_marks(&genuine, &|_| true, expiry);
        assert_eq!(b.marks()[a.own_stream()].beat, 2);
    }

    #[test]
    fn a_stream_id_off_the_wire_is_parsed_or_refused() {
        let bad: Result<StreamId, _> = serde_json::from_value(serde_json::json!("x"));
        assert!(
            bad.is_err(),
            "an unparsed stream id would panic a later slice"
        );
        let marks: Result<Marks, _> =
            serde_json::from_value(serde_json::json!({"x": {"seq": 1, "beat": 1}}));
        assert!(marks.is_err());
    }

    #[test]
    fn one_node_gets_a_bounded_share_of_the_journal() {
        let own = journal("0000000000000002");
        let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
        let mut refused = 0;
        for slot in 0..(MAX_STREAMS_PER_NODE + 4) {
            let j = Journal::open(
                Arc::clone(&identity),
                &format!("{slot:016x}"),
                "repo".into(),
                None,
            )
            .unwrap();
            let event = opened(&j, "s1");
            refused += own.ingest(&[event], &accept_all).rejected_total();
        }
        assert_eq!(
            refused, 4,
            "the streams past the per-node quota are refused"
        );
    }

    #[test]
    fn a_compacted_stream_is_not_sent_again() {
        let a = journal("0000000000000001");
        let b = journal("0000000000000002");
        opened(&a, "s1");
        b.ingest(&a.missing_for(&b.marks(), usize::MAX), &accept_all);
        assert_eq!(
            b.compact(Duration::ZERO, Duration::ZERO, HANDOVER_RETENTION, true),
            1
        );
        assert_eq!(
            b.marks()[a.own_stream()].seq,
            1,
            "the tombstone keeps the mark"
        );
        assert!(a.missing_for(&b.marks(), usize::MAX).is_empty());
        let again = b.ingest(&a.events(), &accept_all);
        assert_eq!((again.accepted, again.duplicate), (0, 1));
    }

    fn on_disk(path: &Path, key: &Path) -> Journal {
        Journal::open(
            Arc::new(NodeIdentity::load_or_create(key).unwrap()),
            "0000000000000002",
            "repo".into(),
            Some(path.to_path_buf()),
        )
        .unwrap()
    }

    #[test]
    fn a_torn_tail_is_one_unreadable_line_and_the_next_append_reads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.jsonl");
        let key = dir.path().join("node.json");
        let first = on_disk(&path, &key);
        for name in ["s1", "s2"] {
            first
                .append_own(EventBody::SessionOpened {
                    info: SessionInfo::named(name, "test"),
                })
                .unwrap();
        }
        drop(first);
        // a crash in the middle of an append: half a line, no newline
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        file.write_all(br#"{"stream":"torn","seq":"#).unwrap();
        drop(file);

        let second = on_disk(&path, &key);
        let after_crash = second.tallies();
        assert_eq!(
            after_crash.unreadable, 1,
            "the torn line is counted, not dropped in silence"
        );
        assert_eq!(after_crash.events, 2, "every complete event reloads");
        second
            .append_own(EventBody::SessionOpened {
                info: SessionInfo::named("s3", "test"),
            })
            .unwrap();
        drop(second);

        let third = on_disk(&path, &key);
        let tallies = third.tallies();
        assert_eq!(
            tallies.unreadable, 1,
            "the append after the tear did not fuse into it"
        );
        assert_eq!(tallies.events, 3);
        assert_eq!(tallies.write_failures, 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_append_is_counted_and_the_file_is_the_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("node.json");
        let path = dir.path().join("state").join("journal.jsonl");
        let journal = on_disk(&path, &key);
        journal
            .append_own(EventBody::SessionClosed {
                session: "a".into(),
            })
            .unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            mode, 0o600,
            "the journal holds other runtimes' events: {mode:o}"
        );
        assert_eq!(journal.tallies().write_failures, 0);

        // the file can no longer be written: the event is held, and the loss is counted
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o400)).unwrap();
        let held = journal.append_own(EventBody::SessionClosed {
            session: "b".into(),
        });
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(held.is_ok(), "the event is held in memory and replicated");
        assert_eq!(journal.tallies().write_failures, 1);
        assert!(!crate::mesh::doctor::journal_check(&journal.tallies()).ok);
    }

    #[test]
    fn a_failed_append_is_not_acknowledged_as_durable() {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("node.json");
        let path = dir.path().join("journal.jsonl");
        let journal = on_disk(&path, &key);
        let first = journal
            .append_acknowledged(EventBody::SessionClosed {
                session: "a".into(),
            })
            .unwrap();
        assert_eq!(first.durability, Durability::Synced);

        // the journal's place is taken by a directory: no write can reach the file, for any
        // user, root included — a fault the test can inject without a full disk
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let lost = journal
            .append_acknowledged(EventBody::SessionClosed {
                session: "b".into(),
            })
            .unwrap();
        assert_eq!(
            lost.durability,
            Durability::NotDurable,
            "a write that failed is never acknowledged as durable"
        );
        assert!(!lost.durability.is_on_disk());
        assert!(
            journal.events().iter().any(|e| e.id() == lost.event.id()),
            "the event is still held, and offered to peers"
        );
        assert_eq!(journal.tallies().write_failures, 1);
        assert!(!crate::mesh::doctor::journal_check(&journal.tallies()).ok);
    }

    /// The bytes of `events`, one line each, as the journal writes them.
    fn lines_of(events: &[MeshEvent]) -> Vec<Vec<u8>> {
        events
            .iter()
            .map(|e| {
                let mut line = serde_json::to_vec(e).unwrap();
                line.push(b'\n');
                line
            })
            .collect()
    }

    #[test]
    fn a_reload_is_bounded_and_the_unread_part_is_counted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.jsonl");
        let writer = on_disk(&path, &dir.path().join("writer.json"));
        let written: Vec<MeshEvent> = (1..=5).map(|n| opened(&writer, &format!("s{n}"))).collect();
        drop(writer);
        let lines = lines_of(&written);
        assert_eq!(std::fs::read(&path).unwrap(), lines.concat());
        let whole: u64 = lines.iter().map(|l| l.len() as u64).sum();
        let kept: u64 = lines[..2].iter().map(|l| l.len() as u64).sum();

        // the bound falls three bytes into the third line: two lines are read, and the third
        // is not torn into an unreadable one — it is the first line of what is left on disk
        let bounded = Journal::open_bounded(
            Arc::new(NodeIdentity::ephemeral().unwrap()),
            "0000000000000003",
            "repo".into(),
            Some(path.clone()),
            &accept_all,
            kept + 3,
        )
        .unwrap();
        let tallies = bounded.tallies();
        assert_eq!(tallies.events, 2, "what lies within the bound reloads");
        assert_eq!(
            tallies.unreadable, 0,
            "a line cut by the bound is not unreadable"
        );
        assert_eq!(
            tallies.unread_bytes,
            whole - kept,
            "the rest is counted, to the byte"
        );
        let check = crate::mesh::doctor::journal_check(&tallies);
        assert!(
            !check.ok,
            "mesh doctor names a journal it did not read whole"
        );
        assert!(check.detail.contains(&format!("{} byte(s)", whole - kept)));

        // within the bound, nothing is left unread
        let whole_read = Journal::open_bounded(
            Arc::new(NodeIdentity::ephemeral().unwrap()),
            "0000000000000004",
            "repo".into(),
            Some(path.clone()),
            &accept_all,
            whole,
        )
        .unwrap();
        assert_eq!(whole_read.tallies().events, 5);
        assert_eq!(whole_read.tallies().unread_bytes, 0);
        assert!(crate::mesh::doctor::journal_check(&whole_read.tallies()).ok);
    }

    #[test]
    fn a_compaction_keeps_what_a_bounded_reload_left_unread() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.jsonl");
        let writer = on_disk(&path, &dir.path().join("writer.json"));
        let written: Vec<MeshEvent> = (1..=5).map(|n| opened(&writer, &format!("s{n}"))).collect();
        drop(writer);
        let lines = lines_of(&written);
        let kept: u64 = lines[..2].iter().map(|l| l.len() as u64).sum();
        let bounded = Journal::open_bounded(
            Arc::new(NodeIdentity::ephemeral().unwrap()),
            "0000000000000003",
            "repo".into(),
            Some(path.clone()),
            &accept_all,
            kept,
        )
        .unwrap();
        // the writer's stream is silent: compaction drops the two events it reloaded and
        // rewrites the file from memory — which must not lose the three it never read
        let dropped = bounded.compact(Duration::ZERO, Duration::ZERO, Duration::ZERO, true);
        assert_eq!(dropped, 2);
        assert_eq!(
            std::fs::read(&path).unwrap(),
            lines[2..].concat(),
            "the unread part is copied into the new file, byte for byte"
        );
        assert_eq!(
            bounded.tallies().unread_bytes,
            lines[2..].iter().map(|l| l.len() as u64).sum::<u64>(),
            "and is still counted as unread"
        );
    }

    /// A journal that cannot be read is nothing read, never an empty journal read whole: a
    /// missing file, and a directory in the file's place, which opens and does not read.
    #[test]
    fn a_journal_that_cannot_be_read_is_not_read_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_bounded(&dir.path().join("absent.jsonl"), 1024).is_none());
        assert!(read_bounded(dir.path(), 1024).is_none(), "a directory");

        let path = dir.path().join("journal.jsonl");
        std::fs::write(&path, b"one\ntwo\nthr").unwrap();
        assert_eq!(
            read_bounded(&path, 6),
            Some((b"one\n".to_vec(), Some(4..11))),
            "cut after the last whole line, the rest measured"
        );
        assert_eq!(
            read_bounded(&path, 64),
            Some((b"one\ntwo\nthr".to_vec(), None))
        );
    }

    /// The rewrite that keeps a bounded reload's unread tail copies the tail whole or fails:
    /// a target that cannot be opened, a source that is gone, a start no seek can reach, a
    /// source that does not read and a range longer than the source are each an error.
    #[test]
    fn a_tail_that_cannot_be_copied_whole_fails_the_rewrite() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("journal.jsonl");
        std::fs::write(&source, b"0123456789").unwrap();
        let out = dir.path().join("journal.jsonl.tmp");

        write_synced_with_tail(&out, "head\n", &source, 3..7).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"head\n3456");

        let blocked = dir.path().join("blocked");
        std::fs::create_dir(&blocked).unwrap();
        assert!(
            write_synced_with_tail(&blocked, "x", &source, 0..1).is_err(),
            "a directory stands where the new file goes"
        );
        assert!(
            write_synced_with_tail(&out, "x", &dir.path().join("gone"), 0..1).is_err(),
            "the source is gone"
        );
        assert!(
            write_synced_with_tail(&out, "x", &source, u64::MAX..u64::MAX).is_err(),
            "a start past any offset a seek can name"
        );
        assert!(
            write_synced_with_tail(&out, "x", dir.path(), 0..1).is_err(),
            "a directory opens and seeks, and no byte of it reads"
        );
        let short = write_synced_with_tail(&out, "x", &source, 8..20).unwrap_err();
        assert!(
            short
                .to_string()
                .contains("copied 2 of the 12 unread byte(s)"),
            "{short}"
        );
    }

    /// The text before the tail that does not reach the disk fails the rewrite: `/dev/full`
    /// opens for writing and refuses every byte.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_text_that_cannot_be_written_fails_the_rewrite() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("journal.jsonl");
        std::fs::write(&source, b"0123456789").unwrap();
        let full =
            write_synced_with_tail(Path::new("/dev/full"), "head\n", &source, 0..1).unwrap_err();
        assert_eq!(full.raw_os_error(), Some(libc::ENOSPC), "{full}");
    }

    #[test]
    fn paging_by_stamp_returns_every_event_exactly_once() {
        // three runtimes that wrote concurrently: their events share stamps
        let reader = journal("0000000000000001");
        for runtime in ["0000000000000002", "0000000000000003", "0000000000000004"] {
            let writer = journal(runtime);
            opened(&writer, "s1");
            opened(&writer, "s2");
            reader.merge_marks(&writer.marks(), &|_| true, Duration::from_secs(30));
            reader.ingest(
                &writer.missing_for(&reader.marks(), usize::MAX),
                &accept_all,
            );
        }
        let all = reader.events_after(0, usize::MAX);
        assert_eq!(all.len(), 6);
        assert!(
            all.windows(2).any(|w| w[0].lamport == w[1].lamport),
            "the fixture holds a tie, or it proves nothing"
        );
        // page by one, resuming after the last stamp each page carries
        let mut read = Vec::new();
        let mut after = 0;
        loop {
            let page = reader.events_after(after, 1);
            let Some(last) = page.last() else { break };
            after = last.lamport;
            read.extend(page);
        }
        assert_eq!(
            read, all,
            "every event once, in order, however small the page"
        );
    }

    /// I2733: a runtime partitioned away keeps stamping with its own clock, so its event
    /// arrives stamped below a position the reader's walk already passed. A walk by stamp
    /// never returns it; a walk by cursor returns it once, however often it is delivered.
    #[test]
    fn events_resume_across_partition_test() {
        let a = journal("0000000000000001");
        let b = journal("0000000000000002");
        // linked: A holds B's first event
        opened(&b, "b1");
        a.ingest(&b.missing_for(&a.marks(), usize::MAX), &accept_all);
        // A's own work moves its clock well past B's
        for n in 0..5 {
            opened(&a, &format!("a{n}"));
        }
        // a reader walks A one event at a time, past B's stamp, to the end
        let mut read = Vec::new();
        let mut cursor = None;
        let mut after = 0;
        loop {
            let (page, next) = a.events_since(cursor.as_ref(), 1).unwrap();
            cursor = Some(next);
            let Some(last) = page.last() else { break };
            after = after.max(last.lamport);
            read.extend(page);
        }
        assert_eq!(read.len(), 6, "B's first event and A's five");
        // the link is cut: B writes under its own clock, below the walk's stamp
        let late = opened(&b, "b2");
        assert!(
            late.lamport <= after,
            "the fixture is a late stamp, or it proves nothing"
        );
        // the link returns, and the late event arrives twice
        for _ in 0..2 {
            a.ingest(&b.missing_for(&a.marks(), usize::MAX), &accept_all);
            a.ingest(std::slice::from_ref(&late), &accept_all);
        }
        assert!(
            a.events_after(after, usize::MAX).is_empty(),
            "the gap the cursor closes: a walk by stamp never sees it"
        );
        let (page, next) = a.events_since(cursor.as_ref(), 1).unwrap();
        assert_eq!(
            page,
            vec![late.clone()],
            "the resumed walk returns the late event"
        );
        let (rest, _) = a.events_since(Some(&next), usize::MAX).unwrap();
        assert!(rest.is_empty(), "and nothing a second time: {rest:?}");
        read.extend(page);
        // over the whole walk, every event of the journal exactly once
        let mut walked: Vec<_> = read.iter().map(|e| (e.stream.clone(), e.seq)).collect();
        walked.sort();
        let mut held: Vec<_> = a
            .events()
            .iter()
            .map(|e| (e.stream.clone(), e.seq))
            .collect();
        held.sort();
        assert_eq!(walked, held);
    }

    #[test]
    fn a_cursor_of_another_run_is_refused_and_a_dropped_stream_leaves_no_hole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.jsonl");
        let open = |runtime: &str| {
            Journal::open(
                Arc::new(NodeIdentity::ephemeral().unwrap()),
                runtime,
                "repo".into(),
                Some(path.clone()),
            )
            .unwrap()
        };
        let first = open("0000000000000001");
        opened(&first, "s1");
        let (_, cursor) = first.events_since(None, 100).unwrap();
        drop(first);
        // the same runtime restarted: a new run, whose numbers the old cursor does not name
        let again = open("0000000000000001");
        match again.events_since(Some(&cursor), 100) {
            Err(CursorError::Stale { issued_by, current }) => assert_ne!(issued_by, current),
            other => panic!("a stale cursor was walked: {other:?}"),
        }
        // the restarted run numbers what it reloaded, so a walk from the start reads it all
        assert_eq!(again.events_since(None, 100).unwrap().0.len(), 1);

        // a stream compaction drops leaves its numbers unanswered, never a page cut short
        let b = journal("0000000000000002");
        let c = journal("0000000000000003");
        opened(&c, "gone");
        b.ingest(&c.missing_for(&b.marks(), usize::MAX), &accept_all);
        opened(&b, "kept");
        assert_eq!(
            b.compact(Duration::ZERO, Duration::ZERO, Duration::ZERO, true),
            1
        );
        let (page, _) = b.events_since(None, 1).unwrap();
        assert_eq!(
            page.len(),
            1,
            "the kept event, not an empty page for the dropped one"
        );
        assert_eq!(page[0].stream, b.own);
    }

    /// A cursor written out reads back as the same run and arrival; anything that is not
    /// sixteen lowercase hex digits, a colon and a number is malformed, and every refusal
    /// names what was given and what to do instead.
    #[test]
    fn a_cursor_reads_back_as_written_and_every_refusal_says_why() {
        let j = journal("0000000000000001");
        opened(&j, "s1");
        opened(&j, "s2");
        let head = j.head_cursor();
        assert_eq!(head.arrival(), 2);
        let back: Cursor = head.to_string().parse().unwrap();
        assert_eq!(back, head);
        assert!(j.events_since(Some(&back), 10).unwrap().0.is_empty());

        for bad in [
            "",
            "0123456789abcdef",
            "0123456789abcde:1",
            "0123456789abcdeg:1",
            "0123456789ABCDEF:1",
            "0123456789abcdef:",
            "0123456789abcdef:-1",
        ] {
            let e = bad.parse::<Cursor>().expect_err(bad);
            assert_eq!(e, CursorError::Malformed(bad.into()));
            let said = e.to_string();
            assert!(
                said.contains(&format!("'{bad}'")) && said.contains("<16 hex digits>:<arrival>"),
                "{said}"
            );
        }

        let stale = CursorError::Stale {
            issued_by: "0000000000000001".into(),
            current: "0000000000000002".into(),
        };
        let said = stale.to_string();
        assert!(said.starts_with("stale_cursor:"), "{said}");
        assert!(
            said.contains("issued by run 0000000000000001")
                && said.contains("this is run 0000000000000002"),
            "{said}"
        );
        assert!(said.contains("from a Lamport stamp with after"), "{said}");
    }

    /// Pull every event `from` holds that `into` lacks, as one sync round does.
    fn synced(into: &Journal, from: &Journal) {
        into.merge_marks(&from.marks(), &|_| true, Duration::from_secs(30));
        into.ingest(&from.missing_for(&into.marks(), usize::MAX), &accept_all);
    }

    #[test]
    fn paging_while_events_arrive_returns_every_event_exactly_once() {
        // two runtimes that wrote concurrently, so the journal opens on a tie
        let reader = journal("0000000000000001");
        for runtime in ["0000000000000002", "0000000000000003"] {
            let writer = journal(runtime);
            opened(&writer, "s1");
            opened(&writer, "s2");
            synced(&reader, &writer);
        }
        // a runtime that hears everything and keeps writing while the reader pages
        let late = journal("0000000000000004");
        let mut read = Vec::new();
        let mut after = 0;
        for round in 0.. {
            let page = reader.events_after(after, 1);
            assert_eq!(
                reader.events_after(after, 1),
                page,
                "the cursor is stable: asking again with it answers the same page"
            );
            let Some(last) = page.last() else { break };
            after = last.lamport;
            read.extend(page);
            if round < 3 {
                // between pages: one event of the reader's own and one heard from a peer
                opened(&reader, &format!("own-{round}"));
                synced(&late, &reader);
                opened(&late, &format!("late-{round}"));
                synced(&reader, &late);
            }
        }
        let all = reader.events_after(0, usize::MAX);
        assert_eq!(all.len(), 4 + 3 + 3, "the fixture appended between pages");
        assert_eq!(
            read, all,
            "every event once, in causal order, though the journal grew while it was paged"
        );
    }

    #[test]
    fn an_append_after_a_torn_tail_starts_a_line_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        // the parent is created on the first append
        let path = dir.path().join("deeper").join("journal.jsonl");
        append_synced(&path, "{\"a\":1}\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"a\":1}\n");
        // a crash tore the last line: the next append begins on a new line
        std::fs::write(&path, "{\"a\":1}\n{\"torn\"").unwrap();
        append_synced(&path, "{\"b\":2}\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\"a\":1}\n{\"torn\"\n{\"b\":2}\n"
        );
        // an intact tail gets nothing in between
        append_synced(&path, "{\"c\":3}\n").unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .ends_with("{\"b\":2}\n{\"c\":3}\n"));
    }

    #[test]
    fn a_synced_write_replaces_the_whole_file_and_its_directory_is_synced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.jsonl.tmp");
        write_synced(&path, "first, and longer\n").unwrap();
        write_synced(&path, "second\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second\n");
        sync_parent(&path);
        // a path with no directory to open is not an error
        sync_parent(Path::new("journal.jsonl"));
    }

    #[test]
    fn a_compaction_that_cannot_replace_the_file_leaves_the_old_one_and_no_temporary() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.jsonl");
        let a = journal("0000000000000001");
        opened(&a, "s1");
        let b = Journal::open(
            Arc::new(NodeIdentity::ephemeral().unwrap()),
            "0000000000000002",
            "repo".into(),
            Some(path.clone()),
        )
        .unwrap();
        b.ingest(&a.missing_for(&b.marks(), usize::MAX), &accept_all);
        // the journal's place is taken by a directory that is not empty: the rename must fail
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("occupied"), "x").unwrap();
        let dropped = b.compact(Duration::ZERO, Duration::ZERO, Duration::ZERO, true);
        assert!(
            dropped > 0,
            "a's silent stream was due and dropped in memory"
        );
        assert!(
            path.join("occupied").exists(),
            "what stood there still stands"
        );
        assert!(
            !path.with_extension("jsonl.tmp").exists(),
            "the temporary file is removed"
        );
    }

    #[test]
    fn a_reloaded_journal_keeps_events_and_resurrects_no_liveness() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.jsonl");
        let key = dir.path().join("node.json");
        let a = journal("0000000000000001");
        a.beat_own();
        opened(&a, "s1");
        let b = Journal::open(
            Arc::new(NodeIdentity::load_or_create(&key).unwrap()),
            "0000000000000002",
            "repo".into(),
            Some(path.clone()),
        )
        .unwrap();
        b.merge_marks(&a.marks(), &|_| true, Duration::from_secs(30));
        b.ingest(&a.missing_for(&b.marks(), usize::MAX), &accept_all);
        let own_before = b.own_stream().clone();
        b.append_own(EventBody::SessionOpened {
            info: SessionInfo::named("mine", "test"),
        })
        .unwrap();
        drop(b);

        // The same node restarts: a new instance, so a new stream; the old events reload.
        let restarted = Journal::open(
            Arc::new(NodeIdentity::load_or_create(&key).unwrap()),
            "0000000000000002",
            "repo".into(),
            Some(path),
        )
        .unwrap();
        assert_ne!(restarted.own_stream(), &own_before);
        assert_eq!(restarted.events().len(), 2);
        let expiry = Duration::from_secs(30);
        assert_eq!(
            restarted.liveness(a.own_stream(), expiry),
            StreamLiveness::Expired
        );
        assert_eq!(
            restarted.liveness(&own_before, expiry),
            StreamLiveness::Expired,
            "the previous run of this very runtime is dead, not resurrected"
        );
    }

    #[test]
    fn compaction_drops_only_dead_streams_without_handovers() {
        let a = journal("0000000000000001");
        let h = journal("0000000000000003");
        let b = journal("0000000000000002");
        opened(&a, "s1");
        let body = "# Objective\nx\n".to_string();
        h.append_own(EventBody::HandoverPublished {
            handover: HandoverBody {
                id: HandoverBody::digest_of(&body),
                task: None,
                issue: None,
                milestone: None,
                branch: None,
                head: None,
                created_at: None,
                name: None,
                body,
            },
        })
        .unwrap();
        b.ingest(&a.missing_for(&b.marks(), usize::MAX), &accept_all);
        b.ingest(&h.missing_for(&b.marks(), usize::MAX), &accept_all);
        let dropped = b.compact(Duration::ZERO, Duration::ZERO, HANDOVER_RETENTION, true);
        assert_eq!(dropped, 1, "A's session event goes; the handover stays");
        assert_eq!(b.events().len(), 1);
    }

    fn published(j: &Journal, text: &str) -> MeshEvent {
        let body = format!("# Objective\n{text}\n");
        j.append_own(EventBody::HandoverPublished {
            handover: HandoverBody {
                id: HandoverBody::digest_of(&body),
                task: None,
                issue: None,
                milestone: None,
                branch: None,
                head: None,
                created_at: None,
                name: None,
                body,
            },
        })
        .unwrap()
    }

    /// The event as its author would have signed it `age` ago.
    fn signed_ago(j: &Journal, mut event: MeshEvent, age: Duration) -> MeshEvent {
        event.at = super::super::protocol::now() - age.as_secs();
        event.sig = j.identity.sign(&event.signing_bytes());
        event
    }

    /// A runtime that reloads a dead stream learns it at that moment, so its own clock says
    /// the stream has only just fallen silent; restarted daily or more often, as every server
    /// of a working machine is, it never sees an untaken handover's offer lapse. The signed
    /// time the handover was published is the clock no restart resets (I2825).
    #[test]
    fn a_restart_does_not_renew_an_untaken_handovers_offer() {
        let (stale, fresh, b) = (
            journal("0000000000000001"),
            journal("0000000000000003"),
            journal("0000000000000002"),
        );
        let two_days = Duration::from_secs(2 * 24 * 60 * 60);
        let old = signed_ago(&stale, published(&stale, "stale"), two_days);
        assert_eq!(b.ingest(&[old], &accept_all).accepted, 1);
        b.ingest(&[published(&fresh, "fresh")], &accept_all);
        // this runtime learned both just now: on its own clock neither offer has lapsed
        let dropped = b.compact(Duration::ZERO, Duration::ZERO, HANDOVER_RETENTION, true);
        assert_eq!(
            dropped, 1,
            "the handover published two days ago lapses, the fresh one stays"
        );
        assert_eq!(b.events().len(), 1);
        assert_eq!(&b.events()[0].stream, fresh.own_stream());
        // a stamp ahead of this clock lapses nothing early
        let future = journal("0000000000000004");
        let mut ahead = published(&future, "ahead");
        ahead.at = super::super::protocol::now() + two_days.as_secs();
        ahead.sig = future.identity.sign(&ahead.signing_bytes());
        b.ingest(&[ahead], &accept_all);
        assert_eq!(
            b.compact(Duration::ZERO, Duration::ZERO, HANDOVER_RETENTION, true),
            0
        );
    }

    /// The deadlock of 2026-10-19 (I2825), reproduced: one dead stream of this machine fills
    /// the node's event quota, so a sibling server's claim and its release are refused here,
    /// and the exclusive claim reads held wherever it arrived first. The unforced compaction
    /// the supervisor runs must free the node by itself: the journal-wide bound equals one
    /// node's quota and is never passed, so only the node's own crowding can make it due, and
    /// the dead stream's untaken handover must lapse by its signed age.
    #[test]
    fn a_node_full_of_a_dead_stream_frees_itself_and_a_release_then_arrives() {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("node.json");
        let machine = || Arc::new(NodeIdentity::load_or_create(&key).unwrap());
        let observer = Journal::open(machine(), "0000000000000001", "repo".into(), None).unwrap();
        let dead = Journal::open(machine(), "0000000000000002", "repo".into(), None).unwrap();
        let stale = signed_ago(
            &dead,
            published(&dead, "left behind"),
            2 * HANDOVER_RETENTION,
        );
        for i in 1..MAX_EVENTS_PER_NODE {
            opened(&dead, &format!("board-p{}", i % 3));
        }
        let mut events = dead.missing_for(&observer.marks(), usize::MAX);
        assert_eq!(events.len(), MAX_EVENTS_PER_NODE);
        assert_eq!((events[0].seq, events[0].kind()), (1, "handover_published"));
        events[0] = stale;
        assert_eq!(
            observer.ingest(&events, &accept_all).accepted,
            MAX_EVENTS_PER_NODE as u64
        );

        let sibling = Journal::open(machine(), "0000000000000003", "repo".into(), None).unwrap();
        sibling
            .append_own(EventBody::ClaimAcquired {
                claim: "c1".into(),
                session: "s1".into(),
                scope: vec!["apps".into()],
                intent: None,
                mode: ClaimMode::Exclusive,
                issue: None,
            })
            .unwrap();
        sibling
            .append_own(EventBody::ClaimReleased {
                claim: "c1".into(),
                reason: None,
            })
            .unwrap();
        let refused = observer.ingest(
            &sibling.missing_for(&observer.marks(), usize::MAX),
            &accept_all,
        );
        assert_eq!(
            refused.rejected[&Rejection::Capacity],
            2,
            "the node is full"
        );

        let dropped = observer.compact(Duration::ZERO, Duration::ZERO, HANDOVER_RETENTION, false);
        assert_eq!(
            dropped, MAX_EVENTS_PER_NODE as u64,
            "the dead stream goes whole"
        );

        let report = observer.ingest(
            &sibling.missing_for(&observer.marks(), usize::MAX),
            &accept_all,
        );
        assert_eq!(report.accepted, 2, "{:?}", report.rejected);
        let state = super::super::state::fold(&observer.events(), &|_| StreamLiveness::Live);
        assert_eq!(state.claims.len(), 1);
        assert_eq!(
            state.claims[0].state,
            super::super::state::ClaimState::Released
        );
    }

    /// Every worktree of one machine signs with the machine's one key, and every restart of
    /// every server is a new stream of that node: a machine reaches its stream quota by
    /// running, not by misbehaving. The supervisor's periodic compaction is never forced, so
    /// it alone must keep the node under its quota, or a sibling's run past the quota is
    /// refused here for good — and a claim it takes is then invisible to this runtime.
    #[test]
    fn a_machine_that_restarts_past_its_stream_quota_still_reaches_its_siblings() {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("node.json");
        let machine = || Arc::new(NodeIdentity::load_or_create(&key).unwrap());
        // One worktree's server, running throughout.
        let observer = Journal::open(machine(), "0000000000000001", "repo".into(), None).unwrap();
        for run in 0..(MAX_STREAMS_PER_NODE + 6) {
            // Another worktree's server of the same machine, restarted: a new instance.
            let restarted =
                Journal::open(machine(), "0000000000000002", "repo".into(), None).unwrap();
            let report = observer.ingest(&[opened(&restarted, "s1")], &accept_all);
            assert_eq!(
                report.accepted, 1,
                "run {run} of a sibling server was refused: {:?}",
                report.rejected
            );
            // The supervisor's compaction, as it runs: unforced, and every earlier run has
            // been silent for longer than the retention (zero here).
            observer.compact(Duration::ZERO, Duration::ZERO, HANDOVER_RETENTION, false);
        }
    }

    /// A relay that has not compacted yet keeps advertising the beats of streams this
    /// runtime has just compacted. Those beats are stale — the streams are long dead — and
    /// a stale beat must not bring a stream back as an empty entry that holds a slot of
    /// its node's quota for another retention period.
    #[test]
    fn a_stale_relayed_beat_takes_no_slot_of_its_node() {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("node.json");
        let machine = || Arc::new(NodeIdentity::load_or_create(&key).unwrap());
        let expiry = Duration::from_secs(30);
        let observer = Journal::open(machine(), "0000000000000001", "repo".into(), None).unwrap();
        let relay = Journal::open(machine(), "0000000000000003", "repo".into(), None).unwrap();
        for _ in 0..(MAX_STREAMS_PER_NODE - 1) {
            let run = Journal::open(machine(), "0000000000000002", "repo".into(), None).unwrap();
            run.beat_own();
            relay.merge_marks(&run.marks(), &|_| true, expiry);
            let event = [opened(&run, "s1")];
            assert_eq!(relay.ingest(&event, &accept_all).accepted, 1);
            assert_eq!(observer.ingest(&event, &accept_all).accepted, 1);
        }
        // The relay heard those runs beat, long ago: its marks say how long.
        let mut stale = relay.marks();
        for mark in stale.values_mut().filter(|m| m.beat > 0) {
            mark.age_ms = Some(10 * 60 * 1000);
        }
        observer.merge_marks(&stale, &|_| true, expiry);
        let dropped = observer.compact(expiry, Duration::ZERO, HANDOVER_RETENTION, true);
        assert_eq!(dropped, (MAX_STREAMS_PER_NODE - 1) as u64);

        // The relay advertises the same stale beats in its next round.
        observer.merge_marks(&stale, &|_| true, expiry);
        assert_eq!(
            observer.tallies().streams,
            1,
            "a stale beat brought compacted streams back"
        );
        let next = Journal::open(machine(), "0000000000000004", "repo".into(), None).unwrap();
        let report = observer.ingest(&[opened(&next, "s1")], &accept_all);
        assert_eq!(report.accepted, 1, "{:?}", report.rejected);
    }

    /// A restarted runtime reloads its siblings' streams without having heard any of them
    /// beat yet. Silence is measured from when the journal learned of a stream, so a
    /// sibling that is running but not yet linked is not compacted away — with its claims —
    /// the first time compaction runs after the restart.
    #[test]
    fn a_restart_does_not_compact_the_streams_it_has_not_heard_yet() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.jsonl");
        let sibling = journal("0000000000000001");
        opened(&sibling, "s1");
        let before = Journal::open(
            Arc::new(NodeIdentity::ephemeral().unwrap()),
            "0000000000000002",
            "repo".into(),
            Some(path.clone()),
        )
        .unwrap();
        before.ingest(
            &sibling.missing_for(&before.marks(), usize::MAX),
            &accept_all,
        );
        drop(before);

        let restarted = Journal::open(
            Arc::new(NodeIdentity::ephemeral().unwrap()),
            "0000000000000002",
            "repo".into(),
            Some(path),
        )
        .unwrap();
        let (expiry, retention) = (Duration::from_secs(30), Duration::from_secs(15 * 60));
        assert_eq!(
            restarted.compact(expiry, retention, HANDOVER_RETENTION, true),
            0,
            "the sibling may still be running: it has not been silent here for a retention"
        );
        assert_eq!(restarted.events().len(), 1);
        // Once it has been silent for as long as any stream must be, it goes.
        assert_eq!(
            restarted.compact(Duration::ZERO, Duration::ZERO, HANDOVER_RETENTION, true),
            1
        );
    }

    /// A handover saying `text`, published by `j`: the event and the handover's id.
    fn publish(j: &Journal, text: &str) -> (MeshEvent, String) {
        let body = format!("# Objective\n{text}\n");
        let id = HandoverBody::digest_of(&body);
        let handover = HandoverBody {
            id: id.clone(),
            task: None,
            issue: None,
            milestone: None,
            branch: None,
            head: None,
            created_at: None,
            name: None,
            body,
        };
        let event = j
            .append_own(EventBody::HandoverPublished { handover })
            .unwrap();
        (event, id)
    }

    /// The events `j` wrote itself, without what it holds of other streams.
    fn own_events(j: &Journal) -> Vec<MeshEvent> {
        let mut own = j.events();
        own.retain(|e| e.stream == *j.own_stream());
        own
    }

    /// Tell `observer` that `j` beat once, long ago: it has been silent past any expiry.
    fn heard_long_ago(observer: &Journal, j: &Journal, expiry: Duration) {
        j.beat_own();
        let mut stale = j.marks();
        stale.get_mut(j.own_stream()).unwrap().age_ms = Some(10 * 60 * 1000);
        observer.merge_marks(&stale, &|_| true, expiry);
    }

    /// Every server run of a machine that publishes a handover leaves a stream holding one.
    /// A handover somebody has taken is continuity that has been picked up: it must not keep
    /// its dead stream in the node's quota, or a machine whose runs each handed over — and
    /// each was taken — fills its quota with the dead and every later run is refused here.
    #[test]
    fn a_node_whose_dead_streams_published_taken_handovers_is_not_starved() {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("node.json");
        let machine = || Arc::new(NodeIdentity::load_or_create(&key).unwrap());
        let observer = Journal::open(machine(), "0000000000000001", "repo".into(), None).unwrap();
        // A runtime on another machine takes every handover. Each is its run's first event,
        // Lamport 1, so the taking follows it in every fold.
        let taker = journal("0000000000000003");
        opened(&taker, "t1");
        for run in 0..(MAX_STREAMS_PER_NODE + 6) {
            let restarted =
                Journal::open(machine(), "0000000000000002", "repo".into(), None).unwrap();
            let (published, id) = publish(&restarted, &format!("run {run}"));
            let report = observer.ingest(&[opened(&restarted, "s1"), published], &accept_all);
            assert_eq!(
                report.accepted, 2,
                "run {run} of a sibling server was refused: {:?}",
                report.rejected
            );
            taker
                .append_own(EventBody::HandoverConsumed {
                    handover: id,
                    session: "t1".into(),
                })
                .unwrap();
            observer.ingest(
                &taker.missing_for(&observer.marks(), usize::MAX),
                &accept_all,
            );
            observer.compact(Duration::ZERO, Duration::ZERO, HANDOVER_RETENTION, false);
        }
    }

    /// A handover nobody takes pins its dead stream, and only for a bounded retention: past
    /// it, the stream is compacted like any other, or a machine whose runs each handed over
    /// something nobody took would be refused here for good.
    #[test]
    fn an_untaken_handover_pins_its_stream_only_for_the_handover_retention() {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("node.json");
        let machine = || Arc::new(NodeIdentity::load_or_create(&key).unwrap());
        let observer = Journal::open(machine(), "0000000000000001", "repo".into(), None).unwrap();
        for run in 0..(MAX_STREAMS_PER_NODE + 6) {
            let restarted =
                Journal::open(machine(), "0000000000000002", "repo".into(), None).unwrap();
            let (published, _) = publish(&restarted, &format!("run {run}"));
            let report = observer.ingest(&[opened(&restarted, "s1"), published], &accept_all);
            assert_eq!(
                report.accepted, 2,
                "run {run} of a sibling server was refused: {:?}",
                report.rejected
            );
            // Every earlier run has been silent past the retention and the handover retention
            // (both zero here).
            observer.compact(Duration::ZERO, Duration::ZERO, Duration::ZERO, false);
        }
    }

    /// Who took a handover and who answered a review are records of the taker's stream, not
    /// of the handover's or the review's. When the taker has stopped and the publisher has
    /// not, compacting the taker away would make a live handover look untaken and an
    /// answered review open again: those records stay as long as what they refer to does.
    #[test]
    fn compaction_keeps_the_takers_and_the_answers_of_what_it_keeps() {
        use crate::mesh::state::{fold, ReviewState};

        let expiry = Duration::from_secs(30);
        let observer = journal("0000000000000001");
        let publisher = journal("0000000000000002");
        let taker = journal("0000000000000003");
        let reviewer = journal("0000000000000004");
        opened(&publisher, "s1");
        let (_, id) = publish(&publisher, "carry the mesh");
        publisher
            .append_own(EventBody::ReviewRequested {
                review: "r1".into(),
                session: "s1".into(),
                subject: "feature/mesh".into(),
                scope: Vec::new(),
                issue: None,
                reviewer: None,
                body: None,
            })
            .unwrap();
        // The taker and the reviewer hear of the handover and the request before they act.
        for j in [&taker, &reviewer] {
            j.ingest(&publisher.events(), &accept_all);
        }
        opened(&taker, "t1");
        taker
            .append_own(EventBody::HandoverConsumed {
                handover: id,
                session: "t1".into(),
            })
            .unwrap();
        opened(&reviewer, "v1");
        reviewer
            .append_own(EventBody::ReviewAnswered {
                request: format!("{}/r1", publisher.own_stream()),
                session: "v1".into(),
                verdict: "approved".into(),
                note: None,
            })
            .unwrap();
        for j in [&publisher, &taker, &reviewer] {
            j.beat_own();
            observer.merge_marks(&j.marks(), &|_| true, expiry);
            observer.ingest(&own_events(j), &accept_all);
        }
        // The taker and the reviewer stopped long ago; the publisher is beating.
        heard_long_ago(&observer, &taker, expiry);
        heard_long_ago(&observer, &reviewer, expiry);
        publisher.beat_own();
        observer.merge_marks(&publisher.marks(), &|_| true, expiry);

        let state = |j: &Journal| fold(&j.events(), &|s| j.liveness(s, expiry));
        let before = state(&observer);
        assert_eq!(before.handovers[0].consumed_by.len(), 1);
        assert_eq!(before.reviews[0].state, ReviewState::Answered);
        observer.compact(expiry, Duration::ZERO, HANDOVER_RETENTION, true);
        let after = state(&observer);
        assert_eq!(
            after.handovers, before.handovers,
            "a live handover looks untaken again"
        );
        assert_eq!(
            after.reviews, before.reviews,
            "an answered review is open again"
        );
    }

    /// A laptop that sleeps past the expiry and the retention is compacted away by its peers;
    /// it wakes as the same process, so as the same stream, and goes on writing. Its peers
    /// must hear it again — the whole stream, from its first event, because the claim it took
    /// before it slept holds again the moment it beats and a suffix would not show it.
    #[test]
    fn a_compacted_stream_that_beats_again_is_fetched_again_from_its_first_event() {
        use crate::mesh::state::{fold, ClaimState};

        let expiry = Duration::from_secs(30);
        let laptop = journal("0000000000000001");
        let observer = journal("0000000000000002");
        // One sync round as the supervisor runs it: the events the observer lacks, then marks.
        let round = || {
            observer.ingest(
                &laptop.missing_for(&observer.marks(), usize::MAX),
                &accept_all,
            );
            observer.merge_marks(&laptop.marks(), &|_| true, expiry);
        };
        let claim = |claim: &str, scope: &str| EventBody::ClaimAcquired {
            claim: claim.into(),
            session: "s1".into(),
            scope: vec![scope.into()],
            intent: None,
            mode: ClaimMode::Exclusive,
            issue: None,
        };
        opened(&laptop, "s1");
        laptop.append_own(claim("c1", "apps")).unwrap();
        laptop.beat_own();
        round();
        assert_eq!(observer.events().len(), 2);

        // It sleeps: the observer last heard it long ago, and compacts it away.
        heard_long_ago(&observer, &laptop, expiry);
        assert_eq!(
            observer.compact(expiry, Duration::ZERO, HANDOVER_RETENTION, true),
            2
        );
        assert!(observer.events().is_empty());

        // It wakes, takes another claim, and beats.
        laptop.append_own(claim("c2", "docs")).unwrap();
        laptop.beat_own();
        for _ in 0..3 {
            round();
        }
        assert_eq!(
            observer.events(),
            laptop.events(),
            "the stream is held again, whole, from its first event"
        );
        let state = fold(&observer.events(), &|s| observer.liveness(s, expiry));
        assert_eq!(state.claims.len(), 2);
        assert!(
            state.claims.iter().all(|c| c.state == ClaimState::Held),
            "the claim taken before the sleep holds again: {:?}",
            state.claims
        );
    }

    /// What a peer that has not compacted yet still says about a stream this runtime has
    /// compacted brings nothing back: a beat no higher than the one it was compacted at,
    /// however fresh the relay says it is, and an event the stream wrote but never beat for.
    /// The late event is absorbed into the tombstone's mark, so the relay stops offering it.
    #[test]
    fn a_replayed_beat_or_a_late_event_of_a_compacted_stream_brings_nothing_back() {
        let expiry = Duration::from_secs(30);
        let gone = journal("0000000000000001");
        let observer = journal("0000000000000002");
        opened(&gone, "s1");
        gone.beat_own();
        observer.merge_marks(&gone.marks(), &|_| true, expiry);
        observer.ingest(
            &gone.missing_for(&observer.marks(), usize::MAX),
            &accept_all,
        );
        heard_long_ago(&observer, &gone, expiry);
        let mut replayed = gone.marks();
        assert_eq!(
            observer.compact(expiry, Duration::ZERO, HANDOVER_RETENTION, true),
            1
        );

        // A relay reports the last beat it heard as if it had just risen.
        replayed.get_mut(gone.own_stream()).unwrap().age_ms = Some(0);
        observer.merge_marks(&replayed, &|_| true, expiry);
        assert_eq!(
            observer.tallies().streams,
            1,
            "a replayed beat brought it back"
        );
        assert_eq!(observer.marks()[gone.own_stream()].seq, 1);

        // An event it wrote after the observer compacted it arrives through a relay.
        let late = opened(&gone, "s2");
        let report = observer.ingest(&[late], &accept_all);
        assert_eq!((report.accepted, report.pending), (0, 0));
        assert_eq!(observer.tallies().streams, 1, "a late event took a slot");
        assert_eq!(
            observer.marks()[gone.own_stream()].seq,
            2,
            "the tombstone covers it, so it is not offered again"
        );
    }

    /// The scopes the fold property's claims are drawn from: some meet, some do not.
    const SCOPES: [&str; 4] = ["apps", "apps/majordomus-cli", "docs", "site"];

    /// One run's history for the fold property: a session, a claim in it over one of
    /// [`SCOPES`], and how it ended — `0` still held, `1` released, `2` its session closed,
    /// `3` nothing written at all (a run that only beat).
    fn history(j: &Journal, scope: usize, exclusive: bool, ending: u8) -> Vec<MeshEvent> {
        if ending == 3 {
            return Vec::new();
        }
        let mode = if exclusive {
            ClaimMode::Exclusive
        } else {
            ClaimMode::Advisory
        };
        let mut out = vec![opened(j, "s1")];
        let acquired = EventBody::ClaimAcquired {
            claim: "c1".into(),
            session: "s1".into(),
            scope: vec![SCOPES[scope].into()],
            intent: None,
            mode,
            issue: None,
        };
        out.push(j.append_own(acquired).unwrap());
        let ended = match ending {
            1 => Some(EventBody::ClaimReleased {
                claim: "c1".into(),
                reason: None,
            }),
            2 => Some(EventBody::SessionClosed {
                session: "s1".into(),
            }),
            _ => None,
        };
        out.extend(ended.map(|body| j.append_own(body).unwrap()));
        out
    }

    /// One run of the fold property: its claim's scope, its mode and how it ended (see
    /// [`history`]), then what it offers — a bit set, `1` a handover and `2` a review
    /// request — and what it takes: `(1, k)` consumes run `k`'s handover, `(2, k)` answers
    /// run `k`'s review, `(0, _)` neither. `k` counts over every run, dead and live; a run
    /// takes nothing of its own, and nothing of a run that offered nothing.
    type Run = (usize, bool, u8, u8, (u8, usize));

    fn runs(count: std::ops::Range<usize>) -> impl proptest::strategy::Strategy<Value = Vec<Run>> {
        proptest::collection::vec(
            (
                0usize..4,
                proptest::bool::ANY,
                0u8..4,
                0u8..4,
                (0u8..3, 0usize..64),
            ),
            count,
        )
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(32))]

        /// Compacting a crowded node takes away the records of the streams it drops — every
        /// one of them long dead — and nothing else. The claims that hold or conflict, the
        /// sessions still open and the overlaps between them are the same before and after;
        /// every record of a stream that stays is the same, a handover with every taker and a
        /// review with every answer; a handover nobody has taken stays within its retention;
        /// a dead stream stays only while it holds such a handover, or a taking or an answer
        /// of something that stays; and the digest moves exactly when compaction forgets
        /// something that had been said, because the fold lists ended sessions and claims too.
        #[test]
        fn compacting_a_crowded_node_changes_nothing_live(
            dead in runs(NODE_COMPACTION_STREAMS..MAX_STREAMS_PER_NODE - 8),
            live in runs(1..6),
            dead_were_silent in proptest::bool::weighted(0.2),
        ) {
            use crate::mesh::state::{fold, CooperationState, SessionState};
            use std::collections::BTreeSet;

            let dir = tempfile::tempdir().unwrap();
            let key = dir.path().join("node.json");
            let machine = || Arc::new(NodeIdentity::load_or_create(&key).unwrap());
            let expiry = Duration::from_secs(30);
            let observer =
                Journal::open(machine(), "0000000000000001", "repo".into(), None).unwrap();
            // Earlier runs of one sibling server, then the servers of the machine's other
            // worktrees: every journal first, so that any run can take what another offers.
            let runs: Vec<(Journal, bool, Run)> = dead
                .iter()
                .map(|&(scope, exclusive, ending, offers, takes)| {
                    let run =
                        Journal::open(machine(), "0000000000000002", "repo".into(), None).unwrap();
                    let ending = if dead_were_silent { 3 } else { ending };
                    (run, true, (scope, exclusive, ending, offers, takes))
                })
                .chain(live.iter().enumerate().map(|(slot, &run)| {
                    let runtime = format!("{:016x}", 16 + slot);
                    (Journal::open(machine(), &runtime, "repo".into(), None).unwrap(), false, run)
                }))
                .collect();
            let mut handovers: Vec<Option<String>> = vec![None; runs.len()];
            let mut reviews = vec![false; runs.len()];
            for (i, (run, _, (scope, exclusive, ending, offers, _))) in runs.iter().enumerate() {
                history(run, *scope, *exclusive, *ending);
                if *ending == 3 {
                    continue;
                }
                if offers & 1 == 1 {
                    handovers[i] = Some(publish(run, &format!("run {i}")).1);
                }
                if offers & 2 == 2 {
                    let asked = EventBody::ReviewRequested {
                        review: "r1".into(),
                        session: "s1".into(),
                        subject: format!("run {i}"),
                        scope: Vec::new(),
                        issue: None,
                        reviewer: None,
                        body: None,
                    };
                    run.append_own(asked).unwrap();
                    reviews[i] = true;
                }
            }
            for (i, (run, _, (_, _, ending, _, (take, of)))) in runs.iter().enumerate() {
                let of = of % runs.len();
                if *ending == 3 || of == i {
                    continue;
                }
                let body = match (*take, &handovers[of]) {
                    (1, Some(id)) => EventBody::HandoverConsumed {
                        handover: id.clone(),
                        session: "s1".into(),
                    },
                    (2, _) if reviews[of] => EventBody::ReviewAnswered {
                        request: format!("{}/r1", runs[of].0.own_stream()),
                        session: "s1".into(),
                        verdict: "approved".into(),
                        note: None,
                    },
                    _ => continue,
                };
                // It heard of the offer before it took it, as a taker does.
                run.ingest(&own_events(&runs[of].0), &accept_all);
                run.append_own(body).unwrap();
            }
            let mut ended: BTreeSet<StreamId> = BTreeSet::new();
            for (run, dead, _) in &runs {
                run.beat_own();
                if *dead {
                    // Heard beating, then silent long ago.
                    observer.merge_marks(&run.marks(), &|_| true, expiry);
                    observer.ingest(&own_events(run), &accept_all);
                    heard_long_ago(&observer, run, expiry);
                    ended.insert(run.own_stream().clone());
                } else {
                    // Beating now.
                    observer.ingest(&own_events(run), &accept_all);
                    observer.merge_marks(&run.marks(), &|_| true, expiry);
                }
            }
            let state = |j: &Journal| fold(&j.events(), &|s| j.liveness(s, expiry));
            let held = |j: &Journal| j.stream_liveness(expiry).into_keys().collect::<BTreeSet<_>>();
            let before = state(&observer);
            let held_before = held(&observer);

            // Unforced, and the journal is far under its own bounds: the node alone is due.
            let dropped = observer.compact(expiry, Duration::ZERO, HANDOVER_RETENTION, false);
            let after = state(&observer);
            let gone: BTreeSet<StreamId> =
                held_before.difference(&held(&observer)).cloned().collect();

            proptest::prop_assert!(gone.is_subset(&ended), "a stream that is not dead went");
            let alive = |s: &CooperationState| {
                (
                    s.claims.iter().filter(|c| c.state.is_live()).cloned().collect::<Vec<_>>(),
                    s.sessions
                        .iter()
                        .filter(|v| v.state == SessionState::Active)
                        .cloned()
                        .collect::<Vec<_>>(),
                    s.overlaps.clone(),
                )
            };
            proptest::prop_assert_eq!(alive(&before), alive(&after));
            // A review, a taker and an answerer are keyed `<stream>/<local id>`.
            let stream_of = |key: &str| key.split_once('/').map(|(s, _)| s.to_string());
            let stays = |key: &str| !gone.iter().any(|g| stream_of(key).as_deref() == Some(g.as_str()));
            let kept = |s: &CooperationState| {
                (
                    s.sessions.iter().filter(|v| !gone.contains(&v.stream)).cloned().collect::<Vec<_>>(),
                    s.claims.iter().filter(|c| !gone.contains(&c.stream)).cloned().collect::<Vec<_>>(),
                    s.handovers.iter().filter(|h| !gone.contains(&h.stream)).cloned().collect::<Vec<_>>(),
                    s.reviews.iter().filter(|r| stays(&r.key)).cloned().collect::<Vec<_>>(),
                )
            };
            proptest::prop_assert_eq!(
                kept(&before),
                (after.sessions.clone(), after.claims.clone(), after.handovers.clone(), after.reviews.clone())
            );
            proptest::prop_assert!(
                before.handovers.iter().filter(|h| h.consumed_by.is_empty()).all(|h| !gone.contains(&h.stream)),
                "a handover nobody has taken went within its retention"
            );
            for stream in ended.difference(&gone) {
                let its = |key: &String| stream_of(key).as_deref() == Some(stream.as_str());
                let pinned = after.handovers.iter().any(|h| {
                    (h.stream == *stream && h.consumed_by.is_empty()) || h.consumed_by.iter().any(its)
                }) || after.reviews.iter().any(|r| r.answers.iter().any(|a| its(&a.session)));
                proptest::prop_assert!(pinned, "the dead stream {} stayed for nothing", stream);
            }
            proptest::prop_assert_eq!(before.digest == after.digest, dropped == 0);
        }
    }

    proptest::proptest! {
        /// Any delivery order and any duplication of one stream's events converges on the
        /// same held set as in-order delivery.
        #[test]
        fn any_permutation_with_duplicates_converges(order in proptest::collection::vec(0usize..6, 1..24)) {
            let a = journal("0000000000000001");
            let events: Vec<MeshEvent> = (0..6).map(|i| opened(&a, &format!("s{i}"))).collect();
            let b = journal("0000000000000002");
            let shuffled: Vec<MeshEvent> = order.iter().map(|i| events[*i].clone()).collect();
            b.ingest(&shuffled, &accept_all);
            b.ingest(&events, &accept_all);
            proptest::prop_assert_eq!(b.events(), events.clone());
            proptest::prop_assert_eq!(b.tallies().pending, 0);
        }

        /// Arbitrary JSON posing as an event never panics the ingest path.
        #[test]
        fn hostile_json_never_panics(seq in 0u64..5, lamport in proptest::prelude::any::<u64>(), kind in "[a-z_]{0,20}", sig in "[0-9a-f]{0,130}") {
            let b = journal("0000000000000002");
            let event = MeshEvent {
                v: 1,
                stream: StreamId(format!("{}-{}-{}", "a".repeat(32), "b".repeat(16), "c".repeat(16))),
                seq,
                lamport,
                at: 0,
                repo: "repo".into(),
                pk: "00".repeat(32),
                body: serde_json::json!({"kind": kind}),
                sig,
            };
            let r = b.ingest(&[event], &accept_all);
            proptest::prop_assert_eq!(r.accepted, 0);
        }
    }

    #[test]
    fn the_byte_budget_follows_the_declared_memory_and_is_clamped() {
        assert_eq!(memory_bytes_from(Some(" 512 "), &[]), Some(512 << 20));
        assert_eq!(
            memory_bytes_from(Some("0"), &[None, Some("2097152".into())]),
            Some(2 << 20),
            "a declaration of nothing is no declaration: the cgroup limit stands"
        );
        assert_eq!(memory_bytes_from(None, &[Some("0".into())]), None);
        assert_eq!(byte_budget_for(Some(256 << 20)), 64 << 20);
        assert_eq!(byte_budget_for(Some(1 << 20)), MIN_JOURNAL_BYTE_BUDGET);
        assert_eq!(byte_budget_for(Some(u64::MAX)), DEFAULT_JOURNAL_BYTE_BUDGET);
        assert_eq!(byte_budget_for(None), DEFAULT_JOURNAL_BYTE_BUDGET);
        let here = byte_budget_of_this_instance();
        assert!((MIN_JOURNAL_BYTE_BUDGET..=DEFAULT_JOURNAL_BYTE_BUDGET).contains(&here));
        let j = journal("0000000000000001");
        assert_eq!(
            j.tallies().byte_budget,
            here,
            "a journal opened here gets it"
        );
    }

    fn budgeted(runtime: &str, budget: usize) -> Journal {
        Journal::open_budgeted(
            Arc::new(NodeIdentity::ephemeral().unwrap()),
            runtime,
            "repo".into(),
            None,
            &accept_all,
            budget,
        )
        .unwrap()
    }

    #[test]
    fn an_own_append_past_the_budget_is_an_error_and_counted() {
        let j = budgeted("0000000000000001", 2048);
        let mut written = 0;
        let error = loop {
            match j.append_own(EventBody::SessionClosed {
                session: "s".into(),
            }) {
                Ok(_) => written += 1,
                Err(e) => break e.to_string(),
            }
        };
        assert!(error.contains("2048-byte budget"), "{error}");
        let tallies = j.tallies();
        assert!(written > 0 && tallies.events == written);
        assert!(tallies.held_bytes <= 2048 && tallies.held_bytes > 2048 / 2);
        assert_eq!((tallies.over_budget, tallies.byte_budget), (1, 2048));
    }

    #[test]
    fn a_received_event_past_the_budget_is_refused_and_arrives_after_compaction() {
        let budget = 4096;
        let writer = journal("0000000000000001");
        let dead = journal("0000000000000003");
        let observer = budgeted("0000000000000002", budget);
        for i in 0..4 {
            dead.append_own(EventBody::SessionClosed {
                session: format!("d{i}"),
            })
            .unwrap();
        }
        observer.ingest(
            &dead.missing_for(&observer.marks(), usize::MAX),
            &accept_all,
        );
        for i in 0..40 {
            writer
                .append_own(EventBody::SessionClosed {
                    session: format!("w{i}"),
                })
                .unwrap();
        }
        // out of order first: a pending event takes its share of the budget too
        let all = writer.missing_for(&observer.marks(), usize::MAX);
        let report = observer.ingest(&all[1..2], &accept_all);
        assert_eq!(report.pending, 1);
        let report = observer.ingest(&all, &accept_all);
        let refused = report.rejected[&Rejection::Capacity];
        let tallies = observer.tallies();
        assert!(refused > 0 && tallies.over_budget >= refused);
        assert!(tallies.held_bytes <= budget, "{tallies:?}");
        // nothing was dropped: the writer still offers what was refused
        assert!(!writer.missing_for(&observer.marks(), usize::MAX).is_empty());
        // the journal is over three quarters of its budget, so compaction is due unforced
        // and frees the stream silent past the expiry; the writer has just beaten
        let expiry = Duration::from_millis(200);
        std::thread::sleep(expiry * 2);
        writer.beat_own();
        observer.merge_marks(&writer.marks(), &|_| true, expiry);
        let freed = observer.compact(expiry, Duration::ZERO, Duration::ZERO, false);
        assert_eq!(freed, 4, "the dead stream's events, and only them");
        let again = observer.ingest(
            &writer.missing_for(&observer.marks(), usize::MAX),
            &accept_all,
        );
        assert!(again.accepted > 0);
        assert!(observer.tallies().held_bytes <= budget);
    }

    #[test]
    fn a_reload_reads_no_more_than_the_budget_and_keeps_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.jsonl");
        let writer = on_disk(&path, &dir.path().join("key"));
        for i in 0..60 {
            writer
                .append_own(EventBody::SessionClosed {
                    session: format!("s{i}"),
                })
                .unwrap();
        }
        let budget = 2048;
        let reloaded = Journal::open_budgeted(
            Arc::new(NodeIdentity::ephemeral().unwrap()),
            "0000000000000004",
            "repo".into(),
            Some(path),
            &accept_all,
            budget,
        )
        .unwrap();
        let tallies = reloaded.tallies();
        assert!(
            tallies.events > 0 && tallies.held_bytes <= budget,
            "{tallies:?}"
        );
        assert!(tallies.unread_bytes > 0, "the rest is on disk and counted");
    }

    #[test]
    fn the_build_cache_bodies_name_their_kind_and_the_kind_is_known() {
        let offered = EventBody::BuildCacheOffered {
            offer: BuildCacheOffer {
                protocol: "s3".into(),
                provider: "minio".into(),
                scope: super::super::build_cache::Scope::Lan,
                endpoint: "http://192.0.2.10:9000".into(),
                bucket: "majordomus-build-cache".into(),
                priority: 0,
                headroom_gib: None,
                lifetime_seconds: 30,
            },
        };
        let withdrawn = EventBody::BuildCacheWithdrawn {
            reason: "probe failed".into(),
        };
        assert_eq!(offered.kind(), "build_cache_offered");
        assert_eq!(withdrawn.kind(), "build_cache_withdrawn");
        assert!(KNOWN_KINDS.contains(&offered.kind()));
        assert!(KNOWN_KINDS.contains(&withdrawn.kind()));
    }

    #[test]
    fn a_build_host_observation_is_a_known_kind_bounded_and_round_trips() {
        let pass = EventBody::BuildHostObserved {
            ok: true,
            failing: vec![],
        };
        let fail = EventBody::BuildHostObserved {
            ok: false,
            failing: vec!["disk-guard.timer is inactive".into()],
        };
        assert_eq!(pass.kind(), "build_host_observed");
        assert!(KNOWN_KINDS.contains(&pass.kind()));
        assert!(pass.validate().is_ok());
        assert!(fail.validate().is_ok());
        let too_many = EventBody::BuildHostObserved {
            ok: false,
            failing: (0..17).map(|i| format!("item {i}")).collect(),
        };
        assert!(too_many.validate().is_err());
        let not_a_line = EventBody::BuildHostObserved {
            ok: false,
            failing: vec!["the ballast\nis missing".into()],
        };
        assert!(not_a_line
            .validate()
            .is_err_and(|e| e.contains("failing is over 256 bytes or is not a single line")));
    }
}
