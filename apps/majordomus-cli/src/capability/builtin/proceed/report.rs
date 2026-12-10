//! `proceed.report`: where a plan that proceeds stands, drawn for the terminal it is read in.
//!
//! A session that loops on `/proceed` sees one work order at a time. The owner watching it
//! wants the whole picture at once: every milestone with how much of it is done, the issues
//! of the milestone being worked with how far each one's work has travelled, what the next
//! step selected and why, and what that answer could not read. Each of those already has an
//! owner, and this module asks them and renders; it decides nothing.
//!
//! - **The plan** (`Plan::build`): every milestone with DONE over its non-cancelled issues,
//!   and the issues of the milestone in focus with their derived status.
//! - **The decision** (`proceed.plan`, [`super::decision_of`]): the selection, its reason,
//!   its evidence, its scope, the commands that take it, and the sources it read; asked of the
//!   server holding this checkout's lease, as `proceed plan` asks it.
//! - **Delivery** (`plan.delivery`'s inference): each listed issue's furthest stage — none,
//!   branch, pr_open, merged, released, deployed — with the sources the stages were read from.
//! - **Production** (`served.show`): the commit the newest observed deployment serves, and how
//!   many commits of the trunk it does not contain.
//!
//! A source that was not read is said, as unread, with its reason; nothing here turns an
//! unread source into an empty one. The model is what every surface returns (`--format json`,
//! `GET /api/v1/proceed/report`, `majordomus_proceed_report`, `/cockpit/proceed`), and `text`
//! is its rendering at the size asked, without colour. The command line renders the same
//! model again for its own terminal, with colour when standard output is one.
//!
//! # The rendering
//!
//! [`render`] is a pure function of the model and a size: every line is at most as wide as
//! the size's width, there are at most as many lines as its height, and every column is
//! allotted from the width ([`crate::terminal::table`]), so a long milestone id is cut rather
//! than pushing the columns after it out of line. At 140 columns and wider the milestones and
//! the issues stand side by side; narrower, one above the other. When rows run out, the rows
//! shown are chosen — the milestone in focus and the selected issue first, then unfinished
//! work, then finished — and kept in the plan's order, and what is not shown is counted.
//!
//! # Why Rust and not a script
//!
//! Capabilities may be scripted (ADR 0069). This one is a renderer over four typed answers,
//! held to an exact geometry by unit tests at every size; it composes no new semantics a
//! script would make easier to change, and it is drawn on every redraw of `--watch`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::environment::text::{sanitise, truncate_with, width};
use crate::plan::Plan;
use crate::terminal::table::{Column, Table};
use crate::terminal::Size;

use super::{
    decision_of, ProceedConstraint, ProceedDecision, ProceedPlanInput, ProceedSource,
    ProceedSourceState, FINISHED,
};

/// The version of the report's shape.
pub const REPORT_SCHEMA: u32 = 1;
/// The narrowest and widest, the shortest and tallest a report is drawn at.
const WIDTH_RANGE: (usize, usize) = (16, 1000);
const HEIGHT_RANGE: (usize, usize) = (4, 500);
/// From this width the milestones and the issues stand side by side.
const SIDE_BY_SIDE: usize = 140;

// ---------------------------------------------------------------- input

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// What to ask of `proceed.report`.
pub struct ProceedReportInput {
    /// The milestone whose READY issues come first in the decision, and whose issues are listed when nothing is selected; the active milestone when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<String>,
    /// The mesh session the decision is for, whose own claims are not held against it, as for `proceed.plan`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The columns `text` is drawn in, 16 to 1000; 80 when absent. The command line passes the width of the terminal it measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// The rows `text` is drawn in, 4 to 500; 24 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

impl BenchmarkCases for ProceedReportInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![
            NamedCase::new("default", Self::default()),
            NamedCase::new(
                "a-wide-terminal",
                Self {
                    width: Some(238),
                    height: Some(59),
                    ..Self::default()
                },
            ),
        ]
    }
}

