//! The `plan` module: the milestone and issue model's *derivations*, projected.
//!
//! The records themselves have always been served — `majordomus://issue/I0001` returns the
//! file through `objects.get` — and that is the least interesting half of the model. What
//! makes it worth having is everything nobody authored: which issues are READY, which are
//! BLOCKED and on what, the topological waves the graph allows to run at once, the roadmap
//! order the milestone graph implies, the milestone a worker is on and the one issue to
//! take next. Until this module those lived only in `lib/plan.sh`, so an agent asking the
//! shared MCP server what to work on could be handed 184 documents and no answer.
//!
//! Every capability here reads [`crate::plan::Plan`], built on the call out of records the
//! index already holds. Nothing is cached: the plan changes under the process — a
//! transition writes a lifecycle marker into a record between two calls — and a `next`
//! that answered from a snapshot would send two workers to one issue.
//!
//! One capability here writes: `plan.transition` moves an issue through `start`, `verify`
//! and `done`. It is the first development operation of the runtime, and it is here because
//! [ADR 0040] decided that development semantics are capabilities of this registry and every
//! surface a consumer of them — not because the registry's read-only habit was an accident.
//! Until it landed, an agent could be told what to work on and had no way to say it had
//! started; the derivation and the transition were in two programs, and only one of them was
//! reachable from MCP, HTTP or the Cockpit.
//!
//! What it does not do is own the semantics. The guards are [`crate::plan::check`], the
//! resulting status is computed by the one `derive` every reader uses, and the record it
//! writes is the same `.ai/repo/project/issues/<id>.yaml` `lib/plan.sh` writes, to the byte.
//! `plan evidence` stays a command-line operation for now: it appends a block rather than
//! setting a field, and it is the next transition to converge, not this one.
//!
//! [ADR 0040]: https://github.com/korczis/prismatic-majordomus/blob/master/.ai/repo/adrs/0040-development-semantics-are-capabilities-of-one-runtime.md

use std::collections::BTreeMap;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::CapabilityKind;
use crate::capability::model::{
    BenchmarkPolicy, BenchmarkPrecondition, CachePolicy, CliExposure, Exposure, McpExposure,
    McpResource, Stability, WaiverReason,
};
use crate::capability::module::ModuleDescriptor;
use crate::plan::delivery::{self, DeliveryReading, DeliverySource, IssueDeliveryReport};
use crate::plan::drift::{self, DriftReport};
use crate::plan::flight::{self, IssueClaim, PlanFlight};
use crate::plan::{
    Plan, PlanCounts, PlanFinding, PlanIssue, PlanMilestone, PlanProject, PlanVocabulary, PlanWave,
    RecordKind, Transition, TransitionError,
};
use crate::{capability, module};

use super::{get, mcp, post, Empty};

/// The URI under which the whole derived plan is read as an MCP resource.
pub const PLAN_URI: &str = "majordomus://plan";

// ---------------------------------------------------------------- the plan, from a context

/// The derived plan of the repository this process serves. Built on the call: the plan
/// changes under the process.
///
/// A repository with no `.ai/repo/project/` answers with an empty plan rather than a
/// refusal. The shell tool exits 12 there because it is telling a person where the model
/// would live; a projection is answering what this repository holds, and "no milestones and
/// no issues" is that answer. Only a named record that does not exist is a `not found`.
fn plan_of(ctx: &Context) -> Result<Plan, CapabilityError> {
    Ok(Plan::build(&ctx.index))
}

// ---------------------------------------------------------------- inputs

/// The milestone the benchmark cases name, declared once because three case sets need it.
///
/// A repository with no plan still has to be timed on these capabilities — the coverage
/// gate counts targets, not repositories — and its OpenAPI operation still has to show an
/// example of every parameter it declares, because the examples *are* the cases and case
/// 92 refuses a parameter no case ever sets. So the fallback names a milestone that exists
/// nowhere: the empty answer is the operation being measured there, and it is the answer a
/// caller filtering on a milestone that does not exist gets.
fn case_milestone(plan: &Plan) -> String {
    plan.milestones
        .first()
        .map_or_else(|| "M000".to_string(), |m| m.id.clone())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// Which issues to answer with.
pub struct PlanIssueFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Only issues of this milestone. Default: every issue of the plan.
    pub milestone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Only issues in this derived status — `READY` for the ready set, `BLOCKED` for the
    /// blocked set. The vocabulary travels with every answer, so a caller never has to know
    /// which statuses exist.
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Only issues in this execution wave.
    pub wave: Option<u32>,
}

impl BenchmarkCases for PlanIssueFilter {
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![
            NamedCase::new("all", PlanIssueFilter::default()),
            NamedCase::new(
                "ready",
                PlanIssueFilter {
                    status: Some("READY".into()),
                    ..PlanIssueFilter::default()
                },
            ),
            NamedCase::new(
                "one-milestone",
                PlanIssueFilter {
                    milestone: Some(case_milestone(&Plan::build(ctx.index))),
                    ..PlanIssueFilter::default()
                },
            ),
        ]
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// Which part of the plan to answer about.
pub struct PlanMilestoneFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Restrict the answer to one milestone. Default: the whole plan, and for `next` the
    /// active milestone with the rest of the plan as the fallback.
    pub milestone: Option<String>,
}

