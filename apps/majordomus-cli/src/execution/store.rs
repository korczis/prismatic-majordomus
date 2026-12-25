//! Where executions live while this process does: the snapshots, the retained event
//! history, and the subscribers.
//!
//! Everything is bounded. A store that grew with the work it observed would be this
//! executable's own memory leak, so the number of retained executions, the number of
//! events kept per execution and the depth of a subscriber's queue all have a limit, and
//! each limit has a defined behaviour when it is reached rather than an unwritten one.
//!
//! State moves in one place. [`ExecutionStore::publish`] applies an event to the snapshot
//! under the lock, refusing a transition [`ExecutionState::may_move_to`] does not allow,
//! assigns the sequence, retains the event and hands it to the subscribers — so a client
//! reading the snapshot and a client reading the stream can never disagree about what
//! happened, only about how much of it they have seen.
//!
//! A server keeps a journal behind the store (I4480, `execution::durable`): once
//! [`ExecutionStore::open_journal`] has been called, every accepted execution and every event
//! is appended to `.ai/local/state/executions/`, under the same [`Limits`], and the next
//! server reads it back at start. What it finds unfinished there it answers as
//! `unknown_outcome` — the process that accepted it ended, and whether its work happened is
//! not known — and runs nothing again by itself.
//!
//! Nothing of it is lost silently (I4885). A journal write that fails is said on the execution
//! it was for (`execution.diagnostic` `journal_write_failed`); a server that lost its
//! checkout's lease stops writing the journal and says so on every run it still holds
//! ([`ExecutionStore::close_journal`]); a worker an earlier server left running is stopped at
//! the restart by its exact pid and said on its run; the digest of a keyed start is kept when
//! it reveals nothing, so a key repeated after a restart is answered its execution; and an
//! outcome that is not known leaves that state only by [`ExecutionStore::reconcile`], with what
//! was found said first.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::durable::{
    ExecutionJournal, Head, JournalStatus, Recovered, JOURNAL_DIR, SYNC_INTERVAL,
};
use super::event::{EventPayload, ExecutionEvent};
use super::model::{
    Actor, Execution, ExecutionDiagnostic, ExecutionError, ExecutionId, ExecutionState,
    IdempotencyKey, ProgressView, RepositoryRef, StepState, StepView,
};

/// What the store keeps, and how much of it.
///
/// The defaults are for a development server a person is watching: enough history that a
/// browser reload during a long run loses nothing, and little enough that a process left
/// running for a week is not holding a transcript of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// How many executions are remembered. The oldest finished one is forgotten first; an
    /// execution that is still running is never forgotten.
    pub max_executions: usize,
    /// How many events are retained per execution. The oldest are dropped and the
    /// snapshot says so, so a client that asks for history knows it did not get all of it.
    pub max_events: usize,
    /// The longest a single log line may be; longer is cut with a marker.
    pub max_log_chars: usize,
    /// How many events a subscriber may be behind before it is told to resynchronise
    /// instead of being waited for.
    pub max_subscriber_queue: usize,
    /// How many executions may be running at once. Beyond it, an execution waits queued.
    pub max_running: usize,
    /// How many events one execution's journal file keeps (I4883): more than memory holds, so
    /// that a reload or a late viewer replays a long run from its first kept event, and per
    /// execution, so that one long run cannot push the others out. Never below
    /// [`Limits::max_events`].
    pub max_journal_events: usize,
}

impl Limits {
    /// How many event lines one execution's journal file holds at most (I4480, I4883):
    /// [`Limits::max_journal_events`], never below the memory bound, never below one.
    ///
    /// ```
    /// use majordomus_cli::execution::Limits;
    /// assert_eq!(Limits::default().journal_events(), 10_000);
    /// let small = Limits { max_events: 30, max_journal_events: 8, ..Limits::default() };
    /// assert_eq!(small.journal_events(), 30, "never below what memory holds");
    /// let none = Limits { max_events: 0, max_journal_events: 0, ..Limits::default() };
    /// assert_eq!(none.journal_events(), 1);
    /// ```
    pub fn journal_events(self) -> usize {
        self.max_journal_events.max(self.max_events).max(1)
    }

    /// The defaults, with the event bounds an operator set in the environment
    /// (`MAJORDOMUS_EXECUTION_MAX_EVENTS`, `MAJORDOMUS_EXECUTION_JOURNAL_EVENTS`); a value that
    /// is not a whole number is ignored, and the default stands.
    ///
    /// ```
    /// use majordomus_cli::execution::Limits;
    /// let set = |k: &str| match k {
    ///     "MAJORDOMUS_EXECUTION_MAX_EVENTS" => Some("4".to_string()),
    ///     "MAJORDOMUS_EXECUTION_JOURNAL_EVENTS" => Some("many".to_string()),
    ///     _ => None,
    /// };
    /// let limits = Limits::from_environment(set);
    /// assert_eq!(limits.max_events, 4);
    /// assert_eq!(limits.max_journal_events, Limits::default().max_journal_events);
    /// assert_eq!(Limits::from_environment(|_| None), Limits::default());
    /// ```
    pub fn from_environment(lookup: impl Fn(&str) -> Option<String>) -> Limits {
        let read = |name: &str, default: usize| {
            lookup(name)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(default)
        };
        let defaults = Limits::default();
        Limits {
            max_events: read("MAJORDOMUS_EXECUTION_MAX_EVENTS", defaults.max_events),
            max_journal_events: read(
                "MAJORDOMUS_EXECUTION_JOURNAL_EVENTS",
                defaults.max_journal_events,
            ),
            ..defaults
        }
    }

    /// How many events a compaction keeps: the newest three quarters of the bound, and at
    /// least one fewer than the bound, so that a file is written again once every quarter of
    /// the bound — once every line or two for a bound under four — rather than at every event.
    /// A bound of one keeps its one event.
    ///
    /// ```
    /// use majordomus_cli::execution::Limits;
    /// assert_eq!(Limits { max_events: 4, max_journal_events: 4, ..Limits::default() }.journal_keep(), 3);
    /// assert_eq!(Limits { max_events: 2, max_journal_events: 2, ..Limits::default() }.journal_keep(), 1);
    /// assert_eq!(Limits { max_events: 1, max_journal_events: 1, ..Limits::default() }.journal_keep(), 1);
    /// ```
    pub fn journal_keep(self) -> usize {
        let bound = self.journal_events();
        bound.saturating_sub((bound / 4).max(1)).max(1)
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_executions: 200,
            max_events: 2_000,
            max_log_chars: 2_000,
            max_subscriber_queue: 512,
            max_running: 4,
            max_journal_events: 10_000,
        }
    }
}

/// What a subscriber receives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// One event, in order.
    Event(Arc<ExecutionEvent>),
    /// The subscriber fell behind and events were dropped rather than buffered. It must
    /// read the snapshot and the history again from the sequence it last saw.
    Lagged {
        /// How many events were dropped.
        dropped: u64,
    },
}

/// A page of an execution's retained history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventPage {
    /// The events, oldest first.
    pub events: Vec<Arc<ExecutionEvent>>,
    /// The sequence of the last event in this page; the cursor for the next.
    pub last_sequence: u64,
    /// Whether more events follow this page right now.
    pub more: bool,
    /// Whether events before this page were dropped by the bound.
    pub truncated: bool,
    /// The events between the cursor and this page that the bound dropped, by sequence
    /// (I4883): what a reader is told it will never see.
    pub dropped: Option<DroppedRange>,
}

/// A run of an execution's events the bound dropped, `from` to `to`, both included (I4883).
///
/// ```
/// use majordomus_cli::execution::DroppedRange;
/// let gone = DroppedRange { from: 1, to: 40 };
/// assert_eq!(serde_json::to_value(gone).unwrap(), serde_json::json!({ "from": 1, "to": 40 }));
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct DroppedRange {
    /// The first sequence dropped.
    pub from: u64,
    /// The last sequence dropped.
    pub to: u64,
}

/// Which executions a subscriber wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    /// Every execution this process runs.
    All,
    /// Only these.
    Only(Vec<ExecutionId>),
}

impl Filter {
    /// Does this filter want events about `id`?
    pub fn wants(&self, id: &ExecutionId) -> bool {
        match self {
            Filter::All => true,
            Filter::Only(ids) => ids.contains(id),
        }
    }
}

/// The outcome of asking to cancel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancelOutcome {
    /// The token is set and a cancelling event was published.
    Requested,
    /// It had already been asked for.
    AlreadyRequested,
    /// It had already finished; nothing was done.
    AlreadyFinished(ExecutionState),
    /// Its outcome is not known: whether the work happened waits for a reconciliation, and
    /// a stop cannot change what already did or did not happen. Nothing was done.
    OutcomeUnknown,
    /// No such execution.
    Unknown,
}

/// What an execution is when it is created: everything about it that does not move.
///
/// ```
/// use majordomus_cli::execution::{Actor, EventPayload, ExecutionId, ExecutionState};
/// use majordomus_cli::execution::{ExecutionStore, Limits, RepositoryRef, Seed};
/// let store = ExecutionStore::new(Limits::default());
/// let seed = || Seed {
///     capability: "executions.demonstrate",
///     title: "Demonstrate an execution",
///     input: serde_json::json!({ "steps": 1 }),
///     cancellable: true,
///     actor: Actor::reported(4242),
///     repository: RepositoryRef { name: "r".into(), id: "id".into(), branch: None },
/// };
/// let id = ExecutionId::fresh();
/// store.adopt(id.clone(), seed(), 4242).unwrap();
/// let held = store.get(&id).unwrap();
/// assert_eq!(held.capability, "executions.demonstrate");
/// assert_eq!((held.state, held.actor.pid), (ExecutionState::Queued, Some(4242)));
/// ```
#[derive(Debug, Clone)]
pub struct Seed<'a> {
    /// The capability's canonical id.
    pub capability: &'a str,
    /// Its title.
    pub title: &'a str,
    /// The input, with every sensitive value already replaced.
    pub input: Value,
    /// Whether asking it to stop will do anything.
    pub cancellable: bool,
    /// Who asked for it.
    pub actor: Actor,
    /// Which repository it runs against.
    pub repository: RepositoryRef,
}

struct Subscriber {
    id: u64,
    filter: Filter,
    tx: std::sync::mpsc::SyncSender<Delivery>,
    dropped: u64,
}

/// How often a process that runs an execution and reports it to a server says so, at the
/// least, while nothing else happens: the reporter's heartbeat.
pub const REPORT_HEARTBEAT: Duration = Duration::from_secs(2);

/// How long a reported execution may go without a report before this store stops believing
/// it is still going: fifteen heartbeats. A `majordomus run` that was killed sends nothing
/// more, and an execution shown as running for ever would be a history no writer reaches.
pub const REPORT_SILENCE: Duration = Duration::from_secs(30);

/// The outcome of one report from the process that runs an execution.
///
/// ```
/// use majordomus_cli::execution::{Actor, EventPayload, ExecutionId, ExecutionState};
/// use majordomus_cli::execution::{ExecutionStore, Limits, RepositoryRef, Seed};
/// let store = ExecutionStore::new(Limits::default());
/// let seed = || Seed {
///     capability: "executions.demonstrate",
///     title: "Demonstrate an execution",
///     input: serde_json::json!({ "steps": 1 }),
///     cancellable: true,
///     actor: Actor::reported(4242),
///     repository: RepositoryRef { name: "r".into(), id: "id".into(), branch: None },
/// };
/// let id = ExecutionId::fresh();
/// store.adopt(id.clone(), seed(), 4242).unwrap();
/// // the reporter's own sequence: 1 is its `created`, already held here
/// use majordomus_cli::execution::ReportOutcome;
/// let outcome: ReportOutcome = store.report(&id, vec![(2, EventPayload::Started)]).unwrap();
/// assert_eq!((outcome.applied, outcome.through, outcome.cancel_requested), (1, 2, false));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportOutcome {
    /// How many of the reported events were applied here.
    pub applied: usize,
    /// The reporter's sequence this store holds everything up to: where its next report
    /// starts. Behind what was sent when the report had a gap in it.
    pub through: u64,
    /// Whether somebody asked this process to stop the execution. Only the process that
    /// runs it can, so the reporter is told and cancels its own.
    pub cancel_requested: bool,
}

/// Why an execution was not adopted from a report.
///
/// ```
/// use majordomus_cli::execution::{Actor, EventPayload, ExecutionId, ExecutionState};
/// use majordomus_cli::execution::{ExecutionStore, Limits, RepositoryRef, Seed};
/// let store = ExecutionStore::new(Limits::default());
/// let seed = || Seed {
///     capability: "executions.demonstrate",
///     title: "Demonstrate an execution",
///     input: serde_json::json!({ "steps": 1 }),
///     cancellable: true,
///     actor: Actor::reported(4242),
///     repository: RepositoryRef { name: "r".into(), id: "id".into(), branch: None },
/// };
/// use majordomus_cli::execution::{ActorKind, AdoptError};
/// let own = ExecutionId::fresh();
/// let mut mine = seed();
/// mine.actor = Actor::of(ActorKind::Http);
/// store.create(
///     own.clone(), mine.capability, mine.title, mine.input, mine.cancellable, mine.actor,
///     mine.repository,
/// );
/// assert_eq!(store.adopt(own.clone(), seed(), 4242), Err(AdoptError::Own(own)));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdoptError {
    /// The id names an execution this process runs itself; a report cannot write into it.
    #[error("{0} is an execution this process runs itself, not one another process reports")]
    Own(ExecutionId),
}

/// What a store keeps about an execution another process runs and reports here.
struct Reported {
    /// The reporter's sequence of the last event taken: where its next report resumes.
    through: u64,
    /// When it last reported.
    heard: Instant,
    /// The process that runs it.
    pid: u32,
}

struct Record {
    snapshot: Execution,
    events: VecDeque<Arc<ExecutionEvent>>,
    /// The sequence of the oldest retained event; 1 while nothing has been dropped.
    first_retained: u64,
    cancel: Arc<AtomicBool>,
    cancel_requested: bool,
    started: Option<Instant>,
    /// Present when the work runs in another process that reports it here.
    reported: Option<Reported>,
    /// The digest of the input a keyed start was sent with: what a repeated start with the
    /// same key must match to be answered this execution.
    digest: Option<String>,
    /// The key a keyed start was sent with, as parsed: what [`scope_of`] holds it under.
    key: Option<IdempotencyKey>,
    /// Read back from the journal at start (I4480): the process that ran it is gone, so
    /// nothing moves it again, and the bound may forget it as it forgets a finished one.
    recovered: bool,
    /// Read back from the journal at start, whatever has happened to it since: an outcome
    /// said unknown by the restart, not by its own reporter, which a reporter heard from
    /// again may still settle, and so may still be asked to stop.
    restored: bool,
    /// How many event lines its journal file holds.
    journaled: usize,
    /// When it was accepted, in nanoseconds since the epoch: what its journal orders it by.
    accepted: u64,
    /// Whether its journal keeps the digest (I4885): set when nothing of the input the digest
    /// was taken over was redacted, so the digest says nothing the file does not.
    keeps_digest: bool,
    /// When its journal file was last synced (I4885).
    synced: Option<Instant>,
    /// Whether a journal write for it failed already: the first failure is said on it, once.
    journal_failed: bool,
}

impl Record {
    /// What its snapshot lines are written with.
    fn head(&self) -> Head<'_> {
        Head {
            snapshot: &self.snapshot,
            accepted: self.accepted,
            digest: self.digest.as_deref().filter(|_| self.keeps_digest),
        }
    }
}

/// What an idempotency key is unique within: one repository's one capability. The same key
/// sent to two capabilities, or by two repositories to one process, names two requests.
type KeyScope = (String, String, IdempotencyKey);

/// The scope a keyed execution's key is held under; `None` for one started without a key.
fn scope_of(record: &Record) -> Option<KeyScope> {
    let key = record.key.clone()?;
    Some((
        record.snapshot.repository.id.clone(),
        record.snapshot.capability.clone(),
        key,
    ))
}

struct Inner {
    records: BTreeMap<ExecutionId, Record>,
    order: VecDeque<ExecutionId>,
    subscribers: Vec<Subscriber>,
    /// Which execution each idempotency key started, for as long as that execution is held:
    /// the entry goes when [`ExecutionStore::evict`] forgets the record, and with it the
    /// only thing a repeated start could be answered with.
    keys: HashMap<KeyScope, ExecutionId>,
    /// What the journal said when it was opened; `None` while there is no journal.
    journal_status: Option<JournalStatus>,
}

/// What a keyed start is held to: the key the client sent, and the digest of the input it
/// sent with it (the engine takes it over the capability's input in canonical JSON, so two
/// inputs equal as data are one input whatever order a client wrote their keys in).
///
/// The digest never leaves the store: it is not in the snapshot, the events or any answer.
///
/// ```
/// use majordomus_cli::execution::{Idempotency, IdempotencyKey};
/// let held = Idempotency {
///     key: IdempotencyKey::parse("click-1").unwrap(),
///     digest: majordomus_cli::policy::sha256_hex(r#"{"steps":1}"#),
/// };
/// assert_eq!(held.key.as_str(), "click-1");
/// assert_eq!(held.digest.len(), 64, "a hex SHA-256");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Idempotency {
    /// The key.
    pub key: IdempotencyKey,
    /// The digest of the input the key was sent with.
    pub digest: String,
}

/// What [`ExecutionStore::create_once`] did with a start: recorded a new execution, or
/// found the one its key had already started and recorded nothing.
///
/// ```
/// use majordomus_cli::execution::{Actor, ActorKind, Admission, ExecutionId, ExecutionStore};
/// use majordomus_cli::execution::{Limits, RepositoryRef, Seed};
/// let store = ExecutionStore::new(Limits::default());
/// let seed = Seed {
///     capability: "executions.demonstrate",
///     title: "Demonstrate an execution",
///     input: serde_json::json!({}),
///     cancellable: true,
///     actor: Actor::of(ActorKind::Http),
///     repository: RepositoryRef { name: "r".into(), id: "id".into(), branch: None },
/// };
/// // without a key there is nothing to find: every start is created
/// let created = store.create_once(ExecutionId::fresh(), seed, None).unwrap();
/// assert!(matches!(created, Admission::Created(token) if !token.load(std::sync::atomic::Ordering::SeqCst)));
/// ```
#[derive(Debug, Clone)]
pub enum Admission {
    /// A new execution was recorded; this is its cancellation token.
    Created(Arc<AtomicBool>),
    /// The key had already started this execution with the same input: nothing new was
    /// recorded, and this is the execution's snapshot as it stands.
    Existing(Box<Execution>),
}

/// A key sent again with a different input: refused, because answering the first execution
/// would tell the client its second request ran when it did not, and starting a second one
/// would make the key mean nothing.
///
/// ```
/// use majordomus_cli::execution::{ExecutionId, KeyConflict};
/// let existing = ExecutionId::fresh();
/// let refused = KeyConflict {
///     key: "click-1".into(),
///     capability: "executions.demonstrate".into(),
///     existing: existing.clone(),
/// };
/// assert!(refused.to_string().contains(existing.as_str()), "the refusal names what the key started");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "the idempotency key '{key}' already started {existing} of {capability} with a different \
     input; send the same input to be answered {existing}, or a new key to start another \
     execution"
)]
pub struct KeyConflict {
    /// The key.
    pub key: String,
    /// The capability it was sent to.
    pub capability: String,
    /// The execution the key already started.
    pub existing: ExecutionId,
}