// ---------------------------------------------------------------- output

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// Where a plan that proceeds stands: the header, every milestone, the issues of the one in focus, the selection, the sources, and the rendering.
pub struct ProceedReport {
    /// The version of this shape.
    pub schema: u32,
    /// The repository, the moment, the trunk, the checkout and production.
    pub header: ReportHeader,
    /// The milestone whose issues are listed: the selected issue's, else the asked one, else the active one.
    pub focus: String,
    /// Every milestone of the plan, in the plan's order.
    pub milestones: Vec<ReportMilestone>,
    /// Every issue of the milestone in focus, in the plan's order.
    pub issues: Vec<ReportIssue>,
    /// What `proceed.plan` selected, and why.
    pub selection: ReportSelection,
    /// The delivery stages in order, the vocabulary `stage` takes; empty when delivery was not read.
    pub stages: Vec<String>,
    /// Every source the report was read from, read or not, each with what was read or why not.
    pub sources: Vec<ProceedSource>,
    /// The size `text` was drawn at.
    pub canvas: ReportCanvas,
    /// The report drawn at `canvas`, without colour: every line at most `canvas.width` columns, at most `canvas.height` lines.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// The facts above everything else.
pub struct ReportHeader {
    /// The repository's name: its primary checkout's directory.
    pub repository: String,
    /// When the report was composed, RFC 3339 in UTC.
    pub at: String,
    /// The branch of this checkout, when one is checked out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The commit this checkout is at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// The trunk the delivery stages were read against (`origin/master`), when it was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trunk: Option<String>,
    /// The commit the trunk is at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trunk_commit: Option<String>,
    /// What production serves, where it was observed.
    pub production: ReportProduction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// The commit production serves, as the newest recorded observation says it.
pub struct ReportProduction {
    /// `read` when an observation names the commit served; `unread` otherwise.
    pub state: ProceedSourceState,
    /// The deployment observed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployment: Option<String>,
    /// The commit it serves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// How many commits of the trunk the served commit does not contain, when both are in this clone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behind: Option<u32>,
    /// When it was observed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at: Option<String>,
    /// What was read, or why nothing was.
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// One milestone and how much of it is done.
pub struct ReportMilestone {
    /// Its id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its derived status.
    pub status: String,
    /// Its DONE issues.
    pub done: u32,
    /// Its issues that are not cancelled: the denominator its own status is derived over.
    pub total: u32,
    /// Whether it is the milestone in focus.
    pub focus: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// One issue of the milestone in focus.
pub struct ReportIssue {
    /// Its id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its derived status.
    pub status: String,
    /// Its furthest delivery stage; absent when delivery was not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Whether no unread source could have proved a further stage.
    pub settled: bool,
    /// Whether it is the selected issue.
    pub selected: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// What `proceed.plan` selected, and what the loop waits on.
pub struct ReportSelection {
    /// The selected issue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// Its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its milestone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<String>,
    /// The decision's one sentence.
    pub reason: String,
    /// Whether a source the decision needs was not read.
    pub provisional: bool,
    /// The selection's objective.
    pub objective: String,
    /// The evidence it has.
    pub evidence_have: u32,
    /// The evidence it needs.
    pub evidence_need: u32,
    /// The paths it touches.
    pub scope: Vec<String>,
    /// What the loop waits on: the sources the decision could not read, the READY issues passed over with what holds each, and the unfinished issues by status.
    pub waits_on: Vec<String>,
    /// The commands that take the selection; empty when nothing is selected or the decision is provisional.
    pub next: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// The size a rendering was drawn at.
pub struct ReportCanvas {
    /// Columns.
    pub width: u32,
    /// Rows.
    pub height: u32,
}

// ---------------------------------------------------------------- composition

/// Each listed issue's delivery as `plan.delivery` inferred it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Delivered {
    /// The trunk ref and its commit the history was read at.
    pub(crate) trunk: Option<(String, String)>,
    /// The stage vocabulary, in order.
    pub(crate) stages: Vec<String>,
    /// Issue id to its stage and whether it is settled.
    pub(crate) issues: BTreeMap<String, (String, bool)>,
    /// The sources the inference read, as the report states sources.
    pub(crate) sources: Vec<ProceedSource>,
}

/// Everything the report states that is not the plan or the decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Facts {
    pub(crate) repository: String,
    pub(crate) at: String,
    pub(crate) branch: Option<String>,
    pub(crate) head: Option<String>,
    pub(crate) delivery: Result<Delivered, String>,
    pub(crate) production: ReportProduction,
}

/// The milestone whose issues are listed: the selected issue's, else the asked one, else the
/// active one.
pub(crate) fn focus_of(plan: &Plan, decision: &ProceedDecision, asked: Option<&str>) -> String {
    decision
        .selected
        .as_ref()
        .map(|c| c.milestone.clone())
        .or_else(|| asked.map(str::to_string))
        .unwrap_or_else(|| plan.project.active_milestone.clone())
}

/// The report over a plan, a decision and the facts read beside them. Pure.
pub(crate) fn compose(
    plan: &Plan,
    decision: &ProceedDecision,
    facts: Facts,
    asked: Option<&str>,
    size: Size,
) -> ProceedReport {
    let focus = focus_of(plan, decision, asked);
    let selected = decision.selected.as_ref().map(|c| c.issue.as_str());
    let (delivered, delivery_sources) = match facts.delivery {
        Ok(d) => {
            let sources = d.sources.clone();
            (Some(d), sources)
        }
        Err(why) => (
            None,
            vec![ProceedSource {
                source: "delivery".into(),
                state: ProceedSourceState::Unread,
                holds: 0,
                summary: why,
            }],
        ),
    };
    let milestones = plan
        .milestones
        .iter()
        .map(|m| ReportMilestone {
            id: m.id.clone(),
            title: m.title.clone(),
            status: m.status.clone(),
            done: m.counts.by_status.get("DONE").copied().unwrap_or(0),
            total: m.counts.required,
            focus: m.id == focus,
        })
        .collect();
    let issues = plan
        .issues
        .iter()
        .filter(|i| i.milestone == focus)
        .map(|i| {
            let stage = delivered.as_ref().and_then(|d| d.issues.get(&i.id));
            ReportIssue {
                id: i.id.clone(),
                title: i.title.clone(),
                status: i.status.clone(),
                stage: stage.map(|s| s.0.clone()),
                settled: stage.is_some_and(|s| s.1),
                selected: Some(i.id.as_str()) == selected,
            }
        })
        .collect();
    let mut sources = decision.sources.clone();
    sources.extend(delivery_sources);
    sources.push(ProceedSource {
        source: "production".into(),
        state: facts.production.state,
        holds: 0,
        summary: facts.production.detail.clone(),
    });
    let (trunk, trunk_commit) = delivered
        .as_ref()
        .and_then(|d| d.trunk.clone())
        .map_or((None, None), |(t, c)| (Some(t), Some(c)));
    let mut report = ProceedReport {
        schema: REPORT_SCHEMA,
        header: ReportHeader {
            repository: facts.repository,
            at: facts.at,
            branch: facts.branch,
            head: facts.head,
            trunk,
            trunk_commit,
            production: facts.production,
        },
        focus,
        milestones,
        issues,
        selection: selection_of(decision),
        stages: delivered.map(|d| d.stages).unwrap_or_default(),
        sources,
        canvas: canvas_of(size),
        text: String::new(),
    };
    report.text = render(&report, size, size.height, Paint::PLAIN);
    report
}

/// The selection as the report states it, with what the loop waits on.
fn selection_of(d: &ProceedDecision) -> ReportSelection {
    let mut waits = Vec::new();
    for s in &d.sources {
        if matches!(
            s.state,
            ProceedSourceState::Unread | ProceedSourceState::Partial
        ) {
            waits.push(format!("{} {}", s.source, state_word(s.state)));
        }
    }
    let passed: Vec<_> = d
        .candidates
        .iter()
        .take_while(|c| !c.refused.is_empty())
        .collect();
    for c in passed.iter().take(3) {
        let r = &c.refused[0];
        waits.push(format!(
            "{} {} by {}",
            c.issue,
            constraint_word(r.constraint),
            r.holder
        ));
    }
    if passed.len() > 3 {
        waits.push(format!("{} more READY issue(s) held", passed.len() - 3));
    }
    for (status, n) in &d.waiting {
        waits.push(format!("{n} {status}"));
    }
    let c = d.selected.as_ref();
    ReportSelection {
        issue: c.map(|c| c.issue.clone()),
        title: c.map(|c| c.title.clone()),
        milestone: c.map(|c| c.milestone.clone()),
        reason: d.reason.clone(),
        provisional: d.provisional,
        objective: c
            .map(|c| c.finishes_with.objective.clone())
            .unwrap_or_default(),
        evidence_have: c.map_or(0, |c| c.finishes_with.have),
        evidence_need: c.map_or(0, |c| c.finishes_with.need),
        scope: c.map(|c| c.scope.clone()).unwrap_or_default(),
        waits_on: waits,
        next: d.next.clone(),
    }
}

fn constraint_word(c: ProceedConstraint) -> &'static str {
    match c {
        ProceedConstraint::Claimed => "claimed",
        ProceedConstraint::Named => "named",
        ProceedConstraint::ScopeHeld => "scope held",
    }
}

fn state_word(s: ProceedSourceState) -> &'static str {
    match s {
        ProceedSourceState::Read => "read",
        ProceedSourceState::Partial => "partial",
        ProceedSourceState::Unread => "unread",
        ProceedSourceState::Undeclared => "undeclared",
    }
}

/// The size asked, held to the range a report is drawn in.
pub(crate) fn size_of(input: &ProceedReportInput) -> Size {
    let clamp = |v: Option<u32>, fallback: usize, (lo, hi): (usize, usize)| {
        v.map_or(fallback, |n| usize::try_from(n).unwrap_or(hi))
            .clamp(lo, hi)
    };
    Size {
        width: clamp(input.width, crate::terminal::FALLBACK.width, WIDTH_RANGE),
        height: clamp(input.height, crate::terminal::FALLBACK.height, HEIGHT_RANGE),
    }
}

fn canvas_of(size: Size) -> ReportCanvas {
    ReportCanvas {
        width: u32::try_from(size.width).unwrap_or(u32::MAX),
        height: u32::try_from(size.height).unwrap_or(u32::MAX),
    }
}

// ---------------------------------------------------------------- the handler

pub(super) fn proceed_report(
    ctx: &Context,
    input: ProceedReportInput,
) -> Result<ProceedReport, CapabilityError> {
    let plan = Plan::build(&ctx.index);
    if let Some(m) = input.milestone.as_deref() {
        if plan.milestone(m).is_none() {
            return Err(CapabilityError::NotFound(format!(
                "no milestone '{m}' in this plan; `plan.status` lists every one"
            )));
        }
    }
    let size = size_of(&input);
    let decision = decision_of(
        ctx,
        ProceedPlanInput {
            milestone: input.milestone.clone(),
            session: input.session.clone(),
            local: false,
        },
    );
    let root = PathBuf::from(&ctx.index.repository.root);
    let focus = focus_of(&plan, &decision, input.milestone.as_deref());
    let identity = crate::worktree::RepositoryIdentity::discover(&root);
    let repository = identity
        .as_ref()
        .map(|i| i.repository_name())
        .ok()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| {
            root.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        });
    let delivery = match &identity {
        Ok(i) => delivered(&root, &plan, &focus, i.trunk()),
        Err(e) => Err(format!(
            "the delivery stages were not read: this is not a repository git can name ({e})"
        )),
    };
    let trunk_commit = delivery
        .as_ref()
        .ok()
        .and_then(|d| d.trunk.as_ref().map(|t| t.1.clone()));
    let (branch, head) = match &ctx.index.repository.git {
        crate::git::GitState::Available(g) => (g.branch.clone(), g.head.clone()),
        crate::git::GitState::Unavailable { .. } => (None, None),
    };
    let production = production_of(
        &root,
        ctx.execute("served.show", json!({})),
        trunk_commit.as_deref(),
    );
    let facts = Facts {
        repository,
        at: crate::ledger::now(),
        branch,
        head,
        delivery,
        production,
    };
    Ok(compose(
        &plan,
        &decision,
        facts,
        input.milestone.as_deref(),
        size,
    ))
}

/// The delivery of the issues of `focus`, inferred by `plan.delivery`'s machinery over the
/// plan narrowed to them, so that the report reads the history once for what it lists.
fn delivered(
    root: &Path,
    plan: &Plan,
    focus: &str,
    trunk: &crate::worktree::Trunk,
) -> Result<Delivered, String> {
    let mut only = plan.clone();
    only.issues.retain(|i| i.milestone == focus);
    let report = crate::plan::delivery::infer(root, &only, trunk, None, None, None)
        .map_err(|e| format!("the delivery stages were not read: {e}"))?;
    Ok(Delivered {
        trunk: Some((
            report.observed.trunk.clone(),
            report.observed.commit.clone(),
        )),
        stages: report
            .stages
            .iter()
            .map(|s| s.as_str().to_string())
            .collect(),
        issues: report
            .issues
            .iter()
            .map(|i| (i.issue.clone(), (i.stage.as_str().to_string(), i.settled)))
            .collect(),
        sources: report
            .sources
            .iter()
            .map(|s| ProceedSource {
                source: s.name.clone(),
                state: match s.state {
                    crate::plan::delivery::DeliveryReading::Read => ProceedSourceState::Read,
                    crate::plan::delivery::DeliveryReading::Unread => ProceedSourceState::Unread,
                },
                holds: 0,
                summary: s.detail.clone(),
            })
            .collect(),
    })
}

/// What production serves, out of `served.show`'s answer: the deployment whose newest
/// observation names a served commit and is the newest of those, and how far behind the
/// trunk that commit is.
pub(crate) fn production_of(
    root: &Path,
    answer: Result<Value, CapabilityError>,
    trunk: Option<&str>,
) -> ReportProduction {
    let unread = |detail: String| ReportProduction {
        state: ProceedSourceState::Unread,
        deployment: None,
        commit: None,
        behind: None,
        observed_at: None,
        detail,
    };
    let v = match answer {
        Ok(v) => v,
        Err(e) => return unread(format!("served.show did not answer: {e}")),
    };
    let newest = v["deployments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["observation"]["served"]["commit"].is_string())
        .max_by(|a, b| {
            let at = |d: &Value| d["observation"]["at"].as_str().unwrap_or("").to_string();
            at(a).cmp(&at(b))
        });
    let Some(d) = newest else {
        return unread(
            "no observation names the commit a deployment serves; `majordomus served observe` records one"
                .into(),
        );
    };
    let commit = d["observation"]["served"]["commit"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let behind = trunk.and_then(|t| commits_between(root, &commit, t));
    let name = d["deployment"].as_str().unwrap_or("").to_string();
    let detail = match (behind, trunk) {
        (Some(0), _) => format!("{name} serves the trunk's commit"),
        (Some(n), _) => format!("{name} serves a commit {n} commit(s) behind the trunk"),
        (None, Some(_)) => format!("{name} serves a commit this clone cannot place on the trunk"),
        (None, None) => format!("{name} serves a commit; the trunk was not read"),
    };
    ReportProduction {
        state: ProceedSourceState::Read,
        deployment: Some(name),
        commit: Some(commit),
        behind,
        observed_at: d["observation"]["at"].as_str().map(str::to_string),
        detail,
    }
}

/// How many commits `to` has that `from` does not, when git can place both.
fn commits_between(root: &Path, from: &str, to: &str) -> Option<u32> {
    if from.starts_with('-') || to.starts_with('-') {
        return None;
    }
    let out = crate::git::read_only(root)
        .args(["rev-list", "--count", &format!("{from}..{to}")])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

// ---------------------------------------------------------------- the rendering

/// How a rendering may be painted: colour (escape sequences) and characters outside ASCII.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Paint {
    pub(crate) colour: bool,
    pub(crate) unicode: bool,
}

impl Paint {
    /// No colour, Unicode: what `text` carries.
    pub(crate) const PLAIN: Paint = Paint {
        colour: false,
        unicode: true,
    };
}

/// The characters a rendering is drawn with.
struct Glyphs {
    full: &'static str,
    empty: &'static str,
    rule: &'static str,
    split: &'static str,
    selected: &'static str,
    nothing: &'static str,
    dot: &'static str,
    mark: &'static str,
    ellipsis: &'static str,
    by: &'static str,
    yes: &'static str,
    no: &'static str,
}

const UNICODE: Glyphs = Glyphs {
    full: "█",
    empty: "░",
    rule: "─",
    split: "│",
    selected: "▶",
    nothing: "▷",
    dot: " · ",
    mark: "◆",
    ellipsis: "…",
    by: "×",
    yes: "✓",
    no: "✗",
};

const ASCII: Glyphs = Glyphs {
    full: "#",
    empty: ".",
    rule: "-",
    split: "|",
    selected: ">",
    nothing: "-",
    dot: " - ",
    mark: "*",
    ellipsis: "...",
    by: "x",
    yes: "ok",
    no: "!!",
};

/// The tone a span is painted in; plain everywhere colour is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Plain,
    Dim,
    Strong,
    Title,
    Good,
    Busy,
    Ready,
    Bad,
    Mark,
}

impl Tone {
    fn sgr(self) -> &'static str {
        match self {
            Tone::Plain => "",
            Tone::Dim => "2",
            Tone::Strong => "1",
            Tone::Title => "1;36",
            Tone::Good => "32",
            Tone::Busy => "33",
            Tone::Ready => "36",
            Tone::Bad => "31",
            Tone::Mark => "1;35",
        }
    }

    /// The tone of a status or stage word.
    fn of(word: &str) -> Tone {
        match word {
            "DONE" | "merged" | "released" | "deployed" | "read" => Tone::Good,
            "ACTIVE" | "VERIFY" | "branch" | "pr_open" | "partial" => Tone::Busy,
            "READY" => Tone::Ready,
            "BLOCKED" | "unread" => Tone::Bad,
            "CANCELLED" | "SUPERSEDED" | "none" | "undeclared" | "?" => Tone::Dim,
            _ => Tone::Plain,
        }
    }
}

/// One line as spans of text, each with its tone; measured in columns, painted last.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Line(Vec<(String, Tone)>);

impl Line {
    fn of(text: impl AsRef<str>, tone: Tone) -> Line {
        Line::default().with(text, tone)
    }