impl BenchmarkCases for PlanMilestoneFilter {
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![
            NamedCase::new("whole-plan", PlanMilestoneFilter::default()),
            NamedCase::new(
                "one-milestone",
                PlanMilestoneFilter {
                    milestone: Some(case_milestone(&Plan::build(ctx.index))),
                },
            ),
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// One record of the plan.
pub struct PlanRecordInput {
    /// The id of a milestone or an issue, as its file is named (`I0001`, `work-graph-github`).
    pub id: String,
}

impl BenchmarkCases for PlanRecordInput {
    /// The fallback of `case_milestone`, for the issue half too: a repository with no
    /// plan still has to be timed on this capability, and the refusal is the operation
    /// being measured there.
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        let plan = Plan::build(ctx.index);
        vec![
            NamedCase::new(
                "issue",
                PlanRecordInput {
                    id: plan
                        .issues
                        .first()
                        .map_or_else(|| "I0001".to_string(), |i| i.id.clone()),
                },
            ),
            NamedCase::new(
                "milestone",
                PlanRecordInput {
                    id: case_milestone(&plan),
                },
            ),
        ]
    }
}

// ---------------------------------------------------------------- outputs

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
/// Issues matching a filter, with the vocabulary that names their statuses.
pub struct PlanIssueList {
    /// The matching issues, in id order.
    pub issues: Vec<PlanIssue>,
    /// How many matched.
    pub total: usize,
    /// The declared status vocabularies.
    pub statuses: PlanVocabulary,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
/// One milestone's progress, without its prose.
pub struct PlanMilestoneProgress {
    /// The identity.
    pub id: String,
    /// The derived status.
    pub status: String,
    /// One line naming the outcome.
    pub title: String,
    /// Its issues, counted by derived status.
    pub counts: PlanCounts,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
/// Where the plan stands: every milestone's progress, the milestone being executed, and the
/// one issue to take next.
pub struct PlanStatusReport {
    /// The plan's header, with the active milestone derived.
    pub project: PlanProject,
    /// The declared status vocabularies.
    pub statuses: PlanVocabulary,
    /// Every milestone, in id order.
    pub milestones: Vec<PlanMilestoneProgress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The next ready issue, when there is one.
    pub next_ready: Option<PlanIssue>,
    /// Every issue of the plan, counted by derived status.
    pub counts: PlanCounts,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
/// The execution waves, with the overlaps that serialise issues the graph would let run
/// together.
pub struct PlanWaveReport {
    /// The waves, lowest first, with the issues of each.
    pub waves: Vec<PlanWaveView>,
    /// Scope overlaps between two issues of one wave. Two issues sharing a wave is a
    /// necessary condition for running them at once, not a sufficient one: overlapping
    /// scope serialises them, and the overlap is reported here rather than left for two
    /// workers to discover in a conflict.
    pub serialised_by_scope: Vec<PlanFinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
/// One wave, with the issues in it.
pub struct PlanWaveView {
    /// The layer, from zero.
    pub wave: u32,
    /// The issues in it, in id order.
    pub issues: Vec<PlanIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
/// The one issue a worker should take now.
pub struct PlanNextIssue {
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The issue, when the plan has one that is executable.
    pub issue: Option<PlanIssue>,
    /// The milestone the search started in.
    pub active_milestone: String,
    /// Why there is none, when there is none: what to run to see what is in the way.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
/// The milestones in derived order, with the one being executed and the one after it.
pub struct PlanRoadmap {
    /// The milestones ordered by rank, then order, then id, each with the release that
    /// carried it (`released_in`). The sequence is derived from the milestone graph and the
    /// release from the release records; no list of versions is maintained anywhere.
    pub milestones: Vec<PlanMilestone>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The first unfinished, unblocked milestone in that sequence.
    pub now: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The one after it, blocked or not.
    pub next: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
/// The model's own validation: what the graph refuses and what it merely warns about.
pub struct PlanValidation {
    /// Whether the model is valid: no finding is a failure.
    pub valid: bool,
    /// How many milestones the plan holds.
    pub milestones: usize,
    /// How many issues.
    pub issues: usize,
    /// How many findings are failures.
    pub failures: usize,
    /// How many are warnings.
    pub warnings: usize,
    /// Every finding, in derivation order.
    pub findings: Vec<PlanFinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
/// One record of the plan, milestone or issue, with everything derived about it.
#[serde(untagged)]
pub enum PlanRecord {
    /// A milestone.
    PlanMilestone {
        /// The milestone, with its counts, its rank and both directions of its graph.
        milestone: Box<PlanMilestone>,
        /// Its issues in full, in id order.
        issues: Vec<PlanIssue>,
    },
    /// An issue.
    PlanIssue {
        /// The issue, with its status, its wave and both directions of its graph.
        issue: Box<PlanIssue>,
        /// The issues it waits on, in full.
        depends_on: Vec<PlanIssue>,
    },
}

// ---------------------------------------------------------------- handlers

fn plan_model(ctx: &Context, _: Empty) -> Result<Plan, CapabilityError> {
    plan_of(ctx)
}

fn plan_status(
    ctx: &Context,
    input: PlanMilestoneFilter,
) -> Result<PlanStatusReport, CapabilityError> {
    let plan = plan_of(ctx)?;
    let only = input.milestone.as_deref();
    if let Some(m) = only {
        if plan.milestone(m).is_none() {
            return Err(CapabilityError::NotFound(format!("no milestone '{m}'")));
        }
    }
    let mut counts = PlanCounts {
        total: 0,
        required: 0,
        by_status: plan.statuses.issue.iter().map(|s| (s.clone(), 0)).collect(),
    };
    for i in &plan.issues {
        if only.is_some_and(|m| i.milestone != m) {
            continue;
        }
        counts.total += 1;
        *counts.by_status.entry(i.status.clone()).or_insert(0) += 1;
    }
    counts.required = counts.total - counts.by_status.get("CANCELLED").copied().unwrap_or(0);
    Ok(PlanStatusReport {
        milestones: plan
            .milestones
            .iter()
            .filter(|m| only.is_none_or(|only| m.id == only))
            .map(|m| PlanMilestoneProgress {
                id: m.id.clone(),
                status: m.status.clone(),
                title: m.title.clone(),
                counts: m.counts.clone(),
            })
            .collect(),
        next_ready: plan.next_ready(only).cloned(),
        project: plan.project.clone(),
        statuses: plan.statuses.clone(),
        counts,
    })
}

fn plan_issues(ctx: &Context, input: PlanIssueFilter) -> Result<PlanIssueList, CapabilityError> {
    let plan = plan_of(ctx)?;
    if let Some(s) = input.status.as_deref() {
        if !plan.statuses.issue.iter().any(|v| v == s) {
            return Err(CapabilityError::InvalidInput(format!(
                "'{s}' is not an issue status; the vocabulary is {}",
                plan.statuses.issue.join(", ")
            )));
        }
    }
    let issues: Vec<PlanIssue> = plan
        .issues
        .iter()
        .filter(|i| input.milestone.as_deref().is_none_or(|m| i.milestone == m))
        .filter(|i| input.status.as_deref().is_none_or(|s| i.status == s))
        .filter(|i| input.wave.is_none_or(|w| i.wave == w))
        .cloned()
        .collect();
    Ok(PlanIssueList {
        total: issues.len(),
        issues,
        statuses: plan.statuses,
    })
}

fn plan_waves(
    ctx: &Context,
    input: PlanMilestoneFilter,
) -> Result<PlanWaveReport, CapabilityError> {
    let plan = plan_of(ctx)?;
    let only = input.milestone.as_deref();
    let view = |w: &PlanWave| PlanWaveView {
        wave: w.wave,
        issues: plan
            .issues
            .iter()
            .filter(|i| w.issues.contains(&i.id))
            .filter(|i| only.is_none_or(|m| i.milestone == m))
            .cloned()
            .collect(),
    };
    Ok(PlanWaveReport {
        waves: plan
            .waves
            .iter()
            .map(view)
            .filter(|w| !w.issues.is_empty())
            .collect(),
        serialised_by_scope: plan
            .findings
            .iter()
            .filter(|f| f.code == "scope_conflict")
            .cloned()
            .collect(),
    })
}

fn plan_next(ctx: &Context, input: PlanMilestoneFilter) -> Result<PlanNextIssue, CapabilityError> {
    let plan = plan_of(ctx)?;
    let issue = plan.next_ready(input.milestone.as_deref()).cloned();
    // "nothing is ready" and "there is nothing" are different answers: a repository whose
    // plan declares no issue was told that every one of its issues was waiting
    let declared = plan
        .issues
        .iter()
        .any(|i| input.milestone.as_deref().is_none_or(|m| i.milestone == m));
    Ok(PlanNextIssue {
        reason: issue.is_none().then(|| {
            if declared {
                "no issue is READY; every one of them waits on a dependency or on its milestone's gate"
            } else {
                "the plan declares no issue to hand out"
            }
            .to_string()
        }),
        active_milestone: input
            .milestone
            .unwrap_or_else(|| plan.project.active_milestone.clone()),
        issue,
    })
}

fn plan_roadmap(ctx: &Context, _: Empty) -> Result<PlanRoadmap, CapabilityError> {
    let plan = plan_of(ctx)?;
    // the release each milestone shipped in, from the release records: only a DONE one asks git
    let ordered: Vec<PlanMilestone> = plan
        .roadmap()
        .into_iter()
        .map(|m| PlanMilestone {
            released_in: Some(crate::plan::released_in(&ctx.index, &plan, &m.id)),
            ..m.clone()
        })
        .collect();
    let mut open = ordered
        .iter()
        .filter(|m| !matches!(m.status.as_str(), "DONE" | "CANCELLED" | "SUPERSEDED"));
    let now = open
        .next()
        .filter(|m| m.blocked_by.is_empty())
        .map(|m| m.id.clone());
    let next = if now.is_some() {
        open.next().map(|m| m.id.clone())
    } else {
        // The first open milestone is itself blocked: it is not "now", it is "next".
        ordered
            .iter()
            .find(|m| !matches!(m.status.as_str(), "DONE" | "CANCELLED" | "SUPERSEDED"))
            .map(|m| m.id.clone())
    };
    Ok(PlanRoadmap {
        milestones: ordered,
        now,
        next,
    })
}

fn plan_validate(ctx: &Context, _: Empty) -> Result<PlanValidation, CapabilityError> {
    let plan = plan_of(ctx)?;
    Ok(PlanValidation {
        valid: plan.failures() == 0,
        milestones: plan.milestones.len(),
        issues: plan.issues.len(),
        failures: plan.failures(),
        warnings: plan.warnings(),
        findings: plan.findings,
    })
}

fn plan_record(ctx: &Context, input: PlanRecordInput) -> Result<PlanRecord, CapabilityError> {
    let plan = plan_of(ctx)?;
    if let Some(m) = plan.milestone(&input.id) {
        let issues = plan
            .issues
            .iter()
            .filter(|i| i.milestone == m.id)
            .cloned()
            .collect();
        return Ok(PlanRecord::PlanMilestone {
            milestone: Box::new(m.clone()),
            issues,
        });
    }
    if let Some(i) = plan.issue(&input.id) {
        let depends_on = i
            .depends_on
            .iter()
            .filter_map(|d| plan.issue(d))
            .cloned()
            .collect();
        return Ok(PlanRecord::PlanIssue {
            issue: Box::new(i.clone()),
            depends_on,
        });
    }
    Err(CapabilityError::NotFound(format!(
        "no milestone or issue '{}'",
        input.id
    )))
}

// ---------------------------------------------------------------- plan.ids

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// What `plan.ids` is asked: the tree's declared ids (the default), or the ids a title and
/// a branch name (`named_by`).
///
/// ```
/// use majordomus_cli::capability::builtin::plan::PlanIdsInput;
///
/// let declared: PlanIdsInput = serde_json::from_str("{}").unwrap();
/// assert!(!declared.named_by && declared.title.is_none());
/// let named: PlanIdsInput = serde_json::from_value(serde_json::json!({
///     "named_by": true, "title": "feat(studio): V603 pinch zoom", "branch": "chore/plan-done-v603-u001"
/// })).unwrap();
/// assert!(named.named_by && named.branch.is_some());
/// assert!(serde_json::from_str::<PlanIdsInput>(r#"{"text":"x"}"#).is_err());
/// ```
pub struct PlanIdsInput {
    #[serde(default)]
    /// Answer which ids `title` and `branch` name, by the predicate and the scan every
    /// surface uses, instead of listing the tree's declared ids.
    pub named_by: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// With `named_by`: a title, a subject or any text to scan as it is written.
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// With `named_by`: a branch name, scanned upper-cased, so `fix/i2420-thing` names
    /// I2420 and `chore/plan-done-v603-u001` names V603 and U001 when the tree holds them.
    pub branch: Option<String>,
}

impl BenchmarkCases for PlanIdsInput {
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        let plan = Plan::build(ctx.index);
        let issue = plan
            .issues
            .first()
            .map_or_else(|| "I0001".to_string(), |i| i.id.clone());
        vec![
            NamedCase::new("declared", PlanIdsInput::default()),
            NamedCase::new(
                "named-by",
                PlanIdsInput {
                    named_by: true,
                    title: Some(format!("feat(core): the thing ({issue})")),
                    branch: Some(format!("feature/{}-the-thing", issue.to_lowercase())),
                },
            ),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
/// Which question `plan.ids` answered, so a reader of the answer knows whether `ids` is
/// the whole tree or only what one text named: the two modes share a shape and differ in
/// what an absent id means (not declared, or not named).
///
/// ```
/// use majordomus_cli::capability::builtin::plan::PlanIdsMode;
/// assert_eq!(serde_json::to_value(PlanIdsMode::Declared).unwrap(), "declared");
/// assert_eq!(serde_json::to_value(PlanIdsMode::NamedBy).unwrap(), "named_by");
/// ```
pub enum PlanIdsMode {
    /// Every record file of the tree, by kind.
    Declared,
    /// The ids a title and a branch name.
    NamedBy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// One record id, as its file names it: the id is the file name, the kind is the
/// directory, and `shaped` says whether the grammar admits it.
///
/// ```
/// use majordomus_cli::capability::builtin::plan::PlanRecordId;
/// use majordomus_cli::plan::RecordKind;
/// let slug = PlanRecordId {
///     id: "work-graph-github".into(),
///     kind: RecordKind::Milestone,
///     shaped: false,
///     path: ".ai/repo/project/milestones/work-graph-github.yaml".into(),
/// };
/// let v = serde_json::to_value(&slug).unwrap();
/// assert_eq!(v["kind"], "milestone");
/// assert_eq!(v["shaped"], false, "a slug milestone is legal and never a candidate");
/// ```
pub struct PlanRecordId {
    /// The id: the file's name without `.yaml`.
    pub id: String,
    /// `issue` or `milestone`: the directory the file lives in.
    pub kind: RecordKind,
    /// Whether the id has the grammar's shape, a capital letter and three or more digits.
    /// An issue without it is refused by `plan validate`; a milestone without it is a slug
    /// milestone (`work-graph-github`), which is legal and never a candidate on any surface.
    pub shaped: bool,
    /// The record's path, relative to the root.
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
/// The answer of `plan.ids`: the one grammar, and the ids read by it. See [`ids_of`] for
/// what each mode fills.
///
/// ```
/// use majordomus_cli::capability::builtin::plan::{ids_of, PlanIds, PlanIdsInput, PlanIdsMode};
/// let root = tempfile::tempdir().unwrap();
/// let issues = root.path().join(".ai/repo/project/issues");
/// std::fs::create_dir_all(&issues).unwrap();
/// std::fs::write(issues.join("V603.yaml"), "id: V603\n").unwrap();
/// let answer: PlanIds = ids_of(root.path(), PlanIdsInput::default());
/// assert_eq!(answer.grammar, "^[A-Z][0-9]{3,}$");
/// assert_eq!(answer.mode, PlanIdsMode::Declared);
/// assert_eq!(answer.ids.len(), 1);
/// assert!(answer.unresolved.is_empty() && answer.malformed.is_empty());
/// ```
pub struct PlanIds {
    /// The record id grammar, as the issue schema states it: `^[A-Z][0-9]{3,}$`.
    pub grammar: String,
    /// Which question was answered.
    pub mode: PlanIdsMode,
    /// The ids: every record of the tree (`declared`, issues then milestones, each in the
    /// repository's canonical order), or the ids the text names in the order they first
    /// appear (`named_by`), each once.
    pub ids: Vec<PlanRecordId>,
    /// `named_by`: the words with the shape of an id that name no record of the tree, such
    /// as `I0999` in a title whose record nobody wrote. Always empty for `declared`.
    pub unresolved: Vec<String>,
    /// `declared`: the issues whose id does not have the shape — what `plan validate`
    /// refuses, naming each. Always empty for `named_by`.
    pub malformed: Vec<String>,
}

/// The record files of one kind under `root`, by id in canonical order: nothing but the
/// directory is read, so an id the index refused (a schema violation drops a record) is
/// still here to be named.
fn declared_ids(root: &Path, kind: RecordKind) -> Vec<PlanRecordId> {
    let dir = kind.directory();
    let mut names: Vec<String> = std::fs::read_dir(root.join(&dir))
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let id = name.strip_suffix(".yaml")?;
                    (!id.is_empty() && e.path().is_file()).then(|| id.to_string())
                })
                .collect()
        })
        .unwrap_or_default();
    crate::order::canonical_strings(&mut names);
    names
        .into_iter()
        .map(|id| PlanRecordId {
            shaped: crate::plan::has_record_shape(&id),
            path: format!("{dir}/{id}.yaml"),
            id,
            kind,
        })
        .collect()
}

fn plan_ids(ctx: &Context, input: PlanIdsInput) -> Result<PlanIds, CapabilityError> {
    Ok(ids_of(Path::new(&ctx.index.repository.root), input))
}

/// The answer of `plan.ids` for the checkout at `root`: the one function behind the
/// capability and `majordomus plan ids`. It reads the two record directories and nothing
/// else — no index, no git — because the shell tool asks it on every `plan validate` and
/// the forge adapter once per pull request, and two directory listings must not cost an
/// index of four thousand objects.
///
/// ```
/// use majordomus_cli::capability::builtin::plan::{ids_of, PlanIdsInput};
/// use majordomus_cli::plan::RecordKind;
/// let root = tempfile::tempdir().unwrap();
/// let project = root.path().join(".ai/repo/project");
/// std::fs::create_dir_all(project.join("issues")).unwrap();
/// std::fs::create_dir_all(project.join("milestones")).unwrap();
/// std::fs::write(project.join("issues/V603.yaml"), "id: V603\n").unwrap();
/// std::fs::write(project.join("issues/i1234.yaml"), "id: i1234\n").unwrap();
/// std::fs::write(project.join("milestones/M048.yaml"), "id: M048\n").unwrap();
///
/// // declared: every record, and the issue the grammar refuses
/// let declared = ids_of(root.path(), PlanIdsInput::default());
/// let ids: Vec<&str> = declared.ids.iter().map(|r| r.id.as_str()).collect();
/// assert_eq!(ids, ["i1234", "V603", "M048"], "issues in canonical order, then milestones");
/// assert_eq!(declared.malformed, ["i1234"]);
///
/// // named_by: the ids a title and a branch name, and the shaped words that name nothing
/// let named = ids_of(root.path(), PlanIdsInput {
///     named_by: true,
///     title: Some("fix(studio): V603 zoom, after V999".into()),
///     branch: Some("chore/plan-done-m048".into()),
/// });
/// let kinds: Vec<(&str, RecordKind)> = named.ids.iter().map(|r| (r.id.as_str(), r.kind)).collect();
/// assert_eq!(kinds, [("V603", RecordKind::Issue), ("M048", RecordKind::Milestone)]);
/// assert_eq!(named.unresolved, ["V999"]);
/// ```
pub fn ids_of(root: &Path, input: PlanIdsInput) -> PlanIds {
    let grammar = crate::plan::RECORD_ID_PATTERN.to_string();
    if !input.named_by {
        let mut ids = declared_ids(root, RecordKind::Issue);
        ids.extend(declared_ids(root, RecordKind::Milestone));
        let malformed = ids
            .iter()
            .filter(|r| r.kind == RecordKind::Issue && !r.shaped)
            .map(|r| r.id.clone())
            .collect();
        return PlanIds {
            grammar,
            mode: PlanIdsMode::Declared,
            ids,
            unresolved: Vec::new(),
            malformed,
        };
    }
    // the scan `ui::prs::issues_named` runs: the title as written, the branch upper-cased
    let mut ids: Vec<PlanRecordId> = Vec::new();
    let mut unresolved: Vec<String> = Vec::new();
    for text in [
        input.title.unwrap_or_default(),
        input.branch.unwrap_or_default().to_uppercase(),
    ] {
        let named = crate::plan::records_named(&text, root);
        for (id, kind) in named.ids {
            if !ids.iter().any(|r| r.id == id) {
                ids.push(PlanRecordId {
                    shaped: true,
                    path: format!("{}/{id}.yaml", kind.directory()),
                    id,
                    kind,
                });
            }
        }
        for word in named.unresolved {
            if !unresolved.contains(&word) {
                unresolved.push(word);
            }
        }
    }
    PlanIds {
        grammar,
        mode: PlanIdsMode::NamedBy,
        ids,
        unresolved,
        malformed: Vec::new(),
    }
}

// ---------------------------------------------------------------- the module

/// The `plan` module: the derivations of the milestone and issue model, projected once.
pub fn module() -> ModuleDescriptor {
    module! {
        id: "plan",
        title: "The plan and its derivations",
        description: "The milestone and issue model of this repository, and everything derived from it that nobody authored: the status of each record, the dependency graphs above and below the milestone boundary, the topological execution waves, the roadmap order, the milestone being executed and the one issue to take next. Status is never stored — a record says what happened to it and the status follows from that and from the state of its dependencies — so no file can contradict the graph. This capability reads; writing a lifecycle marker into a record is `plan.transition`, which declares that it writes the repository.",
        stability: Stability::BehaviorallyVerified,
        capabilities: [
            capability! {
                id: "plan.model",
                title: "The whole derived plan",
                description: "Every milestone and issue with its derived status, wave, rank, both directions of its graph and its counts; the execution waves; both dependency graphs as edges; every validation finding; and the plan's header with the active milestone derived. The one value every other capability of this module answers out of. Derived on every call: a transition writes a lifecycle marker into a record between two calls, and a plan answered from a snapshot would send two workers to one issue.",
                input: Empty,
                output: Plan,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: Some(McpExposure {
                        tool: Some("majordomus_plan".into()),
                        resource: Some(McpResource { uri: PLAN_URI.into(), name: "plan".into() }),
                    }),
                    http: get("/api/v1/plan"),
                    cli: None,
                },
                tags: ["plan", "project", "graph", "introspection"],
                cache: CachePolicy::Disabled,
                handler: plan_model,
            },
            capability! {
                id: "plan.status",
                title: "Where the plan stands",
                description: "Every milestone with its derived status and its issues counted by status, the milestone a worker is executing now, the next ready issue in full, and the plan's own totals. The counts are keyed by the declared vocabulary, which travels with the answer, so a status added to the engine appears here without anything being edited.",
                input: PlanMilestoneFilter,
                output: PlanStatusReport,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_status"),
                    http: get("/api/v1/plan/status"),
                    cli: None,
                },
                tags: ["plan", "project", "status"],
                cache: CachePolicy::Generation { max_entries: 16 },
                handler: plan_status,
            },
            capability! {
                id: "plan.issues",
                title: "The issues, filtered by what the graph derived",
                description: "One record per issue with its derived status, its wave, the dependencies it declares, the ones that are not DONE (plus `milestone:<id>` when the gate holds the whole outcome back), the issues that depend on it, the paths it touches and its evidence tally. Filtering by `status: READY` is the ready set and by `status: BLOCKED` the blocked set; nothing here is a separate derivation.",
                input: PlanIssueFilter,
                output: PlanIssueList,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_issues"),
                    http: get("/api/v1/plan/issues"),
                    cli: None,
                },
                tags: ["plan", "project", "issues"],
                cache: CachePolicy::Generation { max_entries: 16 },
                handler: plan_issues,
            },
            capability! {
                id: "plan.waves",
                title: "What may run at the same time",
                description: "The topological layering of the issue graph: an issue enters a wave only once every dependency has left it, so its wave is one past the longest path to it. Sharing a wave is a necessary condition for running two issues at once, not a sufficient one — overlapping scope serialises them, and every such overlap is reported beside the waves rather than left for two workers to discover in a merge conflict.",
                input: PlanMilestoneFilter,
                output: PlanWaveReport,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_waves"),
                    http: get("/api/v1/plan/waves"),
                    cli: None,
                },
                tags: ["plan", "project", "graph", "waves"],
                cache: CachePolicy::Disabled,
                handler: plan_waves,
            },
            capability! {
                id: "plan.next",
                title: "The one issue to take now",
                description: "The lowest-wave READY issue of the active milestone, highest priority first, then id. The active milestone can have nothing ready while another one does — one waiting on its own acceptance evidence, for instance — so the search widens to the whole plan rather than answering `none` and sending a worker away from work that is genuinely executable. This is what an agent asks before it starts.",
                input: PlanMilestoneFilter,
                output: PlanNextIssue,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_next"),
                    http: get("/api/v1/plan/next"),
                    cli: None,
                },
                tags: ["plan", "project", "next"],
                cache: CachePolicy::Generation { max_entries: 16 },
                handler: plan_next,
            },
            capability! {
                id: "plan.roadmap",
                title: "The milestones in derived order",
                description: "The milestone graph laid out by rank, with `order` breaking ties inside a rank only, and the first unblocked unfinished milestone as `now` and the one after it as `next`. Nothing in the sequence is authored: a milestone whose prerequisites are not real cannot be nominated, which is what makes `each step is gated by the previous one being real` an invariant rather than a sentence.",
                input: Empty,
                output: PlanRoadmap,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_roadmap"),
                    http: get("/api/v1/plan/roadmap"),
                    cli: None,
                },
                tags: ["plan", "project", "roadmap"],
                cache: CachePolicy::Generation { max_entries: 4 },
                handler: plan_roadmap,
            },
            capability! {
                id: "plan.validate",
                title: "What the model refuses",
                description: "Every finding the derivation produced, in the order it produced them: a dependency on something that is not an issue, a cycle, an issue executing ahead of its dependencies or of its milestone's gate, an issue with no acceptance criteria, evidence missing under a completion date, a lifecycle stamp its transition did not write (no seal of its plan_* event beside it), a milestone whose graph contradicts itself, two issues of one wave sharing a path. A failure means the model is invalid; a warning means it is legal and worth reading.",
                input: Empty,
                output: PlanValidation,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_validate"),
                    http: get("/api/v1/plan/validate"),
                    cli: None,
                },
                tags: ["plan", "project", "validation"],
                cache: CachePolicy::Disabled,
                handler: plan_validate,
            },
            capability! {
                id: "plan.record",
                title: "One milestone or issue, with everything derived about it",
                description: "A milestone with its issues in full, or an issue with the issues it waits on in full. The record's own prose stays where it has always been — `majordomus://issue/<id>` returns the file — and this answers what the file cannot say about itself: what its status is, where it sits in the graph, and what is between it and being executable.",
                input: PlanRecordInput,
                output: PlanRecord,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_record"),
                    http: get("/api/v1/plan/record"),
                    cli: None,
                },
                tags: ["plan", "project", "issues", "milestones"],
                cache: CachePolicy::Disabled,
                handler: plan_record,
            },
            capability! {
                id: "plan.transition",
                kind: CapabilityKind::Command,
                title: "Move one issue through the lifecycle",
                description: "Record that execution of an issue began (`start`), that implementation is complete with evidence outstanding (`verify`), or that it is finished (`done`). One field of the issue's own record is stamped, the seal of its event is written beside it, and the event is appended to the ledger; a stamp without that seal moves no status. The move is refused when the model says it is illegal — an issue that is not READY cannot start, one that was never ACTIVE cannot be verified, and one that was never started, whose dependencies are unfinished or whose required evidence is absent cannot be done — and the refusal names what is in the way. The status that comes back is derived from the record afterwards, not announced by the move: a `done` whose evidence is missing leaves the issue in VERIFY and says so.",
                input: PlanTransitionInput,
                output: PlanTransitionResult,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_transition"),
                    http: post("/api/v1/plan/transition"),
                    cli: None,
                },
                tags: ["plan", "project", "issues", "lifecycle"],
                // Every case is a refusal chosen from an issue's own status (see the cases
                // below), so a plan with no issue has no case to give: there the only answer
                // is a lookup miss, which times an error path rather than the operation. The
                // requirement is therefore declared conditional here, where it lives, and a
                // plan that holds an issue and yields no case is still `missing`.
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::RequiredWhen {
                    precondition: BenchmarkPrecondition::PlanHoldsAnIssue,
                },
                handler: plan_transition,
            }
            // The one thing its kind cannot say: this writes a tracked record. The exposure
            // ceiling of every surface is derived from the effect, so a transition that
            // claimed only this process's memory would be projected wherever a peer
            // announcement is, which is not the same permission.
            .writes_repository(),
            capability! {
                id: "plan.delivery",
                title: "How far each issue's work has travelled",
                description: "For every issue (or one), the furthest delivery stage proved — none, branch, pr_open, merged, released, deployed — each with the object that proved it and when it was observed: the branch that names the issue (by id, the I1405 rule, or by its slug), the open pull request in the recorded forge observation, the newest commit in the trunk's history that names it (a merge by its pull-request title or branch, any other commit by its subject, never by its body), the first release record (`.ai/repo/releases/v*.yaml`) whose commit contains that merge, and the published `latest.json` that names that release or a later one. Beside it, the issue's declared status, so a contradiction between the stamps and the work is one comparison away. Live by default: the trunk this clone knows, every branch, the forge observation `majordomus prs refresh` recorded, the release records, and the `latest.json` of the commit the last Pages deployment published. With `at`, the merges of that commit's history and the tree's release records and nothing live — every branch, forge and deployment source is reported unread — so only merged and released can be proved and the answer is a function of the commit alone. With `at` and `merge_title`, `merge_branch` or `merge_number`, that commit is read as the merge into the trunk of that pull request, as the forge's merge commit will name it, judged against its first parent when it is a merge (a test merge) and against where it leaves the trunk otherwise (a head), and the source `anticipated_merge` says so: a pull request is judged by what its merge will prove before it lands (I4634). A merge subject of the landing seat's combined top, `Merge #<n> (<branch>) into the combined top on <sha>`, names its member's pull request and branch. A source that was not read is reported unread with its reason, never as none: an issue it could have moved further is not settled and names it. Inferred on every call and stored nowhere; it never writes a stamp.",
                input: PlanDeliveryInput,
                output: IssueDeliveryReport,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_delivery"),
                    http: get("/api/v1/plan/delivery"),
                    cli: Some(CliExposure { path: vec!["plan".into(), "delivery".into()] }),
                },
                tags: ["plan", "project", "delivery", "git", "provenance"],
                cache: CachePolicy::Disabled,
                handler: plan_delivery,
            },
            capability! {
                id: "plan.flight",
                title: "Where the work is now",
                description: "The milestones with work in flight, the one the graph allows next, and the latest release as the releases themselves say it, read live on every call (ADR 0166, decision 4). Now is every open milestone holding an open issue with an open pull request that names it (`plan.delivery`'s `pr_open`), a live mesh claim made for it, or a declared ACTIVE status, each with those issues, why they are in flight, their declared status beside their inferred stage, and the objects that prove it (branch, pull request, merge commit, release tag, published `latest.json`, claim), linked on the forge where the forge has them. Next is the first open milestone in the plan's order that is not now and whose unfinished prerequisites are all now. The latest release is the highest stable version among the release records, the `v*` tags of this clone and the `latest.json` the last successful Pages deployment published, so a release whose record merged after its tag is not shown older than it is; `executable_tagged` says whether the answering executable's own version is tagged. `milestone` adds that milestone with every one of its issues. A source that was not read (the forge, the publication, the mesh outside a server) is named with its reason, never treated as empty.",
                input: PlanFlightInput,
                output: PlanFlight,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_flight"),
                    http: get("/api/v1/plan/flight"),
                    cli: None,
                },
                tags: ["plan", "project", "delivery", "release", "mesh"],
                cache: CachePolicy::Disabled,
                handler: plan_flight,
            },
            capability! {
                id: "plan.drift",
                title: "Where the plan's stamps contradict the delivered work",
                description: "Every contradiction between an issue's declared status and its delivery (plan.delivery), each with the objects that prove it: `merged_not_recorded` — READY, BLOCKED or ACTIVE, with a merge on the trunk naming it (pull request, merge commit, release) and no open pull request naming it; `active_without_work` — ACTIVE since before the window, with no branch, pull request, merge or live mesh claim naming it; `done_without_trace` — DONE with no merge naming it, advisory because record-only issues exist. Each finding carries its age, whether it is past the window `.ai/repo/ci/plan.yaml` declares (`drift.window`, seconds), the sources that were not read and could have dissolved it, and the command that settles it (`majordomus plan verify|done <id>`). With `gate`, judged as a gate: on a `head` every merged_not_recorded is pending; on the `trunk` one merged longer than the window ago is refused and a younger one pending; the other classes never refuse; a missing or unreadable window refuses (exit 12); refusals fail the gate (exit 10) only under `drift.enforcement: blocking`, and are reported with exit 0 under `advisory`. Observed live, or `at` a commit as plan.delivery is. Inferred on every call; it never writes a stamp.",
                input: PlanDriftInput,
                output: DriftReport,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_drift"),
                    http: get("/api/v1/plan/drift"),
                    cli: Some(CliExposure { path: vec!["plan".into(), "drift".into()] }),
                },
                tags: ["plan", "project", "delivery", "drift", "gate"],
                cache: CachePolicy::Disabled,
                handler: plan_drift,
            },
            capability! {
                id: "plan.ids",
                title: "The record ids, by the one grammar",
                description: "The record id grammar declared once — a capital letter and three or more digits, the issue schema's pattern — and the ids read by it (I2901). By default every record file of the tree, issues then milestones, each with its kind (the directory it lives in, never its first letter), whether it has the shape, and its path; `malformed` names every issue whose id does not, which is what `plan validate` refuses. With `named_by`, the ids a `title` and a `branch` name, by the predicate and the scan every surface uses (the branch read upper-cased, an id found inside a component), each resolved against the tree's record files — shape alone is never enough, so a word shaped like an id whose record nobody wrote is `unresolved`, never an id. Shell, awk and script callers take their ids from here and spell no pattern of their own.",
                input: PlanIdsInput,
                output: PlanIds,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_ids"),
                    http: get("/api/v1/plan/ids"),
                    cli: Some(CliExposure { path: vec!["plan".into(), "ids".into()] }),
                },
                tags: ["plan", "project", "issues", "milestones", "identity"],
                cache: CachePolicy::Disabled,
                handler: plan_ids,
            },
            capability! {
                id: "plan.allocate",
                kind: CapabilityKind::Command,
                title: "Reserve the next issue, case or ADR number",
                description: "One number of the kind asked (`issue`, `case`, `adr`), reserved for one mesh session by one exclusive claim on the identifier's own key, `id:<kind>/<number>`. The candidate is one past the highest number this tree, the sibling worktrees, every ref and every reservation the mesh journal remembers hold, or the caller's `at_least` when that is higher; a number another session's claim already holds is skipped and its holder named, and a source that could not be read refuses the allocation (`source_unread`). On one runtime the claim is admitted under the admission lock, so two allocations at once answer two numbers; across linked runtimes two claims made before they sync are both admitted and the fold names one winner, whose loser allocates again (fencing is mesh-journal-converges' work). Writes this runtime's mesh journal only, never the repository; the reservation ends with its session or `mesh release`.",
                input: super::allocate::AllocateInput,
                output: super::allocate::Allocation,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_plan_allocate"),
                    http: post("/api/v1/plan/allocate"),
                    cli: None,
                },
                tags: ["plan", "mesh", "identity", "allocation"],
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::TransientState },
                handler: super::allocate::allocate,
            },
        ],
    }
}