/// Why an outcome was not reconciled (I4885).
///
/// ```
/// use majordomus_cli::execution::{ExecutionState, ReconcileError};
/// let said = ReconcileError::NotUnknown(ExecutionState::Succeeded).to_string();
/// assert!(said.contains("succeeded"), "{said}");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReconcileError {
    /// No such execution here.
    #[error("no such execution in this process")]
    Unknown,
    /// Its outcome is known already: only `unknown_outcome` is reconciled.
    #[error("its outcome is known: it is {}, and only an outcome that is not known is reconciled", .0.as_str())]
    NotUnknown(ExecutionState),
    /// What was offered as its outcome is not one: `completed` or `failed`.
    #[error("a reconciliation ends an execution completed or failed, from what was found")]
    NotAnOutcome,
}

/// The executions of one process.
pub struct ExecutionStore {
    limits: Limits,
    inner: Mutex<Inner>,
    next_subscriber: AtomicU64,
    /// The journal, once [`ExecutionStore::open_journal`] opened one.
    journal: OnceLock<ExecutionJournal>,
    /// How many journal writes failed.
    journal_failures: AtomicUsize,
    /// Why the journal is no longer written, once it is not (I4885).
    journal_closed: OnceLock<String>,
}

impl ExecutionStore {
    /// A store with these limits.
    pub fn new(limits: Limits) -> Self {
        ExecutionStore {
            limits,
            inner: Mutex::new(Inner {
                records: BTreeMap::new(),
                order: VecDeque::new(),
                subscribers: Vec::new(),
                keys: HashMap::new(),
                journal_status: None,
            }),
            next_subscriber: AtomicU64::new(1),
            journal: OnceLock::new(),
            journal_failures: AtomicUsize::new(0),
            journal_closed: OnceLock::new(),
        }
    }

    /// Open the journal of the checkout at `root` (I4480), read back every execution it
    /// holds, and keep appending to it from now on.
    ///
    /// An execution found unfinished — accepted, queued, claimed, running, verifying or
    /// cancelling — moves to `unknown_outcome` with an event that says the process that
    /// accepted it ended: whether its work happened is not known, and nothing runs it again.
    /// One found `authorizing` was never let run, and fails saying so. Every restored record
    /// is settled here: the store refuses any event about it afterwards, it holds no running
    /// slot, keeps no server from going idle, and the bound may forget it. A damaged line is
    /// counted in the answer, never fatal.
    ///
    /// A store opens one journal; a second call reads the first one's directory again. The
    /// journal is kept only once it has been read: a store that could not read it writes
    /// nothing to it either, rather than journaling executions it would not report.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, ActorKind, EventPayload, ExecutionId};
    /// use majordomus_cli::execution::{ExecutionState, ExecutionStore, Limits, RepositoryRef};
    /// let root = tempfile::tempdir().unwrap();
    /// let before = ExecutionStore::new(Limits::default());
    /// before.open_journal(root.path()).unwrap();
    /// let id = ExecutionId::fresh();
    /// before.create(id.clone(), "demo.x", "Demo", serde_json::json!({}), true,
    ///     Actor::of(ActorKind::Internal),
    ///     RepositoryRef { name: "r".into(), id: "r".into(), branch: None });
    /// before.publish(&id, EventPayload::Started);
    /// drop(before); // the process ends while it runs
    ///
    /// let after = ExecutionStore::new(Limits::default());
    /// let status = after.open_journal(root.path()).unwrap();
    /// assert_eq!((status.recovered, status.unknown_outcome), (1, 1));
    /// assert_eq!(after.get(&id).unwrap().state, ExecutionState::UnknownOutcome);
    /// assert!(after.publish(&id, EventPayload::Started).is_none(), "never run again");
    /// ```
    pub fn open_journal(&self, root: &Path) -> std::io::Result<JournalStatus> {
        let opened = ExecutionJournal::in_dir(&root.join(JOURNAL_DIR))?;
        let (read, unreadable_files) = match self.journal.get() {
            Some(journal) => journal.read_all()?,
            None => opened.read_all()?,
        };
        // already set by an earlier call, whose directory was the one read: kept
        let journal = self.journal.get_or_init(|| opened);
        // oldest accepted first, as the store held them: what the bound forgets first
        let found: BTreeMap<(u64, ExecutionId), Recovered> = read
            .into_iter()
            .map(|r| ((r.accepted, r.snapshot.id.clone()), r))
            .collect();
        let mut status = JournalStatus {
            path: JOURNAL_DIR.to_string(),
            unreadable_files,
            ..JournalStatus::default()
        };
        // a worker an earlier server left running is settled before anything is held (I4885):
        // stopped by its exact pid when it is still the process spawned, and said on its run;
        // an execution this store already holds is its own and is never asked about
        let held: Vec<ExecutionId> = self.lock().records.keys().cloned().collect();
        let mut left_behind: HashMap<ExecutionId, EventPayload> = HashMap::new();
        for recovered in found.values() {
            let (id, state) = (&recovered.snapshot.id, recovered.snapshot.state);
            if held.contains(id) {
                continue;
            }
            let unfinished = state.is_active() && state != ExecutionState::UnknownOutcome;
            if let Some(worker) = journal.worker_of(id).filter(|_| unfinished) {
                let fate = super::durable::settle(&worker);
                tracing::warn!(execution_id = %id, pid = worker.pid, fate = ?fate, "a worker an earlier server left behind was settled");
                left_behind.insert(
                    id.clone(),
                    EventPayload::Diagnostic(fate.diagnostic(&worker)),
                );
            }
            journal.forget_worker(id);
        }
        let mut published = Vec::new();
        {
            let mut inner = self.lock();
            for recovered in found.into_values() {
                status.recovered += 1;
                status.damaged_lines += recovered.damaged;
                let damaged = recovered.damaged > 0;
                let record = self.restore(recovered);
                let id = record.snapshot.id.clone();
                let state = record.snapshot.state;
                if damaged {
                    // written again whole, so the next line does not glue onto torn bytes
                    let keep = record.journaled;
                    self.journal_write(|j| j.compact(record.head(), keep).map(drop));
                }
                if let Some(scope) = scope_of(&record) {
                    inner.keys.insert(scope, id.clone());
                }
                inner.records.insert(id.clone(), record);
                inner.order.push_back(id.clone());
                if state.is_active() && state != ExecutionState::UnknownOutcome {
                    let settled = left_behind.remove(&id);
                    for payload in settled.into_iter().chain(recovery(state, &id)) {
                        published.extend(self.publish_locked(&mut inner, &id, payload));
                    }
                }
                let now = inner.records.get_mut(&id).map(|r| {
                    r.recovered = true;
                    r.snapshot.state
                });
                if state != ExecutionState::UnknownOutcome
                    && now == Some(ExecutionState::UnknownOutcome)
                {
                    status.unknown_outcome += 1;
                }
            }
            self.evict(&mut inner);
            inner.journal_status = Some(status.clone());
        }
        for (event, deliveries) in published {
            traced(&event, deliveries);
        }
        tracing::info!(
            journal = JOURNAL_DIR,
            recovered = status.recovered,
            unknown_outcome = status.unknown_outcome,
            damaged_lines = status.damaged_lines,
            "the execution journal was read back"
        );
        Ok(status)
    }

    /// A record rebuilt from what its journal file holds: the last snapshot with the events
    /// after it folded in, and the newest events the memory bound keeps.
    fn restore(&self, recovered: Recovered) -> Record {
        let Recovered {
            snapshot,
            accepted,
            events,
            digest,
            reported,
            ..
        } = recovered;
        // an execution another process ran and reported here is that process's still: if it
        // runs on, its next report resumes where the journal says this store had got to
        let reported = snapshot.actor.pid.map(|pid| Reported {
            through: reported.unwrap_or(1),
            heard: Instant::now(),
            pid,
        });
        let key = snapshot
            .idempotency_key
            .as_deref()
            .and_then(|k| IdempotencyKey::parse(k).ok());
        let folded = snapshot.last_sequence;
        let mut record = Record {
            snapshot,
            events: VecDeque::new(),
            first_retained: 1,
            cancel: Arc::new(AtomicBool::new(false)),
            cancel_requested: false,
            started: None,
            reported,
            // the digest is on disk only when it says nothing the file does not (I4885): read
            // back, a repeated start with the same input is answered this execution; without
            // it one is refused as a conflict naming it. Either way nothing a key started runs
            // twice across a restart
            keeps_digest: digest.is_some(),
            digest,
            key,
            recovered: false,
            restored: true,
            journaled: events.len(),
            accepted,
            synced: None,
            journal_failed: false,
        };
        for event in events {
            if event.sequence > folded {
                apply(
                    &mut record,
                    &event.payload,
                    event.sequence,
                    self.limits,
                    &event.timestamp,
                );
            }
            record.events.push_back(Arc::new(event));
        }
        while record.events.len() > self.limits.max_events {
            record.events.pop_front();
        }
        record.first_retained = record
            .events
            .front()
            .map_or(record.snapshot.last_sequence + 1, |e| e.sequence);
        record.snapshot.events_truncated |= record.first_retained > 1;
        record
    }

    /// What the journal said when it was opened, with the writes that failed since; `None`
    /// when this store keeps no journal.
    ///
    /// ```
    /// use majordomus_cli::execution::{ExecutionStore, Limits};
    /// let store = ExecutionStore::new(Limits::default());
    /// assert!(store.journal_status().is_none(), "a command run alone keeps none");
    /// let root = tempfile::tempdir().unwrap();
    /// store.open_journal(root.path()).unwrap();
    /// let status = store.journal_status().unwrap();
    /// assert_eq!((status.path.as_str(), status.write_failures), (".ai/local/state/executions", 0));
    /// ```
    pub fn journal_status(&self) -> Option<JournalStatus> {
        let mut status = self.lock().journal_status.clone()?;
        status.write_failures = self.journal_failures.load(Ordering::Relaxed);
        status.closed = self.journal_closed.get().cloned();
        Some(status)
    }

    /// One write to the journal, when there is one and this server still writes it. A failure
    /// is counted and logged and never fails the execution: the work is the point, and its
    /// record is a convenience a restart reads. The answer is the failure, which the caller
    /// says on the execution it was for (I4885).
    fn journal_write(
        &self,
        write: impl FnOnce(&ExecutionJournal) -> std::io::Result<()>,
    ) -> Option<String> {
        if self.journal_closed.get().is_some() {
            return None;
        }
        let journal = self.journal.get()?;
        let e = write(journal).err()?;
        self.journal_failures.fetch_add(1, Ordering::Relaxed);
        let why = format!(
            "an execution journal write to {} failed ({e}); the execution goes on, and a restart answers only for what was written",
            journal.dir().display()
        );
        tracing::warn!("{why}");
        Some(e.to_string())
    }

    /// Stop writing the journal (I4885): this server no longer holds its checkout's lease, so
    /// the journal is the successor's, which read it when it started and answers for it. Every
    /// run this server still holds is told, with an `execution.diagnostic` `journal_closed`,
    /// that what it says from now on is kept in this process's memory only; the journal
    /// status says why. Asked again, it changes nothing.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, ActorKind, ExecutionId, ExecutionStore, Limits, RepositoryRef};
    /// let root = tempfile::tempdir().unwrap();
    /// let store = ExecutionStore::new(Limits::default());
    /// store.open_journal(root.path()).unwrap();
    /// let id = ExecutionId::fresh();
    /// store.create(id.clone(), "demo.x", "Demo", serde_json::json!({}), true,
    ///     Actor::of(ActorKind::Internal), RepositoryRef { name: "r".into(), id: "r".into(), branch: None });
    /// store.close_journal("another server took the lease");
    /// store.close_journal("asked twice");
    /// assert_eq!(store.journal_status().unwrap().closed.as_deref(), Some("another server took the lease"));
    /// assert_eq!(store.get(&id).unwrap().diagnostics[0].code, "journal_closed");
    /// assert!(store.worker_file(&id).is_none(), "a worker is named in a journal this server writes");
    /// ```
    pub fn close_journal(&self, why: &str) {
        if self.journal_closed.set(why.to_string()).is_err() {
            return;
        }
        let mut published = Vec::new();
        {
            let mut inner = self.lock();
            let open: Vec<ExecutionId> = inner
                .records
                .iter()
                .filter(|(_, r)| r.snapshot.state.is_active() && !r.recovered)
                .map(|(id, _)| id.clone())
                .collect();
            for id in open {
                let said = EventPayload::Diagnostic(ExecutionDiagnostic {
                    severity: crate::model::Severity::Warning,
                    code: "journal_closed".into(),
                    summary: format!(
                        "this server stopped writing its execution journal ({why}): what this run says from now on is kept in this server's memory only, and a restart will not answer for it"
                    ),
                    detail: None,
                    suggestion: Some(
                        "the server that holds the checkout's lease now answers for the journal; this one serves its open channels and ends with them".into(),
                    ),
                });
                published.extend(self.publish_locked(&mut inner, &id, said));
            }
        }
        for (event, deliveries) in published {
            traced(&event, deliveries);
        }
        tracing::warn!(
            why,
            "the execution journal is no longer written by this server"
        );
    }

    /// Where the worker a run of `id` spawns is named (I4885), while this server writes a
    /// journal: `<id>.worker.pid` beside its file, read by the next server to stop a worker
    /// this one leaves behind.
    ///
    /// ```
    /// use majordomus_cli::execution::{ExecutionId, ExecutionStore, Limits};
    /// let store = ExecutionStore::new(Limits::default());
    /// let id = ExecutionId::fresh();
    /// assert!(store.worker_file(&id).is_none(), "no journal, no name");
    /// let root = tempfile::tempdir().unwrap();
    /// store.open_journal(root.path()).unwrap();
    /// let file = store.worker_file(&id).unwrap();
    /// assert!(file.ends_with(format!(".ai/local/state/executions/{id}.worker.pid")));
    /// ```
    pub fn worker_file(&self, id: &ExecutionId) -> Option<std::path::PathBuf> {
        if self.journal_closed.get().is_some() {
            return None;
        }
        self.journal.get().map(|j| j.worker_file(id))
    }

    /// Keep the digest of a keyed execution's input in its journal (I4885): what the engine
    /// asks when nothing of the input was redacted, so the digest reveals nothing the file
    /// does not, and a key repeated with the same input after a restart is answered this
    /// execution rather than refused. `false` when there is no such execution or it has no key.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, ActorKind, Admission, ExecutionId, ExecutionStore};
    /// use majordomus_cli::execution::{Idempotency, IdempotencyKey, Limits, RepositoryRef, Seed};
    /// let root = tempfile::tempdir().unwrap();
    /// let seed = || Seed {
    ///     capability: "c", title: "t", input: serde_json::json!({ "a": 1 }), cancellable: true,
    ///     actor: Actor::of(ActorKind::Internal),
    ///     repository: RepositoryRef { name: "r".into(), id: "r".into(), branch: None },
    /// };
    /// let keyed = || Some(Idempotency { key: IdempotencyKey::parse("k").unwrap(), digest: "d".into() });
    /// let before = ExecutionStore::new(Limits::default());
    /// before.open_journal(root.path()).unwrap();
    /// let id = ExecutionId::fresh();
    /// before.create_once(id.clone(), seed(), keyed()).unwrap();
    /// assert!(before.keep_digest(&id));
    /// assert!(before.keep_digest(&id), "kept already");
    /// assert!(!before.keep_digest(&ExecutionId::fresh()));
    /// drop(before);
    /// let after = ExecutionStore::new(Limits::default());
    /// after.open_journal(root.path()).unwrap();
    /// match after.create_once(ExecutionId::fresh(), seed(), keyed()).unwrap() {
    ///     Admission::Existing(e) => assert_eq!(e.id, id, "answered, not refused"),
    ///     Admission::Created(_) => panic!("a key read back started a second execution"),
    /// }
    /// ```
    pub fn keep_digest(&self, id: &ExecutionId) -> bool {
        let mut inner = self.lock();
        let Some(record) = inner.records.get_mut(id) else {
            return false;
        };
        if record.digest.is_none() {
            return false;
        }
        if !std::mem::replace(&mut record.keeps_digest, true) {
            let record = &*record;
            self.journal_write(|j| j.append_snapshot(record.head()));
        }
        true
    }

    /// Settle an execution whose outcome is not known from what was found (I4885): each
    /// finding is said on it first, as an `execution.diagnostic`, and then `outcome` — an
    /// `execution.completed` or an `execution.failed` — ends it, or, with none, it stays of
    /// unknown outcome with the findings said. This is the one way out of `unknown_outcome`
    /// for an execution read back from the journal, which nothing else may move; what reads
    /// the evidence is the caller's (`executions.reconcile`), and nothing is run again.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, ActorKind, EventPayload, ExecutionDiagnostic, ExecutionId};
    /// use majordomus_cli::execution::{ExecutionState, ExecutionStore, Limits, ReconcileError, RepositoryRef};
    /// let root = tempfile::tempdir().unwrap();
    /// let before = ExecutionStore::new(Limits::default());
    /// before.open_journal(root.path()).unwrap();
    /// let id = ExecutionId::fresh();
    /// before.create(id.clone(), "demo.x", "Demo", serde_json::json!({}), true,
    ///     Actor::of(ActorKind::Internal), RepositoryRef { name: "r".into(), id: "r".into(), branch: None });
    /// before.publish(&id, EventPayload::Started);
    /// drop(before);
    /// let after = ExecutionStore::new(Limits::default());
    /// after.open_journal(root.path()).unwrap();
    /// let found = ExecutionDiagnostic { severity: majordomus_cli::Severity::Info, code: "reconciled".into(),
    ///     summary: "the branch is on origin".into(), detail: None, suggestion: None };
    /// let done = EventPayload::Completed { output: serde_json::json!({ "found": true }) };
    /// let refused = after.reconcile(&id, vec![found.clone()], Some(EventPayload::Started));
    /// assert_eq!(refused.unwrap_err(), ReconcileError::NotAnOutcome);
    /// let settled = after.reconcile(&id, vec![found.clone()], Some(done)).unwrap();
    /// assert_eq!(settled.state, ExecutionState::Succeeded);
    /// assert_eq!(settled.diagnostics.last().unwrap().code, "reconciled");
    /// assert!(after.publish(&id, EventPayload::Started).is_none(), "still settled");
    /// let known = after.reconcile(&id, vec![], None).unwrap_err();
    /// assert_eq!(known, ReconcileError::NotUnknown(ExecutionState::Succeeded));
    /// let none = after.reconcile(&ExecutionId::fresh(), vec![found], None).unwrap_err();
    /// assert_eq!(none, ReconcileError::Unknown);
    /// ```
    pub fn reconcile(
        &self,
        id: &ExecutionId,
        findings: Vec<ExecutionDiagnostic>,
        outcome: Option<EventPayload>,
    ) -> Result<Execution, ReconcileError> {
        if outcome.as_ref().is_some_and(|o| {
            !matches!(
                o,
                EventPayload::Completed { .. } | EventPayload::Failed { .. }
            )
        }) {
            return Err(ReconcileError::NotAnOutcome);
        }
        let mut published = Vec::new();
        let settled = {
            let mut inner = self.lock();
            let record = inner.records.get_mut(id).ok_or(ReconcileError::Unknown)?;
            let state = record.snapshot.state;
            if state != ExecutionState::UnknownOutcome {
                return Err(ReconcileError::NotUnknown(state));
            }
            // read back from the journal it is settled, and nothing moves it; this is the one
            // move it is let make, under the same hold of the lock
            let recovered = std::mem::replace(&mut record.recovered, false);
            let payloads = findings
                .into_iter()
                .map(EventPayload::Diagnostic)
                .chain(outcome);
            for payload in payloads {
                published.extend(self.publish_locked(&mut inner, id, payload));
            }
            // the record was found above, under this same lock: it is still there
            inner.records.get_mut(id).map(|record| {
                record.recovered = recovered;
                record.snapshot.clone()
            })
        };
        for (event, deliveries) in published {
            traced(&event, deliveries);
        }
        settled.ok_or(ReconcileError::Unknown)
    }