    fn with(mut self, text: impl AsRef<str>, tone: Tone) -> Line {
        let text = sanitise(text.as_ref());
        if !text.is_empty() {
            self.0.push((text, tone));
        }
        self
    }

    fn join(mut self, other: Line) -> Line {
        self.0.extend(other.0);
        self
    }

    fn width(&self) -> usize {
        self.0.iter().map(|(t, _)| width(t)).sum()
    }

    /// Cut to at most `columns`, ending with the ellipsis in the tone of the span it cut.
    fn fit(self, columns: usize, ellipsis: &str) -> Line {
        if self.width() <= columns {
            return self;
        }
        let mark = if width(ellipsis) < columns {
            ellipsis
        } else {
            ""
        };
        let mut left = columns - width(mark);
        let mut out = Line::default();
        let mut tone = Tone::Plain;
        for (text, t) in self.0 {
            tone = t;
            if left == 0 {
                break;
            }
            let w = width(&text);
            if w <= left {
                left -= w;
                out.0.push((text, t));
                continue;
            }
            let cut = truncate_with(&text, left, "");
            if !cut.is_empty() {
                out.0.push((cut, t));
            }
            break;
        }
        if !mark.is_empty() {
            out.0.push((mark.to_string(), tone));
        }
        out
    }

    /// Padded with spaces to exactly `columns` (cut first when wider).
    fn pad(self, columns: usize, ellipsis: &str) -> Line {
        let line = self.fit(columns, ellipsis);
        let room = columns.saturating_sub(line.width());
        line.with(" ".repeat(room), Tone::Plain)
    }

