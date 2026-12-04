//! The `integration` module: the pull-request integration queue, projected (ADR 0101), and
//! the trains of stacked pull requests in it (ADR 0138).
//!
//! Six questions, all read-only and all offline but the dry-run proof. Each renders the queue
//! [`crate::integration::queue_of`] builds from the last recorded forge observation and
//! this clone's fetched master — the value `majordomus prs status` prints — so the HTTP
//! route, the MCP tool, the Cockpit and the command line cannot disagree. None reaches the
//! network: observing the forge is `majordomus prs refresh`, and merging is
//! `majordomus prs drain`, both command-line operations of the same module, because a
//! capability that writes the repository or a remote must be declared as one and the
//! shared server does not take that on.

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{
    BenchmarkPolicy, CachePolicy, CliExposure, Exposure, Stability, WaiverReason,
};
use crate::capability::module::ModuleDescriptor;
use crate::integration::{
    drain::{
        CleanupItem, IntegrationEvent, IntegrationLease, IntegrationLeaseState, LeftBranchReport,
    },
    metrics::{self, IntegrationThroughput},
    IntegrationQueue, PullRequestAssessment,
};
use crate::{capability, module};

use super::{get, mcp, Empty};

/// The queue, or why there is none.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct IntegrationStatus {
    /// Whether a forge observation is recorded in this checkout.
    pub observed: bool,
    /// Why there is no queue, when there is none.
    pub reason: Option<String>,
    /// The queue.
    pub queue: Option<IntegrationQueue>,
    /// The base branch's integration lease as an observer reads it: `None` when nobody
    /// holds it (or nothing is observed, so no base is known).
    #[serde(default)]
    pub lease: Option<IntegrationLeaseState>,
    /// The last merge the executor recorded, from the audit trail.
    #[serde(default)]
    pub last_merge: Option<IntegrationEvent>,
    /// How fast the executor has turned work into master over the last
    /// [`THROUGHPUT_WINDOW_DAYS`] days, folded from the same trail.
    pub throughput: IntegrationThroughput,
}

/// How long CI takes on the open pull requests, or why it is not known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IntegrationTimings {
    /// Whether a forge observation is recorded in this checkout.
    pub observed: bool,
    /// Why there are no timings, when there are none.
    pub reason: Option<String>,
    /// The timings measured from the observation, when there is one.
    pub timings: Option<crate::integration::timings::CiTimings>,
}

/// What cleanup would do, decided offline: the pull requests it would close or leave for a
/// person, from the recorded observation, and the last branch report `prs cleanup` recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IntegrationCleanup {
    /// Whether a forge observation is recorded in this checkout.
    pub observed: bool,
    /// Why there is no plan, when there is none.
    pub reason: Option<String>,
    /// When the forge was observed, when it was.
    pub observed_at: Option<String>,
    /// The plan, in rank order: `would_close` for what is provably on master or superseded by
    /// a successor that landed, `left_for_a_person` for weak evidence and for what a person
    /// marked obsolete. Nothing here closes anything.
    pub items: Vec<CleanupItem>,
    /// The branches merged pull requests left on origin, as `prs cleanup` last read them;
    /// `None` when it never ran in this checkout. Never read from the network here.
    pub branches: Option<LeftBranchReport>,
    /// How old that report is, in seconds, when its time reads.
    pub branches_age_seconds: Option<u64>,
}

/// [`IntegrationCleanup`] for the checkout at `root`, at `now` (seconds since the epoch):
/// [`crate::integration::drain::cleanup_plan`] over [`crate::integration::queue_of`], which
/// writes nothing, and the recorded branch report with its age. No network, no write.
pub fn cleanup_status(root: &Path, now: u64) -> IntegrationCleanup {
    let branches = crate::integration::drain::recorded_left_branches(root);
    let branches_age_seconds = branches
        .as_ref()
        .and_then(|b| crate::peers::epoch_seconds(&b.read_at))
        .and_then(|at| u64::try_from(at).ok())
        .map(|at| now.saturating_sub(at));
    match crate::integration::queue_of(root) {
        Ok(q) => IntegrationCleanup {
            observed: true,
            reason: None,
            observed_at: Some(q.observed_at.clone()),
            items: crate::integration::drain::cleanup_plan(&q),
            branches,
            branches_age_seconds,
        },
        Err(reason) => IntegrationCleanup {
            observed: false,
            reason: Some(reason),
            observed_at: None,
            items: Vec::new(),
            branches,
            branches_age_seconds,
        },
    }
}