// ---------------------------------------------------------------- plan.delivery

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// Which issues, and as of when: the input of `plan.delivery`.
///
/// Both fields are optional, and an unknown one is refused rather than ignored, so a caller
/// who misspells `at` is not silently answered live.
///
/// ```
/// use majordomus_cli::capability::builtin::plan::PlanDeliveryInput;
///
/// let every: PlanDeliveryInput = serde_json::from_str("{}").unwrap();
/// assert!(every.issue.is_none() && every.at.is_none(), "live, every issue");
/// let one: PlanDeliveryInput =
///     serde_json::from_value(serde_json::json!({ "issue": "I2740", "at": "HEAD" })).unwrap();
/// assert_eq!((one.issue.as_deref(), one.at.as_deref()), (Some("I2740"), Some("HEAD")));
/// assert!(serde_json::from_str::<PlanDeliveryInput>(r#"{"commit":"HEAD"}"#).is_err());
/// ```
pub struct PlanDeliveryInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// One issue id (`I2740`). Default: every issue of the plan. An id the plan does not
    /// declare is not found, never answered as `none`.
    pub issue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Observe as of this commit (`HEAD`, a sha, a ref): its history and the tree's release
    /// records, and nothing live — no branch, forge, deployment or clock. Default: live.
    pub at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// With `at`: read that commit as the merge into the trunk of a pull request with this
    /// title (I4634), named as the forge's merge commit will name it, so a pull request is
    /// judged by what its merge will prove before it lands. Refused without `at`.
    pub merge_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// With `at`: the anticipated merge's head branch, without its owner, as `merge_title`.
    pub merge_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// With `at`: the anticipated merge's pull request number, as `merge_title`.
    pub merge_number: Option<u64>,
}