    /// The limits this store was built with.
    pub fn limits(&self) -> Limits {
        self.limits
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // a poisoned lock means a thread panicked while holding it. The snapshot it was
        // editing is one execution's, the rest of the store is intact, and refusing every
        // further execution because one handler panicked would turn a contained failure
        // into an outage.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Record a new execution and publish its first event. Returns its cancellation token.
    ///
    /// The execution is created queued: what runs it decides when it starts.
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        &self,
        id: ExecutionId,
        capability: &str,
        title: &str,
        input: Value,
        cancellable: bool,
        actor: Actor,
        repository: RepositoryRef,
    ) -> Arc<AtomicBool> {
        let (record, created) = self.record(
            &id,
            Seed {
                capability,
                title,
                input,
                cancellable,
                actor,
                repository,
            },
            None,
            None,
        );
        let cancel = Arc::clone(&record.cancel);
        self.hold(&mut self.lock(), id.clone(), record);
        self.publish(&id, created);
        cancel
    }

    /// Record a new execution that waits for a policy decision before it may be queued,
    /// and publish its first events. Returns its cancellation token.
    ///
    /// The execution is created `authorizing`, the one state nothing moves into: whatever
    /// takes the decision publishes `execution.queued` to admit it or `execution.refused`
    /// to refuse it, and the store holds both to [`ExecutionState::may_move_to`]. Nothing in
    /// this process runs an execution that is admitted this way: it is for a worker that
    /// claims its tickets from the queue.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, ActorKind, EventPayload, ExecutionError};
    /// use majordomus_cli::execution::{ExecutionId, ExecutionState, ExecutionStore, Limits};
    /// use majordomus_cli::execution::{RepositoryRef, Seed};
    /// let store = ExecutionStore::new(Limits::default());
    /// let seed = || Seed {
    ///     capability: "executions.demonstrate",
    ///     title: "Demonstrate an execution",
    ///     input: serde_json::json!({ "steps": 1 }),
    ///     cancellable: true,
    ///     actor: Actor::of(ActorKind::Http),
    ///     repository: RepositoryRef { name: "r".into(), id: "id".into(), branch: None },
    /// };
    /// let admitted = ExecutionId::fresh();
    /// store.create_authorizing(admitted.clone(), seed());
    /// assert_eq!(store.get(&admitted).unwrap().state, ExecutionState::Authorizing);
    /// assert!(store.publish(&admitted, EventPayload::Started).is_none(), "not authorised yet");
    /// assert!(store.publish(&admitted, EventPayload::Queued { ahead: 0 }).is_some());
    /// assert_eq!(store.get(&admitted).unwrap().state, ExecutionState::Queued);
    ///
    /// let refused = ExecutionId::fresh();
    /// store.create_authorizing(refused.clone(), seed());
    /// let error = ExecutionError {
    ///     code: "refused".into(),
    ///     message: "the policy does not allow this capability here".into(),
    ///     suggestion: None,
    ///     correlation_id: refused.to_string(),
    /// };
    /// let policy = Some("project.example".to_string());
    /// assert!(store.publish(&refused, EventPayload::Refused { error, policy }).is_some());
    /// let held = store.get(&refused).unwrap();
    /// assert_eq!(held.state, ExecutionState::Refused);
    /// assert_eq!(held.error.unwrap().code, "refused");
    /// assert!(held.finished_at.is_some(), "refused is final");
    /// ```
    pub fn create_authorizing(&self, id: ExecutionId, seed: Seed<'_>) -> Arc<AtomicBool> {
        let (mut record, created) = self.record(&id, seed, None, None);
        record.snapshot.state = ExecutionState::Authorizing;
        let cancel = Arc::clone(&record.cancel);
        self.hold(&mut self.lock(), id.clone(), record);
        self.publish(&id, created);
        // the state it was created in, said as an event too, so the stream alone tells it
        self.publish(&id, EventPayload::Authorizing);
        cancel
    }

    /// Record a new execution unless its idempotency key already started one (I4000).
    ///
    /// Without a key this is [`Self::create`]. With one, the key is looked up and the
    /// record inserted under one hold of the lock, so two starts sent at once with one key
    /// record one execution, never two: the second is answered the first's snapshot when
    /// its input digest is the same, and refused with [`KeyConflict`] when it is not. A key
    /// is held for as long as the execution it started is: once the bound forgets a
    /// finished execution, its key starts a new one.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, ActorKind, Admission, ExecutionId, ExecutionStore};
    /// use majordomus_cli::execution::{Idempotency, IdempotencyKey, Limits, RepositoryRef, Seed};
    /// let store = ExecutionStore::new(Limits::default());
    /// let seed = || Seed {
    ///     capability: "executions.demonstrate",
    ///     title: "Demonstrate an execution",
    ///     input: serde_json::json!({ "steps": 1 }),
    ///     cancellable: true,
    ///     actor: Actor::of(ActorKind::Http),
    ///     repository: RepositoryRef { name: "r".into(), id: "id".into(), branch: None },
    /// };
    /// let keyed = |digest: &str| Some(Idempotency {
    ///     key: IdempotencyKey::parse("click-1").unwrap(),
    ///     digest: digest.into(),
    /// });
    /// let first = ExecutionId::fresh();
    /// assert!(matches!(store.create_once(first.clone(), seed(), keyed("a")), Ok(Admission::Created(_))));
    /// match store.create_once(ExecutionId::fresh(), seed(), keyed("a")).unwrap() {
    ///     Admission::Existing(e) => assert_eq!(e.id, first),
    ///     Admission::Created(_) => panic!("a repeated start started a second execution"),
    /// }
    /// let refused = store.create_once(ExecutionId::fresh(), seed(), keyed("b")).unwrap_err();
    /// assert_eq!(refused.existing, first);
    /// assert_eq!(store.len(), 1);
    /// ```
    pub fn create_once(
        &self,
        id: ExecutionId,
        seed: Seed<'_>,
        idempotency: Option<Idempotency>,
    ) -> Result<Admission, KeyConflict> {
        let (record, created) = self.record(&id, seed, None, idempotency.as_ref());
        let cancel = Arc::clone(&record.cancel);
        {
            let mut inner = self.lock();
            if let Some(scope) = scope_of(&record) {
                let held = inner
                    .keys
                    .get(&scope)
                    .and_then(|existing| inner.records.get(existing));
                if let Some(held) = held {
                    return if held.digest == record.digest {
                        Ok(Admission::Existing(Box::new(held.snapshot.clone())))
                    } else {
                        Err(KeyConflict {
                            key: scope.2.to_string(),
                            capability: scope.1,
                            existing: held.snapshot.id.clone(),
                        })
                    };
                }
                inner.keys.insert(scope, id.clone());
            }
            self.hold(&mut inner, id.clone(), record);
        }
        self.publish(&id, created);
        Ok(Admission::Created(cancel))
    }

    /// Hold an execution another process runs and reports here, so that this process's
    /// listing, snapshot, history and live channel show it as they show their own.
    ///
    /// Nothing runs here: what the record says is what the reporter says, through
    /// [`Self::report`]. Adopting an id already held as a reported execution changes
    /// nothing, so a reporter may send its description with every report. An id this
    /// process runs itself is refused.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, EventPayload, ExecutionId, ExecutionState};
    /// use majordomus_cli::execution::{ExecutionStore, Limits, RepositoryRef, Seed};
    /// let store = ExecutionStore::new(Limits::default());
    /// let seed = || Seed {
    ///     capability: "executions.demonstrate",
    ///     title: "Demonstrate an execution",
    ///     input: serde_json::json!({ "steps": 1 }),
    ///     cancellable: true,
    ///     actor: Actor::reported(4242),
    ///     repository: RepositoryRef { name: "r".into(), id: "id".into(), branch: None },
    /// };
    /// let id = ExecutionId::fresh();
    /// store.adopt(id.clone(), seed(), 4242).unwrap();
    /// store.adopt(id.clone(), seed(), 4242).unwrap(); // again: nothing changes
    /// assert!(store.is_reported(&id));
    /// assert_eq!(store.get(&id).unwrap().event_count, 1, "one `created` event");
    /// ```
    pub fn adopt(&self, id: ExecutionId, seed: Seed<'_>, pid: u32) -> Result<(), AdoptError> {
        {
            let inner = self.lock();
            if let Some(record) = inner.records.get(&id) {
                return match record.reported {
                    Some(_) => Ok(()),
                    None => Err(AdoptError::Own(id)),
                };
            }
        }
        let (record, created) = self.record(
            &id,
            seed,
            Some(Reported {
                // the reporter's first event is its own `created`, which this store has
                // just published for itself
                through: 1,
                heard: Instant::now(),
                pid,
            }),
            None,
        );
        self.hold(&mut self.lock(), id.clone(), record);
        self.publish(&id, created);
        Ok(())
    }

    /// Apply what the process running an execution reports, in its own sequence: each
    /// event at most once and in order, so a report sent twice or cut short is harmless.
    ///
    /// An event after a gap is not applied; the answer's `through` says where the reporter
    /// is to resume. An event this store's state machine refuses is passed over rather than
    /// believed, as one from a handler of this process would be. `None` when the id is not
    /// a reported execution of this store.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, EventPayload, ExecutionId, ExecutionState};
    /// use majordomus_cli::execution::{ExecutionStore, Limits, RepositoryRef, Seed};
    /// let store = ExecutionStore::new(Limits::default());
    /// let seed = || Seed {
    ///     capability: "executions.demonstrate",
    ///     title: "Demonstrate an execution",
    ///     input: serde_json::json!({ "steps": 1 }),
    ///     cancellable: true,
    ///     actor: Actor::reported(4242),
    ///     repository: RepositoryRef { name: "r".into(), id: "id".into(), branch: None },
    /// };
    /// let id = ExecutionId::fresh();
    /// store.adopt(id.clone(), seed(), 4242).unwrap();
    /// let started = store.report(&id, vec![(2, EventPayload::Started)]).unwrap();
    /// assert_eq!((started.applied, started.through), (1, 2));
    /// // sent twice: nothing more is applied
    /// assert_eq!(store.report(&id, vec![(2, EventPayload::Started)]).unwrap().applied, 0);
    /// // after a gap: nothing is applied, and the answer says where to resume
    /// let done = EventPayload::Completed { output: serde_json::json!(1) };
    /// assert_eq!(store.report(&id, vec![(4, done)]).unwrap().through, 2);
    /// assert_eq!(store.get(&id).unwrap().state, ExecutionState::Running);
    /// assert!(store.report(&ExecutionId::fresh(), Vec::new()).is_none(), "not a reported one");
    /// ```
    pub fn report(
        &self,
        id: &ExecutionId,
        events: impl IntoIterator<Item = (u64, EventPayload)>,
    ) -> Option<ReportOutcome> {
        let mut published = Vec::new();
        let limits = self.limits;
        let outcome = {
            let mut inner = self.lock();
            let mut through = {
                let record = inner.records.get_mut(id)?;
                let through = record.reported.as_ref()?.through;
                // the process that runs it is heard from again — after a restart read its
                // record back, or after it went silent — so what it reports is applied again,
                // and its outcome reconciles the unknown one
                record.recovered = false;
                through
            };
            let from = through;
            let mut applied = 0usize;
            for (sequence, payload) in events {
                if sequence <= through {
                    continue;
                }
                if sequence != through + 1 {
                    break;
                }
                through = sequence;
                let state = inner.records.get(id).map(|r| r.snapshot.state);
                let said_already = match &payload {
                    // the record was created here, with its own first event
                    EventPayload::Created { .. } => true,
                    // a stop this process asked for, which the reporter now repeats
                    EventPayload::Cancelling { .. } => state == Some(ExecutionState::Cancelling),
                    _ => false,
                };
                if said_already {
                    continue;
                }
                if let Some(event) = self.publish_locked(&mut inner, id, payload) {
                    applied += 1;
                    published.push(event);
                }
            }
            // the record was found reported above, under this same lock: it is still there
            inner.records.get_mut(id).map(|record| {
                record.reported.iter_mut().for_each(|reported| {
                    reported.through = through;
                    reported.heard = Instant::now();
                });
                if through > from {
                    self.journal_write(|j| {
                        j.append_reported(id, through)?;
                        journal_counted(j, &mut *record, limits)
                    });
                }
                ReportOutcome {
                    applied,
                    through,
                    cancel_requested: record.cancel_requested,
                }
            })
        };
        for (event, deliveries) in published {
            traced(&event, deliveries);
        }
        outcome
    }

    /// Mark every reported execution that is not finished and has not been heard from for
    /// longer than `silence` as of unknown outcome, and answer which. The process that ran
    /// it was killed or lost its way to this one; what it did afterwards is unknown here, so
    /// the execution says `unknown_outcome` — never `succeeded`, and not `failed` either,
    /// which would be a claim nobody can back. A reporter that comes back reconciles it
    /// with the outcome it reports; a `started` from it is refused, since nothing runs
    /// again until the outcome is known.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, EventPayload, ExecutionId, ExecutionState};
    /// use majordomus_cli::execution::{ExecutionStore, Limits, RepositoryRef, Seed};
    /// let store = ExecutionStore::new(Limits::default());
    /// let seed = || Seed {
    ///     capability: "executions.demonstrate",
    ///     title: "Demonstrate an execution",
    ///     input: serde_json::json!({ "steps": 1 }),
    ///     cancellable: true,
    ///     actor: Actor::reported(4242),
    ///     repository: RepositoryRef { name: "r".into(), id: "id".into(), branch: None },
    /// };
    /// use std::time::Duration;
    /// let id = ExecutionId::fresh();
    /// store.adopt(id.clone(), seed(), 4242).unwrap();
    /// store.report(&id, vec![(2, EventPayload::Started)]).unwrap();
    /// assert!(store.abandon_silent(Duration::from_secs(30)).is_empty(), "heard just now");
    /// std::thread::sleep(Duration::from_millis(20));
    /// assert_eq!(store.abandon_silent(Duration::from_millis(5)), vec![id.clone()]);
    /// let unknown = store.get(&id).unwrap();
    /// assert_eq!(unknown.state, ExecutionState::UnknownOutcome);
    /// assert_eq!(unknown.error.unwrap().code, "unavailable");
    /// assert!(store.abandon_silent(Duration::from_millis(5)).is_empty(), "said once");
    /// // the reporter is back: it may not run again, and its outcome reconciles the record
    /// assert_eq!(store.report(&id, vec![(3, EventPayload::Started)]).unwrap().applied, 0);
    /// let done = EventPayload::Completed { output: serde_json::json!(1) };
    /// assert_eq!(store.report(&id, vec![(4, done)]).unwrap().applied, 1);
    /// assert_eq!(store.get(&id).unwrap().state, ExecutionState::Succeeded);
    /// ```
    pub fn abandon_silent(&self, silence: Duration) -> Vec<ExecutionId> {
        let mut published = Vec::new();
        let abandoned = {
            let mut inner = self.lock();
            let silent: Vec<(ExecutionId, u32, u64)> = inner
                .records
                .iter()
                .filter(|(_, r)| r.snapshot.state.is_active())
                // said already: saying it again would only repeat the event
                .filter(|(_, r)| r.snapshot.state != ExecutionState::UnknownOutcome)
                .filter_map(|(id, r)| {
                    let reported = r.reported.as_ref()?;
                    let quiet = reported.heard.elapsed();
                    (quiet > silence).then(|| (id.clone(), reported.pid, quiet.as_secs()))
                })
                .collect();
            let mut abandoned = Vec::new();
            for (id, pid, quiet) in silent {
                let payload = EventPayload::UnknownOutcome {
                    error: ExecutionError {
                        code: "unavailable".into(),
                        message: format!(
                            "process {pid}, which ran this execution and reported it here, has not reported for {quiet} s; what it did afterwards is unknown to this server"
                        ),
                        suggestion: Some(
                            "the terminal that ran it has the outcome; `majordomus run` reports to the server only while it is running".into(),
                        ),
                        correlation_id: id.to_string(),
                    },
                };
                // a reported execution that still says queued was held by the process that
                // reported it, which may have entered the handler without saying so before
                // it went silent: that is the claim the table leaves unknown_outcome from,
                // and it is said first rather than skipped. The id is named abandoned only
                // when the outcome was published.
                let queued = inner.records.get(&id).map(|r| r.snapshot.state)
                    == Some(ExecutionState::Queued);
                if queued {
                    let claimed = EventPayload::Claimed {
                        holder: format!("process {pid}"),
                    };
                    published.extend(self.publish_locked(&mut inner, &id, claimed));
                }
                let event = self.publish_locked(&mut inner, &id, payload);
                abandoned.extend(event.is_some().then_some(id));
                published.extend(event);
            }
            // one said unknown whose reporter is silent — abandoned just now or before, or
            // read back by a restart and heard from once since — is settled as a restart
            // settles it: it holds no running slot, and the bound may forget it
            for record in inner.records.values_mut() {
                let quiet = record
                    .reported
                    .as_ref()
                    .is_some_and(|r| r.heard.elapsed() > silence);
                if quiet && record.snapshot.state == ExecutionState::UnknownOutcome {
                    record.recovered = true;
                }
            }
            abandoned
        };
        for (event, deliveries) in published {
            traced(&event, deliveries);
        }
        abandoned
    }

