//! The preflight: whether Majordomus is actually in force in this checkout, and what proves
//! each part of that claim.
//!
//! The [`super::RepositoryEnvironment`] says what this checkout *is* — its branch, its
//! toolchains, where a server published its address. It does not say what is *proven*: an
//! address that accepts a connection is not a server of this version serving this checkout,
//! a rule file on disk is not a rule anything enforces, and a recorded test run is not a run
//! of the tree in front of you. Until this module, the entry banner drew a `✓` beside the
//! Cockpit on the strength of a TCP connection while the server behind it was two versions
//! old. The preflight is the value that refuses that.
//!
//! # One verdict per claim, and no verdict without evidence
//!
//! Every [`Check`] carries a [`Verdict`] and the [`Evidence`] behind it. The three verdicts
//! that assert something is in force — [`Verdict::Verified`], [`Verdict::Active`] and
//! [`Verdict::Fresh`] — cannot be constructed without evidence: [`Check::new`] turns such a
//! claim into [`Verdict::Unknown`] and says why. That is the whole rule
//! `project.entry-reports-only-evidence` enforces, and it is enforced in the type rather
//! than in each renderer.
//!
//! # Two halves: observing and deriving
//!
//! [`observe`] reads — the lease, one loopback request, the session and task records, the
//! evidence ledger, one `git log` of the deployment ref — and returns [`Observations`], plain
//! data. [`derive()`] turns observations into a [`Preflight`] and reads nothing, so every
//! verdict in this file is a test over a value rather than over a machine. The command line,
//! the HTTP route, the MCP tool and resource, the Cockpit and the entry banner all render
//! the value [`derive()`] returns.
//!
//! # What it never does
//!
//! It never builds the index on the entry path (the rule tally comes from the cache a full
//! resolution wrote, and says when it was counted), never contacts anything but the loopback
//! address a server of this checkout published, never runs a test, a build or a generator,
//! and never writes outside `.ai/local/`.
//!
//! ```
//! use majordomus_cli::environment::preflight::{derive, Observations, Verdict};
//!
//! // a checkout nobody has observed anything about
//! let preflight = derive(&Observations::empty("demo", 0));
//! // nothing is claimed in force, and nothing absent is dressed up as present
//! assert!(preflight.sections.iter().flat_map(|s| &s.checks).all(|c| !c.verdict.proves()));
//! assert_eq!(preflight.check("integration.server").unwrap().verdict, Verdict::Unknown);
//! assert_eq!(preflight.check("verification.deployment").unwrap().verdict, Verdict::Unavailable);
//! ```

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::capability::builtin::continuity::{self, Freshness, Thresholds};
use crate::capability::builtin::server::{standing_of, ServerStanding};
use crate::evidence::Ledger;
use crate::lease::{self, LeaseFile};
use crate::policy::LoadedPolicy;
use crate::rules::{RuleState, RulesReport, RulesVerdict};

use super::cache::{Cache, Entry};
use super::{ProjectionState, RepositoryEnvironment, Resolution};

/// The schema identity of [`Preflight`].
pub const SCHEMA: &str = "majordomus/preflight";

/// The version of [`SCHEMA`]; it rises when a reader of the old shape would misread the new.
pub const SCHEMA_VERSION: u32 = 1;

/// The ref the site deployment is read from: the remote-tracking copy of the branch
/// `scripts/pages` publishes, whose every commit names the source commit it was built from
/// (`source: <sha>`). A local ref, so reading it contacts nothing — and it is only as recent
/// as the last fetch, which every verdict built on it says.
pub const PAGES_REF: &str = "refs/remotes/origin/gh-pages";

/// How long the one loopback request to a published server may take. Loopback answers in
/// about a millisecond or is not there; anything slower is a machine under load, and a
/// shell prompt is not the place to wait for it.
pub const ANSWER_BUDGET: Duration = Duration::from_millis(250);

/// How long the peer board may take when a person asked for the preflight. The board gathers
/// every checkout's, which is tens of milliseconds on a quiet machine and more on a loaded one;
/// entry never asks it, so this budget is spent only when somebody is waiting for the answer.
pub const BOARD_BUDGET: Duration = Duration::from_secs(1);

/// The path under the local half where a full resolution leaves the rule tally for the
/// entry path to read. It lives in the environment cache file, as one more tier.
pub const RULES_TIER: &str = "rules";

/// What the repository can show about one claim.
///
/// Nine words, not a boolean, because the actions they call for differ: `stale` is re-run
/// the proof, `unavailable` is nothing is there, `unknown` is nobody looked, and
/// `not_applicable` is there is nothing to look for.
///
/// ```
/// use majordomus_cli::environment::preflight::Verdict;
/// assert!(Verdict::Verified.proves() && Verdict::Active.proves() && Verdict::Fresh.proves());
/// assert!(!Verdict::Stale.proves() && !Verdict::NotApplicable.proves());
/// assert_eq!(Verdict::NotApplicable.as_str(), "not_applicable");
/// // the most urgent first: a failure outranks a stale proof, which outranks an absence
/// assert!(Verdict::Failed.urgency() < Verdict::Stale.urgency());
/// assert_eq!(Verdict::Verified.urgency(), None);
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "PreflightVerdict")]
pub enum Verdict {
    /// Proven against this tree by a recorded result or a direct answer.
    Verified,
    /// In force now, observed directly, with nothing recorded to verify.
    Active,
    /// Judged recent enough to act on, against a declared threshold or the current commit.
    Fresh,
    /// Evidence exists, but it is about another commit, tree or moment.
    Stale,
    /// In force, but in a form that is not the one this executable would serve.
    Degraded,
    /// Nothing is there to observe.
    Unavailable,
    /// Observed, and it did not hold.
    Failed,
    /// Nobody looked, or the looking did not finish.
    Unknown,
    /// There is nothing here to judge.
    NotApplicable,
}

impl Verdict {
    /// The word as serialised and printed.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::Verdict;
    /// assert_eq!(Verdict::Degraded.as_str(), "degraded");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Verified => "verified",
            Verdict::Active => "active",
            Verdict::Fresh => "fresh",
            Verdict::Stale => "stale",
            Verdict::Degraded => "degraded",
            Verdict::Unavailable => "unavailable",
            Verdict::Failed => "failed",
            Verdict::Unknown => "unknown",
            Verdict::NotApplicable => "not_applicable",
        }
    }

    /// Does this verdict assert that something is in force? Only these three need evidence
    /// to be constructed, and only these three may be drawn as a success.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::Verdict;
    /// assert!(Verdict::Fresh.proves());
    /// assert!(!Verdict::Unknown.proves());
    /// ```
    pub fn proves(self) -> bool {
        matches!(self, Verdict::Verified | Verdict::Active | Verdict::Fresh)
    }

    /// How urgently a person should look, lowest first; `None` for a verdict that needs no
    /// attention.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::Verdict;
    /// assert_eq!(Verdict::Failed.urgency(), Some(0));
    /// assert_eq!(Verdict::NotApplicable.urgency(), None);
    /// ```
    pub fn urgency(self) -> Option<u8> {
        match self {
            Verdict::Failed => Some(0),
            Verdict::Degraded => Some(1),
            Verdict::Stale => Some(2),
            Verdict::Unavailable => Some(3),
            Verdict::Unknown => Some(4),
            Verdict::Verified | Verdict::Active | Verdict::Fresh | Verdict::NotApplicable => None,
        }
    }

    /// The status word the Cockpit's design system files this verdict under.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::Verdict;
    /// assert_eq!(Verdict::Verified.status(), "ok");
    /// assert_eq!(Verdict::Failed.status(), "fail");
    /// ```
    pub fn status(self) -> &'static str {
        match self {
            Verdict::Verified | Verdict::Active | Verdict::Fresh => "ok",
            Verdict::Stale | Verdict::Degraded | Verdict::Unknown => "warn",
            Verdict::Failed => "fail",
            Verdict::Unavailable | Verdict::NotApplicable => "info",
        }
    }
}

/// One thing a verdict rests on: where it was read and what was seen there.
///
/// ```
/// use majordomus_cli::environment::preflight::Evidence;
/// let e = Evidence::new(".ai/repo/evidence/ledger.json", "6 recorded runs");
/// assert_eq!(e.source, ".ai/repo/evidence/ledger.json");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PreflightEvidence")]
pub struct Evidence {
    /// The file, command, route or capability that was read.
    pub source: String,
    /// What it said, in one phrase.
    pub observed: String,
}

impl Evidence {
    /// Evidence read from `source`: the file, command or route that was read, and the phrase
    /// saying what it held at the moment it was read.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::Evidence;
    /// assert_eq!(Evidence::new("GET /", "leaseholder").observed, "leaseholder");
    /// ```
    pub fn new(source: impl Into<String>, observed: impl Into<String>) -> Self {
        Evidence {
            source: source.into(),
            observed: observed.into(),
        }
    }
}

/// One claim, its verdict, and what the verdict rests on.
///
/// ```
/// use majordomus_cli::environment::preflight::{Check, Evidence, Verdict};
///
/// // a claim of something in force without evidence is not accepted as one
/// let bare = Check::new("integration.mcp", "MCP", Verdict::Verified, "healthy", vec![]);
/// assert_eq!(bare.verdict, Verdict::Unknown);
/// assert!(bare.summary.contains("no evidence"));
///
/// let backed = Check::new(
///     "integration.mcp", "MCP", Verdict::Verified, "served",
///     vec![Evidence::new("GET /", "surface mcp ready")],
/// );
/// assert_eq!(backed.verdict, Verdict::Verified);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PreflightCheck")]
pub struct Check {
    /// A stable dotted id, `<section>.<claim>`.
    pub id: String,
    /// The short name a person reads.
    pub title: String,
    /// What the repository can show.
    pub verdict: Verdict,
    /// The verdict in one sentence, with the numbers that decided it.
    pub summary: String,
    /// Everything the verdict rests on. Never empty for a verdict that proves something.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
    /// The command that shows more, or that changes the verdict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

impl Check {
    /// A check. A verdict that [`Verdict::proves`] something and arrives without evidence
    /// becomes [`Verdict::Unknown`], with the summary saying so.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::{Check, Verdict};
    /// let c = Check::new("x.y", "Y", Verdict::Stale, "counted at another commit", vec![]);
    /// assert_eq!(c.verdict, Verdict::Stale, "only a claim of force needs evidence");
    /// ```
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        verdict: Verdict,
        summary: impl Into<String>,
        evidence: Vec<Evidence>,
    ) -> Self {
        let summary = summary.into();
        let (verdict, summary) = if verdict.proves() && evidence.is_empty() {
            (
                Verdict::Unknown,
                format!(
                    "claimed {} with no evidence, so not claimed: {summary}",
                    verdict.as_str()
                ),
            )
        } else {
            (verdict, summary)
        };
        Check {
            id: id.into(),
            title: title.into(),
            verdict,
            summary,
            evidence,
            next: None,
        }
    }

    /// The same check, naming the command that shows more.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::{Check, Verdict};
    /// let c = Check::new("x.y", "Y", Verdict::Unknown, "not probed", vec![])
    ///     .next("majordomus serve status");
    /// assert_eq!(c.next.as_deref(), Some("majordomus serve status"));
    /// ```
    pub fn next(mut self, command: impl Into<String>) -> Self {
        self.next = Some(command.into());
        self
    }
}

/// A group of checks: repository, session, governance, integration, verification.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, Observations, Section};
/// let p = derive(&Observations::empty("demo", 0));
/// let ids: Vec<&str> = p.sections.iter().map(|s| s.id.as_str()).collect();
/// assert_eq!(ids, ["repository", "session", "governance", "integration", "verification"]);
/// // every check in a section carries the section's id as its prefix
/// let session: &Section = &p.sections[1];
/// assert!(session.checks.iter().all(|c| c.id.starts_with("session.")));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PreflightSection")]
pub struct Section {
    /// A stable id, the prefix of every check in it.
    pub id: String,
    /// The heading a person reads.
    pub title: String,
    /// The checks, in the order they are rendered.
    pub checks: Vec<Check>,
}

/// Whether Majordomus is in force in this checkout, claim by claim, with the evidence.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, Observations, Preflight};
/// let p = derive(&Observations::empty("demo", 0));
/// assert_eq!(p.schema, Preflight::schema_id());
/// assert_eq!(p.verdicts().len(), p.sections.iter().map(|s| s.checks.len()).sum::<usize>());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Preflight {
    /// `majordomus/preflight/v1`.
    pub schema: String,
    /// When the observations were taken, RFC 3339 in UTC.
    pub generated_at: String,
    /// How the environment behind it was resolved.
    pub resolution: Resolution,
    /// The repository's name.
    pub repository: String,
    /// The branch, when git named one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The commit HEAD names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// The groups of checks.
    pub sections: Vec<Section>,
    /// The ids of every check that needs a look, most urgent first.
    pub attention: Vec<String>,
}

impl Preflight {
    /// The schema identity a document of this shape carries.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::Preflight;
    /// assert_eq!(Preflight::schema_id(), "majordomus/preflight/v1");
    /// ```
    pub fn schema_id() -> String {
        format!("{SCHEMA}/v{SCHEMA_VERSION}")
    }

    /// One check by its dotted id, or `None` for an id no section declares — which a caller
    /// must not read as a check that passed.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::{derive, Observations};
    /// let p = derive(&Observations::empty("demo", 0));
    /// assert!(p.check("session.episode").is_some());
    /// assert!(p.check("nothing.here").is_none());
    /// ```
    pub fn check(&self, id: &str) -> Option<&Check> {
        self.sections
            .iter()
            .flat_map(|s| &s.checks)
            .find(|c| c.id == id)
    }

    /// Every check's verdict by id: the part two surfaces must agree on.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::{derive, Observations, Verdict};
    /// let v = derive(&Observations::empty("demo", 0)).verdicts();
    /// assert_eq!(v["verification.coverage"], Verdict::Unavailable);
    /// ```
    pub fn verdicts(&self) -> BTreeMap<String, Verdict> {
        self.sections
            .iter()
            .flat_map(|s| &s.checks)
            .map(|c| (c.id.clone(), c.verdict))
            .collect()
    }
}