impl BenchmarkCases for PlanDeliveryInput {
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        let plan = Plan::build(ctx.index);
        let issue = plan
            .issues
            .first()
            .map_or_else(|| "I0001".to_string(), |i| i.id.clone());
        vec![
            NamedCase::new("every-issue", PlanDeliveryInput::default()),
            NamedCase::new(
                "one-issue-at-head",
                PlanDeliveryInput {
                    issue: Some(issue),
                    at: Some("HEAD".into()),
                    ..PlanDeliveryInput::default()
                },
            ),
        ]
    }
}

fn plan_delivery(
    ctx: &Context,
    input: PlanDeliveryInput,
) -> Result<IssueDeliveryReport, CapabilityError> {
    let plan = Plan::build(&ctx.index);
    if let Some(id) = input.issue.as_deref() {
        if plan.issue(id).is_none() {
            return Err(CapabilityError::NotFound(format!(
                "no issue '{id}' in this plan; `plan.issues` lists every one"
            )));
        }
    }
    let root = Path::new(&ctx.index.repository.root);
    let identity = crate::worktree::RepositoryIdentity::discover(root)
        .map_err(|e| CapabilityError::Refused(e.to_string()))?;
    let anticipated = (input.merge_title.is_some()
        || input.merge_branch.is_some()
        || input.merge_number.is_some())
    .then(|| delivery::AnticipatedMerge {
        pull_request: input.merge_number,
        title: input.merge_title.clone(),
        branch: input.merge_branch.clone(),
    });
    delivery::infer(
        root,
        &plan,
        identity.trunk(),
        input.at.as_deref(),
        input.issue.as_deref(),
        anticipated.as_ref(),
    )
    .map_err(CapabilityError::Refused)
}

