//! The stall model: which kinds of work wait, what says each is done, how long each may
//! wait in each state, and what the watchdog may do about one that waits too long.
//!
//! One rule per system, never one lease for everything (reasoning record
//! consultation-20261204T122744844Z-aba895): a queued CI run, a running one, a carrier in a
//! named state, a mesh claim and the release currency each have their own done signal and
//! their own deadline. Progress proves liveness, a heartbeat does not: a carrier that beats
//! every minute in the same state for a day is overdue, because its *state* has not moved.
//!
//! The deadlines are generous on purpose. A deadline here starts an escalation to a person
//! and, for a step that is safe to repeat, one retry; it never kills anything. A limit short
//! enough to fire on slow but healthy work (a two-hour shard on a slow runner) would turn
//! slowness into noise, so each one sits well above the longest healthy wait observed.
//!
//! [`classify`] is pure: it reads an [`Observed`] snapshot and a clock and answers
//! [`Finding`]s. Gathering the snapshot is [`super::sources`]; acting on a finding is
//! [`super::act`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A minute, in seconds.
const MINUTE: u64 = 60;
/// An hour, in seconds.
const HOUR: u64 = 60 * MINUTE;

/// The kind of waiting work a finding is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "WatchdogStallKind")]
pub enum StallKind {
    /// A workflow run on the trunk, queued or running; done when GitHub says `completed`.
    TrunkRun,
    /// A release or landing carrier in a named state; done when it records its end.
    Carrier,
    /// An exclusive mesh claim; done when it is released. Its holder's progress is the
    /// session's beat, judged by the mesh itself (I3990).
    Claim,
    /// Landed work past the last release; done when a release is tagged.
    Release,
}

impl StallKind {
    /// The kind as one word.
    pub fn as_str(self) -> &'static str {
        match self {
            StallKind::TrunkRun => "trunk_run",
            StallKind::Carrier => "carrier",
            StallKind::Claim => "claim",
            StallKind::Release => "release",
        }
    }
}

/// Where one piece of waiting work stands.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "WatchdogStanding")]
pub enum Standing {
    /// Moving, or waiting within its deadline.
    Waiting,
    /// Finished and failed: a retry or a person decides what comes next.
    Failed,
    /// Its holder is gone and it never recorded its end.
    Orphaned,
    /// Past its deadline in the state it is in.
    Overdue,
}

impl Standing {
    /// The standing as one word.
    pub fn as_str(self) -> &'static str {
        match self {
            Standing::Waiting => "waiting",
            Standing::Failed => "failed",
            Standing::Orphaned => "orphaned",
            Standing::Overdue => "overdue",
        }
    }
}

/// What the watchdog does about a finding. The only automatic recovery is a rerun of the
/// failed jobs of a trunk run that has never been retried and publishes nothing; everything
/// else is escalated to a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "do")]
#[schemars(rename = "WatchdogAction")]
pub enum Action {
    /// Nothing: the work is within its deadline.
    Nothing,
    /// Rerun the failed jobs of this run, once.
    RerunFailed {
        /// The run's id.
        run: u64,
    },
    /// Tell the owner, off the host the work runs on.
    Escalate,
}

/// The deadline one state of one kind is held to, and why it is that long.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WatchdogDeadline")]
pub struct Deadline {
    /// The kind it applies to.
    pub kind: StallKind,
    /// The state, as the source names it (`queued`, `in_progress`, a carrier's state, ...).
    pub state: String,
    /// How long the work may stay in that state, in seconds.
    pub seconds: u64,
    /// What says the work is done.
    pub done_when: String,
    /// Why the deadline is that long.
    pub why: String,
}

/// The family of a workflow, which decides its deadlines and whether a rerun is safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    /// Publishes a release: a rerun could publish twice.
    Release,
    /// Publishes the site: a rerun could publish an older tree over a newer one.
    Deploy,
    /// Checks something and publishes nothing.
    Check,
}

/// The family of a workflow by its name, as `monitor` names its signals.
pub(crate) fn family(workflow: &str) -> Family {
    let lower = workflow.to_lowercase();
    if lower.contains("release") {
        Family::Release
    } else if lower.contains("pages") || lower.contains("deploy") {
        Family::Deploy
    } else {
        Family::Check
    }
}