// ---------------------------------------------------------------- observations

/// What git said about the work tree, taken from the snapshot's one `git status` rather than
/// asked again.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, GitObservation, Observations, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// assert_eq!(derive(&o).check("repository.git").unwrap().verdict, Verdict::Unavailable);
/// o.git = Some(GitObservation { branch: None, head: Some("a".repeat(40)), clean: false, changed: 3 });
/// let git = derive(&o);
/// let c = git.check("repository.git").unwrap();
/// assert_eq!(c.verdict, Verdict::Active);
/// assert!(c.summary.contains("detached") && c.summary.contains("3 path(s) changed"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GitObservation {
    /// The branch, when HEAD names one.
    pub branch: Option<String>,
    /// The commit HEAD names.
    pub head: Option<String>,
    /// Whether nothing is staged, modified, untracked or conflicted.
    pub clean: bool,
    /// Paths that are not clean.
    pub changed: u32,
}

/// The open episode, read from `session-current.yaml`, with whether it is this checkout's.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, EpisodeObservation, Observations, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.episode = Some(EpisodeObservation { id: "s-1".into(), this_checkout: false, ..Default::default() });
/// // an episode another checkout opened is not this work
/// assert_eq!(derive(&o).check("session.episode").unwrap().verdict, Verdict::Degraded);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EpisodeObservation {
    /// The episode id.
    pub id: String,
    /// When it opened.
    pub started_at: String,
    /// The provider that opened it, when one did.
    pub provider: String,
    /// The commit its briefing was written at.
    pub start_head: String,
    /// `clean` or `dirty` when its briefing was written.
    pub start_working_tree: String,
    /// Whether the record belongs to this checkout.
    pub this_checkout: bool,
}

/// The task record, read from `current.yaml` through the continuity module's own reader.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, Observations, TaskObservation, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.task = Some(TaskObservation { id: "t-1".into(), outcome: "active".into(), ..Default::default() });
/// assert_eq!(derive(&o).check("session.task").unwrap().verdict, Verdict::Active);
/// o.task = Some(TaskObservation { id: "t-1".into(), outcome: "handed_over".into(), ..Default::default() });
/// assert_eq!(derive(&o).check("session.task").unwrap().verdict, Verdict::NotApplicable);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TaskObservation {
    /// The task id.
    pub id: String,
    /// What it is.
    pub task: String,
    /// `active` (or empty, for an older record) while it is in progress; the outcome once it
    /// ended.
    pub outcome: String,
    /// When it started.
    pub started_at: String,
}

/// The handover a resuming worker would be given, judged by continuity's own freshness rule.
///
/// ```
/// use majordomus_cli::capability::builtin::continuity::Freshness;
/// use majordomus_cli::environment::preflight::{derive, HandoverObservation, Observations, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.handover = Some(HandoverObservation {
///     path: "h.md".into(), freshness: Freshness::Aging, reason: "5h old".into(), divergence: "exact".into(),
/// });
/// assert_eq!(derive(&o).check("session.handover").unwrap().verdict, Verdict::Fresh);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoverObservation {
    /// Repository-relative path.
    pub path: String,
    /// How old it is, against the policy's thresholds.
    pub freshness: Freshness,
    /// Why, in one phrase.
    pub reason: String,
    /// Where its commit sits relative to HEAD.
    pub divergence: String,
}

/// What the continuity commands last left in this checkout's `continuity.json`: the
/// handovers other devices published that could be resumed here, as the last sync computed
/// them, and how that sync went. Read from that one file — never from the store, never from
/// a remote — so that entering a directory costs no git call and no network.
///
/// A checkout that publishes and has never synced is told to sync:
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, ContinuityObservation, Observations, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.continuity = Some(ContinuityObservation { offers: Vec::new(), last_sync: None });
/// let c = derive(&o).check("session.continuity").unwrap().clone();
/// assert_eq!(c.verdict, Verdict::Unknown);
/// assert!(c.summary.contains("never synced"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityObservation {
    /// Resumable handovers from other devices.
    pub offers: Vec<crate::continuity::local::Offer>,
    /// The last sync.
    pub last_sync: Option<crate::continuity::local::SyncNote>,
}

/// Whether the policy parsed, was refused, or was never read by this call.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, Observations, PolicyObservation, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.policy = PolicyObservation::Refused("unknown key".into());
/// assert_eq!(derive(&o).check("governance.policy").unwrap().verdict, Verdict::Failed);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PolicyObservation {
    /// It parsed.
    Parsed,
    /// It did not; the reason.
    Refused(String),
    /// Nobody read it.
    #[default]
    NotRead,
}

/// The rule corpus, counted by [`crate::rules::report`] against a commit.
///
/// ```
/// use majordomus_cli::environment::preflight::RulesTally;
/// use majordomus_cli::evidence::Ledger;
/// use majordomus_cli::synthetic::SyntheticRepository;
/// let repo = SyntheticRepository::small().unwrap();
/// let report = majordomus_cli::rules::report(&repo.index().unwrap(), &Ledger::empty());
/// let tally = RulesTally::of(&report);
/// assert_eq!(tally.rules, report.coverage.rules);
/// assert_eq!(tally.proven, 0, "an empty ledger proves nothing");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PreflightRulesTally")]
pub struct RulesTally {
    /// The commit it was counted at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// `clean`, `dirty` or `unknown` when it was counted.
    pub working_tree: String,
    /// Rules discovered.
    pub rules: usize,
    /// Of those, blocking.
    pub blocking: usize,
    /// Of those, the repository's own (`project.`); the rest are vendored.
    pub project: usize,
    /// Rules a CI gate runs.
    pub gated: usize,
    /// Rules in each state, by the state's printed word.
    pub states: BTreeMap<String, usize>,
    /// Rules proven against the tree they were counted at.
    pub proven: usize,
    /// Rules whose latest recorded run failed.
    pub failing: usize,
    /// Rules that declare a reader enforces them.
    pub reviewed: usize,
    /// Rules naming neither a validator nor a test.
    pub unproven: usize,
    /// Rules whose class their proof does not support.
    pub findings: usize,
    /// The rules corpus verdict the report gave, `rules report`'s own (I1965): the
    /// enforcement check is verified only when it is proven. Absent in a tally cached before
    /// it was carried, which then verifies nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<RulesVerdict>,
}

impl RulesTally {
    /// The tally of one report: the counts entry needs, stamped with the commit and tree the
    /// report was derived against, so a later reader can tell when it went stale.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::RulesTally;
    /// use majordomus_cli::rules::{RulesReport, RulesVerdict};
    /// let empty = RulesReport { head: None, working_tree: "clean".into(),
    ///     verdict: RulesVerdict::Unproven, rules: vec![], states: Default::default(),
    ///     coverage: Default::default(), findings: vec![], satisfied: true };
    /// assert_eq!(RulesTally::of(&empty).rules, 0);
    /// ```
    pub fn of(report: &RulesReport) -> Self {
        let count = |s: RuleState| report.states.get(s.label()).copied().unwrap_or(0);
        RulesTally {
            head: report.head.clone(),
            working_tree: report.working_tree.clone(),
            rules: report.coverage.rules,
            blocking: report.coverage.blocking,
            project: report
                .rules
                .iter()
                .filter(|r| r.rule.id.starts_with("project."))
                .count(),
            gated: report.coverage.gated,
            states: report.states.clone(),
            proven: count(RuleState::Proven),
            failing: count(RuleState::Failing),
            reviewed: count(RuleState::Reviewed),
            unproven: count(RuleState::Unproven),
            findings: report.findings.len(),
            verdict: Some(report.verdict),
        }
    }
}

/// Where the rule tally came from: counted now, taken from the cache, or not there at all.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, Observations, RulesObservation, RulesTally, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// assert_eq!(derive(&o).check("governance.rules").unwrap().verdict, Verdict::Unknown);
/// // a cached tally with no commit to compare against cannot be current
/// o.rules = RulesObservation::Cached(RulesTally { rules: 4, ..Default::default() });
/// assert_eq!(derive(&o).check("governance.rules").unwrap().verdict, Verdict::Stale);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesObservation {
    /// Counted in this process.
    Counted(RulesTally),
    /// Taken from the cache a full resolution wrote.
    Cached(RulesTally),
    /// Neither.
    Absent,
}

/// What the lease named and what the address it names answered, if it was asked.
///
/// ```
/// use majordomus_cli::capability::builtin::server::ServerStanding;
/// use majordomus_cli::environment::preflight::{derive, Observations, ServerObservation, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.server = ServerObservation {
///     standing: Some(ServerStanding::Outdated),
///     reason: Some("the server is serving version 0.6.1".into()),
///     ..Default::default()
/// };
/// assert_eq!(derive(&o).check("integration.server").unwrap().verdict, Verdict::Degraded);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerObservation {
    /// Where it stands; `None` when there is a lease and nobody asked the address.
    pub standing: Option<ServerStanding>,
    /// Why, when it is not ready.
    pub reason: Option<String>,
    /// The address it published.
    pub url: Option<String>,
    /// Its process id.
    pub pid: Option<u32>,
    /// The version it serves.
    pub version: Option<String>,
    /// Every surface its index lists, with whether it is ready; empty when it did not answer.
    pub surfaces: Vec<(String, String, bool)>,
    /// Whether the answer came from this very process, which holds the lease.
    pub this_process: bool,
}

/// The peer board's tally, when somebody asked it.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, Observations, PeersObservation, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.peers = Ok(PeersObservation { attached: 3, detached: 1, announced: 2 });
/// let p = derive(&o);
/// assert_eq!(p.check("integration.peers").unwrap().verdict, Verdict::Active);
/// assert!(p.check("integration.peers").unwrap().summary.starts_with("3 attached"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PeersObservation {
    /// Peers attached now.
    pub attached: usize,
    /// Peers gone whose claims the board still shows.
    pub detached: usize,
    /// Attached peers that announced what they are doing.
    pub announced: usize,
}

/// The evidence ledger, joined to the tree in front of you.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, LedgerObservation, Observations, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.ledger = LedgerObservation::Unreadable("version 9".into());
/// assert_eq!(derive(&o).check("verification.tests").unwrap().verdict, Verdict::Failed);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LedgerObservation {
    /// No ledger file.
    #[default]
    Absent,
    /// A ledger this executable cannot read; the reason.
    Unreadable(String),
    /// The ledger, joined to HEAD.
    Read {
        /// Recorded executions: the latest run of each test.
        total: usize,
        /// Of those, proven at this tree by the freshness function `evidence show` judges
        /// with (I1965): a pass recorded on a commit HEAD contains, on a clean tree, whose
        /// test and its inputs are unchanged since.
        current: usize,
        /// Of those, a recorded failure, timeout or error, whatever commit it ran on.
        current_failing: usize,
        /// Of those, a test that declined to run: a skip, which is not run, never a failure.
        not_run: usize,
        /// The commit of the newest execution.
        newest_commit: String,
        /// When the newest execution was recorded.
        newest_at: String,
    },
}

/// Where `scripts/pages current` — the generation check the pre-commit hook runs — records its
/// last verdict, relative to the repository root.
pub const GENERATION_RECORD: &str = ".ai/local/state/generation/check.json";

/// The last generation check `scripts/pages current` recorded, and the tree HEAD has now.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, GenerationObservation, Observations, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.generation = GenerationObservation::Unreadable("schema 9".into());
/// assert_eq!(derive(&o).check("verification.docs").unwrap().verdict, Verdict::Unknown);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GenerationObservation {
    /// No record: the check has not run in this checkout.
    #[default]
    Absent,
    /// A record this executable cannot read; the reason.
    Unreadable(String),
    /// The record, and HEAD's tree when git could name it.
    Read {
        /// What the check recorded.
        record: GenerationRecord,
        /// `git rev-parse HEAD^{tree}` now.
        head_tree: Option<String>,
    },
}

/// One recorded generation check: the fields of [`GENERATION_RECORD`] this reads.
///
/// ```
/// use majordomus_cli::environment::preflight::GenerationRecord;
/// let r: GenerationRecord = serde_json::from_str(r#"{"schema": 1, "check": "scripts/pages current",
///   "commit": "abc", "tree": "", "at": "2026-09-30T00:00:00Z", "outcome": "pass"}"#).unwrap();
/// // an empty tree is a working tree that was not the index: the check proved no tree
/// assert!(r.tree.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GenerationRecord {
    /// The format; this reads 1.
    pub schema: u32,
    /// HEAD when the check ran; before a commit, that commit's parent.
    #[serde(default)]
    pub commit: String,
    /// The tree the check measured (`git write-tree` of the index), or empty when the working
    /// tree differed from the index and so no tree is what was measured.
    #[serde(default)]
    pub tree: String,
    /// When it was recorded, RFC 3339.
    pub at: String,
    /// `pass`, `fail`, or `partial` when the registry half could not be checked.
    pub outcome: String,
}

/// Where `scripts/rust-coverage` records the last measurement it made itself, relative to
/// the repository root. Local state: a measurement belongs to the checkout that ran it.
pub const COVERAGE_RECORD: &str = ".ai/local/state/coverage/rust.json";

/// The last coverage measurement `scripts/rust-coverage` recorded, as it recorded it.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, CoverageObservation, Observations, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.coverage = CoverageObservation::Unreadable("schema 9".into());
/// assert_eq!(derive(&o).check("verification.coverage").unwrap().verdict, Verdict::Unknown);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CoverageObservation {
    /// No record: nothing in this checkout has measured coverage.
    #[default]
    Absent,
    /// A record this executable cannot read; the reason.
    Unreadable(String),
    /// The record.
    Read(CoverageRecord),
}

