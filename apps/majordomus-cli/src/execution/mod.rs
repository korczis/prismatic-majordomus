//! Executions: watching a capability call that takes longer than a request should be held
//! open for.
//!
//! Nothing here is a second way to do anything. An execution runs a capability of the one
//! registry, through the one executor, and the only thing it adds is that the call has an
//! identity, a lifecycle, a stream of typed events and a cancellation flag — so that a
//! browser, an agent or a terminal can watch it happen instead of waiting for a response.
//!
//! ```text
//!   capability!  ──►  CapabilityRegistry  ──►  Context::execute  ──►  the handler
//!                            │                        ▲                    │
//!                            │                        │                    │ Progress
//!                            └──►  ExecutionEngine ───┘                    ▼
//!                                        │                          ExecutionEvent
//!                                        ▼                                 │
//!                                  ExecutionStore ◄─────────────────────────┘
//!                                        │
//!                     ┌──────────────────┼───────────────────┐
//!                     ▼                  ▼                   ▼
//!            executions.get      executions.events      the WebSocket
//!            (HTTP · MCP · CLI)  (HTTP · MCP · CLI)     (the Cockpit)
//! ```
//!
//! The layering is the point, and it runs one way. The domain produces events; the store
//! keeps and fans them out; a transport renders them. [`crate::http::events`] is an
//! adapter over this module and contains no execution logic, which is what makes an audit
//! trail, a notifier or a second protocol something that subscribes rather than something
//! that has to be threaded through the engine.
//!
//! One plane per checkout, not one per process. `majordomus run` executes in its own
//! process, and when a server already serves the checkout it reports the execution there
//! ([`ExecutionStore::adopt`], [`ExecutionStore::report`]), so the server's listing, the
//! Cockpit and the live channel show it with the pid that ran it; a server that stops
//! hearing from it fails it rather than showing it running for ever. With no server, the
//! run says on stderr that nothing else can see it. A run never starts a server.
//!
//! An execution started for an issue holds that issue's exclusive mesh claim while it runs
//! ([`claim`], I4004): taken when a worker picks it up, refused with the holder named when
//! another session holds the scope, given back at the final state. With no mesh it runs
//! unclaimed and says so.
//!
//! A server journals what it accepted (`durable`, I4480): every execution and every event
//! is appended under `.ai/local/state/executions/`, bounded by [`store::Limits`], and the
//! next server reads it back, answering an execution that had not finished as
//! `unknown_outcome` rather than as absent.
//!
//! What it is not: a job system. There is no durable queue, no retry and no schedule: an
//! execution read back from the journal is a record, and nothing runs it again. The store
//! says so — its limits are typed and its behaviour at each limit is defined.

pub mod claim;
pub mod confirmation;
pub(crate) mod durable;
pub mod engine;
pub mod event;
pub mod model;
pub mod placement;
pub mod redact;
pub mod sink;
pub mod store;

pub use durable::{JournalStatus, WorkerRecord, SYNC_INTERVAL};
pub use engine::{ExecutionEngine, StartOptions, SubmitError, Submitted};
pub use event::{EventPayload, ExecutionEvent, PROTOCOL_VERSION};
pub use model::{
    Actor, ActorKind, ClaimStanding, Execution, ExecutionDiagnostic, ExecutionError, ExecutionId,
    ExecutionState, IdempotencyKey, IssueClaim, LogStream, ProgressView, RepositoryRef, StepState,
    StepView, MAX_IDEMPOTENCY_KEY,
};
pub use redact::redact;
pub use sink::Progress;
pub use store::{
    Admission, AdoptError, CancelOutcome, Delivery, DroppedRange, EventPage, ExecutionStore,
    Filter, Idempotency, KeyConflict, Limits, ReconcileError, ReportOutcome, Seed,
    REPORT_HEARTBEAT, REPORT_SILENCE,
};
