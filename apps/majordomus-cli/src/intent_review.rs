//! The two planning records an intent is held to before execution: the gap and the critique.
//!
//! Majordomus does not reason about what is missing or what a plan overlooked. A worker does —
//! a person, Claude, Codex, Gemini — and writes what it found into a typed record, so that
//! planning starts from a recorded analysis rather than from a prompt, and so that the
//! analysis can be refused (ADR 0073):
//!
//! - a **gap** (`.ai/repo/project/gaps/<intent>.yaml`, `majordomus.gap/v1`) states, at one
//!   commit, the observations made of the repository, the state of every criterion of the
//!   intent against them (`satisfied`, `missing`, `conflicting` or `unknown`), the risks, and
//!   the work it suggests;
//! - a **critique** (`.ai/repo/project/critiques/<intent>.yaml`, `majordomus.critique/v1`)
//!   records the adversarial pass over the plan: each finding has a class, a subject, whether
//!   it blocks execution, and a resolution — `open`, `planned` into an issue that serves the
//!   intent, or `rejected` with a reason.
//!
//! What this module decides is only whether the records hold together and whether the plan
//! honours them. A gap must answer every criterion and cite an observation for every answer
//! that is not `unknown`. A criterion the gap observed `satisfied` needs no planned work; every
//! other criterion still does (that is the coverage's question). A finding planned into an
//! issue must name an issue that exists and serves the intent. And no issue serving an intent
//! may have started while the intent has no critique, or while a blocking finding is open.
//!
//! A gap or critique file that fails its schema never becomes a record: the index refuses it
//! and keeps only a diagnostic. The review reads those diagnostics as [`InvalidRecord`]s and
//! names each file as `gap_invalid` or `critique_invalid` against the intent it declares, so
//! an invalid critique is never mistaken for a missing one (`plan_not_critiqued`).
//!
//! Every function here is pure over parsed records, the intent outlines and the plan.
//!
//! ```
//! use majordomus_cli::intent_plan::IntentOutline;
//! use majordomus_cli::intent_review::{review, GapRecord};
//! use majordomus_cli::plan::Plan;
//! # let plan: Plan = serde_json::from_value(serde_json::json!({
//! #     "project": {"name": "p", "repository": "o/p", "default_branch": "master",
//! #                 "active_milestone": ""},
//! #     "statuses": {"issue": [], "milestone": []},
//! #     "milestones": [], "waves": [], "edges": [], "milestone_edges": [], "findings": [],
//! #     "issues": []})).unwrap();
//! let intent = IntentOutline {
//!     id: "x".into(),
//!     criteria: vec!["a".into(), "b".into()],
//!     milestones: vec!["m".into()],
//!     ..Default::default()
//! };
//! // a gap that answers one criterion and leaves the other out is refused, by name
//! let gap = GapRecord::from_metadata(".ai/repo/project/gaps/x.yaml", &serde_json::json!({
//!     "intent": "x", "observed_at": "c3f20da",
//!     "observations": [{"id": "o1", "statement": "nothing there", "source": "file:src"}],
//!     "conditions": [{"criterion": "a", "state": "missing", "observations": ["o1"]}],
//! }));
//! let findings = review(&[intent], &plan, &[gap], &[], &[]);
//! assert!(findings.iter().any(|f| f.code == "gap_criterion_unanswered" && f.subject == "x#b"));
//! ```

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::index::Index;
use crate::intent::{IntentFinding, FAIL, REPRODUCE, WARN};
use crate::intent_plan::IntentOutline;
use crate::plan::Plan;

/// The kind of a gap record.
pub const GAP: &str = "gap";
/// The kind of a critique record.
pub const CRITIQUE: &str = "critique";

/// The directory gap records live in, repository-relative.
pub const GAPS_DIR: &str = ".ai/repo/project/gaps";
/// The directory critique records live in, repository-relative.
pub const CRITIQUES_DIR: &str = ".ai/repo/project/critiques";

/// The finding of a critique file the index refused.
pub const CRITIQUE_INVALID: &str = "critique_invalid";
/// The finding of a gap file the index refused.
pub const GAP_INVALID: &str = "gap_invalid";

// ---------------------------------------------------------------- the records as authored

/// The state of one criterion as the gap observed it. Four values, because "not determined"
/// has to be writable: an omitted criterion is refused, and `Unknown` is never a pass.
///
/// ```
/// use majordomus_cli::intent_review::ConditionState;
/// assert_eq!(serde_json::to_string(&ConditionState::Conflicting).unwrap(), "\"conflicting\"");
/// assert_ne!(ConditionState::Unknown, ConditionState::Satisfied);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConditionState {
    /// Already true at the observed commit.
    Satisfied,
    /// Not true; work is needed.
    Missing,
    /// Something in the repository contradicts it.
    Conflicting,
    /// Not determined. Never read as satisfied.
    Unknown,
}

impl ConditionState {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "satisfied" => Self::Satisfied,
            "missing" => Self::Missing,
            "conflicting" => Self::Conflicting,
            "unknown" => Self::Unknown,
            _ => return None,
        })
    }
}

/// One observation of the current state, with the place it was observed in — a file, a
/// command, a test or a URL — so a reader can go and look at the same thing.
///
/// ```
/// use majordomus_cli::intent_review::GapObservation;
/// let seen = GapObservation {
///     id: "no-serves-field".into(),
///     statement: "the issue schema declares no link to a criterion".into(),
///     source: "file:share/schemas/majordomus/issue/issue.v1.schema.json".into(),
/// };
/// assert!(seen.source.starts_with("file:"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct GapObservation {
    /// Unique within the gap.
    pub id: String,
    /// What was observed.
    pub statement: String,
    /// Where: `file:<path>`, `command:<cmd>`, `test:<path>`, `url:<url>`.
    pub source: String,
}

/// One criterion's state against the observations, as the record spells it. `state` is `None`
/// when the file names a state this module does not know, and `state_text` keeps what was
/// written so the finding can quote it.
///
/// ```
/// use majordomus_cli::intent_review::{ConditionState, GapCondition};
/// let c = GapCondition {
///     criterion: "criteria-are-covered".into(),
///     state: Some(ConditionState::Missing),
///     state_text: "missing".into(),
///     because: "nothing relates a criterion to an issue".into(),
///     observations: vec!["no-serves-field".into()],
/// };
/// assert_eq!(c.state, Some(ConditionState::Missing));
/// assert!(!c.observations.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GapCondition {
    /// The criterion id of the intent.
    pub criterion: String,
    /// The state, or `None` when the record spells one this module does not know.
    pub state: Option<ConditionState>,
    /// As written, so a finding can quote an unknown state.
    pub state_text: String,
    /// Why.
    pub because: String,
    /// The observation ids it rests on.
    pub observations: Vec<String>,
}