/// One recorded coverage measurement: the fields of [`COVERAGE_RECORD`] this reads.
///
/// ```
/// use majordomus_cli::environment::preflight::CoverageRecord;
/// let r: CoverageRecord = serde_json::from_str(r#"{"schema": 1, "commit": "abc",
///   "working_tree": "clean", "at": "2026-09-30T00:00:00Z", "outcome": "pass",
///   "crate": {"lines": {"covered": 9, "total": 10}, "functions": {"covered": 1, "total": 1},
///             "regions": {"covered": 3, "total": 4}}}"#).unwrap();
/// // a record written before the suite's exit status was kept reads as a passing suite
/// assert_eq!(r.suite_exit, 0);
/// assert_eq!(r.krate.lines.covered, 9);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CoverageRecord {
    /// The format; this reads 1.
    pub schema: u32,
    /// HEAD when the measurement began.
    pub commit: String,
    /// `clean` only when the tree was clean and HEAD unmoved from the run's start to its end.
    pub working_tree: String,
    /// When it was recorded, RFC 3339.
    pub at: String,
    /// `pass` or `fail` against the thresholds, or `report` when none was held.
    pub outcome: String,
    /// cargo's exit status for the instrumented suite; non-zero means a test failed.
    #[serde(default)]
    pub suite_exit: i32,
    /// The crate, test code excluded.
    #[serde(rename = "crate")]
    pub krate: CoverageDimensions,
}

/// Covered over total for each of the three dimensions llvm-cov measures: lines, functions
/// and regions, of the crate with its test code excluded.
///
/// ```
/// use majordomus_cli::environment::preflight::CoverageDimensions;
/// let d: CoverageDimensions = serde_json::from_str(r#"{"lines": {"covered": 9, "total": 10},
///   "functions": {"covered": 1, "total": 2}, "regions": {"covered": 0, "total": 0}}"#).unwrap();
/// assert_eq!((d.functions.covered, d.functions.total), (1, 2));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CoverageDimensions {
    /// Lines.
    pub lines: CoverageFraction,
    /// Functions.
    pub functions: CoverageFraction,
    /// Regions.
    pub regions: CoverageFraction,
}

/// One dimension of a measurement: executed over executable.
///
/// ```
/// use majordomus_cli::environment::preflight::CoverageFraction;
/// let f: CoverageFraction = serde_json::from_str(r#"{"covered": 3, "total": 4}"#).unwrap();
/// assert!(f.covered <= f.total);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CoverageFraction {
    /// Executed.
    pub covered: u64,
    /// Executable.
    pub total: u64,
}

impl CoverageFraction {
    fn percent(&self) -> f64 {
        if self.total == 0 {
            100.0
        } else {
            self.covered as f64 * 100.0 / self.total as f64
        }
    }
}

/// The newest commit of the deployment ref, and the source commit it says it was built from.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, DeploymentObservation, Observations, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.deployment = DeploymentObservation::Published { commit: "d".into(), at: "t".into(), source: None };
/// // a deployment that does not name its source proves nothing about any commit
/// assert_eq!(derive(&o).check("verification.deployment").unwrap().verdict, Verdict::Unknown);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DeploymentObservation {
    /// The ref is not in this clone.
    #[default]
    NoRef,
    /// The newest deployment commit, and the source commit it names.
    Published {
        /// The deployment commit.
        commit: String,
        /// When it was committed.
        at: String,
        /// The source commit it was built from, when its message names one.
        source: Option<String>,
    },
}

/// Everything [`derive()`] decides from. Plain data: a test builds one by hand.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, GitObservation, Observations, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// o.git = Some(GitObservation { branch: Some("main".into()), head: Some("a".repeat(40)), clean: true, changed: 0 });
/// assert_eq!(derive(&o).check("repository.git").unwrap().verdict, Verdict::Active);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observations {
    /// The repository's name.
    pub repository: String,
    /// When they were taken, RFC 3339.
    pub generated_at: String,
    /// The same instant, seconds since the epoch.
    pub now: i64,
    /// How the environment was resolved.
    pub resolution: Resolution,
    /// Version control.
    pub git: Option<GitObservation>,
    /// The open episode.
    pub episode: Option<EpisodeObservation>,
    /// The task record.
    pub task: Option<TaskObservation>,
    /// The handover a resuming worker would get.
    pub handover: Option<HandoverObservation>,
    /// What other devices published that could be resumed here; `None` when the
    /// continuity commands never ran in this checkout.
    pub continuity: Option<ContinuityObservation>,
    /// The policy.
    pub policy: PolicyObservation,
    /// The rule tally.
    pub rules: RulesObservation,
    /// Architecture decisions the index holds, when counted.
    pub adrs: Option<usize>,
    /// The shared server.
    pub server: ServerObservation,
    /// The peer board; `None` with the reason when it was not asked.
    pub peers: Result<PeersObservation, String>,
    /// The evidence ledger.
    pub ledger: LedgerObservation,
    /// The last recorded coverage measurement.
    pub coverage: CoverageObservation,
    /// The last recorded generation check.
    pub generation: GenerationObservation,
    /// Provider projections against their templates.
    pub projections: Vec<(String, ProjectionState)>,
    /// The deployment ref.
    pub deployment: DeploymentObservation,
    /// The browser bridges of the providers this checkout is configured for. Empty when no
    /// such provider declares one, and then nothing is said about a browser.
    pub browser: Vec<BrowserObservation>,
}

/// One provider whose client drives a browser beside this repository's server, and whether
/// this machine has the native messaging host its bridge needs.
///
/// The capability is the declaration's (`share/providers.yaml`, `offers.browser`); the host is
/// this machine's, written once per person by the client itself (Claude Code's `/chrome`), and
/// a project can neither write it nor turn the bridge on.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, BrowserObservation, Observations, Verdict};
/// let mut o = Observations::empty("demo", 0);
/// assert!(derive(&o).check("integration.browser").is_none(), "no bridge declared, nothing said");
/// o.browser.push(BrowserObservation {
///     provider: "claude-code".into(),
///     title: "Claude Code".into(),
///     host: "com.anthropic.claude_code_browser_extension".into(),
///     setup: "in Claude Code: /chrome, Enabled by default".into(),
///     manifest: None,
/// });
/// let c = derive(&o).check("integration.browser").unwrap().clone();
/// assert_eq!(c.verdict, Verdict::Unavailable);
/// assert!(c.next.unwrap().contains("/chrome"), "the remedy is the declaration's");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserObservation {
    /// The provider id.
    pub provider: String,
    /// The provider's title.
    pub title: String,
    /// The native messaging host its bridge registers with the browser.
    pub host: String,
    /// What the person does, once, to install it: the declaration's words.
    pub setup: String,
    /// The host's manifest on this machine, when there is one.
    pub manifest: Option<std::path::PathBuf>,
}

/// The directories, under `home`, where a Chromium browser looks for a person's native
/// messaging hosts: Chrome, Chromium, Edge and Brave, on macOS and on Linux. Both systems'
/// paths are listed on both, because the one that does not apply never exists.
///
/// ```
/// use majordomus_cli::environment::preflight::native_host_dirs;
/// let dirs = native_host_dirs(std::path::Path::new("/home/a"));
/// assert!(dirs.iter().any(|d| d.ends_with("Google/Chrome/NativeMessagingHosts")));
/// assert!(dirs.iter().any(|d| d.ends_with(".config/google-chrome/NativeMessagingHosts")));
/// ```
pub fn native_host_dirs(home: &Path) -> Vec<std::path::PathBuf> {
    [
        "Library/Application Support/Google/Chrome",
        "Library/Application Support/Chromium",
        "Library/Application Support/Microsoft Edge",
        "Library/Application Support/BraveSoftware/Brave-Browser",
        ".config/google-chrome",
        ".config/chromium",
        ".config/microsoft-edge",
        ".config/BraveSoftware/Brave-Browser",
    ]
    .iter()
    .map(|browser| home.join(browser).join("NativeMessagingHosts"))
    .collect()
}

/// The first manifest of the native messaging host `host` under `home`, in the order
/// [`native_host_dirs`] lists the browsers.
///
/// ```
/// use majordomus_cli::environment::preflight::native_host_manifest;
/// let home = std::env::temp_dir().join(format!("mj-nmh-doc-{}", std::process::id()));
/// assert_eq!(native_host_manifest(&home, "com.example.host"), None);
/// let dir = home.join(".config/chromium/NativeMessagingHosts");
/// std::fs::create_dir_all(&dir).unwrap();
/// std::fs::write(dir.join("com.example.host.json"), "{}").unwrap();
/// assert_eq!(native_host_manifest(&home, "com.example.host"), Some(dir.join("com.example.host.json")));
/// std::fs::remove_dir_all(&home).unwrap();
/// ```
pub fn native_host_manifest(home: &Path, host: &str) -> Option<std::path::PathBuf> {
    native_host_dirs(home)
        .into_iter()
        .map(|dir| dir.join(format!("{host}.json")))
        .find(|manifest| manifest.is_file())
}