/// How long a trunk run of `workflow` may stay `status` before it is overdue; `None` for a
/// status that is not a wait (`completed`).
///
/// The queued deadline is two hours for every family: on 2026-12-03 master's validate run
/// waited about twenty hours in the queue, and the longest healthy queue wait seen is well
/// under an hour. A running check gets four hours, twice the slowest healthy shard (a 2 h
/// `suite-shard (3)` on 2026-12-03); a release six, its own stage budget; a deploy two.
pub(crate) fn run_deadline(workflow: &str, status: &str) -> Option<u64> {
    let queued = matches!(status, "queued" | "requested" | "waiting" | "pending");
    let running = status == "in_progress";
    match (family(workflow), queued, running) {
        (_, true, _) => Some(2 * HOUR),
        (Family::Release, _, true) => Some(6 * HOUR),
        (Family::Deploy, _, true) => Some(2 * HOUR),
        (Family::Check, _, true) => Some(4 * HOUR),
        _ => None,
    }
}

/// A carrier state's deadline when the carrier declared none: three hours, the longest a
/// carrier step on 2026-12-03 was expected to wait for master's CI before the run itself
/// would be overdue.
pub(crate) const CARRIER_DEFAULT: u64 = 3 * HOUR;

/// How long landed work may wait for a release: the release currency's own bound.
pub(crate) fn release_deadline() -> u64 {
    crate::release::currency::OVERDUE_AFTER.as_secs()
}

/// Every deadline the model declares, as data: what `watchdog status` prints beside its
/// findings and what the documentation's table is held to.
pub fn deadlines() -> Vec<Deadline> {
    let run = |state: &str, workflow: &str, why: &str| Deadline {
        kind: StallKind::TrunkRun,
        state: format!("{state} ({workflow})"),
        seconds: run_deadline(workflow, state).unwrap_or_default(),
        done_when: "GitHub reports the run completed".into(),
        why: why.into(),
    };
    vec![
        run("queued", "any", "a healthy queue wait is under an hour; master's validate run waited about 20 h on 2026-12-03"),
        run("in_progress", "validate", "twice the slowest healthy shard (2 h on a slow runner)"),
        run("in_progress", "release", "the release workflow's own stage budget"),
        run("in_progress", "pages", "a deploy that runs two hours is stuck, not slow"),
        Deadline {
            kind: StallKind::Carrier,
            state: "any state it declares no deadline for".into(),
            seconds: CARRIER_DEFAULT,
            done_when: "the carrier records its end (`watchdog carrier --done`)".into(),
            why: "the v1.5.0 carrier sat 18 h in `waiting for master ci` on 2026-12-03 with stage timeouts of 4-12 h; a carrier state is held to the deadline it declares, else this one".into(),
        },
        Deadline {
            kind: StallKind::Claim,
            state: "suspended".into(),
            seconds: 0,
            done_when: "the claim is released".into(),
            why: "the mesh suspends an exclusive claim whose session made no progress within its ttl (I3990); the watchdog adds no second clock".into(),
        },
        Deadline {
            kind: StallKind::Release,
            state: "landed, unreleased".into(),
            seconds: release_deadline(),
            done_when: "a release is tagged past the landed work".into(),
            why: "the release currency's OVERDUE bound, shown until now only when somebody ran brief".into(),
        },
    ]
}

