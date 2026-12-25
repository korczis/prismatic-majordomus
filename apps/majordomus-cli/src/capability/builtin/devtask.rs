//! The `devtask` module: an issue and a milestone read as executable development scopes.
//!
//! # Why this is a module and not two more `plan.*` capabilities
//!
//! Every capability is composed into exactly one Rust module, and a module's id is the
//! namespace of everything in it, so `plan.task` would have to live inside
//! `builtin/plan.rs`. It does not belong there: `plan` is the projection of
//! [`crate::plan`], which is held to byte equality with `lib/project.awk` by
//! `test/cases/99_plan_capabilities.sh`, and a capability that joins the plan to git and to
//! the session records has no counterpart in the awk to be equal to. Keeping them apart
//! keeps that equality checkable.
//!
//! What it must not be is a second project model, and it is not:
//!
//! * the records are the canonical ones, read through the index like every other object;
//! * the status, wave, dependents, edges and findings are [`crate::plan`]'s, unchanged —
//!   `the_status_never_disagrees_with_the_plan` is the assertion;
//! * the branches and commits are `worktree::trace`'s, through the same [`Tracer`]
//!   `trace.issue` uses;
//! * the readiness vocabulary is a projection of the canonical statuses and refines three
//!   of them without replacing any — [`crate::devtask::readiness`] states which and why;
//! * the external projection stays `scripts/github-sync`'s. Nothing here writes, and
//!   nothing here restates its reconciliation vocabulary.
//!
//! [`Tracer`]: crate::worktree::trace::Tracer
//!
//! # Why the milestone graph does not touch git
//!
//! `devtask.milestone` is a pure function of the index, and deliberately: a graph whose
//! ordering depended on `git for-each-ref` would be a graph that differs between a full
//! clone and a shallow one, and this repository has already been bitten by a derivation
//! that was machine-dependent. `devtask.issue` consults git because a single issue's
//! branches are the question being asked; the graph does not, because they are not.
//!
//! # `devtask.implement` composes, and writes only through what it composes
//!
//! Taking an issue was a sequence a session ran by hand — is it ready, does it serve an
//! intent, is anybody on it, make the worktree, start — and two sessions could follow it at
//! once (I4003, Mission Control B4). `devtask.implement` is that sequence as one request, and
//! every step of it is a capability that already exists, called in-process through the
//! registry: readiness is `devtask.issue`'s verdict, the intent is `intents.preflight`'s, the
//! claim is the one `executions.start` takes for an issue (I4004) — asked first, so that an
//! overlap refuses before anything exists — the worktree is `worktree.create`'s (I4002), and
//! the run is `executions.start`'s, under an idempotency key (I4000). Nothing here writes a
//! file of its own, keeps a store or schedules anything.
//!
//! ```
//! use majordomus_cli::capability::builtin::devtask;
//! let ids: Vec<String> = devtask::module().capabilities.iter()
//!     .map(|e| e.capability.id.as_str().to_string()).collect();
//! assert_eq!(ids, ["devtask.issue", "devtask.milestone", "devtask.implement", devtask::RUN,
//!                  "devtask.start", "devtask.deliver"]);
//! // a double click is one implementation: the default key is the issue's
//! assert_eq!(devtask::default_key("I4003"), "implement-I4003");
//! ```
//!
//! ```text
//!   key, issue ── a repeated request, or the issue's active run ───► deduplicated (that run)
//!    │
//!   readiness ── not startable ────────────────────────────► refused not_ready
//!   preflight ── refused ──────────────────────────────────► refused invalid_intent
//!   claim ────── a live exclusive claim meets the scope ───► refused claim_conflict
//!   placement ── no candidate asked, or none has room ─────► queued (one execution, why)
//!   worker ───── the peer that asked, or this node's adapter
//!   worktree.create ── feature/<id>-<slug>
//!   executions.start (peer) or ExecutionEngine::place (the held run) ──► started
//!   devtask.run ── adapter: within its bounds ─► validation as evidence ─► push
//!   devtask.deliver (a separate execution) ── one draft pull request, nothing merged
//! ```
//!
//! The run, `devtask.run`, is handed to the worker that asked — the attached MCP peer whose
//! call this is — and lasts as long as that peer stays attached, within a deadline: work is
//! never pushed to a peer that did not ask for it. A request over plain HTTP or the command
//! line, which no worker asked, is held: one execution of the run is recorded `queued` under
//! the key, with a diagnostic saying why, and no worktree is made and no claim taken until
//! something places it (I4880). Placement (I4881) chooses the attached peer that asked or this
//! node's worker adapter (`MAJORDOMUS_WORKER_ADAPTER`) when either has room under the disk
//! floor, the builder limit and the memory gate (`execution::placement`); the same request
//! asked again places the held run when one has. So every request that passes the judgements
//! has one execution id to be answered, and the same key, or the issue, keeps answering it.
//!
//! # `devtask.start` is what a page asks: a preview, the server's confirmation, then the starts
//!
//! A page of `/ui` asks `devtask.start` for an issue, a milestone or an intent (I4880). The
//! first request answers a preview: the issues it would implement now (one issue; or the
//! first set of a milestone's waves that may run at once, `devtask.milestone`'s; or that, for
//! each milestone of an intent, with no two sharing a scope path), each under the key it
//! would start with, every issue it leaves with why, and a confirmation the server issued for
//! exactly those (`crate::execution::confirmation`). Only a request carrying that
//! confirmation starts, through `devtask.implement` for each issue, so the confirmation is the
//! server's and never a browser dialog's, and a double click is one execution per issue.
//! A start writes the repository: the router admits it only from loopback under the server's
//! own origin (ADR 0126).

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{
    BenchmarkPolicy, CachePolicy, CapabilityKind, CliExposure, Exposure, Stability, WaiverReason,
};
use crate::capability::module::ModuleDescriptor;
use crate::devtask::task::{DevTaskModel, RecordRef, SessionRef};
use crate::devtask::{DevTask, MilestoneGraph};
use crate::execution::IdempotencyKey;
use crate::index::Index;
use crate::intent::{IntentPreflight, IntentPreflightVerdict};
use crate::plan::{Plan, ISSUE, MILESTONE};
use crate::worktree::trace::{IssueTrace, Tracer};
use crate::worktree::WorktreeError;
use crate::{capability, module};

use super::executions::{ExecutionLinks, ExecutionView, StartedExecution};
use super::{get, mcp, post};

// ---------------------------------------------------------------- inputs

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// Which issue to read as a development task.
pub struct DevTaskInput {
    /// The issue id, as the canonical model spells it (`I0901`). An id the model does not
    /// declare is answered with `declared: false` and every canonical field `unknown`,
    /// never refused and never answered with empty strings that read as authored.
    pub issue: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Consult git for the branches and commits that realised it. Default: yes. Set it to
    /// false for a deterministic answer that depends on the records alone — which is what a
    /// generated document or a comparison across machines wants.
    pub git: Option<bool>,
}

impl BenchmarkCases for DevTaskInput {
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        // An issue of the repository the benchmark runs against, so the case measures the
        // derivation rather than the refusal. A hard-coded id would be a second declaration
        // of this repository's own plan.
        let issue = first(ctx.index, ISSUE).unwrap_or_else(|| "I0001".to_string());
        vec![
            NamedCase::new(
                "records-only",
                DevTaskInput {
                    issue: issue.clone(),
                    git: Some(false),
                },
            ),
            NamedCase::new(
                "with-git",
                DevTaskInput {
                    issue,
                    git: Some(true),
                },
            ),
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// Which milestone to read as a dependency graph.
pub struct DevMilestoneInput {
    /// The milestone id, as the canonical model spells it. An id the model does not declare
    /// is answered with an empty graph and every field `unknown`, not refused.
    pub milestone: String,
}

impl BenchmarkCases for DevMilestoneInput {
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        let milestone = first(ctx.index, MILESTONE).unwrap_or_else(|| "M000".to_string());
        vec![NamedCase::new(
            "first-milestone",
            DevMilestoneInput { milestone },
        )]
    }
}

// ---------------------------------------------------------------- what the index holds

/// The first object of a kind, in URI order. A benchmark case's input, and nothing else: a
/// capability never picks an object for a caller.
fn first(index: &Index, kind: &str) -> Option<String> {
    index
        .objects
        .iter()
        .find(|o| o.kind == kind)
        .map(|o| o.identity.clone())
}

/// One canonical record of a kind, by identity: its repository-relative path and its parsed
/// metadata. The index has already discovered, parsed and schema-validated it, so this is
/// the model itself rather than a second reading of the directory it lives in.
fn record<'a>(index: &'a Index, kind: &str, identity: &str) -> Option<(&'a str, &'a Value)> {
    index
        .objects
        .iter()
        .find(|o| o.kind == kind && o.identity == identity)
        .map(|o| (o.provenance.path.as_str(), &o.metadata))
}

/// Every issue id the canonical model declares, in id order. What the tracer needs in order
/// to read an issue out of a branch name.
fn issue_ids(index: &Index) -> Vec<String> {
    let mut ids: Vec<String> = index
        .objects
        .iter()
        .filter(|o| o.kind == ISSUE)
        .map(|o| o.identity.clone())
        .collect();
    crate::order::canonical(&mut ids);
    ids
}

/// The session records that reach this issue, each carrying how strongly.
///
/// Two relations, and they are deliberately not merged. A record's own `issues` key is what
/// `share/schemas/majordomus/session-record` calls "the issues it moved, by id — derived
/// from the ledger's own events for this episode; never authored": a canonical link. Its
/// branch name is a rule about a string — [`crate::worktree::state::issue_of`]'s, not
/// restated here — which a rename can break. The first is derived, the second inferred, and
/// [`SessionRef::declares_issue`] is which, so that the field carrying each can state its
/// own provenance instead of one of them borrowing the other's.
fn sessions_of(index: &Index, issue: &str) -> Vec<SessionRef> {
    let ids = vec![issue.to_string()];
    let mut out: Vec<SessionRef> = index
        .objects
        .iter()
        .filter(|o| o.kind == "session")
        .filter_map(|o| {
            let branch = o
                .metadata
                .get("branch")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let declares_issue = o
                .metadata
                .get("issues")
                .and_then(Value::as_array)
                .is_some_and(|items| items.iter().any(|i| i.as_str() == Some(issue)));
            // a record that neither declares the issue nor carries a branch naming it is
            // not this issue's session, and is left out rather than reported weakly
            if !declares_issue && crate::worktree::state::issue_of(branch, &ids).is_none() {
                return None;
            }
            Some(SessionRef {
                session_id: o.identity.clone(),
                branch: branch.to_string(),
                created_at: o
                    .metadata
                    .get("created_at")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                path: o.provenance.path.clone(),
                declares_issue,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        crate::order::natural_cmp(&a.created_at, &b.created_at)
            .then_with(|| crate::order::natural_cmp(&a.session_id, &b.session_id))
    });
    out
}

/// The repository the external projection targets, as `project.yaml` declares it.
fn repository_of(plan: &Plan) -> Option<&str> {
    Some(plan.project.repository.as_str()).filter(|r| !r.is_empty())
}

fn refused(e: WorktreeError) -> CapabilityError {
    match e.exit_code() {
        crate::worktree::EXIT_MISSING => CapabilityError::NotFound(e.to_string()),
        crate::worktree::EXIT_REFUSED => CapabilityError::Refused(e.to_string()),
        _ => CapabilityError::Internal(e.to_string()),
    }
}

/// What git says about one issue, or nothing when git could not be opened at all.
///
/// A repository this process cannot read as a git repository is not an error here: the
/// canonical half of the answer is still the whole canonical half, and the execution group
/// reports `git_consulted: false` rather than an empty list that would read as "nothing
/// realised this issue".
fn trace_of(ctx: &Context, issue: &str) -> Result<Option<IssueTrace>, CapabilityError> {
    let tracer = match Tracer::open(Path::new(&ctx.index.repository.root)) {
        Ok(t) => t.with_issues(issue_ids(&ctx.index)),
        Err(e) if e.exit_code() == crate::worktree::EXIT_MISSING => return Ok(None),
        Err(e) => return Err(refused(e)),
    };
    tracer.trace(issue).map(Some).map_err(refused)
}

// ---------------------------------------------------------------- handlers

fn devtask_issue(ctx: &Context, input: DevTaskInput) -> Result<DevTask, CapabilityError> {
    let plan = Plan::build(&ctx.index);
    let trace = if input.git.unwrap_or(true) {
        trace_of(ctx, &input.issue)?
    } else {
        None
    };
    let record = record(&ctx.index, ISSUE, &input.issue);
    let model = DevTaskModel {
        plan: &plan,
        record: record.map(|(path, metadata)| RecordRef { path, metadata }),
        trace: trace.as_ref(),
        sessions: sessions_of(&ctx.index, &input.issue),
        repository: repository_of(&plan),
    };
    Ok(DevTask::build(&model, &input.issue))
}

fn devtask_milestone(
    ctx: &Context,
    input: DevMilestoneInput,
) -> Result<MilestoneGraph, CapabilityError> {
    let plan = Plan::build(&ctx.index);
    let record = record(&ctx.index, MILESTONE, &input.milestone)
        .map(|(path, metadata)| RecordRef { path, metadata });
    Ok(MilestoneGraph::build(&plan, &input.milestone, record))
}

// ---------------------------------------------------------------- devtask.implement (I4003)

/// The capability `devtask.implement` starts as the one execution of an implementation: the
/// worker's run on the issue's worktree, under the issue's mesh claim.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::{module, RUN};
/// assert!(module().capabilities.iter().any(|e| e.capability.id.as_str() == RUN));
/// ```
pub const RUN: &str = "devtask.run";

/// How long a worker's run may last when the request names nothing: one hour.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::{DEFAULT_DEADLINE_MINUTES, MAX_DEADLINE_MINUTES};
/// assert!(DEFAULT_DEADLINE_MINUTES <= MAX_DEADLINE_MINUTES);
/// ```
pub const DEFAULT_DEADLINE_MINUTES: u64 = 60;

/// The longest a worker's run may last: a day. Every wait has a deadline.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::MAX_DEADLINE_MINUTES;
/// assert_eq!(MAX_DEADLINE_MINUTES, 1440);
/// ```
pub const MAX_DEADLINE_MINUTES: u64 = 24 * 60;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// Which issue to implement, and how a repeated request is recognised.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::ImplementInput;
/// let input: ImplementInput = serde_json::from_str(r#"{"issue":"I4003"}"#).unwrap();
/// assert_eq!((input.issue.as_str(), input.idempotency_key), ("I4003", None));
/// assert!(serde_json::from_str::<ImplementInput>(r#"{"issue":"I1","worktree":"/x"}"#).is_err(),
///     "the worktree is derived from the issue, never given");
/// ```
pub struct ImplementInput {
    /// The issue to implement, as the canonical model spells it (`I4003`).
    pub issue: String,
    /// What makes a repeated request one execution (I4000): sent again, it is answered the
    /// execution it started, as that execution stands now, and nothing new is created.
    /// Default: `implement-<issue>`, so that a double click is one implementation; send a
    /// new key to start the issue again after its execution ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 128), regex(pattern = r"^[A-Za-z0-9._:-]+$"))]
    pub idempotency_key: Option<String>,
    /// How many minutes the worker's run may last before it fails on its deadline; 60 when
    /// absent, a day at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_minutes: Option<u64>,
    /// Implement it again (I4885): with no key, the request starts under the next attempt's,
    /// `implement-<issue>-attempt-<n>`, once the issue's latest run has ended or its outcome
    /// is not known, so that it is a new execution and never the lost one; a latest run that
    /// is still going is the answer, as it is without `again`. Without `again` and without a
    /// key, a request is answered the latest attempt's run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

impl BenchmarkCases for ImplementInput {
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        let issue = first(ctx.index, ISSUE).unwrap_or_else(|| "I0001".to_string());
        vec![NamedCase::new(
            "an-issue",
            ImplementInput {
                issue,
                idempotency_key: None,
                deadline_minutes: None,
                again: false,
            },
        )]
    }
}

/// Where a request to implement an issue stands once it is answered.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::ImplementStanding;
/// let words: Vec<String> = [ImplementStanding::Started, ImplementStanding::Deduplicated,
///     ImplementStanding::Queued, ImplementStanding::Pending].iter()
///     .map(|s| serde_json::to_value(s).unwrap().as_str().unwrap().to_string()).collect();
/// assert_eq!(words, ["started", "deduplicated", "queued", "pending"]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImplementStanding {
    /// This request created the worktree when it was missing and started the execution.
    Started,
    /// The key had already started an execution for this issue; that execution is the
    /// answer, as it stands now, and nothing was created.
    Deduplicated,
    /// Everything that could be judged was judged and passed, but no worker is attached to
    /// take the run: one execution of the run is held `queued` under the key, saying why, with
    /// no worktree made and no claim taken, until something places it (I4880, I4881).
    Queued,
    /// What a request with no worker answered before I4880, when nothing was created. It is no
    /// longer answered (such a request is [`Self::Queued`]); the word stays in the contract so
    /// that an answer an older server gave still reads.
    Pending,
}

/// One step of the sequence and how it came out.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::ImplementStep;
/// let step = ImplementStep { step: "worker".into(), ok: false, detail: "nobody asked".into() };
/// assert_eq!(serde_json::to_value(&step).unwrap()["step"], "worker");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ImplementStep {
    /// `readiness`, `preflight`, `claim`, `worker`, `worktree` or `execution`, in that
    /// order; a step that was not reached is absent.
    pub step: String,
    /// Whether it passed.
    pub ok: bool,
    /// What it found, in words.
    pub detail: String,
}

/// The answer of `devtask.implement`: where the request stands, every step it took, and —
/// when it started or found one — the execution with the links to follow it.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::{ImplementAnswer, ImplementStanding};
/// let queued = ImplementAnswer {
///     issue: "I4003".into(), standing: ImplementStanding::Queued,
///     idempotency_key: "implement-I4003".into(), branch: "feature/I4003-x".into(),
///     steps: vec![], pending: Some("no worker is attached".into()),
///     worker: None, worktree: None, execution: None, placement: None,
/// };
/// let json = serde_json::to_value(&queued).unwrap();
/// assert_eq!(json["standing"], "queued");
/// assert!(json.get("worktree").is_none(), "nothing was made, and nothing says so");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ImplementAnswer {
    /// The issue.
    pub issue: String,
    /// `started`, `deduplicated` or `queued` (`pending` only from a server before I4880). A
    /// refusal is not an answer: it is an error
    /// naming its cause (`not_ready`, `invalid_intent`, `claim_conflict`).
    pub standing: ImplementStanding,
    /// The key the execution is held under.
    pub idempotency_key: String,
    /// The branch the work is on: `feature/<id>-<slug>`.
    pub branch: String,
    /// The steps, in the order they ran.
    pub steps: Vec<ImplementStep>,
    /// Why the run waits rather than runs: since I4880 the run is then held `queued` under
    /// the key and this says why (no worker is attached); absent when it started. The name is
    /// the one this answer has always carried, so a client that read it keeps reading it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<String>,
    /// The worker the run was handed to: the attached peer that asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker: Option<String>,
    /// The worktree the run works in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
    /// The execution: the worker's run, holding the issue's mesh claim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution: Option<StartedExecution>,
    /// Where the run was placed, or why nowhere (I4881): every candidate asked, the one
    /// chosen, and each refusal naming the node and the limit it is at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<crate::execution::placement::Placement>,
}

// ---------------------------------------------------------------- devtask.start (I4880)

/// What a page asks to implement: one issue, a milestone or an intent.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::WorkKind;
/// assert_eq!(WorkKind::Milestone.as_str(), "milestone");
/// assert_eq!(serde_json::to_value(WorkKind::Intent).unwrap(), "intent");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkKind {
    /// One issue of the plan.
    Issue,
    /// A milestone: the issues its waves admit now.
    Milestone,
    /// An intent: the issues the waves of its milestones admit now.
    Intent,
}

impl WorkKind {
    /// The word on the wire, and the first half of a confirmation's subject, so that a
    /// confirmation of a milestone is never one of an issue with the same id.
    ///
    /// ```
    /// use majordomus_cli::capability::builtin::devtask::WorkKind;
    /// assert_eq!(WorkKind::Issue.as_str(), "issue");
    /// assert_eq!(WorkKind::Intent.as_str(), "intent");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            WorkKind::Issue => "issue",
            WorkKind::Milestone => "milestone",
            WorkKind::Intent => "intent",
        }
    }
}

/// The input of `devtask.start`: what to implement and, once the server confirmed it, the
/// confirmation.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::{WorkKind, WorkStartInput};
/// let input: WorkStartInput = serde_json::from_str(r#"{"kind":"issue","id":"I4880"}"#).unwrap();
/// assert_eq!((input.kind, input.confirmation), (WorkKind::Issue, None));
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkStartInput {
    /// `issue`, `milestone` or `intent`.
    pub kind: WorkKind,
    /// Its id, as the canonical model spells it.
    pub id: String,
    /// The key an issue starts under; `implement-<issue>`, `devtask.implement`'s own default,
    /// when absent, so that a double click and a second tab are one execution. Only an issue
    /// takes one: a milestone's and an intent's issues each start under their own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 128), regex(pattern = r"^[A-Za-z0-9._:-]+$"))]
    pub idempotency_key: Option<String>,
    /// The confirmation a preview of exactly this work handed out. Absent, the answer is the
    /// preview and nothing starts; present, it must be one this server issued for this
    /// subject, these issues and these keys, or nothing starts and the reason is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmation: Option<String>,
    /// Implement it again (I4885): each admitted issue whose latest run has ended, or whose
    /// outcome is not known, is previewed and started under its next attempt's key
    /// (`implement-<issue>-attempt-<n>`), never the key of the run before it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

impl BenchmarkCases for WorkStartInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        // waived: a preview issues a confirmation into this process's memory
        Vec::new()
    }
}

/// Whether an answer is a preview or the starts it confirmed.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::StartStanding;
/// assert_eq!(serde_json::to_value(StartStanding::Preview).unwrap(), "preview");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartStanding {
    /// Nothing started: this is what would, and the confirmation that starts it.
    Preview,
    /// The confirmed starts were made; `started` holds each answer.
    Started,
}

/// One issue the work admits now, under the key it starts with and on the branch its work
/// will be on: what a preview shows a person before they confirm.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::AdmittedIssue;
/// let a = AdmittedIssue { issue: "I1".into(), title: "T".into(),
///     idempotency_key: "implement-I1".into(), branch: "feature/I1-t".into() };
/// assert_eq!(serde_json::to_value(&a).unwrap()["idempotency_key"], "implement-I1");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AdmittedIssue {
    /// The issue.
    pub issue: String,
    /// Its title.
    pub title: String,
    /// The key its execution is held under.
    pub idempotency_key: String,
    /// The branch its work is on.
    pub branch: String,
}

/// One issue the work leaves now, and why, in the words of what decided it: the readiness,
/// the wave that serialised it, or the refusal `devtask.implement` gave on the way.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::LeftIssue;
/// let l = LeftIssue { issue: "I2".into(), why: "blocked: waits for I1".into() };
/// assert_eq!(serde_json::to_value(&l).unwrap()["why"], "blocked: waits for I1");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LeftIssue {
    /// The issue.
    pub issue: String,
    /// Why it is not started now, in the words of what decided it.
    pub why: String,
}

/// The confirmation a preview hands out, which only this server can admit and only for the
/// work the preview named.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::WorkConfirmation;
/// let c = WorkConfirmation { token: "ab".into(), expires_in_seconds: 300 };
/// assert_eq!(serde_json::to_value(&c).unwrap()["expires_in_seconds"], 300);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkConfirmation {
    /// What the confirmed request sends back as `confirmation`.
    pub token: String,
    /// How many seconds it stands from the preview.
    pub expires_in_seconds: u64,
}

/// The answer of `devtask.start`: on a preview, what would start and the confirmation that
/// starts exactly it; on a confirmed start, `devtask.implement`'s answer for each issue. The
/// effect and what a start does travel on both, so a page shows them in the server's words.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::{StartStanding, WorkKind, WorkStartAnswer};
/// let preview = WorkStartAnswer { kind: WorkKind::Issue, id: "I1".into(), title: "T".into(),
///     standing: StartStanding::Preview, effect: "repository_mutation".into(), does: "…".into(),
///     admitted: vec![], left: vec![], confirmation: None, started: vec![], bounds: None };
/// let json = serde_json::to_value(&preview).unwrap();
/// assert_eq!(json["standing"], "preview");
/// assert!(json.get("started").is_none(), "a preview started nothing, and says nothing of it");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WorkStartAnswer {
    /// What was asked for.
    pub kind: WorkKind,
    /// Its id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// `preview` or `started`.
    pub standing: StartStanding,
    /// The effect of the capability that starts each issue, as its descriptor classifies it.
    pub effect: String,
    /// What a confirmed start does, in words.
    pub does: String,
    /// The issues it admits now, each under its key.
    pub admitted: Vec<AdmittedIssue>,
    /// Every issue it leaves, and why.
    pub left: Vec<LeftIssue>,
    /// On a preview that admits something: the confirmation that starts exactly it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmation: Option<WorkConfirmation>,
    /// On a confirmed start: `devtask.implement`'s answer for each admitted issue, one
    /// execution each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub started: Vec<ImplementAnswer>,
    /// The token and cost bounds each run is held to, shown on the preview before anything
    /// starts (I4881).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<WorkBounds>,
}