impl Observations {
    /// Observations of nothing at all: every reading absent.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::Observations;
    /// let o = Observations::empty("demo", 0);
    /// assert!(o.git.is_none() && o.episode.is_none());
    /// ```
    pub fn empty(repository: &str, now: i64) -> Self {
        Observations {
            repository: repository.into(),
            generated_at: "1970-01-01T00:00:00Z".into(),
            now,
            resolution: Resolution::Fast,
            git: None,
            episode: None,
            task: None,
            handover: None,
            continuity: None,
            policy: PolicyObservation::NotRead,
            rules: RulesObservation::Absent,
            adrs: None,
            server: ServerObservation::default(),
            peers: Err("not asked".into()),
            ledger: LedgerObservation::Absent,
            coverage: CoverageObservation::Absent,
            generation: GenerationObservation::Absent,
            projections: Vec::new(),
            deployment: DeploymentObservation::NoRef,
            browser: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------- deriving

fn short(commit: &str) -> &str {
    &commit[..12.min(commit.len())]
}

/// The preflight these observations support. Reads nothing.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, DeploymentObservation, GitObservation, Observations, Verdict};
/// let head = "b".repeat(40);
/// let mut o = Observations::empty("demo", 0);
/// o.git = Some(GitObservation { branch: None, head: Some(head.clone()), clean: true, changed: 0 });
/// o.deployment = DeploymentObservation::Published { commit: "d".into(), at: "t".into(), source: Some(head) };
/// assert_eq!(derive(&o).check("verification.deployment").unwrap().verdict, Verdict::Verified);
/// ```
pub fn derive(o: &Observations) -> Preflight {
    let head = o.git.as_ref().and_then(|g| g.head.clone());
    let clean = o.git.as_ref().map(|g| g.clean);
    let sections = vec![
        Section {
            id: "repository".into(),
            title: "Repository".into(),
            checks: vec![git_check(o)],
        },
        Section {
            id: "session".into(),
            title: "Session".into(),
            checks: vec![
                episode_check(o),
                task_check(o),
                context_check(o, head.as_deref(), clean),
                handover_check(o),
                continuity_check(o),
            ],
        },
        Section {
            id: "governance".into(),
            title: "Governance".into(),
            checks: vec![
                policy_check(o),
                rules_check(o, head.as_deref()),
                adrs_check(o),
            ],
        },
        Section {
            id: "integration".into(),
            title: "Integration".into(),
            checks: [
                server_check(o),
                surface_check(o, "mcp", "integration.mcp", "MCP"),
                surface_check(o, "api", "integration.api", "API"),
                surface_check(o, "cockpit", "integration.cockpit", "Cockpit"),
                peers_check(o),
            ]
            .into_iter()
            .chain(browser_check(o))
            .collect(),
        },
        Section {
            id: "verification".into(),
            title: "Verification".into(),
            checks: vec![
                tests_check(o),
                coverage_check(o, head.as_deref(), clean),
                enforcement_check(o, head.as_deref(), clean),
                projections_check(o),
                docs_check(o, clean),
                deployment_check(o, head.as_deref()),
            ],
        },
    ];
    // Most urgent first, and within one urgency in the order the sections declare their
    // checks: one pass per level over a list already in canonical order, so no sort is
    // needed and none can disagree with the declaration order.
    let attention: Vec<String> = (0..=Verdict::Unknown.urgency().unwrap_or(0))
        .flat_map(|level| {
            sections
                .iter()
                .flat_map(|s| &s.checks)
                .filter(move |c| c.verdict.urgency() == Some(level))
                .map(|c| c.id.clone())
        })
        .collect();
    Preflight {
        schema: Preflight::schema_id(),
        generated_at: o.generated_at.clone(),
        resolution: o.resolution,
        repository: o.repository.clone(),
        branch: o.git.as_ref().and_then(|g| g.branch.clone()),
        head,
        sections,
        attention,
    }
}

fn git_check(o: &Observations) -> Check {
    match &o.git {
        Some(g) => Check::new(
            "repository.git",
            "git",
            Verdict::Active,
            format!(
                "{} · {}",
                g.branch.as_deref().unwrap_or("detached"),
                if g.clean {
                    "clean".to_string()
                } else {
                    format!("{} path(s) changed", g.changed)
                }
            ),
            vec![Evidence::new(
                "git status --porcelain=v2 --branch",
                format!("HEAD {}", g.head.as_deref().map(short).unwrap_or("unborn")),
            )],
        ),
        None => Check::new(
            "repository.git",
            "git",
            Verdict::Unavailable,
            "git could not be asked about this checkout",
            vec![],
        ),
    }
}

const SESSION_RECORD: &str = ".ai/local/state/session-current.yaml";
const TASK_RECORD: &str = ".ai/local/state/current.yaml";

fn episode_check(o: &Observations) -> Check {
    match &o.episode {
        Some(e) if e.this_checkout => Check::new(
            "session.episode",
            "episode",
            Verdict::Active,
            format!(
                "{} opened {}{}",
                e.id,
                e.started_at,
                if e.provider.is_empty() {
                    String::new()
                } else {
                    format!(" by {}", e.provider)
                }
            ),
            vec![Evidence::new(
                SESSION_RECORD,
                format!("session_id {}", e.id),
            )],
        )
        .next("majordomus session"),
        Some(e) => Check::new(
            "session.episode",
            "episode",
            Verdict::Degraded,
            format!(
                "the open episode {} belongs to another checkout; nothing about it is this work",
                e.id
            ),
            vec![Evidence::new(
                SESSION_RECORD,
                "worktree names another checkout",
            )],
        ),
        None => Check::new(
            "session.episode",
            "episode",
            Verdict::Unavailable,
            "no episode is open; a provider's start event opens one",
            vec![],
        )
        .next("majordomus session open"),
    }
}

/// Whether a task record is still in progress. `majordomus start` writes `outcome: active`
/// and `finish` or `handover` replaces it; a record written before that key existed has none.
fn in_progress(t: &TaskObservation) -> bool {
    t.outcome.is_empty() || t.outcome == "active"
}

fn task_check(o: &Observations) -> Check {
    match &o.task {
        Some(t) if in_progress(t) => Check::new(
            "session.task",
            "task",
            Verdict::Active,
            format!("{}: {}", t.id, t.task),
            vec![Evidence::new(
                TASK_RECORD,
                format!("started {}, in progress", t.started_at),
            )],
        )
        .next("majordomus check"),
        Some(t) => Check::new(
            "session.task",
            "task",
            Verdict::NotApplicable,
            format!(
                "no task is in progress; the last, {}, ended {}",
                t.id, t.outcome
            ),
            vec![Evidence::new(TASK_RECORD, format!("outcome {}", t.outcome))],
        )
        .next("majordomus start \"<task>\" --scope <paths>"),
        None => Check::new(
            "session.task",
            "task",
            Verdict::NotApplicable,
            "no task has been started in this checkout",
            vec![],
        )
        .next("majordomus start \"<task>\" --scope <paths>"),
    }
}

/// The briefing an episode was given is exact at the commit and tree it was written at. It
/// goes stale when HEAD moves, when the tree changes under it, or when a task starts after
/// it — the three things a briefing is about.
fn context_check(o: &Observations, head: Option<&str>, clean: Option<bool>) -> Check {
    let Some(e) = o.episode.as_ref().filter(|e| e.this_checkout) else {
        return Check::new(
            "session.context",
            "context",
            Verdict::Unknown,
            "no episode of this checkout, so no briefing to judge",
            vec![],
        );
    };
    let evidence = vec![Evidence::new(
        SESSION_RECORD,
        format!(
            "briefing written at {} ({})",
            short(&e.start_head),
            if e.start_working_tree.is_empty() {
                "tree unrecorded"
            } else {
                &e.start_working_tree
            }
        ),
    )];
    let Some(head) = head else {
        return Check::new(
            "session.context",
            "context",
            Verdict::Unknown,
            "git named no HEAD to compare the briefing with",
            evidence,
        );
    };
    let mut why: Vec<String> = Vec::new();
    if e.start_head.is_empty() {
        why.push("the episode recorded no commit".into());
    } else if e.start_head != head {
        why.push(format!(
            "HEAD moved from {} to {}",
            short(&e.start_head),
            short(head)
        ));
    }
    if e.start_working_tree == "clean" && clean == Some(false) {
        why.push("the tree changed since".into());
    }
    // A briefing written over a dirty tree cannot be shown exact later: the record keeps the
    // word `dirty`, not which changes, so an edit or a revert since is invisible. It is not
    // stale either — nothing is known to have moved — so it is reported as what it is.
    if why.is_empty() && e.start_working_tree != "clean" {
        return Check::new(
            "session.context",
            "context",
            Verdict::Unknown,
            format!(
                "the briefing was written over a {} tree at {}, so whether the tree changed since cannot be judged",
                if e.start_working_tree.is_empty() {
                    "an unrecorded"
                } else {
                    e.start_working_tree.as_str()
                },
                short(head)
            ),
            evidence,
        )
        .next("majordomus context");
    }
    if let Some(t) = &o.task {
        if in_progress(t) && !t.started_at.is_empty() && t.started_at > e.started_at {
            why.push(format!("task {} started after it", t.id));
        }
    }
    if why.is_empty() {
        Check::new(
            "session.context",
            "context",
            Verdict::Fresh,
            format!("the briefing is exact at {}", short(head)),
            evidence,
        )
    } else {
        Check::new(
            "session.context",
            "context",
            Verdict::Stale,
            format!("the briefing is stale: {}", why.join("; ")),
            evidence,
        )
        .next("majordomus context")
    }
}

fn handover_check(o: &Observations) -> Check {
    let Some(h) = &o.handover else {
        return Check::new(
            "session.handover",
            "handover",
            Verdict::NotApplicable,
            "no handover is recorded for this branch",
            vec![],
        );
    };
    let verdict = match h.freshness {
        Freshness::Fresh | Freshness::Aging => Verdict::Fresh,
        Freshness::Stale | Freshness::Invalid => Verdict::Stale,
        Freshness::Unknown => Verdict::Unknown,
    };
    Check::new(
        "session.handover",
        "handover",
        verdict,
        format!(
            "{} and {}: {}",
            h.freshness.as_str(),
            h.divergence,
            h.reason
        ),
        vec![Evidence::new(
            &h.path,
            format!("session.freshness judged it {}", h.freshness.as_str()),
        )],
    )
    .next("majordomus handover --resolve")
}

fn continuity_check(o: &Observations) -> Check {
    const FILE: &str = ".ai/local/state/continuity.json";
    let Some(c) = &o.continuity else {
        return Check::new(
            "session.continuity",
            "continuity",
            Verdict::NotApplicable,
            "no handover was published or synced from this checkout",
            vec![],
        );
    };
    if let Some(first) = c.offers.first() {
        let more = if c.offers.len() > 1 {
            format!(" (+{} more)", c.offers.len() - 1)
        } else {
            String::new()
        };
        let about: Vec<&str> = [first.branch.as_deref(), first.issue.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        return Check::new(
            "session.continuity",
            "continuity",
            Verdict::Active,
            format!(
                "resumable handover from {} ({}){more}",
                first.device,
                about.join(", ")
            ),
            vec![Evidence::new(
                FILE,
                format!(
                    "record {} published {}",
                    &first.record[..12.min(first.record.len())],
                    first.published_at
                ),
            )],
        )
        .next("majordomus-cli continuity plan");
    }
    match &c.last_sync {
        Some(sync) if sync.outcome != "ok" => Check::new(
            "session.continuity",
            "continuity",
            Verdict::Degraded,
            format!(
                "the last sync with {} was {}; published handovers may be waiting there",
                sync.remote, sync.outcome
            ),
            vec![Evidence::new(
                FILE,
                format!("last_sync {} at {}", sync.outcome, sync.at),
            )],
        )
        .next("majordomus-cli continuity sync"),
        Some(sync) => Check::new(
            "session.continuity",
            "continuity",
            Verdict::Fresh,
            format!(
                "nothing waiting from another device as of the last sync ({})",
                sync.at
            ),
            vec![Evidence::new(FILE, format!("last_sync ok at {}", sync.at))],
        ),
        None => Check::new(
            "session.continuity",
            "continuity",
            Verdict::Unknown,
            "this checkout publishes handovers and has never synced",
            vec![],
        )
        .next("majordomus-cli continuity sync"),
    }
}

fn policy_check(o: &Observations) -> Check {
    const POLICY: &str = ".ai/repo/policy.yaml";
    match &o.policy {
        PolicyObservation::Parsed => Check::new(
            "governance.policy",
            "policy",
            Verdict::Active,
            "the policy parses and every command reads it",
            vec![Evidence::new(POLICY, "parsed by LoadedPolicy")],
        ),
        PolicyObservation::Refused(reason) => Check::new(
            "governance.policy",
            "policy",
            Verdict::Failed,
            format!("the policy does not parse: {reason}"),
            vec![Evidence::new(POLICY, "refused")],
        )
        .next("majordomus doctor"),
        PolicyObservation::NotRead => Check::new(
            "governance.policy",
            "policy",
            Verdict::Unknown,
            "the policy was not read",
            vec![],
        ),
    }
}

fn tally_of(o: &Observations) -> Option<(&RulesTally, &'static str)> {
    match &o.rules {
        RulesObservation::Counted(t) => Some((t, "rules.report over the index")),
        RulesObservation::Cached(t) => Some((
            t,
            ".ai/local/state/environment/snapshot.json (rules.report, cached)",
        )),
        RulesObservation::Absent => None,
    }
}

fn rules_check(o: &Observations, head: Option<&str>) -> Check {
    let Some((t, source)) = tally_of(o) else {
        return Check::new(
            "governance.rules",
            "rules",
            Verdict::Unknown,
            "not counted: the rule corpus is counted from the index, which entry never builds",
            vec![],
        )
        .next("majordomus env preflight --full");
    };
    let summary = format!(
        "{} discovered ({} blocking; {} project, {} vendored) · {} run by a CI gate",
        t.rules,
        t.blocking,
        t.project,
        t.rules - t.project,
        t.gated
    );
    let evidence = vec![Evidence::new(
        source,
        format!(
            "counted at {}",
            t.head.as_deref().map(short).unwrap_or("an unknown commit")
        ),
    )];
    match (t.head.as_deref(), head) {
        (Some(counted), Some(now)) if counted == now => Check::new(
            "governance.rules",
            "rules",
            Verdict::Active,
            summary,
            evidence,
        ),
        _ => Check::new(
            "governance.rules",
            "rules",
            Verdict::Stale,
            format!("{summary}; counted at another commit"),
            evidence,
        )
        .next("majordomus env preflight --full"),
    }
}

fn adrs_check(o: &Observations) -> Check {
    match o.adrs {
        Some(n) => Check::new(
            "governance.adrs",
            "ADRs",
            Verdict::Active,
            format!("{n} indexed; none is joined to the current task, so none is claimed relevant"),
            vec![Evidence::new(
                "the index, kind adr",
                format!("{n} object(s)"),
            )],
        )
        .next("majordomus adr list"),
        None => Check::new(
            "governance.adrs",
            "ADRs",
            Verdict::Unknown,
            "not counted: the index was not built and no cache holds a count",
            vec![],
        )
        .next("majordomus env status"),
    }
}

fn server_check(o: &Observations) -> Check {
    let s = &o.server;
    // Named through the reader's own constant: the lease has one reader
    // (scripts/ci/lease-reader-check), and a second spelling of its path is where that starts.
    let lease = Evidence::new(
        format!("the shared server's lease ({})", lease::LEASE_PATH),
        match (s.pid, &s.url) {
            (Some(pid), Some(url)) => format!("pid {pid} published {url}"),
            (Some(pid), None) => format!("pid {pid}, no address yet"),
            _ => "no lease".into(),
        },
    );
    let reason = s.reason.clone().unwrap_or_default();
    match s.standing {
        // a runtime state is judged as the lease's word it refines (ServerStanding::refines)
        Some(
            ServerStanding::Ready
            | ServerStanding::MeshAttaching
            | ServerStanding::Operational
            | ServerStanding::Degraded
            | ServerStanding::Stopping,
        ) => {
            let mut evidence = vec![lease];
            evidence.push(if s.this_process {
                Evidence::new("this process", "holds the checkout's lease")
            } else {
                Evidence::new(
                    "GET /",
                    "answers as this checkout's leaseholder, at this executable's version",
                )
            });
            Check::new(
                "integration.server",
                "server",
                Verdict::Verified,
                format!(
                    "version {} serves this checkout at {}",
                    s.version.as_deref().unwrap_or("?"),
                    s.url.as_deref().unwrap_or("?")
                ),
                evidence,
            )
        }
        Some(ServerStanding::Outdated) => Check::new(
            "integration.server",
            "server",
            Verdict::Degraded,
            reason,
            vec![lease, Evidence::new("GET /", "answers, from other code")],
        )
        .next("majordomus serve stop && majordomus serve ensure"),
        Some(ServerStanding::Stale | ServerStanding::Failed) => Check::new(
            "integration.server",
            "server",
            Verdict::Failed,
            reason,
            vec![lease],
        )
        .next("majordomus serve ensure"),
        Some(ServerStanding::Starting | ServerStanding::Building) => Check::new(
            "integration.server",
            "server",
            Verdict::Unknown,
            "a server is binding and has not published an address yet",
            vec![lease],
        )
        .next("majordomus serve status"),
        Some(ServerStanding::Absent | ServerStanding::Stopped) => Check::new(
            "integration.server",
            "server",
            Verdict::Unavailable,
            "no server holds this checkout's lease",
            vec![],
        )
        .next("majordomus serve ensure"),
        None => Check::new(
            "integration.server",
            "server",
            Verdict::Unknown,
            "a lease names a server, and this reading did not ask it",
            vec![],
        )
        .next("majordomus serve status"),
    }
}

fn surface_check(o: &Observations, surface: &str, id: &str, title: &str) -> Check {
    let s = &o.server;
    let listed = s.surfaces.iter().find(|(sid, _, _)| sid == surface);
    let at = |path: &str| {
        s.url
            .as_deref()
            .map(|u| super::services::join(u, path))
            .unwrap_or_else(|| path.to_string())
    };
    match (s.standing, listed) {
        (
            Some(
                ServerStanding::Ready
                | ServerStanding::MeshAttaching
                | ServerStanding::Operational
                | ServerStanding::Degraded
                | ServerStanding::Stopping,
            ),
            Some((_, path, true)),
        ) => Check::new(
            id,
            title,
            Verdict::Verified,
            format!("served at {}", at(path)),
            vec![Evidence::new(
                if s.this_process {
                    "this process"
                } else {
                    "GET /"
                },
                format!("surface {surface} ready"),
            )],
        ),
        (Some(ServerStanding::Outdated), Some((_, path, true))) => Check::new(
            id,
            title,
            Verdict::Degraded,
            format!(
                "served at {} by an outdated server: {}",
                at(path),
                s.reason.as_deref().unwrap_or("another version")
            ),
            vec![Evidence::new("GET /", format!("surface {surface} ready"))],
        ),
        (
            Some(
                ServerStanding::Ready
                | ServerStanding::Outdated
                | ServerStanding::MeshAttaching
                | ServerStanding::Operational
                | ServerStanding::Degraded
                | ServerStanding::Stopping,
            ),
            Some((_, _, false)),
        ) => Check::new(
            id,
            title,
            Verdict::Failed,
            format!("the server answers and lists {surface} as not ready"),
            vec![Evidence::new(
                "GET /",
                format!("surface {surface} not ready"),
            )],
        )
        .next("majordomus serve status"),
        (
            Some(
                ServerStanding::Ready
                | ServerStanding::Outdated
                | ServerStanding::MeshAttaching
                | ServerStanding::Operational
                | ServerStanding::Degraded
                | ServerStanding::Stopping,
            ),
            None,
        ) => Check::new(
            id,
            title,
            Verdict::Failed,
            format!("the server answers and does not list {surface}"),
            vec![Evidence::new("GET /", format!("no surface {surface}"))],
        ),
        (Some(ServerStanding::Absent | ServerStanding::Stopped), _) => Check::new(
            id,
            title,
            Verdict::Unavailable,
            "nothing serves it: no server holds this checkout's lease",
            vec![],
        )
        .next("majordomus serve ensure"),
        (Some(ServerStanding::Stale | ServerStanding::Failed), _) => Check::new(
            id,
            title,
            Verdict::Unavailable,
            "nothing serves it: the lease names a server that does not answer",
            vec![],
        )
        .next("majordomus serve ensure"),
        (Some(ServerStanding::Starting | ServerStanding::Building) | None, _) => Check::new(
            id,
            title,
            Verdict::Unknown,
            "the server behind it was not asked, or is still binding",
            vec![],
        ),
    }
}

/// Whether the browser bridge a configured provider declares can work on this machine. No
/// check at all when none is declared: a provider without a bridge owes nothing here, and a
/// row saying so on every machine would be noise.
fn browser_check(o: &Observations) -> Option<Check> {
    if o.browser.is_empty() {
        return None;
    }
    let declared = |b: &BrowserObservation| {
        Evidence::new(
            "share/providers.yaml",
            format!("{} offers.browser: bridge", b.provider),
        )
    };
    let missing: Vec<&BrowserObservation> =
        o.browser.iter().filter(|b| b.manifest.is_none()).collect();
    if missing.is_empty() {
        let names: Vec<&str> = o.browser.iter().map(|b| b.title.as_str()).collect();
        let evidence = o
            .browser
            .iter()
            .flat_map(|b| {
                let manifest = b.manifest.as_deref().unwrap_or(Path::new(""));
                [
                    declared(b),
                    Evidence::new(
                        manifest.display().to_string(),
                        format!("{} is installed", b.host),
                    ),
                ]
            })
            .collect();
        return Some(Check::new(
            "integration.browser",
            "browser",
            Verdict::Active,
            format!(
                "{} can drive a browser beside this server: the bridge's host is installed",
                names.join(", ")
            ),
            evidence,
        ));
    }
    let names: Vec<String> = missing
        .iter()
        .map(|b| format!("{} ({})", b.title, b.host))
        .collect();
    Some(
        Check::new(
            "integration.browser",
            "browser",
            Verdict::Unavailable,
            format!(
                "{} can drive a browser beside this server, and this machine has no bridge host \
                 for it; a project cannot turn it on, the person does once",
                names.join(", ")
            ),
            missing.iter().map(|b| declared(b)).collect(),
        )
        .next(
            missing
                .iter()
                .map(|b| b.setup.as_str())
                .collect::<Vec<_>>()
                .join("; "),
        ),
    )
}

fn peers_check(o: &Observations) -> Check {
    match &o.peers {
        Ok(p) => {
            let summary = format!(
                "{} attached ({} announced) · {} gone with claims still shown",
                p.attached, p.announced, p.detached
            );
            let evidence = vec![Evidence::new("GET /api/v1/peers", "the board answered")];
            if o.server.standing == Some(ServerStanding::Outdated) {
                Check::new(
                    "integration.peers",
                    "peers",
                    Verdict::Degraded,
                    format!("{summary}, on an outdated server's board"),
                    evidence,
                )
            } else {
                Check::new(
                    "integration.peers",
                    "peers",
                    Verdict::Active,
                    summary,
                    evidence,
                )
            }
        }
        Err(reason) => Check::new(
            "integration.peers",
            "peers",
            if o.server.standing == Some(ServerStanding::Absent) {
                Verdict::Unavailable
            } else {
                Verdict::Unknown
            },
            reason.clone(),
            vec![],
        )
        .next("majordomus env preflight"),
    }
}

fn tests_check(o: &Observations) -> Check {
    const LEDGER: &str = crate::evidence::ledger::LEDGER_PATH;
    match &o.ledger {
        LedgerObservation::Absent => Check::new(
            "verification.tests",
            "tests",
            Verdict::Unavailable,
            "no execution is recorded: the evidence ledger is absent",
            vec![],
        )
        .next("majordomus evidence record"),
        LedgerObservation::Unreadable(reason) => Check::new(
            "verification.tests",
            "tests",
            Verdict::Failed,
            format!("the evidence ledger cannot be read: {reason}"),
            vec![Evidence::new(LEDGER, "unreadable")],
        ),
        LedgerObservation::Read { total: 0, .. } => Check::new(
            "verification.tests",
            "tests",
            Verdict::Unavailable,
            "the evidence ledger records no execution",
            vec![Evidence::new(LEDGER, "0 executions")],
        )
        .next("majordomus evidence record"),
        LedgerObservation::Read {
            total,
            current,
            current_failing,
            not_run,
            newest_commit,
            newest_at,
        } => {
            let evidence = vec![Evidence::new(
                LEDGER,
                format!(
                    "{total} execution(s); newest at {} on {newest_at}",
                    short(newest_commit)
                ),
            )];
            if *current_failing > 0 {
                Check::new(
                    "verification.tests",
                    "tests",
                    Verdict::Failed,
                    format!(
                        "{current_failing} of {total} test(s) failed in their latest recorded run"
                    ),
                    evidence,
                )
                .next("majordomus-cli evidence report")
            } else if current == total {
                Check::new(
                    "verification.tests",
                    "tests",
                    Verdict::Verified,
                    format!("all {total} recorded test(s) are proven at this tree"),
                    evidence,
                )
            } else {
                Check::new(
                    "verification.tests",
                    "tests",
                    Verdict::Stale,
                    format!(
                        "{current} of {total} recorded test(s) are proven at this tree · {not_run} not run (a skip is not a failure); the rest prove another commit, a changed tree or a changed test"
                    ),
                    evidence,
                )
                .next("majordomus-cli evidence report")
            }
        }
    }
}

fn coverage_check(o: &Observations, head: Option<&str>, clean: Option<bool>) -> Check {
    let r = match &o.coverage {
        CoverageObservation::Absent => {
            return Check::new(
                "verification.coverage",
                "coverage",
                Verdict::Unavailable,
                "no coverage measurement is recorded in this checkout: scripts/rust-coverage records the one it makes",
                vec![],
            )
            .next("scripts/rust-coverage")
        }
        CoverageObservation::Unreadable(reason) => {
            return Check::new(
                "verification.coverage",
                "coverage",
                Verdict::Unknown,
                format!("the coverage record cannot be read: {reason}"),
                vec![Evidence::new(COVERAGE_RECORD, reason.clone())],
            )
            .next("scripts/rust-coverage")
        }
        CoverageObservation::Read(r) => r,
    };
    let c = &r.krate;
    let measured = format!(
        "lines {:.2}% ({}/{}) · functions {:.2}% · regions {:.2}%",
        c.lines.percent(),
        c.lines.covered,
        c.lines.total,
        c.functions.percent(),
        c.regions.percent()
    );
    let suite = if r.suite_exit != 0 {
        format!(" · the suite failed (cargo exit {})", r.suite_exit)
    } else {
        String::new()
    };
    let evidence = vec![Evidence::new(
        COVERAGE_RECORD,
        format!(
            "{} at {} on a {} tree: {}",
            short(&r.commit),
            r.at,
            r.working_tree,
            r.outcome
        ),
    )];
    // Currency first, as for the rule tally: a measurement of another commit, or of a tree
    // that was not clean for the whole run, says nothing about the code in front of you.
    let at_head = head.is_some_and(|h| h == r.commit);
    if !at_head || r.working_tree != "clean" || clean == Some(false) {
        return Check::new(
            "verification.coverage",
            "coverage",
            Verdict::Stale,
            format!(
                "{measured}; measured at {} on a {} tree, not this one",
                short(&r.commit),
                r.working_tree
            ),
            evidence,
        )
        .next("scripts/rust-coverage");
    }
    match r.outcome.as_str() {
        "pass" if r.suite_exit == 0 => Check::new(
            "verification.coverage",
            "coverage",
            Verdict::Verified,
            format!("{measured}; both thresholds hold at HEAD"),
            evidence,
        ),
        "report" => Check::new(
            "verification.coverage",
            "coverage",
            Verdict::Active,
            format!("{measured}{suite}; measured at HEAD, no threshold held"),
            evidence,
        )
        .next("scripts/rust-coverage"),
        "pass" | "fail" => Check::new(
            "verification.coverage",
            "coverage",
            Verdict::Failed,
            format!("{measured}{suite}; a threshold does not hold at HEAD"),
            evidence,
        )
        .next("scripts/rust-coverage"),
        other => Check::new(
            "verification.coverage",
            "coverage",
            Verdict::Unknown,
            format!("{measured}; the record's outcome '{other}' is not one this reads"),
            evidence,
        )
        .next("scripts/rust-coverage"),
    }
}

fn enforcement_check(o: &Observations, head: Option<&str>, clean: Option<bool>) -> Check {
    let Some((t, source)) = tally_of(o) else {
        return Check::new(
            "verification.enforcement",
            "enforcement",
            Verdict::Unknown,
            "not derived: the rule proofs are joined over the index, which entry never builds",
            vec![],
        )
        .next("majordomus env preflight --full");
    };
    let owed = t.rules - t.reviewed - t.unproven;
    let summary = format!(
        "{} of {owed} rule(s) with an executable proof are proven against the tree · {} gated with no recorded verdict · {} finding(s)",
        t.proven,
        t.states.get(RuleState::Gated.label()).copied().unwrap_or(0),
        t.findings
    );
    let evidence = vec![Evidence::new(
        source,
        format!(
            "states {}",
            t.states
                .iter()
                .map(|(k, v)| format!("{k} {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    )];
    let at_head = t.head.is_some() && t.head.as_deref() == head;
    // Currency first: a tally about another commit, or counted over a dirty tree (whose
    // changes the tally cannot name), says nothing about this tree — neither that a rule
    // fails here nor that every rule is proven.
    if !at_head || t.working_tree != "clean" || clean == Some(false) {
        let failing = if t.failing > 0 {
            format!("{} rule(s) were failing there · ", t.failing)
        } else {
            String::new()
        };
        Check::new(
            "verification.enforcement",
            "enforcement",
            Verdict::Stale,
            format!(
                "{failing}{summary}; derived at another commit, or over a tree that is not clean"
            ),
            evidence,
        )
        .next("majordomus env preflight --full")
    } else if t.failing > 0 {
        Check::new(
            "verification.enforcement",
            "enforcement",
            Verdict::Failed,
            format!("{} rule(s) failing · {summary}", t.failing),
            evidence,
        )
        .next("majordomus-cli rules report")
    } else if owed == 0 {
        // Zero of zero is not a proof: nothing owes one, so there is nothing to verify.
        Check::new(
            "verification.enforcement",
            "enforcement",
            Verdict::NotApplicable,
            format!("no rule owes an executable proof · {summary}"),
            evidence,
        )
    } else if t.verdict == Some(RulesVerdict::Proven) {
        // the corpus verdict `rules report` gives, not a recount of its states: a blocking
        // rule that is only inputs_unchanged leaves the corpus unproven (I1965)
        Check::new(
            "verification.enforcement",
            "enforcement",
            Verdict::Verified,
            summary,
            evidence,
        )
    } else {
        Check::new(
            "verification.enforcement",
            "enforcement",
            Verdict::Degraded,
            summary,
            evidence,
        )
        .next("majordomus-cli rules report")
    }
}

fn projections_check(o: &Observations) -> Check {
    if o.projections.is_empty() {
        return Check::new(
            "verification.projections",
            "projections",
            Verdict::NotApplicable,
            "the policy declares no provider projection",
            vec![],
        );
    }
    let off: Vec<&str> = o
        .projections
        .iter()
        .filter(|(_, s)| matches!(s, ProjectionState::Stale | ProjectionState::Absent))
        .map(|(id, _)| id.as_str())
        .collect();
    let unknown = o
        .projections
        .iter()
        .filter(|(_, s)| *s == ProjectionState::Unknown)
        .count();
    let evidence = vec![Evidence::new(
        "policy projections[] rendered against their templates",
        format!("{} projection(s)", o.projections.len()),
    )];
    if !off.is_empty() {
        Check::new(
            "verification.projections",
            "projections",
            Verdict::Stale,
            format!("{} differ from their templates", off.join(", ")),
            evidence,
        )
        .next("majordomus generate")
    } else if unknown > 0 {
        Check::new(
            "verification.projections",
            "projections",
            Verdict::Unknown,
            format!(
                "{unknown} projection(s) could not be compared: the distribution was not found"
            ),
            vec![],
        )
    } else {
        Check::new(
            "verification.projections",
            "projections",
            Verdict::Verified,
            format!(
                "{} provider projection(s) match their templates",
                o.projections.len()
            ),
            evidence,
        )
    }
}

fn docs_check(o: &Observations, clean: Option<bool>) -> Check {
    let (r, head_tree) = match &o.generation {
        GenerationObservation::Absent => {
            return Check::new(
                "verification.docs",
                "generated docs",
                Verdict::Unknown,
                "no generation check is recorded in this checkout: scripts/pages current records one, and the pre-commit hook runs it; entry does not run the generator",
                vec![],
            )
            .next("scripts/pages current")
        }
        GenerationObservation::Unreadable(reason) => {
            return Check::new(
                "verification.docs",
                "generated docs",
                Verdict::Unknown,
                format!("the generation record cannot be read: {reason}"),
                vec![Evidence::new(GENERATION_RECORD, reason.clone())],
            )
            .next("scripts/pages current")
        }
        GenerationObservation::Read { record, head_tree } => (record, head_tree.as_deref()),
    };
    let measured = if r.tree.is_empty() {
        "a working tree that was not its index".to_string()
    } else {
        format!("tree {}", short(&r.tree))
    };
    let evidence = vec![Evidence::new(
        GENERATION_RECORD,
        format!("{measured} at {}: {}", r.at, r.outcome),
    )];
    // Currency by tree, not commit: the hook checks the index before the commit exists, and
    // that index is exactly the tree the commit then has.
    let current = !r.tree.is_empty() && head_tree == Some(r.tree.as_str()) && clean != Some(false);
    if !current {
        return Check::new(
            "verification.docs",
            "generated docs",
            Verdict::Stale,
            format!(
                "the last generation check ({}) was of {measured}, not of HEAD's tree over a clean working tree",
                r.outcome
            ),
            evidence,
        )
        .next("scripts/pages current");
    }
    match r.outcome.as_str() {
        "pass" => Check::new(
            "verification.docs",
            "generated docs",
            Verdict::Verified,
            "every generated artifact was checked current against HEAD's tree: the site data by input hash and the registry projections by majordomus generate --check",
            evidence,
        ),
        "fail" => Check::new(
            "verification.docs",
            "generated docs",
            Verdict::Failed,
            "the generation check found stale derived data in HEAD's tree",
            evidence,
        )
        .next("scripts/derive"),
        "partial" => Check::new(
            "verification.docs",
            "generated docs",
            Verdict::Unknown,
            "the site data was checked current against HEAD's tree; the registry half was not, because the executable was not built",
            evidence,
        )
        .next("scripts/pages current"),
        other => Check::new(
            "verification.docs",
            "generated docs",
            Verdict::Unknown,
            format!("the record's outcome '{other}' is not one this reads"),
            evidence,
        )
        .next("scripts/pages current"),
    }
}

fn deployment_check(o: &Observations, head: Option<&str>) -> Check {
    match &o.deployment {
        DeploymentObservation::NoRef => Check::new(
            "verification.deployment",
            "deployment",
            Verdict::Unavailable,
            format!("no {PAGES_REF} in this clone: nothing is known about a deployment"),
            vec![],
        )
        .next("git fetch origin gh-pages"),
        DeploymentObservation::Published {
            commit,
            at,
            source: None,
        } => Check::new(
            "verification.deployment",
            "deployment",
            Verdict::Unknown,
            format!(
                "the newest deployment commit {} names no source commit",
                short(commit)
            ),
            vec![Evidence::new(
                PAGES_REF,
                format!("{} at {at}", short(commit)),
            )],
        ),
        DeploymentObservation::Published {
            commit,
            at,
            source: Some(source),
        } => {
            let evidence = vec![Evidence::new(
                PAGES_REF,
                format!(
                    "{} at {at}: source {} (as last fetched)",
                    short(commit),
                    short(source)
                ),
            )];
            // A source written abbreviated names HEAD when it is a prefix of it; `source` is
            // at least seven hex characters (`observe_deployment` refuses anything shorter).
            if head.is_some_and(|h| h.starts_with(source.as_str())) {
                Check::new(
                    "verification.deployment",
                    "deployment",
                    Verdict::Verified,
                    format!(
                        "the site was built from HEAD {} and published {at}",
                        short(source)
                    ),
                    evidence,
                )
                .next("scripts/pages verify")
            } else {
                Check::new(
                    "verification.deployment",
                    "deployment",
                    Verdict::Stale,
                    format!(
                        "deployed from {} at {at}; HEAD is {}",
                        short(source),
                        head.map(short).unwrap_or("unknown")
                    ),
                    evidence,
                )
                .next("git fetch origin gh-pages")
            }
        }
    }
}

// ---------------------------------------------------------------- observing

/// What a reading may cost: whether it may ask the server, ask the peer board, and use the
/// checkout's cache for answers that spawn git.
///
/// ```
/// use majordomus_cli::environment::preflight::Probe;
/// let entry = Probe::entry();
/// assert!(entry.server && !entry.peers, "entry asks the server and not the board");
/// assert!(!Probe::sealed().server);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    /// Ask the published server's address.
    pub server: bool,
    /// Ask the peer board, which gathers every checkout's and costs tens of milliseconds.
    pub peers: bool,
    /// Read and write the checkout's cache for answers that cost git processes. Never for a
    /// served request: a request with a side effect on the repository would be a defect.
    pub cache: bool,
}

impl Probe {
    /// What entering a directory pays for: one loopback request, no board.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::Probe;
    /// assert!(Probe::entry().server);
    /// ```
    pub fn entry() -> Self {
        Probe {
            server: true,
            peers: false,
            cache: true,
        }
    }

    /// What a person asking for the preflight pays for.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::Probe;
    /// assert!(Probe::asked().peers);
    /// ```
    pub fn asked() -> Self {
        Probe {
            server: true,
            peers: true,
            cache: true,
        }
    }

    /// Nothing outside the process: what a test and a served request use.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::Probe;
    /// assert!(!Probe::sealed().peers);
    /// ```
    pub fn sealed() -> Self {
        Probe {
            server: false,
            peers: false,
            cache: false,
        }
    }
}

/// Read everything a preflight is decided from.
///
/// `environment` is the snapshot already resolved for this call (its version control, layer
/// counts and provider projections are used as they are, never re-read); `policy` is the
/// policy the caller read, or why it could not; `rules` is a tally counted in this process,
/// or `None` to take the one a full resolution cached.
///
/// ```
/// use majordomus_cli::environment::preflight::{derive, observe, Probe, Verdict};
/// use majordomus_cli::environment::{resolve, EnvironmentQuery, Inputs};
/// use majordomus_cli::synthetic::SyntheticRepository;
///
/// let repo = SyntheticRepository::small().unwrap();
/// let repository = majordomus_cli::Repository::open(repo.root()).unwrap();
/// let env = resolve(
///     &Inputs { repository: &repository, share: None, index: None, registry: None, policy: None },
///     &EnvironmentQuery::fast().sealed(),
/// );
/// let p = derive(&observe(repo.root(), &env, Err("not read".into()), None, Probe::sealed()));
/// // no lease: nothing serves this checkout, and that needs no probe to know
/// assert_eq!(p.check("integration.server").unwrap().verdict, Verdict::Unavailable);
/// ```
pub fn observe(
    root: &Path,
    environment: &RepositoryEnvironment,
    policy: Result<&LoadedPolicy, String>,
    rules: Option<RulesTally>,
    probe: Probe,
) -> Observations {
    let local = environment.repository.local_path.as_str();
    let state = root.join(local).join("state");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let git = environment.vcs.tree().map(|t| GitObservation {
        branch: t.branch.clone(),
        head: t.head.clone(),
        clean: t.clean,
        changed: t.dirty_files() + t.untracked,
    });
    let head = git.as_ref().and_then(|g| g.head.clone());
    let branch = git
        .as_ref()
        .and_then(|g| g.branch.clone())
        .unwrap_or_else(|| "DETACHED".into());

    let episode = read_scalars(&state.join("session-current.yaml")).and_then(|f| {
        let id = f.get("session_id")?.clone();
        let worktree = f.get("worktree").cloned().unwrap_or_default();
        Some(EpisodeObservation {
            id,
            started_at: f.get("started_at").cloned().unwrap_or_default(),
            provider: f.get("provider").cloned().unwrap_or_default(),
            start_head: f.get("start_head").cloned().unwrap_or_default(),
            start_working_tree: f.get("start_working_tree").cloned().unwrap_or_default(),
            this_checkout: worktree.is_empty() || Path::new(&worktree) == root,
        })
    });
    let task = continuity::read_task(&state.join("current.yaml")).map(|t| TaskObservation {
        id: t.id,
        task: t.task,
        outcome: t.outcome,
        started_at: t.started_at,
    });

    let (policy_observation, thresholds) = match &policy {
        Ok(p) => (
            PolicyObservation::Parsed,
            Thresholds {
                fresh_minutes: p.policy.session.freshness.fresh_minutes,
                stale_minutes: p.policy.session.freshness.stale_minutes,
            },
        ),
        Err(reason) if reason.is_empty() => (PolicyObservation::NotRead, Thresholds::default()),
        Err(reason) => (
            PolicyObservation::Refused(reason.clone()),
            Thresholds::default(),
        ),
    };
    let handover = continuity::resolve_record(
        root,
        &state.join("handovers"),
        &branch,
        head.as_deref(),
        thresholds,
        now,
    )
    .0
    .map(|r| HandoverObservation {
        path: r.path,
        freshness: r.freshness,
        reason: r.freshness_reason,
        divergence: r.divergence.as_str().to_string(),
    });

    let rules = match rules {
        Some(t) => RulesObservation::Counted(t),
        None => match cached_rules(root, local) {
            Some(t) => RulesObservation::Cached(t),
            None => RulesObservation::Absent,
        },
    };

    let server = observe_server(root, local, probe.server);
    let peers = if !probe.peers {
        Err("not asked on entry: the board gathers every checkout's and costs a round trip".into())
    } else {
        match (&server.standing, &server.url) {
            (Some(ServerStanding::Ready | ServerStanding::Outdated), Some(url)) => ask_peers(url),
            (Some(ServerStanding::Absent), _) => {
                Err("no server, so no board: the board lives in the shared server".into())
            }
            _ => Err("the server was not answering, so the board was not asked".into()),
        }
    };

    Observations {
        repository: environment.repository.name.clone(),
        generated_at: crate::peers::rfc3339(std::time::SystemTime::now()),
        now,
        resolution: environment.resolution,
        git,
        episode,
        task,
        handover,
        continuity: crate::continuity::local::load(root)
            .ok()
            .filter(|s| {
                crate::continuity::local::local_path(root).is_file() || !s.offers.is_empty()
            })
            .map(|s| ContinuityObservation {
                offers: s.offers,
                last_sync: s.last_sync,
            }),
        policy: policy_observation,
        rules,
        adrs: environment.layer.kind("adr"),
        server,
        peers,
        ledger: observe_ledger(root, local, environment.vcs.tree(), probe.cache),
        coverage: observe_coverage(root),
        generation: observe_generation(root),
        projections: environment
            .providers
            .iter()
            .map(|p| (p.id.clone(), p.state))
            .collect(),
        deployment: observe_deployment(root),
        browser: observe_browser(root, std::env::var_os("HOME").map(std::path::PathBuf::from)),
    }
}

/// The browser bridges of the providers this checkout is configured for, from the share
/// this checkout resolves. A share that cannot be read declares nothing here; its own
/// diagnostics say why.
fn observe_browser(root: &Path, home: Option<std::path::PathBuf>) -> Vec<BrowserObservation> {
    crate::share::Share::locate(None, root)
        .and_then(|s| s.providers())
        .map(|d| browser_observations(root, &d, home.as_deref()))
        .unwrap_or_default()
}

/// One observation per provider that declares `offers.browser: bridge` with its host and
/// whose client configuration is in the checkout at `root`, with the host's manifest looked
/// for under `home`.
///
/// ```
/// use majordomus_cli::environment::preflight::browser_observations;
/// use majordomus_cli::share::Share;
/// let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
/// let declared = Share::locate(Some(&repo.join("share")), &repo).unwrap().providers().unwrap();
/// let empty = std::env::temp_dir().join(format!("mj-browser-doc-{}", std::process::id()));
/// // a checkout with no client configuration is configured for no provider
/// assert!(browser_observations(&empty, &declared, None).is_empty());
/// ```
pub fn browser_observations(
    root: &Path,
    declarations: &crate::share::ProviderDeclarations,
    home: Option<&Path>,
) -> Vec<BrowserObservation> {
    declarations
        .providers
        .iter()
        .filter(|p| p.offers.browser == crate::share::BrowserSource::Bridge)
        .filter(|p| {
            p.client_config
                .as_deref()
                .is_some_and(|c| root.join(c).is_file())
        })
        .filter_map(|p| {
            let host = p.offers.browser_host.clone()?;
            Some(BrowserObservation {
                manifest: home.and_then(|h| native_host_manifest(h, &host)),
                setup: p.offers.browser_setup.clone().unwrap_or_default(),
                provider: p.id.clone(),
                title: p.title.clone(),
                host,
            })
        })
        .collect()
}

/// The flat `key: value` lines of a small state record, with quotes removed. The records
/// this reads are written by the shell tool as scalars only.
fn read_scalars(path: &Path) -> Option<BTreeMap<String, String>> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut out = BTreeMap::new();
    for line in text.lines() {
        if line.starts_with(' ') || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let v = v.trim().trim_matches('"').trim_matches('\'');
            out.insert(k.trim().to_string(), v.to_string());
        }
    }
    Some(out)
}

fn observe_server(root: &Path, local: &str, probe: bool) -> ServerObservation {
    // A served request is its own evidence: this process holds the lease, so the surfaces it
    // is serving the request from are the checkout's, at this executable's version.
    //
    // Holding the lease proves *which* process serves; it does not prove the code. A binary
    // rebuilt under a running server leaves it holding the lease with code no longer on disk,
    // so the standing is still `standing_of`'s — the one decision every other reader uses —
    // over this process's own document, with the answer already known to be yes.
    if let Some(doc) = lease::held().filter(|d| d.root.as_path() == root) {
        let (standing, reason) = standing_of(
            &LeaseFile::Document(doc.clone()),
            Duration::ZERO,
            |_| true,
            crate::VERSION,
        );
        return ServerObservation {
            standing: Some(standing),
            reason,
            url: doc.url.clone(),
            pid: Some(doc.pid),
            version: doc.version.clone(),
            surfaces: served_surfaces(),
            this_process: true,
        };
    }
    let path = lease::lease_file(root, local);
    let file = LeaseFile::read(&path);
    let doc = file.document().cloned();
    let mut observation = ServerObservation {
        url: doc.as_ref().and_then(|d| d.url.clone()),
        pid: doc.as_ref().map(|d| d.pid),
        version: doc.as_ref().and_then(|d| d.version.clone()),
        ..Default::default()
    };
    if matches!(file, LeaseFile::Absent) {
        observation.standing = Some(ServerStanding::Absent);
        return observation;
    }
    if !probe {
        return observation;
    }
    let reply = doc.as_ref().and_then(|d| d.url.as_deref()).and_then(|url| {
        let token = doc.as_ref().map(|d| d.token.as_str());
        lease::probe_reply(url, root, token, ANSWER_BUDGET)
    });
    let (standing, reason) = standing_of(
        &file,
        lease::file_age(&path),
        |_| reply.is_some(),
        crate::VERSION,
    );
    observation.standing = Some(standing);
    observation.reason = reason;
    if let Some(body) = reply {
        observation.surfaces = body["surfaces"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|s| {
                        Some((
                            s["id"].as_str()?.to_string(),
                            s["path"].as_str().unwrap_or_default().to_string(),
                            s["ready"].as_bool().unwrap_or(false),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
    }
    observation
}

/// The surfaces this process serves, from the constants that decide their routes. Only a
/// process holding the lease asks, and every one of them is mounted by the router it runs.
fn served_surfaces() -> Vec<(String, String, bool)> {
    [
        ("mcp", crate::http::mcp::PATH),
        (
            "api",
            crate::capability::HttpExposure::PREFIX.trim_end_matches('/'),
        ),
        ("cockpit", crate::cockpit::PREFIX),
    ]
    .into_iter()
    .map(|(id, path)| (id.to_string(), path.to_string(), true))
    .collect()
}

fn ask_peers(url: &str) -> Result<PeersObservation, String> {
    // `checkouts=this`: this checkout's board only, which is the board a served preflight
    // reads from its own process. The default gathers every worktree's board over HTTP, which
    // would make the command line and the Cockpit count different peers for one state.
    let reply = crate::mcp::bridge::request(
        url,
        "GET",
        "/api/v1/peers?checkouts=this",
        &[],
        None,
        BOARD_BUDGET,
    )
    .map_err(|e| {
        format!(
            "the board did not answer within {} ms: {e}",
            BOARD_BUDGET.as_millis()
        )
    })?;
    if reply.status != 200 {
        return Err(format!("the board answered {}", reply.status));
    }
    let mut v: Value = serde_json::from_str(&reply.body).map_err(|e| e.to_string())?;
    let peers: Vec<crate::peers::Peer> =
        serde_json::from_value(v["peers"].take()).map_err(|e| e.to_string())?;
    Ok(PeersObservation::of(&peers))
}

impl PeersObservation {
    /// The tally of a board's peers: the same count whether the board was asked over the
    /// loopback address or read in the process that holds it.
    ///
    /// ```
    /// use majordomus_cli::environment::preflight::PeersObservation;
    /// use majordomus_cli::peers::{PeerBoard, Transport};
    /// let board = PeerBoard::new();
    /// let a = board.attach(Transport::Http);
    /// board.announce(&a, "writing docs", vec!["docs".into()]);
    /// board.attach(Transport::Stdio);
    /// let t = PeersObservation::of(&board.list());
    /// assert_eq!((t.attached, t.announced, t.detached), (2, 1, 0));
    /// ```
    pub fn of(peers: &[crate::peers::Peer]) -> Self {
        PeersObservation {
            attached: peers.iter().filter(|p| p.attached).count(),
            detached: peers.iter().filter(|p| !p.attached).count(),
            announced: peers
                .iter()
                .filter(|p| p.attached && !p.claims.is_empty())
                .count(),
        }
    }
}

fn observe_ledger(
    root: &Path,
    local: &str,
    tree: Option<&super::GitWorkingTree>,
    use_cache: bool,
) -> LedgerObservation {
    if !Ledger::present(root) {
        return LedgerObservation::Absent;
    }
    let ledger = match Ledger::load(root) {
        Ok(l) => l,
        Err(e) => return LedgerObservation::Unreadable(e.to_string()),
    };
    // What `evidence show` calls proven, decided by the one freshness function it judges
    // with (I1965): HEAD contains the recorded commit, and the tree in front of you is byte
    // for byte the tree the run measured, the ledger's own row excluded — recording dirties
    // the tree and committing the record moves HEAD, so without that exclusion no run could
    // ever be current. One comparison per distinct recorded commit (a containment test and a
    // diff), which is most of what entry would otherwise cost, so the answer — contained and
    // unchanged, or not — is cached under everything it depends on: HEAD, every path git
    // reports changed, the ledger file, and the meaning of the answer itself, so an answer
    // cached before containment was asked misses.
    // Every changed path is stat'ed, not only named: an edit to a path already changed keeps
    // the set of names and moves the file's size or modification time.
    let fingerprint = tree.map(|t| {
        let mut paths = t.changed_paths.clone();
        paths.push(crate::evidence::ledger::LEDGER_PATH.to_string());
        super::cache::fingerprint_of(
            root,
            &paths,
            &[t.head.as_deref().unwrap_or(""), "contained-and-unchanged"],
        )
    });
    let cache = use_cache.then(|| Cache::load(root, local));
    let cached = match (&cache, &fingerprint) {
        (Some(c), Some(f)) => c
            .tiers
            .ledger_trees
            .as_ref()
            .and_then(|e| e.fresh(f, None))
            .cloned(),
        _ => None,
    };
    let unchanged: BTreeMap<String, bool> = match cached {
        Some(answers) => answers,
        None => {
            let mut answers: BTreeMap<String, bool> = BTreeMap::new();
            for e in &ledger.executions {
                answers.entry(e.commit.clone()).or_insert_with(|| {
                    let c = crate::evidence::compare(
                        root,
                        &e.commit,
                        &crate::evidence::Presented::WorkingTree,
                    );
                    c.containment == crate::git::Containment::Contains
                        && c.changed.is_some_and(|changed| {
                            changed
                                .iter()
                                .all(|p| p == crate::evidence::ledger::LEDGER_PATH)
                        })
                });
            }
            if let (true, Some(f)) = (use_cache, fingerprint) {
                // Loaded again just before the write, with only this tier changed: the reading
                // above is minutes older than this under load, and writing it back whole would
                // put back a rule tally a `--full` run replaced meanwhile.
                let mut c = Cache::load(root, local);
                c.tiers.ledger_trees = Some(Cache::entry(f, answers.clone()));
                if let Err(e) = c.store(root, local) {
                    tracing::debug!(error = %e, "the ledger comparison could not be cached");
                }
            }
            answers
        }
    };
    // Each test's latest run, judged by the truth table `evidence show` uses: a skip is not
    // run, a failure is failing whatever commit it ran on, and only a proven pass is current.
    let (mut current, mut current_failing, mut not_run) = (0, 0, 0);
    for e in &ledger.executions {
        let contained_and_unchanged = unchanged.get(e.commit.as_str()) == Some(&true);
        let comparison = crate::evidence::Comparison {
            containment: if contained_and_unchanged {
                crate::git::Containment::Contains
            } else {
                crate::git::Containment::DoesNotContain
            },
            changed: Some(Default::default()),
        };
        // the test's own source is the input this route declares
        let source = e.source.clone();
        let moved = e.outcome.proves() && e.digest_matches(root) == Some(false);
        let judgement = crate::evidence::freshness(
            crate::evidence::Recorded::Ran(e),
            Some(std::slice::from_ref(&source)),
            &source,
            moved,
            Some(&comparison),
            crate::evidence::TreeState::Clean,
        );
        match judgement.state {
            crate::evidence::ProofState::Proven => current += 1,
            crate::evidence::ProofState::Failing => current_failing += 1,
            crate::evidence::ProofState::NotRun => not_run += 1,
            _ => {}
        }
    }
    let newest = ledger.executions.iter().max_by(|a, b| a.at.cmp(&b.at));
    LedgerObservation::Read {
        total: ledger.executions.len(),
        current,
        current_failing,
        not_run,
        newest_commit: newest.map(|e| e.commit.clone()).unwrap_or_default(),
        newest_at: newest.map(|e| e.at.clone()).unwrap_or_default(),
    }
}

/// The coverage record `scripts/rust-coverage` left, read as it is: one small file, no git.
///
/// ```
/// use majordomus_cli::environment::preflight::{observe_coverage, CoverageObservation, COVERAGE_RECORD};
/// let dir = tempfile::tempdir().unwrap();
/// // nothing measured yet is absent, not an error
/// assert_eq!(observe_coverage(dir.path()), CoverageObservation::Absent);
/// let path = dir.path().join(COVERAGE_RECORD);
/// std::fs::create_dir_all(path.parent().unwrap()).unwrap();
/// std::fs::write(&path, r#"{"schema": 9}"#).unwrap();
/// assert!(matches!(observe_coverage(dir.path()), CoverageObservation::Unreadable(_)));
/// ```
pub fn observe_coverage(root: &Path) -> CoverageObservation {
    let text = match std::fs::read_to_string(root.join(COVERAGE_RECORD)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return CoverageObservation::Absent,
        Err(e) => return CoverageObservation::Unreadable(e.to_string()),
    };
    match serde_json::from_str::<CoverageRecord>(&text) {
        Ok(r) if r.schema == 1 => CoverageObservation::Read(r),
        Ok(r) => CoverageObservation::Unreadable(format!("schema {}, this reads 1", r.schema)),
        Err(e) => CoverageObservation::Unreadable(e.to_string()),
    }
}

/// The generation record `scripts/pages current` left, and HEAD's tree to judge it against.
/// Git is asked only when there is a record to judge.
///
/// ```
/// use majordomus_cli::environment::preflight::{observe_generation, GenerationObservation, GENERATION_RECORD};
/// let dir = tempfile::tempdir().unwrap();
/// assert_eq!(observe_generation(dir.path()), GenerationObservation::Absent);
/// let path = dir.path().join(GENERATION_RECORD);
/// std::fs::create_dir_all(path.parent().unwrap()).unwrap();
/// std::fs::write(&path, r#"{"schema": 9, "at": "t", "outcome": "pass"}"#).unwrap();
/// assert!(matches!(observe_generation(dir.path()), GenerationObservation::Unreadable(_)));
/// ```
pub fn observe_generation(root: &Path) -> GenerationObservation {
    let text = match std::fs::read_to_string(root.join(GENERATION_RECORD)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return GenerationObservation::Absent,
        Err(e) => return GenerationObservation::Unreadable(e.to_string()),
    };
    let record = match serde_json::from_str::<GenerationRecord>(&text) {
        Ok(r) if r.schema == 1 => r,
        Ok(r) => {
            return GenerationObservation::Unreadable(format!("schema {}, this reads 1", r.schema))
        }
        Err(e) => return GenerationObservation::Unreadable(e.to_string()),
    };
    let head_tree = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--verify", "--quiet", "HEAD^{tree}"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|t| !t.is_empty());
    GenerationObservation::Read { record, head_tree }
}

fn observe_deployment(root: &Path) -> DeploymentObservation {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["log", "-1", "--format=%H%n%cI%n%B", PAGES_REF, "--"])
        .output();
    let Ok(out) = out else {
        return DeploymentObservation::NoRef;
    };
    if !out.status.success() {
        return DeploymentObservation::NoRef;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines();
    let commit = lines.next().unwrap_or_default().to_string();
    let at = lines.next().unwrap_or_default().to_string();
    let source = lines
        .filter_map(|l| l.trim().strip_prefix("source:"))
        .map(|s| s.trim().to_string())
        .find(|s| s.len() >= 7 && s.chars().all(|c| c.is_ascii_hexdigit()));
    DeploymentObservation::Published { commit, at, source }
}

/// The rule tally a full resolution left for the entry path, when there is one.
///
/// ```
/// use majordomus_cli::environment::preflight::cached_rules;
/// let dir = tempfile::tempdir().unwrap();
/// assert!(cached_rules(dir.path(), ".ai/local").is_none(), "a miss is not an error");
/// ```
pub fn cached_rules(root: &Path, local: &str) -> Option<RulesTally> {
    Cache::load(root, local)
        .tiers
        .rules
        .map(|entry| entry.value)
}

/// Leave a rule tally for the entry path. Never fatal: a checkout that cannot be written
/// still gets a preflight, just one that says the rules were not counted.
///
/// ```
/// use majordomus_cli::environment::preflight::{cached_rules, store_rules, RulesTally};
/// let dir = tempfile::tempdir().unwrap();
/// store_rules(dir.path(), ".ai/local", &RulesTally { rules: 3, ..Default::default() });
/// assert_eq!(cached_rules(dir.path(), ".ai/local").unwrap().rules, 3);
/// ```
pub fn store_rules(root: &Path, local: &str, tally: &RulesTally) {
    let mut cache = Cache::load(root, local);
    cache.tiers.rules = Some(Entry {
        fingerprint: RULES_TIER.into(),
        written_at: super::cache::now_seconds(),
        value: tally.clone(),
    });
    if let Err(e) = cache.store(root, local) {
        tracing::debug!(error = %e, "the rule tally could not be cached");
    }
}

// ---------------------------------------------------------------- rendering

/// The mark a terminal draws beside a verdict. A success mark only for a verdict that
/// proves something, which is the one guarantee a person reading a banner needs.
///
/// ```
/// use majordomus_cli::environment::preflight::{mark, Verdict};
/// assert_eq!(mark(Verdict::Verified, true), "✓");
/// assert_eq!(mark(Verdict::Stale, true), "◐");
/// assert_eq!(mark(Verdict::Failed, false), "x");
/// ```
pub fn mark(verdict: Verdict, unicode: bool) -> &'static str {
    match (verdict, unicode) {
        (v, true) if v.proves() => "✓",
        (v, false) if v.proves() => "ok",
        (Verdict::Stale | Verdict::Degraded, true) => "◐",
        (Verdict::Stale | Verdict::Degraded, false) => "~",
        (Verdict::Failed, true) => "✗",
        (Verdict::Failed, false) => "x",
        (Verdict::Unavailable, true) => "○",
        (Verdict::Unavailable, false) => "o",
        (Verdict::NotApplicable, _) => "-",
        (_, _) => "?",
    }
}

/// The short form an entry prints: who and where, one line of the claims that matter most,
/// and the most urgent thing to look at.
///
/// ```
/// use majordomus_cli::environment::preflight::{compact, derive, Observations};
/// let text = compact(&derive(&Observations::empty("demo", 0)), true);
/// assert!(text.starts_with("◆ demo"));
/// assert!(text.contains("server ?"), "{text}");
/// assert!(!text.contains('✓'), "nothing observed, nothing marked proven: {text}");
/// ```
pub fn compact(p: &Preflight, unicode: bool) -> String {
    let bullet = if unicode { "·" } else { "-" };
    let episode = compact_episode(p);
    let mut out = format!(
        "{} {} {bullet} {} {bullet} {episode}\n ",
        if unicode { "◆" } else { ">" },
        p.repository,
        p.branch.as_deref().unwrap_or("detached"),
    );
    out.push_str(&compact_checks(p, unicode));
    out
}

/// Entry already drew the repository and branch. Keep its episode and checks without a
/// second repository heading; the standalone compact preflight retains its own heading.
pub(crate) fn entry_details(p: &Preflight, unicode: bool) -> String {
    format!("  {}\n {}", compact_episode(p), compact_checks(p, unicode))
}

fn compact_episode(p: &Preflight) -> String {
    p.check("session.episode")
        .filter(|c| c.verdict.proves())
        .and_then(|c| c.evidence.first())
        .and_then(|e| e.observed.strip_prefix("session_id "))
        .map(|id| format!("episode {id}"))
        .unwrap_or_else(|| "no episode".into())
}

fn compact_checks(p: &Preflight, unicode: bool) -> String {
    let bullet = if unicode { "·" } else { "-" };
    let mut out = String::new();
    let shown = [
        ("governance.rules", "rules"),
        ("session.context", "context"),
        ("integration.server", "server"),
        ("integration.mcp", "mcp"),
        ("integration.cockpit", "cockpit"),
        ("verification.tests", "tests"),
        ("verification.enforcement", "enforced"),
        ("verification.deployment", "deploy"),
    ];
    let parts: Vec<String> = shown
        .iter()
        .filter_map(|(id, label)| {
            p.check(id)
                .map(|c| format!("{label} {}", mark(c.verdict, unicode)))
        })
        .collect();
    let _ = write!(out, " {}", parts.join(&format!(" {bullet} ")));
    if let Some(first) = p.attention.first().and_then(|id| p.check(id)) {
        let _ = write!(
            out,
            "\n  {} {} {}: {}",
            mark(first.verdict, unicode),
            first.title,
            first.verdict.as_str(),
            first.summary
        );
        if p.attention.len() > 1 {
            let _ = write!(
                out,
                " (+{} more: majordomus env preflight)",
                p.attention.len() - 1
            );
        }
    }
    if let Some(c) = p
        .check("session.continuity")
        .filter(|c| c.verdict == Verdict::Active)
    {
        let _ = write!(
            out,
            "\n  {} {}: majordomus-cli continuity plan",
            if unicode { "↻" } else { "*" },
            c.summary
        );
    }
    out.push('\n');
    out
}

/// The whole preflight, a section per heading and a line per claim, with its evidence.
///
/// ```
/// use majordomus_cli::environment::preflight::{full, derive, Observations};
/// let text = full(&derive(&Observations::empty("demo", 0)), true);
/// assert!(text.starts_with("MAJORDOMUS PREFLIGHT"));
/// assert!(text.contains("Verification"));
/// ```
pub fn full(p: &Preflight, unicode: bool) -> String {
    let mut out = format!(
        "MAJORDOMUS PREFLIGHT  {} {} {}\n",
        p.repository,
        p.branch.as_deref().unwrap_or("detached"),
        p.head.as_deref().map(short).unwrap_or("")
    );
    for section in &p.sections {
        let _ = write!(out, "\n{}\n", section.title);
        for c in &section.checks {
            let _ = writeln!(
                out,
                "  {:<13} {} {:<14} {}",
                c.title,
                mark(c.verdict, unicode),
                c.verdict.as_str(),
                c.summary
            );
            for e in &c.evidence {
                let _ = writeln!(
                    out,
                    "  {:<13}   {:<14} {}: {}",
                    "", "", e.source, e.observed
                );
            }
            if let Some(next) = &c.next {
                if c.verdict.urgency().is_some() {
                    let _ = writeln!(out, "  {:<13}   {:<14} next: {next}", "", "");
                }
            }
        }
    }
    if p.attention.is_empty() {
        out.push_str("\nNothing needs a look.\n");
    } else {
        let _ = writeln!(out, "\nNeeds a look: {}", p.attention.join(", "));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head() -> String {
        "c".repeat(40)
    }

    fn at_head() -> Observations {
        let mut o = Observations::empty("demo", 0);
        o.git = Some(GitObservation {
            branch: Some("master".into()),
            head: Some(head()),
            clean: true,
            changed: 0,
        });
        o
    }

    /// Entry draws the repository and the branch itself, so what it adds is the episode and
    /// the checks — the same two the standalone compact form carries under its own heading.
    #[test]
    fn the_entry_details_are_the_compact_form_without_its_heading() {
        let p = derive(&at_head());
        let full = compact(&p, true);
        assert!(full.starts_with("◆ demo · master · no episode"), "{full}");
        assert!(full.ends_with(&compact_checks(&p, true)), "{full}");
        let details = entry_details(&p, false);
        assert!(details.starts_with("  no episode\n "), "{details}");
        assert!(!details.contains("demo"), "a second heading: {details}");
        assert!(details.ends_with(&compact_checks(&p, false)), "{details}");
        assert_eq!(compact_episode(&p), "no episode");

        // an episode this checkout opened is named by its id, in both forms
        let mut o = at_head();
        o.episode = Some(EpisodeObservation {
            id: "s-20261004-ab12".into(),
            this_checkout: true,
            ..Default::default()
        });
        let p = derive(&o);
        assert_eq!(compact_episode(&p), "episode s-20261004-ab12");
        assert!(compact(&p, false).contains("- episode s-20261004-ab12"));
        assert!(entry_details(&p, true).starts_with("  episode s-20261004-ab12\n"));

        // one another checkout opened proves nothing here, so it is not named
        o.episode = Some(EpisodeObservation {
            id: "s-elsewhere".into(),
            this_checkout: false,
            ..Default::default()
        });
        assert_eq!(compact_episode(&derive(&o)), "no episode");
    }

    fn offer(
        device: &str,
        branch: Option<&str>,
        issue: Option<&str>,
    ) -> crate::continuity::local::Offer {
        crate::continuity::local::Offer {
            record: "a".repeat(32),
            device: device.into(),
            branch: branch.map(str::to_string),
            published_at: "2026-10-03T12:00:00Z".into(),
            task: None,
            issue: issue.map(str::to_string),
        }
    }

    fn sync_note(outcome: &str) -> crate::continuity::local::SyncNote {
        crate::continuity::local::SyncNote {
            remote: "origin".into(),
            at: "2026-10-03T12:00:00Z".into(),
            outcome: outcome.into(),
            detail: None,
        }
    }

    fn continuity_of(c: Option<ContinuityObservation>) -> Check {
        let mut o = at_head();
        o.continuity = c;
        derive(&o).check("session.continuity").unwrap().clone()
    }

    /// Every state `continuity.json` can be in reads as its own verdict, and only a handover
    /// waiting from another device asks for attention on the entry line.
    #[test]
    fn the_continuity_check_reads_every_state_of_the_local_file() {
        let c = continuity_of(None);
        assert_eq!(c.verdict, Verdict::NotApplicable);

        let one = continuity_of(Some(ContinuityObservation {
            offers: vec![offer("macbook-pro", Some("feature/x"), Some("#1842"))],
            last_sync: None,
        }));
        assert_eq!(one.verdict, Verdict::Active);
        assert!(one.summary.contains("macbook-pro"), "{}", one.summary);
        assert!(one.summary.contains("feature/x, #1842"), "{}", one.summary);
        assert!(!one.summary.contains("more"), "{}", one.summary);
        assert_eq!(
            one.evidence[0].observed,
            "record aaaaaaaaaaaa published 2026-10-03T12:00:00Z"
        );

        let two = continuity_of(Some(ContinuityObservation {
            offers: vec![
                offer("macbook-pro", None, None),
                offer("mac-mini", None, None),
            ],
            last_sync: Some(sync_note("ok")),
        }));
        assert_eq!(two.verdict, Verdict::Active);
        assert!(two.summary.ends_with("() (+1 more)"), "{}", two.summary);

        let partial = continuity_of(Some(ContinuityObservation {
            offers: Vec::new(),
            last_sync: Some(sync_note("unreachable")),
        }));
        assert_eq!(partial.verdict, Verdict::Degraded);
        assert!(
            partial.summary.contains("origin was unreachable"),
            "{}",
            partial.summary
        );

        let fresh = continuity_of(Some(ContinuityObservation {
            offers: Vec::new(),
            last_sync: Some(sync_note("ok")),
        }));
        assert_eq!(fresh.verdict, Verdict::Fresh);
        assert!(
            fresh.summary.contains("2026-10-03T12:00:00Z"),
            "{}",
            fresh.summary
        );

        let never = continuity_of(Some(ContinuityObservation {
            offers: Vec::new(),
            last_sync: None,
        }));
        assert_eq!(never.verdict, Verdict::Unknown);

        // the entry line points at the plan only when something waits
        let mut o = at_head();
        o.continuity = Some(ContinuityObservation {
            offers: vec![offer("macbook-pro", Some("feature/x"), None)],
            last_sync: None,
        });
        let p = derive(&o);
        let line = compact_checks(&p, true);
        assert!(
            line.contains("↻ resumable handover from macbook-pro"),
            "{line}"
        );
        assert!(
            compact_checks(&p, false).contains("\n  * resumable handover"),
            "{line}"
        );
        o.continuity = None;
        assert!(!compact_checks(&derive(&o), true).contains("continuity plan"));
    }

    /// `observe` reads `continuity.json` when it exists and only then: a checkout the
    /// continuity commands never ran in has no continuity observation at all.
    #[test]
    fn observe_reads_the_continuity_file_only_where_one_was_written() {
        use crate::environment::{resolve, EnvironmentQuery, Inputs};
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let repository = crate::Repository::open(repo.root()).unwrap();
        let env = resolve(
            &Inputs {
                repository: &repository,
                share: None,
                index: None,
                registry: None,
                policy: None,
            },
            &EnvironmentQuery::fast().sealed(),
        );
        let observed = |root: &Path| {
            observe(root, &env, Err("not read".into()), None, Probe::sealed()).continuity
        };
        assert_eq!(observed(repo.root()), None);

        let state = crate::continuity::local::LocalState {
            offers: vec![offer("macbook-pro", Some("feature/x"), None)],
            last_sync: Some(sync_note("ok")),
            ..Default::default()
        };
        crate::continuity::local::save(repo.root(), &state).unwrap();
        let seen = observed(repo.root()).expect("the file is read");
        assert_eq!(seen.offers, state.offers);
        assert_eq!(seen.last_sync, state.last_sync);
    }

    #[test]
    fn every_check_that_proves_something_names_its_evidence() {
        let mut o = at_head();
        o.policy = PolicyObservation::Parsed;
        o.adrs = Some(3);
        o.rules = RulesObservation::Counted(RulesTally {
            head: Some(head()),
            working_tree: "clean".into(),
            rules: 2,
            proven: 2,
            verdict: Some(RulesVerdict::Proven),
            ..Default::default()
        });
        for c in derive(&o).sections.iter().flat_map(|s| &s.checks) {
            if c.verdict.proves() {
                assert!(!c.evidence.is_empty(), "{} proves with no evidence", c.id);
            }
        }
    }

    #[test]
    fn attention_is_ordered_by_urgency() {
        let mut o = at_head();
        o.policy = PolicyObservation::Refused("bad".into());
        let p = derive(&o);
        assert_eq!(
            p.attention.first().map(String::as_str),
            Some("governance.policy")
        );
    }

    #[test]
    fn a_handover_judged_stale_is_stale_whatever_its_divergence() {
        let mut o = at_head();
        o.handover = Some(HandoverObservation {
            path: "h.md".into(),
            freshness: Freshness::Stale,
            reason: "10d old".into(),
            divergence: "advanced".into(),
        });
        assert_eq!(
            derive(&o).check("session.handover").unwrap().verdict,
            Verdict::Stale
        );
    }

    /// A server still binding, or one still being built, is not yet known either way: the
    /// server and its surfaces are not judged until it publishes an address (I3179).
    #[test]
    fn a_server_binding_or_being_built_is_unknown_until_it_publishes() {
        for standing in [ServerStanding::Starting, ServerStanding::Building] {
            let mut o = at_head();
            o.server = ServerObservation {
                standing: Some(standing),
                ..Default::default()
            };
            let p = derive(&o);
            let server = p.check("integration.server").unwrap();
            assert_eq!(server.verdict, Verdict::Unknown, "{standing:?}");
            assert_eq!(
                server.summary, "a server is binding and has not published an address yet",
                "{standing:?}"
            );
            assert_eq!(server.next.as_deref(), Some("majordomus serve status"));
        }
    }

    /// A server that answers, in any of the runtime's answering states, and does not list a
    /// surface has failed that surface, whatever it lists besides (I3179).
    #[test]
    fn an_answering_server_that_does_not_list_a_surface_fails_it() {
        for standing in [
            ServerStanding::Operational,
            ServerStanding::MeshAttaching,
            ServerStanding::Degraded,
            ServerStanding::Stopping,
        ] {
            let mut o = at_head();
            o.server = ServerObservation {
                standing: Some(standing),
                url: Some("http://127.0.0.1:8742".into()),
                surfaces: vec![("mcp".into(), "/mcp".into(), true)],
                ..Default::default()
            };
            let p = derive(&o);
            assert_eq!(
                p.check("integration.mcp").unwrap().verdict,
                Verdict::Verified,
                "{standing:?}"
            );
            let cockpit = p.check("integration.cockpit").unwrap();
            assert_eq!(cockpit.verdict, Verdict::Failed, "{standing:?}");
            assert_eq!(
                cockpit.summary,
                "the server answers and does not list cockpit"
            );
        }
    }

    #[test]
    fn the_scalar_reader_takes_top_level_keys_only() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("s.yaml");
        std::fs::write(
            &f,
            "session_id: s-1\n# c\nnested:\n  inner: x\nowner: \"k\"\n",
        )
        .unwrap();
        let m = read_scalars(&f).unwrap();
        assert_eq!(m["session_id"], "s-1");
        assert_eq!(m["owner"], "k");
        assert!(!m.contains_key("inner"));
    }
}