/// One work item the gap suggests: what it would do, the criteria it would make true, and the
/// issue it became once somebody planned it. Nothing turns this into an issue automatically;
/// the link is recorded when a worker writes the issue.
///
/// ```
/// use majordomus_cli::intent_review::GapWork;
/// let w = GapWork {
///     id: "serves-and-coverage".into(),
///     title: "an issue names the criterion it serves".into(),
///     serves: vec!["criteria-are-covered".into()],
///     issue: "I1901".into(),
/// };
/// assert_eq!(w.issue, "I1901");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct GapWork {
    /// Unique within the gap.
    pub id: String,
    /// One line.
    pub title: String,
    /// The criterion ids it would make true.
    pub serves: Vec<String>,
    /// The issue it became, once planned.
    pub issue: String,
}

/// A gap record: the observations a worker made of the repository at one commit, the state of
/// every criterion of the intent against them, the risks, and the work it suggests. One per
/// intent, named by it.
///
/// ```
/// use majordomus_cli::intent_review::GapRecord;
/// let g = GapRecord::from_metadata(".ai/repo/project/gaps/x.yaml", &serde_json::json!({
///     "intent": "x", "observed_at": "c3f20da", "recorded_by": "claude-code",
///     "conditions": [{"criterion": "a", "state": "unknown"}],
/// }));
/// assert_eq!(g.intent, "x");
/// assert_eq!(g.observed_at, "c3f20da");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GapRecord {
    /// The intent it analyses; also the file name.
    pub intent: String,
    /// Repository-relative path.
    pub source: String,
    /// The commit the observations were made on.
    pub observed_at: String,
    /// Who or what recorded it.
    pub recorded_by: String,
    /// The observations.
    pub observations: Vec<GapObservation>,
    /// One per criterion.
    pub conditions: Vec<GapCondition>,
    /// Risks, as prose.
    pub risks: Vec<String>,
    /// Suggested work.
    pub work: Vec<GapWork>,
}

/// The class of a critique finding: the question the adversarial pass asked. Closed, so that a
/// review's findings can be counted by question rather than read as prose.
///
/// ```
/// use majordomus_cli::intent_review::CritiqueClass;
/// assert_eq!(
///     serde_json::to_string(&CritiqueClass::DeliveryVerification).unwrap(),
///     "\"delivery_verification\""
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CritiqueClass {
    /// Does the plan miss something the intent requires?
    MissedRequirement,
    /// Which assumption is unproven?
    UnprovenAssumption,
    /// Which criterion lacks sufficient work?
    InsufficientWork,
    /// Which work item is unnecessary?
    UnnecessaryWork,
    /// What could regress?
    RegressionRisk,
    /// Which related surface must also change?
    SurfaceMissing,
    /// Which deployment or runtime verification is required?
    DeliveryVerification,
}

impl CritiqueClass {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "missed_requirement" => Self::MissedRequirement,
            "unproven_assumption" => Self::UnprovenAssumption,
            "insufficient_work" => Self::InsufficientWork,
            "unnecessary_work" => Self::UnnecessaryWork,
            "regression_risk" => Self::RegressionRisk,
            "surface_missing" => Self::SurfaceMissing,
            "delivery_verification" => Self::DeliveryVerification,
            _ => return None,
        })
    }
}

/// How a critique finding was resolved: not yet, by planning work that serves the intent, or
/// by rejecting it with a reason. A blocking finding left `Open` refuses execution.
///
/// ```
/// use majordomus_cli::intent_review::ResolutionState;
/// assert_eq!(serde_json::to_string(&ResolutionState::Planned).unwrap(), "\"planned\"");
/// assert_ne!(ResolutionState::Open, ResolutionState::Rejected);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionState {
    /// Not yet resolved.
    Open,
    /// Carried by an issue.
    Planned,
    /// Judged not to apply, with a reason.
    Rejected,
}

impl ResolutionState {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "open" => Self::Open,
            "planned" => Self::Planned,
            "rejected" => Self::Rejected,
            _ => return None,
        })
    }
}

/// One critique finding: what the review found, what it is about, whether it blocks execution,
/// and how it was resolved. `class` and `resolution` are `None` when the record spells one this
/// module does not know, and the `_text` fields keep what was written.
///
/// ```
/// use majordomus_cli::intent_review::{CritiqueFinding, CritiqueRecord, ResolutionState};
/// let c = CritiqueRecord::from_metadata("c.yaml", &serde_json::json!({
///     "intent": "x",
///     "findings": [{"id": "f1", "class": "regression_risk", "subject": "x#a",
///                   "blocking": true, "resolution": {"state": "planned", "issue": "I1"}}],
/// }));
/// let finding: &CritiqueFinding = &c.findings[0];
/// assert!(finding.blocking);
/// assert_eq!(finding.resolution, Some(ResolutionState::Planned));
/// assert_eq!(finding.issue, "I1");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CritiqueFinding {
    /// Unique within the critique.
    pub id: String,
    /// The class, or `None` for a class this module does not know.
    pub class: Option<CritiqueClass>,
    /// As written.
    pub class_text: String,
    /// `<intent>#<criterion>`, an issue id or a milestone id.
    pub subject: String,
    /// The finding.
    pub finding: String,
    /// Whether execution may not start while it is open.
    pub blocking: bool,
    /// The resolution, or `None` for a state this module does not know.
    pub resolution: Option<ResolutionState>,
    /// As written.
    pub resolution_text: String,
    /// The issue that carries it, when planned.
    pub issue: String,
    /// Why, when rejected.
    pub because: String,
}

/// A critique record: the adversarial pass over one intent's plan, at the commit it was
/// reviewed at, with every finding and its resolution. One per intent, named by it.
///
/// ```
/// use majordomus_cli::intent_review::CritiqueRecord;
/// let c = CritiqueRecord::from_metadata(".ai/repo/project/critiques/x.yaml", &serde_json::json!({
///     "intent": "x", "reviewed_at": "c3f20da", "reviewed_by": "another session",
/// }));
/// assert_eq!(c.intent, "x");
/// assert!(c.findings.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CritiqueRecord {
    /// The intent whose plan it reviews; also the file name.
    pub intent: String,
    /// Repository-relative path.
    pub source: String,
    /// The commit the plan was reviewed at.
    pub reviewed_at: String,
    /// Who or what reviewed it.
    pub reviewed_by: String,
    /// The findings.
    pub findings: Vec<CritiqueFinding>,
}