// ---------------------------------------------------------------- plan.flight

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// Which milestone to inspect besides where the work is: the input of `plan.flight`.
///
/// ```
/// use majordomus_cli::capability::builtin::plan::PlanFlightInput;
///
/// let plain: PlanFlightInput = serde_json::from_str("{}").unwrap();
/// assert!(plain.milestone.is_none());
/// assert!(serde_json::from_str::<PlanFlightInput>(r#"{"issue":"I1"}"#).is_err());
/// ```
pub struct PlanFlightInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// A milestone id: the answer then carries it, with every one of its issues, as
    /// `inspected`. An id the plan does not declare is not found.
    pub milestone: Option<String>,
}

impl BenchmarkCases for PlanFlightInput {
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        // a repository with no milestone yet still shows what `milestone` takes: the
        // placeholder id, as `plan.delivery` falls back to I0001 when there is no issue
        let plan = Plan::build(ctx.index);
        let milestone = plan
            .milestones
            .first()
            .map_or_else(|| "M001".to_string(), |m| m.id.clone());
        vec![
            NamedCase::new("where-the-work-is", PlanFlightInput::default()),
            NamedCase::new(
                "one-milestone-inspected",
                PlanFlightInput {
                    milestone: Some(milestone),
                },
            ),
        ]
    }
}