/// The window [`IntegrationStatus::throughput`] is folded over.
pub const THROUGHPUT_WINDOW_DAYS: u64 = 7;

/// One pull request to explain.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PullRequestExplainInput {
    /// The pull request number.
    pub number: u64,
}

impl BenchmarkCases for PullRequestExplainInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![NamedCase::new(
            "a-number",
            PullRequestExplainInput { number: 1 },
        )]
    }
}

/// One pull request's assessment and rank, or why it has none.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct IntegrationExplanation {
    /// Whether the pull request is in the observed queue.
    pub found: bool,
    /// Why not, when not.
    pub reason: Option<String>,
    /// Its position in the ranked queue, 1-based.
    pub rank: Option<usize>,
    /// How many open pull requests were ranked.
    pub of: usize,
    /// When the forge was observed.
    pub observed_at: Option<String>,
    /// The assessment.
    pub assessment: Option<PullRequestAssessment>,
}

/// The input of `integration.ci_janitor`: the snapshot its adapter wrote.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CiJanitorInput {
    /// The snapshot file (a [`crate::integration::janitor::JanitorSnapshot`] as JSON), read
    /// against the working directory: what `scripts/ci/release-path janitor` observed.
    pub snapshot: String,
}

impl BenchmarkCases for CiJanitorInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        // nothing: the capability is waived because its input is a snapshot of the forge that
        // a benchmark host does not have; the decision is proved by integration::janitor's tests
        Vec::new()
    }
}

/// The audit trail.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct IntegrationEvents {
    /// Every recorded integration action, oldest first.
    pub events: Vec<IntegrationEvent>,
}

fn root(ctx: &Context) -> &Path {
    Path::new(&ctx.index.repository.root)
}

fn integration_queue(ctx: &Context, _: Empty) -> Result<IntegrationStatus, CapabilityError> {
    let root = root(ctx);
    let trail = crate::integration::drain::events(root);
    let last_merge = trail
        .iter()
        .rev()
        .find(|e| e.action == crate::integration::drain::IntegrationAction::MergeSucceeded)
        .cloned();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let throughput = metrics::throughput(&trail, now, THROUGHPUT_WINDOW_DAYS);
    Ok(match crate::integration::queue_of(root) {
        Ok(q) => IntegrationStatus {
            observed: true,
            reason: None,
            lease: IntegrationLease::read(root, &q.base).ok().flatten(),
            queue: Some(q),
            last_merge,
            throughput,
        },
        Err(reason) => IntegrationStatus {
            observed: false,
            reason: Some(reason),
            queue: None,
            lease: None,
            last_merge,
            throughput,
        },
    })
}

fn integration_explain(
    ctx: &Context,
    input: PullRequestExplainInput,
) -> Result<IntegrationExplanation, CapabilityError> {
    let q = match crate::integration::queue_of(root(ctx)) {
        Ok(q) => q,
        Err(reason) => {
            return Ok(IntegrationExplanation {
                found: false,
                reason: Some(reason),
                rank: None,
                of: 0,
                observed_at: None,
                assessment: None,
            })
        }
    };
    let rank = q
        .assessments
        .iter()
        .position(|a| a.number == input.number)
        .map(|i| i + 1);
    Ok(IntegrationExplanation {
        found: rank.is_some(),
        reason: rank.is_none().then(|| {
            format!(
                "#{} is not among the {} open pull request(s) observed",
                input.number, q.tallies.open
            )
        }),
        rank,
        of: q.assessments.len(),
        observed_at: Some(q.observed_at.clone()),
        assessment: q.get(input.number).cloned(),
    })
}