fn text(meta: &Value, key: &str) -> String {
    match meta.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn texts(meta: &Value, key: &str) -> Vec<String> {
    match meta.get(key) {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}

fn items<'a>(meta: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    meta.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

impl GapRecord {
    /// The record an object of kind `gap` carries.
    ///
    /// ```
    /// use majordomus_cli::intent_review::{ConditionState, GapRecord};
    /// let g = GapRecord::from_metadata(".ai/repo/project/gaps/x.yaml", &serde_json::json!({
    ///     "intent": "x", "observed_at": "abc",
    ///     "conditions": [{"criterion": "c", "state": "missing", "observations": ["o1"]}]
    /// }));
    /// assert_eq!(g.conditions[0].state, Some(ConditionState::Missing));
    /// ```
    pub fn from_metadata(source: &str, meta: &Value) -> GapRecord {
        GapRecord {
            intent: text(meta, "intent"),
            source: source.to_string(),
            observed_at: text(meta, "observed_at"),
            recorded_by: text(meta, "recorded_by"),
            observations: items(meta, "observations")
                .map(|o| GapObservation {
                    id: text(o, "id"),
                    statement: text(o, "statement"),
                    source: text(o, "source"),
                })
                .collect(),
            conditions: items(meta, "conditions")
                .map(|c| GapCondition {
                    criterion: text(c, "criterion"),
                    state: ConditionState::parse(&text(c, "state")),
                    state_text: text(c, "state"),
                    because: text(c, "because"),
                    observations: texts(c, "observations"),
                })
                .collect(),
            risks: texts(meta, "risks"),
            work: items(meta, "work")
                .map(|w| GapWork {
                    id: text(w, "id"),
                    title: text(w, "title"),
                    serves: texts(w, "serves"),
                    issue: text(w, "issue"),
                })
                .collect(),
        }
    }
}

/// Every object of `kind` in an index, read by `read`, in identity order.
fn all_of<T>(index: &Index, kind: &str, read: fn(&str, &Value) -> T) -> Vec<T> {
    let by_id: BTreeMap<&str, T> = index
        .objects
        .iter()
        .filter(|o| o.kind == kind)
        .map(|o| (o.identity.as_str(), read(&o.provenance.path, &o.metadata)))
        .collect();
    by_id.into_values().collect()
}

impl GapRecord {
    /// Every gap record an index holds, in identity order, so the derivation does not depend
    /// on the order the files were read.
    ///
    /// ```
    /// use majordomus_cli::index::Index;
    /// use majordomus_cli::intent_review::GapRecord;
    /// # fn demo(index: &Index) {
    /// let gaps = GapRecord::all(index);
    /// assert!(gaps.windows(2).all(|w| w[0].intent <= w[1].intent));
    /// # }
    /// ```
    pub fn all(index: &Index) -> Vec<GapRecord> {
        all_of(index, GAP, GapRecord::from_metadata)
    }
}

impl CritiqueRecord {
    /// Every critique record an index holds, in identity order, so the derivation does not
    /// depend on the order the files were read.
    ///
    /// ```
    /// use majordomus_cli::index::Index;
    /// use majordomus_cli::intent_review::CritiqueRecord;
    /// # fn demo(index: &Index) {
    /// let critiques = CritiqueRecord::all(index);
    /// assert!(critiques.windows(2).all(|w| w[0].intent <= w[1].intent));
    /// # }
    /// ```
    pub fn all(index: &Index) -> Vec<CritiqueRecord> {
        all_of(index, CRITIQUE, CritiqueRecord::from_metadata)
    }
}

impl CritiqueRecord {
    /// The record an object of kind `critique` carries.
    ///
    /// ```
    /// use majordomus_cli::intent_review::{CritiqueRecord, ResolutionState};
    /// let c = CritiqueRecord::from_metadata(".ai/repo/project/critiques/x.yaml", &serde_json::json!({
    ///     "intent": "x", "findings": [{"id": "f1", "class": "regression_risk",
    ///         "subject": "x#c", "blocking": true, "resolution": {"state": "open"}}]
    /// }));
    /// assert!(c.findings[0].blocking);
    /// assert_eq!(c.findings[0].resolution, Some(ResolutionState::Open));
    /// ```
    pub fn from_metadata(source: &str, meta: &Value) -> CritiqueRecord {
        CritiqueRecord {
            intent: text(meta, "intent"),
            source: source.to_string(),
            reviewed_at: text(meta, "reviewed_at"),
            reviewed_by: text(meta, "reviewed_by"),
            findings: items(meta, "findings")
                .map(|f| {
                    let res = f.get("resolution").cloned().unwrap_or(Value::Null);
                    CritiqueFinding {
                        id: text(f, "id"),
                        class: CritiqueClass::parse(&text(f, "class")),
                        class_text: text(f, "class"),
                        subject: text(f, "subject"),
                        finding: text(f, "finding"),
                        blocking: f.get("blocking").and_then(Value::as_bool).unwrap_or(false),
                        resolution: ResolutionState::parse(&text(&res, "state")),
                        resolution_text: text(&res, "state"),
                        issue: text(&res, "issue"),
                        because: text(&res, "because"),
                    }
                })
                .collect(),
        }
    }
}

/// A gap or critique file the index refused — it failed its schema, or could not be read as
/// one — so no record of it reaches the review. It is kept beside the records so that the
/// review names the file, rather than read its absence as no gap or no critique at all.
///
/// ```
/// use majordomus_cli::intent_review::{InvalidRecord, GAP};
/// let r = InvalidRecord {
///     kind: GAP,
///     intent: "x".into(),
///     source: ".ai/repo/project/gaps/x.yaml".into(),
///     message: "schema 'majordomus.gap/v1': conditions.0.state: not in enum".into(),
/// };
/// assert_eq!(r.kind, "gap");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidRecord {
    /// [`GAP`] or [`CRITIQUE`]: the directory the file lies under.
    pub kind: &'static str,
    /// The intent the file declares: its `intent:` when the YAML parses, else the file stem.
    pub intent: String,
    /// The file, repository-relative.
    pub source: String,
    /// What the index found wrong with it.
    pub message: String,
}

impl InvalidRecord {
    /// The invalid record a diagnostic on `path` names, given the file's text when it could
    /// be read; `None` when the path lies under neither the gap nor the critique directory.
    ///
    /// ```
    /// use majordomus_cli::intent_review::{InvalidRecord, CRITIQUE};
    /// let r = InvalidRecord::from_diagnostic(
    ///     ".ai/repo/project/critiques/ui-current.yaml",
    ///     Some("intent: ui\n"),
    ///     "schema 'majordomus.critique/v1': findings.5.class: not in enum",
    /// )
    /// .unwrap();
    /// assert_eq!((r.kind, r.intent.as_str()), (CRITIQUE, "ui"));
    /// // a file that could not be read is attributed to its stem
    /// let r = InvalidRecord::from_diagnostic(
    ///     ".ai/repo/project/critiques/ui-current.yaml", None, "malformed").unwrap();
    /// assert_eq!(r.intent, "ui-current");
    /// // a diagnostic of any other file is not one
    /// assert!(InvalidRecord::from_diagnostic("docs/x.md", None, "m").is_none());
    /// ```
    pub fn from_diagnostic(
        path: &str,
        content: Option<&str>,
        message: &str,
    ) -> Option<InvalidRecord> {
        let under = |dir: &str| path.strip_prefix(dir).is_some_and(|r| r.starts_with('/'));
        let kind = if under(CRITIQUES_DIR) {
            CRITIQUE
        } else if under(GAPS_DIR) {
            GAP
        } else {
            return None;
        };
        let declared = content
            .and_then(|t| crate::metadata::yaml::parse_mapping(t).ok())
            .and_then(|m| m.get("intent").and_then(Value::as_str).map(str::to_string))
            .filter(|i| !i.trim().is_empty());
        let intent = declared.unwrap_or_else(|| {
            std::path::Path::new(path)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
        Some(InvalidRecord {
            kind,
            intent,
            source: path.to_string(),
            message: message.to_string(),
        })
    }

    /// Every gap or critique file the index refused, from its error diagnostics, in path
    /// order. The file is read again only to learn the intent it declares.
    ///
    /// ```
    /// use majordomus_cli::index::Index;
    /// use majordomus_cli::intent_review::InvalidRecord;
    /// # fn demo(index: &Index) {
    /// let invalid = InvalidRecord::all(index);
    /// assert!(invalid.windows(2).all(|w| w[0].source <= w[1].source));
    /// # }
    /// ```
    pub fn all(index: &Index) -> Vec<InvalidRecord> {
        Self::from_diagnostics(
            std::path::Path::new(&index.repository.root),
            &index.diagnostics,
        )
    }

    /// [`InvalidRecord::all`] over the diagnostics of a checkout at `root`: an error that
    /// names no file, or a file that is neither a gap nor a critique, is not one.
    fn from_diagnostics(
        root: &std::path::Path,
        diagnostics: &[crate::Diagnostic],
    ) -> Vec<InvalidRecord> {
        // keyed by file and message: path order, and one finding for a diagnostic repeated
        let by_file: BTreeMap<(String, String), InvalidRecord> = diagnostics
            .iter()
            .filter(|d| d.severity == crate::Severity::Error)
            .filter_map(|d| {
                let path = d.path.as_deref()?;
                let content = std::fs::read_to_string(root.join(path)).ok();
                InvalidRecord::from_diagnostic(path, content.as_deref(), &d.message)
            })
            .map(|r| ((r.source.clone(), r.message.clone()), r))
            .collect();
        by_file.into_values().collect()
    }
}

// ---------------------------------------------------------------- the judgement

struct Findings(Vec<IntentFinding>);

impl Findings {
    fn push(&mut self, level: &str, code: &str, subject: &str, message: String) {
        self.0.push(IntentFinding {
            level: level.into(),
            code: code.into(),
            subject: subject.into(),
            message,
            reproduce: REPRODUCE.into(),
        });
    }
}

/// The criteria a gap observed already satisfied, by intent: the ones coverage does not ask
/// work of. A condition counts only if it is `satisfied` and cites at least one observation
/// the gap declares.
///
/// ```
/// use majordomus_cli::intent_review::{observed_satisfied, GapRecord};
/// let g = GapRecord::from_metadata("g", &serde_json::json!({"intent": "x",
///     "observations": [{"id": "o1", "statement": "s", "source": "file:a"}],
///     "conditions": [{"criterion": "a", "state": "satisfied", "observations": ["o1"]},
///                    {"criterion": "b", "state": "satisfied", "observations": []}]}));
/// assert_eq!(observed_satisfied(&[g])["x"], ["a"]);
/// ```
pub fn observed_satisfied(gaps: &[GapRecord]) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for g in gaps {
        let known: BTreeSet<&str> = g.observations.iter().map(|o| o.id.as_str()).collect();
        for c in &g.conditions {
            if c.state == Some(ConditionState::Satisfied)
                && !c.observations.is_empty()
                && c.observations.iter().all(|o| known.contains(o.as_str()))
            {
                out.entry(g.intent.clone())
                    .or_default()
                    .push(c.criterion.clone());
            }
        }
    }
    out
}

/// The findings of the gap and critique records against the intents and the plan: whether each
/// record holds together, and whether execution waited for the review.
///
/// ```
/// use majordomus_cli::intent_plan::IntentOutline;
/// use majordomus_cli::intent_review::review;
/// use majordomus_cli::plan::Plan;
/// # let plan: Plan = serde_json::from_value(serde_json::json!({
/// #     "project": {"name": "p", "repository": "o/p", "default_branch": "master",
/// #                 "active_milestone": ""},
/// #     "statuses": {"issue": [], "milestone": []},
/// #     "milestones": [], "waves": [], "edges": [], "milestone_edges": [], "findings": [],
/// #     "issues": [{"id": "I1", "milestone": "m", "status": "ACTIVE", "wave": 1,
/// #         "priority": "p1", "profile": "implementation", "parallel_safe": true,
/// #         "title": "t", "slug": "", "depends_on": [], "blocked_by": [], "dependents": [],
/// #         "scope": ["src"], "serves": ["x#a"], "objective": "", "evidence_have": 0,
/// #         "evidence_need": 1, "started_at": "2026-09-16", "verified_at": "",
/// #         "completed_at": ""}]})).unwrap();
/// let intent = IntentOutline {
///     id: "x".into(),
///     criteria: vec!["a".into()],
///     milestones: vec!["m".into()],
///     ..Default::default()
/// };
/// // I1 has started, and no critique of this intent's plan was ever recorded
/// let findings = review(&[intent], &plan, &[], &[], &[]);
/// assert!(findings.iter().any(|f| f.code == "executing_without_critique"));
/// ```
pub fn review(
    intents: &[IntentOutline],
    plan: &Plan,
    gaps: &[GapRecord],
    critiques: &[CritiqueRecord],
    invalid: &[InvalidRecord],
) -> Vec<IntentFinding> {
    let mut f = Findings(Vec::new());

    // --- a file the index refused is named, against the intent it declares; its absence from
    // the records is never read as no gap or no critique
    for r in invalid {
        let code = if r.kind == CRITIQUE {
            CRITIQUE_INVALID
        } else {
            GAP_INVALID
        };
        f.push(
            FAIL,
            code,
            &r.intent,
            format!("{}: {}", r.source, r.message),
        );
    }
    let by_id: BTreeMap<&str, &IntentOutline> =
        intents.iter().map(|i| (i.id.as_str(), i)).collect();

    // --- the gap holds together, and answers every criterion
    for g in gaps {
        let Some(intent) = by_id.get(g.intent.as_str()) else {
            f.push(
                FAIL,
                "gap_unknown_intent",
                &g.source,
                format!("analyses intent {}, which does not exist", g.intent),
            );
            continue;
        };
        if g.observed_at.is_empty() {
            f.push(
                FAIL,
                "gap_without_commit",
                &g.intent,
                "names no observed_at commit; an observation of no tree cannot be checked".into(),
            );
        }
        let known: BTreeSet<&str> = g.observations.iter().map(|o| o.id.as_str()).collect();
        for o in &g.observations {
            if o.source.is_empty() {
                f.push(
                    FAIL,
                    "observation_without_source",
                    &format!("{}:{}", g.intent, o.id),
                    "names no source it was observed in".into(),
                );
            }
        }
        let mut answered: BTreeSet<&str> = BTreeSet::new();
        for c in &g.conditions {
            let subject = format!("{}#{}", g.intent, c.criterion);
            if !intent.criteria.contains(&c.criterion) {
                f.push(
                    FAIL,
                    "gap_unknown_criterion",
                    &subject,
                    format!(
                        "answers criterion {}, which intent {} does not declare",
                        c.criterion, g.intent
                    ),
                );
                continue;
            }
            if !answered.insert(c.criterion.as_str()) {
                f.push(
                    FAIL,
                    "gap_duplicate_condition",
                    &subject,
                    "is answered more than once".into(),
                );
            }
            match c.state {
                None => f.push(
                    FAIL,
                    "gap_unknown_state",
                    &subject,
                    format!(
                        "has state {:?}; expected satisfied, missing, conflicting or unknown",
                        c.state_text
                    ),
                ),
                Some(ConditionState::Unknown) => {}
                Some(_) if c.observations.is_empty() => f.push(
                    FAIL,
                    "condition_without_observation",
                    &subject,
                    format!("is {} with no observation behind it", c.state_text),
                ),
                Some(_) => {}
            }
            for o in &c.observations {
                if !known.contains(o.as_str()) {
                    f.push(
                        FAIL,
                        "gap_unknown_observation",
                        &subject,
                        format!("cites observation {o}, which the gap does not declare"),
                    );
                }
            }
        }
        for cid in &intent.criteria {
            if !answered.contains(cid.as_str()) {
                f.push(
                    FAIL,
                    "gap_criterion_unanswered",
                    &format!("{}#{cid}", g.intent),
                    "is not answered by the gap; unknown must be written, not left out".into(),
                );
            }
        }
        for w in &g.work {
            let subject = format!("{}:{}", g.intent, w.id);
            if w.serves.is_empty() {
                f.push(
                    FAIL,
                    "gap_work_serves_nothing",
                    &subject,
                    "suggests work that serves no criterion".into(),
                );
            }
            for s in &w.serves {
                if !intent.criteria.contains(s) {
                    f.push(
                        FAIL,
                        "gap_work_unknown_criterion",
                        &subject,
                        format!(
                            "serves criterion {s}, which intent {} does not declare",
                            g.intent
                        ),
                    );
                }
            }
            if !w.issue.is_empty() {
                match plan.issue(&w.issue) {
                    None => f.push(
                        FAIL,
                        "gap_work_unknown_issue",
                        &subject,
                        format!("was planned as {}, which is not an issue", w.issue),
                    ),
                    Some(i)
                        if !w
                            .serves
                            .iter()
                            .any(|s| i.serves.contains(&format!("{}#{s}", g.intent))) =>
                    {
                        f.push(
                            FAIL,
                            "gap_work_issue_serves_other",
                            &subject,
                            format!(
                                "was planned as {}, which serves none of {}",
                                w.issue,
                                w.serves.join(", ")
                            ),
                        )
                    }
                    Some(_) => {}
                }
            }
        }
    }

    // --- the critique holds together, and names issues that carry the intent
    let critiqued: BTreeSet<&str> = critiques.iter().map(|c| c.intent.as_str()).collect();
    // an intent with a critique file, valid or not: the invalid one is already a failure, and
    // calling it "no critique" sends its author looking in the wrong place
    let critique_files: BTreeSet<&str> = invalid
        .iter()
        .filter(|r| r.kind == CRITIQUE)
        .map(|r| r.intent.as_str())
        .chain(critiqued.iter().copied())
        .collect();
    let mut open_blocking: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for c in critiques {
        if !by_id.contains_key(c.intent.as_str()) {
            f.push(
                FAIL,
                "critique_unknown_intent",
                &c.source,
                format!("reviews intent {}, which does not exist", c.intent),
            );
            continue;
        }
        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for x in &c.findings {
            let subject = format!("{}:{}", c.intent, x.id);
            if !ids.insert(x.id.as_str()) {
                f.push(
                    FAIL,
                    "critique_duplicate_finding",
                    &subject,
                    "is declared more than once".into(),
                );
            }
            if x.class.is_none() {
                f.push(
                    FAIL,
                    "critique_unknown_class",
                    &subject,
                    format!(
                        "has class {:?}, which is not a question the critique asks",
                        x.class_text
                    ),
                );
            }
            match x.resolution {
                None => f.push(
                    FAIL,
                    "critique_unknown_resolution",
                    &subject,
                    format!(
                        "has resolution {:?}; expected open, planned or rejected",
                        x.resolution_text
                    ),
                ),
                Some(ResolutionState::Open) if x.blocking => open_blocking
                    .entry(c.intent.as_str())
                    .or_default()
                    .push(x.id.as_str()),
                Some(ResolutionState::Open) => {}
                Some(ResolutionState::Rejected) if x.because.trim().is_empty() => {
                    f.push(FAIL, "rejected_without_reason", &subject, "is rejected with no reason; a dismissal nobody can read is not a resolution".into());
                }
                Some(ResolutionState::Rejected) => {}
                Some(ResolutionState::Planned) => match plan.issue(&x.issue) {
                    None => f.push(
                        FAIL,
                        "planned_into_unknown_issue",
                        &subject,
                        format!("is planned into {:?}, which is not an issue", x.issue),
                    ),
                    Some(i)
                        if !i
                            .serves
                            .iter()
                            .any(|s| s.split_once('#').is_some_and(|(iid, _)| iid == c.intent)) =>
                    {
                        f.push(
                            FAIL,
                            "planned_into_unrelated_issue",
                            &subject,
                            format!(
                                "is planned into {}, which serves no criterion of {}",
                                x.issue, c.intent
                            ),
                        )
                    }
                    Some(_) => {}
                },
            }
        }
    }

    // --- execution does not start before the plan was critiqued and its blockers resolved
    for intent in intents.iter().filter(|i| !i.retired) {
        let started: Vec<&str> = plan
            .issues
            .iter()
            .filter(|i| matches!(i.status.as_str(), "ACTIVE" | "VERIFY" | "DONE"))
            .filter(|i| {
                i.serves
                    .iter()
                    .any(|s| s.split_once('#').is_some_and(|(iid, _)| iid == intent.id))
            })
            .map(|i| i.id.as_str())
            .collect();
        if started.is_empty() {
            if !critique_files.contains(intent.id.as_str())
                && plan.issues.iter().any(|i| {
                    i.serves
                        .iter()
                        .any(|s| s.starts_with(&format!("{}#", intent.id)))
                })
            {
                f.push(WARN, "plan_not_critiqued", &intent.id, "has planned work but no critique; execution will be refused until one is recorded".into());
            }
            continue;
        }
        if !critique_files.contains(intent.id.as_str()) {
            f.push(
                FAIL,
                "executing_without_critique",
                &intent.id,
                format!(
                    "has started work ({}) but its plan was never critiqued",
                    started.join(", ")
                ),
            );
        }
        if let Some(open) = open_blocking.get(intent.id.as_str()) {
            f.push(
                FAIL,
                "executing_with_open_blocker",
                &intent.id,
                format!(
                    "has started work ({}) while blocking critique finding(s) {} are open",
                    started.join(", "),
                    open.join(", ")
                ),
            );
        }
    }

    f.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{PlanIssue, PlanProject, PlanVocabulary};
    use serde_json::json;

    #[test]
    fn every_word_a_record_spells_is_read_and_an_unknown_one_is_not_guessed() {
        for (word, state) in [
            ("satisfied", ConditionState::Satisfied),
            ("missing", ConditionState::Missing),
            ("conflicting", ConditionState::Conflicting),
            ("unknown", ConditionState::Unknown),
        ] {
            assert_eq!(ConditionState::parse(word), Some(state), "{word}");
        }
        assert_eq!(ConditionState::parse("Satisfied"), None);
        for (word, class) in [
            ("missed_requirement", CritiqueClass::MissedRequirement),
            ("unproven_assumption", CritiqueClass::UnprovenAssumption),
            ("insufficient_work", CritiqueClass::InsufficientWork),
            ("unnecessary_work", CritiqueClass::UnnecessaryWork),
            ("regression_risk", CritiqueClass::RegressionRisk),
            ("surface_missing", CritiqueClass::SurfaceMissing),
            ("delivery_verification", CritiqueClass::DeliveryVerification),
        ] {
            assert_eq!(CritiqueClass::parse(word), Some(class), "{word}");
        }
        assert_eq!(CritiqueClass::parse("nitpick"), None);
    }

    #[test]
    fn a_scalar_is_read_as_its_text_and_a_lone_string_as_a_list_of_one() {
        let meta = json!({
            "s": "words", "b": true, "n": 42, "nothing": null, "list": ["a", 1, "b"],
        });
        assert_eq!(text(&meta, "s"), "words");
        assert_eq!(text(&meta, "b"), "true");
        assert_eq!(text(&meta, "n"), "42");
        assert_eq!(text(&meta, "nothing"), "");
        assert_eq!(text(&meta, "absent"), "");
        assert_eq!(texts(&meta, "list"), ["a", "b"]);
        assert_eq!(texts(&meta, "s"), ["words"]);
        assert!(texts(&meta, "n").is_empty());
        assert!(texts(&meta, "absent").is_empty());
    }

    fn issue(id: &str, serves: &[&str], status: &str) -> PlanIssue {
        PlanIssue {
            id: id.into(),
            milestone: "m1".into(),
            status: status.into(),
            wave: 1,
            priority: "p1".into(),
            profile: "implementation".into(),
            parallel_safe: true,
            title: id.into(),
            slug: String::new(),
            depends_on: Vec::new(),
            blocked_by: Vec::new(),
            dependents: Vec::new(),
            scope: vec!["src".into()],
            serves: serves.iter().map(|s| (*s).into()).collect(),
            objective: String::new(),
            evidence_have: 0,
            evidence_need: 1,
            started_at: String::new(),
            verified_at: String::new(),
            completed_at: String::new(),
        }
    }

    fn plan(issues: Vec<PlanIssue>) -> Plan {
        Plan {
            project: PlanProject {
                name: "p".into(),
                repository: "o/p".into(),
                default_branch: "master".into(),
                active_milestone: String::new(),
            },
            statuses: PlanVocabulary {
                issue: Vec::new(),
                milestone: Vec::new(),
            },
            milestones: Vec::new(),
            issues,
            waves: Vec::new(),
            edges: Vec::new(),
            milestone_edges: Vec::new(),
            findings: Vec::new(),
        }
    }

    fn x() -> Vec<IntentOutline> {
        vec![IntentOutline {
            id: "x".into(),
            criteria: vec!["a".into(), "b".into()],
            milestones: vec!["m1".into()],
            ..Default::default()
        }]
    }

    fn gap(v: serde_json::Value) -> GapRecord {
        GapRecord::from_metadata(".ai/repo/project/gaps/x.yaml", &v)
    }

    fn critique(v: serde_json::Value) -> CritiqueRecord {
        CritiqueRecord::from_metadata(".ai/repo/project/critiques/x.yaml", &v)
    }

    fn codes(f: &[IntentFinding]) -> Vec<(&str, &str)> {
        f.iter()
            .map(|x| (x.code.as_str(), x.subject.as_str()))
            .collect()
    }

    fn good_gap() -> GapRecord {
        gap(json!({
            "intent": "x", "observed_at": "c3f20da", "recorded_by": "claude-code",
            "observations": [{"id": "o1", "statement": "no link exists", "source": "file:src/plan.rs"}],
            "conditions": [
                {"criterion": "a", "state": "missing", "because": "no link", "observations": ["o1"]},
                {"criterion": "b", "state": "unknown", "because": "not measured"}
            ],
            "work": [{"id": "w1", "title": "add the link", "serves": ["a"], "issue": "I1"}]
        }))
    }

    #[test]
    fn a_complete_gap_and_resolved_critique_are_clean() {
        let p = plan(vec![
            issue("I1", &["x#a"], "ACTIVE"),
            issue("I2", &["x#b"], "READY"),
        ]);
        let c = critique(
            json!({"intent": "x", "reviewed_at": "c3f20da", "findings": [
            {"id": "f1", "class": "insufficient_work", "subject": "x#b", "blocking": true,
             "resolution": {"state": "planned", "issue": "I2"}},
            {"id": "f2", "class": "unnecessary_work", "subject": "I1", "blocking": false,
             "resolution": {"state": "rejected", "because": "I1 is the only writer"}}]}),
        );
        let f = review(&x(), &p, &[good_gap()], &[c], &[]);
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn a_gap_must_answer_every_criterion_and_cite_what_it_saw() {
        let g = gap(json!({"intent": "x", "observed_at": "abc",
            "observations": [{"id": "o1", "statement": "s", "source": ""}],
            "conditions": [{"criterion": "a", "state": "satisfied"},
                           {"criterion": "zz", "state": "missing", "observations": ["o1"]},
                           {"criterion": "a", "state": "done", "observations": ["o9"]}]}));
        let f = review(&x(), &plan(vec![]), &[g], &[], &[]);
        let got = codes(&f);
        for want in [
            ("observation_without_source", "x:o1"),
            ("condition_without_observation", "x#a"),
            ("gap_unknown_criterion", "x#zz"),
            ("gap_duplicate_condition", "x#a"),
            ("gap_unknown_state", "x#a"),
            ("gap_unknown_observation", "x#a"),
            ("gap_criterion_unanswered", "x#b"),
        ] {
            assert!(got.contains(&want), "missing {want:?} in {got:?}");
        }
    }

    #[test]
    fn unknown_is_allowed_but_never_read_as_satisfied() {
        let g = good_gap();
        assert!(!observed_satisfied(std::slice::from_ref(&g)).contains_key("x"));
        let f = review(
            &x(),
            &plan(vec![issue("I1", &["x#a"], "READY")]),
            &[g],
            &[],
            &[],
        );
        assert!(
            !codes(&f)
                .iter()
                .any(|(c, _)| c.starts_with("gap_") || c.starts_with("condition_")),
            "{f:?}"
        );
    }

    #[test]
    fn gap_work_must_serve_a_criterion_and_land_in_an_issue_that_serves_it() {
        let g = gap(json!({"intent": "x", "observed_at": "abc",
            "conditions": [{"criterion": "a", "state": "unknown"}, {"criterion": "b", "state": "unknown"}],
            "work": [{"id": "w1", "title": "t", "serves": []},
                     {"id": "w2", "title": "t", "serves": ["q"], "issue": "I404"},
                     {"id": "w3", "title": "t", "serves": ["a"], "issue": "I2"}]}));
        let p = plan(vec![issue("I2", &["x#b"], "READY")]);
        let findings_1 = review(&x(), &p, &[g], &[], &[]);

        let got = codes(&findings_1);
        for want in [
            ("gap_work_serves_nothing", "x:w1"),
            ("gap_work_unknown_criterion", "x:w2"),
            ("gap_work_unknown_issue", "x:w2"),
            ("gap_work_issue_serves_other", "x:w3"),
        ] {
            assert!(got.contains(&want), "missing {want:?} in {got:?}");
        }
    }

    #[test]
    fn a_gap_of_no_intent_or_no_commit_is_refused() {
        let got = review(
            &x(),
            &plan(vec![]),
            &[
                gap(json!({"intent": "nope"})),
                gap(json!({"intent": "x",
            "conditions": [{"criterion": "a", "state": "unknown"}, {"criterion": "b", "state": "unknown"}]})),
            ],
            &[],
            &[],
        );
        let got = codes(&got);
        assert!(
            got.contains(&("gap_unknown_intent", ".ai/repo/project/gaps/x.yaml")),
            "{got:?}"
        );
        assert!(got.contains(&("gap_without_commit", "x")), "{got:?}");
    }

    #[test]
    fn started_work_without_a_critique_is_refused_and_planned_work_is_warned() {
        let findings_2 = review(
            &x(),
            &plan(vec![issue("I1", &["x#a"], "ACTIVE")]),
            &[],
            &[],
            &[],
        );

        let got = codes(&findings_2);
        assert_eq!(got, [("executing_without_critique", "x")]);
        let findings_3 = review(
            &x(),
            &plan(vec![issue("I1", &["x#a"], "READY")]),
            &[],
            &[],
            &[],
        );

        let got = codes(&findings_3);
        assert_eq!(got, [("plan_not_critiqued", "x")]);
    }

    #[test]
    fn an_open_blocking_finding_refuses_execution_but_not_planning() {
        let c = critique(json!({"intent": "x", "findings": [
            {"id": "f1", "class": "regression_risk", "subject": "x#a", "blocking": true, "resolution": {"state": "open"}},
            {"id": "f2", "class": "surface_missing", "subject": "x#a", "blocking": false, "resolution": {"state": "open"}}]}));
        let ready = review(
            &x(),
            &plan(vec![issue("I1", &["x#a"], "READY")]),
            &[],
            std::slice::from_ref(&c),
            &[],
        );
        assert!(ready.is_empty(), "{ready:?}");
        let findings_4 = review(
            &x(),
            &plan(vec![issue("I1", &["x#a"], "VERIFY")]),
            &[],
            &[c],
            &[],
        );

        let active = codes(&findings_4);
        assert_eq!(active, [("executing_with_open_blocker", "x")]);
    }

    #[test]
    fn a_resolution_must_be_readable_and_land_in_the_intents_work() {
        let c = critique(json!({"intent": "x", "findings": [
            {"id": "f1", "class": "vibes", "subject": "x#a", "resolution": {"state": "rejected"}},
            {"id": "f1", "class": "regression_risk", "subject": "x#a", "resolution": {"state": "planned", "issue": "I404"}},
            {"id": "f3", "class": "regression_risk", "subject": "x#a", "resolution": {"state": "planned", "issue": "I9"}},
            {"id": "f4", "class": "regression_risk", "subject": "x#a", "resolution": {"state": "maybe"}}]}));
        let p = plan(vec![issue("I9", &[], "READY")]);
        let findings_5 = review(
            &x(),
            &p,
            &[],
            &[c, critique(json!({"intent": "ghost"}))],
            &[],
        );

        let got = codes(&findings_5);
        for want in [
            ("critique_unknown_class", "x:f1"),
            ("rejected_without_reason", "x:f1"),
            ("critique_duplicate_finding", "x:f1"),
            ("planned_into_unknown_issue", "x:f1"),
            ("planned_into_unrelated_issue", "x:f3"),
            ("critique_unknown_resolution", "x:f4"),
            (
                "critique_unknown_intent",
                ".ai/repo/project/critiques/x.yaml",
            ),
        ] {
            assert!(got.contains(&want), "missing {want:?} in {got:?}");
        }
    }

    #[test]
    fn a_satisfied_condition_counts_only_with_declared_observations() {
        let g = gap(json!({"intent": "x", "observed_at": "abc",
            "observations": [{"id": "o1", "statement": "s", "source": "test:t"}],
            "conditions": [{"criterion": "a", "state": "satisfied", "observations": ["o1"]},
                           {"criterion": "b", "state": "satisfied", "observations": ["o2"]}]}));
        assert_eq!(observed_satisfied(&[g])["x"], ["a"]);
    }

    fn invalid(path: &str, content: &str, message: &str) -> InvalidRecord {
        InvalidRecord::from_diagnostic(path, Some(content), message).unwrap()
    }

    #[test]
    fn a_file_that_is_neither_gap_nor_critique_is_no_invalid_record() {
        assert!(InvalidRecord::from_diagnostic("docs/x.md", None, "m").is_none());
    }

    #[test]
    fn only_errors_naming_a_gap_or_critique_are_invalid_records() {
        let dir = tempfile::tempdir().unwrap();
        let critiques = dir.path().join(".ai/repo/project/critiques");
        std::fs::create_dir_all(&critiques).unwrap();
        std::fs::write(critiques.join("x.yaml"), "intent: x\n").unwrap();
        let critique = ".ai/repo/project/critiques/x.yaml";
        let diagnostics = [
            crate::Diagnostic::error("schema", None, "no file"),
            crate::Diagnostic::error("schema", Some("docs/x.md".into()), "not a record"),
            crate::Diagnostic::warning("schema", Some(critique.into()), "only a warning"),
            crate::Diagnostic::error("schema", Some(critique.into()), "bad"),
            crate::Diagnostic::error("schema", Some(critique.into()), "bad"),
        ];
        let got = InvalidRecord::from_diagnostics(dir.path(), &diagnostics);
        assert_eq!(got.len(), 1, "one finding per file and message: {got:?}");
        assert_eq!(got[0].source, critique);
        assert_eq!(got[0].message, "bad");
    }

    #[test]
    fn an_invalid_critique_is_named_and_never_read_as_no_critique() {
        let bad = invalid(
            ".ai/repo/project/critiques/x.yaml",
            "intent: x\nreviewed_at: abc\n",
            "schema 'majordomus.critique/v1': findings.5.class: \"scope_creep\" is not one of ...",
        );
        let p = plan(vec![issue("I1", &["x#a"], "READY")]);
        let f = review(&x(), &p, &[], &[], std::slice::from_ref(&bad));
        let got = codes(&f);
        assert!(
            !got.iter().any(|(c, _)| *c == "plan_not_critiqued"),
            "an invalid critique is not a missing one: {got:?}"
        );
        assert_eq!(got, [(CRITIQUE_INVALID, "x")]);
        assert_eq!(
            f[0].message,
            ".ai/repo/project/critiques/x.yaml: schema 'majordomus.critique/v1': \
             findings.5.class: \"scope_creep\" is not one of ..."
        );
        assert_eq!(f[0].level, FAIL);

        // an intent with no critique file at all is still warned, unchanged
        let f = review(&x(), &p, &[], &[], &[]);
        assert_eq!(codes(&f), [("plan_not_critiqued", "x")]);
    }

    #[test]
    fn an_invalid_gap_is_named_against_the_intent_it_declares_or_its_stem() {
        let declared = invalid(
            ".ai/repo/project/gaps/other-name.yaml",
            "intent: x\n",
            "schema 'majordomus.gap/v1': conditions.0.state: not in enum",
        );
        let unparsed =
            InvalidRecord::from_diagnostic(".ai/repo/project/gaps/x.yaml", None, "malformed yaml")
                .unwrap();
        assert_eq!(declared.kind, GAP);
        let f = review(&x(), &plan(vec![]), &[], &[], &[declared, unparsed]);
        assert_eq!(codes(&f), [(GAP_INVALID, "x"), (GAP_INVALID, "x")]);
        assert!(f[0]
            .message
            .starts_with(".ai/repo/project/gaps/other-name.yaml: schema 'majordomus.gap/v1'"));
        assert_eq!(f[1].message, ".ai/repo/project/gaps/x.yaml: malformed yaml");
    }

    /// Only an error the index raised against a gap or critique file is an invalid record:
    /// one with no file, one under another directory and a warning are not, and a repeated
    /// diagnostic is one finding, named against the intent its file declares or its stem.
    #[test]
    fn only_an_error_against_a_gap_or_critique_file_is_an_invalid_record() {
        use crate::Diagnostic;
        assert!(InvalidRecord::from_diagnostic("docs/x.md", None, "m").is_none());
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let mut index = repo.index().unwrap();
        // read again by `all` for the intent it declares
        let file = repo.root().join(GAPS_DIR).join("b.yaml");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "intent: y\n").unwrap();
        let critique = format!("{CRITIQUES_DIR}/a.yaml");
        let gap = format!("{GAPS_DIR}/b.yaml");
        index.diagnostics = vec![
            Diagnostic::error("schema", None, "no file"),
            Diagnostic::error("schema", Some("docs/x.md".into()), "elsewhere"),
            Diagnostic::warning("schema", Some(critique.clone()), "only a warning"),
            Diagnostic::error("schema", Some(gap.clone()), "bad gap"),
            Diagnostic::error("schema", Some(gap.clone()), "bad gap"),
            Diagnostic::error("schema", Some(critique.clone()), "bad critique"),
        ];
        let invalid = InvalidRecord::all(&index);
        let got: Vec<(&str, &str, &str, &str)> = invalid
            .iter()
            .map(|r| {
                (
                    r.kind,
                    r.intent.as_str(),
                    r.source.as_str(),
                    r.message.as_str(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                (CRITIQUE, "a", critique.as_str(), "bad critique"),
                (GAP, "y", gap.as_str(), "bad gap"),
            ]
        );
    }
}