/// The bounds of a start, as policy data declares them (`worker:` of `.ai/repo/policy.yaml`):
/// each run's own, the fan-out's together, and what each of the admitted runs is held to,
/// which is the smaller of its own and its share of the fan-out's.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::WorkBounds;
/// use majordomus_cli::policy::WorkerPolicy;
/// let p = WorkerPolicy { max_tokens_per_run: Some(100), max_tokens_per_fan_out: Some(150), ..Default::default() };
/// let b = WorkBounds::of(&p, 3);
/// assert_eq!((b.each.max_tokens, b.runs), (Some(50), 3));
/// assert!(b.summary().contains("50 tokens"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkBounds {
    /// One run's own bounds.
    pub per_run: crate::worker::Bounds,
    /// Every run of the fan-out together.
    pub per_fan_out: crate::worker::Bounds,
    /// How many runs the start admits.
    pub runs: usize,
    /// What each run is held to.
    pub each: crate::worker::Bounds,
    /// Where the bounds were read.
    pub source: String,
}

impl WorkBounds {
    /// The bounds `policy` declares for a start of `runs` runs: each run's own, the
    /// fan-out's, and each run's share.
    ///
    /// ```
    /// use majordomus_cli::capability::builtin::devtask::WorkBounds;
    /// use majordomus_cli::policy::WorkerPolicy;
    /// let b = WorkBounds::of(&WorkerPolicy { max_cost_cents_per_fan_out: Some(90), ..Default::default() }, 3);
    /// assert_eq!((b.each.max_cost_cents, b.per_run.max_cost_cents), (Some(30), None));
    /// ```
    pub fn of(policy: &crate::policy::WorkerPolicy, runs: usize) -> Self {
        let per_run = crate::worker::Bounds {
            max_tokens: policy.max_tokens_per_run,
            max_cost_cents: policy.max_cost_cents_per_run,
        };
        let per_fan_out = crate::worker::Bounds {
            max_tokens: policy.max_tokens_per_fan_out,
            max_cost_cents: policy.max_cost_cents_per_fan_out,
        };
        WorkBounds {
            each: per_run.within(&per_fan_out, runs),
            per_run,
            per_fan_out,
            runs,
            source: ".ai/repo/policy.yaml worker".into(),
        }
    }

    /// What each run is held to, in words, with where the bounds were read: what a preview
    /// says before anything starts.
    ///
    /// ```
    /// use majordomus_cli::capability::builtin::devtask::WorkBounds;
    /// let b = WorkBounds::of(&Default::default(), 1);
    /// assert!(b.summary().starts_with("each run is held to unbounded tokens"));
    /// ```
    pub fn summary(&self) -> String {
        let tokens = self
            .each
            .max_tokens
            .map_or("unbounded tokens".to_string(), |t| format!("{t} tokens"));
        let cost = self
            .each
            .max_cost_cents
            .map_or("unbounded cost".to_string(), |c| {
                // the adapter reports its cost only in its final line: the bound is judged then
                format!(
                    "${}.{:02}, judged once the run reports its cost",
                    c / 100,
                    c % 100
                )
            });
        format!("each run is held to {tokens} and {cost} ({})", self.source)
    }
}

/// The bounds this repository's policy declares for a start of `runs` runs.
fn bounds_of(ctx: &Context, runs: usize) -> WorkBounds {
    let policy = ctx
        .repository()
        .ok()
        .and_then(|r| crate::policy::LoadedPolicy::load(&r).ok())
        .map(|p| p.policy.worker)
        .unwrap_or_default();
    WorkBounds::of(&policy, runs)
}

/// The input of `devtask.run`, which only `devtask.implement` composes: everything about the
/// run is already decided when it starts.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::RunInput;
/// let input: RunInput = serde_json::from_value(serde_json::json!({
///     "issue": "I4003", "branch": "feature/I4003-x", "worktree": "/wt", "worker": "p3",
///     "worker_attached_at": "2026-10-23T08:00:00Z", "deadline_minutes": 60,
/// })).unwrap();
/// assert_eq!(input.worker, "p3");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunInput {
    /// The issue.
    pub issue: String,
    /// The branch the work is on.
    pub branch: String,
    /// The worktree the worker works in.
    pub worktree: String,
    /// The worker: the board's id of the attached peer the run was handed to (`p3`).
    pub worker: String,
    /// When that peer attached, RFC 3339: with the id, which peer it is, since a position id
    /// is reused by the next client to connect after it.
    pub worker_attached_at: String,
    /// The run's deadline, in minutes.
    pub deadline_minutes: u64,
    /// The worker adapter that runs headless on this node (I4881): an id `share/providers.yaml`
    /// declares, or a path to a program. Absent, the run is the attached peer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adapter: Option<String>,
    /// The node it was placed on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// The token and cost bounds the adapter's run is held to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<crate::worker::Bounds>,
}

impl BenchmarkCases for RunInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        // waived: a run lasts as long as a worker, and outside an execution it is refused
        Vec::new()
    }
}

/// How a worker's run ended: the issue, the worker and the worktree it was handed, why it
/// ended and how long it lasted — the output of a `devtask.run` execution that succeeded.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::RunReport;
/// let r = RunReport { issue: "I1".into(), worker: "p1".into(), worktree: "/wt".into(),
///     ended: "p1 detached".into(), elapsed_ms: 5, usage: None, evidence: vec![], pushed: None };
/// assert_eq!(serde_json::to_value(&r).unwrap()["ended"], "p1 detached");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunReport {
    /// The issue.
    pub issue: String,
    /// The worker.
    pub worker: String,
    /// The worktree it worked in.
    pub worktree: String,
    /// How the run ended, in words. A run ends when its worker detaches; what it did is in
    /// the worktree, and is verified by what verifies a branch, never by this.
    pub ended: String,
    /// How long it lasted, in milliseconds.
    pub elapsed_ms: u64,
    /// What an adapter's run spent, as it reported it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<crate::worker::Usage>,
    /// The issue's validation, run in the worktree when the adapter succeeded: the run's
    /// evidence, one check per command.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<crate::worker::Check>,
    /// The branch, pushed to the forge once every check passed. Opening the pull request is
    /// a separate delivery execution (`devtask.deliver`); done is not delivered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pushed: Option<crate::worker::Pushed>,
}

/// The default key of a request for `issue`: `implement-<issue>`, with every character a key
/// may not hold (an issue may be `#184`) made a `-`.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::default_key;
/// assert_eq!(default_key("I4003"), "implement-I4003");
/// assert_eq!(default_key("#184"), "implement--184");
/// ```
pub fn default_key(issue: &str) -> String {
    let safe: String = issue
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!("implement-{safe}")
}

/// The key of attempt `n` at implementing `issue` (I4885): the first is the default key,
/// `implement-<issue>`, and each one after it `implement-<issue>-attempt-<n>`, so that
/// implementing again is a new execution under a key nothing has used.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::attempt_key;
/// assert_eq!(attempt_key("I4885", 1), "implement-I4885");
/// assert_eq!(attempt_key("I4885", 2), "implement-I4885-attempt-2");
/// ```
pub fn attempt_key(issue: &str, n: u32) -> String {
    if n <= 1 {
        default_key(issue)
    } else {
        format!("{}-attempt-{n}", default_key(issue))
    }
}

/// Which attempt at `issue` a key is: 1 for the default key, `n` for its `-attempt-<n>`; `None`
/// for a key a client chose.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::attempt_of;
/// assert_eq!(attempt_of("I1", "implement-I1"), Some(1));
/// assert_eq!(attempt_of("I1", "implement-I1-attempt-3"), Some(3));
/// assert_eq!(attempt_of("I1", "implement-I1-attempt-1"), None, "the first has no suffix");
/// assert_eq!(attempt_of("I1", "click-7"), None);
/// ```
pub fn attempt_of(issue: &str, key: &str) -> Option<u32> {
    let base = default_key(issue);
    if key == base {
        return Some(1);
    }
    key.strip_prefix(base.as_str())?
        .strip_prefix("-attempt-")?
        .parse()
        .ok()
        .filter(|n| *n >= 2)
}

/// Whether a run is still going: active, and not waiting for its outcome to be read.
fn going(e: &crate::execution::Execution) -> bool {
    e.state.is_active() && e.state != crate::execution::ExecutionState::UnknownOutcome
}

/// The key a request for `issue` that names none starts under (I4885): the latest attempt's,
/// so that a reload, a double click or a second tab is answered the run that attempt started;
/// with `again`, the next attempt's once the latest has ended or its outcome is not known.
fn key_for(ctx: &Context, issue: &str, again: bool) -> String {
    let latest = ctx
        .executions
        .store()
        .list(None, Some(RUN), usize::MAX)
        .into_iter()
        .filter(|e| e.input.get("issue").and_then(Value::as_str) == Some(issue))
        .filter_map(|e| Some((attempt_of(issue, e.idempotency_key.as_deref()?)?, e)))
        .max_by_key(|(n, _)| *n);
    match latest {
        None => default_key(issue),
        Some((n, e)) if !again || going(&e) => attempt_key(issue, n),
        Some((n, _)) => attempt_key(issue, n + 1),
    }
}

/// The branch an issue's work happens on: `feature/<id>-<slug>`, the form `worktree create
/// --issue` names and the topology reads the issue back from; the id lowercased when the
/// record has no slug.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::branch_of;
/// assert_eq!(branch_of("I4003", "an-implement-request-runs-once"),
///            "feature/I4003-an-implement-request-runs-once");
/// assert_eq!(branch_of("I7", ""), "feature/I7-i7");
/// ```
pub fn branch_of(issue: &str, slug: &str) -> String {
    let slug = if slug.trim().is_empty() {
        issue.to_lowercase()
    } else {
        slug.trim().to_string()
    };
    format!("feature/{issue}-{slug}")
}

/// The attached peer that asked, or why there is none: the worker a run is handed to. Work is
/// never pushed to a peer that did not ask for it.
fn worker_of(ctx: &Context) -> Result<crate::peers::Peer, String> {
    let Some(caller) = &ctx.caller else {
        return Err("no worker is attached to this request: it came over plain HTTP or the command line, and a run is handed only to the attached MCP peer that asks for it".into());
    };
    match ctx.peers.get(caller) {
        Some(peer) if peer.attached => Ok(peer),
        _ => Err(format!(
            "no worker is attached: peer {} is no longer on this server's board",
            caller.as_str()
        )),
    }
}

fn refusal(steps: &mut Vec<ImplementStep>, step: &str, message: String) -> CapabilityError {
    steps.push(ImplementStep {
        step: step.into(),
        ok: false,
        detail: message.clone(),
    });
    CapabilityError::Refused(message)
}

fn passed(steps: &mut Vec<ImplementStep>, step: &str, detail: impl Into<String>) {
    steps.push(ImplementStep {
        step: step.into(),
        ok: true,
        detail: detail.into(),
    });
}

fn view_of(ctx: &Context, execution: crate::execution::Execution) -> StartedExecution {
    let links = ExecutionLinks::of(ctx, &execution.id);
    StartedExecution {
        view: ExecutionView { execution, links },
        deduplicated: true,
    }
}

fn devtask_implement(
    ctx: &Context,
    input: ImplementInput,
) -> Result<ImplementAnswer, CapabilityError> {
    let bounds = bounds_of(ctx, 1).each;
    implement(ctx, &input, worker_of(ctx), &Here::read(ctx), bounds)
}

/// What placement knows of this node and the mesh when a request is answered (I4881): this
/// node's name, version, observation and limits, the adapter it asked for work with, and the
/// nodes of `mesh.nodes`. The handler reads it; a test gives its own.
pub(crate) struct Here {
    /// This node, as a refusal names it.
    pub(crate) node: String,
    /// The executable's version every candidate must run.
    pub(crate) version: String,
    /// What this node reports about itself.
    pub(crate) observation: crate::execution::placement::Observation,
    /// The bounds.
    pub(crate) limits: crate::execution::placement::Limits,
    /// The adapter this node asked for work with (`MAJORDOMUS_WORKER_ADAPTER`), or why it is
    /// not available; `None` when the node did not ask.
    pub(crate) adapter: Option<Result<crate::worker::Program, String>>,
    /// The mesh's other nodes, each a candidate that has not asked (I4891).
    pub(crate) remote: Vec<crate::execution::placement::Candidate>,
}

/// The disk one run placed on a node is expected to take, in MiB: a test build of a crate
/// adds about 10 GiB to a build directory, which is what the build floor of this repository
/// adds for one (`MAJORDOMUS_MIN_FREE_MB=46080` against a 35 GiB floor).
pub(crate) const RUN_EXPECTED_MB: u64 = 10 * 1024;

/// How many runs of a worker adapter this server has placed and not yet ended: each one is
/// on its way to a build this node's report may not show yet ([`Here::charge`]).
fn active_adapter_runs(ctx: &Context) -> u64 {
    ctx.executions
        .store()
        .list(None, Some(RUN), usize::MAX)
        .into_iter()
        .filter(|e| e.state.is_active() && e.input.get("adapter").and_then(Value::as_str).is_some())
        .count() as u64
}

/// This node's name as a refusal says it: `this node`, with its mesh node id when it has one.
fn node_name(id: Option<String>) -> String {
    match id {
        Some(id) => format!("this node ({id})"),
        None => "this node".to_string(),
    }
}

impl Here {
    /// This node as it is now, read from its environment, its volume, its process table and
    /// the mesh.
    pub(crate) fn read(ctx: &Context) -> Self {
        let root = Path::new(&ctx.index.repository.root);
        let declared = ctx
            .index
            .share
            .as_deref()
            .map(crate::share::worker_declarations)
            .unwrap_or_else(|| Ok(Default::default()));
        let adapter = std::env::var("MAJORDOMUS_WORKER_ADAPTER")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(|spec| Here::adapter_of(&spec, declared));
        let node = node_name(
            crate::mesh::identity::default_identity_path()
                .and_then(|p| crate::mesh::identity::node_id_at(&p))
                .map(|id| id.to_string()),
        );
        let mut here = Here {
            node,
            version: crate::VERSION.to_string(),
            observation: crate::execution::placement::observe_here(root),
            limits: crate::execution::placement::Limits::read(root),
            adapter,
            remote: Here::remote_of(&ctx.mesh.nodes()),
        };
        here.charge(active_adapter_runs(ctx));
        here
    }

    /// This node with `runs` more runs counted against it: each one builder more and
    /// [`RUN_EXPECTED_MB`] less free disk than the node reports. A run placed a moment ago
    /// has not started its build yet, so the node's own report does not show it; counting it
    /// here is what keeps a fan-out, or a run already on its way, from being placed against
    /// room the runs before it will take.
    pub(crate) fn charge(&mut self, runs: u64) {
        let o = &mut self.observation;
        o.builders = o.builders.map(|b| b.saturating_add(runs));
        o.free_mb = o
            .free_mb
            .map(|f| f.saturating_sub(runs.saturating_mul(RUN_EXPECTED_MB)));
    }

    /// The adapter `spec` names, available here, or why not.
    pub(crate) fn adapter_of(
        spec: &str,
        declared: Result<
            std::collections::BTreeMap<String, crate::share::WorkerDeclaration>,
            String,
        >,
    ) -> Result<crate::worker::Program, String> {
        use crate::worker::Adapter;
        let adapter = crate::worker::select(spec, &declared?)?;
        adapter
            .available()
            .map_err(|why| format!("the adapter {} cannot run here: {why}", adapter.id()))?;
        Ok(adapter)
    }

    /// The mesh's nodes as candidates: live or not, with their version, none of them having
    /// asked for work and none reporting its room (no outcome record on this branch, I4817).
    pub(crate) fn remote_of(
        nodes: &[crate::mesh::registry::NodeRecord],
    ) -> Vec<crate::execution::placement::Candidate> {
        nodes
            .iter()
            .map(|n| crate::execution::placement::Candidate {
                node: if n.display_name.is_empty() {
                    n.node_id.to_string()
                } else {
                    n.display_name.clone()
                },
                worker: "none".into(),
                here: false,
                asked: false,
                live: n.presence == crate::mesh::registry::Presence::Present,
                version: Some(n.version.clone()),
                conflict: None,
                observation: None,
            })
            .collect()
    }

    /// The candidates for one request, in the order they are asked: the attached peer that
    /// asked, then this node's adapter, then the mesh's nodes. `conflict` names a holder of
    /// the issue's scope, which every candidate then meets.
    fn candidates(
        &self,
        peer: Option<&crate::peers::Peer>,
        conflict: Option<&str>,
    ) -> Vec<crate::execution::placement::Candidate> {
        use crate::worker::Adapter;
        let here = |worker: String| {
            let mut c = crate::execution::placement::Candidate::here(
                &self.node,
                &worker,
                &self.version,
                self.observation.clone(),
            );
            c.conflict = conflict.map(str::to_string);
            c
        };
        let mut out: Vec<_> = peer
            .map(|p| here(p.id.as_str().to_string()))
            .into_iter()
            .collect();
        if let Some(Ok(adapter)) = &self.adapter {
            out.push(here(format!("adapter:{}", adapter.id())));
        }
        out.extend(self.remote.iter().cloned());
        out
    }

    /// Why this node is no candidate of its own, when it is not.
    fn absent(&self) -> Option<String> {
        match &self.adapter {
            None => Some(format!(
                "{} has not asked for work: MAJORDOMUS_WORKER_ADAPTER is unset",
                self.node
            )),
            Some(Err(why)) => Some(format!("{}: {why}", self.node)),
            Some(Ok(_)) => None,
        }
    }
}

/// The sequence, with the worker given: the handler passes the attached peer that asked, a
/// test passes its own.
///
/// In order, each step only when every one before it passed:
///
/// 1. the key: a request whose key already started an execution for this issue is answered
///    that execution (`deduplicated`) before anything else is asked, and one that started it
///    for another issue is refused `conflict`;
/// 2. readiness — `devtask.issue`'s verdict; `not_ready` with its reason and blockers;
/// 3. `intents.preflight`; `invalid_intent` with its refusal;
/// 4. the claim: would the issue's exclusive mesh claim be admitted now? `claim_conflict`
///    naming each holder;
/// 5. the worker: the attached peer that asked; with none, one execution of the run is held
///    `queued` under the key, saying why, and that is the answer (`queued`);
/// 6. `worktree.create` on `feature/<id>-<slug>`;
/// 7. `executions.start` of `devtask.run` for the issue under the key, which takes the claim
///    before its handler runs (I4004).
///
/// A refusal at 1 to 4 creates nothing. Requests under one key are answered one at a time,
/// from the lookup at 1 to the record at 5 or 7 ([`one_at_a_time`]), so two sent at once
/// (a double click, two tabs) are one execution and never a second worktree or run (I4878,
/// pull request 3248, planned the race between `keyed` at 1 and `create_once` at 7).
fn implement(
    ctx: &Context,
    input: &ImplementInput,
    worker: Result<crate::peers::Peer, String>,
    here: &Here,
    bounds: crate::worker::Bounds,
) -> Result<ImplementAnswer, CapabilityError> {
    let id = input.issue.trim();
    let plan = Plan::build(&ctx.index);
    let Some(planned) = plan.issue(id) else {
        return Err(CapabilityError::NotFound(format!(
            "{id} is not an issue of this repository's plan; nothing was created"
        )));
    };
    let key_text = input
        .idempotency_key
        .clone()
        .unwrap_or_else(|| key_for(ctx, id, input.again));
    let key = IdempotencyKey::parse(&key_text).map_err(CapabilityError::InvalidInput)?;
    let deadline = input
        .deadline_minutes
        .unwrap_or(DEFAULT_DEADLINE_MINUTES)
        .clamp(1, MAX_DEADLINE_MINUTES);
    let branch = branch_of(id, &planned.slug);
    let mut steps = Vec::new();
    let answer = |standing, steps, pending, worker, worktree, execution| ImplementAnswer {
        issue: id.to_string(),
        standing,
        idempotency_key: key_text.clone(),
        branch: branch.clone(),
        steps,
        pending,
        worker,
        worktree,
        execution,
        placement: None,
    };

    // 1. the key, and the issue: a repeated request is the execution it already started, and
    // so is a request for an issue whose run is active under another key, since an issue has
    // one run at a time. Requests sent at the same time under the same key, or for the same
    // issue, wait here for this one's answer. A run still held queued is not an answer yet:
    // the request goes on, and places that run if a candidate has room (I4881).
    let repository = crate::execution::engine::repository_of(ctx).id;
    // the key's gate, then the issue's: two namespaces that never meet (a key may read
    // `issue:I1`), always taken in this order, so no request waits on itself or on a request
    // that waits on it
    let gate = one_at_a_time(&repository, Gate::Key, &key_text);
    let _held = gate.lock().unwrap_or_else(|e| e.into_inner());
    let issue_gate = one_at_a_time(&repository, Gate::Issue, id);
    // held, poisoned or not: a poisoned gate still holds its guard
    let _issue_held = issue_gate.lock();
    let keyed = ctx.executions.store().keyed(&repository, RUN, &key);
    if let Some(existing) = &keyed {
        if existing.input.get("issue").and_then(Value::as_str) != Some(id) {
            return Err(CapabilityError::Conflict(format!(
                "the idempotency key {key_text} started {} for another issue; send another key to implement {id}",
                existing.id
            )));
        }
    }
    // implementing again passes over a run whose outcome is not known: it is the lost run,
    // and the next attempt is a new execution beside it (I4885)
    let existing = keyed.or_else(|| active_run_of(ctx, id, input.again));
    let held = existing.clone().filter(|e| {
        e.state == crate::execution::ExecutionState::Queued && ctx.executions.is_held(&e.id)
    });
    if let Some(existing) = existing.filter(|_| held.is_none()) {
        let worktree = existing
            .input
            .get("worktree")
            .and_then(Value::as_str)
            .map(str::to_string);
        let worker = existing
            .input
            .get("worker")
            .and_then(Value::as_str)
            .map(str::to_string);
        // every run devtask.implement records carries its key
        let under = existing.idempotency_key.clone().unwrap_or_default();
        passed(
            &mut steps,
            "execution",
            format!(
                "{id}'s run {} ({}) was started under {under}; nothing was created",
                existing.id,
                existing.state.as_str()
            ),
        );
        let mut a = answer(
            ImplementStanding::Deduplicated,
            steps,
            None,
            worker,
            worktree,
            Some(view_of(ctx, existing)),
        );
        a.idempotency_key = under;
        return Ok(a);
    }

    // 2. readiness: exactly what devtask.issue reports
    match readiness_of(ctx, &plan, id) {
        Ok(reason) => passed(&mut steps, "readiness", reason),
        Err(detail) => {
            return Err(refusal(
                &mut steps,
                "readiness",
                format!("not_ready: {id}: {detail}; nothing was created"),
            ))
        }
    }

    // 3. intents.preflight, as every surface asks it
    let preflight: IntentPreflight = serde_json::from_value(
        ctx.execute("intents.preflight", serde_json::json!({ "issue": id }))?,
    )
    .map_err(|e| CapabilityError::Internal(format!("intents.preflight answered: {e}")))?;
    if preflight.verdict == IntentPreflightVerdict::Refused {
        let why = preflight
            .refusal
            .clone()
            .unwrap_or_else(|| "the preflight refused it".into());
        return Err(refusal(
            &mut steps,
            "preflight",
            format!("invalid_intent: {id}: {why}; nothing was created"),
        ));
    }
    passed(
        &mut steps,
        "preflight",
        match preflight.verdict {
            IntentPreflightVerdict::Serves => "serves a live intent".to_string(),
            _ => "maintenance: serves no live intent and none asks it to".to_string(),
        },
    );

    // 4. the claim: asked, not taken; the execution takes it before it runs
    match crate::execution::claim::admission(ctx, id) {
        crate::execution::claim::Admission::Conflict { message } => {
            return Err(refusal(&mut steps, "claim", message));
        }
        crate::execution::claim::Admission::Free { scope } => passed(
            &mut steps,
            "claim",
            format!(
                "{} is free on the mesh; the execution takes it before it runs",
                scope.join(", ")
            ),
        ),
        crate::execution::claim::Admission::Unmeshed { scope, reason } => passed(
            &mut steps,
            "claim",
            format!(
                "{} cannot be claimed: {reason}; the run is unclaimed",
                scope.join(", ")
            ),
        ),
    }

    // 5. placement, then the worker, the worktree and the execution: the run held queued
    // under the key (or for the issue) moves forward, or a new one is made
    let under = held
        .as_ref()
        .and_then(|h| h.idempotency_key.clone())
        .unwrap_or_else(|| key_text.clone());
    let run = Run {
        id,
        branch: &branch,
        deadline,
        key,
        bounds,
    };
    let (standing, steps, pending, worker, worktree, execution, placement) =
        placed(ctx, &run, worker, here, held, steps)?;
    let mut a = answer(standing, steps, pending, worker, worktree, execution);
    a.placement = Some(placement);
    a.idempotency_key = under;
    Ok(a)
}

/// What one request decided about its run before placement.
struct Run<'a> {
    id: &'a str,
    branch: &'a str,
    deadline: u64,
    key: IdempotencyKey,
    bounds: crate::worker::Bounds,
}

/// What [`placed`] answers: the standing, the steps, why it waits, the worker, the worktree,
/// the execution and the placement.
type Placed = (
    ImplementStanding,
    Vec<ImplementStep>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<StartedExecution>,
    crate::execution::placement::Placement,
);

/// The active run of `issue` in this process, under whatever key; with `again`, only one that
/// is still going, since one whose outcome is not known is what implementing again replaces.
fn active_run_of(ctx: &Context, issue: &str, again: bool) -> Option<crate::execution::Execution> {
    ctx.executions
        .store()
        .list(None, Some(RUN), usize::MAX)
        .into_iter()
        .find(|e| {
            (if again { going(e) } else { e.state.is_active() })
                && e.input.get("issue").and_then(Value::as_str) == Some(issue)
        })
}