fn integration_events(ctx: &Context, _: Empty) -> Result<IntegrationEvents, CapabilityError> {
    Ok(IntegrationEvents {
        events: crate::integration::drain::events(root(ctx)),
    })
}

fn integration_cleanup(ctx: &Context, _: Empty) -> Result<IntegrationCleanup, CapabilityError> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Ok(cleanup_status(root(ctx), now))
}

fn integration_timings(ctx: &Context, _: Empty) -> Result<IntegrationTimings, CapabilityError> {
    Ok(match crate::integration::load_observation(root(ctx)) {
        Ok(Some(obs)) => IntegrationTimings {
            observed: true,
            reason: None,
            timings: Some(crate::integration::timings::timings(&obs)),
        },
        Ok(None) => IntegrationTimings {
            observed: false,
            reason: Some(
                "no forge observation is recorded in this checkout; majordomus prs refresh".into(),
            ),
            timings: None,
        },
        Err(e) => IntegrationTimings {
            observed: false,
            reason: Some(e),
            timings: None,
        },
    })
}

fn integration_ci_janitor(
    _: &Context,
    input: CiJanitorInput,
) -> Result<crate::integration::janitor::JanitorDecision, CapabilityError> {
    let text = std::fs::read_to_string(&input.snapshot).map_err(|e| {
        CapabilityError::InvalidInput(format!(
            "the snapshot {} cannot be read: {e}",
            input.snapshot
        ))
    })?;
    let snapshot: crate::integration::janitor::JanitorSnapshot = serde_json::from_str(&text)
        .map_err(|e| {
            CapabilityError::InvalidInput(format!(
                "the snapshot {} is not one: {e}",
                input.snapshot
            ))
        })?;
    Ok(crate::integration::janitor::decide(&snapshot))
}

fn integration_trains(
    ctx: &Context,
    _: Empty,
) -> Result<crate::integration::train::TrainsView, CapabilityError> {
    Ok(crate::integration::train::trains_of(root(ctx)))
}

fn integration_prove_dry_run(
    ctx: &Context,
    _: Empty,
) -> Result<crate::integration::proof::DryRunProof, CapabilityError> {
    crate::integration::proof::prove_dry_run(root(ctx)).map_err(CapabilityError::Refused)
}