    /// Is this an execution another process runs and reports here?
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, EventPayload, ExecutionId, ExecutionState};
    /// use majordomus_cli::execution::{ExecutionStore, Limits, RepositoryRef, Seed};
    /// let store = ExecutionStore::new(Limits::default());
    /// let seed = || Seed {
    ///     capability: "executions.demonstrate",
    ///     title: "Demonstrate an execution",
    ///     input: serde_json::json!({ "steps": 1 }),
    ///     cancellable: true,
    ///     actor: Actor::reported(4242),
    ///     repository: RepositoryRef { name: "r".into(), id: "id".into(), branch: None },
    /// };
    /// let reported = ExecutionId::fresh();
    /// store.adopt(reported.clone(), seed(), 4242).unwrap();
    /// assert!(store.is_reported(&reported));
    /// assert!(!store.is_reported(&ExecutionId::fresh()), "nothing is held under that id");
    /// ```
    pub fn is_reported(&self, id: &ExecutionId) -> bool {
        self.lock()
            .records
            .get(id)
            .is_some_and(|r| r.reported.is_some())
    }

    /// A new record, queued, and the `created` event to publish for it once it is held and
    /// the lock is let go. Built outside the lock: nothing in it reads the store.
    fn record(
        &self,
        id: &ExecutionId,
        seed: Seed<'_>,
        reported: Option<Reported>,
        idempotency: Option<&Idempotency>,
    ) -> (Record, EventPayload) {
        let Seed {
            capability,
            title,
            input,
            cancellable,
            actor,
            repository,
        } = seed;
        let cancel = Arc::new(AtomicBool::new(false));
        let now = crate::peers::rfc3339(std::time::SystemTime::now());
        let snapshot = Execution {
            id: id.clone(),
            capability: capability.to_string(),
            title: title.to_string(),
            state: ExecutionState::Queued,
            created_at: now,
            started_at: None,
            finished_at: None,
            duration_ms: None,
            input: input.clone(),
            output: None,
            error: None,
            progress: None,
            steps: Vec::new(),
            diagnostics: Vec::new(),
            last_sequence: 0,
            event_count: 0,
            events_truncated: false,
            cancellable,
            actor,
            repository,
            correlation_id: id.to_string(),
            idempotency_key: idempotency.map(|i| i.key.to_string()),
            issue_claim: None,
        };
        let created = EventPayload::Created {
            capability: capability.to_string(),
            title: title.to_string(),
            input,
        };
        let record = Record {
            snapshot,
            events: VecDeque::new(),
            first_retained: 1,
            cancel,
            cancel_requested: false,
            started: None,
            reported,
            digest: idempotency.map(|i| i.digest.clone()),
            key: idempotency.map(|i| i.key.clone()),
            recovered: false,
            restored: false,
            journaled: 0,
            accepted: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)),
            keeps_digest: false,
            synced: None,
            journal_failed: false,
        };
        (record, created)
    }

    /// Hold a record and evict what the bound asks. Its `created` event is not published
    /// here: the caller does that once the lock is let go.
    fn hold(&self, inner: &mut Inner, id: ExecutionId, mut record: Record) {
        if self.journal_write(|j| j.accept(record.head())).is_none() {
            record.synced = Some(Instant::now());
        }
        inner.records.insert(id.clone(), record);
        inner.order.push_back(id);
        self.evict(inner);
    }

    /// Forget the oldest finished executions until the bound holds, with their journal files.
    /// A running execution is never forgotten, however old: the bound protects memory, and
    /// dropping the record of work that is still happening would protect nothing and lose the
    /// only handle on it. One read back from the journal is settled and may go.
    fn evict(&self, inner: &mut Inner) {
        while inner.records.len() > self.limits.max_executions {
            let Some(position) = inner.order.iter().position(|id| {
                inner
                    .records
                    .get(id)
                    .is_some_and(|r| r.snapshot.state.is_final() || r.recovered)
            }) else {
                break;
            };
            // the position is of an id the records hold, so both removals find it
            let gone = inner
                .order
                .remove(position)
                .and_then(|id| inner.records.remove(&id));
            gone.iter().for_each(|record| {
                self.journal_write(|j| j.forget(&record.snapshot.id));
            });
            // the key goes with the execution it started: the store answers a repeated start
            // for as long as it holds the execution, and no longer. A held key always names
            // the execution holding it, because a start under a held key starts nothing.
            if let Some(scope) = gone.as_ref().and_then(scope_of) {
                inner.keys.remove(&scope);
            }
        }
    }

    /// Apply an event to an execution: move its state, update its snapshot, retain it, and
    /// hand it to every subscriber that wants it.
    ///
    /// Returns the sequence the event was given, or `None` when there is no such execution
    /// or the payload asks for a transition the state machine does not allow — which is
    /// how a second `completed` after a `cancelled` is refused rather than believed.
    pub fn publish(&self, id: &ExecutionId, payload: EventPayload) -> Option<u64> {
        let (event, deliveries) = {
            let mut inner = self.lock();
            self.publish_locked(&mut inner, id, payload)?
        };
        traced(&event, deliveries);
        Some(event.sequence)
    }

    /// [`Self::publish`] under a lock the caller already holds, for a caller whose own
    /// decision has to be taken in the same instant as the transition it leads to.
    fn publish_locked(
        &self,
        inner: &mut Inner,
        id: &ExecutionId,
        payload: EventPayload,
    ) -> Option<(Arc<ExecutionEvent>, usize)> {
        let limits = self.limits;
        let record = inner.records.get_mut(id)?;
        if record.recovered {
            // read back from the journal: the process that ran it is gone, its outcome is
            // what the restart said, and nothing here may move it
            return None;
        }
        if let Some(next) = payload.implies_state() {
            let current = record.snapshot.state;
            if current == next {
                // saying the same thing twice is not a transition and not an error
            } else if !current.may_move_to(next) {
                tracing::debug!(
                    execution_id = %id,
                    from = current.as_str(),
                    to = next.as_str(),
                    "an execution event was refused: the state machine does not allow the move"
                );
                return None;
            }
        }
        let sequence = record.snapshot.last_sequence + 1;
        let event = Arc::new(ExecutionEvent::new(id.clone(), sequence, payload));
        apply(record, &event.payload, sequence, limits, &event.timestamp);
        record.events.push_back(Arc::clone(&event));
        while record.events.len() > limits.max_events {
            record.events.pop_front();
            record.first_retained += 1;
            record.snapshot.events_truncated = true;
        }
        let failed = self.journal_write(|j| journal_event(j, record, &event, limits));
        let deliveries = inner.fan_out(id, &event);
        // the first write that failed for this execution is said on it (I4885), once: the
        // saying is an event too, whose own write is not said again
        let first = failed.is_some()
            && inner
                .records
                .get_mut(id)
                .is_some_and(|r| !std::mem::replace(&mut r.journal_failed, true));
        if let (true, Some(why)) = (first, failed) {
            let said = EventPayload::Diagnostic(ExecutionDiagnostic {
                severity: crate::model::Severity::Warning,
                code: "journal_write_failed".into(),
                summary: format!(
                    "the journal could not keep event {} of this run ({why}); the run goes on, and a restart answers only for what was written",
                    event.sequence
                ),
                detail: None,
                suggestion: Some(
                    "see the server's log and the journal's write_failures in executions.list".into(),
                ),
            });
            // the record is there and not recovered (both were read under this lock above),
            // and a diagnostic implies no transition, so the diagnostic is always published
            self.publish_locked(inner, id, said)
                .into_iter()
                .for_each(|(e, d)| traced(&e, d));
        }
        Some((event, deliveries))
    }

    /// Replace the input of an execution that is still `queued`: what placement does to an
    /// execution held before it was placed (I4881), whose input then gains the worktree and
    /// the worker. `false`, with nothing changed, when there is no such execution or it has
    /// moved on. The key's digest stays the one it was created with, so a repeated request
    /// is still answered this execution.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, ActorKind, ExecutionId, ExecutionStore, Limits, RepositoryRef, Seed};
    /// let store = ExecutionStore::new(Limits::default());
    /// let id = ExecutionId::fresh();
    /// store.create_once(id.clone(), Seed {
    ///     capability: "c", title: "t", input: serde_json::json!({ "a": 1 }), cancellable: true,
    ///     actor: Actor::of(ActorKind::Internal),
    ///     repository: RepositoryRef { name: "r".into(), id: "r".into(), branch: None },
    /// }, None).unwrap();
    /// assert!(store.place_input(&id, serde_json::json!({ "a": 2 })));
    /// assert_eq!(store.get(&id).unwrap().input["a"], 2);
    /// assert!(!store.place_input(&ExecutionId::fresh(), serde_json::json!({})));
    /// ```
    pub fn place_input(&self, id: &ExecutionId, input: Value) -> bool {
        let mut inner = self.lock();
        match inner.records.get_mut(id) {
            Some(r) if r.snapshot.state == ExecutionState::Queued => {
                r.snapshot.input = input;
                let limits = self.limits;
                self.journal_write(|j| {
                    j.append_snapshot(r.head())?;
                    journal_counted(j, &mut *r, limits)
                });
                true
            }
            _ => false,
        }
    }

    /// The snapshot of one execution.
    pub fn get(&self, id: &ExecutionId) -> Option<Execution> {
        self.lock().records.get(id).map(|r| r.snapshot.clone())
    }

    /// The execution an idempotency key started for one capability of one repository, as it
    /// stands now, while this store holds it (I4003).
    ///
    /// The lookup [`Self::create_once`] makes under its lock, asked without creating
    /// anything: what a composition that must answer a repeated request before it does any
    /// work of its own — `devtask.implement` creates a worktree before it starts — asks
    /// first. It is the same index, so the two can never disagree about what a key started.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, ActorKind, ExecutionId, ExecutionStore};
    /// use majordomus_cli::execution::{Idempotency, IdempotencyKey, Limits, RepositoryRef, Seed};
    /// let store = ExecutionStore::new(Limits::default());
    /// let key = IdempotencyKey::parse("click-1").unwrap();
    /// let seed = Seed {
    ///     capability: "executions.demonstrate",
    ///     title: "Demonstrate an execution",
    ///     input: serde_json::json!({ "steps": 1 }),
    ///     cancellable: true,
    ///     actor: Actor::of(ActorKind::Internal),
    ///     repository: RepositoryRef { name: "r".into(), id: "repo".into(), branch: None },
    /// };
    /// let held = Idempotency { key: key.clone(), digest: "d".into() };
    /// assert!(store.keyed("repo", "executions.demonstrate", &key).is_none());
    /// let id = ExecutionId::fresh();
    /// store.create_once(id.clone(), seed, Some(held)).unwrap();
    /// assert_eq!(store.keyed("repo", "executions.demonstrate", &key).unwrap().id, id);
    /// // a key is scoped to its repository and its capability
    /// assert!(store.keyed("other", "executions.demonstrate", &key).is_none());
    /// assert!(store.keyed("repo", "health.report", &key).is_none());
    /// ```
    pub fn keyed(
        &self,
        repository: &str,
        capability: &str,
        key: &IdempotencyKey,
    ) -> Option<Execution> {
        let inner = self.lock();
        let scope: KeyScope = (repository.to_string(), capability.to_string(), key.clone());
        inner
            .keys
            .get(&scope)
            .and_then(|id| inner.records.get(id))
            .map(|r| r.snapshot.clone())
    }

    /// Every execution this process remembers, newest first, optionally narrowed.
    pub fn list(
        &self,
        state: Option<ExecutionState>,
        capability: Option<&str>,
        limit: usize,
    ) -> Vec<Execution> {
        let inner = self.lock();
        inner
            .order
            .iter()
            .rev()
            .filter_map(|id| inner.records.get(id))
            .map(|r| &r.snapshot)
            .filter(|s| state.is_none_or(|want| s.state == want))
            .filter(|s| capability.is_none_or(|want| s.capability == want))
            .take(limit)
            .cloned()
            .collect()
    }

    /// How many executions this store remembers.
    pub fn len(&self) -> usize {
        self.lock().records.len()
    }

    /// Does it remember none?
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many executions are in a state right now.
    pub fn count(&self, state: ExecutionState) -> usize {
        self.lock()
            .records
            .values()
            .filter(|r| r.snapshot.state == state)
            .count()
    }

    /// How many are not finished: authorising, queued, claimed, running, verifying,
    /// cancelling, or waiting for their outcome to be reconciled.
    pub fn active(&self) -> usize {
        self.lock()
            .records
            .values()
            .filter(|r| r.snapshot.state.is_active())
            .count()
    }

    /// How many executions keep this server busy: those not finished, less the ones read
    /// back from the journal, which nothing will move again. What the idle timer reads.
    ///
    /// ```
    /// use majordomus_cli::execution::{Actor, ActorKind, EventPayload, ExecutionId};
    /// use majordomus_cli::execution::{ExecutionStore, Limits, RepositoryRef};
    /// let root = tempfile::tempdir().unwrap();
    /// let start = |store: &ExecutionStore| {
    ///     let id = ExecutionId::fresh();
    ///     store.create(id.clone(), "demo.x", "Demo", serde_json::json!({}), true,
    ///         Actor::of(ActorKind::Internal),
    ///         RepositoryRef { name: "r".into(), id: "r".into(), branch: None });
    ///     store.publish(&id, EventPayload::Started);
    /// };
    /// let before = ExecutionStore::new(Limits::default());
    /// before.open_journal(root.path()).unwrap();
    /// start(&before);
    /// assert_eq!(before.working(), 1);
    /// drop(before);
    /// let after = ExecutionStore::new(Limits::default());
    /// after.open_journal(root.path()).unwrap();
    /// assert_eq!((after.active(), after.working()), (1, 0), "unknown, and nobody's work");
    /// start(&after);
    /// assert_eq!(after.working(), 1);
    /// ```
    pub fn working(&self) -> usize {
        self.lock()
            .records
            .values()
            .filter(|r| r.snapshot.state.is_active() && !r.recovered)
            .count()
    }

    /// A page of one execution's retained history, after a sequence.
    ///
    /// A cursor older than what memory holds is answered from the journal, when the journal
    /// keeps more of the execution than memory does (I4883): the page is the file's events
    /// after the cursor, densely, and the next page asked from its last sequence is answered
    /// by whichever holds it, so a replay reads one run with no gap and no event twice. What
    /// neither holds is the page's `dropped` range.
    pub fn events(&self, id: &ExecutionId, after: u64, limit: usize) -> Option<EventPage> {
        let (memory, first_retained, last) = {
            let inner = self.lock();
            let record = inner.records.get(id)?;
            let held: Vec<Arc<ExecutionEvent>> = record.events.iter().cloned().collect();
            let last = record.snapshot.last_sequence;
            (
                page_of(held, after, limit, record.first_retained, last),
                record.first_retained,
                last,
            )
        };
        // read outside the lock: a file of a long run is not read while every publish waits
        let journaled = self
            .journal
            .get()
            .filter(|_| after + 1 < first_retained)
            .and_then(|j| j.read(id).ok().flatten())
            .map(|r| r.events)
            .filter(|held| held.first().is_some_and(|e| e.sequence < first_retained));
        Some(match journaled {
            Some(held) => {
                let first = held[0].sequence;
                let held = held.into_iter().map(Arc::new).collect();
                page_of(held, after, limit, first, last)
            }
            None => memory,
        })
    }

    /// The cancellation token of an execution, for the worker that runs it.
    pub fn token(&self, id: &ExecutionId) -> Option<Arc<AtomicBool>> {
        self.lock().records.get(id).map(|r| Arc::clone(&r.cancel))
    }

    /// Ask an execution to stop. Publishes `execution.cancelling` and sets the token; the
    /// handler decides when it stops, and a handler that never looks at its token will
    /// finish normally, which the final state will say.
    ///
    /// Both happen under one hold of the lock. A worker reads the token without the lock,
    /// but a handler that stops publishes `execution.cancelled`, which needs the lock that
    /// `cancelling` is recorded under, so a handler that sees the token cannot publish
    /// until `cancelling` is recorded, whichever of the two is done first inside. Recording
    /// the state before the token is extra ordering on top of that: on its own it would
    /// hold even were the token set after the lock is let go. What neither may be is the
    /// token set in one hold and `cancelling` published in the next: a handler looking in
    /// between publishes `cancelled` from `running` — a move the state machine refuses —
    /// and the `cancelling` that follows is the last thing the execution ever says.
    pub fn request_cancel(&self, id: &ExecutionId, by: &str) -> CancelOutcome {
        let published = {
            let mut inner = self.lock();
            let Some(record) = inner.records.get_mut(id) else {
                return CancelOutcome::Unknown;
            };
            let state = record.snapshot.state;
            if state.is_final() {
                return CancelOutcome::AlreadyFinished(state);
            }
            if state == ExecutionState::UnknownOutcome {
                // a reporter heard from since a restart said its outcome unknown still runs
                // it, and is told at its next report, as a queued one there is; for any other
                // (an outcome its own reporter said unknown included), a stop changes nothing
                if !record.restored || record.reported.is_none() || record.recovered {
                    return CancelOutcome::OutcomeUnknown;
                }
                if record.cancel_requested {
                    return CancelOutcome::AlreadyRequested;
                }
                record.cancel_requested = true;
                return CancelOutcome::Requested;
            }
            if record.cancel_requested {
                return CancelOutcome::AlreadyRequested;
            }
            record.cancel_requested = true;
            // a reported execution is stopped by the process that runs it, which the next
            // report tells; a queued one there is still that process's to finish, so nothing
            // is said here that its own report would then contradict
            if record.reported.is_some() && state == ExecutionState::Queued {
                return CancelOutcome::Requested;
            }
            let token = Arc::clone(&record.cancel);
            // a queued execution, or one still being authorised, has no worker to notice the
            // token, so it is finished here
            let payload = if matches!(state, ExecutionState::Queued | ExecutionState::Authorizing) {
                EventPayload::Cancelled
            } else {
                EventPayload::Cancelling { by: by.to_string() }
            };
            let published = self.publish_locked(&mut inner, id, payload);
            token.store(true, Ordering::SeqCst);
            published
        };
        if let Some((event, deliveries)) = published {
            traced(&event, deliveries);
        }
        CancelOutcome::Requested
    }

    /// Listen. The receiver is dropped to unsubscribe; the store forgets a subscriber the
    /// first time a send finds it gone, so nothing has to be cleaned up by hand.
    pub fn subscribe(&self, filter: Filter) -> (u64, std::sync::mpsc::Receiver<Delivery>) {
        let (tx, rx) = std::sync::mpsc::sync_channel(self.limits.max_subscriber_queue);
        let id = self.next_subscriber.fetch_add(1, Ordering::Relaxed);
        self.lock().subscribers.push(Subscriber {
            id,
            filter,
            tx,
            dropped: 0,
        });
        (id, rx)
    }

    /// Change what a subscriber wants, without reconnecting.
    pub fn resubscribe(&self, subscriber: u64, filter: Filter) -> bool {
        let mut inner = self.lock();
        match inner.subscribers.iter_mut().find(|s| s.id == subscriber) {
            Some(s) => {
                s.filter = filter;
                true
            }
            None => false,
        }
    }

    /// Stop listening.
    pub fn unsubscribe(&self, subscriber: u64) {
        self.lock().subscribers.retain(|s| s.id != subscriber);
    }

    /// How many subscribers this store is feeding.
    pub fn subscribers(&self) -> usize {
        self.lock().subscribers.len()
    }
}

impl Inner {
    /// Hand one event to every subscriber that wants it, and forget the ones that are
    /// gone. Returns how many received it.
    fn fan_out(&mut self, id: &ExecutionId, event: &Arc<ExecutionEvent>) -> usize {
        let mut delivered = 0usize;
        let mut gone = Vec::new();
        for subscriber in self.subscribers.iter_mut() {
            if !subscriber.filter.wants(id) {
                continue;
            }
            if subscriber.dropped > 0 {
                // tell it once that it missed something, before anything else
                match subscriber.tx.try_send(Delivery::Lagged {
                    dropped: subscriber.dropped,
                }) {
                    Ok(()) => subscriber.dropped = 0,
                    Err(std::sync::mpsc::TrySendError::Full(_)) => {
                        subscriber.dropped += 1;
                        continue;
                    }
                    Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {
                        gone.push(subscriber.id);
                        continue;
                    }
                }
            }
            match subscriber.tx.try_send(Delivery::Event(Arc::clone(event))) {
                Ok(()) => delivered += 1,
                // a slow client never stalls an execution: the event is dropped for that
                // client alone and it is told to resynchronise
                Err(std::sync::mpsc::TrySendError::Full(_)) => subscriber.dropped += 1,
                Err(std::sync::mpsc::TrySendError::Disconnected(_)) => gone.push(subscriber.id),
            }
        }
        if !gone.is_empty() {
            self.subscribers.retain(|s| !gone.contains(&s.id));
        }
        delivered
    }
}