/// Place the run (I4881) and carry it to where it stands: on the attached peer that asked
/// or this node's adapter, in the issue's worktree, as one execution — moved forward from
/// `held` when the request found one queued under its key — or held queued, saying why no
/// candidate took it.
fn placed(
    ctx: &Context,
    run: &Run<'_>,
    worker: Result<crate::peers::Peer, String>,
    here: &Here,
    held: Option<crate::execution::Execution>,
    mut steps: Vec<ImplementStep>,
) -> Result<Placed, CapabilityError> {
    use crate::execution::placement::{place, Placement};
    let peer = worker.as_ref().ok();
    // a live claim on the issue's scope was refused at step 4: no candidate meets one here
    let candidates = here.candidates(peer, None);
    let placement = place(&candidates, &here.limits, &here.version);
    let chosen = match &placement {
        Placement::Chosen { candidate, .. } => {
            passed(&mut steps, "placement", placement.summary());
            candidate.clone()
        }
        Placement::Refused { .. } => {
            steps.push(ImplementStep {
                step: "placement".into(),
                ok: false,
                detail: placement.summary(),
            });
            let mut why: Vec<String> = Vec::new();
            if let Err(w) = &worker {
                why.push(w.clone());
            }
            why.extend(here.absent());
            why.push(placement.summary());
            let why = why.join("; ");
            steps.push(ImplementStep {
                step: "worker".into(),
                ok: false,
                detail: why.clone(),
            });
            let execution = match held {
                Some(existing) => {
                    passed(
                        &mut steps,
                        "execution",
                        format!("{} stays queued: {why}", existing.id),
                    );
                    view_of(ctx, existing)
                }
                None => {
                    let held =
                        hold_queued(ctx, run.id, run.branch, run.deadline, run.key.clone(), &why)?;
                    passed(
                        &mut steps,
                        "execution",
                        format!(
                            "{} (queued: nothing runs it until it is placed)",
                            held.view.execution.id
                        ),
                    );
                    held
                }
            };
            let standing = if execution.deduplicated {
                ImplementStanding::Deduplicated
            } else {
                ImplementStanding::Queued
            };
            return Ok((
                standing,
                steps,
                Some(why),
                None,
                None,
                Some(execution),
                placement,
            ));
        }
    };
    let adapter = chosen.worker.strip_prefix("adapter:").map(str::to_string);
    passed(
        &mut steps,
        "worker",
        match &adapter {
            Some(a) => format!("the adapter {a} on {}", chosen.node),
            // only a peer that asked is chosen without an adapter
            None => format!(
                "{} ({})",
                chosen.worker,
                peer.map_or("", |p| p.client.name.as_str())
            ),
        },
    );

    // the worktree, then the run: started for the peer that asked, placed otherwise
    let made: crate::worktree::CreateReport = serde_json::from_value(ctx.execute(
        "worktree.create",
        serde_json::json!({ "branch": run.branch }),
    )?)
    .map_err(|e| CapabilityError::Internal(format!("worktree.create answered: {e}")))?;
    passed(
        &mut steps,
        "worktree",
        format!(
            "{} {}",
            made.path,
            if made.existed {
                "(existed)"
            } else {
                "(created)"
            }
        ),
    );
    let input = RunInput {
        issue: run.id.to_string(),
        branch: run.branch.to_string(),
        worktree: made.path.clone(),
        worker: chosen.worker.clone(),
        worker_attached_at: peer.map_or_else(crate::ledger::now, |p| p.connected_at.clone()),
        deadline_minutes: run.deadline,
        adapter: adapter.clone(),
        node: Some(chosen.node.clone()),
        bounds: adapter.as_ref().map(|_| run.bounds),
    };
    let summary = placement.summary();
    let started = match (held, adapter.is_some()) {
        (None, false) => {
            let started: StartedExecution = serde_json::from_value(ctx.execute(
                "executions.start",
                serde_json::json!({
                    "capability": RUN,
                    "input": input,
                    "idempotency_key": run.key.as_str(),
                    "issue": run.id,
                }),
            )?)
            .map_err(|e| CapabilityError::Internal(format!("executions.start answered: {e}")))?;
            started
        }
        (held, _) => {
            let id = match held {
                Some(existing) => existing.id,
                None => {
                    let why = format!("held while it is placed: {summary}");
                    hold_queued(ctx, run.id, run.branch, run.deadline, run.key.clone(), &why)?
                        .view
                        .execution
                        .id
                }
            };
            let execution = ctx
                .executions
                .place(ctx, &id, serde_json::json!(input), &summary)
                .map_err(|e| CapabilityError::Refused(format!("placement: {e}")))?;
            StartedExecution {
                view: ExecutionView {
                    links: ExecutionLinks::of(ctx, &execution.id),
                    execution,
                },
                deduplicated: false,
            }
        }
    };
    passed(
        &mut steps,
        "execution",
        format!(
            "{} {}",
            started.view.execution.id,
            if started.deduplicated {
                "(already started by this key)"
            } else {
                "(started)"
            }
        ),
    );
    Ok((
        if started.deduplicated {
            ImplementStanding::Deduplicated
        } else {
            ImplementStanding::Started
        },
        steps,
        None,
        Some(input.worker),
        Some(made.path),
        Some(started),
        placement,
    ))
}

/// Whether an issue may be started now, as `devtask.issue` derives it: the verdict's reason
/// when it may, the reason and every blocker when it may not.
fn readiness_of(ctx: &Context, plan: &Plan, id: &str) -> Result<String, String> {
    let task = DevTask::build(
        &DevTaskModel {
            plan,
            record: record(&ctx.index, ISSUE, id)
                .map(|(path, metadata)| RecordRef { path, metadata }),
            trace: None,
            sessions: sessions_of(&ctx.index, id),
            repository: repository_of(plan),
        },
        id,
    );
    let verdict = task.readiness;
    if verdict.startable {
        return Ok(verdict.reason);
    }
    let blockers: Vec<String> = verdict
        .blockers
        .iter()
        .map(|b| format!("{} {}: {}", b.kind.as_str(), b.subject, b.detail))
        .collect();
    Err(if blockers.is_empty() {
        verdict.reason
    } else {
        format!("{}; blocked by {}", verdict.reason, blockers.join("; "))
    })
}

/// What a queued run carries before it is placed: the issue, its branch and its deadline.
/// The worker and the worktree are what placement adds (I4881).
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::QueuedRun;
/// let q = QueuedRun { issue: "I1".into(), branch: "feature/I1-x".into(), deadline_minutes: 60 };
/// assert_eq!(serde_json::to_value(&q).unwrap()["branch"], "feature/I1-x");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueuedRun {
    /// The issue.
    pub issue: String,
    /// The branch the work will be on.
    pub branch: String,
    /// The run's deadline, in minutes, once it runs.
    pub deadline_minutes: u64,
}

/// Hold the issue's run `queued` under the key, saying why no worker took it.
fn hold_queued(
    ctx: &Context,
    issue: &str,
    branch: &str,
    deadline_minutes: u64,
    key: IdempotencyKey,
    why: &str,
) -> Result<StartedExecution, CapabilityError> {
    let input = serde_json::json!(QueuedRun {
        issue: issue.to_string(),
        branch: branch.to_string(),
        deadline_minutes,
    });
    let actor = match &ctx.caller {
        Some(peer) => crate::execution::Actor {
            kind: crate::execution::ActorKind::Mcp,
            peer: Some(peer.to_string()),
            pid: None,
        },
        None => crate::execution::Actor::of(crate::execution::ActorKind::Http),
    };
    let options = crate::execution::StartOptions {
        idempotency_key: Some(key),
        issue: Some(issue.to_string()),
    };
    // a key that started another issue was refused at step 1, under the same gate
    let held = (ctx.executions.hold(ctx, RUN, input, actor, options, why))
        .map_err(|e| CapabilityError::Refused(e.to_string()))?;
    Ok(StartedExecution {
        view: ExecutionView {
            links: ExecutionLinks::of(ctx, &held.execution.id),
            execution: held.execution,
        },
        deduplicated: held.deduplicated,
    })
}

/// What a gate of [`one_at_a_time`] is for: an idempotency key, or an issue. The two are
/// separate namespaces, so a key that reads like an issue's gate (`issue:I1`) is still only a
/// key, and a request takes its key's gate before its issue's, always.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gate {
    Key,
    Issue,
}

/// The lock every request under one key (or for one issue) of one repository takes, from its
/// lookup of the key to the execution it records, so that two requests sent at once are
/// answered one after the other: the second finds what the first recorded. A gate no request
/// holds is forgotten the next time one is asked for.
fn one_at_a_time(repository: &str, gate: Gate, name: &str) -> std::sync::Arc<std::sync::Mutex<()>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static GATES: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    let mut gates = GATES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    gates.retain(|_, gate| Arc::strong_count(gate) > 1);
    let namespace = match gate {
        Gate::Key => "key",
        Gate::Issue => "issue",
    };
    Arc::clone(
        gates
            .entry(format!("{repository}\u{1f}{namespace}\u{1f}{name}"))
            .or_default(),
    )
}

/// What a confirmed start does, said once for the preview and the answer.
const START_DOES: &str = "Each admitted issue is implemented by devtask.implement under its key: readiness, intents.preflight and the issue's claim are judged again; the run is placed on the attached peer that asked or on this node's worker adapter, when either has room under the disk floor, the builder limit and the memory gate; there the issue's worktree is made and one run of devtask.run starts, holding the claim, within the bounds shown here, and ends with the issue's validation as evidence and the branch pushed. With no candidate the run is held queued and says why. Opening the pull request is a separate delivery execution. A key that already started its run is answered that run, so nothing starts twice.";

fn devtask_start(ctx: &Context, input: WorkStartInput) -> Result<WorkStartAnswer, CapabilityError> {
    start_with(ctx, input, || Here::read(ctx))
}

/// The start, with this node read by `read` once it is confirmed: the handler reads it, a
/// test gives its own. Every run the loop places is counted against that reading before the
/// next issue is placed ([`Here::charge`]), so a fan-out never places more runs than the
/// node has room for at the instant it was read.
fn start_with(
    ctx: &Context,
    input: WorkStartInput,
    read: impl FnOnce() -> Here,
) -> Result<WorkStartAnswer, CapabilityError> {
    let id = input.id.trim().to_string();
    if input.idempotency_key.is_some() && input.kind != WorkKind::Issue {
        return Err(CapabilityError::InvalidInput(format!(
            "only an issue takes an idempotency key; each issue of a {} starts under its own default",
            input.kind.as_str()
        )));
    }
    let plan = Plan::build(&ctx.index);
    let (title, admitted, mut left) = admission(ctx, &plan, input.kind, &id, &input)?;
    let subject = format!("{}:{id}", input.kind.as_str());
    let bound: Vec<crate::execution::confirmation::Bound> = admitted
        .iter()
        .map(|a| crate::execution::confirmation::Bound {
            issue: a.issue.clone(),
            key: a.idempotency_key.clone(),
        })
        .collect();
    let effect = ctx
        .registry
        .get("devtask.implement")
        .map(|c| c.execution.effect);
    let effect = serde_json::json!(effect)
        .as_str()
        .unwrap_or("unknown")
        .to_string();
    let mut answer = WorkStartAnswer {
        kind: input.kind,
        id,
        title,
        standing: StartStanding::Preview,
        effect,
        does: START_DOES.to_string(),
        admitted: Vec::new(),
        left: Vec::new(),
        confirmation: None,
        started: Vec::new(),
        bounds: Some(bounds_of(ctx, admitted.len())),
    };
    let confirmations = ctx.executions.confirmations();
    let Some(token) = input.confirmation.as_deref() else {
        answer.confirmation = (!bound.is_empty()).then(|| {
            let issued = confirmations.issue(&subject, bound);
            WorkConfirmation {
                token: issued.token,
                expires_in_seconds: issued.expires_in_seconds,
            }
        });
        answer.admitted = admitted;
        answer.left = left;
        return Ok(answer);
    };
    confirmations
        .check(token, &subject, &bound)
        .map_err(|why| {
            CapabilityError::Refused(format!("unconfirmed: {why}; nothing was started"))
        })?;
    let mut here = read();
    let each = answer.bounds.as_ref().map(|b| b.each).unwrap_or_default();
    for a in &admitted {
        let request = ImplementInput {
            issue: a.issue.clone(),
            idempotency_key: Some(a.idempotency_key.clone()),
            deadline_minutes: None,
            again: input.again,
        };
        match implement(ctx, &request, worker_of(ctx), &here, each) {
            Ok(done) => {
                if done.standing == ImplementStanding::Started {
                    here.charge(1);
                }
                answer.started.push(done)
            }
            Err(e) => left.push(LeftIssue {
                issue: a.issue.clone(),
                why: e.to_string(),
            }),
        }
    }
    answer.standing = StartStanding::Started;
    answer.admitted = admitted;
    answer.left = left;
    Ok(answer)
}

/// What the work admits now and what it leaves, with its title: one issue as its readiness
/// says; a milestone as the first set of its waves that may run at once; an intent as that,
/// milestone by milestone, with no two admitted issues sharing a scope path.
fn admission(
    ctx: &Context,
    plan: &Plan,
    kind: WorkKind,
    id: &str,
    input: &WorkStartInput,
) -> Result<(String, Vec<AdmittedIssue>, Vec<LeftIssue>), CapabilityError> {
    let admit = |issue: &str, key: Option<&str>| {
        let planned = plan.issue(issue);
        AdmittedIssue {
            issue: issue.to_string(),
            title: planned.map(|p| p.title.clone()).unwrap_or_default(),
            idempotency_key: key.map_or_else(|| key_for(ctx, issue, input.again), str::to_string),
            branch: branch_of(issue, planned.map_or("", |p| p.slug.as_str())),
        }
    };
    match kind {
        WorkKind::Issue => {
            let Some(planned) = plan.issue(id) else {
                return Err(CapabilityError::NotFound(format!(
                    "{id} is not an issue of this repository's plan; nothing was started"
                )));
            };
            let key = input.idempotency_key.as_deref();
            if let Some(k) = key {
                IdempotencyKey::parse(k).map_err(CapabilityError::InvalidInput)?;
            }
            Ok(match readiness_of(ctx, plan, id) {
                Ok(_) => (planned.title.clone(), vec![admit(id, key)], Vec::new()),
                Err(why) => (
                    planned.title.clone(),
                    Vec::new(),
                    vec![LeftIssue {
                        issue: id.to_string(),
                        why: format!("not_ready: {why}"),
                    }],
                ),
            })
        }
        WorkKind::Milestone => {
            let Some(m) = plan.milestone(id) else {
                return Err(CapabilityError::NotFound(format!(
                    "{id} is not a milestone of this repository's plan; nothing was started"
                )));
            };
            let (admitted, left) = milestone_admits(ctx, plan, id, &[], &admit);
            Ok((m.title.clone(), admitted, left))
        }
        WorkKind::Intent => {
            let Some((_, metadata)) = record(&ctx.index, crate::intent::INTENT, id) else {
                return Err(CapabilityError::NotFound(format!(
                    "{id} is not an intent of this repository; nothing was started"
                )));
            };
            let title = metadata
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let milestones: Vec<String> = metadata
                .get("milestones")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            let (mut admitted, mut left) = (Vec::new(), Vec::new());
            for m in milestones.iter().filter(|m| plan.milestone(m).is_some()) {
                let (more, rest) = milestone_admits(ctx, plan, m, &admitted, &admit);
                admitted.extend(more);
                left.extend(rest);
            }
            Ok((title, admitted, left))
        }
    }
}

/// A milestone's admitted issues and the ones it leaves: the first set of its waves that may
/// run at once (`devtask.milestone`'s), less any issue sharing a scope path with one already
/// admitted elsewhere (`before`), which is left serialised behind it.
fn milestone_admits(
    ctx: &Context,
    plan: &Plan,
    id: &str,
    before: &[AdmittedIssue],
    admit: &dyn Fn(&str, Option<&str>) -> AdmittedIssue,
) -> (Vec<AdmittedIssue>, Vec<LeftIssue>) {
    let graph = MilestoneGraph::build(
        plan,
        id,
        record(&ctx.index, MILESTONE, id).map(|(path, metadata)| RecordRef { path, metadata }),
    );
    let first = graph.parallelizable.first();
    let scope_of = |issue: &str| {
        plan.issue(issue)
            .map(|p| p.scope.clone())
            .unwrap_or_default()
    };
    let overlaps = |a: &str, b: &str| {
        a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
    };
    let (mut admitted, mut left) = (Vec::new(), Vec::new());
    for node in &graph.nodes {
        let issue = node.issue.as_str();
        if first.is_some_and(|set| set.issues.iter().any(|i| i == issue)) {
            let mine = scope_of(issue);
            let shared = before.iter().find_map(|held| {
                let theirs = scope_of(&held.issue);
                mine.iter()
                    .find(|p| theirs.iter().any(|q| overlaps(p, q)))
                    .map(|p| (held.issue.clone(), p.clone()))
            });
            match shared {
                Some((held, path)) => left.push(LeftIssue {
                    issue: issue.to_string(),
                    why: format!("serialised behind {held}, admitted first, on {path}"),
                }),
                None => admitted.push(admit(issue, None)),
            }
            continue;
        }
        // a conflict is kept on the set the excluded issue went to, so every set is asked
        let serialised = graph
            .parallelizable
            .iter()
            .flat_map(|set| &set.serialised)
            .find(|c| c.excluded == issue);
        let later = graph
            .parallelizable
            .iter()
            .find(|set| set.issues.iter().any(|i| i == issue));
        let why = match (serialised, later) {
            (Some(c), _) => format!("serialised behind {} on {}", c.held, c.path),
            (None, Some(set)) => format!(
                "startable, in a later set of wave {}: it may not run beside the set that runs now",
                set.wave
            ),
            (None, None) if node.blocked_by.is_empty() => node.readiness.as_str().to_string(),
            (None, None) => format!(
                "{}: waits for {}",
                node.readiness.as_str(),
                node.blocked_by.join(", ")
            ),
        };
        left.push(LeftIssue {
            issue: issue.to_string(),
            why,
        });
    }
    (admitted, left)
}

/// How often a run looks at its worker and its cancellation.
const RUN_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// Whether the worker a run was handed to is still attached: the same position id, attached
/// at the same instant, and attached now.
fn still_attached(ctx: &Context, input: &RunInput) -> bool {
    ctx.peers.list().iter().any(|p| {
        p.id.as_str() == input.worker && p.connected_at == input.worker_attached_at && p.attached
    })
}

fn devtask_run(ctx: &Context, input: RunInput) -> Result<RunReport, CapabilityError> {
    let deadline = std::time::Duration::from_secs(60 * input.deadline_minutes.max(1));
    run_within(ctx, input, deadline)
}

/// The run, with its deadline given: the handler passes the input's minutes, a test passes
/// a fraction of a second.
fn run_within(
    ctx: &Context,
    input: RunInput,
    deadline: std::time::Duration,
) -> Result<RunReport, CapabilityError> {
    let p = &ctx.progress;
    if p.execution_id().is_none() {
        return Err(CapabilityError::Refused(format!(
            "{RUN} runs only as the execution devtask.implement starts"
        )));
    }
    if input.adapter.is_some() {
        let secrets = crate::worker::secrets_of(std::env::vars());
        return run_adapter(ctx, &input, deadline, &secrets);
    }
    let started = std::time::Instant::now();
    let report = |ended: String| RunReport {
        issue: input.issue.clone(),
        worker: input.worker.clone(),
        worktree: input.worktree.clone(),
        ended,
        elapsed_ms: started.elapsed().as_millis() as u64,
        usage: None,
        evidence: Vec::new(),
        pushed: None,
    };
    p.step(
        "work",
        &format!(
            "{} works on {} in {}",
            input.worker, input.issue, input.worktree
        ),
    );
    if !still_attached(ctx, &input) {
        p.step_done("work", false, Some("the worker is not attached".into()));
        return Err(CapabilityError::Refused(format!(
            "no_worker: {} is not attached to this server; nothing ran",
            input.worker
        )));
    }
    loop {
        if p.cancelled() {
            p.step_done("work", false, Some("cancelled".into()));
            return Err(p.cancellation());
        }
        if !still_attached(ctx, &input) {
            let ended = format!(
                "{} detached; what it did is on {} in {}",
                input.worker, input.branch, input.worktree
            );
            p.step_done("work", true, Some(ended.clone()));
            return Ok(report(ended));
        }
        if started.elapsed() >= deadline {
            let message = format!(
                "deadline: {} was still attached after {} s",
                input.worker,
                deadline.as_secs_f64()
            );
            p.step_done("work", false, Some(message.clone()));
            return Err(CapabilityError::Internal(message));
        }
        std::thread::sleep(RUN_POLL);
    }
}