fn plan_flight(ctx: &Context, input: PlanFlightInput) -> Result<PlanFlight, CapabilityError> {
    let plan = Plan::build(&ctx.index);
    if let Some(id) = input.milestone.as_deref() {
        if plan.milestone(id).is_none() {
            return Err(CapabilityError::NotFound(format!(
                "no milestone '{id}' in this plan; `plan.roadmap` lists every one"
            )));
        }
    }
    let root = Path::new(&ctx.index.repository.root);
    let identity = crate::worktree::RepositoryIdentity::discover(root)
        .map_err(|e| CapabilityError::Refused(e.to_string()))?;
    // the claims are the mesh's, and the mesh runs in a server; elsewhere it is unread
    let claims = match ctx.mesh.cooperation() {
        Some(c) => Ok(c
            .state()
            .claims
            .into_iter()
            .filter(|c| c.state.is_live())
            .filter_map(|c| c.issue.map(|issue| IssueClaim { issue, key: c.key }))
            .collect()),
        // an inactive cooperation always says why
        None => Err(ctx.mesh.cooperation_status().reason.unwrap_or_default()),
    };
    flight::observe(
        root,
        &plan,
        identity.trunk(),
        claims,
        input.milestone.as_deref(),
    )
    .map_err(CapabilityError::Refused)
}

// ---------------------------------------------------------------- plan.drift

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
/// Which tree a `plan.drift` gate judges.
///
/// ```
/// use majordomus_cli::capability::builtin::plan::DriftGate;
/// assert_eq!(serde_json::to_value(DriftGate::Trunk).unwrap(), "trunk");
/// assert_eq!(serde_json::from_str::<DriftGate>(r#""head""#).unwrap(), DriftGate::Head);
/// ```
pub enum DriftGate {
    /// A head: not the shared plan, so every merged_not_recorded is pending.
    Head,
    /// The trunk: merged work unrecorded past the window is refused.
    Trunk,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// Which issues, as of when, and judged as which gate: the input of `plan.drift`.
///
/// ```
/// use majordomus_cli::capability::builtin::plan::{DriftGate, PlanDriftInput};
///
/// let every: PlanDriftInput = serde_json::from_str("{}").unwrap();
/// assert!(every.issue.is_none() && every.at.is_none() && every.gate.is_none());
/// let gate: PlanDriftInput = serde_json::from_value(serde_json::json!({ "gate": "trunk" })).unwrap();
/// assert_eq!(gate.gate, Some(DriftGate::Trunk));
/// assert!(serde_json::from_str::<PlanDriftInput>(r#"{"gate":"main"}"#).is_err());
/// assert!(serde_json::from_str::<PlanDriftInput>(r#"{"window":60}"#).is_err());
/// ```
pub struct PlanDriftInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// One issue id. Default: every issue of the plan.
    pub issue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Observe as of this commit, as `plan.delivery` does. Default: live.
    pub at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Judge as a gate on a `head` or on the `trunk`. Default: report only, exit 0.
    pub gate: Option<DriftGate>,
}

impl BenchmarkCases for PlanDriftInput {
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        let plan = Plan::build(ctx.index);
        let issue = plan
            .issues
            .first()
            .map_or_else(|| "I0001".to_string(), |i| i.id.clone());
        vec![
            NamedCase::new("every-issue", PlanDriftInput::default()),
            NamedCase::new(
                "one-issue-at-head-as-trunk-gate",
                PlanDriftInput {
                    issue: Some(issue),
                    at: Some("HEAD".into()),
                    gate: Some(DriftGate::Trunk),
                },
            ),
        ]
    }
}

/// The live mesh claims that name an issue, by issue, and the source that says so.
fn issue_claims(ctx: &Context) -> (Option<BTreeMap<String, String>>, DeliverySource) {
    let Some(c) = ctx.mesh.cooperation() else {
        // an inactive cooperation always says why
        let reason = ctx.mesh.cooperation_status().reason.unwrap_or_default();
        return (
            None,
            DeliverySource {
                name: "claims".into(),
                state: DeliveryReading::Unread,
                detail: reason,
                observed_at: None,
            },
        );
    };
    let mut by_issue: BTreeMap<String, String> = BTreeMap::new();
    let state = c.state();
    for claim in state.claims.iter().filter(|c| c.state.is_live()) {
        if let Some(issue) = claim.issue.as_deref() {
            by_issue
                .entry(issue.trim().to_string())
                .or_insert_with(|| claim.key.clone());
        }
    }
    let detail = format!("{} issue(s) named by a live mesh claim", by_issue.len());
    (
        Some(by_issue),
        DeliverySource {
            name: "claims".into(),
            state: DeliveryReading::Read,
            detail,
            observed_at: None,
        },
    )
}

fn plan_drift(ctx: &Context, input: PlanDriftInput) -> Result<DriftReport, CapabilityError> {
    let plan = Plan::build(&ctx.index);
    if let Some(id) = input.issue.as_deref() {
        if plan.issue(id).is_none() {
            return Err(CapabilityError::NotFound(format!(
                "no issue '{id}' in this plan; `plan.issues` lists every one"
            )));
        }
    }
    let root = Path::new(&ctx.index.repository.root);
    let identity = crate::worktree::RepositoryIdentity::discover(root)
        .map_err(|e| CapabilityError::Refused(e.to_string()))?;
    let delivered = delivery::infer(
        root,
        &plan,
        identity.trunk(),
        input.at.as_deref(),
        input.issue.as_deref(),
        None,
    )
    .map_err(CapabilityError::Refused)?;
    let started: BTreeMap<String, String> = plan
        .issues
        .iter()
        .map(|i| (i.id.clone(), i.started_at.clone()))
        .collect();
    let (claims, claims_source) = issue_claims(ctx);
    Ok(drift::judge(
        delivered,
        &started,
        claims.as_ref(),
        claims_source,
        drift::read_window(root),
        input.gate,
    ))
}