    fn paint(&self, colour: bool) -> String {
        let mut out = String::new();
        for (text, tone) in &self.0 {
            if colour && *tone != Tone::Plain {
                out.push_str(&format!("\u{1b}[{}m{text}\u{1b}[0m", tone.sgr()));
            } else {
                out.push_str(text);
            }
        }
        out
    }
}

/// Draw a report for a terminal of `size` in `rows` of its rows: at most `rows` lines, none
/// wider than `size.width`. `rows` is the height unless a caller leaves rows to the prompt.
pub(crate) fn render(report: &ProceedReport, size: Size, rows: usize, paint: Paint) -> String {
    let w = size.width.clamp(WIDTH_RANGE.0, WIDTH_RANGE.1);
    let h = rows.clamp(HEIGHT_RANGE.0, HEIGHT_RANGE.1);
    let g = if paint.unicode { &UNICODE } else { &ASCII };
    let roomy = h >= 30;
    let compact = h < 14;

    let mut top = header(report, w, size.height, g, compact);
    let mut selection = selection_lines(
        report,
        w,
        g,
        if roomy {
            9
        } else if compact {
            2
        } else {
            5
        },
    );
    let mut sources = sources_lines(report, w, g, if compact { 1 } else { 2 });
    // what is left for the panels after the fixed parts; the selection and the sources give
    // way before the panels shrink below three rows, and the header last
    let fixed = |t: &[Line], s: &[Line], o: &[Line]| t.len() + 1 + s.len() + o.len();
    while h.saturating_sub(fixed(&top, &selection, &sources)) < 3 && selection.len() > 1 {
        selection.pop();
    }
    while h.saturating_sub(fixed(&top, &selection, &sources)) < 3 && sources.len() > 1 {
        sources.pop();
    }
    while h < fixed(&top, &selection, &sources) && top.len() > 1 {
        top.pop();
    }
    while h < fixed(&top, &selection, &sources) && !sources.is_empty() {
        sources.pop();
    }
    let rest = h.saturating_sub(fixed(&top, &selection, &sources));
    let panels = panel_lines(report, w, rest, g);

    let mut lines = top;
    lines.push(rule("selection", w, g));
    lines.extend(selection);
    lines.extend(panels);
    lines.extend(sources);
    lines.truncate(h);
    lines
        .into_iter()
        .map(|l| {
            l.fit(w, g.ellipsis)
                .paint(paint.colour)
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

/// A rule across the width with a title in it.
fn rule(title: &str, w: usize, g: &Glyphs) -> Line {
    let head = Line::of(g.rule, Tone::Dim)
        .with(" ", Tone::Plain)
        .with(title, Tone::Title)
        .with(" ", Tone::Plain);
    let room = w.saturating_sub(head.width());
    head.with(g.rule.repeat(room), Tone::Dim).fit(w, g.ellipsis)
}

fn header(report: &ProceedReport, w: usize, h: usize, g: &Glyphs, compact: bool) -> Vec<Line> {
    let hd = &report.header;
    let left = Line::of(format!("{} ", g.mark), Tone::Mark)
        .with("majordomus", Tone::Strong)
        .with(" proceed report ", Tone::Title);
    let right = Line::of(format!(" {}{}", hd.at, g.dot), Tone::Dim)
        .with(format!("{w}{}{h}", g.by), Tone::Strong);
    let room = w.saturating_sub(left.width() + right.width());
    let first = if room >= 2 {
        left.with(g.rule.repeat(room), Tone::Dim).join(right)
    } else {
        left
    };
    let mut where_ = Line::of("repository ", Tone::Dim).with(&hd.repository, Tone::Strong);
    match (&hd.trunk, &hd.trunk_commit) {
        (Some(t), Some(c)) => {
            where_ = where_
                .with(format!("{}trunk ", g.dot), Tone::Dim)
                .with(t, Tone::Plain)
                .with(format!(" {}", short(c)), Tone::Plain);
        }
        _ => where_ = where_.with(format!("{}trunk unread", g.dot), Tone::Bad),
    }
    if let Some(head) = &hd.head {
        where_ = where_
            .with(format!("{}head ", g.dot), Tone::Dim)
            .with(hd.branch.as_deref().unwrap_or("(detached)"), Tone::Plain)
            .with(format!(" {}", short(head)), Tone::Plain);
    }
    let p = &hd.production;
    let production = match (&p.commit, p.behind) {
        (Some(c), Some(0)) => Line::of("production ", Tone::Dim)
            .with(p.deployment.as_deref().unwrap_or(""), Tone::Plain)
            .with(format!(" serves {}", short(c)), Tone::Plain)
            .with(" = trunk", Tone::Good),
        (Some(c), Some(n)) => Line::of("production ", Tone::Dim)
            .with(p.deployment.as_deref().unwrap_or(""), Tone::Plain)
            .with(format!(" serves {}", short(c)), Tone::Plain)
            .with(format!(" {n} behind trunk"), Tone::Busy),
        (Some(c), None) => Line::of("production ", Tone::Dim)
            .with(p.deployment.as_deref().unwrap_or(""), Tone::Plain)
            .with(format!(" serves {}", short(c)), Tone::Plain)
            .with(" (distance unknown)", Tone::Dim),
        (None, _) => Line::of("production ", Tone::Dim)
            .with("unread", Tone::Bad)
            .with(format!(": {}", p.detail), Tone::Dim),
    };
    let production = match &p.observed_at {
        Some(at) => production.with(format!(" (observed {at})"), Tone::Dim),
        None => production,
    };
    if compact {
        vec![first, where_]
    } else {
        vec![first, where_, production]
    }
}

/// Words wrapped to `w` columns, at most `max` lines, the last cut with the ellipsis.
fn wrap(text: &str, w: usize, max: usize, ellipsis: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in sanitise(text).split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if width(&candidate) <= w || current.is_empty() {
            current = candidate;
        } else {
            lines.push(std::mem::take(&mut current));
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.len() > max {
        let rest = lines[max - 1..].join(" ");
        lines.truncate(max - 1);
        lines.push(format!("{rest}{ellipsis}{ellipsis}"));
    }
    lines
        .into_iter()
        .map(|l| truncate_with(&l, w, ellipsis))
        .collect()
}

fn labelled(label: &str, value: Line, label_w: usize) -> Line {
    Line::of(format!("  {label:<label_w$} "), Tone::Dim).join(value)
}

fn selection_lines(report: &ProceedReport, w: usize, g: &Glyphs, max: usize) -> Vec<Line> {
    let s = &report.selection;
    let label_w = 7;
    let indent = label_w + 3;
    let body_w = w.saturating_sub(indent).max(8);
    let mut out = Vec::new();
    match (&s.issue, &s.title) {
        (Some(issue), title) => {
            let mut head = Line::of(format!("{} ", g.selected), Tone::Mark)
                .with(issue, Tone::Mark)
                .with("  ", Tone::Plain)
                .with(title.as_deref().unwrap_or(""), Tone::Strong);
            if let Some(m) = &s.milestone {
                let tail = Line::of(format!("  {m}"), Tone::Dim);
                if head.width() + tail.width() <= w {
                    let room = w - head.width() - tail.width();
                    head = head.with(" ".repeat(room), Tone::Plain).join(tail);
                }
            }
            if s.provisional {
                head = head.with("  provisional", Tone::Bad);
            }
            out.push(head);
        }
        (None, _) => out.push(
            Line::of(format!("{} ", g.nothing), Tone::Dim).with("nothing selected", Tone::Busy),
        ),
    }
    for l in wrap(&s.reason, body_w, 2, g.ellipsis)
        .into_iter()
        .enumerate()
    {
        let label = if l.0 == 0 { "why" } else { "" };
        out.push(labelled(label, Line::of(l.1, Tone::Plain), label_w));
    }
    if s.issue.is_some() {
        let tone = if s.evidence_have >= s.evidence_need {
            Tone::Good
        } else {
            Tone::Busy
        };
        out.push(labelled(
            "needs",
            Line::of(
                format!("evidence {}/{}", s.evidence_have, s.evidence_need),
                tone,
            )
            .with(format!("{}{}", g.dot, s.objective), Tone::Plain),
            label_w,
        ));
        if !s.scope.is_empty() {
            out.push(labelled(
                "scope",
                Line::of(s.scope.join(", "), Tone::Plain),
                label_w,
            ));
        }
    }
    let waits = if s.waits_on.is_empty() {
        Line::of("nothing", Tone::Good)
    } else {
        let mut l = Line::default();
        for (i, wait) in s.waits_on.iter().enumerate() {
            if i > 0 {
                l = l.with(g.dot, Tone::Dim);
            }
            let tone = if wait.ends_with("unread") || wait.ends_with("partial") {
                Tone::Bad
            } else {
                Tone::Plain
            };
            l = l.with(wait, tone);
        }
        l
    };
    out.push(labelled("waits", waits, label_w));
    for (i, cmd) in s.next.iter().enumerate() {
        let label = if i == 0 { "next" } else { "" };
        out.push(labelled(label, Line::of(cmd, Tone::Ready), label_w));
    }
    out.truncate(max.max(1));
    out
}

fn sources_lines(report: &ProceedReport, w: usize, g: &Glyphs, max: usize) -> Vec<Line> {
    let mut lines = vec![Line::of("sources ", Tone::Dim)];
    for (i, s) in report.sources.iter().enumerate() {
        let read = matches!(
            s.state,
            ProceedSourceState::Read | ProceedSourceState::Undeclared
        );
        let item = Line::of(&s.source, Tone::Plain)
            .with(" ", Tone::Plain)
            .with(
                if read {
                    g.yes.to_string()
                } else {
                    format!("{} {}", g.no, state_word(s.state))
                },
                Tone::of(state_word(s.state)),
            );
        let sep = if i == 0 { "" } else { g.dot };
        let last = lines.last_mut().expect("one line at least");
        if last.width() + width(sep) + item.width() <= w || last.width() <= 8 {
            *last = std::mem::take(last).with(sep, Tone::Dim).join(item);
        } else {
            lines.push(Line::of("        ", Tone::Plain).join(item));
        }
    }
    if lines.len() > max {
        let hidden = lines.len() - max;
        lines.truncate(max);
        let last = lines.last_mut().expect("one line at least");
        *last = std::mem::take(last).with(format!("{}+{hidden} line(s)", g.dot), Tone::Dim);
    }
    lines
}

/// The rows to show of `n` items in `rows` rows: every one when they fit, else the ones
/// `rank` puts first (lower first, the plan's order among equals), kept in the plan's order,
/// one row given up to say how many are not shown.
fn chosen(n: usize, rows: usize, rank: impl Fn(usize) -> u8) -> (Vec<usize>, usize) {
    if n <= rows {
        return ((0..n).collect(), 0);
    }
    let room = rows.saturating_sub(1);
    // rank by rank, each in the plan's order, until the room is taken; then read back in the
    // plan's order. No collection is reordered: the plan's order is the one kept.
    let ranks: Vec<u8> = (0..n).map(&rank).collect();
    let mut keep = vec![false; n];
    let mut taken = 0;
    for r in ranks
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<u8>>()
    {
        for (i, _) in ranks.iter().enumerate().filter(|(_, k)| **k == r) {
            if taken == room {
                break;
            }
            keep[i] = true;
            taken += 1;
        }
    }
    let shown: Vec<usize> = (0..n).filter(|&i| keep[i]).collect();
    let hidden = n - shown.len();
    (shown, hidden)
}

/// What is not shown, counted by status.
fn hidden_line(words: &[&str], label: &str, g: &Glyphs) -> Line {
    let mut by: BTreeMap<&str, usize> = BTreeMap::new();
    for w in words {
        *by.entry(*w).or_insert(0) += 1;
    }
    let mut line = Line::of(format!("  + {} more {label}: ", words.len()), Tone::Dim);
    for (i, (word, n)) in by.iter().enumerate() {
        if i > 0 {
            line = line.with(g.dot, Tone::Dim);
        }
        line = line
            .with(format!("{n} "), Tone::Dim)
            .with(*word, Tone::of(word));
    }
    line
}

/// How many of `bar` cells `done` of `total` fills: rounded up, so that any work done shows.
fn filled(done: u32, total: u32, bar: usize) -> usize {
    if total == 0 {
        return 0;
    }
    let done = usize::try_from(done).unwrap_or(0);
    let total = usize::try_from(total).unwrap_or(1);
    (done * bar).div_ceil(total).min(bar)
}

fn milestone_rows(report: &ProceedReport, w: usize, rows: usize, g: &Glyphs) -> Vec<Line> {
    let ms = &report.milestones;
    if rows == 0 {
        return Vec::new();
    }
    if ms.is_empty() {
        return vec![Line::of("  the plan declares no milestone", Tone::Dim)];
    }
    if rows == 1 {
        let words: Vec<&str> = ms.iter().map(|m| m.status.as_str()).collect();
        return vec![hidden_line(&words, "milestone(s)", g)];
    }
    let (shown, hidden) = chosen(ms.len(), rows - 1, |i| {
        let m = &ms[i];
        if m.focus {
            0
        } else if !FINISHED.contains(&m.status.as_str()) {
            1
        } else {
            2
        }
    });
    let bar_w = (w / 9).clamp(5, 20);
    let mut t = Table::new(vec![
        Column::new("").min(1).floor(1),
        Column::new("MILESTONE").yielding().floor(6),
        Column::new("PROGRESS").min(bar_w).floor(bar_w),
        Column::new("DONE").right().floor(4),
        Column::new("STATUS").floor(6),
        Column::new("TITLE").flex(),
    ]);
    for &i in &shown {
        let m = &ms[i];
        t.push(vec![
            (if m.focus { g.selected } else { "" }).to_string(),
            m.id.clone(),
            "x".repeat(bar_w),
            format!("{}/{}", m.done, m.total),
            m.status.clone(),
            m.title.clone(),
        ]);
    }
    // the bar is drawn as wide as the column it was allotted, which its header may widen
    let bar = t.widths(Some(w))[2];
    let cells = t.cells(Some(w), g.ellipsis);
    let mut out = Vec::new();
    for (r, row) in cells.iter().enumerate() {
        let mut line = Line::default();
        for (c, cell) in row.iter().enumerate() {
            if c > 0 {
                line = line.with(" ", Tone::Plain);
            }
            if r == 0 {
                line = line.with(cell, Tone::Dim);
                continue;
            }
            let m = &ms[shown[r - 1]];
            line = match c {
                0 => line.with(cell, Tone::Mark),
                1 => line.with(cell, if m.focus { Tone::Mark } else { Tone::Plain }),
                2 => {
                    let f = filled(m.done, m.total, bar);
                    let tone = if m.done >= m.total && m.total > 0 {
                        Tone::Good
                    } else {
                        Tone::Busy
                    };
                    line.with(g.full.repeat(f), tone)
                        .with(g.empty.repeat(bar.saturating_sub(f)), Tone::Dim)
                }
                4 => line.with(cell, Tone::of(m.status.as_str())),
                _ => line.with(cell, Tone::Plain),
            };
        }
        out.push(line);
    }
    if hidden > 0 {
        let words: Vec<&str> = (0..ms.len())
            .filter(|i| !shown.contains(i))
            .map(|i| ms[i].status.as_str())
            .collect();
        out.push(hidden_line(&words, "milestone(s)", g));
    }
    out
}

fn issue_rows(report: &ProceedReport, w: usize, rows: usize, g: &Glyphs) -> Vec<Line> {
    let is = &report.issues;
    if rows == 0 {
        return Vec::new();
    }
    if is.is_empty() {
        return vec![Line::of(
            format!("  {} holds no issue", report.focus),
            Tone::Dim,
        )];
    }
    if rows == 1 {
        let words: Vec<&str> = is.iter().map(|i| i.status.as_str()).collect();
        return vec![hidden_line(&words, "issue(s)", g)];
    }
    let (shown, hidden) = chosen(is.len(), rows - 1, |i| {
        let x = &is[i];
        if x.selected {
            0
        } else if !FINISHED.contains(&x.status.as_str()) {
            1
        } else {
            2
        }
    });
    let mut t = Table::new(vec![
        Column::new("").min(1).floor(1),
        Column::new("ISSUE").floor(5),
        Column::new("STATUS").floor(6),
        Column::new("STAGE").floor(5),
        Column::new("TITLE").flex(),
    ]);
    for &i in &shown {
        let x = &is[i];
        t.push(vec![
            (if x.selected { g.selected } else { "" }).to_string(),
            x.id.clone(),
            x.status.clone(),
            x.stage.clone().unwrap_or_else(|| "?".into()),
            x.title.clone(),
        ]);
    }
    let cells = t.cells(Some(w), g.ellipsis);
    let mut out = Vec::new();
    for (r, row) in cells.iter().enumerate() {
        let mut line = Line::default();
        for (c, cell) in row.iter().enumerate() {
            if c > 0 {
                line = line.with(" ", Tone::Plain);
            }
            if r == 0 {
                line = line.with(cell, Tone::Dim);
                continue;
            }
            let x = &is[shown[r - 1]];
            let stage = x.stage.as_deref().unwrap_or("?");
            line = match c {
                0 => line.with(cell, Tone::Mark),
                1 => line.with(cell, if x.selected { Tone::Mark } else { Tone::Plain }),
                2 => line.with(cell, Tone::of(&x.status)),
                3 => line.with(cell, Tone::of(stage)),
                _ => line.with(
                    cell,
                    if x.selected {
                        Tone::Strong
                    } else {
                        Tone::Plain
                    },
                ),
            };
        }
        out.push(line);
    }
    if hidden > 0 {
        let words: Vec<&str> = (0..is.len())
            .filter(|i| !shown.contains(i))
            .map(|i| is[i].status.as_str())
            .collect();
        out.push(hidden_line(&words, "issue(s)", g));
    }
    out
}

fn milestones_title(report: &ProceedReport, g: &Glyphs) -> String {
    let open = report
        .milestones
        .iter()
        .filter(|m| !FINISHED.contains(&m.status.as_str()))
        .count();
    format!(
        "milestones{}{open} open of {}",
        g.dot,
        report.milestones.len()
    )
}

fn issues_title(report: &ProceedReport, g: &Glyphs) -> String {
    let done = report.issues.iter().filter(|i| i.status == "DONE").count();
    format!(
        "issues of {}{}{done} DONE of {}",
        report.focus,
        g.dot,
        report.issues.len()
    )
}

/// The milestones and the issues in `rows` rows: side by side from [`SIDE_BY_SIDE`] columns,
/// one above the other below it; nothing when fewer than three rows are left.
fn panel_lines(report: &ProceedReport, w: usize, rows: usize, g: &Glyphs) -> Vec<Line> {
    if rows < 3 {
        return Vec::new();
    }
    if w >= SIDE_BY_SIDE {
        let left_w = (w - 3) * 9 / 20;
        let right_w = w - 3 - left_w;
        let body = rows - 1;
        let left = milestone_rows(report, left_w, body, g);
        let right = issue_rows(report, right_w, body, g);
        let mut out = vec![rule(&milestones_title(report, g), left_w + 1, g)
            .with(g.split, Tone::Dim)
            .join(rule(&issues_title(report, g), right_w + 1, g).fit(right_w + 1, g.ellipsis))];
        for i in 0..body {
            let l = left.get(i).cloned().unwrap_or_default();
            let r = right.get(i).cloned().unwrap_or_default();
            out.push(
                l.pad(left_w, g.ellipsis)
                    .with(format!(" {} ", g.split), Tone::Dim)
                    .join(r.fit(right_w, g.ellipsis)),
            );
        }
        // a panel shorter than the rows it was given leaves its rows empty, not padded
        while out.last().is_some_and(|l| {
            l.0.iter()
                .all(|(t, _)| t.trim().is_empty() || t.trim() == g.split)
        }) {
            out.pop();
        }
        return out;
    }
    let body = rows - 2;
    let wanted_m = report.milestones.len().max(1) + 1;
    let wanted_i = report.issues.len().max(1) + 1;
    let m_rows = if wanted_m + wanted_i <= body {
        wanted_m
    } else {
        // the issues of the work in focus first, the milestones from 40% of the rest
        (body * 2 / 5)
            .max(body.saturating_sub(wanted_i))
            .min(wanted_m)
    };
    let i_rows = body - m_rows;
    let mut out = vec![rule(&milestones_title(report, g), w, g)];
    out.extend(milestone_rows(report, w, m_rows, g));
    out.push(rule(&issues_title(report, g), w, g));
    out.extend(issue_rows(report, w, i_rows, g));
    out
}

// ---------------------------------------------------------------- the specimen

/// The report the documentation shows, over a plan made up for it, drawn at two sizes: the
/// specimen `majordomus generate` writes to `docs/generated/proceed-report.txt`, so what the
/// pages show is what this renderer draws.
pub(crate) fn specimen() -> String {
    let report = specimen_report();
    let mut out = String::new();
    for size in [
        Size {
            width: 238,
            height: 59,
        },
        Size {
            width: 80,
            height: 24,
        },
    ] {
        out.push_str(&format!(
            "\n=== {} x {} ===\n\n{}\n",
            size.width,
            size.height,
            render(&report, size, size.height, Paint::PLAIN)
        ));
    }
    out
}

/// The specimen's model: a made-up plan in the middle of a milestone.
pub(crate) fn specimen_report() -> ProceedReport {
    let milestone = |id: &str, title: &str, status: &str, done: u32, total: u32| ReportMilestone {
        id: id.into(),
        title: title.into(),
        status: status.into(),
        done,
        total,
        focus: id == "a-session-proceeds",
    };
    let issue = |id: &str, status: &str, stage: &str, title: &str| ReportIssue {
        id: id.into(),
        title: title.into(),
        status: status.into(),
        stage: Some(stage.into()),
        settled: stage != "none",
        selected: id == "I0105",
    };
    let source = |s: &str, state: ProceedSourceState, summary: &str| ProceedSource {
        source: s.into(),
        state,
        holds: 0,
        summary: summary.into(),
    };
    let mut milestones =
        vec![
        milestone("M000", "Milestone and DAG driven development", "DONE", 15, 15),
        milestone("M001", "A blocking question survives a handover", "DONE", 4, 4),
        milestone(
            "a-session-proceeds",
            "A session proceeds: one entrypoint resolves, chooses, claims, executes and hands on",
            "ACTIVE",
            4,
            9,
        ),
        milestone(
            "a-bounded-task-is-carried-to-accepted-work",
            "A bounded task is carried to accepted work, each break owned by an issue",
            "PLANNED",
            0,
            17,
        ),
        milestone(
            "a-change-is-judged-in-minutes",
            "A change is derived in under a second and judged in minutes",
            "ACTIVE",
            2,
            18,
        ),
        milestone(
            "a-release-is-proven-end-to-end",
            "Whether a commit may be released is proved by one read and one case",
            "BLOCKED",
            0,
            4,
        ),
        milestone(
            "a-visitor-understands-and-checks-majordomus",
            "A first-time visitor understands what the tool does and checks every claim",
            "ACTIVE",
            10,
            18,
        ),
    ];
    for n in 0..60u32 {
        milestones.push(milestone(
            &format!("M1{n:02}"),
            &format!("An earlier milestone, delivered and accepted ({n})"),
            if n % 7 == 3 { "CANCELLED" } else { "DONE" },
            3,
            3,
        ));
    }
    let issues = vec![
        issue(
            "I0101",
            "DONE",
            "deployed",
            "One decision names the issue to take and why",
        ),
        issue(
            "I0102",
            "DONE",
            "released",
            "A held issue is refused with the hold that refused it",
        ),
        issue(
            "I0103",
            "DONE",
            "merged",
            "An unread source makes the decision provisional",
        ),
        issue(
            "I0104",
            "DONE",
            "merged",
            "One step is one idempotent work order",
        ),
        issue(
            "I0105",
            "READY",
            "branch",
            "A plan that proceeds is drawn for the terminal it is read in",
        ),
        issue(
            "I0106",
            "ACTIVE",
            "pr_open",
            "The decision history updates live from the event stream",
        ),
        issue(
            "I0107",
            "BLOCKED",
            "none",
            "A finished intent stops the loop and says so",
        ),
        issue(
            "I0108",
            "READY",
            "none",
            "The Cockpit draws the decision from the same capability",
        ),
        issue("I0109", "CANCELLED", "none", "A second take path, retired"),
    ];
    let mut waiting = BTreeMap::new();
    waiting.insert("ACTIVE".to_string(), 1);
    waiting.insert("BLOCKED".to_string(), 1);
    let sources = vec![
        source(
            "plan",
            ProceedSourceState::Read,
            "every record of the plan loaded",
        ),
        source("board", ProceedSourceState::Read, "2 checkout(s) answered"),
        source(
            "mesh",
            ProceedSourceState::Read,
            "3 live claim(s) of other sessions",
        ),
        source(
            "history",
            ProceedSourceState::Read,
            "1402 merge commit(s) in origin/master",
        ),
        source(
            "forge",
            ProceedSourceState::Unread,
            "the forge has never been observed from this checkout",
        ),
        source("releases", ProceedSourceState::Read, "41 release record(s)"),
        source(
            "publication",
            ProceedSourceState::Read,
            "latest.json names v1.5.0",
        ),
        source(
            "production",
            ProceedSourceState::Read,
            "pages serves a commit 3 commit(s) behind the trunk",
        ),
    ];
    let decision = ProceedDecision {
        selected: None,
        reason: "I0105 is the first READY issue that nothing refuses in a-session-proceeds (wave 1, p1); it unblocks 2 issue(s)".into(),
        provisional: false,
        next: vec![
            "majordomus mesh claim --issue I0105 --scope apps/majordomus-cli/src/terminal".into(),
            "majordomus worktree create feature/I0105-a-plan-is-drawn-for-its-terminal".into(),
        ],
        milestone: "a-session-proceeds".into(),
        candidates: Vec::new(),
        waiting,
        sources: Vec::new(),
    };
    let mut selection = selection_of(&decision);
    selection.issue = Some("I0105".into());
    selection.title = Some("A plan that proceeds is drawn for the terminal it is read in".into());
    selection.milestone = Some("a-session-proceeds".into());
    selection.objective =
        "Render where a plan stands at the terminal's exact size, derived from the live records"
            .into();
    selection.evidence_have = 1;
    selection.evidence_need = 3;
    selection.scope = vec![
        "apps/majordomus-cli/src/terminal".into(),
        "apps/majordomus-cli/src/capability/builtin/proceed".into(),
    ];
    ProceedReport {
        schema: REPORT_SCHEMA,
        header: ReportHeader {
            repository: "example".into(),
            at: "2026-12-10T12:00:00Z".into(),
            branch: Some("feature/I0105-a-plan-is-drawn-for-its-terminal".into()),
            head: Some("5d2c8e1f0a9b4c3d2e1f0a9b8c7d6e5f4a3b2c1d".into()),
            trunk: Some("origin/master".into()),
            trunk_commit: Some("9f8e7d6c5b4a39281706f5e4d3c2b1a098765432".into()),
            production: ReportProduction {
                state: ProceedSourceState::Read,
                deployment: Some("pages".into()),
                commit: Some("1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d".into()),
                behind: Some(3),
                observed_at: Some("2026-12-10T11:58:02Z".into()),
                detail: "pages serves a commit 3 commit(s) behind the trunk".into(),
            },
        },
        focus: "a-session-proceeds".into(),
        milestones,
        issues,
        selection,
        stages: [
            "none", "branch", "pr_open", "merged", "released", "deployed",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        sources,
        canvas: canvas_of(crate::terminal::FALLBACK),
        text: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry_holds(report: &ProceedReport, size: Size, paint: Paint) -> Vec<String> {
        let text = render(report, size, size.height, paint);
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        assert!(
            lines.len() <= size.height.max(HEIGHT_RANGE.0),
            "{}x{}: {} lines\n{text}",
            size.width,
            size.height,
            lines.len()
        );
        for l in &lines {
            assert!(
                width(l) <= size.width.max(WIDTH_RANGE.0),
                "{}x{}: a line of {} columns: {l:?}",
                size.width,
                size.height,
                width(l)
            );
        }
        lines
    }

    #[test]
    fn no_line_overflows_and_no_line_is_past_the_height_at_any_size() {
        let report = specimen_report();
        for w in (16..=260).step_by(7).chain([80, 139, 140, 238]) {
            for h in (4..=70).step_by(3).chain([24, 59]) {
                for unicode in [true, false] {
                    let paint = Paint {
                        colour: false,
                        unicode,
                    };
                    geometry_holds(
                        &report,
                        Size {
                            width: w,
                            height: h,
                        },
                        paint,
                    );
                }
            }
        }
    }

    #[test]
    fn a_tall_terminal_shows_everything_that_fits_and_counts_what_does_not() {
        let report = specimen_report();
        let wide = geometry_holds(
            &report,
            Size {
                width: 238,
                height: 59,
            },
            Paint::PLAIN,
        );
        let text = wide.join("\n");
        assert_eq!(wide.len(), 59, "a tall wide terminal is filled:\n{text}");
        assert!(wide[0].contains("238×59") && wide[0].contains("proceed report"));
        assert!(
            text.contains("▶ I0105"),
            "the selected issue is marked:\n{text}"
        );
        assert!(
            text.contains("pages serves 1a2b3c4d5e6f 3 behind trunk"),
            "{text}"
        );
        assert!(text.contains("│"), "side by side at 238 columns");
        assert!(
            text.contains("more milestone(s)"),
            "the done milestones are counted:\n{text}"
        );
        assert!(
            text.contains("forge ✗ unread"),
            "an unread source is said:\n{text}"
        );
        for i in &report.issues {
            assert!(
                text.contains(&i.id),
                "{} is listed at 59 rows:\n{text}",
                i.id
            );
        }
        let narrow = geometry_holds(
            &report,
            Size {
                width: 80,
                height: 24,
            },
            Paint::PLAIN,
        );
        let text = narrow.join("\n");
        assert!(
            !text.contains(" │ "),
            "one above the other at 80 columns:\n{text}"
        );
        assert!(
            text.contains("I0105"),
            "the selection survives a small terminal:\n{text}"
        );
        assert!(text.contains("issues of a-session-proceeds"), "{text}");
    }

    #[test]
    fn colour_is_escape_sequences_only_when_asked_and_ascii_has_no_unicode() {
        let report = specimen_report();
        let size = Size {
            width: 120,
            height: 40,
        };
        let plain = render(&report, size, 40, Paint::PLAIN);
        assert!(!plain.contains('\u{1b}'));
        let coloured = render(
            &report,
            size,
            40,
            Paint {
                colour: true,
                unicode: true,
            },
        );
        assert!(coloured.contains("\u{1b}[32m") && coloured.contains("\u{1b}[0m"));
        assert_eq!(
            coloured.lines().count(),
            plain.lines().count(),
            "colour adds no line"
        );
        for (c, p) in coloured.lines().zip(plain.lines()) {
            assert_eq!(sanitise(c).trim_end(), p, "colour changes no character");
        }
        let ascii = render(
            &report,
            size,
            40,
            Paint {
                colour: false,
                unicode: false,
            },
        );
        assert!(ascii.is_ascii(), "{ascii}");
        assert!(ascii.contains("> I0105"));
    }

    #[test]
    fn rows_that_do_not_fit_are_chosen_by_rank_and_kept_in_order() {
        let (shown, hidden) = chosen(5, 10, |_| 0);
        assert_eq!((shown, hidden), (vec![0, 1, 2, 3, 4], 0));
        let (shown, hidden) = chosen(6, 3, |i| if i == 4 { 0 } else { 1 });
        assert_eq!(shown, vec![0, 4], "the first ranked, then the plan's order");
        assert_eq!(hidden, 4);
        assert_eq!(chosen(3, 0, |_| 0), (vec![], 3));
    }

    #[test]
    fn words_wrap_within_the_width_and_the_last_line_says_it_was_cut() {
        let w = wrap("one two three four five six seven", 10, 2, "…");
        assert_eq!(w.len(), 2);
        assert!(w.iter().all(|l| width(l) <= 10), "{w:?}");
        assert!(w[1].ends_with('…'), "{w:?}");
        assert_eq!(wrap("a b", 10, 3, "…"), vec!["a b".to_string()]);
        assert_eq!(
            wrap("averyveryverylongword", 5, 2, "…"),
            vec!["aver…".to_string()]
        );
        assert!(wrap("", 10, 2, "…").is_empty());
    }

    #[test]
    fn a_line_is_cut_with_the_mark_and_padded_to_exactly_its_width() {
        let l = Line::of("abcdef", Tone::Plain).with("ghij", Tone::Good);
        assert_eq!(l.clone().fit(20, "…"), l);
        let cut = l.clone().fit(8, "…");
        assert_eq!(cut.width(), 8);
        assert!(cut.paint(false).ends_with('…'), "{cut:?}");
        let cut = l.clone().fit(6, "…");
        assert_eq!(
            cut.paint(false),
            "abcde…",
            "a span cut whole still ends with the mark"
        );
        assert_eq!(l.clone().pad(12, "…").width(), 12);
        assert_eq!(Line::of("\u{1b}[31mx", Tone::Bad).paint(false), "x");
        assert_eq!(Line::of("", Tone::Bad), Line::default());
    }

    #[test]
    fn nothing_selected_no_milestone_and_no_issue_are_each_said() {
        let mut r = specimen_report();
        r.selection = ReportSelection {
            reason: "nothing is READY".into(),
            waits_on: vec!["board unread".into(), "4 BLOCKED".into()],
            ..ReportSelection::default()
        };
        r.milestones.clear();
        r.issues.clear();
        r.header.trunk = None;
        r.header.head = None;
        r.header.production = production_of(
            Path::new("."),
            Err(CapabilityError::Refused("no".into())),
            None,
        );
        let text = render(
            &r,
            Size {
                width: 100,
                height: 30,
            },
            30,
            Paint::PLAIN,
        );
        for said in [
            "nothing selected",
            "board unread",
            "the plan declares no milestone",
            "holds no issue",
            "trunk unread",
            "production unread",
        ] {
            assert!(text.contains(said), "{said} is said:\n{text}");
        }
        r.selection.waits_on.clear();
        let text = render(
            &r,
            Size {
                width: 160,
                height: 20,
            },
            20,
            Paint::PLAIN,
        );
        assert!(text.contains("waits   nothing"), "{text}");
    }

    #[test]
    fn production_is_the_newest_observation_that_names_a_commit() {
        let at = |a: &str, c: Option<&str>| {
            let mut o = json!({ "at": a });
            if let Some(c) = c {
                o["served"] = json!({ "commit": c });
            }
            json!({ "deployment": format!("d{a}"), "observation": o })
        };
        let v =
            json!({ "deployments": [at("1", Some("aaa")), at("3", None), at("2", Some("bbb"))] });
        let p = production_of(Path::new("/nonexistent"), Ok(v), None);
        assert_eq!(p.state, ProceedSourceState::Read);
        assert_eq!(
            (p.deployment.as_deref(), p.commit.as_deref()),
            (Some("d2"), Some("bbb"))
        );
        assert!(p.detail.contains("the trunk was not read"), "{}", p.detail);
        let p = production_of(
            Path::new("/nonexistent"),
            Ok(json!({ "deployments": [at("1", Some("aaa"))] })),
            Some("ccc"),
        );
        assert!(p.detail.contains("cannot place"), "{}", p.detail);
        assert_eq!(p.behind, None);
        let p = production_of(Path::new("."), Ok(json!({ "deployments": [] })), None);
        assert_eq!(p.state, ProceedSourceState::Unread);
        assert!(p.detail.contains("served observe"));
        assert_eq!(commits_between(Path::new("."), "-x", "y"), None);
    }

    #[test]
    fn the_distance_behind_is_counted_by_git() {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "a"]);
        let a = git(&["rev-parse", "HEAD"]);
        git(&["commit", "-q", "--allow-empty", "-m", "b"]);
        git(&["commit", "-q", "--allow-empty", "-m", "c"]);
        let c = git(&["rev-parse", "HEAD"]);
        assert_eq!(commits_between(dir.path(), &a, &c), Some(2));
        let v = json!({ "deployments": [{ "deployment": "pages",
            "observation": { "at": "t", "served": { "commit": a } } }] });
        let p = production_of(dir.path(), Ok(v.clone()), Some(&c));
        assert_eq!(p.behind, Some(2));
        assert!(p.detail.contains("2 commit(s) behind"), "{}", p.detail);
        let p = production_of(dir.path(), Ok(v), Some(&a));
        assert_eq!(p.behind, Some(0));
        assert!(p.detail.contains("serves the trunk's commit"));
        let mut r = specimen_report();
        r.header.production = p;
        let size = Size {
            width: 120,
            height: 30,
        };
        assert!(render(&r, size, 30, Paint::PLAIN).contains("= trunk"));
        r.header.production.behind = None;
        assert!(render(&r, size, 30, Paint::PLAIN).contains("distance unknown"));
        // a caller that leaves a row to its prompt gets one line fewer and the same header
        let fewer = render(&r, size, 29, Paint::PLAIN);
        assert_eq!(fewer.lines().count(), 29);
        assert!(fewer.lines().next().unwrap().contains("120×30"));
    }

    #[test]
    fn the_size_asked_is_held_to_its_range() {
        let s = |w: Option<u32>, h: Option<u32>| {
            size_of(&ProceedReportInput {
                width: w,
                height: h,
                ..ProceedReportInput::default()
            })
        };
        assert_eq!(s(None, None), crate::terminal::FALLBACK);
        assert_eq!(
            s(Some(2), Some(1)),
            Size {
                width: 16,
                height: 4
            }
        );
        assert_eq!(
            s(Some(u32::MAX), Some(u32::MAX)),
            Size {
                width: 1000,
                height: 500
            }
        );
        assert_eq!(
            s(Some(238), Some(59)),
            Size {
                width: 238,
                height: 59
            }
        );
    }

    #[test]
    fn the_specimen_is_drawn_at_both_sizes() {
        let s = specimen();
        assert!(s.contains("=== 238 x 59 ===") && s.contains("=== 80 x 24 ==="));
        assert!(s.contains("I0105"));
    }

    #[test]
    fn the_handler_composes_the_plan_the_decision_and_says_what_it_could_not_read() {
        let repo = super::super::tests::planned(&[
            ("I0001", &[], &["src/a"]),
            ("I0002", &["I0001"], &["src/b"]),
        ]);
        let ctx = repo.context().unwrap();
        let r = proceed_report(
            &ctx,
            ProceedReportInput {
                width: Some(100),
                height: Some(30),
                ..ProceedReportInput::default()
            },
        )
        .unwrap();
        assert_eq!(r.schema, REPORT_SCHEMA);
        assert_eq!(
            r.canvas,
            ReportCanvas {
                width: 100,
                height: 30
            }
        );
        assert_eq!(r.focus, "M000");
        assert_eq!(r.selection.issue.as_deref(), Some("I0001"));
        assert_eq!(r.milestones.len(), 1);
        assert_eq!((r.milestones[0].done, r.milestones[0].total), (0, 2));
        let ids: Vec<&str> = r.issues.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["I0001", "I0002"]);
        assert!(r.issues[0].selected && !r.issues[1].selected);
        // the synthetic repository is not one git can name: delivery and production are
        // said unread, never empty
        let state = |s: &str| r.sources.iter().find(|x| x.source == s).map(|x| x.state);
        assert_eq!(state("delivery"), Some(ProceedSourceState::Unread));
        assert_eq!(state("production"), Some(ProceedSourceState::Unread));
        assert_eq!(state("plan"), Some(ProceedSourceState::Read));
        assert!(r.issues.iter().all(|i| i.stage.is_none()));
        assert!(r.stages.is_empty());
        assert!(!r.header.repository.is_empty());
        let size = Size {
            width: 100,
            height: 30,
        };
        assert_eq!(r.text, render(&r, size, 30, Paint::PLAIN));
        assert!(r.text.contains("▶ I0001"), "{}", r.text);

        let missing = proceed_report(
            &ctx,
            ProceedReportInput {
                milestone: Some("M999".into()),
                ..ProceedReportInput::default()
            },
        );
        assert!(matches!(missing, Err(CapabilityError::NotFound(_))));
    }

    #[test]
    fn a_delivery_read_gives_every_listed_issue_its_stage_and_the_trunk() {
        let plan = Plan::build(
            &super::super::tests::planned(&[("I0001", &[], &["a"])])
                .context()
                .unwrap()
                .index,
        );
        let mut issues = BTreeMap::new();
        issues.insert("I0001".to_string(), ("merged".to_string(), true));
        let facts = Facts {
            repository: "r".into(),
            at: "t".into(),
            branch: Some("b".into()),
            head: Some("c".repeat(40)),
            delivery: Ok(Delivered {
                trunk: Some(("origin/master".into(), "d".repeat(40))),
                stages: vec!["none".into(), "merged".into()],
                issues,
                sources: vec![ProceedSource {
                    source: "forge".into(),
                    state: ProceedSourceState::Unread,
                    holds: 0,
                    summary: "never observed".into(),
                }],
            }),
            production: production_of(Path::new("."), Ok(json!({})), None),
        };
        let decision = ProceedDecision {
            selected: None,
            reason: "r".into(),
            provisional: true,
            next: Vec::new(),
            milestone: "M000".into(),
            candidates: Vec::new(),
            waiting: BTreeMap::new(),
            sources: vec![ProceedSource {
                source: "board".into(),
                state: ProceedSourceState::Partial,
                holds: 0,
                summary: "one checkout did not answer".into(),
            }],
        };
        let r = compose(
            &plan,
            &decision,
            facts,
            Some("M000"),
            Size {
                width: 90,
                height: 20,
            },
        );
        assert_eq!(r.issues[0].stage.as_deref(), Some("merged"));
        assert!(r.issues[0].settled);
        assert_eq!(r.header.trunk.as_deref(), Some("origin/master"));
        assert_eq!(r.stages, ["none", "merged"]);
        assert_eq!(r.selection.waits_on, ["board partial"]);
        let names: Vec<&str> = r.sources.iter().map(|s| s.source.as_str()).collect();
        assert_eq!(names, ["board", "forge", "production"]);
        assert!(
            r.text.contains("trunk origin/master dddddddddddd"),
            "{}",
            r.text
        );
        assert!(r.text.contains("head b cccccccccccc"), "{}", r.text);
    }

    #[test]
    fn a_held_candidate_and_the_waiting_issues_are_what_the_loop_waits_on() {
        use super::super::{ProceedCandidate, ProceedEvidence, ProceedRefusal, ProceedTerms};
        let candidate = |id: &str, held: bool| ProceedCandidate {
            issue: id.into(),
            title: format!("t {id}"),
            milestone: "M000".into(),
            terms: ProceedTerms {
                in_milestone: true,
                wave: 0,
                priority: "p1".into(),
                unblocks: Vec::new(),
            },
            refused: if held {
                vec![ProceedRefusal {
                    constraint: ProceedConstraint::Claimed,
                    hold: "k".into(),
                    holder: "peer p2".into(),
                    detail: "d".into(),
                }]
            } else {
                Vec::new()
            },
            shared_with: Vec::new(),
            scope: vec!["src".into()],
            finishes_with: ProceedEvidence {
                objective: "o".into(),
                have: 0,
                need: 1,
            },
        };
        let mut waiting = BTreeMap::new();
        waiting.insert("BLOCKED".to_string(), 2);
        let d = ProceedDecision {
            selected: Some(candidate("I6", false)),
            reason: "r".into(),
            provisional: false,
            next: vec!["x".into()],
            milestone: "M000".into(),
            candidates: (1..=6)
                .map(|i| candidate(&format!("I{i}"), i < 6))
                .collect(),
            waiting,
            sources: Vec::new(),
        };
        let s = selection_of(&d);
        assert_eq!(
            s.waits_on,
            [
                "I1 claimed by peer p2",
                "I2 claimed by peer p2",
                "I3 claimed by peer p2",
                "2 more READY issue(s) held",
                "2 BLOCKED"
            ]
        );
        assert_eq!((s.issue.as_deref(), s.evidence_need), (Some("I6"), 1));
        assert_eq!(constraint_word(ProceedConstraint::Named), "named");
        assert_eq!(constraint_word(ProceedConstraint::ScopeHeld), "scope held");
        assert_eq!(state_word(ProceedSourceState::Undeclared), "undeclared");
    }
}