/// Say in this process's log that an event was published, once the lock is let go.
fn traced(event: &ExecutionEvent, deliveries: usize) {
    tracing::debug!(
        execution_id = %event.execution_id,
        sequence = event.sequence,
        event = event.type_name(),
        subscribers = deliveries,
        "execution event"
    );
}

/// One page of `held` after `after`: at most `limit` events, whether more follow, and the
/// range the bound dropped between the cursor and `first_kept`, the oldest sequence held.
fn page_of(
    held: Vec<Arc<ExecutionEvent>>,
    after: u64,
    limit: usize,
    first_kept: u64,
    last_sequence: u64,
) -> EventPage {
    let all: Vec<Arc<ExecutionEvent>> = held.into_iter().filter(|e| e.sequence > after).collect();
    // a page ends at a gap in what is held (lines a journal lost between two it kept): the
    // next page, asked from its last sequence, names the gap as dropped rather than running
    // over it
    let dense = all
        .windows(2)
        .position(|w| w[1].sequence != w[0].sequence + 1)
        .map_or(all.len(), |i| i + 1);
    let take = limit.min(dense);
    let more = all.len() > take;
    // the first sequence held after the cursor: the start of what is held, or the event after
    // a gap
    let next = all.first().map_or(first_kept, |e| e.sequence);
    let events: Vec<Arc<ExecutionEvent>> = all.into_iter().take(take).collect();
    // the client asked from a point that is no longer held
    let truncated = after + 1 < next;
    EventPage {
        last_sequence: events
            .last()
            .map(|e| e.sequence)
            .unwrap_or_else(|| after.max(last_sequence)),
        more,
        truncated,
        dropped: truncated.then(|| DroppedRange {
            from: after + 1,
            to: next - 1,
        }),
        events,
    }
}

/// Append one event to an execution's journal file, compact the file when it reaches the
/// bound, and write the snapshot once the execution has an outcome (or an unknown one), so
/// that a restart reads its times and output exactly as they were.
fn journal_event(
    journal: &ExecutionJournal,
    record: &mut Record,
    event: &ExecutionEvent,
    limits: Limits,
) -> std::io::Result<()> {
    // durable at a transition, and at least every SYNC_INTERVAL in between (I4885): a log
    // line alone waits for the next sync, which takes it with it
    let sync = event.payload.implies_state().is_some()
        || record.synced.is_none_or(|t| t.elapsed() >= SYNC_INTERVAL);
    journal.append_event(event, sync)?;
    if sync {
        record.synced = Some(Instant::now());
    }
    journal_counted(journal, record, limits)?;
    let state = record.snapshot.state;
    if state.is_final() || state == ExecutionState::UnknownOutcome {
        journal.append_snapshot(record.head())?;
        journal_counted(journal, record, limits)
    } else {
        Ok(())
    }
}

/// Count one more line appended to an execution's journal file — an event, a snapshot or the
/// reporter's sequence, every one of them a line the bound holds — and compact the file when
/// the count reaches the bound. A compaction that fails is counted as done: it is tried again
/// only once the bound has been written again, so a file that cannot be compacted costs one
/// read of it per bound rather than one per line.
fn journal_counted(
    journal: &ExecutionJournal,
    record: &mut Record,
    limits: Limits,
) -> std::io::Result<()> {
    record.journaled += 1;
    if record.journaled >= limits.journal_events() {
        record.journaled = 0;
        let kept = journal.compact(record.head(), limits.journal_keep())?;
        record.journaled = kept;
    }
    Ok(())
}

/// What a restart says about an execution it found unfinished in the journal (I4480).
///
/// The process that accepted it ended, by a stop or a kill, so whether its work happened is
/// not known: it moves to `unknown_outcome`, the one state that is left by a reconciliation
/// and never by running again. One still `queued` was held by that process, which may have
/// entered the handler without saying so, so it is said claimed first, as a silent reporter's
/// is ([`ExecutionStore::abandon_silent`]). One still `authorizing` was never let run: it
/// fails, and says that nothing ran.
fn recovery(state: ExecutionState, id: &ExecutionId) -> Vec<EventPayload> {
    let error = |message: String, suggestion: &str| ExecutionError {
        code: "unavailable".into(),
        message,
        suggestion: Some(suggestion.into()),
        correlation_id: id.to_string(),
    };
    let unknown = EventPayload::UnknownOutcome {
        error: error(
            format!(
                "the server process that accepted this execution ended while it was {}; whether its work happened is not known, and it is not run again",
                state.as_str()
            ),
            "read what the capability leaves behind (a worktree, a branch, a pull request) and start it again yourself if the work did not happen",
        ),
    };
    match state {
        ExecutionState::Authorizing => vec![EventPayload::Failed {
            error: error(
                "the server process that accepted this execution ended before deciding whether it may run; it never ran".into(),
                "start it again",
            ),
        }],
        ExecutionState::Queued => vec![
            EventPayload::Claimed {
                holder: "the server process that accepted it".into(),
            },
            unknown,
        ],
        _ => vec![unknown],
    }
}