/// The `integration` module.
pub fn module() -> ModuleDescriptor {
    module! {
        id: "integration",
        title: "Pull-request integration",
        description: "Every open pull request classified against the current master — ready, needs refresh, waiting for checks, review or a dependency, draft, needs repair, conflicting, blocked, unsafe (auto-merge armed), redundant (its work is on master already), superseded (by a declared successor that landed, named in superseded_by), possibly redundant, other base or unknown — each with the master and head it was decided against, its reasons, its evidence, its risk and its overlaps, ranked deterministically; and the audit trail of the executor that merges the next provably safe one, one at a time. The relation to master is decided by git with this repository's own merge drivers, because the forge cannot run the derived-file driver. Read from the last recorded forge observation; the one exception is the dry-run proof, which observes the forge itself because the observation is part of what it proves moves nothing.",
        stability: Stability::Experimental,
        capabilities: [
            capability! {
                id: "integration.queue",
                title: "The integration queue",
                description: "The ranked queue: the repository, the base and the master commit every assessment was decided against, when the forge was observed, the policy in force (the branch protection's required checks and reviews, the label policy, the merge method: a merge commit, or none when the repository allows none), every open pull request's assessment in rank order — an actionable one with how long it has waited for the executor and how often another was chosen instead — the next merge, the pull requests that need master brought in, the starving ones, the tallies by disposition and lane, and the diagnostics, a stale observation first; beside it, who holds the base branch's integration lease and the last merge the executor recorded. `observed: false` with the reason when this checkout has recorded no observation.",
                input: Empty,
                output: IntegrationStatus,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_pull_requests"),
                    http: get("/api/v1/pull-requests"),
                    cli: Some(CliExposure { path: vec!["prs".into(), "status".into()] }),
                },
                tags: ["integration", "pull-requests", "git", "queue"],
                cache: CachePolicy::Disabled,
                handler: integration_queue,
            },
            capability! {
                id: "integration.explain",
                title: "Why one pull request is where it is",
                description: "One pull request's assessment — disposition, lane, reasons, every gate of the policy with whether it passed, next action, the master and head it was decided against and when the forge was observed, required checks, review, relation to master, dependencies, overlaps, risk with its factors, and every piece of evidence — with its rank in the queue. `found: false` with the reason when it is not open or nothing is observed.",
                input: PullRequestExplainInput,
                output: IntegrationExplanation,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_pull_request_explain"),
                    http: get("/api/v1/pull-requests/explain"),
                    cli: Some(CliExposure { path: vec!["prs".into(), "explain".into()] }),
                },
                tags: ["integration", "pull-requests", "explain"],
                cache: CachePolicy::Disabled,
                handler: integration_explain,
            },
            capability! {
                id: "integration.events",
                title: "The integration audit trail",
                description: "Every action the repository's executors recorded, from any of its worktrees, oldest first: the lease taken and given back, observations, selections, stale decisions, each act's attempt before it and its outcome after — merges with the master before and after, refusals, refreshes, verification failures and closures — each with a typed action, its actor, the pull request, the head, the decision's reasons and, on an act, the evidence it was decided on. The trail is one file under the common git directory, so every worktree reads the same one.",
                input: Empty,
                output: IntegrationEvents,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_integration_events"),
                    http: get("/api/v1/pull-requests/events"),
                    cli: Some(CliExposure { path: vec!["prs".into(), "events".into()] }),
                },
                tags: ["integration", "pull-requests", "audit"],
                cache: CachePolicy::Disabled,
                handler: integration_events,
            },
            capability! {
                id: "integration.cleanup",
                title: "What cleanup would do",
                description: "The cleanup plan, decided offline from the recorded observation: every open pull request cleanup would close — redundant (its work is on master already) or superseded (by a declared successor that landed) — and every one it leaves for a person — possibly redundant (weak evidence) or obsolete (a person marked it, owner decision D3) — each with its disposition and the reasons that decided it, in rank order; beside it, the branches merged pull requests left on origin as `majordomus prs cleanup` last read them, with when and how long ago. A read: it closes, deletes and asks the forge for nothing — `majordomus prs cleanup` reads the forge and `--apply` closes. `observed: false` with the reason when this checkout has recorded no observation.",
                input: Empty,
                output: IntegrationCleanup,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_pull_requests_cleanup"),
                    http: get("/api/v1/pull-requests/cleanup"),
                    cli: None,
                },
                tags: ["integration", "pull-requests", "cleanup"],
                cache: CachePolicy::Disabled,
                handler: integration_cleanup,
            },
            capability! {
                id: "integration.timings",
                title: "How long CI takes",
                description: "How long CI takes on the open pull requests, measured from the recorded forge observation: for every check, how many of its runs started and completed, how many passed and failed, and its median, 90th percentile (nearest rank) and longest duration in seconds, the slowest median first; for every open head with a measured check, the wall time from its first check's start to its last check's completion and the check that took longest, the longest wait first; and how many runs could not be measured (still running, queued, or recorded before starts were read), which are counted and never measured as zero. A read: it asks the forge for nothing; `majordomus prs refresh` records the observation. `observed: false` with the reason when this checkout has recorded none.",
                input: Empty,
                output: IntegrationTimings,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_ci_timings"),
                    http: get("/api/v1/pull-requests/timings"),
                    cli: None,
                },
                tags: ["integration", "pull-requests", "ci", "timings"],
                cache: CachePolicy::Disabled,
                handler: integration_timings,
            },
            capability! {
                id: "integration.ci_janitor",
                title: "Which queued CI runs are dead weight",
                description: "Over one snapshot of the forge's unfinished workflow runs and open pull requests, written by `scripts/ci/release-path janitor` on the release path's schedule with the policy of .ai/repo/ci/release-path.yaml: every pull-request run of a governed workflow (validate, pr-meta) whose commit is no longer its pull request's head is cancelled as superseded; of two runs of one workflow on one commit the one furthest along is kept and the other cancelled as a duplicate; and when the trunk's validate has waited for a runner longer than the policy's minutes, every pull-request validate that holds no runner yields (cancelled, labelled ci:yielded, re-run by `release-path resume` once the trunk is no longer starved). Never acted on: a run whose event is not a pull request's (the trunk, the schedule, a dispatch), the release workflow, a record branch, the caller, and every run of a train top's current head. Each unfinished run of a governed workflow is answered as an act or as kept, with why. A pure decision: it reads the one file and reaches no network; the adapter carries the acts out.",
                input: CiJanitorInput,
                output: crate::integration::janitor::JanitorDecision,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: None,
                    http: None,
                    cli: Some(CliExposure { path: vec!["prs".into(), "janitor".into()] }),
                },
                tags: ["integration", "ci", "runners", "queue"],
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::ExternalDependency },
                handler: integration_ci_janitor,
            },
            capability! {
                id: "integration.trains",
                title: "The trains of stacked pull requests",
                description: "Every train of open pull requests — a group joined by confirmed dependencies: a base branch that is another open pull request's head, or a `Stacked on #N` / `Depends on #N` line in the body — in landing order. Per link: number, title, author, head and base branch, head commit, the forge's page and checks, disposition, lane, reasons, next action, required-check state and every check on the head, relation to master with how far behind it is and whether it carries master, the prepared head under refs/prep/<n> with whether it is the head the forge serves (pushed) or not yet (pending), its position and depth, whether its turn has come, what it stands on and what it carries, its queue rank and whether a cycle catches it. Per train: roots, tops, the next link the order allows, the edges (STACKED_ON or DEPENDS_ON, satisfied when the link below landed), and the pull requests beneath it that are no longer open. Beside them the prepared heads no train holds, the tallies and the queue's diagnostics. Read from the recorded observation, the queue `majordomus prs status` prints and the local refs: it fetches, pushes and moves nothing. `observed: false` with the reason when this checkout has recorded no observation.",
                input: Empty,
                output: crate::integration::train::TrainsView,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_pull_request_trains"),
                    http: get("/api/v1/pull-requests/trains"),
                    cli: Some(CliExposure { path: vec!["prs".into(), "trains".into()] }),
                },
                tags: ["integration", "pull-requests", "trains", "graph"],
                cache: CachePolicy::Disabled,
                handler: integration_trains,
            },
            capability! {
                id: "integration.prove_dry_run",
                title: "Proof that a dry run moves nothing",
                description: "Runs the executor's non-mutating cycle — refresh, plan, drain --dry-run and cleanup without --apply — between two snapshots of everything it could move if it were wrong: every ref origin serves, every open pull request's number, head, state and labels, the integration audit trail, the executor's lease, and every local ref outside the two namespaces the refresh mirrors. `ok` is true exactly when the snapshots are equal and refs/remotes/origin/<base> and every refs/majordomus/prs/<n> equal what origin serves. A read that reaches the network: the refresh asks the forge through the GitHub CLI and fetches the base and the pull-request heads, and like every read it rewrites the observation, relation and summary caches. It merges, closes and pushes nothing, and takes no input that could make it.",
                input: Empty,
                output: crate::integration::proof::DryRunProof,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_pull_requests_prove_dry_run"),
                    http: get("/api/v1/pull-requests/prove-dry-run"),
                    cli: Some(CliExposure { path: vec!["prs".into(), "prove-dry-run".into()] }),
                },
                tags: ["integration", "pull-requests", "proof", "live"],
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::ExternalDependency },
                handler: integration_prove_dry_run,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_capability_is_a_query_and_none_caches() {
        let m = module();
        let ids: Vec<&str> = m
            .capabilities
            .iter()
            .map(|e| e.capability.id.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "integration.queue",
                "integration.explain",
                "integration.events",
                "integration.cleanup",
                "integration.timings",
                "integration.ci_janitor",
                "integration.trains",
                "integration.prove_dry_run"
            ]
        );
        for e in m.capabilities {
            assert!(
                e.capability.kind.is_read_only(),
                "{} writes",
                e.capability.id
            );
            assert!(
                !e.capability.cache.is_enabled(),
                "{} caches",
                e.capability.id
            );
        }
    }

    /// The janitor's handler reads its snapshot file and answers the decision; a file it
    /// cannot read or parse is invalid input, never an empty decision.
    #[test]
    fn the_janitor_decides_over_its_snapshot_or_refuses_it() {
        let repo = crate::synthetic::SyntheticRepository::small().expect("a repository");
        let ctx = repo.context().expect("a context");
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("snapshot.json");
        std::fs::write(
            &file,
            r#"{"observed_at": "2026-12-03T19:30:00Z",
                "policy": {"trunk": "master", "verdict": "v", "release": "r",
                           "record_branch_prefix": "release/record-", "exempt_label": "train",
                           "workflows": ["v"], "master_wait_minutes": 30},
                "runs": [{"id": 1, "path": "v", "event": "pull_request", "head_branch": "a",
                          "head_sha": "old", "status": "queued", "created_at": "2026-12-03T18:00:00Z", "pr": 7}],
                "pulls": [{"number": 7, "head_sha": "new"}]}"#,
        )
        .unwrap();
        let input = |p: &std::path::Path| CiJanitorInput {
            snapshot: p.display().to_string(),
        };
        let d = integration_ci_janitor(&ctx, input(&file)).unwrap();
        assert_eq!(d.acts.len(), 1);
        assert!(CiJanitorInput::benchmark_cases(&CaseContext::of(&ctx)).is_empty());

        let missing = dir.path().join("none.json");
        let e = integration_ci_janitor(&ctx, input(&missing)).unwrap_err();
        assert!(
            matches!(e, CapabilityError::InvalidInput(ref m) if m.contains("cannot be read")),
            "{e:?}"
        );
        std::fs::write(&file, "{}").unwrap();
        let e = integration_ci_janitor(&ctx, input(&file)).unwrap_err();
        assert!(
            matches!(e, CapabilityError::InvalidInput(ref m) if m.contains("is not one")),
            "{e:?}"
        );
    }

    /// The timings are measured from the recorded observation when there is one, and an
    /// observation that cannot be read is said as the reason, never as no observation.
    #[test]
    fn the_timings_are_measured_from_the_observation_or_say_why_not() {
        use crate::integration::{
            state_path, store_observation, ForgeObservation, OBSERVATION_FILE, OBSERVATION_SCHEMA,
        };
        let repo = crate::synthetic::SyntheticRepository::small().expect("a repository");
        let ctx = repo.context().expect("a context");
        let root = Path::new(&ctx.index.repository.root).to_path_buf();

        let none = integration_timings(&ctx, Empty {}).unwrap();
        assert!(!none.observed && none.timings.is_none());
        assert!(none.reason.unwrap().contains("prs refresh"));

        store_observation(
            &root,
            &ForgeObservation {
                schema: OBSERVATION_SCHEMA,
                repository: "owner/repo".into(),
                base: "master".into(),
                base_sha: "0".repeat(40),
                observed_at: "2026-10-01T00:00:00Z".into(),
                required_checks: Some(vec!["ci".into()]),
                review_policy: None,
                up_to_date_required: None,
                merge_methods: Some(vec!["merge".into()]),
                pull_requests: Vec::new(),
                resolved: Default::default(),
                delete_branch_on_merge: None,
            },
        )
        .unwrap();
        let read = integration_timings(&ctx, Empty {}).unwrap();
        assert!(read.observed && read.reason.is_none(), "{read:?}");
        assert!(read.timings.is_some());

        std::fs::write(state_path(&root, OBSERVATION_FILE), "not an observation").unwrap();
        let unreadable = integration_timings(&ctx, Empty {}).unwrap();
        assert!(!unreadable.observed && unreadable.timings.is_none());
        let reason = unreadable.reason.unwrap();
        assert!(!reason.contains("prs refresh"), "{reason}");
    }
}