// ---------------------------------------------------------------- plan.transition

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// The input of `plan.transition`: which issue to move, and which way.
///
/// Two fields and no third. There is no timestamp — the move is stamped with the moment it
/// happened, never with one the caller supplies, because a lifecycle a caller can backdate
/// is not a record of what happened. There is no force or reason field either: a transition
/// the model refuses is refused, and the way to make it legal is to satisfy the guard rather
/// than to ask past it.
///
/// ```
/// use majordomus_cli::capability::builtin::plan::PlanTransitionInput;
/// use majordomus_cli::plan::Transition;
///
/// // The wire form an MCP client or an HTTP POST sends.
/// let input: PlanTransitionInput =
///     serde_json::from_str(r#"{"issue":"I0001","transition":"done"}"#).unwrap();
/// assert_eq!(input.issue, "I0001");
/// assert_eq!(input.transition, Transition::Done);
/// assert_eq!(input.transition.field(), "completed_at");
/// assert_eq!(input.transition.event(), "plan_done");
///
/// // Unknown fields are refused rather than ignored: a caller that misspells `transition`
/// // is told so instead of having its move silently dropped.
/// assert!(serde_json::from_str::<PlanTransitionInput>(
///     r#"{"issue":"I0001","transition":"done","force":true}"#).is_err());
/// ```
pub struct PlanTransitionInput {
    /// The issue to move, by its id — which is also its file name.
    pub issue: String,
    /// Which move: `start`, `verify` or `done`.
    pub transition: Transition,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
/// What one transition did.
///
/// `from` and `to` are both derived statuses, read before and after the write. They are
/// reported rather than assumed because the move does not determine the status on its own:
/// `done` on a record whose evidence is incomplete leaves it in VERIFY, and the caller is
/// told that rather than told it succeeded.
///
/// ```
/// use majordomus_cli::capability::builtin::plan::PlanTransitionResult;
///
/// // What a `done` looks like when the record's required evidence is not all present: the
/// // call succeeded, the field was written, and the issue is still in VERIFY. A caller that
/// // read only the absence of an error would report this as finished; a caller that reads
/// // `to` knows better, which is why the field is here.
/// let held: PlanTransitionResult = serde_json::from_str(r#"{
///     "issue":"I0001","transition":"done","from":"VERIFY","to":"VERIFY",
///     "field":"completed_at","at":"2026-09-11T12:00:00Z","event":"plan_done"
/// }"#).unwrap();
/// assert_eq!(held.to, "VERIFY", "the status is derived from the record, not from the move");
///
/// // `next_ready` is absent when the plan has none left to hand out, which is ordinary
/// // rather than an error, so it is omitted rather than spelled as an empty string.
/// assert!(held.next_ready.is_none());
/// ```
pub struct PlanTransitionResult {
    /// The issue that moved.
    pub issue: String,
    /// The move that was performed.
    pub transition: Transition,
    /// The status the issue was in before.
    pub from: String,
    /// The status it is in now, derived from the record as written.
    pub to: String,
    /// The field that was stamped.
    pub field: String,
    /// The timestamp written into it, and into `updated_at`.
    pub at: String,
    /// The ledger event appended.
    pub event: String,
    /// The issue a worker should take next, derived after the move. Absent when the plan
    /// has none — which after a `start` is the ordinary case, because the issue just taken
    /// is no longer READY.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_ready: Option<String>,
}

/// The benchmark cases of the one capability here that writes.
///
/// Every case is a refusal, and that is deliberate rather than a gap. A case is *executed* —
/// by `majordomus bench` against this repository, and by the HTTP and MCP suites against a
/// fixture — so a case that moved an issue would change the plan every time the suite ran,
/// and a measurement whose cost is a changed record is not a measurement. The runner states
/// the principle that makes this sound: *"a refusal is an answer, and answering is the work
/// a benchmark exists to measure"*, and only `Internal` is fatal.
///
/// The refusal path is also the honest thing to time: it builds the plan, resolves the issue
/// and evaluates the guard, which is everything the write path does except the two syscalls
/// at the end.
///
/// The refusal must be a *refusal* and not a lookup miss. An earlier version named an issue
/// that could not exist, which answered 404 rather than 422, and `tests/http_serve.rs` holds
/// every route to answering its own cases — 200, or 422 for a command that turns a caller
/// down. Choosing the move from the record keeps the case inside that contract.
///
/// So a plan with no issue yields no case, and the handler is not bent to make one: naming
/// an issue the plan does not have is `NotFound` whether or not the plan holds other issues,
/// and a 422 that appeared only when the plan is empty would make the same request's answer
/// depend on records it never named. The descriptor declares the requirement conditional on
/// `BenchmarkPrecondition::PlanHoldsAnIssue` instead, and coverage reports it inapplicable in
/// such a repository — and missing, as before, in one whose plan holds an issue.
impl BenchmarkCases for PlanTransitionInput {
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        let plan = Plan::build(ctx.index);
        // The move that this issue's own status refuses. Every issue has one: a READY issue
        // cannot be verified, and an issue in any other status cannot be started. So the
        // case is chosen from the record rather than from a status this repository happens
        // to hold today, and it stays a refusal whatever the plan looks like when it runs.
        let refused_move = |i: &PlanIssue| {
            if i.status == "READY" {
                Transition::Verify
            } else {
                Transition::Start
            }
        };
        plan.issues
            .first()
            .map(|i| {
                vec![NamedCase::new(
                    "refused-by-status",
                    PlanTransitionInput {
                        issue: i.id.clone(),
                        transition: refused_move(i),
                    },
                )]
            })
            .unwrap_or_default()
    }
}