/// Fold one event into a snapshot, at the time the event was stamped. The only place a
/// snapshot changes.
fn apply(record: &mut Record, payload: &EventPayload, sequence: u64, limits: Limits, at: &str) {
    let now = at.to_string();
    let s = &mut record.snapshot;
    s.last_sequence = sequence;
    s.event_count += 1;
    if let Some(next) = payload.implies_state() {
        s.state = next;
    }
    match payload {
        EventPayload::Started => {
            s.started_at = Some(now.clone());
            record.started = Some(Instant::now());
        }
        EventPayload::Progress(p) => {
            s.progress = Some(ProgressView {
                current: p.current,
                total: p.total,
                message: p.message.clone(),
            });
        }
        EventPayload::StepStarted { name, title } => {
            s.steps.push(StepView {
                name: name.clone(),
                title: title.clone(),
                state: StepState::Running,
                started_at: now.clone(),
                finished_at: None,
                detail: None,
            });
        }
        EventPayload::StepCompleted { name, ok, detail } => {
            let state = if *ok {
                StepState::Completed
            } else {
                StepState::Failed
            };
            match s.steps.iter_mut().rev().find(|s| &s.name == name) {
                Some(step) => {
                    step.state = state;
                    step.finished_at = Some(now.clone());
                    step.detail.clone_from(detail);
                }
                // a handler that reports a phase as decided without having announced it
                // first is reporting the truth; inventing a start it never had would not be
                None => s.steps.push(StepView {
                    name: name.clone(),
                    title: name.clone(),
                    state,
                    started_at: now.clone(),
                    finished_at: Some(now.clone()),
                    detail: detail.clone(),
                }),
            }
        }
        EventPayload::Diagnostic(d) => {
            // bounded like everything else: a handler that reports a finding per file of a
            // large repository must not grow the snapshot every list request answers
            if s.diagnostics.len() < limits.max_events.min(200) {
                s.diagnostics.push(d.clone());
            }
        }
        EventPayload::IssueClaim(claim) => {
            s.issue_claim = Some(claim.clone());
        }
        EventPayload::Completed { output } => {
            s.output = Some(output.clone());
            s.error = None;
        }
        EventPayload::Failed { error }
        | EventPayload::Refused { error, .. }
        | EventPayload::UnknownOutcome { error } => {
            s.error = Some(error.clone());
            s.output = None;
        }
        // A cancellation after a failure keeps the failure: the guard, not a nested `if`,
        // because the arm below it is the no-op the other case already falls to.
        EventPayload::Cancelled if s.error.is_none() => {
            s.error = Some(ExecutionError {
                code: "cancelled".into(),
                message: "the execution was cancelled".into(),
                suggestion: None,
                correlation_id: s.correlation_id.clone(),
            });
        }
        _ => {}
    }
    if s.state.is_final() && s.finished_at.is_none() {
        s.finished_at = Some(now);
        s.duration_ms = record.started.map(|t| t.elapsed().as_millis() as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::model::{ActorKind, LogStream};

    fn store() -> ExecutionStore {
        ExecutionStore::new(Limits::default())
    }

    fn repository() -> RepositoryRef {
        RepositoryRef {
            name: "r".into(),
            id: "id".into(),
            branch: None,
        }
    }

    fn start(store: &ExecutionStore) -> ExecutionId {
        let id = ExecutionId::fresh();
        store.create(
            id.clone(),
            "demo.x",
            "Demo",
            serde_json::json!({}),
            true,
            Actor::of(ActorKind::Internal),
            repository(),
        );
        id
    }

    #[test]
    fn a_snapshot_and_the_stream_agree_at_every_step() {
        let store = store();
        let (_, rx) = store.subscribe(Filter::All);
        let id = start(&store);
        store.publish(&id, EventPayload::Started);
        store.publish(
            &id,
            EventPayload::Progress(ProgressView {
                current: 1,
                total: Some(2),
                message: Some("half".into()),
            }),
        );
        store.publish(
            &id,
            EventPayload::Completed {
                output: serde_json::json!({ "ok": true }),
            },
        );
        let snapshot = store.get(&id).expect("a snapshot");
        assert_eq!(snapshot.state, ExecutionState::Succeeded);
        assert_eq!(snapshot.output, Some(serde_json::json!({ "ok": true })));
        assert_eq!(snapshot.percent(), Some(50));
        assert!(snapshot.finished_at.is_some());
        assert_eq!(snapshot.last_sequence, 4);
        assert_eq!(snapshot.event_count, 4);

        let seen: Vec<Arc<ExecutionEvent>> = rx
            .try_iter()
            .map(|d| match d {
                Delivery::Event(e) => e,
                Delivery::Lagged { .. } => panic!("a reader that kept up was told it lagged"),
            })
            .collect();
        assert_eq!(seen.len(), 4);
        assert_eq!(
            seen.iter().map(|e| e.sequence).collect::<Vec<_>>(),
            [1, 2, 3, 4],
            "sequences are dense and ordered"
        );
        assert_eq!(seen.last().unwrap().type_name(), "execution.completed");
    }

    #[test]
    fn a_refused_transition_changes_nothing() {
        let store = store();
        let id = start(&store);
        store.publish(&id, EventPayload::Started);
        store.publish(
            &id,
            EventPayload::Completed {
                output: Value::Null,
            },
        );
        let before = store.get(&id).unwrap();
        assert_eq!(
            store.publish(&id, EventPayload::Started),
            None,
            "a finished execution does not start again"
        );
        assert_eq!(
            store.publish(
                &id,
                EventPayload::Failed {
                    error: ExecutionError {
                        code: "internal".into(),
                        message: "no".into(),
                        suggestion: None,
                        correlation_id: id.to_string()
                    }
                }
            ),
            None
        );
        assert_eq!(store.get(&id).unwrap(), before);
        assert_eq!(
            store.publish(&ExecutionId::fresh(), EventPayload::Started),
            None
        );
    }

    #[test]
    fn history_replays_from_a_cursor_and_says_when_it_lost_the_start() {
        let limits = Limits {
            max_events: 4,
            ..Limits::default()
        };
        let store = ExecutionStore::new(limits);
        let id = start(&store);
        store.publish(&id, EventPayload::Started);
        for n in 0..6 {
            store.publish(
                &id,
                EventPayload::Log {
                    stream: LogStream::Handler,
                    message: format!("line {n}"),
                },
            );
        }
        let page = store.events(&id, 0, 100).expect("a page");
        assert_eq!(page.events.len(), 4, "the bound holds");
        assert!(page.truncated, "and says the start is gone");
        let snapshot = store.get(&id).unwrap();
        assert!(snapshot.events_truncated);
        assert_eq!(snapshot.event_count, 8, "counted, not retained");

        let last = page.last_sequence;
        let after = store.events(&id, last, 100).unwrap();
        assert!(after.events.is_empty());
        assert!(!after.more);
        assert_eq!(after.last_sequence, last);

        let paged = store.events(&id, 4, 2).unwrap();
        assert_eq!(paged.events.len(), 2);
        assert!(paged.more);
    }

    #[test]
    fn a_slow_subscriber_is_told_to_resynchronise_and_never_stalls_the_execution() {
        let store = ExecutionStore::new(Limits {
            max_subscriber_queue: 2,
            ..Limits::default()
        });
        let (_, rx) = store.subscribe(Filter::All);
        let id = start(&store); // fills the queue: created is 1 of 2
        for n in 0..20 {
            store.publish(
                &id,
                EventPayload::Log {
                    stream: LogStream::Handler,
                    message: n.to_string(),
                },
            );
        }
        // the execution kept going regardless of the reader
        assert_eq!(store.get(&id).unwrap().event_count, 21);
        let deliveries: Vec<Delivery> = rx.try_iter().collect();
        assert!(deliveries.len() <= 3, "the queue stayed bounded");
        // drain and then publish once more: the reader is told what it missed
        store.publish(&id, EventPayload::Started);
        let mut told = false;
        for d in rx.try_iter() {
            if let Delivery::Lagged { dropped } = d {
                assert!(dropped > 0);
                told = true;
            }
        }
        assert!(told, "a lagging subscriber is told, not silently starved");
    }

    #[test]
    fn a_dropped_receiver_is_forgotten_on_the_next_event() {
        let store = store();
        let (_, rx) = store.subscribe(Filter::All);
        assert_eq!(store.subscribers(), 1);
        drop(rx);
        let id = start(&store);
        store.publish(&id, EventPayload::Started);
        assert_eq!(store.subscribers(), 0);
    }

    #[test]
    fn a_filter_narrows_and_can_be_changed_without_reconnecting() {
        let store = store();
        let a = start(&store);
        let (sub, rx) = store.subscribe(Filter::Only(vec![a.clone()]));
        let b = start(&store);
        store.publish(&b, EventPayload::Started);
        assert!(rx.try_iter().next().is_none(), "b was not wanted");
        assert!(store.resubscribe(sub, Filter::Only(vec![b.clone()])));
        store.publish(
            &b,
            EventPayload::Progress(ProgressView {
                current: 1,
                total: None,
                message: None,
            }),
        );
        assert!(matches!(rx.try_recv(), Ok(Delivery::Event(_))));
        store.unsubscribe(sub);
        assert_eq!(store.subscribers(), 0);
        assert!(!store.resubscribe(sub, Filter::All));
    }

    #[test]
    fn cancelling_a_queued_execution_finishes_it_and_cancelling_twice_says_so() {
        let store = store();
        let id = start(&store);
        assert_eq!(store.request_cancel(&id, "test"), CancelOutcome::Requested);
        assert_eq!(store.get(&id).unwrap().state, ExecutionState::Cancelled);
        assert_eq!(
            store.request_cancel(&id, "test"),
            CancelOutcome::AlreadyFinished(ExecutionState::Cancelled)
        );
        assert_eq!(
            store.request_cancel(&ExecutionId::fresh(), "test"),
            CancelOutcome::Unknown
        );

        let running = start(&store);
        store.publish(&running, EventPayload::Started);
        assert_eq!(
            store.request_cancel(&running, "test"),
            CancelOutcome::Requested
        );
        assert!(store.token(&running).unwrap().load(Ordering::SeqCst));
        assert_eq!(
            store.get(&running).unwrap().state,
            ExecutionState::Cancelling
        );
        assert_eq!(
            store.request_cancel(&running, "test"),
            CancelOutcome::AlreadyRequested
        );
        store.publish(&running, EventPayload::Cancelled);
        let snapshot = store.get(&running).unwrap();
        assert_eq!(snapshot.state, ExecutionState::Cancelled);
        assert_eq!(
            snapshot.error.map(|e| e.code),
            Some("cancelled".to_string())
        );
    }

    #[test]
    fn a_handler_that_stops_the_instant_it_sees_the_token_still_ends_cancelled() {
        // A worker reads the token without the lock and publishes `cancelled` the moment it
        // sees it. Were the token visible, with the lock let go, before `cancelling` is
        // recorded, that `cancelled` would arrive from `running`, which the state machine
        // refuses, and the `cancelling` that landed after it would be the execution's last
        // word — the engine's test once waited its whole ten seconds on exactly that. A
        // worker spinning on the token makes the loaded runner's rare interleaving the
        // common one.
        for round in 0..300 {
            let store = Arc::new(store());
            let id = start(&store);
            store.publish(&id, EventPayload::Started);
            let token = store.token(&id).unwrap();
            let ready = Arc::new(AtomicBool::new(false));
            let worker = {
                let (store, id, ready) = (Arc::clone(&store), id.clone(), Arc::clone(&ready));
                std::thread::spawn(move || {
                    ready.store(true, Ordering::SeqCst);
                    // bounded, so that a cancel that never sets the token fails rather than hangs
                    let deadline = Instant::now() + std::time::Duration::from_secs(10);
                    while !token.load(Ordering::SeqCst) {
                        if Instant::now() >= deadline {
                            return None;
                        }
                        std::hint::spin_loop();
                    }
                    store.publish(&id, EventPayload::Cancelled)
                })
            };
            while !ready.load(Ordering::SeqCst) {
                std::hint::spin_loop();
            }
            assert_eq!(store.request_cancel(&id, "test"), CancelOutcome::Requested);
            let published = worker.join().unwrap();
            let state = store.get(&id).unwrap().state;
            assert!(
                published.is_some() && state == ExecutionState::Cancelled,
                "round {round}: the handler stopped and the execution says {state:?}"
            );
        }

        // the other side of the same lock: once a queued execution is cancelled, a worker
        // that picked it up in that instant is refused its start, and so runs nothing
        let store = store();
        let id = start(&store);
        assert_eq!(store.request_cancel(&id, "test"), CancelOutcome::Requested);
        assert_eq!(store.publish(&id, EventPayload::Started), None);
        assert_eq!(store.get(&id).unwrap().state, ExecutionState::Cancelled);
    }

    #[test]
    fn the_oldest_finished_execution_is_forgotten_and_a_running_one_never_is() {
        let store = ExecutionStore::new(Limits {
            max_executions: 2,
            ..Limits::default()
        });
        let running = start(&store);
        store.publish(&running, EventPayload::Started);
        let mut finished = Vec::new();
        for _ in 0..4 {
            let id = start(&store);
            store.publish(&id, EventPayload::Started);
            store.publish(
                &id,
                EventPayload::Completed {
                    output: Value::Null,
                },
            );
            finished.push(id);
        }
        assert!(
            store.get(&running).is_some(),
            "work in flight is not evicted"
        );
        assert!(
            store.get(finished.last().unwrap()).is_some(),
            "the newest is kept"
        );
        assert!(
            store.get(&finished[0]).is_none(),
            "the oldest finished is gone"
        );
        assert_eq!(store.active(), 1);
        assert_eq!(
            store.count(ExecutionState::Succeeded),
            store.list(Some(ExecutionState::Succeeded), None, 100).len()
        );
    }

    fn seed() -> Seed<'static> {
        Seed {
            capability: "demo.x",
            title: "Demo",
            input: serde_json::json!({}),
            cancellable: true,
            actor: Actor::reported(4242),
            repository: repository(),
        }
    }

    fn log(n: u32) -> EventPayload {
        EventPayload::Log {
            stream: LogStream::Handler,
            message: format!("line {n}"),
        }
    }

    #[test]
    fn a_reported_execution_is_applied_once_in_order_and_resumes_after_a_gap() {
        let store = store();
        let (_, rx) = store.subscribe(Filter::All);
        let id = ExecutionId::fresh();
        store.adopt(id.clone(), seed(), 4242).expect("adopted");
        assert!(store.is_reported(&id));
        // adopting again — every report carries the description — changes nothing
        store
            .adopt(id.clone(), seed(), 4242)
            .expect("adopted twice");
        assert_eq!(store.get(&id).unwrap().event_count, 1, "one created event");

        // the reporter's own sequence: 1 created, 2 queued, 3 started, 4 a log line
        let first = vec![
            (
                1,
                EventPayload::Created {
                    capability: "demo.x".into(),
                    title: "Demo".into(),
                    input: serde_json::json!({}),
                },
            ),
            (2, EventPayload::Queued { ahead: 0 }),
            (3, EventPayload::Started),
            (4, log(1)),
        ];
        let outcome = store
            .report(&id, first.clone())
            .expect("a reported execution");
        assert_eq!((outcome.applied, outcome.through), (3, 4));
        assert!(!outcome.cancel_requested);
        assert_eq!(store.get(&id).unwrap().state, ExecutionState::Running);

        // the same report again is harmless
        let again = store.report(&id, first).unwrap();
        assert_eq!((again.applied, again.through), (0, 4));

        // a report with a gap applies nothing past it and says where to resume
        let gapped = store.report(&id, vec![(6, log(3))]).unwrap();
        assert_eq!((gapped.applied, gapped.through), (0, 4));
        let resumed = store
            .report(
                &id,
                vec![
                    (5, log(2)),
                    (6, log(3)),
                    (
                        7,
                        EventPayload::Completed {
                            output: serde_json::json!({ "ok": true }),
                        },
                    ),
                ],
            )
            .unwrap();
        assert_eq!((resumed.applied, resumed.through), (3, 7));
        let snapshot = store.get(&id).unwrap();
        assert_eq!(snapshot.state, ExecutionState::Succeeded);
        assert_eq!(snapshot.output, Some(serde_json::json!({ "ok": true })));
        assert_eq!(snapshot.actor.pid, Some(4242));
        // the live channel saw it as it sees this process's own
        let types: Vec<&str> = rx
            .try_iter()
            .filter_map(|d| match d {
                Delivery::Event(e) => Some(e.type_name()),
                Delivery::Lagged { .. } => None,
            })
            .collect();
        assert_eq!(
            types,
            [
                "execution.created",
                "execution.queued",
                "execution.started",
                "execution.log",
                "execution.log",
                "execution.log",
                "execution.completed"
            ]
        );
    }

    /// A report about an id this store holds nothing under answers nothing, and a reporter
    /// that repeats its own `created` past the one the store published is not believed twice.
    #[test]
    fn a_report_about_nothing_held_answers_nothing_and_a_repeated_created_is_passed_over() {
        let store = store();
        assert_eq!(
            store.report(&ExecutionId::fresh(), vec![(2, EventPayload::Started)]),
            None
        );
        let id = ExecutionId::fresh();
        store.adopt(id.clone(), seed(), 4242).expect("adopted");
        let outcome = store
            .report(
                &id,
                vec![(
                    2,
                    EventPayload::Created {
                        capability: "demo.x".into(),
                        title: "Demo".into(),
                        input: serde_json::json!({}),
                    },
                )],
            )
            .expect("a reported execution");
        assert_eq!((outcome.applied, outcome.through), (0, 2));
        assert_eq!(store.get(&id).unwrap().event_count, 1, "one created event");
    }

    #[test]
    fn a_report_cannot_write_into_an_execution_this_process_runs() {
        let store = store();
        let own = start(&store);
        assert_eq!(
            store.adopt(own.clone(), seed(), 1),
            Err(AdoptError::Own(own.clone()))
        );
        assert!(!store.is_reported(&own));
        assert_eq!(
            store.report(&own, vec![(2, EventPayload::Started)]),
            None,
            "a report names a reported execution or nothing"
        );
        assert_eq!(store.get(&own).unwrap().state, ExecutionState::Queued);
    }

    #[test]
    fn a_stop_asked_here_is_handed_to_the_process_that_runs_it() {
        let store = store();
        let queued = ExecutionId::fresh();
        store.adopt(queued.clone(), seed(), 7).unwrap();
        store
            .report(&queued, vec![(2, EventPayload::Queued { ahead: 1 })])
            .unwrap();
        // queued there: nothing is said here that the reporter would then contradict
        assert_eq!(
            store.request_cancel(&queued, "client"),
            CancelOutcome::Requested
        );
        assert_eq!(store.get(&queued).unwrap().state, ExecutionState::Queued);
        let told = store.report(&queued, Vec::new()).unwrap();
        assert!(told.cancel_requested, "the reporter is told to stop it");
        store
            .report(&queued, vec![(3, EventPayload::Cancelled)])
            .unwrap();
        assert_eq!(store.get(&queued).unwrap().state, ExecutionState::Cancelled);

        let running = ExecutionId::fresh();
        store.adopt(running.clone(), seed(), 7).unwrap();
        store
            .report(
                &running,
                vec![
                    (2, EventPayload::Queued { ahead: 0 }),
                    (3, EventPayload::Started),
                ],
            )
            .unwrap();
        assert_eq!(
            store.request_cancel(&running, "client"),
            CancelOutcome::Requested
        );
        assert_eq!(
            store.get(&running).unwrap().state,
            ExecutionState::Cancelling
        );
        let before = store.get(&running).unwrap().event_count;
        // the reporter cancels its own and says so; the repeat is not a second event
        let outcome = store
            .report(
                &running,
                vec![
                    (
                        4,
                        EventPayload::Cancelling {
                            by: "server".into(),
                        },
                    ),
                    (5, EventPayload::Cancelled),
                ],
            )
            .unwrap();
        assert_eq!((outcome.applied, outcome.through), (1, 5));
        let snapshot = store.get(&running).unwrap();
        assert_eq!(snapshot.state, ExecutionState::Cancelled);
        assert_eq!(snapshot.event_count, before + 1);
    }

    #[test]
    fn a_reporter_that_goes_silent_ends_of_unknown_outcome_rather_than_running_for_ever() {
        let store = store();
        let id = ExecutionId::fresh();
        store.adopt(id.clone(), seed(), 99).unwrap();
        store
            .report(
                &id,
                vec![
                    (2, EventPayload::Queued { ahead: 0 }),
                    (3, EventPayload::Started),
                ],
            )
            .unwrap();
        let own = start(&store);
        store.publish(&own, EventPayload::Started);
        assert!(
            store.abandon_silent(REPORT_SILENCE).is_empty(),
            "heard just now"
        );
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(
            store.abandon_silent(Duration::from_millis(5)),
            vec![id.clone()]
        );
        let snapshot = store.get(&id).unwrap();
        assert_eq!(
            snapshot.state,
            ExecutionState::UnknownOutcome,
            "what it did is not known: never completed, and not claimed failed"
        );
        assert!(snapshot.output.is_none());
        let error = snapshot.error.expect("why the outcome is unknown");
        assert_eq!(error.code, "unavailable");
        assert!(error.message.contains("process 99"), "{}", error.message);
        assert_eq!(
            store.get(&own).unwrap().state,
            ExecutionState::Running,
            "this process's own execution is never abandoned"
        );
        assert!(store.abandon_silent(Duration::ZERO).is_empty(), "once");
        assert_eq!(
            store.request_cancel(&id, "client"),
            CancelOutcome::OutcomeUnknown,
            "a stop cannot change what did or did not happen"
        );
        // a reporter that comes back may not run it again, and its outcome reconciles it
        let again = store.report(&id, vec![(4, EventPayload::Started)]).unwrap();
        assert_eq!(
            again.applied, 0,
            "unknown_outcome never moves back to running"
        );
        assert_eq!(
            store.get(&id).unwrap().state,
            ExecutionState::UnknownOutcome
        );
        store.report(
            &id,
            vec![(
                5,
                EventPayload::Completed {
                    output: Value::Null,
                },
            )],
        );
        let reconciled = store.get(&id).unwrap();
        assert_eq!(reconciled.state, ExecutionState::Succeeded);
        assert!(
            reconciled.error.is_none(),
            "the outcome replaced the uncertainty"
        );
    }

    #[test]
    fn a_silent_reporter_of_a_queued_execution_held_it_and_its_outcome_is_unknown() {
        let store = store();
        let id = ExecutionId::fresh();
        store.adopt(id.clone(), seed(), 77).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(
            store.abandon_silent(Duration::from_millis(5)),
            vec![id.clone()]
        );
        let page = store.events(&id, 0, 10).unwrap();
        let names: Vec<_> = page.events.iter().map(|e| e.type_name()).collect();
        assert_eq!(
            names,
            [
                "execution.created",
                "execution.claimed",
                "execution.unknown_outcome"
            ]
        );
        assert_eq!(
            store.get(&id).unwrap().state,
            ExecutionState::UnknownOutcome
        );
    }

    #[test]
    fn the_new_states_are_entered_and_left_only_along_the_table() {
        let store = store();
        // claimed, entered, verified
        let id = start(&store);
        let claimed = EventPayload::Claimed {
            holder: "worker-1".into(),
        };
        assert!(store.publish(&id, claimed).is_some());
        assert_eq!(store.get(&id).unwrap().state, ExecutionState::Claimed);
        assert!(store.publish(&id, EventPayload::Started).is_some());
        assert!(store.publish(&id, EventPayload::Verifying).is_some());
        assert_eq!(store.get(&id).unwrap().state, ExecutionState::Verifying);
        assert!(
            store
                .publish(&id, EventPayload::Queued { ahead: 0 })
                .is_none(),
            "what ran is not requeued"
        );
        let done = EventPayload::Completed {
            output: serde_json::json!(1),
        };
        assert!(store.publish(&id, done).is_some());
        assert_eq!(store.get(&id).unwrap().state, ExecutionState::Succeeded);

        // refused when the worker authorises the ticket it claims; refused is final
        let id = start(&store);
        let claimed = EventPayload::Claimed {
            holder: "worker-2".into(),
        };
        store.publish(&id, claimed);
        let refusal = EventPayload::Refused {
            error: ExecutionError {
                code: "forbidden".into(),
                message: "not on this node".into(),
                suggestion: None,
                correlation_id: id.to_string(),
            },
            policy: None,
        };
        assert!(store.publish(&id, refusal).is_some());
        let refused = store.get(&id).unwrap();
        assert_eq!(refused.state, ExecutionState::Refused);
        assert!(refused.finished_at.is_some());
        assert!(store.publish(&id, EventPayload::Started).is_none());
        assert_eq!(
            store.request_cancel(&id, "client"),
            CancelOutcome::AlreadyFinished(ExecutionState::Refused)
        );

        // a run whose outcome is lost: never back to running, only reconciled
        let id = start(&store);
        store.publish(&id, EventPayload::Started);
        let lost = EventPayload::UnknownOutcome {
            error: ExecutionError {
                code: "unavailable".into(),
                message: "the worker stopped answering".into(),
                suggestion: None,
                correlation_id: id.to_string(),
            },
        };
        assert!(store.publish(&id, lost).is_some());
        let before = store.get(&id).unwrap();
        assert!(store.publish(&id, EventPayload::Started).is_none());
        assert!(store
            .publish(&id, EventPayload::Claimed { holder: "w".into() })
            .is_none());
        assert_eq!(
            store.get(&id).unwrap(),
            before,
            "a refused move changes nothing"
        );
        assert!(store.publish(&id, EventPayload::Verifying).is_some());
        assert_eq!(store.get(&id).unwrap().state, ExecutionState::Verifying);

        // an execution waiting for its authorisation is cancelled at once: nobody runs it
        let id = ExecutionId::fresh();
        store.create_authorizing(id.clone(), seed());
        assert_eq!(
            store.request_cancel(&id, "client"),
            CancelOutcome::Requested
        );
        assert_eq!(store.get(&id).unwrap().state, ExecutionState::Cancelled);
    }

    #[test]
    fn the_flows_of_the_engine_are_unchanged_by_the_new_states() {
        let store = store();
        let ok = start(&store);
        for p in [
            EventPayload::Queued { ahead: 0 },
            EventPayload::Started,
            EventPayload::Completed {
                output: Value::Null,
            },
        ] {
            assert!(store.publish(&ok, p).is_some());
        }
        assert_eq!(store.get(&ok).unwrap().state, ExecutionState::Succeeded);
        let bad = start(&store);
        store.publish(&bad, EventPayload::Started);
        store.publish(
            &bad,
            EventPayload::Failed {
                error: ExecutionError {
                    code: "internal".into(),
                    message: "m".into(),
                    suggestion: None,
                    correlation_id: bad.to_string(),
                },
            },
        );
        assert_eq!(store.get(&bad).unwrap().state, ExecutionState::Failed);
        let queued = start(&store);
        assert_eq!(store.request_cancel(&queued, "c"), CancelOutcome::Requested);
        assert_eq!(store.get(&queued).unwrap().state, ExecutionState::Cancelled);
        let running = start(&store);
        store.publish(&running, EventPayload::Started);
        assert_eq!(
            store.request_cancel(&running, "c"),
            CancelOutcome::Requested
        );
        assert_eq!(
            store.get(&running).unwrap().state,
            ExecutionState::Cancelling
        );
        assert!(store.publish(&running, EventPayload::Cancelled).is_some());
        assert_eq!(
            store.get(&running).unwrap().state,
            ExecutionState::Cancelled
        );
    }

    #[test]
    fn listing_is_newest_first_and_narrows_by_state_and_capability() {
        let store = store();
        let a = start(&store);
        let b = start(&store);
        store.publish(&b, EventPayload::Started);
        let all = store.list(None, None, 10);
        assert_eq!(all.first().map(|e| e.id.clone()), Some(b.clone()));
        assert_eq!(all.len(), 2);
        assert_eq!(store.list(Some(ExecutionState::Queued), None, 10)[0].id, a);
        assert_eq!(store.list(None, Some("demo.x"), 10).len(), 2);
        assert!(store.list(None, Some("nothing.here"), 10).is_empty());
        assert_eq!(store.list(None, None, 1).len(), 1);
    }

    fn keyed(key: &str, digest: &str) -> Option<Idempotency> {
        Some(Idempotency {
            key: IdempotencyKey::parse(key).unwrap(),
            digest: digest.into(),
        })
    }

    fn seed_in(repository_id: &str, capability: &'static str) -> Seed<'static> {
        Seed {
            capability,
            title: "Demo",
            input: serde_json::json!({}),
            cancellable: true,
            actor: Actor::of(ActorKind::Http),
            repository: RepositoryRef {
                name: "r".into(),
                id: repository_id.into(),
                branch: None,
            },
        }
    }

    #[test]
    fn two_starts_sent_at_once_with_one_key_record_one_execution() {
        // I4000: the double click. Every thread is released at the same instant and sends
        // the same key with the same input; exactly one may be told it created anything.
        let store = Arc::new(store());
        let threads = 16;
        let gate = Arc::new(std::sync::Barrier::new(threads));
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let store = Arc::clone(&store);
                let gate = Arc::clone(&gate);
                std::thread::spawn(move || {
                    let id = ExecutionId::fresh();
                    gate.wait();
                    match store.create_once(id.clone(), seed_in("id", "demo.x"), keyed("k", "d")) {
                        Ok(Admission::Created(_)) => (true, id),
                        Ok(Admission::Existing(e)) => (false, e.id),
                        Err(e) => panic!("the same input was refused: {e}"),
                    }
                })
            })
            .collect();
        let answers: Vec<(bool, ExecutionId)> =
            handles.into_iter().map(|h| h.join().unwrap()).collect();
        let created: Vec<_> = answers.iter().filter(|(c, _)| *c).collect();
        assert_eq!(
            created.len(),
            1,
            "one start created, the rest were answered it"
        );
        let first = &created[0].1;
        assert!(
            answers.iter().all(|(_, id)| id == first),
            "every answer names one id"
        );
        assert_eq!(store.len(), 1, "one execution is held");
        assert_eq!(
            store.get(first).unwrap().idempotency_key.as_deref(),
            Some("k"),
            "the key is carried on the record"
        );
    }

    #[test]
    fn a_key_sent_again_with_another_input_is_refused_and_names_what_it_started() {
        let store = store();
        let first = ExecutionId::fresh();
        store
            .create_once(first.clone(), seed_in("id", "demo.x"), keyed("k", "a"))
            .unwrap();
        let refused = store
            .create_once(
                ExecutionId::fresh(),
                seed_in("id", "demo.x"),
                keyed("k", "b"),
            )
            .unwrap_err();
        assert_eq!(refused.existing, first);
        assert_eq!(
            (refused.key.as_str(), refused.capability.as_str()),
            ("k", "demo.x")
        );
        assert!(refused.to_string().contains(first.as_str()), "{refused}");
        assert_eq!(store.len(), 1, "a refusal records nothing");
    }

    #[test]
    fn a_key_is_scoped_to_its_repository_and_capability_and_absent_keys_never_match() {
        let store = store();
        for (repository_id, capability) in [("id", "demo.x"), ("id", "demo.y"), ("other", "demo.x")]
        {
            assert!(matches!(
                store.create_once(
                    ExecutionId::fresh(),
                    seed_in(repository_id, capability),
                    keyed("k", "a")
                ),
                Ok(Admission::Created(_))
            ));
        }
        for _ in 0..2 {
            assert!(matches!(
                store.create_once(ExecutionId::fresh(), seed_in("id", "demo.x"), None),
                Ok(Admission::Created(_))
            ));
        }
        assert_eq!(
            store.len(),
            5,
            "three scopes of one key, and two starts without one"
        );
    }

    #[test]
    fn a_key_is_held_as_long_as_its_execution_and_freed_when_it_is_forgotten() {
        let store = ExecutionStore::new(Limits {
            max_executions: 1,
            ..Limits::default()
        });
        let first = ExecutionId::fresh();
        store
            .create_once(first.clone(), seed_in("id", "demo.x"), keyed("k", "a"))
            .unwrap();
        store.publish(&first, EventPayload::Started);
        store.publish(
            &first,
            EventPayload::Completed {
                output: Value::Null,
            },
        );
        // finished and still held: a repeated start is answered it, not run again
        match store
            .create_once(
                ExecutionId::fresh(),
                seed_in("id", "demo.x"),
                keyed("k", "a"),
            )
            .unwrap()
        {
            Admission::Existing(e) => {
                assert_eq!((e.id, e.state), (first.clone(), ExecutionState::Succeeded))
            }
            Admission::Created(_) => panic!("a finished execution's key started another"),
        }
        // another execution pushes the finished one out of the bound, and its key with it
        start(&store);
        assert!(store.get(&first).is_none());
        assert!(
            matches!(
                store.create_once(
                    ExecutionId::fresh(),
                    seed_in("id", "demo.x"),
                    keyed("k", "b")
                ),
                Ok(Admission::Created(_))
            ),
            "a forgotten execution's key is free, whatever input it is sent with now"
        );
    }

    #[test]
    fn a_key_is_looked_up_without_creating_and_forgotten_with_its_execution() {
        let store = ExecutionStore::new(Limits {
            max_executions: 1,
            ..Limits::default()
        });
        let key = IdempotencyKey::parse("k").unwrap();
        assert!(
            store.keyed("id", "demo.x", &key).is_none(),
            "nothing started yet"
        );
        let first = ExecutionId::fresh();
        store
            .create_once(first.clone(), seed_in("id", "demo.x"), keyed("k", "a"))
            .unwrap();
        assert_eq!(
            store.keyed("id", "demo.x", &key).map(|e| e.id),
            Some(first.clone())
        );
        assert_eq!(store.len(), 1, "a lookup creates nothing");
        assert!(
            store.keyed("other", "demo.x", &key).is_none(),
            "another repository"
        );
        assert!(
            store.keyed("id", "demo.y", &key).is_none(),
            "another capability"
        );
        store.publish(&first, EventPayload::Started);
        store.publish(
            &first,
            EventPayload::Completed {
                output: Value::Null,
            },
        );
        assert_eq!(
            store.keyed("id", "demo.x", &key).map(|e| e.state),
            Some(ExecutionState::Succeeded),
            "a finished execution is still answered, as it stands now"
        );
        // an execution without a key is never found under one
        store
            .create_once(ExecutionId::fresh(), seed_in("id", "demo.x"), None)
            .unwrap();
        assert!(
            store.keyed("id", "demo.x", &key).is_none(),
            "the keyed one was pushed out of the bound, and its key with it"
        );
    }

    // ------------------------------------------------------------ the journal (I4480)

    fn journaled(root: &Path, limits: Limits) -> ExecutionStore {
        let store = ExecutionStore::new(limits);
        store.open_journal(root).expect("the journal opens");
        store
    }

    fn file_of(root: &Path, id: &ExecutionId) -> std::path::PathBuf {
        root.join(JOURNAL_DIR).join(format!("{id}.jsonl"))
    }

    fn event_lines(root: &Path, id: &ExecutionId) -> usize {
        std::fs::read_to_string(file_of(root, id))
            .unwrap()
            .lines()
            .filter(|l| l.contains("\"event\""))
            .count()
    }

    #[test]
    fn a_restart_answers_every_execution_and_an_unfinished_one_is_of_unknown_outcome() {
        let root = tempfile::tempdir().unwrap();
        let before = journaled(root.path(), Limits::default());
        let done = start(&before);
        before.publish(&done, EventPayload::Started);
        before.publish(&done, log(1));
        before.publish(
            &done,
            EventPayload::Completed {
                output: serde_json::json!({ "ok": true }),
            },
        );
        let running = start(&before);
        before.publish(&running, EventPayload::Started);
        before.publish(&running, log(1));
        before.publish(&running, log(2));
        let queued = start(&before);
        let cancelling = start(&before);
        before.publish(&cancelling, EventPayload::Started);
        assert_eq!(
            before.request_cancel(&cancelling, "a test"),
            CancelOutcome::Requested
        );
        let authorizing = ExecutionId::fresh();
        before.create_authorizing(authorizing.clone(), seed());
        // a reported execution already of unknown outcome stays as it was said
        let silent = ExecutionId::fresh();
        before.adopt(silent.clone(), seed(), 4242).unwrap();
        before
            .report(&silent, vec![(2, EventPayload::Started)])
            .unwrap();
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(before.abandon_silent(Duration::ZERO), vec![silent.clone()]);
        // the cursor a client read before the restart, and what it had seen
        let seen = before.events(&running, 0, 100).unwrap();
        assert_eq!(seen.last_sequence, 4);
        let done_then = before.get(&done).unwrap();
        drop(before);

        let after = journaled(root.path(), Limits::default());
        let status = after.journal_status().unwrap();
        assert_eq!(status.path, JOURNAL_DIR);
        assert_eq!(status.recovered, 6);
        assert_eq!(status.unknown_outcome, 3, "running, queued and cancelling");
        assert_eq!(
            (
                status.damaged_lines,
                status.unreadable_files,
                status.write_failures
            ),
            (0, 0, 0)
        );
        assert_eq!(
            after.get(&done).unwrap(),
            done_then,
            "a finished one is unchanged"
        );
        for id in [&running, &queued, &cancelling] {
            let held = after.get(id).unwrap();
            assert_eq!(held.state, ExecutionState::UnknownOutcome, "{id}");
            let error = held.error.unwrap();
            assert_eq!(error.code, "unavailable");
            assert!(
                error.message.contains("ended while it was"),
                "{}",
                error.message
            );
        }
        let queued_events: Vec<&str> = after
            .events(&queued, 0, 100)
            .unwrap()
            .events
            .iter()
            .map(|e| e.type_name())
            .collect();
        assert_eq!(
            queued_events,
            [
                "execution.created",
                "execution.claimed",
                "execution.unknown_outcome"
            ]
        );
        let refused = after.get(&authorizing).unwrap();
        assert_eq!(refused.state, ExecutionState::Failed);
        assert!(refused.error.unwrap().message.contains("it never ran"));
        assert_eq!(
            after.get(&silent).unwrap().state,
            ExecutionState::UnknownOutcome
        );
        // the cursor keeps its meaning: what follows it, once, and nothing it had seen
        let rest = after.events(&running, seen.last_sequence, 100).unwrap();
        assert_eq!(
            rest.events.iter().map(|e| e.sequence).collect::<Vec<_>>(),
            [5],
            "only the unknown outcome the restart said"
        );
        assert!(!rest.truncated);
        // final here: nothing moves it, nothing stops it, nothing places it
        for payload in [
            EventPayload::Started,
            EventPayload::Completed {
                output: Value::Null,
            },
            log(9),
        ] {
            assert!(after.publish(&running, payload).is_none());
        }
        assert_eq!(
            after.request_cancel(&running, "a test"),
            CancelOutcome::OutcomeUnknown
        );
        assert!(!after.place_input(&queued, serde_json::json!({})));
        // it keeps nobody busy and holds no running slot
        assert_eq!(after.working(), 0);
        assert_eq!(after.active(), 4, "three unknown and the reported one");
        // and a third start reads the same
        drop(after);
        let third = journaled(root.path(), Limits::default());
        assert_eq!(
            third.journal_status().unwrap().unknown_outcome,
            0,
            "said once"
        );
        assert_eq!(third.get(&running).unwrap().last_sequence, 5);
    }

    #[test]
    fn a_key_read_back_refuses_a_repeated_start_rather_than_running_it_twice() {
        let root = tempfile::tempdir().unwrap();
        let before = journaled(root.path(), Limits::default());
        let first = ExecutionId::fresh();
        before
            .create_once(first.clone(), seed_in("id", "demo.x"), keyed("k", "a"))
            .unwrap();
        drop(before);
        let after = journaled(root.path(), Limits::default());
        let key = IdempotencyKey::parse("k").unwrap();
        assert_eq!(after.keyed("id", "demo.x", &key).unwrap().id, first);
        let refused = after
            .create_once(
                ExecutionId::fresh(),
                seed_in("id", "demo.x"),
                keyed("k", "a"),
            )
            .unwrap_err();
        assert_eq!(refused.existing, first);
        let text = std::fs::read_to_string(file_of(root.path(), &first)).unwrap();
        assert!(
            !text.contains("\"digest\""),
            "the digest never reaches the disk"
        );
    }

    #[test]
    fn the_journal_never_holds_more_than_the_bound() {
        let root = tempfile::tempdir().unwrap();
        let limits = Limits {
            max_events: 4,
            max_journal_events: 4,
            max_executions: 2,
            ..Limits::default()
        };
        let before = journaled(root.path(), limits);
        let mut ids = Vec::new();
        for _ in 0..3 {
            let id = start(&before);
            before.publish(&id, EventPayload::Started);
            for n in 0..10 {
                before.publish(&id, log(n));
                assert!(event_lines(root.path(), &id) <= 4, "past the bound");
            }
            before.publish(
                &id,
                EventPayload::Completed {
                    output: Value::Null,
                },
            );
            ids.push(id);
        }
        let files = std::fs::read_dir(root.path().join(JOURNAL_DIR))
            .unwrap()
            .count();
        assert_eq!(files, 2, "the oldest finished execution went with its file");
        assert!(!file_of(root.path(), &ids[0]).exists());
        drop(before);

        let after = journaled(root.path(), limits);
        assert_eq!(after.len(), 2);
        let page = after.events(&ids[2], 0, 100).unwrap();
        assert!(page.events.len() <= 4 && !page.events.is_empty());
        assert!(page.truncated, "the dropped start is said");
        let snapshot = after.get(&ids[2]).unwrap();
        assert_eq!(snapshot.state, ExecutionState::Succeeded);
        assert_eq!(snapshot.last_sequence, 13);
        assert!(snapshot.events_truncated);
        assert_eq!(
            page.events.last().unwrap().sequence,
            13,
            "the newest are kept"
        );
        drop(after);
        // read back by a server that keeps fewer in memory: memory holds its newest, and a
        // replay reads past it from the journal (I4883), the rest said
        let fewer = journaled(
            root.path(),
            Limits {
                max_events: 2,
                ..limits
            },
        );
        assert_eq!(fewer.get(&ids[2]).unwrap().last_sequence, 13);
        let page = fewer.events(&ids[2], 0, 100).unwrap();
        assert_eq!(
            page.events.iter().map(|e| e.sequence).collect::<Vec<_>>(),
            [11, 12, 13]
        );
        assert_eq!(page.dropped, Some(DroppedRange { from: 1, to: 10 }));
    }

    #[test]
    fn executions_read_back_past_the_bound_are_forgotten_oldest_first() {
        let root = tempfile::tempdir().unwrap();
        let before = journaled(root.path(), Limits::default());
        let old = start(&before);
        before.publish(&old, EventPayload::Started);
        let new = start(&before);
        before.publish(&new, EventPayload::Started);
        drop(before);
        let limits = Limits {
            max_executions: 1,
            ..Limits::default()
        };
        let after = journaled(root.path(), limits);
        assert!(after.get(&old).is_none(), "settled, and past the bound");
        assert_eq!(
            after.get(&new).unwrap().state,
            ExecutionState::UnknownOutcome
        );
        assert!(!file_of(root.path(), &old).exists());
        // and what was read back gives way to new work as a finished one would
        let fresh = start(&after);
        assert!(after.get(&new).is_none());
        assert_eq!(after.get(&fresh).unwrap().state, ExecutionState::Queued);
    }

    #[test]
    fn a_torn_last_line_is_counted_and_every_complete_execution_is_answered() {
        let root = tempfile::tempdir().unwrap();
        let before = journaled(root.path(), Limits::default());
        let id = start(&before);
        before.publish(&id, EventPayload::Started);
        before.publish(&id, log(1));
        let whole = start(&before);
        drop(before);
        let path = file_of(root.path(), &id);
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str("{\"journal\":1,\"event\":{\"sche");
        std::fs::write(&path, text).unwrap();

        let after = journaled(root.path(), Limits::default());
        let status = after.journal_status().unwrap();
        assert_eq!(status.damaged_lines, 1);
        assert_eq!(status.recovered, 2);
        let held = after.get(&id).unwrap();
        assert_eq!(held.state, ExecutionState::UnknownOutcome);
        assert_eq!(
            held.last_sequence, 4,
            "created, started, the line, then unknown"
        );
        assert_eq!(
            after.get(&whole).unwrap().state,
            ExecutionState::UnknownOutcome
        );
        drop(after);
        // written again whole: the next start finds nothing damaged
        let third = journaled(root.path(), Limits::default());
        assert_eq!(third.journal_status().unwrap().damaged_lines, 0);
        assert_eq!(third.get(&id).unwrap().last_sequence, 4);
    }

    #[test]
    fn a_journal_that_cannot_be_written_never_stops_an_execution() {
        let root = tempfile::tempdir().unwrap();
        let limits = Limits {
            max_events: 4,
            max_journal_events: 4,
            ..Limits::default()
        };
        let store = journaled(root.path(), limits);
        // a compaction that cannot write beside the file
        let id = start(&store);
        std::fs::create_dir(
            root.path()
                .join(JOURNAL_DIR)
                .join(format!("{id}.jsonl.partial")),
        )
        .unwrap();
        store.publish(&id, EventPayload::Started);
        // created, started and two lines: the fourth reaches the bound, and its compaction fails;
        // the failure is said on the run (I4885), and that event waits for the next bound like
        // any other line rather than failing a compaction of its own
        for n in 0..2 {
            store.publish(&id, log(n));
        }
        assert_eq!(store.journal_status().unwrap().write_failures, 1);
        let said: Vec<String> = store
            .get(&id)
            .unwrap()
            .diagnostics
            .iter()
            .map(|d| d.code.clone())
            .collect();
        assert_eq!(said, ["journal_write_failed"], "said once");
        // the directory gone from under it: every write fails, the work goes on
        std::fs::remove_dir_all(root.path().join(JOURNAL_DIR)).unwrap();
        let other = start(&store);
        store.publish(&other, EventPayload::Started);
        assert!(store.place_input(&start(&store), serde_json::json!({})));
        store.publish(
            &other,
            EventPayload::Completed {
                output: Value::Null,
            },
        );
        assert_eq!(store.get(&other).unwrap().state, ExecutionState::Succeeded);
        assert!(store.journal_status().unwrap().write_failures >= 5);
        // a store with no journal says so, and one that cannot open its journal says why
        assert!(ExecutionStore::new(limits).journal_status().is_none());
        let blocked = root.path().join("a-file");
        std::fs::write(&blocked, "x").unwrap();
        assert!(ExecutionStore::new(limits).open_journal(&blocked).is_err());
        // a journal whose directory opens and whose file of an execution cannot be read: the
        // file is set aside and counted, and every other one is still read back
        let unreadable = root.path().join("unreadable");
        let id = ExecutionId::fresh();
        std::fs::create_dir_all(unreadable.join(JOURNAL_DIR).join(format!("{id}.jsonl"))).unwrap();
        let status = ExecutionStore::new(limits)
            .open_journal(&unreadable)
            .unwrap();
        assert_eq!((status.recovered, status.unreadable_files), (0, 1));
        assert!(unreadable
            .join(JOURNAL_DIR)
            .join(format!("{id}.jsonl.damaged"))
            .is_dir());
    }

    #[test]
    fn a_held_input_and_a_placed_one_are_both_read_back() {
        let root = tempfile::tempdir().unwrap();
        let before = journaled(root.path(), Limits::default());
        let id = start(&before);
        assert!(before.place_input(&id, serde_json::json!({ "worktree": "w" })));
        drop(before);
        let after = journaled(root.path(), Limits::default());
        assert_eq!(after.get(&id).unwrap().input["worktree"], "w");
    }

    // ------------------------------------------------- replay past the memory bound (I4883)

    fn small(max_events: usize, max_journal_events: usize) -> Limits {
        Limits {
            max_events,
            max_journal_events,
            ..Limits::default()
        }
    }

    fn replay(store: &ExecutionStore, id: &ExecutionId, after: u64, limit: usize) -> Vec<u64> {
        let mut seen = Vec::new();
        let mut cursor = after;
        loop {
            let page = store.events(id, cursor, limit).unwrap();
            seen.extend(page.events.iter().map(|e| e.sequence));
            cursor = page.last_sequence;
            if !page.more {
                return seen;
            }
        }
    }

    #[test]
    fn a_cursor_older_than_memory_is_replayed_from_the_journal_with_no_gap_at_the_seam() {
        let root = tempfile::tempdir().unwrap();
        let store = journaled(root.path(), small(4, 40));
        let id = start(&store);
        store.publish(&id, EventPayload::Started);
        for n in 0..10 {
            store.publish(&id, log(n));
        }
        let memory_only = ExecutionStore::new(small(4, 40));
        assert!(memory_only.events(&ExecutionId::fresh(), 0, 5).is_none());
        // the first page is the journal's, the last the memory's, and they meet exactly
        let first = store.events(&id, 0, 5).unwrap();
        assert_eq!(first.events.first().unwrap().sequence, 1);
        assert!(!first.truncated && first.dropped.is_none() && first.more);
        assert_eq!(replay(&store, &id, 0, 5), (1..=12).collect::<Vec<_>>());
        assert_eq!(replay(&store, &id, 3, 2), (4..=12).collect::<Vec<_>>());
        // a cursor memory still holds is memory's
        let recent = store.events(&id, 10, 5).unwrap();
        assert_eq!(
            recent.events.iter().map(|e| e.sequence).collect::<Vec<_>>(),
            [11, 12]
        );
        assert_eq!(recent.dropped, None);
        // and a restart replays the journal's run before the unknown outcome
        drop(store);
        let after = journaled(root.path(), small(4, 40));
        let seen = replay(&after, &id, 0, 500);
        assert_eq!(seen, (1..=13).collect::<Vec<_>>());
        let last = after.events(&id, 12, 5).unwrap();
        assert_eq!(last.events[0].type_name(), "execution.unknown_outcome");
    }

    #[test]
    fn what_the_journal_dropped_is_named_by_its_sequences() {
        let root = tempfile::tempdir().unwrap();
        let store = journaled(root.path(), small(2, 8));
        let id = start(&store);
        store.publish(&id, EventPayload::Started);
        for n in 0..20 {
            store.publish(&id, log(n));
        }
        let page = store.events(&id, 0, 500).unwrap();
        let first = page.events.first().unwrap().sequence;
        assert!(first > 3, "the journal holds the newest only: {first}");
        assert!(page.truncated);
        assert_eq!(
            page.dropped,
            Some(DroppedRange {
                from: 1,
                to: first - 1
            })
        );
        assert_eq!(page.events.last().unwrap().sequence, 22);
        // from a cursor inside the dropped range, the rest of it
        let later = store.events(&id, 2, 500).unwrap();
        assert_eq!(
            later.dropped,
            Some(DroppedRange {
                from: 3,
                to: first - 1
            })
        );
        // memory alone names its own
        let alone = ExecutionStore::new(small(2, 8));
        let other = start(&alone);
        alone.publish(&other, EventPayload::Started);
        alone.publish(&other, log(1));
        assert_eq!(
            alone.events(&other, 0, 10).unwrap().dropped,
            Some(DroppedRange { from: 1, to: 1 })
        );
        // a file that cannot be read leaves memory's answer
        std::fs::remove_file(file_of(root.path(), &id)).unwrap();
        let fallback = store.events(&id, 0, 500).unwrap();
        assert_eq!(fallback.events.len(), 2);
    }

    #[test]
    fn one_long_run_keeps_its_own_bound_and_never_pushes_another_out() {
        let root = tempfile::tempdir().unwrap();
        let store = journaled(root.path(), small(2, 6));
        let short = start(&store);
        store.publish(&short, EventPayload::Started);
        store.publish(&short, log(0));
        let long = start(&store);
        store.publish(&long, EventPayload::Started);
        for n in 0..50 {
            store.publish(&long, log(n));
            assert!(event_lines(root.path(), &long) <= 6);
        }
        assert_eq!(
            replay(&store, &short, 0, 10),
            [1, 2, 3],
            "the short run is whole"
        );
        assert_eq!(event_lines(root.path(), &short), 3);
    }

    /// A write the journal could not make is said on the run it was for, once, with the
    /// sequence it could not keep (I4885); the run goes on.
    #[test]
    fn a_failed_journal_write_is_said_on_its_run_once() {
        let root = tempfile::tempdir().unwrap();
        let store = journaled(root.path(), Limits::default());
        let id = start(&store);
        std::fs::remove_file(file_of(root.path(), &id)).unwrap();
        store.publish(&id, EventPayload::Started);
        store.publish(&id, log(1));
        let run = store.get(&id).unwrap();
        assert_eq!(run.state, ExecutionState::Running, "the run goes on");
        let said: Vec<&ExecutionDiagnostic> = run
            .diagnostics
            .iter()
            .filter(|d| d.code == "journal_write_failed")
            .collect();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].summary.contains("event 2 of this run"),
            "{}",
            said[0].summary
        );
        assert!(store.journal_status().unwrap().write_failures >= 3);
    }

    /// A transition is on the disk when it is written; a burst of output lines between two
    /// syncs is not synced line by line, and the first line after SYNC_INTERVAL is (I4885).
    #[test]
    fn a_transition_is_synced_and_output_lines_wait_for_the_next_sync() {
        let root = tempfile::tempdir().unwrap();
        let store = journaled(root.path(), Limits::default());
        let syncs = || store.journal.get().unwrap().syncs();
        let id = start(&store);
        let accepted = syncs();
        assert!(accepted >= 2, "the file and the directory that names it");
        let began = Instant::now();
        store.publish(&id, EventPayload::Started);
        assert_eq!(syncs(), accepted + 1, "a transition");
        for n in 0..100 {
            store.publish(&id, log(n));
        }
        // a slow host spreads the burst over several intervals, and each of them earns one sync
        let intervals = began.elapsed().as_secs() / SYNC_INTERVAL.as_secs();
        let synced = syncs() - accepted;
        assert!(
            synced <= 1 + intervals,
            "a hundred lines are not a hundred syncs: {synced} in {intervals} interval(s)"
        );
        let burst = syncs();
        std::thread::sleep(SYNC_INTERVAL);
        store.publish(&id, log(100));
        assert_eq!(syncs(), burst + 1, "the first line after the interval");
        store.publish(
            &id,
            EventPayload::Completed {
                output: Value::Null,
            },
        );
        assert_eq!(
            syncs(),
            burst + 3,
            "the outcome, and the snapshot that keeps it"
        );
    }

    /// A worker an earlier server left running is stopped at the restart by the exact pid its
    /// file names, and that is said on its run before its unknown outcome; a finished run's
    /// leftover name is removed and nothing is asked of it (I4885).
    #[test]
    fn a_restart_stops_the_worker_its_predecessor_left_behind_and_says_so() {
        use std::os::unix::process::CommandExt;
        let root = tempfile::tempdir().unwrap();
        let before = journaled(root.path(), Limits::default());
        let id = start(&before);
        before.publish(&id, EventPayload::Started);
        let mut child = std::process::Command::new("sh")
            .args(["-c", "sleep 600 & wait"])
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id();
        // this test is its parent, and reaps it as init reaps a killed server's
        let reaper = std::thread::spawn(move || child.wait());
        crate::execution::WorkerRecord::of(pid, root.path())
            .write(&before.worker_file(&id).unwrap())
            .unwrap();
        let done = start(&before);
        before.publish(&done, EventPayload::Started);
        before.publish(
            &done,
            EventPayload::Completed {
                output: Value::Null,
            },
        );
        let stale = crate::execution::WorkerRecord {
            pid: u32::MAX,
            boot: None,
            started: None,
            worktree: "/gone".into(),
        };
        stale.write(&before.worker_file(&done).unwrap()).unwrap();
        drop(before);

        let after = journaled(root.path(), Limits::default());
        let status = reaper.join().unwrap().unwrap();
        assert!(!status.success(), "stopped: {status:?}");
        let run = after.get(&id).unwrap();
        assert_eq!(run.state, ExecutionState::UnknownOutcome);
        let said = run
            .diagnostics
            .iter()
            .find(|d| d.code == "worker_stopped")
            .unwrap_or_else(|| panic!("not said: {:?}", run.diagnostics));
        assert!(said.summary.contains(&pid.to_string()), "{}", said.summary);
        assert!(
            !after.worker_file(&id).unwrap().exists(),
            "settled, and forgotten"
        );
        assert!(!after.worker_file(&done).unwrap().exists());
        assert!(
            after.get(&done).unwrap().diagnostics.is_empty(),
            "nothing asked of it"
        );
        // the journal opened again by the same store asks nothing of what it holds
        after.open_journal(root.path()).unwrap();
        assert_eq!(
            after.get(&id).unwrap().state,
            ExecutionState::UnknownOutcome
        );
    }

    /// A key whose digest the journal kept is answered its execution after a restart rather
    /// than refused, and a different input under it is still refused (I4885).
    #[test]
    fn a_key_repeated_after_a_restart_is_answered_its_execution_when_its_digest_was_kept() {
        let root = tempfile::tempdir().unwrap();
        let before = journaled(root.path(), Limits::default());
        let first = ExecutionId::fresh();
        before
            .create_once(first.clone(), seed_in("id", "demo.x"), keyed("k", "a"))
            .unwrap();
        assert!(before.keep_digest(&first));
        let lines = std::fs::read_to_string(file_of(root.path(), &first)).unwrap();
        assert!(before.keep_digest(&first), "kept already");
        assert_eq!(
            std::fs::read_to_string(file_of(root.path(), &first)).unwrap(),
            lines,
            "nothing more is written"
        );
        assert!(!before.keep_digest(&ExecutionId::fresh()));
        let unkeyed = start(&before);
        assert!(!before.keep_digest(&unkeyed), "no key, no digest");
        drop(before);
        let after = journaled(root.path(), Limits::default());
        match after
            .create_once(
                ExecutionId::fresh(),
                seed_in("id", "demo.x"),
                keyed("k", "a"),
            )
            .unwrap()
        {
            Admission::Existing(e) => assert_eq!(e.id, first),
            Admission::Created(_) => panic!("a key read back started a second execution"),
        }
        let refused = after
            .create_once(
                ExecutionId::fresh(),
                seed_in("id", "demo.x"),
                keyed("k", "b"),
            )
            .unwrap_err();
        assert_eq!(refused.existing, first);
        assert!(std::fs::read_to_string(file_of(root.path(), &first))
            .unwrap()
            .contains("\"digest\":\"a\""));
    }

    /// A server that lost its lease writes its journal no more, tells every run it holds,
    /// names no worker in it, and counts nothing it did not write as a failure (I4885).
    #[test]
    fn a_journal_closed_by_a_lost_lease_is_written_no_more_and_says_so() {
        let root = tempfile::tempdir().unwrap();
        let store = journaled(root.path(), Limits::default());
        let open = start(&store);
        store.publish(&open, EventPayload::Started);
        let done = start(&store);
        store.publish(&done, EventPayload::Started);
        store.publish(
            &done,
            EventPayload::Completed {
                output: Value::Null,
            },
        );
        let lines = event_lines(root.path(), &open);
        store.close_journal("another server took the lease");
        store.close_journal("asked again");
        let status = store.journal_status().unwrap();
        assert_eq!(
            status.closed.as_deref(),
            Some("another server took the lease")
        );
        assert_eq!(
            store.get(&open).unwrap().diagnostics[0].code,
            "journal_closed"
        );
        assert!(
            store.get(&done).unwrap().diagnostics.is_empty(),
            "a finished run is not told"
        );
        store.publish(&open, log(1));
        assert_eq!(
            event_lines(root.path(), &open),
            lines,
            "nothing more is written"
        );
        assert!(store.worker_file(&open).is_none());
        let other = start(&store);
        assert!(!file_of(root.path(), &other).exists());
        assert_eq!(store.journal_status().unwrap().write_failures, 0);
        // a store with no journal names no worker either
        assert!(ExecutionStore::new(Limits::default())
            .worker_file(&open)
            .is_none());
    }

    /// An outcome that is not known leaves that state only by a reconciliation, which says
    /// what was found first; one read back from the journal stays settled afterwards (I4885).
    #[test]
    fn an_outcome_that_is_not_known_leaves_that_state_only_by_reconciliation() {
        let root = tempfile::tempdir().unwrap();
        let before = journaled(root.path(), Limits::default());
        let (lost, found_nothing) = (start(&before), start(&before));
        for id in [&lost, &found_nothing] {
            before.publish(id, EventPayload::Started);
        }
        drop(before);
        let after = journaled(root.path(), Limits::default());
        let finding = |summary: &str| ExecutionDiagnostic {
            severity: crate::model::Severity::Info,
            code: "reconciled".into(),
            summary: summary.into(),
            detail: None,
            suggestion: None,
        };
        let failed = EventPayload::Failed {
            error: ExecutionError {
                code: "not_delivered".into(),
                message: "nothing was pushed".into(),
                suggestion: None,
                correlation_id: lost.to_string(),
            },
        };
        assert_eq!(
            after
                .reconcile(&lost, vec![], Some(EventPayload::Cancelled))
                .unwrap_err(),
            ReconcileError::NotAnOutcome
        );
        let settled = after
            .reconcile(
                &lost,
                vec![finding("no branch"), finding("no push")],
                Some(failed),
            )
            .unwrap();
        assert_eq!(settled.state, ExecutionState::Failed);
        let said: Vec<&str> = settled
            .diagnostics
            .iter()
            .map(|d| d.summary.as_str())
            .collect();
        assert_eq!(said, ["no branch", "no push"]);
        assert_eq!(settled.error.unwrap().code, "not_delivered");
        assert!(after.publish(&lost, log(1)).is_none(), "settled still");
        assert_eq!(
            after.reconcile(&lost, vec![], None).unwrap_err(),
            ReconcileError::NotUnknown(ExecutionState::Failed)
        );
        // evidence that decides nothing is said, and the outcome stays unknown
        let unknown = after
            .reconcile(
                &found_nothing,
                vec![finding("origin could not be asked")],
                None,
            )
            .unwrap();
        assert_eq!(unknown.state, ExecutionState::UnknownOutcome);
        assert_eq!(unknown.diagnostics.len(), 1);
        assert_eq!(
            after
                .reconcile(&ExecutionId::fresh(), vec![], None)
                .unwrap_err(),
            ReconcileError::Unknown
        );
        assert!(ReconcileError::NotAnOutcome
            .to_string()
            .contains("completed or failed"));
        assert!(ReconcileError::Unknown
            .to_string()
            .contains("no such execution"));
        // and a restart reads the reconciled outcome back
        drop(after);
        let again = journaled(root.path(), Limits::default());
        assert_eq!(again.get(&lost).unwrap().state, ExecutionState::Failed);
    }

    // ------------------------------------------------- the review of the journal (I4883)

    /// A `majordomus run` reporter still running when its server is killed resumes its report
    /// on the server started next, from where the journal says that one had got to, and its
    /// outcome lands: refused as `own` and settled for ever, it never did, and a stop asked
    /// of it answered `outcome unknown`.
    #[test]
    fn a_reporter_that_runs_on_across_a_restart_lands_its_outcome() {
        let root = tempfile::tempdir().unwrap();
        let before = journaled(root.path(), Limits::default());
        let id = ExecutionId::fresh();
        before.adopt(id.clone(), seed(), 4242).unwrap();
        let ran = before
            .report(&id, vec![(2, EventPayload::Started), (3, log(1))])
            .unwrap();
        assert_eq!(ran.through, 3);
        let quiet = ExecutionId::fresh();
        before.adopt(quiet.clone(), seed(), 4242).unwrap();
        before
            .report(&quiet, vec![(2, EventPayload::Started)])
            .unwrap();
        drop(before); // the server is killed; both reporters run on

        let after = journaled(root.path(), Limits::default());
        assert_eq!(after.journal_status().unwrap().unknown_outcome, 2);
        assert_eq!(
            after.get(&id).unwrap().state,
            ExecutionState::UnknownOutcome
        );
        assert_eq!(
            after.request_cancel(&id, "a person"),
            CancelOutcome::OutcomeUnknown,
            "nobody has been heard from yet"
        );
        // the reporter's next report: its description, then what it has not had acknowledged
        after.adopt(id.clone(), seed(), 4242).unwrap();
        let back = after.report(&id, vec![(3, log(1)), (4, log(2))]).unwrap();
        assert_eq!(
            (back.applied, back.through),
            (1, 4),
            "resumed where the journal says"
        );
        assert!(!back.cancel_requested);
        // a stop asked now reaches it at its next report, as it would have before the restart
        assert_eq!(
            after.request_cancel(&id, "a person"),
            CancelOutcome::Requested
        );
        assert_eq!(
            after.request_cancel(&id, "a person"),
            CancelOutcome::AlreadyRequested
        );
        let told = after
            .report(&id, vec![(5, EventPayload::Cancelled)])
            .unwrap();
        assert!(told.cancel_requested);
        assert_eq!(told.applied, 1);
        assert_eq!(after.get(&id).unwrap().state, ExecutionState::Cancelled);
        // one heard from once and silent again is settled as the restart settled it
        after.adopt(quiet.clone(), seed(), 4242).unwrap();
        after.report(&quiet, Vec::new()).unwrap();
        assert_eq!(after.working(), 1, "heard from: running elsewhere");
        std::thread::sleep(Duration::from_millis(20));
        assert!(after.abandon_silent(Duration::from_millis(5)).is_empty());
        assert_eq!(after.working(), 0, "silent again: settled");
        assert_eq!(
            after.request_cancel(&quiet, "a person"),
            CancelOutcome::OutcomeUnknown
        );
        drop(after);
        // and the outcome is the journal's: the next server reads it as it ended
        let third = journaled(root.path(), Limits::default());
        assert_eq!(third.get(&id).unwrap().state, ExecutionState::Cancelled);
        assert_eq!(third.journal_status().unwrap().unknown_outcome, 0);
    }

    /// One line with bytes that are not UTF-8 failed the whole read, and every restart of the
    /// server with it; a gap dropped every event before it. Both are read back now, and the
    /// gap is named as the dropped range of the page after it.
    #[test]
    fn a_file_with_bytes_that_are_not_utf8_or_a_gap_is_read_back_and_the_gap_named() {
        let root = tempfile::tempdir().unwrap();
        let before = journaled(root.path(), Limits::default());
        let id = start(&before);
        before.publish(&id, EventPayload::Started);
        for n in 0..4 {
            before.publish(&id, log(n));
        }
        before.publish(
            &id,
            EventPayload::Completed {
                output: Value::Null,
            },
        );
        let whole = start(&before);
        drop(before);
        // events 3 and 4 lost, and a line torn in the middle of a character
        let path = file_of(root.path(), &id);
        let text = std::fs::read_to_string(&path).unwrap();
        let mut bytes: Vec<u8> = text
            .lines()
            .filter(|l| {
                let line: Value = serde_json::from_str(l).unwrap();
                !matches!(line["event"]["sequence"].as_u64(), Some(3 | 4))
            })
            .flat_map(|l| format!("{l}\n").into_bytes())
            .collect();
        bytes.extend_from_slice(b"{\"journal\":1,\"event\":\"\xe2\x82\n");
        std::fs::write(&path, bytes).unwrap();

        let after = journaled(root.path(), Limits::default());
        let status = after.journal_status().unwrap();
        assert_eq!(
            (
                status.recovered,
                status.damaged_lines,
                status.unreadable_files
            ),
            (2, 1, 0)
        );
        assert_eq!(after.get(&id).unwrap().state, ExecutionState::Succeeded);
        assert!(after.get(&whole).is_some());
        let sequences =
            |page: &EventPage| page.events.iter().map(|e| e.sequence).collect::<Vec<_>>();
        let first = after.events(&id, 0, 100).unwrap();
        assert_eq!(sequences(&first), [1, 2], "the events before the gap");
        assert!(first.more && !first.truncated && first.dropped.is_none());
        let second = after.events(&id, 2, 100).unwrap();
        assert_eq!(sequences(&second), [5, 6, 7]);
        assert_eq!(second.dropped, Some(DroppedRange { from: 3, to: 4 }));
        assert!(second.truncated && !second.more);
    }

    /// A compaction that cannot be done was tried again at every line after the bound: a
    /// full read of a growing file per append. It is tried once per bound now.
    #[test]
    fn a_compaction_that_fails_is_tried_again_once_per_bound_not_once_per_line() {
        let root = tempfile::tempdir().unwrap();
        let store = journaled(root.path(), small(4, 4));
        let id = start(&store);
        std::fs::create_dir(
            root.path()
                .join(JOURNAL_DIR)
                .join(format!("{id}.jsonl.partial")),
        )
        .unwrap();
        // created, then eleven lines and the one event that says the first failure (I4885): the
        // fourth, eighth and twelfth line reach the bound
        for n in 0..11 {
            store.publish(&id, log(n));
        }
        assert_eq!(store.journal_status().unwrap().write_failures, 3);
        assert_eq!(
            event_lines(root.path(), &id),
            13,
            "every line appended still, the failure said once among them"
        );
    }

    /// A store whose journal could not be read kept it all the same, and journaled every
    /// execution it would never report. It keeps it only once it has read it now.
    #[cfg(unix)]
    #[test]
    fn a_journal_that_cannot_be_read_is_not_kept_and_nothing_is_written_to_it() {
        use std::os::unix::fs::PermissionsExt;
        // SAFETY: geteuid(2) has no preconditions and cannot fail. A superuser reads any
        // directory, so for one the refusal below is not there to prove.
        let superuser = unsafe { libc::geteuid() } == 0;
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(JOURNAL_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        let store = store();
        let opened = store.open_journal(root.path());
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(superuser || opened.is_err());
        assert!(superuser || store.journal_status().is_none());
        let id = start(&store);
        assert!(
            superuser || !file_of(root.path(), &id).exists(),
            "nothing is journaled that would not be reported"
        );
        // a later open that reads it keeps it
        store.open_journal(root.path()).unwrap();
        let other = start(&store);
        assert!(file_of(root.path(), &other).exists());
    }

    /// A snapshot line counts against the bound as an event line does: a held run placed
    /// again and again grew its file without one.
    #[test]
    fn a_snapshot_line_counts_against_the_bound() {
        let root = tempfile::tempdir().unwrap();
        let store = journaled(root.path(), small(4, 4));
        let id = start(&store);
        for n in 0..20 {
            assert!(store.place_input(&id, serde_json::json!({ "n": n })));
            let lines = std::fs::read_to_string(file_of(root.path(), &id))
                .unwrap()
                .lines()
                .count();
            assert!(lines <= 5, "{lines} lines: the head and at most the bound");
        }
        drop(store);
        let after = journaled(root.path(), small(4, 4));
        assert_eq!(after.get(&id).unwrap().input["n"], 19);
    }

    /// A bound under four kept the whole bound at each compaction, so every line compacted
    /// the file again.
    #[test]
    fn a_small_journal_bound_still_leaves_room_after_a_compaction() {
        assert_eq!(small(2, 2).journal_keep(), 1);
        assert_eq!(small(3, 3).journal_keep(), 2);
        assert_eq!(small(1, 1).journal_keep(), 1, "one event is kept");
        assert_eq!(small(4, 8).journal_keep(), 6);
    }
}