/// The strings of `key` in an issue's record: its `validation`, its `acceptance_criteria`.
fn strings_of(ctx: &Context, issue: &str, key: &str) -> Vec<String> {
    record(&ctx.index, ISSUE, issue)
        .and_then(|(_, m)| m.get(key).and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

/// What a headless worker is asked: the issue, its objective and criteria, where it works
/// and how its work is judged. Read from the issue's record; never a credential.
fn prompt_of(ctx: &Context, input: &RunInput) -> String {
    let field = |k: &str| {
        record(&ctx.index, ISSUE, &input.issue)
            .and_then(|(_, m)| m.get(k).and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default()
    };
    let list = |k: &str| {
        strings_of(ctx, &input.issue, k)
            .iter()
            .map(|c| format!("- {c}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!(
        "Implement {} ({}) in this worktree, on branch {}.\n\nObjective: {}\n\nAcceptance criteria:\n{}\n\nCommit what you change, each commit's subject naming {} (what the repository's delivery reads to know which commit did an issue's work), and leave no tracked change uncommitted: only committed work is validated and pushed, and a run that leaves none is refused. When the repository's commit hook asks for derived files to be regenerated, regenerate them as it says and commit them too. Do not push. When you exit, the run validates the work with:\n{}\nand pushes the branch if every command passes.",
        input.issue,
        field("title"),
        input.branch,
        field("objective"),
        list("acceptance_criteria"),
        input.issue,
        list("validation"),
    )
}

/// The run of a worker adapter on this node (I4881): the adapter headless in the worktree
/// within the run's bounds and deadline, then the issue's validation as evidence, then the
/// branch pushed to the repository's forge (`origin`). `secrets` are the values of the node's
/// credential variables, scrubbed from every line before it is an event.
fn run_adapter(
    ctx: &Context,
    input: &RunInput,
    deadline: std::time::Duration,
    secrets: &[String],
) -> Result<RunReport, CapabilityError> {
    use crate::worker::Adapter;
    let p = &ctx.progress;
    let started = std::time::Instant::now();
    let spec = input.adapter.as_deref().unwrap_or_default();
    let declared = ctx
        .index
        .share
        .as_deref()
        .map(crate::share::worker_declarations)
        .unwrap_or_else(|| Ok(Default::default()));
    let adapter = Here::adapter_of(spec, declared)
        .map_err(|why| CapabilityError::Refused(format!("no_adapter: {why}; nothing ran")))?;
    let bounds = input.bounds.unwrap_or_default();
    p.step(
        "work",
        &format!(
            "the adapter {} works on {} in {}",
            adapter.id(),
            input.issue,
            input.worktree
        ),
    );
    let execution = p
        .execution_id()
        .map(|id| id.to_string())
        .unwrap_or_default();
    // named beside the journal while it runs, so that a server after this one can stop it if
    // this one is killed (I4885)
    let named = p
        .execution_id()
        .and_then(|id| ctx.executions.store().worker_file(id));
    let mut assignment =
        crate::worker::Assignment::new(execution, &input.worktree, prompt_of(ctx, input))
            .within(deadline)
            .bounded(bounds);
    if let Some(file) = named {
        assignment = assignment.named_in(file);
    }
    let (outcome, usage) = crate::worker::run(&adapter, &assignment, p, secrets)
        .map_err(|e| CapabilityError::Internal(format!("the worker could not start: {e}")))?;
    let spent = format!("{} tokens, {} cents", usage.tokens, usage.cost_cents);
    p.step_done("work", outcome.ok(), Some(format!("{outcome}; {spent}")));
    match outcome {
        crate::worker::Outcome::Succeeded => {}
        crate::worker::Outcome::Cancelled => return Err(p.cancellation()),
        crate::worker::Outcome::BoundReached { .. } => {
            return Err(CapabilityError::Refused(format!(
                "bound: {outcome}; nothing was validated or pushed"
            )))
        }
        // a signal this run did not send: whatever stopped the worker is outside this server,
        // and the run ends interrupted with every event it kept (I4885)
        crate::worker::Outcome::Failed { exit: None } => {
            return Err(CapabilityError::Internal(format!(
                "interrupted: {outcome}, which this run did not send; every line it wrote is kept, and nothing was validated or pushed"
            )))
        }
        other => {
            return Err(CapabilityError::Internal(format!(
                "{other}; nothing was validated or pushed"
            )))
        }
    }
    // what is validated and pushed is what the worker committed: a change left uncommitted
    // would be validated under a commit that does not carry it, and a branch with no commit
    // of its own would be delivered as an empty pull request
    if let Err(why) = crate::worker::committed(Path::new(&input.worktree)) {
        return Err(CapabilityError::Refused(format!(
            "not_committed: {why}; nothing was validated or pushed"
        )));
    }
    let left = || deadline.saturating_sub(started.elapsed());
    p.step(
        "validation",
        "the issue's validation, run in the worktree as evidence",
    );
    let commands = strings_of(ctx, &input.issue, "validation");
    let worktree = Path::new(&input.worktree);
    let checks = crate::worker::validate(worktree, &commands, left(), p, secrets);
    for c in &checks {
        p.diagnostic(crate::execution::ExecutionDiagnostic {
            severity: if c.ok {
                crate::model::Severity::Info
            } else {
                crate::model::Severity::Error
            },
            code: "evidence".into(),
            summary: format!(
                "`{}` {} at {}",
                c.command,
                c.exit
                    .map_or("was stopped".to_string(), |e| format!("exited {e}")),
                c.commit.as_deref().unwrap_or("an unknown commit")
            ),
            detail: Some(format!("output sha256 {}", c.output_sha256)),
            suggestion: None,
        });
    }
    if let Some(failed) = checks.iter().find(|c| !c.ok) {
        let why = format!(
            "validation: `{}` {}; the branch was not pushed",
            failed.command,
            failed
                .exit
                .map_or("was stopped".to_string(), |e| format!("exited {e}"))
        );
        p.step_done("validation", false, Some(why.clone()));
        return Err(CapabilityError::Refused(why));
    }
    p.step_done(
        "validation",
        true,
        Some(format!("{} command(s) passed", checks.len())),
    );
    p.step("push", &format!("{} to the forge", input.branch));
    let pushed = crate::worker::push(worktree, "origin", &input.branch, left(), p, secrets)
        .map_err(|why| {
            p.step_done("push", false, Some(why.clone()));
            CapabilityError::Refused(format!("push: {why}"))
        })?;
    p.step_done(
        "push",
        true,
        Some(format!("{} at {}", pushed.branch, pushed.commit)),
    );
    Ok(RunReport {
        issue: input.issue.clone(),
        worker: input.worker.clone(),
        worktree: input.worktree.clone(),
        ended: format!("{outcome}; validated and pushed; {spent}"),
        elapsed_ms: started.elapsed().as_millis() as u64,
        usage: Some(usage),
        evidence: checks,
        pushed: Some(pushed),
    })
}

// ---------------------------------------------------------------- reconciling a run (I4885)

/// The branch `branch` holds on `origin`, as `git ls-remote` answers it from `root`: the
/// commit, `None` when origin has no such branch, or why origin could not be asked.
fn remote_branch(root: &Path, branch: &str) -> Result<Option<String>, String> {
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C")
        .arg(root)
        .args(["ls-remote", "--heads", "origin"])
        .arg(format!("refs/heads/{branch}"));
    let ran = crate::process::run_bounded(
        &mut cmd,
        std::time::Duration::from_secs(30),
        std::time::Duration::from_millis(50),
    );
    // a git that cannot be started and one that fails or times out are judged by one
    // expression, so no arm is left that only a machine without git could run
    let answered = ran
        .as_ref()
        .is_ok_and(|r| r.status.is_some_and(|s| s.success()));
    if !answered {
        let said = ran.as_ref().map_or_else(ToString::to_string, |r| {
            String::from_utf8_lossy(&r.stderr).trim().to_string()
        });
        return Err(if said.is_empty() {
            "git ls-remote did not answer within 30 s".into()
        } else {
            said
        });
    }
    Ok(ran.ok().and_then(|r| {
        String::from_utf8_lossy(&r.stdout)
            .split_whitespace()
            .next()
            .map(str::to_string)
    }))
}

/// What the evidence says of a run of [`RUN`] whose outcome is not known (I4885): what its
/// kept events record of its `validation` and `push` steps, which commit `origin` holds on its
/// branch, and whether a delivery of it is held here — each said as a finding — and the
/// outcome they decide, if they decide one:
///
/// - its validation recorded failing: `failed` (`validation_failed`), nothing of it pushed;
/// - origin holds its branch and its push or its validation was recorded passing: `succeeded`,
///   with the branch at the commit origin holds, which a delivery opens like any other run's;
/// - origin holds no such branch and no push was recorded: `failed` (`not_delivered`), its
///   worktree keeping whatever it did;
/// - anything else (origin cannot be asked, or holds a branch nothing of the run vouches for):
///   no outcome; it stays of unknown outcome with what was found said.
///
/// Nothing is run again: the evidence is read, never made.
pub(crate) fn reconcile_run(
    ctx: &Context,
    run: &crate::execution::Execution,
) -> (
    Vec<crate::execution::ExecutionDiagnostic>,
    Option<crate::execution::EventPayload>,
) {
    use crate::execution::{EventPayload, ExecutionDiagnostic, ExecutionError};
    let store = ctx.executions.store();
    let mut kept = Vec::new();
    let mut cursor = 0;
    while let Some(page) = store.events(&run.id, cursor, 1_000) {
        if page.events.is_empty() {
            break;
        }
        cursor = page.last_sequence;
        kept.extend(page.events);
        if !page.more {
            break;
        }
    }
    let step = |name: &str| {
        kept.iter().rev().find_map(|e| match &e.payload {
            EventPayload::StepCompleted {
                name: n,
                ok,
                detail,
            } if n == name => Some((*ok, detail.clone().unwrap_or_default())),
            _ => None,
        })
    };
    let say = |summary: String| ExecutionDiagnostic {
        severity: crate::model::Severity::Info,
        code: "reconciled".into(),
        summary,
        detail: None,
        suggestion: None,
    };
    let field = |k: &str| {
        run.input
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let branch = field("branch");
    let (pushed, validated) = (step("push"), step("validation"));
    let root = Path::new(&ctx.index.repository.root);
    let origin = remote_branch(root, &branch);
    let delivery = store
        .list(None, Some("devtask.deliver"), usize::MAX)
        .into_iter()
        .find(|d| d.input.get("execution").and_then(Value::as_str) == Some(run.id.as_str()));
    let recorded = |what: &str, step: &Option<(bool, String)>| match step {
        Some((ok, detail)) => format!(
            "the kept events record its {what} {}: {detail}",
            if *ok { "passing" } else { "failing" }
        ),
        None => format!("the kept events record no {what}"),
    };
    let mut found = vec![
        say(recorded("validation", &validated)),
        say(recorded("push", &pushed)),
        say(match &origin {
            Ok(Some(commit)) => format!("origin holds {branch} at {commit}"),
            Ok(None) => format!("origin holds no branch {branch}"),
            Err(why) => format!("origin could not be asked about {branch}: {why}"),
        }),
    ];
    found.push(say(match &delivery {
        Some(d) => format!(
            "a delivery of this run is held here: {} ({})",
            d.id,
            d.state.as_str()
        ),
        None => "no delivery of this run is held here".into(),
    }));
    let failed = |code: &str, message: String| EventPayload::Failed {
        error: ExecutionError {
            code: code.into(),
            message,
            suggestion: Some("implement it again: a new attempt starts under its own key".into()),
            correlation_id: run.id.to_string(),
        },
    };
    let vouched = |step: &Option<(bool, String)>| step.as_ref().is_some_and(|(ok, _)| *ok);
    let outcome = match (&validated, &origin) {
        (Some((false, detail)), _) => Some(failed(
            "validation_failed",
            format!("reconciled from its kept events: its validation failed ({detail}), so it pushed nothing"),
        )),
        (_, Ok(Some(commit))) if vouched(&validated) || vouched(&pushed) => {
            let report = RunReport {
                issue: field("issue"),
                worker: field("worker"),
                worktree: field("worktree"),
                ended: format!(
                    "reconciled from evidence: origin holds {branch} at {commit}, which its kept events vouch for"
                ),
                elapsed_ms: 0,
                usage: None,
                evidence: Vec::new(),
                pushed: Some(crate::worker::Pushed {
                    remote: "origin".into(),
                    branch: branch.clone(),
                    commit: commit.clone(),
                }),
            };
            Some(EventPayload::Completed {
                output: serde_json::to_value(report).unwrap_or(Value::Null),
            })
        }
        (_, Ok(None)) if !vouched(&pushed) => Some(failed(
            "not_delivered",
            format!("reconciled from evidence: origin holds no branch {branch} and no push was kept, so the run did not deliver its work; its worktree keeps whatever it did"),
        )),
        _ => None,
    };
    (found, outcome)
}

// ---------------------------------------------------------------- devtask.deliver (I4881)

/// The input of `devtask.deliver`: the run whose pushed branch becomes a pull request.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::DeliverInput;
/// let i: DeliverInput = serde_json::from_str(r#"{"execution":"e1"}"#).unwrap();
/// assert_eq!((i.execution.as_str(), i.base), ("e1", None));
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "DeliverInput")]
#[serde(deny_unknown_fields)]
pub struct DeliverInput {
    /// The `devtask.run` execution that succeeded with its branch pushed.
    pub execution: String,
    /// The branch the pull request asks to merge into; the forge's default branch as the
    /// repository's `origin/HEAD` names it when absent, else `master`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

impl BenchmarkCases for DeliverInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        // waived: a delivery opens a pull request on a forge
        Vec::new()
    }
}

/// What a delivery did: the pull request it opened, and that nothing was merged.
///
/// ```
/// use majordomus_cli::capability::builtin::devtask::DeliveryReport;
/// let r = DeliveryReport { issue: "I1".into(), branch: "feature/I1-x".into(), base: "master".into(),
///     number: 7, url: "https://forge/pull/7".into(), merged: false };
/// assert_eq!(serde_json::to_value(&r).unwrap()["merged"], false);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PullRequestDelivery")]
pub struct DeliveryReport {
    /// The issue.
    pub issue: String,
    /// The pushed branch.
    pub branch: String,
    /// The branch it asks to merge into.
    pub base: String,
    /// The pull request's number on the forge.
    pub number: u64,
    /// Its page.
    pub url: String,
    /// Always `false`: a delivery opens a pull request and merges nothing.
    pub merged: bool,
}

/// Where a delivery opens its pull request, and with which credential: the node's own.
pub(crate) struct Forge {
    /// The API's base URL.
    pub(crate) api: String,
    /// `owner/name`.
    pub(crate) repository: String,
    /// The credential, from the node's environment; never written anywhere.
    pub(crate) token: String,
}

impl Forge {
    /// The forge of the repository at `root`, from this node's environment: the API at
    /// `MAJORDOMUS_FORGE_API` (GitHub's when unset), the repository at
    /// `MAJORDOMUS_FORGE_REPOSITORY` or as `origin`'s URL names it, and the first credential of
    /// `MAJORDOMUS_FORGE_TOKEN`, `GH_TOKEN`, `GITHUB_TOKEN`.
    pub(crate) fn of(root: &Path, env: &dyn Fn(&str) -> Option<String>) -> Result<Forge, String> {
        let set = |k: &str| env(k).filter(|v| !v.trim().is_empty());
        let token = ["MAJORDOMUS_FORGE_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"]
            .iter()
            .find_map(|k| set(k))
            .ok_or("no_credential: this node's environment holds no forge credential (MAJORDOMUS_FORGE_TOKEN, GH_TOKEN or GITHUB_TOKEN); nothing was opened")?;
        let repository = match set("MAJORDOMUS_FORGE_REPOSITORY") {
            Some(r) => r,
            None => {
                let url = git_line(root, &["remote", "get-url", "origin"]).unwrap_or_default();
                repository_of_url(&url).ok_or_else(|| {
                    format!("no_forge: origin's URL names no owner/name repository ({}); set MAJORDOMUS_FORGE_REPOSITORY", if url.is_empty() { "no origin" } else { "unrecognised" })
                })?
            }
        };
        Ok(Forge {
            api: set("MAJORDOMUS_FORGE_API").unwrap_or_else(|| "https://api.github.com".into()),
            repository,
            token,
        })
    }
}

/// The first line git prints for `args` in `root`, when it succeeds.
fn git_line(root: &Path, args: &[&str]) -> Option<String> {
    std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|l| !l.is_empty())
}

/// `owner/name` of a forge URL: `git@host:owner/name.git`, `https://host/owner/name(.git)`.
fn repository_of_url(url: &str) -> Option<String> {
    let path = url
        .trim()
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .rsplit_once(':')
        .map(|(_, p)| p)?;
    let parts: Vec<&str> = path.trim_start_matches('/').rsplit('/').take(2).collect();
    (parts.len() == 2 && parts.iter().all(|p| !p.is_empty() && !p.contains('@')))
        .then(|| format!("{}/{}", parts[1], parts[0]))
}

fn devtask_deliver(ctx: &Context, input: DeliverInput) -> Result<DeliveryReport, CapabilityError> {
    let root = Path::new(&ctx.index.repository.root);
    let forge = Forge::of(root, &|k| std::env::var(k).ok()).map_err(CapabilityError::Refused)?;
    deliver(ctx, &input, &forge)
}

/// Open the pull request of a succeeded run's pushed branch on `forge`, as a draft. Refused
/// when the run is not one that pushed its branch, and when the forge does not answer 201;
/// the credential appears in no answer.
fn deliver(
    ctx: &Context,
    input: &DeliverInput,
    forge: &Forge,
) -> Result<DeliveryReport, CapabilityError> {
    let id = crate::execution::ExecutionId::parse(&input.execution).ok_or_else(|| {
        CapabilityError::InvalidInput(format!("{} is not an execution id", input.execution))
    })?;
    let run = ctx.executions.store().get(&id).ok_or_else(|| {
        CapabilityError::NotFound(format!("{id} is not an execution of this server"))
    })?;
    let report: Option<RunReport> = (run.capability == RUN
        && run.state == crate::execution::ExecutionState::Succeeded)
        .then(|| run.output.clone())
        .flatten()
        .and_then(|o| serde_json::from_value(o).ok());
    let Some((report, pushed)) = report.and_then(|r| r.pushed.clone().map(|p| (r, p))) else {
        return Err(CapabilityError::Refused(format!(
            "not_delivered: {id} is not a {RUN} that succeeded with its branch pushed ({}); nothing was opened",
            run.state.as_str()
        )));
    };
    let root = Path::new(&ctx.index.repository.root);
    let base = input.base.clone().unwrap_or_else(|| {
        git_line(
            root,
            &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
        )
        .and_then(|r| r.strip_prefix("origin/").map(str::to_string))
        .unwrap_or_else(|| "master".into())
    });
    let title = record(&ctx.index, ISSUE, &report.issue)
        .and_then(|(_, m)| m.get("title").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let body = serde_json::json!({
        "title": format!("{}: {title}", report.issue),
        "head": pushed.branch,
        "base": base,
        "draft": true,
        "body": format!(
            "Implements {} (execution {id}).\n\nValidated in its worktree at {}:\n{}\n\nOpened by devtask.deliver; nothing is merged by it.",
            report.issue,
            pushed.commit,
            report
                .evidence
                .iter()
                .map(|c| format!("- `{}` exited {}", c.command, c.exit.map_or("-".to_string(), |e| e.to_string())))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    })
    .to_string();
    let auth = format!("Bearer {}", forge.token);
    let path = format!("/repos/{}/pulls", forge.repository);
    let secrets = [forge.token.clone()];
    let bound = crate::mcp::bridge::ReplyBound {
        bytes: 1 << 20,
        idle: std::time::Duration::from_secs(30),
        within: std::time::Duration::from_secs(60),
    };
    ctx.progress.step(
        "deliver",
        &format!("open a pull request of {} into {base}", pushed.branch),
    );
    let reply = crate::mcp::bridge::request_json_within(
        &forge.api,
        "POST",
        &path,
        &[
            ("Authorization", auth.as_str()),
            ("Accept", "application/vnd.github+json"),
            ("Content-Type", "application/json"),
            ("User-Agent", "majordomus"),
        ],
        Some(&body),
        bound,
    )
    .map_err(|e| {
        CapabilityError::Refused(crate::worker::scrub(
            &format!("forge: {}{path}: {e}; nothing was opened", forge.api),
            &secrets,
        ))
    })?;
    let opened: Option<(u64, String)> = (reply.status == 201)
        .then(|| serde_json::from_str::<Value>(&reply.body).ok())
        .flatten()
        .and_then(|v| {
            v.get("number").and_then(Value::as_u64).zip(
                v.get("html_url")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            )
        });
    // 422: the forge holds a pull request of this head already, as when a delivery is asked
    // twice; that pull request is the delivery
    let opened = opened.or_else(|| {
        (reply.status == 422)
            .then(|| open_pull_of(forge, &pushed.branch, bound))
            .flatten()
    });
    let Some((number, url)) = opened else {
        let why = crate::worker::scrub(
            &format!(
                "forge: {path} answered {}, not a pull request",
                reply.status
            ),
            &secrets,
        );
        ctx.progress.step_done("deliver", false, Some(why.clone()));
        return Err(CapabilityError::Refused(why));
    };
    ctx.progress
        .step_done("deliver", true, Some(format!("#{number} {url}")));
    Ok(DeliveryReport {
        issue: report.issue,
        branch: pushed.branch,
        base,
        number,
        url,
        merged: false,
    })
}

/// The open pull request of `branch` on `forge`, as its number and page, when the forge
/// lists one: what a delivery the forge refused with 422 answers, so that delivering a run
/// twice opens one pull request and reports it both times.
fn open_pull_of(
    forge: &Forge,
    branch: &str,
    bound: crate::mcp::bridge::ReplyBound,
) -> Option<(u64, String)> {
    let owner = forge.repository.split('/').next().unwrap_or_default();
    let path = format!(
        "/repos/{}/pulls?state=open&head={}",
        forge.repository,
        crate::http::router::percent_encode(&format!("{owner}:{branch}"))
    );
    let auth = format!("Bearer {}", forge.token);
    let reply = crate::mcp::bridge::request_json_within(
        &forge.api,
        "GET",
        &path,
        &[
            ("Authorization", auth.as_str()),
            ("Accept", "application/vnd.github+json"),
            ("User-Agent", "majordomus"),
        ],
        None,
        bound,
    )
    .ok()
    .filter(|r| r.status == 200)?;
    let listed: Value = serde_json::from_str(&reply.body).ok()?;
    let first = listed.as_array()?.first()?;
    first.get("number").and_then(Value::as_u64).zip(
        first
            .get("html_url")
            .and_then(Value::as_str)
            .map(str::to_string),
    )
}

// ---------------------------------------------------------------- the module

/// The `devtask` module: the canonical development task, composed from derivations that
/// already exist.
pub fn module() -> ModuleDescriptor {
    module! {
        id: "devtask",
        title: "Executable development scopes",
        description: "An issue and a milestone read as work to be done rather than as metadata: what a person authored, where the plan graph puts it, what happened to it locally, where its external projection stands, and whether a worker may start it — with the origin of every value on the value. Nothing here is a second project model: the records are the canonical ones, the status and the graph are `plan`'s, the branches and commits are `trace`'s, the readiness vocabulary refines three canonical statuses without replacing any, and the projection onto GitHub stays `scripts/github-sync`'s. The two readers write nothing, which is what makes a user-authored GitHub value safe from them; `devtask.implement` writes only through the capabilities it composes (`worktree.create`, `executions.start`), and `devtask.run` is the run it starts.",
        stability: Stability::BehaviorallyVerified,
        capabilities: [
            capability! {
                id: "devtask.issue",
                title: "One issue as an executable development task",
                description: "Identity, title, intent, status, milestone, acceptance criteria, dependencies, blockers, the commits its own evidence names and the commits git found, its branches, the sessions that worked on it, its readiness and everything wrong with its records — each field carrying whether a person authored it (`explicit`), a machine worked it out by a rule that cannot be wrong (`derived`), a machine worked it out by a rule that can (`inferred`, with the rule stated), or it is not available at all (`unknown`, with the reason). A key the record does not carry is `unknown`, never an empty string: `objective: \"\"` and a record with no objective are the same string and different facts. An id the model does not declare is answered, not refused. `git: false` answers from the records alone, which is what a comparison across machines wants.",
                input: DevTaskInput,
                output: DevTask,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_devtask"),
                    http: get("/api/v1/devtask/issue"),
                    cli: Some(CliExposure { path: vec!["devtask".into(), "issue".into()] }),
                },
                tags: ["devtask", "plan", "issue", "provenance", "readiness", "git"],
                cache: CachePolicy::Disabled,
                handler: devtask_issue,
            },
            capability! {
                id: "devtask.milestone",
                title: "One milestone as an executable dependency graph",
                description: "Every issue of the milestone as a node with its readiness, its wave and what waits on it; every dependency edge with at least one end inside, the crossing ones marked; the issues partitioned into ready, blocked, waiting, active, review, completion-blocked, complete and cancelled; the critical blockers ordered by how much unfinished work each holds back; the startable work partitioned into subsets that may genuinely run at the same time — same wave, each parallel-safe, no two sharing a scope path — with each serialisation naming the path that caused it; every dependency cycle as its strongly connected component; and every finding about the milestone or its issues. A pure function of the canonical records: no git, no clock, no network, every list in canonical order, so two runs on two machines produce the same bytes. A work surface reading this derives nothing itself.",
                input: DevMilestoneInput,
                output: MilestoneGraph,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_devtask_milestone"),
                    http: get("/api/v1/devtask/milestone"),
                    cli: Some(CliExposure { path: vec!["devtask".into(), "milestone".into()] }),
                },
                tags: ["devtask", "plan", "milestone", "graph", "readiness", "provenance"],
                cache: CachePolicy::Disabled,
                handler: devtask_milestone,
            },
            capability! {
                id: "devtask.implement",
                kind: CapabilityKind::Command,
                title: "Implement an issue: readiness, preflight, claim, worktree and one run",
                description: "Take one issue as one request (I4003): a key that already started an execution for it answers that execution (`deduplicated`) and creates nothing; otherwise the issue's readiness as `devtask.issue` derives it (refused `not_ready` with the reason and the blockers), `intents.preflight` (refused `invalid_intent` with its refusal), whether the issue's exclusive mesh claim would be admitted now (refused `claim_conflict` naming each holder), the worker — the attached MCP peer that asked; with none, one execution of `devtask.run` is held `queued` under the key with a diagnostic saying why, no worktree is made and no claim taken, and the answer is `queued` — then `worktree.create` on `feature/<id>-<slug>` and `executions.start` of `devtask.run` for the issue under the key (default `implement-<issue>`), whose execution takes the issue's claim before it runs (I4004). A refusal creates nothing. Requests under one key are answered one at a time, so two sent at once are one execution. The answer is the standing, every step with what it found, the branch, the worktree, the worker and the execution with its links.",
                input: ImplementInput,
                output: ImplementAnswer,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_devtask_implement"),
                    http: post("/api/v1/devtask/implement"),
                    cli: None,
                },
                tags: ["devtask", "issue", "executions", "worktree", "mesh", "intent"],
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::TransientState },
                handler: devtask_implement,
            }
            // it creates a worktree and starts an execution: a write, asked before it runs
            .writes_repository(),
            capability! {
                id: "devtask.run",
                kind: CapabilityKind::Command,
                title: "A worker's run on an issue's worktree",
                description: "The execution `devtask.implement` starts, and nothing else: the run handed to the attached peer that asked, in the issue's worktree, under the issue's mesh claim. It lasts while that peer stays attached — the same position id, attached at the same instant — and ends `succeeded` when it detaches, `cancelled` when asked to stop, and `failed` on its deadline; refused when the worker is not attached when it starts. What the worker did is in the worktree and is verified by what verifies a branch, never by this. Reachable only through `executions.start`: it declares no route, tool or command of its own.",
                input: RunInput,
                output: RunReport,
                stability: Stability::Experimental,
                exposure: Exposure { mcp: None, http: None, cli: None },
                tags: ["devtask", "issue", "executions", "worker"],
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::TransientState },
                handler: devtask_run,
            }
            .cancellable(),
            capability! {
                id: "devtask.start",
                kind: CapabilityKind::Command,
                title: "Implement an issue, a milestone or an intent: a preview, the server's confirmation, then one execution each",
                description: "What a page's Implement action asks (I4880). Without `confirmation` the answer is a preview and nothing starts: the issues the work admits now — one issue when its readiness allows it; for a milestone the first set of its waves that may run at once, as `devtask.milestone` partitions them; for an intent that, milestone by milestone, with no two admitted issues sharing a scope path — each under the idempotency key it would start with (`implement-<issue>` unless an issue's request names one), every issue it leaves with why, the effect, and a confirmation this server issued for exactly that subject, those issues and those keys, standing five minutes. Only a request carrying that confirmation starts, through `devtask.implement` for each admitted issue, one execution each; a confirmation this server did not issue, that expired, or that was issued for another subject, issue or key is refused `unconfirmed` with the reason, and nothing starts. A repeated confirmed start, a double click or a second tab, is answered the executions the keys already started. A start writes the repository: no remote caller and no other origin is admitted (ADR 0126).",
                input: WorkStartInput,
                output: WorkStartAnswer,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_devtask_start"),
                    http: post("/api/v1/devtask/start"),
                    cli: None,
                },
                tags: ["devtask", "issue", "milestone", "intent", "executions", "ui"],
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::TransientState },
                handler: devtask_start,
            }
            // it starts devtask.implement, which writes: asked before it runs, local only
            .writes_repository(),
            capability! {
                id: "devtask.deliver",
                kind: CapabilityKind::Command,
                title: "Open the pull request of a run's pushed branch",
                description: "The delivery a page offers once a `devtask.run` succeeded with its branch pushed (I4881; ADR 0225 decision 6, done is not delivered): one draft pull request of that branch on the repository's forge, into `base` (the forge's default branch when absent), naming the issue and the validation the run recorded as evidence. The forge is this node's: `MAJORDOMUS_FORGE_API` (GitHub's API when unset), `MAJORDOMUS_FORGE_REPOSITORY` or `origin`'s owner/name, and the credential from `MAJORDOMUS_FORGE_TOKEN`, `GH_TOKEN` or `GITHUB_TOKEN`, which appears in no input, event or answer. Refused `not_delivered` for a run that did not push, `no_credential` without a credential, and with the forge's status when it does not answer 201. Nothing is merged. Reachable only through `executions.start`.",
                input: DeliverInput,
                output: DeliveryReport,
                stability: Stability::Experimental,
                exposure: Exposure { mcp: None, http: None, cli: None },
                tags: ["devtask", "issue", "executions", "forge", "delivery"],
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::TransientState },
                handler: devtask_deliver,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devtask::{FieldProvenance, TaskReadiness};

    /// The declaration is the only place these names exist; every projection derives from
    /// it. This is the assertion a refactor that dropped an exposure would fail.
    #[test]
    fn the_declaration_yields_the_projections_it_claims() {
        let m = module();
        assert_eq!(m.id.as_str(), "devtask");
        type Expected<'a> = (
            &'a str,
            Option<&'a str>,
            Option<&'a str>,
            Option<&'a [&'a str]>,
        );
        let expected: &[Expected] = &[
            (
                "devtask.issue",
                Some("majordomus_devtask"),
                Some("/api/v1/devtask/issue"),
                Some(&["devtask", "issue"]),
            ),
            (
                "devtask.milestone",
                Some("majordomus_devtask_milestone"),
                Some("/api/v1/devtask/milestone"),
                Some(&["devtask", "milestone"]),
            ),
            (
                "devtask.implement",
                Some("majordomus_devtask_implement"),
                Some("/api/v1/devtask/implement"),
                None,
            ),
            // reachable only through executions.start
            ("devtask.run", None, None, None),
            (
                "devtask.start",
                Some("majordomus_devtask_start"),
                Some("/api/v1/devtask/start"),
                None,
            ),
            // reachable only through executions.start
            ("devtask.deliver", None, None, None),
        ];
        let ids: Vec<&str> = m
            .capabilities
            .iter()
            .map(|e| e.capability.id.as_str())
            .collect();
        let want: Vec<&str> = expected.iter().map(|(id, _, _, _)| *id).collect();
        assert_eq!(ids, want);
        for (executable, (id, tool, path, cli)) in m.capabilities.iter().zip(expected) {
            let exposure = &executable.capability.exposure;
            assert_eq!(
                exposure.mcp.as_ref().and_then(|m| m.tool.as_deref()),
                *tool,
                "{id} lost or renamed its MCP tool"
            );
            assert_eq!(
                exposure.http.as_ref().map(|h| h.path.as_str()),
                *path,
                "{id} lost or renamed its HTTP route"
            );
            assert_eq!(
                exposure.cli.as_ref().map(|c| c.path.clone()),
                cli.map(|c| c.iter().map(|s| (*s).to_string()).collect::<Vec<String>>()),
                "{id} lost or renamed its command"
            );
        }
    }

    /// The readers are queries: a development task is derived, and one that wrote anything
    /// would be the second store of truth this module exists to avoid. `devtask.implement`
    /// writes, through what it composes, and says so; `devtask.run` stops when asked. None
    /// of them caches: the records and the history change outside this process.
    #[test]
    fn the_readers_are_queries_the_implementation_writes_and_nothing_caches() {
        for e in module().capabilities {
            let c = &e.capability;
            assert!(!c.cache.is_enabled(), "{} caches", c.id);
            match c.id.as_str() {
                "devtask.issue" | "devtask.milestone" => {
                    assert!(c.kind.is_read_only(), "{} writes", c.id)
                }
                "devtask.implement" | "devtask.start" => {
                    assert!(!c.kind.is_read_only());
                    assert_eq!(
                        c.execution.effect,
                        crate::capability::model::Effect::RepositoryMutation
                    );
                }
                "devtask.run" => {
                    assert!(!c.kind.is_read_only());
                    assert!(c.execution.cancellable, "a run stops when asked");
                }
                "devtask.deliver" => {
                    assert!(!c.kind.is_read_only());
                    assert!(!c.execution.cancellable, "a pull request is opened or not");
                }
                other => panic!("an undeclared capability {other}"),
            }
        }
    }

    /// The one property that makes this a composition rather than a parallel registry: for
    /// every issue of this repository, the task's status *is* the plan's status, and its
    /// readiness names that same status back.
    #[test]
    fn the_status_never_disagrees_with_the_plan() {
        let repo = crate::synthetic::SyntheticRepository::small().expect("synthetic repository");
        let index = repo.index().expect("index");
        let plan = Plan::build(&index);
        for issue in &plan.issues {
            let record = record(&index, ISSUE, &issue.id)
                .map(|(path, metadata)| RecordRef { path, metadata });
            let model = DevTaskModel {
                plan: &plan,
                record,
                trace: None,
                sessions: Vec::new(),
                repository: repository_of(&plan),
            };
            let task = DevTask::build(&model, &issue.id);
            assert_eq!(
                task.position.status.text(),
                issue.status,
                "{} disagrees with the plan",
                issue.id
            );
            assert_eq!(
                task.readiness.canonical_status, issue.status,
                "{} readiness names a status the plan did not derive",
                issue.id
            );
            assert_eq!(task.position.status.provenance, FieldProvenance::Derived);
            assert!(task.is_consistent());
        }
    }

    /// An id nothing declares is answered rather than refused, and the answer cannot be
    /// mistaken for an issue nobody has started.
    #[test]
    fn an_id_the_model_does_not_have_is_answered_with_undeclared() {
        let repo = crate::synthetic::SyntheticRepository::small().expect("synthetic repository");
        let index = repo.index().expect("index");
        let plan = Plan::build(&index);
        let model = DevTaskModel {
            plan: &plan,
            record: None,
            trace: None,
            sessions: Vec::new(),
            repository: repository_of(&plan),
        };
        let task = DevTask::build(&model, "I9999");
        assert!(!task.declared);
        assert_eq!(task.readiness.state, TaskReadiness::Undeclared);
        assert!(!task.readiness.startable);
    }

    /// The milestone graph partitions its own nodes, whatever the repository holds: an
    /// issue is in exactly one readiness bucket and every bucket names a node.
    #[test]
    fn every_milestone_of_this_repository_is_partitioned() {
        let repo = crate::synthetic::SyntheticRepository::small().expect("synthetic repository");
        let index = repo.index().expect("index");
        let plan = Plan::build(&index);
        for m in &plan.milestones {
            let record = record(&index, MILESTONE, &m.id)
                .map(|(path, metadata)| RecordRef { path, metadata });
            let g = MilestoneGraph::build(&plan, &m.id, record);
            assert!(g.is_partitioned(), "{} is not partitioned", m.id);
            assert!(g.is_consistent(), "{} has an inconsistent field", m.id);
            assert_eq!(
                g.status.text(),
                m.status,
                "{} disagrees with the plan",
                m.id
            );
        }
    }

    // ------------------------------------------------------------ devtask.implement (I4003)

    use crate::execution::{ClaimStanding, ExecutionState};
    use crate::mesh::journal::{ClaimMode, SessionInfo};
    use crate::peers::Transport;
    use std::sync::{Arc, Mutex};

    /// The planned synthetic repository with one commit, so that a worktree can be made of
    /// it, and `extra` records written before its index is read.
    fn planned_with(extra: &[(&str, &str)]) -> crate::synthetic::SyntheticRepository {
        let repo = crate::synthetic::SyntheticRepository::planned();
        for (rel, body) in extra {
            let path = repo.root().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        let git = |args: &[&str]| {
            assert!(std::process::Command::new("git")
                .arg("-C")
                .arg(repo.root())
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false"
                ])
                .args(args)
                .status()
                .unwrap()
                .success());
        };
        git(&["add", "-A"]);
        git(&["commit", "-qm", "fixture", "--no-verify"]);
        repo
    }

    fn request(issue: &str, key: Option<&str>) -> ImplementInput {
        ImplementInput {
            issue: issue.into(),
            idempotency_key: key.map(str::to_string),
            deadline_minutes: None,
            again: false,
        }
    }

    /// A context whose call came from a peer attached to its board, and that peer.
    fn as_worker(ctx: &Arc<Context>) -> (Context, crate::peers::Peer) {
        let id = ctx.peers.attach(Transport::Http);
        let mut c = (**ctx).clone();
        c.caller = Some(id.clone());
        let peer = ctx.peers.get(&id).unwrap();
        (c, peer)
    }

    fn until(
        ctx: &Context,
        id: &crate::execution::ExecutionId,
        want: ExecutionState,
    ) -> crate::execution::Execution {
        for _ in 0..300 {
            let now = ctx.executions.store().get(id).unwrap();
            if now.state == want {
                return now;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!(
            "{id} never reached {want:?}: {:?}",
            ctx.executions.store().get(id)
        );
    }

    fn worktrees_beside(repo: &crate::synthetic::SyntheticRepository) -> std::path::PathBuf {
        crate::worktree::path::container_root(repo.root()).expect("a fixture's worktree container")
    }

    #[test]
    fn the_default_key_is_the_issues_and_only_holds_what_a_key_may() {
        assert_eq!(default_key("I4003"), "implement-I4003");
        assert_eq!(default_key("#184"), "implement--184");
        assert!(IdempotencyKey::parse(&default_key("a b/c#d")).is_ok());
    }

    #[test]
    fn the_branch_is_the_issues_and_a_missing_slug_is_its_id() {
        assert_eq!(branch_of("I1", "do-it"), "feature/I1-do-it");
        assert_eq!(branch_of("I1", "  "), "feature/I1-i1");
    }

    #[test]
    fn the_worker_is_the_attached_peer_that_asked_and_nobody_else() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        // plain HTTP or the command line: nobody asked
        let none = worker_of(&ctx).unwrap_err();
        assert!(none.starts_with("no worker is attached"), "{none}");
        // another peer attached elsewhere on the board is not pushed the work
        let _bystander = ctx.peers.attach(Transport::Http);
        assert!(worker_of(&ctx).is_err());
        let (c, peer) = as_worker(&ctx);
        assert_eq!(worker_of(&c).unwrap().id, peer.id);
        // gone from the board: no longer a worker
        ctx.peers.detach(&peer.id);
        let gone = worker_of(&c).unwrap_err();
        assert!(gone.contains(peer.id.as_str()), "{gone}");
    }

    #[test]
    fn an_issue_the_plan_does_not_hold_or_a_bad_key_is_refused_before_anything() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        assert!(matches!(
            implement(
                &ctx,
                &request("I9999", None),
                Err("x".into()),
                &roomy(),
                Default::default()
            ),
            Err(CapabilityError::NotFound(_))
        ));
        assert!(matches!(
            implement(
                &ctx,
                &request("I0001", Some("a/b")),
                Err("x".into()),
                &roomy(),
                Default::default()
            ),
            Err(CapabilityError::InvalidInput(_))
        ));
        assert!(ctx.executions.store().is_empty());
    }

    #[test]
    fn an_issue_that_is_not_ready_is_refused_with_its_blockers_and_nothing_is_created() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let (c, _) = as_worker(&ctx);
        // I0002 waits on I0001
        match implement(
            &c,
            &request("I0002", None),
            worker_of(&c),
            &roomy(),
            Default::default(),
        ) {
            Err(CapabilityError::Refused(m)) => {
                assert!(m.starts_with("not_ready: I0002"), "{m}");
                assert!(m.contains("I0001"), "the blocker is named: {m}");
            }
            other => panic!("{other:?}"),
        }
        assert!(ctx.executions.store().is_empty());
        assert!(!worktrees_beside(&repo).exists(), "no worktree was made");
    }

    #[test]
    fn an_issue_whose_intent_is_invalid_is_refused_with_the_preflights_reason() {
        let repo = planned_with(&[(
            ".ai/repo/project/issues/I0020.yaml",
            "id: I0020\nmilestone: m-first\ntitle: Serves nothing real\nslug: nowhere\n\
             priority: p1\nprofile: implementation\nobjective: \"Serve a criterion nobody declared.\"\n\
             scope:\n  - elsewhere\nserves:\n  - nobody#nothing\nacceptance_criteria:\n  - done\n\
             validation:\n  - \"true\"\nevidence_required:\n  - proof\n",
        )]);
        let ctx = repo.context().unwrap();
        let (c, _) = as_worker(&ctx);
        match implement(
            &c,
            &request("I0020", None),
            worker_of(&c),
            &roomy(),
            Default::default(),
        ) {
            Err(CapabilityError::Refused(m)) => {
                assert!(m.starts_with("invalid_intent: I0020"), "{m}");
                assert!(
                    m.contains("nobody"),
                    "the preflight's reason is carried: {m}"
                );
            }
            other => panic!("{other:?}"),
        }
        assert!(ctx.executions.store().is_empty());
        assert!(!worktrees_beside(&repo).exists(), "no worktree was made");
    }

    #[test]
    fn an_overlapping_claim_is_refused_naming_its_holder_and_nothing_is_created() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let mesh = crate::mesh::testing::cooperation();
        crate::mesh::testing::attach(&ctx, Arc::clone(&mesh));
        // I0001's scope is `lib`; somebody else holds it
        let held = mesh
            .claim(
                &SessionInfo::named("somebody", "cli"),
                vec!["lib".into()],
                None,
                ClaimMode::Exclusive,
                None,
            )
            .unwrap();
        let (c, _) = as_worker(&ctx);
        match implement(
            &c,
            &request("I0001", None),
            worker_of(&c),
            &roomy(),
            Default::default(),
        ) {
            Err(CapabilityError::Refused(m)) => {
                assert!(m.starts_with("claim_conflict: I0001"), "{m}");
                assert!(m.contains("somebody") && m.contains(&held.key), "{m}");
            }
            other => panic!("{other:?}"),
        }
        assert!(ctx.executions.store().is_empty());
        assert!(!worktrees_beside(&repo).exists(), "no worktree was made");
    }

    #[test]
    fn with_no_worker_attached_one_run_is_held_queued_saying_why_and_nothing_else_is_made() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let answer = implement(
            &ctx,
            &request("I0001", None),
            worker_of(&ctx),
            &roomy(),
            Default::default(),
        )
        .unwrap();
        assert_eq!(answer.standing, ImplementStanding::Queued);
        assert!(answer
            .pending
            .as_deref()
            .unwrap()
            .starts_with("no worker is attached"));
        assert!(answer.worktree.is_none() && answer.worker.is_none());
        let steps: Vec<(&str, bool)> = answer
            .steps
            .iter()
            .map(|s| (s.step.as_str(), s.ok))
            .collect();
        assert_eq!(
            steps,
            [
                ("readiness", true),
                ("preflight", true),
                ("claim", true),
                ("placement", false),
                ("worker", false),
                ("execution", true)
            ]
        );
        assert!(
            answer
                .pending
                .as_deref()
                .unwrap()
                .contains("has not asked for work"),
            "{:?}",
            answer.pending
        );
        assert!(matches!(
            answer.placement,
            Some(crate::execution::placement::Placement::Refused { .. })
        ));
        let held = answer.execution.unwrap();
        assert!(!held.deduplicated);
        let execution = held.view.execution;
        assert_eq!(execution.capability, RUN);
        assert_eq!(execution.state, ExecutionState::Queued);
        assert_eq!(execution.input["branch"], "feature/I0001-work-I0001");
        assert_eq!(ctx.executions.store().len(), 1);
        assert_eq!(
            ctx.executions.queued(),
            0,
            "nothing waits for a worker of this engine"
        );
        // it says why, as a typed event of its own
        let events = ctx.executions.store().events(&execution.id, 0, 50).unwrap();
        let why = events
            .events
            .iter()
            .find_map(|e| match &e.payload {
                crate::execution::EventPayload::Diagnostic(d) => Some(d.clone()),
                _ => None,
            })
            .expect("a diagnostic says why it is queued");
        assert_eq!(why.code, "not_placed");
        assert!(
            why.summary.contains("no worker is attached"),
            "{}",
            why.summary
        );
        assert!(!worktrees_beside(&repo).exists(), "no worktree was made");

        // the same request again is that execution, as it stands
        let again = implement(
            &ctx,
            &request("I0001", None),
            worker_of(&ctx),
            &roomy(),
            Default::default(),
        )
        .unwrap();
        assert_eq!(again.standing, ImplementStanding::Deduplicated);
        assert_eq!(again.execution.unwrap().view.execution.id, execution.id);
        assert_eq!(ctx.executions.store().len(), 1);
        // another key for the same issue is answered its queued run: one run per issue
        let other = implement(
            &ctx,
            &request("I0001", Some("click-8")),
            worker_of(&ctx),
            &roomy(),
            Default::default(),
        )
        .unwrap();
        assert_eq!(other.standing, ImplementStanding::Deduplicated);
        assert_eq!(
            other.idempotency_key, "implement-I0001",
            "the key it is held under"
        );
        assert_eq!(other.execution.unwrap().view.execution.id, execution.id);
        assert_eq!(ctx.executions.store().len(), 1);
        // a peer that asked and left is no worker either: its request is held the same way
        let (c, peer) = as_worker(&ctx);
        ctx.peers.detach(&peer.id);
        let left = implement(
            &c,
            &request("I0003", Some("click-9")),
            worker_of(&c),
            &roomy(),
            Default::default(),
        )
        .unwrap();
        assert_eq!(left.standing, ImplementStanding::Queued);
        let actor = left.execution.unwrap().view.execution.actor;
        assert_eq!(actor.peer.as_deref(), Some(peer.id.as_str()));
    }

    /// Two requests under one key released together, as a double click or two tabs send
    /// them, are one execution (I4880; I4878, pull request 3248, planned the window between
    /// the key's lookup at step 1 and its record at step 7). The barrier is this test's own.
    #[test]
    fn two_requests_under_one_key_sent_at_once_are_one_execution() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        for round in 0..8 {
            let key = format!("together-{round}");
            let barrier = std::sync::Barrier::new(2);
            let answers: Vec<ImplementAnswer> = std::thread::scope(|scope| {
                let go = || {
                    barrier.wait();
                    implement(
                        &ctx,
                        &request("I0001", Some(key.as_str())),
                        worker_of(&ctx),
                        &roomy(),
                        Default::default(),
                    )
                    .unwrap()
                };
                let a = scope.spawn(go);
                let b = scope.spawn(go);
                vec![a.join().unwrap(), b.join().unwrap()]
            });
            let ids: Vec<String> = answers
                .iter()
                .map(|a| a.execution.clone().unwrap().view.execution.id.to_string())
                .collect();
            assert_eq!(ids[0], ids[1], "round {round}: two executions for one key");
            let count =
                |want: ImplementStanding| answers.iter().filter(|a| a.standing == want).count();
            assert_eq!(
                (
                    count(ImplementStanding::Queued),
                    count(ImplementStanding::Deduplicated)
                ),
                (1, 1),
                "round {round}: one recorded it, the other was answered it"
            );
            // an issue has one run at a time: this round's run ends before the next key asks
            let id = answers[0].execution.clone().unwrap().view.execution.id;
            ctx.executions.cancel(&id, "the test");
            until(&ctx, &id, ExecutionState::Cancelled);
        }
        assert_eq!(ctx.executions.store().len(), 8, "one execution per key");
    }

    /// A key that reads like an issue's gate is only a key: under it the issue's own request
    /// is answered rather than waiting on itself, and two requests whose keys name each
    /// other's issue both finish rather than each waiting on the other.
    #[test]
    fn a_key_that_names_an_issue_never_waits_on_an_issues_gate() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let ask = |issue: &'static str, key: &'static str| {
            let ctx = Arc::clone(&ctx);
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let answer = implement(
                    &ctx,
                    &request(issue, Some(key)),
                    worker_of(&ctx),
                    &roomy(),
                    Default::default(),
                );
                let _ = tx.send(answer.map(|a| a.standing));
            });
            rx
        };
        let within = std::time::Duration::from_secs(60);
        let own = ask("I0001", "issue:I0001")
            .recv_timeout(within)
            .expect("the request waited on its own gate");
        assert_eq!(own.unwrap(), ImplementStanding::Queued);
        for round in 0..8 {
            let a = ask("I0002", "issue:I0003");
            let b = ask("I0003", "issue:I0002");
            assert!(
                a.recv_timeout(within).is_ok(),
                "round {round}: the first request never finished"
            );
            assert!(
                b.recv_timeout(within).is_ok(),
                "round {round}: the second request never finished"
            );
        }
    }

    // ------------------------------------------------------------ devtask.start (I4880)

    fn work(kind: WorkKind, id: &str) -> WorkStartInput {
        WorkStartInput {
            kind,
            id: id.into(),
            idempotency_key: None,
            confirmation: None,
            again: false,
        }
    }

    fn confirmed(input: WorkStartInput, token: &str) -> WorkStartInput {
        WorkStartInput {
            confirmation: Some(token.to_string()),
            ..input
        }
    }

    #[test]
    fn a_preview_names_what_would_start_and_starts_nothing_and_only_its_confirmation_starts() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let preview = devtask_start(&ctx, work(WorkKind::Issue, "I0001")).unwrap();
        assert_eq!(preview.standing, StartStanding::Preview);
        assert_eq!(preview.title, "The work of I0001");
        assert_eq!(preview.effect, "repository_mutation");
        assert!(preview.does.contains("devtask.implement"));
        assert_eq!(
            preview.admitted,
            [AdmittedIssue {
                issue: "I0001".into(),
                title: "The work of I0001".into(),
                idempotency_key: "implement-I0001".into(),
                branch: "feature/I0001-work-I0001".into(),
            }]
        );
        assert!(preview.left.is_empty() && preview.started.is_empty());
        let token = preview.confirmation.clone().unwrap().token;
        assert!(
            ctx.executions.store().is_empty(),
            "a preview starts nothing"
        );

        // a forged confirmation, or one for another issue or key, starts nothing
        let forged = devtask_start(&ctx, confirmed(work(WorkKind::Issue, "I0001"), "nope"));
        match forged {
            Err(CapabilityError::Refused(m)) => {
                assert!(
                    m.starts_with("unconfirmed: this server did not issue"),
                    "{m}"
                )
            }
            other => panic!("{other:?}"),
        }
        let other_issue = devtask_start(&ctx, confirmed(work(WorkKind::Issue, "I0003"), &token));
        match other_issue {
            Err(CapabilityError::Refused(m)) => {
                assert!(m.contains("issued for issue:I0001"), "{m}")
            }
            other => panic!("{other:?}"),
        }
        let mut other_key = confirmed(work(WorkKind::Issue, "I0001"), &token);
        other_key.idempotency_key = Some("click-2".into());
        match devtask_start(&ctx, other_key) {
            Err(CapabilityError::Refused(m)) => assert!(m.contains("I0001 under click-2"), "{m}"),
            other => panic!("{other:?}"),
        }
        assert!(ctx.executions.store().is_empty());

        // the confirmation starts the one issue, and twice is once
        let first = devtask_start(&ctx, confirmed(work(WorkKind::Issue, "I0001"), &token)).unwrap();
        assert_eq!(first.standing, StartStanding::Started);
        assert!(first.confirmation.is_none());
        assert_eq!(first.started.len(), 1);
        assert_eq!(first.started[0].standing, ImplementStanding::Queued);
        let id = first.started[0]
            .execution
            .clone()
            .unwrap()
            .view
            .execution
            .id;
        let again = devtask_start(&ctx, confirmed(work(WorkKind::Issue, "I0001"), &token)).unwrap();
        assert_eq!(again.started[0].standing, ImplementStanding::Deduplicated);
        assert_eq!(
            again.started[0]
                .execution
                .clone()
                .unwrap()
                .view
                .execution
                .id,
            id
        );
        // a second tab's own preview and confirmation: the same key, the same execution
        let tab = devtask_start(&ctx, work(WorkKind::Issue, "I0001")).unwrap();
        let tab_token = tab.confirmation.unwrap().token;
        assert_ne!(tab_token, token);
        let second =
            devtask_start(&ctx, confirmed(work(WorkKind::Issue, "I0001"), &tab_token)).unwrap();
        assert_eq!(
            second.started[0]
                .execution
                .clone()
                .unwrap()
                .view
                .execution
                .id,
            id
        );
        assert_eq!(ctx.executions.store().len(), 1);
    }

    #[test]
    fn two_confirmed_starts_sent_at_once_answer_one_execution() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        // `grant`, not `token`: the rustdoc leak check reads `token = <identifier>` as a value
        let grant = devtask_start(&ctx, work(WorkKind::Issue, "I0001"))
            .unwrap()
            .confirmation
            .unwrap()
            .token;
        let barrier = std::sync::Barrier::new(2);
        let ids: Vec<String> = std::thread::scope(|scope| {
            let go = || {
                barrier.wait();
                let answer =
                    devtask_start(&ctx, confirmed(work(WorkKind::Issue, "I0001"), &grant)).unwrap();
                answer.started[0]
                    .execution
                    .clone()
                    .unwrap()
                    .view
                    .execution
                    .id
                    .to_string()
            };
            let a = scope.spawn(go);
            let b = scope.spawn(go);
            vec![a.join().unwrap(), b.join().unwrap()]
        });
        assert_eq!(ids[0], ids[1], "a double click started two executions");
        assert_eq!(ctx.executions.store().len(), 1);
    }

    #[test]
    fn an_issue_that_is_not_ready_is_left_with_why_and_given_no_confirmation() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let preview = devtask_start(&ctx, work(WorkKind::Issue, "I0002")).unwrap();
        assert!(preview.admitted.is_empty() && preview.confirmation.is_none());
        assert_eq!(preview.left.len(), 1);
        assert!(
            preview.left[0].why.starts_with("not_ready: "),
            "{:?}",
            preview.left
        );
        assert!(preview.left[0].why.contains("I0001"), "{:?}", preview.left);
        match devtask_start(&ctx, work(WorkKind::Issue, "I9999")) {
            Err(CapabilityError::NotFound(m)) => assert!(m.contains("I9999"), "{m}"),
            other => panic!("{other:?}"),
        }
        let mut bad_key = work(WorkKind::Issue, "I0001");
        bad_key.idempotency_key = Some("a/b".into());
        assert!(matches!(
            devtask_start(&ctx, bad_key),
            Err(CapabilityError::InvalidInput(_))
        ));
        let mut keyed = work(WorkKind::Milestone, "m-first");
        keyed.idempotency_key = Some("k".into());
        match devtask_start(&ctx, keyed) {
            Err(CapabilityError::InvalidInput(m)) => assert!(m.contains("only an issue"), "{m}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_milestone_starts_exactly_the_set_its_waves_admit_now_and_names_each_one_it_leaves() {
        let repo = planned_with(&[
            (
                ".ai/repo/project/issues/I0004.yaml",
                "id: I0004\nmilestone: m-first\ntitle: Alone\nslug: alone\npriority: p1\n\
                 profile: implementation\nparallel_safe: false\nobjective: \"Alone.\"\n\
                 scope:\n  - site\nacceptance_criteria:\n  - done\nvalidation:\n  - \"true\"\n\
                 evidence_required:\n  - proof\n",
            ),
            (
                ".ai/repo/project/issues/I0005.yaml",
                "id: I0005\nmilestone: m-first\ntitle: Finished\nslug: finished\npriority: p1\n\
                 profile: implementation\ncancelled: true\nobjective: \"Gone.\"\n\
                 scope:\n  - old\nacceptance_criteria:\n  - done\nvalidation:\n  - \"true\"\n\
                 evidence_required:\n  - proof\n",
            ),
        ]);
        let ctx = repo.context().unwrap();
        let preview = devtask_start(&ctx, work(WorkKind::Milestone, "m-first")).unwrap();
        assert_eq!(preview.title, "The milestone m-first");
        let admitted: Vec<&str> = preview.admitted.iter().map(|a| a.issue.as_str()).collect();
        assert_eq!(admitted, ["I0001"]);
        let left: std::collections::BTreeMap<&str, &str> = preview
            .left
            .iter()
            .map(|l| (l.issue.as_str(), l.why.as_str()))
            .collect();
        assert!(left["I0002"].contains("waits for I0001"), "{left:?}");
        assert_eq!(left["I0003"], "serialised behind I0001 on lib");
        assert!(
            left["I0004"].starts_with("startable, in a later set"),
            "{left:?}"
        );
        assert_eq!(left["I0005"], "cancelled");
        let token = preview.confirmation.unwrap().token;
        let started = devtask_start(
            &ctx,
            confirmed(work(WorkKind::Milestone, "m-first"), &token),
        )
        .unwrap();
        let issues: Vec<&str> = started.started.iter().map(|s| s.issue.as_str()).collect();
        assert_eq!(issues, ["I0001"], "exactly the admitted issues, each once");
        assert_eq!(ctx.executions.store().len(), 1);
        match devtask_start(&ctx, work(WorkKind::Milestone, "m-none")) {
            Err(CapabilityError::NotFound(m)) => assert!(m.contains("m-none"), "{m}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_intent_starts_what_its_milestones_admit_with_no_two_sharing_a_path() {
        let repo = planned_with(&[
            (
                ".ai/repo/project/milestones/m-third.yaml",
                "id: m-third\ntitle: The third\nslug: m-third\norder: 3\npriority: p1\n\
                 problem: \"P.\"\noutcome: \"O.\"\nacceptance_criteria:\n  - It is reached\n\
                 validation:\n  - \"true\"\nevidence_required:\n  - proof\n",
            ),
            (
                ".ai/repo/project/issues/I0031.yaml",
                "id: I0031\nmilestone: m-third\ntitle: Lib again\nslug: lib-again\npriority: p1\n\
                 profile: implementation\nobjective: \"Again.\"\nscope:\n  - lib/inner\n\
                 acceptance_criteria:\n  - done\nvalidation:\n  - \"true\"\n\
                 evidence_required:\n  - proof\n",
            ),
            (
                ".ai/repo/project/issues/I0032.yaml",
                "id: I0032\nmilestone: m-third\ntitle: Elsewhere\nslug: elsewhere\npriority: p1\n\
                 profile: implementation\nobjective: \"Else.\"\nscope:\n  - tools\n\
                 acceptance_criteria:\n  - done\nvalidation:\n  - \"true\"\n\
                 evidence_required:\n  - proof\n",
            ),
            (
                ".ai/repo/project/intents/probe.yaml",
                "id: probe\ntitle: The probe is true\nstatement: \"It becomes true.\"\n\
                 invariants:\n  - It stays true\nmilestones:\n  - m-first\n  - m-third\nsatisfaction:\n  - id: a\n\
                 \x20   criterion: It holds\n    evidence: test\n    ref: tests/x.rs\n",
            ),
        ]);
        // the synthetic layer discovers no intents until its sources say where they are
        let sources = repo.root().join(".ai/repo/knowledge/sources.yaml");
        let mut text = std::fs::read_to_string(&sources).unwrap();
        text.push_str(
            "  - id: intent\n    kind: intent\n    discovery: vcs\n    \
             pathspec: ':(glob).ai/repo/project/intents/*.yaml'\n    required: false\n",
        );
        std::fs::write(&sources, text).unwrap();
        let ctx = repo.context().unwrap();
        let preview = devtask_start(&ctx, work(WorkKind::Intent, "probe")).unwrap();
        assert_eq!(preview.title, "The probe is true");
        let admitted: Vec<&str> = preview.admitted.iter().map(|a| a.issue.as_str()).collect();
        assert_eq!(admitted, ["I0001", "I0032"], "{:?}", preview.left);
        let shared = preview.left.iter().find(|l| l.issue == "I0031").unwrap();
        assert_eq!(
            shared.why,
            "serialised behind I0001, admitted first, on lib/inner"
        );
        match devtask_start(&ctx, work(WorkKind::Intent, "nobody")) {
            Err(CapabilityError::NotFound(m)) => assert!(m.contains("nobody"), "{m}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_confirmed_start_names_an_issue_refused_on_the_way_and_starts_the_rest() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let mesh = crate::mesh::testing::cooperation();
        crate::mesh::testing::attach(&ctx, Arc::clone(&mesh));
        let grant = devtask_start(&ctx, work(WorkKind::Issue, "I0001"))
            .unwrap()
            .confirmation
            .unwrap()
            .token;
        // between the preview and the confirmation somebody claims the issue's scope
        mesh.claim(
            &SessionInfo::named("somebody", "cli"),
            vec!["lib".into()],
            None,
            ClaimMode::Exclusive,
            None,
        )
        .unwrap();
        let answer =
            devtask_start(&ctx, confirmed(work(WorkKind::Issue, "I0001"), &grant)).unwrap();
        assert!(answer.started.is_empty());
        assert!(
            answer.left[0].why.contains("claim_conflict"),
            "{:?}",
            answer.left
        );
        assert!(ctx.executions.store().is_empty());
    }

    #[test]
    fn a_ready_issue_starts_one_run_holding_its_claim_in_a_new_worktree_and_twice_is_once() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let mesh = crate::mesh::testing::cooperation();
        crate::mesh::testing::attach(&ctx, Arc::clone(&mesh));
        let (c, peer) = as_worker(&ctx);
        let first = implement(
            &c,
            &request("I0001", Some("click-1")),
            worker_of(&c),
            &roomy(),
            Default::default(),
        )
        .unwrap();
        assert_eq!(first.standing, ImplementStanding::Started);
        assert_eq!(first.branch, "feature/I0001-work-I0001");
        let steps: Vec<&str> = first.steps.iter().map(|s| s.step.as_str()).collect();
        assert_eq!(
            steps,
            [
                "readiness",
                "preflight",
                "claim",
                "placement",
                "worker",
                "worktree",
                "execution"
            ]
        );
        assert!(first.steps.iter().all(|s| s.ok));
        let worktree = first.worktree.clone().unwrap();
        assert!(
            std::path::Path::new(&worktree).join(".git").exists(),
            "a new worktree"
        );
        let execution = first.execution.clone().unwrap().view.execution;
        assert_eq!(execution.capability, RUN);
        let running = until(&c, &execution.id, ExecutionState::Running);
        let claim = running.issue_claim.unwrap();
        assert_eq!(
            claim.standing,
            ClaimStanding::Held,
            "the run holds the issue's claim"
        );
        assert_eq!(claim.scope, ["lib"]);

        // the same request again: the same execution, nothing new
        let again = implement(
            &c,
            &request("I0001", Some("click-1")),
            worker_of(&c),
            &roomy(),
            Default::default(),
        )
        .unwrap();
        assert_eq!(again.standing, ImplementStanding::Deduplicated);
        assert_eq!(again.execution.unwrap().view.execution.id, execution.id);
        assert_eq!(again.worktree.as_deref(), Some(worktree.as_str()));
        assert_eq!(ctx.executions.store().len(), 1);
        // the key, sent for another issue, is refused naming what it started
        match implement(
            &c,
            &request("I0003", Some("click-1")),
            worker_of(&c),
            &roomy(),
            Default::default(),
        ) {
            Err(CapabilityError::Conflict(m)) => assert!(m.contains(execution.id.as_str()), "{m}"),
            other => panic!("{other:?}"),
        }
        // a second worker asking for the issue while the first runs it is answered that run:
        // an issue has one run at a time, and nothing new is made
        let (other, _) = as_worker(&ctx);
        let second = implement(
            &other,
            &request("I0001", Some("click-2")),
            worker_of(&other),
            &roomy(),
            Default::default(),
        )
        .unwrap();
        assert_eq!(second.standing, ImplementStanding::Deduplicated);
        assert_eq!(second.idempotency_key, "click-1");
        assert_eq!(second.execution.unwrap().view.execution.id, execution.id);
        assert_eq!(ctx.executions.store().len(), 1);

        // the worker leaves: the run ends and gives its claim back
        ctx.peers.detach(&peer.id);
        let done = until(&c, &execution.id, ExecutionState::Succeeded);
        assert_eq!(done.issue_claim.unwrap().standing, ClaimStanding::Released);
        let _ = std::fs::remove_dir_all(worktrees_beside(&repo));
    }

    fn run_input(peer: &crate::peers::Peer) -> RunInput {
        RunInput {
            issue: "I0001".into(),
            branch: "feature/I0001-x".into(),
            worktree: "/nowhere".into(),
            worker: peer.id.as_str().to_string(),
            worker_attached_at: peer.connected_at.clone(),
            deadline_minutes: 1,
            adapter: None,
            node: None,
            bounds: None,
        }
    }

    /// The fixture worker adapter of test/fixtures/forge: never a provider.
    fn fixture_worker() -> String {
        std::fs::canonicalize(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/forge/worker.sh"),
        )
        .unwrap()
        .to_string_lossy()
        .into_owned()
    }

    /// This node, roomy and asking for work with the fixture adapter.
    fn adapting() -> Here {
        Here {
            adapter: Some(Ok(crate::worker::select(
                &fixture_worker(),
                &Default::default(),
            )
            .unwrap())),
            ..roomy()
        }
    }

    /// A local bare remote as the repository's `origin`, holding its trunk: the fixture forge.
    fn with_forge(repo: &crate::synthetic::SyntheticRepository) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let bare = dir.path().join("forge.git");
        let git = |cwd: &Path, args: &[&str]| {
            let out = std::process::Command::new("git")
                .current_dir(cwd)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(dir.path(), &["init", "-q", "--bare", "forge.git"]);
        git(
            repo.root(),
            &["remote", "add", "origin", bare.to_str().unwrap()],
        );
        git(
            repo.root(),
            &["push", "-q", "origin", "HEAD:refs/heads/master"],
        );
        dir
    }

    /// What the fixture forge holds at `rev`, or `None`.
    fn forge_has(forge: &tempfile::TempDir, rev: &str) -> Option<String> {
        let out = std::process::Command::new("git")
            .arg("--git-dir")
            .arg(forge.path().join("forge.git"))
            .args(["show", rev])
            .output()
            .unwrap();
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// The fixture forge's pull-request API: answers 201 with pull request 7 for a POST of a
    /// pull request, 422 for the repositories `owner/refused` and `owner/existing`, the open
    /// pull request 9 when `owner/existing` is asked for the fixture's head, 404 for anything
    /// else, and keeps every request it was sent (method, path, authorization, body).
    /// What the stub API was sent: method, path, authorization, body.
    type Sent = Arc<Mutex<Vec<(String, String, String, String)>>>;

    fn stub_api() -> (String, Sent) {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.server_addr().to_ip().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&seen);
        std::thread::spawn(move || {
            for mut request in server.incoming_requests() {
                let mut body = String::new();
                let _ = std::io::Read::read_to_string(request.as_reader(), &mut body);
                let auth = request
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv("Authorization"))
                    .map(|h| h.value.as_str().to_string())
                    .unwrap_or_default();
                let path = request.url().to_string();
                let method = request.method().as_str().to_string();
                kept.lock()
                    .unwrap()
                    .push((method.clone(), path.clone(), auth, body));
                let (status, answer) = if path == "/repos/owner/refused/pulls" {
                    (422, r#"{"message":"Validation Failed"}"#.to_string())
                } else if path == "/repos/owner/existing/pulls" {
                    (422, r#"{"message":"A pull request already exists"}"#.to_string())
                } else if method == "GET"
                    && path == "/repos/owner/existing/pulls?state=open&head=owner%3Afeature%2FI0001-work-I0001"
                {
                    (
                        200,
                        r#"[{"number":9,"html_url":"https://forge.invalid/owner/existing/pull/9"}]"#
                            .to_string(),
                    )
                } else if path == "/repos/owner/empty/pulls" {
                    (201, "{}".to_string())
                } else if method == "POST" && path.ends_with("/pulls") {
                    (
                        201,
                        r#"{"number":7,"html_url":"https://forge.invalid/owner/repo/pull/7"}"#
                            .to_string(),
                    )
                } else {
                    (404, "{}".to_string())
                };
                let _ = request
                    .respond(tiny_http::Response::from_string(answer).with_status_code(status));
            }
        });
        (url, seen)
    }

    fn events_of(
        ctx: &Context,
        id: &crate::execution::ExecutionId,
    ) -> Vec<crate::execution::EventPayload> {
        ctx.executions
            .store()
            .events(id, 0, 10_000)
            .unwrap()
            .events
            .iter()
            .map(|e| e.payload.clone())
            .collect()
    }

    #[test]
    fn a_confirmed_implement_is_placed_on_this_nodes_adapter_and_ends_validated_pushed_and_delivered(
    ) {
        let repo = planned_with(&[]);
        let forge = with_forge(&repo);
        let ctx = repo.context().unwrap();
        let mesh = crate::mesh::testing::cooperation();
        crate::mesh::testing::attach(&ctx, Arc::clone(&mesh));
        let bounds = crate::worker::Bounds {
            max_tokens: Some(10_000),
            max_cost_cents: Some(500),
        };
        let answer = implement(
            &ctx,
            &request("I0001", None),
            worker_of(&ctx),
            &adapting(),
            bounds,
        )
        .unwrap();
        assert_eq!(
            answer.standing,
            ImplementStanding::Started,
            "{:?}",
            answer.steps
        );
        let steps: Vec<&str> = answer.steps.iter().map(|s| s.step.as_str()).collect();
        assert_eq!(
            steps,
            [
                "readiness",
                "preflight",
                "claim",
                "placement",
                "worker",
                "worktree",
                "execution"
            ]
        );
        assert_eq!(
            answer.worker.as_deref(),
            Some(format!("adapter:{}", fixture_worker()).as_str())
        );
        assert!(matches!(
            answer.placement,
            Some(crate::execution::placement::Placement::Chosen { .. })
        ));
        let id = answer.execution.unwrap().view.execution.id;
        let done = until(&ctx, &id, ExecutionState::Succeeded);
        // it held the issue's exclusive claim while it ran, and gave it back at the end
        let claims: Vec<ClaimStanding> = events_of(&ctx, &id)
            .into_iter()
            .filter_map(|e| match e {
                crate::execution::EventPayload::IssueClaim(c) => Some(c.standing),
                _ => None,
            })
            .collect();
        assert!(claims.contains(&ClaimStanding::Held), "{claims:?}");
        assert_eq!(done.issue_claim.unwrap().standing, ClaimStanding::Released);
        // the run is the one held under the key, now carrying its place and bounds
        assert_eq!(done.input["adapter"], fixture_worker());
        assert_eq!(done.input["bounds"]["max_tokens"], 10_000);
        assert_eq!(done.input["node"], "this node");
        let report: RunReport = serde_json::from_value(done.output.unwrap()).unwrap();
        assert_eq!(report.usage.unwrap().tokens, 120);
        assert_eq!(report.usage.unwrap().cost_cents, 2);
        assert_eq!(report.evidence.len(), 1);
        assert!(report.evidence[0].ok && report.evidence[0].commit.is_some());
        let pushed = report.pushed.unwrap();
        assert_eq!(pushed.branch, "feature/I0001-work-I0001");
        let file = forge_has(&forge, "feature/I0001-work-I0001:implemented.txt").unwrap();
        assert!(file.starts_with("Implement I0001"), "{file}");
        // evidence is a typed event of its own
        assert!(events_of(&ctx, &id).iter().any(|e| matches!(e,
            crate::execution::EventPayload::Diagnostic(d) if d.code == "evidence")));

        // the forge's default branch, as origin/HEAD names it, is the base
        for args in [
            vec!["fetch", "-q", "origin"],
            vec!["remote", "set-head", "origin", "master"],
        ] {
            assert!(std::process::Command::new("git")
                .current_dir(repo.root())
                .args(&args)
                .status()
                .unwrap()
                .success());
        }
        // the delivery opens the pull request on the fixture forge, and merges nothing
        let (api, seen) = stub_api();
        let on = |repository: &str| Forge {
            api: api.clone(),
            repository: repository.into(),
            token: "planted-forge-token-0042".into(),
        };
        let delivered = deliver(
            &ctx,
            &DeliverInput {
                execution: id.to_string(),
                base: None,
            },
            &on("owner/repo"),
        )
        .unwrap();
        assert_eq!((delivered.number, delivered.merged), (7, false));
        assert_eq!(delivered.base, "master");
        let sent = seen.lock().unwrap().clone();
        assert_eq!(sent.len(), 1, "one request, and no merge: {sent:?}");
        let (method, path, auth, body) = &sent[0];
        assert_eq!(
            (method.as_str(), path.as_str()),
            ("POST", "/repos/owner/repo/pulls")
        );
        assert_eq!(auth, "Bearer planted-forge-token-0042");
        let body: Value = serde_json::from_str(body).unwrap();
        assert_eq!(body["head"], "feature/I0001-work-I0001");
        assert_eq!(body["draft"], true);
        // a forge that refuses is named, with no credential in the refusal
        match deliver(
            &ctx,
            &DeliverInput {
                execution: id.to_string(),
                base: Some("main".into()),
            },
            &on("owner/refused"),
        ) {
            Err(CapabilityError::Refused(m)) => {
                assert!(m.contains("answered 422"), "{m}");
                assert!(!m.contains("planted-forge-token-0042"), "{m}");
            }
            other => panic!("{other:?}"),
        }
        // a forge that already holds a pull request of the head answers 422: that pull
        // request is the delivery, so asking twice opens one
        let again = deliver(
            &ctx,
            &DeliverInput {
                execution: id.to_string(),
                base: None,
            },
            &on("owner/existing"),
        )
        .unwrap();
        assert_eq!(
            (again.number, again.url.as_str(), again.merged),
            (9, "https://forge.invalid/owner/existing/pull/9", false)
        );
        // a forge that answers 201 with no pull request in it is not believed
        match deliver(
            &ctx,
            &DeliverInput {
                execution: id.to_string(),
                base: None,
            },
            &on("owner/empty"),
        ) {
            Err(CapabilityError::Refused(m)) => {
                assert!(m.contains("answered 201, not a pull request"), "{m}")
            }
            other => panic!("{other:?}"),
        }
        // and a forge that cannot be reached
        let gone = Forge {
            api: "http://127.0.0.1:9".into(),
            ..on("owner/repo")
        };
        match deliver(
            &ctx,
            &DeliverInput {
                execution: id.to_string(),
                base: None,
            },
            &gone,
        ) {
            Err(CapabilityError::Refused(m)) => {
                assert!(m.starts_with("forge: http://127.0.0.1:9"), "{m}")
            }
            other => panic!("{other:?}"),
        }
        let _ = std::fs::remove_dir_all(worktrees_beside(&repo));
    }

    #[test]
    fn only_a_run_that_pushed_is_delivered() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let forge = Forge {
            api: "http://127.0.0.1:9".into(),
            repository: "o/r".into(),
            token: "t".into(),
        };
        let ask = |e: &str| {
            deliver(
                &ctx,
                &DeliverInput {
                    execution: e.into(),
                    base: None,
                },
                &forge,
            )
        };
        assert!(matches!(
            ask("not an id"),
            Err(CapabilityError::InvalidInput(_))
        ));
        let fresh = crate::execution::ExecutionId::fresh().to_string();
        assert!(matches!(ask(&fresh), Err(CapabilityError::NotFound(_))));
        let held = implement(
            &ctx,
            &request("I0001", None),
            worker_of(&ctx),
            &roomy(),
            Default::default(),
        )
        .unwrap()
        .execution
        .unwrap()
        .view
        .execution
        .id;
        match ask(held.as_str()) {
            Err(CapabilityError::Refused(m)) => assert!(m.starts_with("not_delivered:"), "{m}"),
            other => panic!("{other:?}"),
        }
        // outside the process's environment the handler finds no credential here
        let none = Forge::of(repo.root(), &|_: &str| None).err().unwrap();
        assert!(none.starts_with("no_credential"), "{none}");
    }

    #[test]
    fn the_forge_is_the_nodes_own() {
        let repo = planned_with(&[]);
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.to_string())
            }
        };
        let named = Forge::of(
            repo.root(),
            &env(&[("GH_TOKEN", "t1"), ("MAJORDOMUS_FORGE_REPOSITORY", "a/b")]),
        )
        .unwrap();
        assert_eq!(
            (
                named.api.as_str(),
                named.repository.as_str(),
                named.token.as_str()
            ),
            ("https://api.github.com", "a/b", "t1")
        );
        let none = Forge::of(repo.root(), &env(&[("GITHUB_TOKEN", "t2")]))
            .err()
            .unwrap();
        assert!(none.contains("no origin"), "{none}");
        assert!(std::process::Command::new("git")
            .arg("-C")
            .arg(repo.root())
            .args([
                "remote",
                "add",
                "origin",
                "git@github.com:korczis/prismatic-majordomus.git"
            ])
            .status()
            .unwrap()
            .success());
        let derived = Forge::of(
            repo.root(),
            &env(&[
                ("MAJORDOMUS_FORGE_TOKEN", "t3"),
                ("MAJORDOMUS_FORGE_API", "http://x"),
            ]),
        )
        .unwrap();
        assert_eq!(
            (derived.repository.as_str(), derived.api.as_str()),
            ("korczis/prismatic-majordomus", "http://x")
        );
        assert_eq!(
            repository_of_url("https://github.com/o/r.git").as_deref(),
            Some("o/r")
        );
        assert_eq!(
            repository_of_url("https://github.com/o/r/").as_deref(),
            Some("o/r")
        );
        assert_eq!(repository_of_url("/srv/forge.git"), None);
        assert_eq!(repository_of_url("git@host:r"), None);
        std::fs::write(
            repo.root().join(".git/config"),
            "[remote \"origin\"]\n\turl = /srv/forge.git\n",
        )
        .ok();
        let odd = Forge::of(repo.root(), &env(&[("GH_TOKEN", "t")]));
        assert!(odd
            .err()
            .is_some_and(|e| e.contains("unrecognised") || e.contains("no origin")));
    }

    #[test]
    fn a_run_reaching_its_token_bound_is_stopped_saying_which_and_pushes_nothing() {
        let spend = "id: I0041\nmilestone: m-first\ntitle: The spender\nslug: spender\npriority: p1\nprofile: implementation\nobjective: \"spend beyond its bound\"\nscope:\n  - tests\nacceptance_criteria:\n  - It stops\nvalidation:\n  - \"true\"\nevidence_required:\n  - proof\n";
        let failing = "id: I0040\nmilestone: m-first\ntitle: The unproven\nslug: unproven\npriority: p1\nprofile: implementation\nobjective: \"Leave it unproven.\"\nscope:\n  - examples\nacceptance_criteria:\n  - It fails\nvalidation:\n  - \"test -f absent.txt\"\nevidence_required:\n  - proof\n";
        let repo = planned_with(&[
            (".ai/repo/project/issues/I0041.yaml", spend),
            (".ai/repo/project/issues/I0040.yaml", failing),
        ]);
        let forge = with_forge(&repo);
        let ctx = repo.context().unwrap();
        let bounds = crate::worker::Bounds {
            max_tokens: Some(300),
            max_cost_cents: None,
        };
        let answer = implement(
            &ctx,
            &request("I0041", None),
            worker_of(&ctx),
            &adapting(),
            bounds,
        )
        .unwrap();
        let id = answer.execution.unwrap().view.execution.id;
        let failed = until(&ctx, &id, ExecutionState::Failed);
        let message = failed.error.unwrap().message;
        assert!(
            message.starts_with("bound: the worker reached its tokens bound (300 of 300)"),
            "{message}"
        );
        assert!(
            forge_has(&forge, "feature/I0041-spender").is_none(),
            "nothing was pushed"
        );

        let answer = implement(
            &ctx,
            &request("I0040", None),
            worker_of(&ctx),
            &adapting(),
            Default::default(),
        )
        .unwrap();
        let id = answer.execution.unwrap().view.execution.id;
        let failed = until(&ctx, &id, ExecutionState::Failed);
        let message = failed.error.unwrap().message;
        assert_eq!(
            message,
            "validation: `test -f absent.txt` exited 1; the branch was not pushed"
        );
        assert!(forge_has(&forge, "feature/I0040-unproven").is_none());
        let _ = std::fs::remove_dir_all(worktrees_beside(&repo));
    }

    #[test]
    fn a_run_held_for_want_of_room_is_placed_when_asked_again_and_stays_one_execution() {
        let repo = planned_with(&[]);
        let _forge = with_forge(&repo);
        let ctx = repo.context().unwrap();
        let full = Here {
            observation: crate::execution::placement::Observation {
                free_mb: Some(1),
                builders: Some(0),
                available_mem_mb: Some(1 << 16),
            },
            ..adapting()
        };
        let held = implement(
            &ctx,
            &request("I0001", None),
            worker_of(&ctx),
            &full,
            Default::default(),
        )
        .unwrap();
        assert_eq!(held.standing, ImplementStanding::Queued);
        let why = held.pending.clone().unwrap();
        assert!(
            why.contains("this node is at its disk floor: 1 MB free"),
            "{why}"
        );
        let id = held.execution.unwrap().view.execution.id;
        assert!(ctx.executions.is_held(&id));
        // asked again while the node is still full: the same execution, still queued
        let still = implement(
            &ctx,
            &request("I0001", None),
            worker_of(&ctx),
            &full,
            Default::default(),
        )
        .unwrap();
        assert_eq!(still.standing, ImplementStanding::Deduplicated);
        assert_eq!(still.execution.unwrap().view.execution.id, id);
        // asked again once there is room: that execution moves forward, nothing new is made
        let placed = implement(
            &ctx,
            &request("I0001", None),
            worker_of(&ctx),
            &adapting(),
            Default::default(),
        )
        .unwrap();
        assert_eq!(
            placed.standing,
            ImplementStanding::Started,
            "{:?}",
            placed.steps
        );
        assert_eq!(placed.execution.unwrap().view.execution.id, id);
        assert!(!ctx.executions.is_held(&id));
        until(&ctx, &id, ExecutionState::Succeeded);
        assert_eq!(ctx.executions.store().len(), 1);
        let _ = std::fs::remove_dir_all(worktrees_beside(&repo));
    }

    #[test]
    fn a_held_run_is_handed_to_the_peer_that_asks_for_it_later() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let held = implement(
            &ctx,
            &request("I0001", None),
            worker_of(&ctx),
            &roomy(),
            Default::default(),
        )
        .unwrap();
        let id = held.execution.unwrap().view.execution.id;
        let (c, peer) = as_worker(&ctx);
        let taken = implement(
            &c,
            &request("I0001", None),
            worker_of(&c),
            &roomy(),
            Default::default(),
        )
        .unwrap();
        assert_eq!(taken.standing, ImplementStanding::Started);
        assert_eq!(taken.worker.as_deref(), Some(peer.id.as_str()));
        until(&c, &id, ExecutionState::Running);
        ctx.peers.detach(&peer.id);
        until(&c, &id, ExecutionState::Succeeded);
        let _ = std::fs::remove_dir_all(worktrees_beside(&repo));
    }

    #[test]
    fn an_adapter_that_cannot_run_here_leaves_the_run_queued_saying_why() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let broken = Here {
            adapter: Some(Err("`claude` is not on PATH here".into())),
            ..roomy()
        };
        let answer = implement(
            &ctx,
            &request("I0001", None),
            worker_of(&ctx),
            &broken,
            Default::default(),
        )
        .unwrap();
        assert_eq!(answer.standing, ImplementStanding::Queued);
        assert!(answer
            .pending
            .unwrap()
            .contains("this node: `claude` is not on PATH here"));
        // the run itself refuses an adapter it cannot select or run
        let declared: Result<
            std::collections::BTreeMap<String, crate::share::WorkerDeclaration>,
            String,
        > = Err("bad file".into());
        assert_eq!(Here::adapter_of("x", declared).unwrap_err(), "bad file");
        let missing = Here::adapter_of("/no/such/worker", Ok(Default::default())).unwrap_err();
        assert!(
            missing.starts_with("the adapter /no/such/worker cannot run here"),
            "{missing}"
        );
    }

    #[test]
    fn this_node_and_the_mesh_are_read_as_candidates() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let here = Here::read(&ctx);
        assert_eq!(here.version, crate::VERSION);
        assert!(here.remote.is_empty(), "no mesh here");
        let node = |presence| crate::mesh::registry::NodeRecord {
            node_id: serde_json::from_value(serde_json::json!(format!("{:032x}", 7))).unwrap(),
            runtime: "r".into(),
            public_key: "k".into(),
            display_name: String::new(),
            instance_id: serde_json::from_value(serde_json::json!("0000000000000001")).unwrap(),
            trust: crate::mesh::trust::TrustState::Observed,
            presence,
            endpoints: vec![],
            capabilities: vec![],
            repositories: vec![],
            protocol_version: 2,
            version: "9.9.9".into(),
            sources: vec![],
            first_seen: String::new(),
            last_seen: String::new(),
            restarts: 0,
        };
        let mut named = node(crate::mesh::registry::Presence::Absent);
        named.display_name = "lundra".into();
        let remote = Here::remote_of(&[node(crate::mesh::registry::Presence::Present), named]);
        assert_eq!(remote[0].node, format!("{:032x}", 7));
        assert!(remote[0].live && !remote[1].live && !remote[0].asked);
        let mut h = roomy();
        h.remote = remote;
        let conflicted = h.candidates(None, Some("somebody"));
        assert_eq!(
            conflicted.len(),
            2,
            "no peer, no adapter: the mesh's nodes only"
        );
        match crate::execution::placement::place(&conflicted, &h.limits, &h.version) {
            crate::execution::placement::Placement::Refused { refused } => {
                assert!(refused.iter().all(|r| r.limit == "asked"), "{refused:?}");
            }
            other => panic!("{other:?}"),
        }
        let a = adapting();
        let with = a.candidates(None, Some("somebody"));
        assert_eq!(with[0].conflict.as_deref(), Some("somebody"));
        assert!(a.absent().is_none());
    }

    /// A worktree of its own with no `origin`, and a run input for I0001 by `adapter`.
    fn bare_run(dir: &Path, adapter: &str) -> RunInput {
        let wt = dir.join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        for args in [
            vec!["init", "-q"],
            vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "one",
            ],
        ] {
            assert!(std::process::Command::new("git")
                .current_dir(&wt)
                .args(&args)
                .status()
                .unwrap()
                .success());
        }
        RunInput {
            issue: "I0001".into(),
            branch: "feature/I0001-x".into(),
            worktree: wt.to_string_lossy().into_owned(),
            worker: format!("adapter:{adapter}"),
            worker_attached_at: crate::ledger::now(),
            deadline_minutes: 1,
            adapter: Some(adapter.into()),
            node: Some("this node".into()),
            bounds: None,
        }
    }

    fn script(dir: &Path, name: &str, body: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.to_string_lossy().into_owned()
    }

    /// The worker is asked to name its issue in every commit's subject, because delivery reads
    /// an issue's work from the commits that name it: a run whose commit named nothing was
    /// delivered as a pull request whose merge proved more than its head (I3121, #3614).
    #[test]
    fn the_workers_prompt_asks_for_commits_that_name_the_issue_and_their_derived_files() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let prompt = prompt_of(&ctx, &bare_run(dir.path(), "sh"));
        assert!(prompt.starts_with("Implement I0001 "), "{prompt}");
        assert!(
            prompt.contains("each commit's subject naming I0001"),
            "{prompt}"
        );
        assert!(prompt.contains("regenerate them as it says"), "{prompt}");
        assert!(prompt.contains("Do not push."), "{prompt}");
    }

    #[test]
    fn an_adapters_run_that_cannot_start_fails_or_is_cancelled_says_so_and_pushes_nothing() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let minute = std::time::Duration::from_secs(60);
        // an adapter this node cannot run
        match run_adapter(&ctx, &bare_run(dir.path(), "/no/such/worker"), minute, &[]) {
            Err(CapabilityError::Refused(m)) => assert!(m.starts_with("no_adapter: "), "{m}"),
            other => panic!("{other:?}"),
        }
        // a worker that fails
        let failing = script(dir.path(), "fail.sh", "exit 3");
        match run_adapter(&ctx, &bare_run(dir.path(), &failing), minute, &[]) {
            Err(CapabilityError::Internal(m)) => {
                assert_eq!(m, "the worker exited 3; nothing was validated or pushed")
            }
            other => panic!("{other:?}"),
        }
        // a worker that is a file but cannot be executed
        let unexecutable = dir.path().join("plain.sh");
        std::fs::write(&unexecutable, "true\n").unwrap();
        match run_adapter(
            &ctx,
            &bare_run(dir.path(), unexecutable.to_str().unwrap()),
            minute,
            &[],
        ) {
            Err(CapabilityError::Internal(m)) => {
                assert!(m.starts_with("the worker could not start: "), "{m}")
            }
            other => panic!("{other:?}"),
        }
        // a worker that succeeds and leaves no committed work: nothing is validated or pushed
        let ok = script(dir.path(), "ok.sh", "true");
        match run_adapter(&ctx, &bare_run(dir.path(), &ok), minute, &[]) {
            Err(CapabilityError::Refused(m)) => assert!(
                m.starts_with("not_committed: ") && m.ends_with("nothing was validated or pushed"),
                "{m}"
            ),
            other => panic!("{other:?}"),
        }
        // a worker that commits beyond the trunk where there is no forge to push to
        let second = dir.path().join("second");
        let input = bare_run(&second, &ok);
        let tree = second.join("wt");
        let git = |args: &[&str]| {
            assert!(std::process::Command::new("git")
                .current_dir(&tree)
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .status()
                .unwrap()
                .success());
        };
        git(&["update-ref", "refs/remotes/origin/master", "HEAD"]);
        git(&["commit", "-q", "--allow-empty", "-m", "the work"]);
        match run_adapter(&ctx, &input, minute, &[]) {
            Err(CapabilityError::Refused(m)) => assert!(
                m.starts_with("push: the push of feature/I0001-x to origin"),
                "{m}"
            ),
            other => panic!("{other:?}"),
        }
        // a run whose execution is cancelled stops its worker
        let store = std::sync::Arc::new(crate::execution::ExecutionStore::new(Default::default()));
        let cancelled = ctx.reporting(crate::execution::Progress::reporting(
            store,
            crate::execution::ExecutionId::fresh(),
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        ));
        let slow = script(dir.path(), "slow.sh", "sleep 30");
        match run_adapter(&cancelled, &bare_run(dir.path(), &slow), minute, &[]) {
            Err(CapabilityError::Refused(m)) => assert_eq!(m, "the execution was cancelled"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_handlers_read_this_node_and_the_forge_from_their_own_environment() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let answer = devtask_implement(&ctx, request("I0001", None)).unwrap();
        assert!(
            matches!(
                answer.standing,
                ImplementStanding::Queued | ImplementStanding::Started
            ),
            "{:?}",
            answer.standing
        );
        assert!(devtask_deliver(
            &ctx,
            DeliverInput {
                execution: "not an id".into(),
                base: None
            }
        )
        .is_err());
        assert_eq!(node_name(None), "this node");
        assert_eq!(node_name(Some("ab12".into())), "this node (ab12)");
        let cases =
            <DeliverInput as BenchmarkCases>::benchmark_cases(&CaseContext { index: &ctx.index });
        assert!(cases.is_empty(), "waived: a delivery opens a pull request");
        let unknown = Here::adapter_of("not-declared", Ok(Default::default())).unwrap_err();
        assert!(
            unknown.starts_with("MAJORDOMUS_WORKER_ADAPTER names not-declared"),
            "{unknown}"
        );
        let _ = std::fs::remove_dir_all(worktrees_beside(&repo));
    }

    #[test]
    fn a_peer_that_asked_on_a_full_node_is_held_naming_the_node_and_its_limit() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let (c, _) = as_worker(&ctx);
        let full = Here {
            observation: crate::execution::placement::Observation {
                free_mb: Some(100_000),
                builders: Some(9),
                available_mem_mb: Some(1 << 16),
            },
            ..roomy()
        };
        let answer = implement(
            &c,
            &request("I0001", None),
            worker_of(&c),
            &full,
            Default::default(),
        )
        .unwrap();
        assert_eq!(answer.standing, ImplementStanding::Queued);
        let why = answer.pending.unwrap();
        assert!(
            why.contains("this node is at its builder limit: 9 builds running"),
            "{why}"
        );
        assert!(!why.contains("no worker is attached"), "{why}");
    }

    #[test]
    fn a_run_that_cannot_be_held_or_placed_is_refused_with_the_reason() {
        let repo = planned_with(&[]);
        let _forge = with_forge(&repo);
        let ctx = repo.context().unwrap();
        // the key k already holds another issue's run, so holding I0001 under it is refused
        implement(
            &ctx,
            &request("I0003", Some("k")),
            worker_of(&ctx),
            &roomy(),
            Default::default(),
        )
        .unwrap();
        let run = Run {
            id: "I0001",
            branch: "feature/I0001-work-I0001",
            deadline: 1,
            key: IdempotencyKey::parse("k").unwrap(),
            bounds: Default::default(),
        };
        let nowhere = placed(&ctx, &run, worker_of(&ctx), &roomy(), None, Vec::new());
        assert!(
            matches!(nowhere, Err(CapabilityError::Refused(_))),
            "{nowhere:?}"
        );
        let adapter = placed(&ctx, &run, worker_of(&ctx), &adapting(), None, Vec::new());
        assert!(
            matches!(adapter, Err(CapabilityError::Refused(_))),
            "{adapter:?}"
        );
        // an execution that is not held is not placed
        let other = ctx
            .executions
            .submit(
                &ctx,
                "executions.demonstrate",
                serde_json::json!({ "steps": 1, "delay_ms": 0 }),
                crate::execution::Actor::of(crate::execution::ActorKind::Internal),
            )
            .unwrap();
        match placed(
            &ctx,
            &run,
            worker_of(&ctx),
            &adapting(),
            Some(other),
            Vec::new(),
        ) {
            Err(CapabilityError::Refused(m)) => assert!(m.starts_with("placement: "), "{m}"),
            r => panic!("{r:?}"),
        }
        let _ = std::fs::remove_dir_all(worktrees_beside(&repo));
    }

    #[test]
    fn a_preview_shows_the_bounds_each_run_is_held_to() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let preview = devtask_start(&ctx, work(WorkKind::Milestone, "m-first")).unwrap();
        let bounds = preview.bounds.unwrap();
        assert_eq!(bounds.runs, preview.admitted.len());
        assert_eq!(bounds.source, ".ai/repo/policy.yaml worker");
        let p = crate::policy::WorkerPolicy {
            max_tokens_per_run: Some(1000),
            max_cost_cents_per_run: Some(250),
            max_tokens_per_fan_out: Some(1500),
            max_cost_cents_per_fan_out: None,
        };
        let b = WorkBounds::of(&p, 2);
        assert_eq!(
            (b.each.max_tokens, b.each.max_cost_cents),
            (Some(750), Some(250))
        );
        assert_eq!(
            b.summary(),
            "each run is held to 750 tokens and $2.50, judged once the run reports its cost (.ai/repo/policy.yaml worker)"
        );
        assert_eq!(
            WorkBounds::of(&Default::default(), 1).summary(),
            "each run is held to unbounded tokens and unbounded cost (.ai/repo/policy.yaml worker)"
        );
    }

    /// A fan-out is placed against what the node has room for, counting each run it places
    /// before it places the next (the node's own report shows a run only once its build
    /// starts): a milestone admitting six on a node one builder short of its limit places
    /// one and holds the other five, naming the limit.
    #[test]
    fn a_fan_out_counts_each_run_it_places_before_it_places_the_next() {
        let mut records: Vec<(String, String)> = (1..=6)
            .map(|n| {
                (
                    format!(".ai/repo/project/issues/I005{n}.yaml"),
                    format!(
                        "id: I005{n}\nmilestone: m-wide\ntitle: Wide {n}\nslug: wide-{n}\n\
                         priority: p1\nprofile: implementation\nobjective: \"Wide {n}.\"\n\
                         scope:\n  - wide/{n}\nacceptance_criteria:\n  - done\n\
                         validation:\n  - \"true\"\nevidence_required:\n  - proof\n"
                    ),
                )
            })
            .collect();
        records.push((
            ".ai/repo/project/milestones/m-wide.yaml".to_string(),
            "id: m-wide\ntitle: The milestone m-wide\nslug: m-wide\norder: 3\npriority: p1\n\
             problem: \"A problem.\"\noutcome: \"The outcome of m-wide.\"\ndepends_on: []\n\
             acceptance_criteria:\n  - It is reached\nvalidation:\n  - \"true\"\n\
             evidence_required:\n  - proof\n"
                .to_string(),
        ));
        let extra: Vec<(&str, &str)> = records
            .iter()
            .map(|(path, body)| (path.as_str(), body.as_str()))
            .collect();
        let repo = planned_with(&extra);
        let _forge = with_forge(&repo);
        let ctx = repo.context().unwrap();
        let preview = devtask_start(&ctx, work(WorkKind::Milestone, "m-wide")).unwrap();
        assert_eq!(preview.admitted.len(), 6, "{:?}", preview.left);
        let token = preview.confirmation.unwrap().token;
        let limit = crate::execution::placement::Limits::defaults().max_builders;
        let nearly_full = || Here {
            observation: crate::execution::placement::Observation {
                free_mb: Some(1 << 20),
                builders: Some(limit - 1),
                available_mem_mb: Some(1 << 16),
            },
            ..adapting()
        };
        let answer = start_with(
            &ctx,
            confirmed(work(WorkKind::Milestone, "m-wide"), &token),
            nearly_full,
        )
        .unwrap();
        let standings: Vec<ImplementStanding> = answer.started.iter().map(|s| s.standing).collect();
        let count = |want: ImplementStanding| standings.iter().filter(|s| **s == want).count();
        assert_eq!(
            (
                count(ImplementStanding::Started),
                count(ImplementStanding::Queued)
            ),
            (1, 5),
            "{standings:?} {:?}",
            answer.left
        );
        for held in answer
            .started
            .iter()
            .filter(|s| s.standing == ImplementStanding::Queued)
        {
            let why = held.pending.clone().unwrap_or_default();
            assert!(
                why.contains(&format!(
                    "this node is at its builder limit: {limit} builds running"
                )),
                "{why}"
            );
        }
        let run = answer
            .started
            .iter()
            .find(|s| s.standing == ImplementStanding::Started)
            .and_then(|s| s.execution.clone())
            .unwrap()
            .view
            .execution
            .id;
        ctx.executions.cancel(&run, "the test");
        for _ in 0..500 {
            if !ctx.executions.store().get(&run).unwrap().state.is_active() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = std::fs::remove_dir_all(worktrees_beside(&repo));
    }

    /// A run of a worker adapter this server placed and that has not ended counts against
    /// this node as it is read; a run held for want of a worker, and one that ended, do not.
    #[test]
    fn a_placed_adapter_run_counts_against_this_node_until_it_ends() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let store = ctx.executions.store();
        let make = |input: Value| {
            let id = crate::execution::ExecutionId::fresh();
            store.create(
                id.clone(),
                RUN,
                "Run",
                input,
                true,
                crate::execution::Actor::of(crate::execution::ActorKind::Internal),
                crate::execution::engine::repository_of(&ctx),
            );
            id
        };
        assert_eq!(active_adapter_runs(&ctx), 0);
        let placed = make(serde_json::json!({ "issue": "I0001", "adapter": "fixture" }));
        make(serde_json::json!({ "issue": "I0003" }));
        assert_eq!(active_adapter_runs(&ctx), 1);
        let mut here = roomy();
        here.charge(2);
        assert_eq!(
            (here.observation.builders, here.observation.free_mb),
            (Some(2), Some((1 << 20) - 2 * RUN_EXPECTED_MB))
        );
        let mut blind = roomy();
        blind.observation.builders = None;
        blind.observation.free_mb = Some(1);
        blind.charge(1);
        assert_eq!(
            (blind.observation.builders, blind.observation.free_mb),
            (None, Some(0))
        );
        let _ = store.request_cancel(&placed, "the test");
        assert_eq!(active_adapter_runs(&ctx), 0);
    }

    /// This node as placement sees it in a test: roomy, asking for no work of its own.
    fn roomy() -> Here {
        Here {
            node: "this node".into(),
            version: crate::VERSION.into(),
            observation: crate::execution::placement::Observation {
                free_mb: Some(1 << 20),
                builders: Some(0),
                available_mem_mb: Some(1 << 16),
            },
            limits: crate::execution::placement::Limits::defaults(),
            adapter: None,
            remote: Vec::new(),
        }
    }

    #[test]
    fn a_run_is_refused_outside_an_execution_or_without_its_worker() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let peer = ctx.peers.get(&ctx.peers.attach(Transport::Http)).unwrap();
        // called directly, not as an execution
        assert!(matches!(
            devtask_run(&ctx, run_input(&peer)),
            Err(CapabilityError::Refused(m)) if m.contains("only as the execution")
        ));
        // as an execution, for a worker that is not attached
        let mut gone = run_input(&peer);
        gone.worker_attached_at = "1970-01-01T00:00:00Z".into();
        let started = ctx
            .executions
            .submit_once(
                &ctx,
                RUN,
                serde_json::to_value(gone).unwrap(),
                crate::execution::Actor::of(crate::execution::ActorKind::Internal),
                None,
            )
            .unwrap();
        let failed = until(&ctx, &started.execution.id, ExecutionState::Failed);
        assert!(failed.error.unwrap().message.contains("no_worker"));
    }

    #[test]
    fn a_run_lasts_while_its_worker_is_attached_and_stops_when_asked() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let peer = ctx.peers.get(&ctx.peers.attach(Transport::Http)).unwrap();
        let started = ctx
            .executions
            .submit_once(
                &ctx,
                RUN,
                serde_json::to_value(run_input(&peer)).unwrap(),
                crate::execution::Actor::of(crate::execution::ActorKind::Internal),
                None,
            )
            .unwrap();
        until(&ctx, &started.execution.id, ExecutionState::Running);
        ctx.executions.cancel(&started.execution.id, "test");
        until(&ctx, &started.execution.id, ExecutionState::Cancelled);
        // and ends on its own when the worker detaches
        let started = ctx
            .executions
            .submit_once(
                &ctx,
                RUN,
                serde_json::to_value(run_input(&peer)).unwrap(),
                crate::execution::Actor::of(crate::execution::ActorKind::Internal),
                None,
            )
            .unwrap();
        until(&ctx, &started.execution.id, ExecutionState::Running);
        ctx.peers.detach(&peer.id);
        let done = until(&ctx, &started.execution.id, ExecutionState::Succeeded);
        let report: RunReport = serde_json::from_value(done.output.unwrap()).unwrap();
        assert!(report.ended.contains("detached"), "{}", report.ended);
    }

    #[test]
    fn a_run_whose_worker_stays_fails_on_its_deadline() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let peer = ctx.peers.get(&ctx.peers.attach(Transport::Http)).unwrap();
        let store = ctx.executions.store();
        let id = crate::execution::ExecutionId::fresh();
        let cancel = store.create_authorizing(
            id.clone(),
            crate::execution::Seed {
                capability: RUN,
                title: "run",
                input: serde_json::json!({}),
                cancellable: true,
                actor: crate::execution::Actor::of(crate::execution::ActorKind::Internal),
                repository: crate::execution::engine::repository_of(&ctx),
            },
        );
        let mut c = (*ctx).clone();
        c.progress = crate::execution::Progress::reporting(Arc::clone(store), id, cancel);
        match run_within(&c, run_input(&peer), std::time::Duration::from_millis(50)) {
            Err(CapabilityError::Internal(m)) => assert!(m.starts_with("deadline:"), "{m}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_worker_is_its_id_and_the_instant_it_attached() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let peer = ctx.peers.get(&ctx.peers.attach(Transport::Http)).unwrap();
        let input = run_input(&peer);
        assert!(still_attached(&ctx, &input));
        let mut reused = input.clone();
        reused.worker_attached_at = "2000-01-01T00:00:00Z".into();
        assert!(
            !still_attached(&ctx, &reused),
            "a reused position id is another peer"
        );
        ctx.peers.detach(&peer.id);
        assert!(!still_attached(&ctx, &input));
    }

    #[test]
    fn a_withdrawn_issue_is_refused_with_its_reason_when_nothing_blocks_it() {
        let repo = planned_with(&[(
            ".ai/repo/project/issues/I0030.yaml",
            "id: I0030\nmilestone: m-first\ntitle: Withdrawn\nslug: withdrawn\n\
             priority: p1\nprofile: implementation\nobjective: \"Nothing now.\"\n\
             scope:\n  - elsewhere\ncancelled: true\nacceptance_criteria:\n  - done\n\
             validation:\n  - \"true\"\nevidence_required:\n  - proof\n",
        )]);
        let ctx = repo.context().unwrap();
        let (c, _) = as_worker(&ctx);
        match implement(
            &c,
            &request("I0030", None),
            worker_of(&c),
            &roomy(),
            Default::default(),
        ) {
            Err(CapabilityError::Refused(m)) => {
                assert_eq!(m, "not_ready: I0030: withdrawn; nothing was created")
            }
            other => panic!("{other:?}"),
        }
        assert!(ctx.executions.store().is_empty());
    }

    // ------------------------------------------------ owners that answer what a test says

    #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
    struct Anything {}

    impl BenchmarkCases for Anything {
        fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
            vec![NamedCase::new("default", Anything {})]
        }
    }

    thread_local! {
        /// What each stand-in owner answers on this test's thread; an owner with nothing here
        /// refuses.
        static CANNED: std::cell::RefCell<std::collections::BTreeMap<&'static str, Value>> =
            Default::default();
    }

    fn can(id: &'static str, answer: Option<Value>) {
        CANNED.with(|c| match answer {
            Some(a) => {
                c.borrow_mut().insert(id, a);
            }
            None => {
                c.borrow_mut().remove(id);
            }
        });
    }

    fn canned(id: &str) -> Result<Value, CapabilityError> {
        CANNED
            .with(|c| c.borrow().get(id).cloned())
            .ok_or_else(|| CapabilityError::Refused(format!("{id} does not answer")))
    }

    fn canned_preflight(_: &Context, _: Anything) -> Result<Value, CapabilityError> {
        canned("intents.preflight")
    }

    fn canned_create(_: &Context, _: Anything) -> Result<Value, CapabilityError> {
        canned("worktree.create")
    }

    fn canned_start(_: &Context, _: Anything) -> Result<Value, CapabilityError> {
        canned("executions.start")
    }

    /// A context over `repo` whose registry holds this module and stand-ins for the three
    /// owners `devtask.implement` composes.
    fn canned_context(repo: &crate::synthetic::SyntheticRepository) -> Context {
        let registry = crate::capability::CapabilityRegistry::builder()
            .with_modules(vec![module()])
            .with_builtin(vec![
                capability! {
                    id: "intents.preflight", title: "Preflight", description: "Canned.",
                    input: Anything, output: Value,
                    stability: Stability::Experimental, exposure: Exposure::default(), tags: [],
                    handler: canned_preflight,
                },
                capability! {
                    id: "worktree.create", title: "Create", description: "Canned.",
                    input: Anything, output: Value,
                    stability: Stability::Experimental, exposure: Exposure::default(), tags: [],
                    handler: canned_create,
                },
                capability! {
                    id: "executions.start", title: "Start", description: "Canned.",
                    input: Anything, output: Value,
                    stability: Stability::Experimental, exposure: Exposure::default(), tags: [],
                    handler: canned_start,
                },
            ])
            .build()
            .expect("a registry of stand-ins");
        Context::new(
            Arc::new(repo.index().expect("an index")),
            Arc::new(registry),
        )
    }

    fn preflight(verdict: &str) -> Value {
        serde_json::json!({
            "verdict": verdict, "issues": [], "matches": [], "intents": [],
            "governance": [], "refusals": []
        })
    }

    /// Each owner `devtask.implement` composes is asked as it stands: one that does not answer
    /// stops the sequence with its own error, an answer of another shape is said to be one,
    /// and what each answers is carried into the steps.
    #[test]
    fn each_owner_the_implementation_composes_is_read_as_it_answers() {
        let repo = planned_with(&[]);
        let ctx = canned_context(&repo);
        let worker = || {
            let id = ctx.peers.attach(Transport::Http);
            Ok(ctx.peers.get(&id).unwrap())
        };
        let go = || {
            implement(
                &ctx,
                &request("I0001", None),
                worker(),
                &roomy(),
                Default::default(),
            )
        };
        let refused = |r: Result<ImplementAnswer, CapabilityError>, owner: &str| match r {
            Err(CapabilityError::Refused(m)) => {
                assert_eq!(m, format!("{owner} does not answer"))
            }
            other => panic!("{other:?}"),
        };
        let internal = |r: Result<ImplementAnswer, CapabilityError>, owner: &str| match r {
            Err(CapabilityError::Internal(m)) => {
                assert!(m.starts_with(&format!("{owner} answered: ")), "{m}")
            }
            other => panic!("{other:?}"),
        };

        // 3. the preflight
        can("intents.preflight", None);
        refused(go(), "intents.preflight");
        can(
            "intents.preflight",
            Some(serde_json::json!({ "verdict": 7 })),
        );
        internal(go(), "intents.preflight");
        can("intents.preflight", Some(preflight("refused")));
        match go() {
            Err(CapabilityError::Refused(m)) => assert_eq!(
                m,
                "invalid_intent: I0001: the preflight refused it; nothing was created"
            ),
            other => panic!("{other:?}"),
        }
        can("intents.preflight", Some(preflight("serves")));

        // 6. the worktree
        can("worktree.create", None);
        refused(go(), "worktree.create");
        can("worktree.create", Some(serde_json::json!({ "path": 7 })));
        internal(go(), "worktree.create");
        can(
            "worktree.create",
            Some(serde_json::json!({
                "path": "/w", "branch": "feature/I0001-work-I0001", "branch_created": false,
                "container": "/c", "container_created": false, "existed": true,
                "envrc": { "outcome": "no_envrc" }
            })),
        );

        // 7. the execution
        can("executions.start", None);
        refused(go(), "executions.start");
        can("executions.start", Some(serde_json::json!({ "id": 7 })));
        internal(go(), "executions.start");
        let live = repo.context().unwrap();
        let mut started = live
            .execute(
                "executions.start",
                serde_json::json!({
                    "capability": "executions.demonstrate",
                    "input": { "steps": 1, "delay_ms": 0 }
                }),
            )
            .expect("a started execution");
        started["deduplicated"] = serde_json::json!(true);
        can("executions.start", Some(started));
        let answer = go().unwrap();
        assert_eq!(answer.standing, ImplementStanding::Deduplicated);
        let said: Vec<(&str, &str)> = answer
            .steps
            .iter()
            .map(|s| (s.step.as_str(), s.detail.as_str()))
            .collect();
        assert_eq!(said[1], ("preflight", "serves a live intent"));
        assert_eq!(said[3].0, "placement");
        assert_eq!(said[5], ("worktree", "/w (existed)"));
        assert!(
            said[6].1.ends_with("(already started by this key)"),
            "{said:?}"
        );
        assert_eq!(answer.worktree.as_deref(), Some("/w"));
    }

    // ------------------------------------------------------------ nothing is lost silently (I4885)

    /// The key of each attempt, and the attempt of each key.
    #[test]
    fn each_attempt_has_its_own_key_and_a_key_names_its_attempt() {
        assert_eq!(attempt_key("I0001", 0), "implement-I0001");
        assert_eq!(attempt_key("I0001", 1), "implement-I0001");
        assert_eq!(attempt_key("#7", 4), "implement--7-attempt-4");
        assert_eq!(attempt_of("I0001", "implement-I0001-attempt-4"), Some(4));
        assert_eq!(attempt_of("I0001", "implement-I0001-attempt-x"), None);
        assert_eq!(attempt_of("I0001", "implement-I0001x"), None);
        assert_eq!(attempt_of("I0001", "implement-I0002"), None);
    }

    /// Implementing again after a run ended, or after its outcome became unknown, starts a new
    /// execution under the next attempt's key and leaves the run before it as it was; while a
    /// run is still going, again and not, the answer is that run (I4885).
    #[test]
    fn implementing_again_starts_the_next_attempt_and_never_answers_the_run_before_it() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let ask = |again: bool| {
            let request = ImplementInput {
                again,
                ..request("I0001", None)
            };
            implement(
                &ctx,
                &request,
                worker_of(&ctx),
                &roomy(),
                Default::default(),
            )
            .unwrap()
        };
        let id_of = |a: &ImplementAnswer| a.execution.as_ref().unwrap().view.execution.id.clone();
        let snapshot = |id: &crate::execution::ExecutionId| {
            serde_json::to_value(ctx.executions.store().get(id).unwrap()).unwrap()
        };
        let first = ask(false);
        assert_eq!(first.idempotency_key, "implement-I0001");
        let first_id = id_of(&first);
        // still going: again is the same run
        let same = ask(true);
        assert_eq!(
            (same.standing, id_of(&same)),
            (ImplementStanding::Deduplicated, first_id.clone())
        );
        // ended: again is the next attempt, a new execution
        let _ = ctx.executions.cancel(&first_id, "test");
        let ended = snapshot(&first_id);
        let second = ask(true);
        assert_eq!(second.idempotency_key, "implement-I0001-attempt-2");
        assert_eq!(second.standing, ImplementStanding::Queued);
        let second_id = id_of(&second);
        assert_ne!(second_id, first_id);
        assert_eq!(
            snapshot(&first_id),
            ended,
            "the first attempt's record is unchanged"
        );
        // without again, a request is answered the latest attempt's run
        let plain = ask(false);
        assert_eq!(
            (plain.idempotency_key.as_str(), id_of(&plain)),
            ("implement-I0001-attempt-2", second_id.clone())
        );
        // its outcome becomes unknown: a plain request is still answered it, nothing runs it
        let store = ctx.executions.store();
        store.publish(
            &second_id,
            crate::execution::EventPayload::Claimed {
                holder: "a server that ended".into(),
            },
        );
        store.publish(
            &second_id,
            crate::execution::EventPayload::UnknownOutcome {
                error: crate::execution::ExecutionError {
                    code: "unavailable".into(),
                    message: "the server ended".into(),
                    suggestion: None,
                    correlation_id: second_id.to_string(),
                },
            },
        );
        let lost = snapshot(&second_id);
        let answered = ask(false);
        assert_eq!(
            (answered.standing, id_of(&answered)),
            (ImplementStanding::Deduplicated, second_id.clone())
        );
        // and implementing again is the third attempt, beside it
        let third = ask(true);
        assert_eq!(third.idempotency_key, "implement-I0001-attempt-3");
        assert_ne!(id_of(&third), second_id);
        assert_eq!(
            snapshot(&second_id),
            lost,
            "the lost run's record is unchanged"
        );
        // a page's preview of implementing again names the attempt it would start under
        let preview = devtask_start(
            &ctx,
            WorkStartInput {
                again: true,
                ..work(WorkKind::Issue, "I0001")
            },
        )
        .unwrap();
        assert_eq!(
            preview.admitted[0].idempotency_key, "implement-I0001-attempt-3",
            "still going"
        );
        let token = preview.confirmation.unwrap().token;
        let started = devtask_start(
            &ctx,
            WorkStartInput {
                again: true,
                ..confirmed(work(WorkKind::Issue, "I0001"), &token)
            },
        )
        .unwrap();
        assert_eq!(id_of(&started.started[0]), id_of(&third));
    }

    /// A worker ended by a signal this run did not send ends the run interrupted, and it was
    /// named beside the journal while it ran (I4885).
    #[test]
    fn a_worker_stopped_by_a_signal_nobody_here_sent_ends_its_run_interrupted() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let store = Arc::clone(ctx.executions.store());
        store.open_journal(repo.root()).unwrap();
        let id = crate::execution::ExecutionId::fresh();
        store.create(
            id.clone(),
            RUN,
            "A run",
            serde_json::json!({}),
            true,
            crate::execution::Actor::of(crate::execution::ActorKind::Internal),
            crate::execution::engine::repository_of(&ctx),
        );
        let inside = ctx.reporting(crate::execution::Progress::reporting(
            Arc::clone(&store),
            id.clone(),
            Arc::new(std::sync::atomic::AtomicBool::new(false)),
        ));
        let dir = tempfile::tempdir().unwrap();
        let file = store.worker_file(&id).unwrap();
        let body = format!("sleep 0.3; cat '{}'; echo; kill -9 $$", file.display());
        let killed = script(dir.path(), "killed.sh", &body);
        let minute = std::time::Duration::from_secs(60);
        match run_adapter(&inside, &bare_run(dir.path(), &killed), minute, &[]) {
            Err(CapabilityError::Internal(m)) => assert!(
                m.starts_with(
                    "interrupted: the worker was ended by a signal, which this run did not send"
                ),
                "{m}"
            ),
            other => panic!("{other:?}"),
        }
        let named = events_of(&ctx, &id).into_iter().find_map(|e| match e {
            crate::execution::EventPayload::Log { message, .. } if message.starts_with('{') => {
                serde_json::from_str::<crate::execution::WorkerRecord>(&message).ok()
            }
            _ => None,
        });
        assert!(
            named.is_some_and(|w| w.pid > 0),
            "the worker was named while it ran"
        );
        assert!(!file.exists(), "and no longer once it ended");
    }

    /// A lost run of `devtask.run` on `branch`, its kept steps `steps`, as a restart leaves it.
    fn lost_run(
        ctx: &Context,
        branch: &str,
        steps: &[(&str, bool, &str)],
    ) -> crate::execution::ExecutionId {
        use crate::execution::EventPayload;
        let store = ctx.executions.store();
        let id = crate::execution::ExecutionId::fresh();
        store.create(
            id.clone(),
            RUN,
            "A run",
            serde_json::json!({
                "issue": "I0001", "branch": branch, "worktree": "/wt", "worker": "adapter:x",
            }),
            true,
            crate::execution::Actor::of(crate::execution::ActorKind::Internal),
            crate::execution::engine::repository_of(ctx),
        );
        store.publish(&id, EventPayload::Started);
        for (name, ok, detail) in steps {
            store.publish(
                &id,
                EventPayload::StepStarted {
                    name: name.to_string(),
                    title: name.to_string(),
                },
            );
            store.publish(
                &id,
                EventPayload::StepCompleted {
                    name: name.to_string(),
                    ok: *ok,
                    detail: Some(detail.to_string()),
                },
            );
        }
        store.publish(
            &id,
            EventPayload::UnknownOutcome {
                error: crate::execution::ExecutionError {
                    code: "unavailable".into(),
                    message: "the server ended".into(),
                    suggestion: None,
                    correlation_id: id.to_string(),
                },
            },
        );
        id
    }

    fn reconcile(
        ctx: &Context,
        id: &crate::execution::ExecutionId,
    ) -> Result<Value, CapabilityError> {
        ctx.execute(
            "executions.reconcile",
            serde_json::json!({ "id": id.to_string() }),
        )
    }

    /// What a lost run left behind decides its outcome, and what does not decide it is said
    /// and leaves it unknown; nothing is run again (I4885).
    #[test]
    fn an_outcome_that_is_not_known_is_reconciled_from_what_the_run_left_behind() {
        let repo = planned_with(&[]);
        let forge = with_forge(&repo);
        let ctx = repo.context().unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(repo.root())
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let head = git(&["rev-parse", "HEAD"]);
        git(&[
            "push",
            "-q",
            "origin",
            "HEAD:refs/heads/feature/I0001-pushed",
        ]);
        git(&[
            "push",
            "-q",
            "origin",
            "HEAD:refs/heads/feature/I0001-unvouched",
        ]);

        // its push was kept, and origin holds the branch: succeeded, and deliverable
        let pushed = lost_run(
            &ctx,
            "feature/I0001-pushed",
            &[
                ("validation", true, "1 command(s) passed"),
                ("push", true, "feature/I0001-pushed at x"),
            ],
        );
        let delivery = ctx.executions.store();
        delivery.create(
            crate::execution::ExecutionId::fresh(),
            "devtask.deliver",
            "Deliver",
            serde_json::json!({ "execution": pushed.to_string() }),
            true,
            crate::execution::Actor::of(crate::execution::ActorKind::Internal),
            crate::execution::engine::repository_of(&ctx),
        );
        let answer = reconcile(&ctx, &pushed).unwrap();
        assert_eq!(answer["outcome"], "succeeded", "{answer}");
        let found = answer["found"].to_string();
        assert!(
            found.contains(&format!("origin holds feature/I0001-pushed at {head}")),
            "{found}"
        );
        assert!(found.contains("record its push passing"), "{found}");
        assert!(
            found.contains("a delivery of this run is held here"),
            "{found}"
        );
        let run = ctx.executions.store().get(&pushed).unwrap();
        let report: RunReport = serde_json::from_value(run.output.unwrap()).unwrap();
        assert_eq!(report.pushed.unwrap().commit, head);
        assert!(run.diagnostics.iter().all(|d| d.code == "reconciled"));

        // its validation was kept failing: failed, nothing pushed by it
        let invalid = lost_run(
            &ctx,
            "feature/I0001-invalid",
            &[("validation", false, "`sh x` exited 1")],
        );
        let answer = reconcile(&ctx, &invalid).unwrap();
        assert_eq!(answer["outcome"], "failed");
        let error = ctx.executions.store().get(&invalid).unwrap().error.unwrap();
        assert_eq!(error.code, "validation_failed");

        // nothing kept, and origin holds no such branch: it did not deliver
        let nothing = lost_run(&ctx, "feature/I0001-nothing", &[]);
        let answer = reconcile(&ctx, &nothing).unwrap();
        assert_eq!(answer["outcome"], "failed");
        assert!(answer["found"]
            .to_string()
            .contains("origin holds no branch feature/I0001-nothing"));
        assert!(answer["found"]
            .to_string()
            .contains("no delivery of this run is held here"));
        assert_eq!(
            ctx.executions
                .store()
                .get(&nothing)
                .unwrap()
                .error
                .unwrap()
                .code,
            "not_delivered"
        );

        // origin holds a branch nothing of the run vouches for: said, and still unknown
        let unvouched = lost_run(&ctx, "feature/I0001-unvouched", &[]);
        let answer = reconcile(&ctx, &unvouched).unwrap();
        assert_eq!(answer["outcome"], "unknown_outcome", "{answer}");
        assert_eq!(
            ctx.executions
                .store()
                .get(&unvouched)
                .unwrap()
                .diagnostics
                .len(),
            4
        );

        // an outcome that is known, a capability with no evidence, and no such run are refused
        match reconcile(&ctx, &pushed) {
            Err(CapabilityError::Refused(m)) => assert!(m.starts_with("not_unknown: "), "{m}"),
            other => panic!("{other:?}"),
        }
        let demo = crate::execution::ExecutionId::fresh();
        let store = ctx.executions.store();
        store.create(
            demo.clone(),
            "executions.demonstrate",
            "Demo",
            serde_json::json!({}),
            true,
            crate::execution::Actor::of(crate::execution::ActorKind::Internal),
            crate::execution::engine::repository_of(&ctx),
        );
        store.publish(&demo, crate::execution::EventPayload::Started);
        store.publish(
            &demo,
            crate::execution::EventPayload::UnknownOutcome {
                error: crate::execution::ExecutionError {
                    code: "unavailable".into(),
                    message: "m".into(),
                    suggestion: None,
                    correlation_id: demo.to_string(),
                },
            },
        );
        match reconcile(&ctx, &demo) {
            Err(CapabilityError::Refused(m)) => assert!(m.starts_with("no_evidence: "), "{m}"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            reconcile(&ctx, &crate::execution::ExecutionId::fresh()),
            Err(CapabilityError::NotFound(_))
        ));
        assert!(matches!(
            ctx.execute("executions.reconcile", serde_json::json!({ "id": "nope" })),
            Err(CapabilityError::InvalidInput(_))
        ));
        drop(forge);

        // a repository whose origin cannot be asked: said, and the outcome stays unknown
        let alone = planned_with(&[]);
        let ctx = alone.context().unwrap();
        let lost = lost_run(
            &ctx,
            "feature/I0001-x",
            &[("push", true, "feature/I0001-x at y")],
        );
        let answer = reconcile(&ctx, &lost).unwrap();
        assert_eq!(answer["outcome"], "unknown_outcome");
        assert!(
            answer["found"]
                .to_string()
                .contains("origin could not be asked"),
            "{answer}"
        );
    }

    /// A run of the issue under no key, or under a key that names no attempt of it, is no
    /// attempt: a request starts under the issue's default key until a run of an attempt is
    /// held, and then under that attempt's (I4885).
    #[test]
    fn a_run_under_no_key_or_a_foreign_key_is_no_attempt_of_its_issue() {
        use crate::execution::{Actor, ActorKind, ExecutionId, Idempotency, Seed};
        let repo = crate::synthetic::SyntheticRepository::planned();
        let ctx = repo.context().unwrap();
        let store = ctx.executions.store();
        let input = || serde_json::json!({ "issue": "I0001" });
        let seed = || Seed {
            capability: RUN,
            title: "A run",
            input: input(),
            cancellable: true,
            actor: Actor::of(ActorKind::Internal),
            repository: crate::execution::engine::repository_of(&ctx),
        };
        let keyed = |key: &str| {
            Some(Idempotency {
                key: IdempotencyKey::parse(key).unwrap(),
                digest: key.to_string(),
            })
        };
        store.create(
            ExecutionId::fresh(),
            RUN,
            "A run",
            input(),
            true,
            Actor::of(ActorKind::Internal),
            crate::execution::engine::repository_of(&ctx),
        );
        store
            .create_once(ExecutionId::fresh(), seed(), keyed("click-7"))
            .unwrap();
        assert_eq!(key_for(&ctx, "I0001", false), default_key("I0001"));
        assert_eq!(key_for(&ctx, "I0001", true), default_key("I0001"));
        store
            .create_once(
                ExecutionId::fresh(),
                seed(),
                keyed(&attempt_key("I0001", 2)),
            )
            .unwrap();
        assert_eq!(key_for(&ctx, "I0001", false), attempt_key("I0001", 2));
    }

    /// A request that panicked while it held its key's gate leaves the gate poisoned, and
    /// the next request under that key still takes it and is answered (I4878).
    #[test]
    fn a_key_whose_gate_a_panic_poisoned_is_still_answered() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let repository = crate::execution::engine::repository_of(&ctx).id;
        let gate = one_at_a_time(&repository, Gate::Key, "k-poisoned");
        let held = Arc::clone(&gate);
        let _ = std::thread::spawn(move || {
            let _guard = held.lock().unwrap();
            panic!("a request that panicked under its key");
        })
        .join();
        assert!(gate.is_poisoned());
        let answer = implement(
            &ctx,
            &request("I0001", Some("k-poisoned")),
            worker_of(&ctx),
            &roomy(),
            Default::default(),
        )
        .unwrap();
        assert_eq!(answer.idempotency_key, "k-poisoned");
        assert_eq!(answer.standing, ImplementStanding::Queued);
    }

    /// A run of `RUN` for I0001 on `ctx`, started and with `steps` kept after `lines` lines
    /// of output, read back as the store holds it.
    fn run_with_output(
        ctx: &Context,
        lines: usize,
        steps: &[(&str, bool, &str)],
    ) -> crate::execution::Execution {
        use crate::execution::{EventPayload, LogStream};
        let store = ctx.executions.store();
        let id = crate::execution::ExecutionId::fresh();
        store.create(
            id.clone(),
            RUN,
            "A run",
            serde_json::json!({ "issue": "I0001", "branch": "feature/I0001-long" }),
            true,
            crate::execution::Actor::of(crate::execution::ActorKind::Internal),
            crate::execution::engine::repository_of(ctx),
        );
        store.publish(&id, EventPayload::Started);
        for n in 0..lines {
            store.publish(
                &id,
                EventPayload::Log {
                    stream: LogStream::Handler,
                    message: format!("line {n}"),
                },
            );
        }
        for (name, ok, detail) in steps {
            store.publish(
                &id,
                EventPayload::StepCompleted {
                    name: name.to_string(),
                    ok: *ok,
                    detail: Some(detail.to_string()),
                },
            );
        }
        store.get(&id).unwrap()
    }

    /// A lost run's kept events are read past their first page: a validation kept failing
    /// after more than a thousand lines of output still decides that it failed (I4885).
    #[test]
    fn a_lost_run_is_reconciled_from_every_page_of_its_kept_events() {
        let repo = planned_with(&[]);
        let ctx = repo.context().unwrap();
        let run = run_with_output(&ctx, 1_200, &[("validation", false, "`sh x` exited 1")]);
        assert!(
            ctx.executions
                .store()
                .events(&run.id, 0, 1_000)
                .unwrap()
                .more
        );
        let (found, outcome) = reconcile_run(&ctx, &run);
        assert_eq!(
            found[0].summary,
            "the kept events record its validation failing: `sh x` exited 1"
        );
        match outcome {
            Some(crate::execution::EventPayload::Failed { error }) => {
                assert_eq!(error.code, "validation_failed")
            }
            other => panic!("{other:?}"),
        }
    }

    /// A run whose every event the store's bound dropped has nothing kept to read: no
    /// validation and no push are said to be kept, and nothing decides its outcome (I4885).
    #[test]
    fn a_run_whose_events_were_all_dropped_keeps_nothing_to_reconcile_from() {
        let repo = planned_with(&[]);
        let mut ctx = (*repo.context().unwrap()).clone();
        ctx.executions = Arc::new(crate::execution::ExecutionEngine::new(
            crate::execution::Limits {
                max_events: 0,
                ..crate::execution::Limits::default()
            },
        ));
        let run = run_with_output(&ctx, 0, &[("validation", false, "`sh x` exited 1")]);
        assert!(ctx
            .executions
            .store()
            .events(&run.id, 0, 1_000)
            .unwrap()
            .events
            .is_empty());
        let (found, outcome) = reconcile_run(&ctx, &run);
        assert_eq!(found[0].summary, "the kept events record no validation");
        assert_eq!(found[1].summary, "the kept events record no push");
        assert!(outcome.is_none(), "{outcome:?}");
    }

    /// A git that ends without a word while asking origin is said not to have answered,
    /// rather than with an empty reason (I4885).
    #[test]
    fn an_origin_that_ends_git_without_a_word_is_said_not_to_have_answered() {
        let dir = tempfile::tempdir().unwrap();
        let (up, work) = (dir.path().join("up"), dir.path().join("w"));
        let git = |args: &[&str]| {
            assert!(std::process::Command::new("git")
                .args(args)
                .status()
                .unwrap()
                .success());
        };
        git(&["init", "-q", "--bare", up.to_str().unwrap()]);
        git(&["init", "-q", work.to_str().unwrap()]);
        let w = work.to_str().unwrap();
        git(&["-C", w, "remote", "add", "origin", up.to_str().unwrap()]);
        // the program origin is asked through ends the git that asked it, and says nothing
        git(&[
            "-C",
            w,
            "config",
            "remote.origin.uploadpack",
            "kill -9 $PPID; true",
        ]);
        assert_eq!(
            remote_branch(&work, "feature/x"),
            Err("git ls-remote did not answer within 30 s".to_string())
        );
    }
}