fn plan_transition(
    ctx: &Context,
    input: PlanTransitionInput,
) -> Result<PlanTransitionResult, CapabilityError> {
    let plan = Plan::build(&ctx.index);
    let before = plan
        .issue(&input.issue)
        .ok_or_else(|| {
            CapabilityError::NotFound(format!(
                "no issue '{}'; plan.issues lists every one",
                input.issue
            ))
        })?
        .status
        .clone();

    // The record's own file, as the index recorded it. Located here rather than composed
    // from the id so that there is one answer to where a record lives.
    let rel = ctx
        .index
        .objects
        .iter()
        .find(|o| o.kind == crate::plan::ISSUE && o.identity == input.issue)
        .map(|o| o.provenance.path.clone())
        .ok_or_else(|| {
            CapabilityError::NotFound(format!(
                "issue '{}' is in the plan but no object carries its file",
                input.issue
            ))
        })?;

    let root = Path::new(&ctx.index.repository.root);
    let events = ctx
        .index
        .share
        .as_ref()
        .map(|s| s.join("events.yaml"))
        .ok_or_else(|| {
            CapabilityError::Refused(
                "this index was built without a share directory, so the event vocabulary cannot be read; a transition may not write an event it cannot validate".into(),
            )
        })?;
    let vocabulary = crate::ledger::Vocabulary::load(&events)
        .map_err(|e| CapabilityError::Refused(e.to_string()))?;

    let at = crate::ledger::now();
    crate::plan::transition(
        root,
        &root.join(&rel),
        &ctx.index,
        &plan,
        &input.issue,
        input.transition,
        &at,
        &vocabulary,
        &ctx.index.repository.git,
    )
    .map_err(|e| match e {
        TransitionError::NoSuchIssue(_) => CapabilityError::NotFound(e.to_string()),
        TransitionError::Refused(_) => CapabilityError::Refused(e.to_string()),
        TransitionError::Write { .. } => CapabilityError::Refused(e.to_string()),
    })?;

    // What the plan says now, through the same derivation every reader uses.
    let after = Plan::after(&ctx.index, &input.issue, input.transition, &at);
    Ok(PlanTransitionResult {
        to: after
            .issue(&input.issue)
            .map(|i| i.status.clone())
            .unwrap_or_default(),
        next_ready: after.next_ready(None).map(|i| i.id.clone()),
        issue: input.issue,
        transition: input.transition,
        from: before,
        field: input.transition.field().to_string(),
        at,
        event: input.transition.event().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The declared ids are the record files and nothing else in the directories, and the
    /// issues whose id has not the shape are named; what a text names is answered once, though
    /// its title and its branch both say it.
    #[test]
    fn the_ids_are_the_record_files_and_each_is_named_once() {
        let dir = tempfile::tempdir().unwrap();
        for (kind, file) in [
            (RecordKind::Issue, "V603.yaml"),
            (RecordKind::Issue, "i1234.yaml"),
            (RecordKind::Issue, "README.md"),
            (RecordKind::Milestone, "the-goal.yaml"),
        ] {
            let d = dir.path().join(kind.directory());
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(file), "x: y\n").unwrap();
        }
        let declared = ids_of(dir.path(), PlanIdsInput::default());
        let ids: Vec<&str> = declared.ids.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["i1234", "V603", "the-goal"]);
        assert_eq!(declared.malformed, ["i1234"], "a slug milestone is none");
        let named = ids_of(
            dir.path(),
            PlanIdsInput {
                named_by: true,
                title: Some("fix: V603 after V999".into()),
                branch: Some("fix/v603-v999".into()),
            },
        );
        assert_eq!(named.ids.len(), 1);
        assert_eq!(named.unresolved, ["V999"]);
    }

    /// The declaration is the only place these names exist; every projection derives from
    /// it. This is the assertion a refactor that dropped an exposure would fail.
    #[test]
    fn the_declaration_yields_the_projections_it_claims() {
        let m = module();
        assert_eq!(m.id.as_str(), "plan");
        let expected: &[(&str, &str, &str)] = &[
            ("plan.model", "majordomus_plan", "/api/v1/plan"),
            (
                "plan.status",
                "majordomus_plan_status",
                "/api/v1/plan/status",
            ),
            (
                "plan.issues",
                "majordomus_plan_issues",
                "/api/v1/plan/issues",
            ),
            ("plan.waves", "majordomus_plan_waves", "/api/v1/plan/waves"),
            ("plan.next", "majordomus_plan_next", "/api/v1/plan/next"),
            (
                "plan.roadmap",
                "majordomus_plan_roadmap",
                "/api/v1/plan/roadmap",
            ),
            (
                "plan.validate",
                "majordomus_plan_validate",
                "/api/v1/plan/validate",
            ),
            (
                "plan.record",
                "majordomus_plan_record",
                "/api/v1/plan/record",
            ),
            (
                "plan.transition",
                "majordomus_plan_transition",
                "/api/v1/plan/transition",
            ),
            (
                "plan.delivery",
                "majordomus_plan_delivery",
                "/api/v1/plan/delivery",
            ),
            (
                "plan.flight",
                "majordomus_plan_flight",
                "/api/v1/plan/flight",
            ),
            ("plan.drift", "majordomus_plan_drift", "/api/v1/plan/drift"),
            ("plan.ids", "majordomus_plan_ids", "/api/v1/plan/ids"),
            (
                "plan.allocate",
                "majordomus_plan_allocate",
                "/api/v1/plan/allocate",
            ),
        ];
        let ids: Vec<&str> = m
            .capabilities
            .iter()
            .map(|e| e.capability.id.as_str())
            .collect();
        let want: Vec<&str> = expected.iter().map(|(id, _, _)| *id).collect();
        assert_eq!(ids, want);
        for (executable, (id, tool, path)) in m.capabilities.iter().zip(expected) {
            let exposure = &executable.capability.exposure;
            assert_eq!(
                exposure.mcp.as_ref().and_then(|m| m.tool.as_deref()),
                Some(*tool),
                "{id} lost or renamed its MCP tool"
            );
            assert_eq!(
                exposure.http.as_ref().map(|h| h.path.as_str()),
                Some(*path),
                "{id} lost or renamed its HTTP route"
            );
            // a transition changes the plan between two calls; it is a write, and a write
            // makes the next reading of the repository a new generation, so an answer is
            // kept, if at all, per generation and never across one
            assert!(
                matches!(
                    executable.capability.cache,
                    CachePolicy::Disabled | CachePolicy::Generation { .. }
                ),
                "{id} may cache only per generation: a transition changes the plan between two calls"
            );
        }
        let resource = m.capabilities[0]
            .capability
            .exposure
            .mcp
            .as_ref()
            .and_then(|m| m.resource.as_ref());
        assert_eq!(resource.map(|r| r.uri.as_str()), Some(PLAN_URI));
    }

    /// Two capabilities of the module write, and they are named here: `plan.transition`
    /// writes a tracked record, `plan.allocate` (I3040) only this runtime's mesh journal.
    ///
    /// This assertion used to read "every capability is a query", which was the registry's
    /// contract until [ADR 0040] made development semantics capabilities of this runtime. It
    /// is kept rather than deleted, and inverted rather than loosened: a module that reads
    /// the plan and one that changes it are different things to depend on, and the next
    /// capability to gain a write should have to say so here.
    ///
    /// [ADR 0040]: https://github.com/korczis/prismatic-majordomus/blob/master/.ai/repo/adrs/0040-development-semantics-are-capabilities-of-one-runtime.md
    #[test]
    fn the_transition_and_the_allocation_are_the_writers() {
        let m = module();
        let writers: Vec<&str> = m
            .capabilities
            .iter()
            .filter(|e| !e.capability.kind.is_read_only())
            .map(|e| e.capability.id.as_str())
            .collect();
        assert_eq!(writers, ["plan.transition", "plan.allocate"]);
        let repository: Vec<&str> = m
            .capabilities
            .iter()
            .filter(|e| {
                e.capability.execution.effect
                    == crate::capability::model::Effect::RepositoryMutation
            })
            .map(|e| e.capability.id.as_str())
            .collect();
        assert_eq!(
            repository,
            ["plan.transition"],
            "an allocation writes the journal, not the tree"
        );
    }

    /// A transition is an HTTP POST, never a GET.
    ///
    /// Stated separately because the projection is what a caller meets: a mutating
    /// capability reachable by GET would be followed by every crawler, prefetcher and
    /// link-checker that ever met the Cockpit.
    #[test]
    fn the_transition_is_not_reachable_by_get() {
        let e = module()
            .capabilities
            .into_iter()
            .find(|e| e.capability.id.as_str() == "plan.transition")
            .expect("the module declares plan.transition");
        let http = e.capability.exposure.http.expect("it is exposed over HTTP");
        assert_eq!(http.method.as_str(), "POST");
    }

    /// "Nothing is ready" and "there is nothing" are different answers: a plan with no
    /// issue says it declares none, and a plan whose every issue is taken says none is READY.
    #[test]
    fn nothing_ready_is_not_nothing_declared() {
        let repo = crate::synthetic::SyntheticRepository::small().expect("a repository");
        let next = plan_next(&repo.context().unwrap(), PlanMilestoneFilter::default()).unwrap();
        assert!(next.issue.is_none());
        assert_eq!(
            next.reason.as_deref(),
            Some("the plan declares no issue to hand out")
        );

        // the synthetic repository declares no plan classes; this one does, as ours does
        let sources = repo.root().join(".ai/repo/knowledge/sources.yaml");
        let mut text = std::fs::read_to_string(&sources).unwrap();
        for (class, pathspec) in [
            ("project", ".ai/repo/project/project.yaml"),
            ("milestone", ".ai/repo/project/milestones/*.yaml"),
            ("issue", ".ai/repo/project/issues/*.yaml"),
        ] {
            text.push_str(&format!(
                "  - id: {class}\n    kind: {class}\n    discovery: vcs\n    \
                 pathspec: ':(glob){pathspec}'\n    required: false\n"
            ));
        }
        std::fs::write(&sources, text).unwrap();
        let project = repo.root().join(".ai/repo/project");
        for dir in ["milestones", "issues"] {
            std::fs::create_dir_all(project.join(dir)).unwrap();
        }
        std::fs::write(
            project.join("project.yaml"),
            "schema_version: 1\nname: P\nrepository: o/r\ndefault_branch: master\n",
        )
        .unwrap();
        std::fs::write(
            project.join("milestones/M000.yaml"),
            "id: M000\ntitle: m\nslug: m\norder: 0\npriority: p1\nproblem: p\noutcome: o\n\
             acceptance_criteria:\n  - it works\nvalidation:\n  - \"true\"\n\
             evidence_required:\n  - proof\n",
        )
        .unwrap();
        // the only issue is ACTIVE: declared, and not READY
        let at = "2026-09-01T00:00:00Z";
        std::fs::write(
            project.join("issues/I0001.yaml"),
            format!(
                "id: I0001\nmilestone: M000\ntitle: t\nslug: t\npriority: p1\n\
                 profile: implementation\nobjective: o\nscope:\n  - src\n\
                 acceptance_criteria:\n  - it works\nvalidation:\n  - \"true\"\n\
                 evidence_required:\n  - proof\nstarted_at: {at}\n\
                 unsealed_stamps:\n  - started_at {at}\n"
            ),
        )
        .unwrap();
        let ctx = repo.context().unwrap();
        let plan = plan_of(&ctx).unwrap();
        assert_eq!(
            plan.issue("I0001").map(|i| i.status.as_str()),
            Some("ACTIVE")
        );
        let next = plan_next(&ctx, PlanMilestoneFilter::default()).unwrap();
        assert!(next.issue.is_none());
        assert_eq!(
            next.reason.as_deref(),
            Some(
                "no issue is READY; every one of them waits on a dependency or on its \
                 milestone's gate"
            )
        );
    }
}