/// One workflow run on the trunk, as GitHub's REST API reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WatchdogRun")]
pub struct RunObservation {
    /// The run's id.
    pub id: u64,
    /// The workflow's name.
    pub workflow: String,
    /// `queued`, `in_progress`, `completed`, ...
    pub status: String,
    /// The conclusion of a completed run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conclusion: Option<String>,
    /// When it was created, Unix seconds.
    pub created: u64,
    /// When it started running, Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<u64>,
    /// When GitHub last changed it, Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<u64>,
    /// Which attempt this is; 1 for a run never retried.
    #[serde(default = "first")]
    pub attempt: u64,
    /// The commit it judges.
    #[serde(default)]
    pub head_sha: String,
    /// Its page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

fn first() -> u64 {
    1
}

/// A carrier's record: the state it is in, since when, how long it may stay, and the
/// process that carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WatchdogCarrier")]
pub struct CarrierRecord {
    /// The carrier's name: `release-v1.5.0`, `landing-3430`.
    pub name: String,
    /// The state it is in, one line: `waiting for master ci`.
    pub state: String,
    /// When it entered that state, Unix seconds: its last progress.
    pub entered: u64,
    /// How long it may stay in it, in seconds.
    pub deadline: u64,
    /// The process that carries it, on the machine that wrote the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// The machine that wrote the record.
    #[serde(default)]
    pub host: String,
    /// Whether it recorded its end; a finished carrier is no finding.
    #[serde(default)]
    pub done: bool,
    /// The mesh session it beats and claims under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

/// An exclusive mesh claim and its standing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WatchdogClaim")]
pub struct ClaimObservation {
    /// `<stream>/<claim>`.
    pub key: String,
    /// The holding session.
    pub session: String,
    /// The claimed paths.
    pub scope: Vec<String>,
    /// `held`, `suspended`, ...
    pub state: String,
    /// Why, when the mesh says why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The release currency, reduced to what the watchdog judges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WatchdogRelease")]
pub struct ReleaseObservation {
    /// `current`, `owed`, `overdue` or `unknown`.
    pub stance: String,
    /// How long the oldest landed change has waited, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waited: Option<u64>,
    /// The currency's own sentence.
    pub summary: String,
}

/// Everything the watchdog judges, as gathered at one moment: what a fixture replays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "WatchdogObserved")]
pub struct Observed {
    /// The moment it was gathered, Unix seconds; a fixture fixes it.
    #[serde(default)]
    pub now: u64,
    /// The trunk's runs, newest first.
    #[serde(default)]
    pub runs: Vec<RunObservation>,
    /// Every carrier record.
    #[serde(default)]
    pub carriers: Vec<CarrierRecord>,
    /// Every exclusive claim.
    #[serde(default)]
    pub claims: Vec<ClaimObservation>,
    /// The release currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<ReleaseObservation>,
}

/// One piece of waiting work, judged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WatchdogFinding")]
pub struct Finding {
    /// A key that stays the same while the work stays in the same state: what an escalation
    /// is deduplicated by (`trunk_run:47113579011:queued`).
    pub key: String,
    /// The kind of work.
    pub kind: StallKind,
    /// What it is, one line.
    pub subject: String,
    /// The state it is in.
    pub state: String,
    /// Where it stands.
    pub standing: Standing,
    /// How long it has been in that state, in seconds.
    pub age_seconds: u64,
    /// How long it may be, in seconds; absent where the source decides (a suspended claim).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_seconds: Option<u64>,
    /// What the watchdog does about it.
    pub action: Action,
    /// What decided it, one line.
    pub evidence: String,
    /// The command that shows it again.
    pub reproduce: String,
    /// Where to look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// Findings are read most urgent first: by standing, overdue before orphaned before failed
/// before waiting, then by subject and by key, so the order never depends on which source
/// reported first.
impl crate::order::Ordered for Finding {
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        crate::order::OrderKey::plain(&self.subject, &self.key).descending(self.standing as u64)
    }
}

/// A duration as a person reads it: `20h05m`, `42m`, `30s`.
pub fn human(seconds: u64) -> String {
    match seconds {
        s if s >= HOUR => format!("{}h{:02}m", s / HOUR, (s % HOUR) / MINUTE),
        s if s >= MINUTE => format!("{}m", s / MINUTE),
        s => format!("{s}s"),
    }
}

/// Judge everything observed at `observed.now`. Within each kind the findings keep the
/// source's order; overdue, orphaned and failed work comes before work that waits.
pub fn classify(observed: &Observed) -> Vec<Finding> {
    let now = observed.now;
    let mut findings = Vec::new();
    findings.extend(trunk_runs(&observed.runs, now));
    findings.extend(
        observed
            .carriers
            .iter()
            .filter(|c| !c.done)
            .map(|c| carrier(c, now)),
    );
    findings.extend(observed.claims.iter().filter_map(claim));
    findings.extend(observed.release.as_ref().and_then(release));
    crate::order::canonical(&mut findings);
    findings
}

fn trunk_runs(runs: &[RunObservation], now: u64) -> Vec<Finding> {
    let mut out = Vec::new();
    // the newest completed run of each workflow decides whether that workflow is failing:
    // an older failure a newer run superseded is history, not work to retry
    let mut seen_completed: Vec<&str> = Vec::new();
    for run in runs {
        let reproduce = format!("gh api repos/{{owner}}/{{repo}}/actions/runs/{}", run.id);
        if run.status == "completed" {
            if seen_completed.contains(&run.workflow.as_str()) {
                continue;
            }
            seen_completed.push(run.workflow.as_str());
            let conclusion = run.conclusion.as_deref().unwrap_or("");
            if !matches!(conclusion, "failure" | "timed_out" | "startup_failure") {
                continue;
            }
            let publishes = family(&run.workflow) != Family::Check;
            let (action, why) = if publishes {
                (
                    Action::Escalate,
                    "it publishes, and a rerun could publish twice",
                )
            } else if run.attempt <= 1 {
                (
                    Action::RerunFailed { run: run.id },
                    "its first attempt failed; one rerun of the failed jobs is safe",
                )
            } else {
                (Action::Escalate, "it was already retried once")
            };
            let at = run.updated.unwrap_or(run.created);
            out.push(Finding {
                key: format!("trunk_run:{}:failed:{}", run.id, run.attempt),
                kind: StallKind::TrunkRun,
                subject: format!("{} on master ({})", run.workflow, short(&run.head_sha)),
                state: format!("{conclusion} (attempt {})", run.attempt),
                standing: Standing::Failed,
                age_seconds: now.saturating_sub(at),
                deadline_seconds: None,
                action,
                evidence: format!("run {} concluded {conclusion}: {why}", run.id),
                reproduce,
                link: run.url.clone(),
            });
            continue;
        }
        let Some(deadline) = run_deadline(&run.workflow, &run.status) else {
            continue;
        };
        // the state began when the run was created (queued) or started (running): progress
        // is a change of status, never GitHub touching `updated_at`
        let since = if run.status == "in_progress" {
            run.started.unwrap_or(run.created)
        } else {
            run.created
        };
        let age = now.saturating_sub(since);
        let overdue = age >= deadline;
        out.push(Finding {
            key: format!("trunk_run:{}:{}", run.id, run.status),
            kind: StallKind::TrunkRun,
            subject: format!("{} on master ({})", run.workflow, short(&run.head_sha)),
            state: run.status.clone(),
            standing: if overdue {
                Standing::Overdue
            } else {
                Standing::Waiting
            },
            age_seconds: age,
            deadline_seconds: Some(deadline),
            action: if overdue {
                Action::Escalate
            } else {
                Action::Nothing
            },
            evidence: format!(
                "run {} {} for {} (deadline {})",
                run.id,
                run.status,
                human(age),
                human(deadline)
            ),
            reproduce,
            link: run.url.clone(),
        });
    }
    out
}

fn short(sha: &str) -> &str {
    sha.get(..10).unwrap_or(sha)
}

fn carrier(c: &CarrierRecord, now: u64) -> Finding {
    let age = now.saturating_sub(c.entered);
    let deadline = if c.deadline == 0 {
        CARRIER_DEFAULT
    } else {
        c.deadline
    };
    let alive = c.pid.map(|pid| super::sources::alive(&c.host, pid));
    let (standing, evidence) = match alive {
        Some(Some(false)) => (
            Standing::Orphaned,
            format!(
                "process {} on {} is gone and the carrier never recorded its end",
                c.pid.unwrap_or_default(),
                c.host
            ),
        ),
        _ if age >= deadline => (
            Standing::Overdue,
            format!(
                "in `{}` for {} (deadline {}); a beat in the same state is not progress",
                c.state,
                human(age),
                human(deadline)
            ),
        ),
        _ => (
            Standing::Waiting,
            format!("in `{}` for {} of {}", c.state, human(age), human(deadline)),
        ),
    };
    Finding {
        key: format!("carrier:{}:{}:{}", c.name, slug(&c.state), c.entered),
        kind: StallKind::Carrier,
        subject: format!(
            "carrier {} on {}",
            c.name,
            if c.host.is_empty() {
                "an unrecorded host"
            } else {
                &c.host
            }
        ),
        state: c.state.clone(),
        action: if standing == Standing::Waiting {
            Action::Nothing
        } else {
            Action::Escalate
        },
        standing,
        age_seconds: age,
        deadline_seconds: Some(deadline),
        evidence,
        reproduce: "majordomus watchdog status".into(),
        link: None,
    }
}

fn slug(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

fn claim(c: &ClaimObservation) -> Option<Finding> {
    if c.state != "suspended" {
        return None;
    }
    Some(Finding {
        key: format!("claim:{}:suspended", c.key),
        kind: StallKind::Claim,
        subject: format!("claim {} of {}", c.key, c.session),
        state: c.state.clone(),
        standing: Standing::Overdue,
        age_seconds: 0,
        deadline_seconds: None,
        action: Action::Escalate,
        evidence: format!(
            "{} over {}",
            c.reason
                .as_deref()
                .unwrap_or("its holder stopped making progress"),
            c.scope.join(", ")
        ),
        reproduce: "majordomus mesh state".into(),
        link: None,
    })
}

fn release(r: &ReleaseObservation) -> Option<Finding> {
    let standing = match r.stance.as_str() {
        "overdue" => Standing::Overdue,
        "owed" => Standing::Waiting,
        _ => return None,
    };
    let waited = r.waited.unwrap_or_default();
    Some(Finding {
        key: "release:overdue".into(),
        kind: StallKind::Release,
        subject: "landed work on master".into(),
        state: r.stance.clone(),
        standing,
        age_seconds: waited,
        deadline_seconds: Some(release_deadline()),
        action: if standing == Standing::Overdue {
            Action::Escalate
        } else {
            Action::Nothing
        },
        evidence: r.summary.clone(),
        reproduce: "majordomus release currency".into(),
        link: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: u64, workflow: &str, status: &str, created: u64) -> RunObservation {
        RunObservation {
            id,
            workflow: workflow.into(),
            status: status.into(),
            conclusion: None,
            created,
            started: None,
            updated: None,
            attempt: 1,
            head_sha: "ee6581a1e02aaaa".into(),
            url: None,
        }
    }

    #[test]
    fn a_queued_run_is_waiting_until_its_deadline_and_overdue_after() {
        let observed = |now| Observed {
            now,
            runs: vec![run(1, "validate", "queued", 1000)],
            ..Observed::default()
        };
        let f = &classify(&observed(1000 + HOUR))[0];
        assert_eq!(
            (f.standing, &f.action),
            (Standing::Waiting, &Action::Nothing)
        );
        let f = &classify(&observed(1000 + 2 * HOUR))[0];
        assert_eq!(
            (f.standing, &f.action),
            (Standing::Overdue, &Action::Escalate)
        );
        assert_eq!(f.key, "trunk_run:1:queued");
    }

    #[test]
    fn a_slow_healthy_shard_is_not_overdue() {
        let mut r = run(2, "validate", "in_progress", 0);
        r.started = Some(600);
        let f = &classify(&Observed {
            now: 600 + 2 * HOUR,
            runs: vec![r],
            ..Observed::default()
        })[0];
        assert_eq!(
            f.standing,
            Standing::Waiting,
            "two hours running is slow, not stuck"
        );
    }

    #[test]
    fn a_failed_check_is_rerun_once_and_then_escalated_and_a_publisher_never_is() {
        let failed = |id, workflow: &str, attempt| RunObservation {
            conclusion: Some("failure".into()),
            attempt,
            ..run(id, workflow, "completed", 0)
        };
        let actions = |r| {
            classify(&Observed {
                now: 10,
                runs: vec![r],
                ..Observed::default()
            })[0]
                .action
                .clone()
        };
        assert_eq!(
            actions(failed(3, "validate", 1)),
            Action::RerunFailed { run: 3 }
        );
        assert_eq!(actions(failed(3, "validate", 2)), Action::Escalate);
        assert_eq!(actions(failed(4, "release", 1)), Action::Escalate);
        assert_eq!(actions(failed(5, "pages", 1)), Action::Escalate);
    }

    #[test]
    fn an_older_failure_a_newer_run_superseded_is_history() {
        let mut newer = run(9, "validate", "completed", 50);
        newer.conclusion = Some("success".into());
        let mut older = run(8, "validate", "completed", 10);
        older.conclusion = Some("failure".into());
        assert!(classify(&Observed {
            now: 99,
            runs: vec![newer, older],
            ..Observed::default()
        })
        .is_empty());
    }

    #[test]
    fn a_carrier_beating_in_one_state_is_overdue_and_a_dead_one_is_orphaned() {
        let c = CarrierRecord {
            name: "release-v1.5.0".into(),
            state: "waiting for master ci".into(),
            entered: 0,
            deadline: 4 * HOUR,
            pid: None,
            host: String::new(),
            done: false,
            session: None,
        };
        let f = &classify(&Observed {
            now: 18 * HOUR,
            carriers: vec![c.clone()],
            ..Observed::default()
        })[0];
        assert_eq!(f.standing, Standing::Overdue);
        assert!(f.evidence.contains("18h00m"), "{}", f.evidence);
        let done = CarrierRecord { done: true, ..c };
        assert!(classify(&Observed {
            now: 18 * HOUR,
            carriers: vec![done],
            ..Observed::default()
        })
        .is_empty());
    }

    #[test]
    fn a_suspended_claim_and_an_overdue_release_are_escalated() {
        let observed = Observed {
            now: 0,
            claims: vec![ClaimObservation {
                key: "s/c1".into(),
                session: "carrier-v1.5.0".into(),
                scope: vec!["CHANGELOG.md".into()],
                state: "suspended".into(),
                reason: None,
            }],
            release: Some(ReleaseObservation {
                stance: "overdue".into(),
                waited: Some(30 * HOUR),
                summary: "12 landed changes wait".into(),
            }),
            ..Observed::default()
        };
        let kinds: Vec<StallKind> = classify(&observed).iter().map(|f| f.kind).collect();
        assert_eq!(kinds, vec![StallKind::Claim, StallKind::Release]);
    }

    #[test]
    fn every_deadline_is_declared_and_none_is_shorter_than_an_hour_for_a_run() {
        for d in deadlines() {
            if d.kind == StallKind::TrunkRun {
                assert!(d.seconds >= 2 * HOUR, "{d:?}");
            }
            assert!(!d.why.is_empty() && !d.done_when.is_empty(), "{d:?}");
        }
    }

    #[test]
    fn every_word_and_every_quiet_case_of_the_model() {
        let kinds = [
            StallKind::TrunkRun,
            StallKind::Carrier,
            StallKind::Claim,
            StallKind::Release,
        ];
        let words: Vec<&str> = kinds.iter().map(|k| k.as_str()).collect();
        assert_eq!(words, ["trunk_run", "carrier", "claim", "release"]);
        let standings = [
            Standing::Waiting,
            Standing::Failed,
            Standing::Orphaned,
            Standing::Overdue,
        ];
        let words: Vec<&str> = standings.iter().map(|s| s.as_str()).collect();
        assert_eq!(words, ["waiting", "failed", "orphaned", "overdue"]);
        assert_eq!(
            (human(30), human(120), human(3_660)),
            ("30s".into(), "2m".into(), "1h01m".into())
        );

        // an attempt GitHub does not name is the first; a status that is no wait is no finding
        let r: RunObservation = serde_json::from_value(serde_json::json!({
            "id": 1, "workflow": "validate", "status": "unknown", "created": 0
        }))
        .unwrap();
        assert_eq!(r.attempt, 1);
        let c = CarrierRecord {
            name: "c".into(),
            state: "s".into(),
            entered: 0,
            deadline: 0,
            pid: None,
            host: String::new(),
            done: false,
            session: None,
        };
        let observed = Observed {
            now: 60,
            runs: vec![r],
            carriers: vec![c],
            claims: vec![ClaimObservation {
                key: "k".into(),
                session: "s".into(),
                scope: vec![],
                state: "held".into(),
                reason: None,
            }],
            release: Some(ReleaseObservation {
                stance: "owed".into(),
                waited: None,
                summary: "s".into(),
            }),
        };
        let found = classify(&observed);
        let shown: Vec<(StallKind, Standing, Option<u64>)> = found
            .iter()
            .map(|f| (f.kind, f.standing, f.deadline_seconds))
            .collect();
        assert_eq!(
            shown,
            vec![
                (StallKind::Carrier, Standing::Waiting, Some(CARRIER_DEFAULT)),
                (StallKind::Release, Standing::Waiting, Some(release_deadline())),
            ],
            "a held claim and an unknown status are no finding; a carrier without a deadline has the default"
        );
        let unknown = ReleaseObservation {
            stance: "unknown".into(),
            waited: None,
            summary: "s".into(),
        };
        assert!(classify(&Observed {
            release: Some(unknown),
            ..Observed::default()
        })
        .is_empty());
    }

    #[test]
    fn every_family_has_its_running_deadline() {
        assert_eq!(run_deadline("Release", "in_progress"), Some(6 * HOUR));
        assert_eq!(run_deadline("pages", "in_progress"), Some(2 * HOUR));
        assert_eq!(run_deadline("validate", "in_progress"), Some(4 * HOUR));
        assert_eq!(run_deadline("validate", "waiting"), Some(2 * HOUR));
        assert_eq!(run_deadline("validate", "completed"), None);
    }

    #[test]
    fn a_carrier_whose_process_is_gone_is_orphaned() {
        let c = CarrierRecord {
            name: "c".into(),
            state: "s".into(),
            entered: 0,
            deadline: 10,
            pid: Some(999_999_999),
            host: super::super::sources::this_host(),
            done: false,
            session: None,
        };
        let f = &classify(&Observed {
            now: 1,
            carriers: vec![c],
            ..Observed::default()
        })[0];
        assert_eq!(
            (f.standing, &f.action),
            (Standing::Orphaned, &Action::Escalate)
        );
    }
}
