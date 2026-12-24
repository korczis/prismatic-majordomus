//! The CI queue janitor: which waiting or running workflow runs are dead weight on the shared
//! runner pool, and which pull-request runs give way to the trunk's starved verdict.
//!
//! On 2026-12-03 the account ran about three hosted jobs at once while fifteen to seventeen runs
//! queued for hours, and master's validate waited about twenty hours. Six of the queued runs
//! decided nothing: two were a second run of a commit that already had one, four were runs of a
//! commit their pull request no longer had. `validate.yml` cancels a superseded head only from
//! inside its plan job, so a run still waiting for a runner never reaches that step, and its
//! concurrency group never cancels a run in progress. An agent's hand cancel was refused as an
//! ad hoc destructive act; this is the declared mechanism instead.
//!
//! Nothing here reaches the forge. The adapter (`scripts/ci/release-path janitor`, on the
//! release path's fifteen-minute schedule) lists the runs and the open pull requests, writes them
//! with the policy of `.ai/repo/ci/release-path.yaml` into one snapshot, asks [`decide`], and
//! carries out each act it answers. So the decision is a pure function of one file, proved by
//! the tests below over the shapes the forge returned that day.
//!
//! What is never touched, by construction: a run whose event is not a pull request's (master's
//! validate, the schedule, a dispatch, the release record's dispatched reading), a run of the
//! release workflow or on a record branch, and every run of a train top's current head.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::order::{canonical, OrderKey, Ordered};
use crate::peers::parse_rfc3339;

/// A run's place in an answer: by its id, the order the forge numbers runs in.
fn by_run(run: u64) -> OrderKey<'static> {
    OrderKey::plain("", "").ranked(i64::try_from(run).unwrap_or(i64::MAX))
}

/// The statuses of a run that has not finished: a run waiting in a concurrency group
/// (`pending`), for approval (`waiting`), or for a runner (`queued`, `requested`), and one
/// that runs.
const UNFINISHED: [&str; 5] = ["queued", "in_progress", "waiting", "pending", "requested"];

/// The events whose runs belong to a pull request and may be cancelled here.
const PULL_REQUEST_EVENTS: [&str; 2] = ["pull_request", "pull_request_target"];

/// What the janitor is told about the repository's workflows, from
/// `.ai/repo/ci/release-path.yaml` (its `release_path`, `yield` and `janitor` sections).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JanitorPolicy {
    /// The trunk, whose runs are never cancelled and whose validate may starve.
    pub trunk: String,
    /// The verdict workflow's path (`.github/workflows/validate.yml`).
    pub verdict: String,
    /// The release workflow's path; its runs are the release path and never touched.
    pub release: String,
    /// The prefix of a release record's branch; a run there is the release path.
    pub record_branch_prefix: String,
    /// The label of a train top, whose runs on its current head are never touched.
    pub exempt_label: String,
    /// The workflows whose superseded and duplicate pull-request runs are cancelled.
    pub workflows: Vec<String>,
    /// How long the trunk's validate may wait for a runner before queued pull-request
    /// validates yield to it, in minutes.
    pub master_wait_minutes: u64,
}

/// One job of a run, as the forge lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JanitorJob {
    /// `queued`, `in_progress`, `waiting`, `pending`, `completed`.
    pub status: String,
    /// When the job was created, RFC 3339 UTC.
    #[serde(default)]
    pub created_at: String,
    /// How a completed job ended (`success`, `failure`, `cancelled`, ...); empty while it has
    /// not, or when the adapter did not read it.
    #[serde(default)]
    pub conclusion: String,
}

/// One unfinished run, as the forge lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JanitorRun {
    /// The run's id.
    pub id: u64,
    /// The workflow file (`.github/workflows/validate.yml`).
    pub path: String,
    /// The event that started it.
    pub event: String,
    /// The branch it ran on.
    #[serde(default)]
    pub head_branch: String,
    /// The commit it judges.
    pub head_sha: String,
    /// Its status.
    pub status: String,
    /// When it was created, RFC 3339 UTC.
    pub created_at: String,
    /// The pull request the forge names for it, when it names one.
    #[serde(default)]
    pub pr: Option<u64>,
    /// Its jobs, when the adapter read them (runs in progress of the verdict workflow).
    #[serde(default)]
    pub jobs: Vec<JanitorJob>,
}

/// One open pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JanitorPull {
    /// Its number.
    pub number: u64,
    /// Its head commit now.
    pub head_sha: String,
    /// Its head branch.
    #[serde(default)]
    pub head_ref: String,
    /// Its labels.
    #[serde(default)]
    pub labels: Vec<String>,
}

/// What the adapter observed, in one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JanitorSnapshot {
    /// When the forge was read, RFC 3339 UTC: the clock every wait is measured on.
    pub observed_at: String,
    /// The policy in force.
    pub policy: JanitorPolicy,
    /// The run asking, never acted on.
    #[serde(default)]
    pub self_run: Option<u64>,
    /// Every unfinished run.
    pub runs: Vec<JanitorRun>,
    /// Every open pull request.
    pub pulls: Vec<JanitorPull>,
}

/// What is done to a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JanitorActKind {
    /// Cancelled: it can decide nothing anybody waits for.
    Cancel,
    /// Cancelled, labelled `ci:yielded` and told why, so `release-path resume` runs it again
    /// once the trunk's verdict has its runners.
    Yield,
}

/// One act, with why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JanitorAct {
    /// The run.
    pub run: u64,
    /// What is done to it.
    pub act: JanitorActKind,
    /// Its workflow file.
    pub workflow: String,
    /// Its pull request.
    pub pr: Option<u64>,
    /// The commit it judges.
    pub head_sha: String,
    /// Why, in one sentence a person can follow.
    pub reason: String,
}

/// Acts are read by run id.
impl Ordered for JanitorAct {
    fn order_key(&self) -> OrderKey<'_> {
        by_run(self.run)
    }
}

/// One unfinished run of a governed workflow left alone, with why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JanitorKept {
    /// The run.
    pub run: u64,
    /// Why it is not touched.
    pub reason: String,
}

/// Kept runs are read by run id.
impl Ordered for JanitorKept {
    fn order_key(&self) -> OrderKey<'_> {
        by_run(self.run)
    }
}

/// How long the trunk's validate has waited for a runner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrunkWait {
    /// The run that has waited longest.
    pub run: u64,
    /// Since when, RFC 3339 UTC: its creation while it is queued, its oldest queued job's
    /// creation while it runs.
    pub waiting_since: String,
    /// How long, in minutes.
    pub waited_minutes: u64,
    /// Whether that is past the policy's `master_wait_minutes`.
    pub starved: bool,
}

/// The janitor's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JanitorDecision {
    /// When the forge was read.
    pub observed_at: String,
    /// Every act, by run id.
    pub acts: Vec<JanitorAct>,
    /// Every unfinished run of a governed workflow left alone, by run id.
    pub kept: Vec<JanitorKept>,
    /// The trunk's validate that has waited longest for a runner, when one waits.
    pub trunk: Option<TrunkWait>,
    /// Whether the trunk's verdict is starved: while it is, `release-path resume` re-requests
    /// nothing, or the runs that yielded would take the runners straight back.
    pub trunk_starved: bool,
}

fn waiting(status: &str) -> bool {
    UNFINISHED.contains(&status) && status != "in_progress"
}

fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

/// Since when a run has waited for a runner, in epoch seconds: a run not yet started since its
/// creation; a run in progress since its oldest job still waiting, or not at all when none is.
fn waiting_since(run: &JanitorRun) -> Option<(u64, &str)> {
    if waiting(&run.status) {
        return parse_rfc3339(&run.created_at).map(|t| (t, run.created_at.as_str()));
    }
    run.jobs
        .iter()
        .filter(|j| waiting(&j.status))
        .filter_map(|j| parse_rfc3339(&j.created_at).map(|t| (t, j.created_at.as_str())))
        .min_by_key(|(t, _)| *t)
}

/// Whether a run holds no runner yet: it waits, or it runs with no job running.
fn holds_no_runner(run: &JanitorRun) -> bool {
    waiting(&run.status)
        || (run.status == "in_progress"
            && !run.jobs.is_empty()
            && run.jobs.iter().all(|j| j.status != "in_progress"))
}

/// Decide, over one snapshot, which runs are cancelled, which yield, and which are kept.
///
/// The module is private to the crate, so the example is prose; the tests below run it.
///
/// ```text
/// // a queued validate of a commit #7 no longer has is cancelled as superseded
/// let d = decide(&snapshot(vec![run(1, V, "pull_request", "feature/a", "aaa", "queued", ..., Some(7))],
///                          vec![pull(7, "bbb", "feature/a", &[])]));
/// assert_eq!(d.acts[0].act, JanitorActKind::Cancel);
/// ```
pub fn decide(s: &JanitorSnapshot) -> JanitorDecision {
    let p = &s.policy;
    let now = parse_rfc3339(&s.observed_at);
    let pulls: BTreeMap<u64, &JanitorPull> = s.pulls.iter().map(|pr| (pr.number, pr)).collect();
    let mut acts: Vec<JanitorAct> = Vec::new();
    let mut kept: Vec<JanitorKept> = Vec::new();
    // the runs no rule protects and whose head is still their pull request's, by
    // (workflow, commit): the candidates for the duplicate rule and the yield
    let mut current: BTreeMap<(String, String), Vec<(&JanitorRun, &JanitorPull)>> = BTreeMap::new();
    let keep = |kept: &mut Vec<JanitorKept>, run: u64, reason: String| {
        kept.push(JanitorKept { run, reason })
    };

    for run in &s.runs {
        if Some(run.id) == s.self_run || !UNFINISHED.contains(&run.status.as_str()) {
            continue;
        }
        let governed = p.workflows.iter().any(|w| w == &run.path);
        let trunk_verdict = run.path == p.verdict && run.head_branch == p.trunk;
        if !governed && !trunk_verdict {
            continue;
        }
        if run.path == p.release || run.head_branch.starts_with(&p.record_branch_prefix) {
            keep(
                &mut kept,
                run.id,
                format!("run {} is the release path", run.id),
            );
            continue;
        }
        if !PULL_REQUEST_EVENTS.contains(&run.event.as_str()) {
            keep(
                &mut kept,
                run.id,
                format!(
                    "a {} run on {} is never cancelled by the janitor",
                    run.event, run.head_branch
                ),
            );
            continue;
        }
        let pr = run.pr.and_then(|n| pulls.get(&n).copied()).or_else(|| {
            let mut by_ref = s
                .pulls
                .iter()
                .filter(|pr| !run.head_branch.is_empty() && pr.head_ref == run.head_branch);
            match (by_ref.next(), by_ref.next()) {
                (Some(one), None) => Some(one),
                _ => None,
            }
        });
        let Some(pr) = pr else {
            keep(
                &mut kept,
                run.id,
                format!(
                    "no open pull request names run {} on {}, so whether its head is current is not known",
                    run.id, run.head_branch
                ),
            );
            continue;
        };
        let train = pr.labels.iter().any(|l| l == &p.exempt_label);
        if train && pr.head_sha == run.head_sha {
            keep(
                &mut kept,
                run.id,
                format!(
                    "#{} is labelled {}, a train top, and {} is its current head",
                    pr.number,
                    p.exempt_label,
                    short(&run.head_sha)
                ),
            );
            continue;
        }
        // A started run reaches its verdict (validate.yml's concurrency, docs/CI.md): until
        // 2026-09-15 a newer commit cancelled the run in progress, and #576 was cancelled four
        // times without the verdict a merge is decided on. So a superseded run that holds a
        // runner is left to finish; only one that holds none, which has spent nothing the
        // account's pool could give to another, is cancelled.
        if pr.head_sha != run.head_sha && !holds_no_runner(run) {
            keep(
                &mut kept,
                run.id,
                format!(
                    "superseded by {} of #{}, but it holds a runner, and a started run reaches its verdict",
                    short(&pr.head_sha),
                    pr.number
                ),
            );
            continue;
        }
        if pr.head_sha != run.head_sha {
            acts.push(JanitorAct {
                run: run.id,
                act: JanitorActKind::Cancel,
                workflow: run.path.clone(),
                pr: Some(pr.number),
                head_sha: run.head_sha.clone(),
                reason: format!(
                    "superseded: #{} moved from {} to {}, so this run judges a head nobody can merge",
                    pr.number,
                    short(&run.head_sha),
                    short(&pr.head_sha)
                ),
            });
            continue;
        }
        current
            .entry((run.path.clone(), run.head_sha.clone()))
            .or_default()
            .push((run, pr));
    }

    // Two runs of one workflow on one commit: the one furthest along is kept — a run that holds
    // runners before one that waits, then the newer — and every other is cancelled. Started
    // work is never thrown away for an identical run that has not started.
    let mut survivors: Vec<(&JanitorRun, &JanitorPull)> = Vec::new();
    for group in current.into_values() {
        let furthest = |a: &JanitorRun, b: &JanitorRun| {
            let waits = |r: &JanitorRun| u8::from(r.status != "in_progress");
            waits(a)
                .cmp(&waits(b))
                .then_with(|| b.created_at.cmp(&a.created_at))
                .then_with(|| b.id.cmp(&a.id))
        };
        let first = *group
            .iter()
            .min_by(|(a, _), (b, _)| furthest(a, b))
            .expect("a group is never empty");
        for (run, pr) in group.iter().filter(|(r, _)| r.id != first.0.id) {
            acts.push(JanitorAct {
                run: run.id,
                act: JanitorActKind::Cancel,
                workflow: run.path.clone(),
                pr: Some(pr.number),
                head_sha: run.head_sha.clone(),
                reason: format!(
                    "duplicate: run {} of the same workflow already judges {} of #{}",
                    first.0.id,
                    short(&run.head_sha),
                    pr.number
                ),
            });
        }
        survivors.push(first);
    }

    // The trunk's verdict, waiting longest, among the runs of the trunk's newest commit only: a
    // run of a commit the trunk has moved past judges nothing a merge is decided on, so it never
    // holds pull requests back (I5266: on 2026-12-16 master's validate of 8ded34f kept every
    // pull-request validate yielding for hours after master had moved on to 82623c4).
    let is_trunk_verdict =
        |r: &&JanitorRun| r.path == p.verdict && r.head_branch == p.trunk && r.event == "push";
    let trunk_head = s
        .runs
        .iter()
        .filter(is_trunk_verdict)
        .filter(|r| UNFINISHED.contains(&r.status.as_str()))
        .max_by(|a, b| (a.created_at.as_str(), a.id).cmp(&(b.created_at.as_str(), b.id)))
        .map(|r| r.head_sha.as_str());
    // A run with a failed job has its verdict already:
    // red, whatever its waiting jobs do, so it starves nothing and nothing yields to it (I5290;
    // on 2026-12-17 master's ced305d run, red on three rust lanes since 17:15, held the whole
    // landing queue yielded for hours while its last shards waited for one runner).
    let trunk = s
        .runs
        .iter()
        .filter(is_trunk_verdict)
        .filter(|r| Some(r.head_sha.as_str()) == trunk_head)
        .filter(|r| Some(r.id) != s.self_run && UNFINISHED.contains(&r.status.as_str()))
        .filter(|r| !r.jobs.iter().any(|j| j.conclusion == "failure"))
        .filter_map(|r| waiting_since(r).map(|(t, at)| (t, at, r.id)))
        .min_by_key(|(t, _, id)| (*t, *id))
        .and_then(|(t, at, id)| {
            let waited = now?.saturating_sub(t) / 60;
            Some(TrunkWait {
                run: id,
                waiting_since: at.to_string(),
                waited_minutes: waited,
                starved: waited >= p.master_wait_minutes,
            })
        });
    let starved = trunk.as_ref().is_some_and(|t| t.starved);

    if let Some(t) = trunk.as_ref().filter(|t| t.starved) {
        for (run, pr) in survivors {
            if run.path != p.verdict || run.event != "pull_request" {
                keep(
                    &mut kept,
                    run.id,
                    format!("{} does not hold the trunk's verdict back", run.path),
                );
            } else if holds_no_runner(run) {
                acts.push(JanitorAct {
                    run: run.id,
                    act: JanitorActKind::Yield,
                    workflow: run.path.clone(),
                    pr: Some(pr.number),
                    head_sha: run.head_sha.clone(),
                    reason: format!(
                        "{}'s validate run {} has waited {} min for a runner (more than {}); this run yields to it and runs again once it has them",
                        p.trunk, t.run, t.waited_minutes, p.master_wait_minutes
                    ),
                });
            } else {
                keep(
                    &mut kept,
                    run.id,
                    format!(
                        "run {} of #{} is running jobs; only a run that holds no runner yields",
                        run.id, pr.number
                    ),
                );
            }
        }
    } else {
        for (run, pr) in survivors {
            keep(
                &mut kept,
                run.id,
                format!(
                    "run {} judges #{}'s current head {}",
                    run.id,
                    pr.number,
                    short(&run.head_sha)
                ),
            );
        }
    }

    canonical(&mut acts);
    canonical(&mut kept);
    JanitorDecision {
        observed_at: s.observed_at.clone(),
        acts,
        kept,
        trunk,
        trunk_starved: starved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: &str = ".github/workflows/validate.yml";
    const M: &str = ".github/workflows/pr-meta.yml";

    fn policy() -> JanitorPolicy {
        JanitorPolicy {
            trunk: "master".into(),
            verdict: V.into(),
            release: ".github/workflows/release.yml".into(),
            record_branch_prefix: "release/record-".into(),
            exempt_label: "train".into(),
            workflows: vec![V.into(), M.into()],
            master_wait_minutes: 30,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run(
        id: u64,
        path: &str,
        event: &str,
        branch: &str,
        sha: &str,
        status: &str,
        created: &str,
        pr: Option<u64>,
    ) -> JanitorRun {
        JanitorRun {
            id,
            path: path.into(),
            event: event.into(),
            head_branch: branch.into(),
            head_sha: sha.into(),
            status: status.into(),
            created_at: format!("2026-12-03T{created}Z"),
            pr,
            jobs: vec![],
        }
    }

    fn pull(number: u64, sha: &str, branch: &str, labels: &[&str]) -> JanitorPull {
        JanitorPull {
            number,
            head_sha: sha.into(),
            head_ref: branch.into(),
            labels: labels.iter().map(|l| l.to_string()).collect(),
        }
    }

    fn snapshot(runs: Vec<JanitorRun>, pulls: Vec<JanitorPull>) -> JanitorSnapshot {
        JanitorSnapshot {
            observed_at: "2026-12-03T19:30:00Z".into(),
            policy: policy(),
            self_run: Some(999),
            runs,
            pulls,
        }
    }

    fn act(d: &JanitorDecision, id: u64) -> Option<JanitorActKind> {
        d.acts.iter().find(|a| a.run == id).map(|a| a.act)
    }

    fn kept(d: &JanitorDecision, id: u64) -> Option<&str> {
        d.kept
            .iter()
            .find(|k| k.run == id)
            .map(|k| k.reason.as_str())
    }

    /// The queue of 2026-12-03 19:30Z, cut down: a superseded run of each governed workflow,
    /// two runs of one commit, and the runs nothing may touch.
    #[test]
    fn superseded_and_duplicate_runs_are_cancelled_and_nothing_protected_is() {
        let d = decide(&snapshot(
            vec![
                run(
                    1,
                    V,
                    "pull_request",
                    "feature/a",
                    "old",
                    "queued",
                    "10:00:00",
                    Some(7),
                ),
                run(
                    2,
                    M,
                    "pull_request_target",
                    "feature/a",
                    "old",
                    "queued",
                    "10:00:01",
                    Some(7),
                ),
                run(
                    3,
                    V,
                    "pull_request",
                    "feature/a",
                    "new",
                    "queued",
                    "11:00:00",
                    Some(7),
                ),
                run(
                    4,
                    V,
                    "pull_request",
                    "feature/a",
                    "new",
                    "pending",
                    "12:00:00",
                    Some(7),
                ),
                run(5, V, "push", "master", "m1", "queued", "19:10:00", None),
                run(
                    6,
                    ".github/workflows/release.yml",
                    "push",
                    "v9.9.9",
                    "r",
                    "queued",
                    "19:00:00",
                    None,
                ),
                run(
                    7,
                    V,
                    "workflow_dispatch",
                    "release/record-v9.9.9",
                    "r",
                    "queued",
                    "19:00:00",
                    None,
                ),
                run(
                    8,
                    V,
                    "pull_request",
                    "integration/top",
                    "top",
                    "queued",
                    "09:00:00",
                    Some(9),
                ),
                run(
                    9,
                    V,
                    "pull_request",
                    "integration/top",
                    "top",
                    "queued",
                    "09:30:00",
                    Some(9),
                ),
                run(
                    10, V, "schedule", "master", "m0", "queued", "04:17:00", None,
                ),
                run(
                    11,
                    V,
                    "pull_request",
                    "feature/gone",
                    "x",
                    "queued",
                    "10:00:00",
                    Some(404),
                ),
                run(
                    999,
                    V,
                    "pull_request",
                    "feature/a",
                    "old",
                    "in_progress",
                    "10:00:00",
                    Some(7),
                ),
                run(
                    12,
                    ".github/workflows/pages.yml",
                    "pull_request",
                    "feature/a",
                    "old",
                    "queued",
                    "10:00:00",
                    Some(7),
                ),
            ],
            vec![
                pull(7, "new", "feature/a", &[]),
                pull(9, "top", "integration/top", &["train"]),
            ],
        ));
        assert_eq!(act(&d, 1), Some(JanitorActKind::Cancel));
        assert!(d.acts[0]
            .reason
            .starts_with("superseded: #7 moved from old to new"));
        assert_eq!(
            act(&d, 2),
            Some(JanitorActKind::Cancel),
            "pr-meta is governed too"
        );
        // of two waiting runs of one commit the newer is kept
        assert_eq!(act(&d, 3), Some(JanitorActKind::Cancel));
        assert!(d
            .acts
            .iter()
            .any(|a| a.run == 3 && a.reason.starts_with("duplicate: run 4 ")));
        assert_eq!(act(&d, 4), None);
        assert!(
            kept(&d, 5).unwrap().contains("never cancelled"),
            "master's validate"
        );
        assert!(
            kept(&d, 7).unwrap().contains("release path"),
            "the record's verdict"
        );
        assert_eq!(
            kept(&d, 6),
            None,
            "the release workflow is not governed, so not listed"
        );
        assert!(
            kept(&d, 8).unwrap().contains("train top"),
            "a train top's current head, even twice"
        );
        assert!(kept(&d, 9).unwrap().contains("train top"));
        assert!(kept(&d, 10).unwrap().contains("schedule"));
        assert!(kept(&d, 11).unwrap().contains("no open pull request"));
        assert_eq!(act(&d, 999), None, "the caller");
        assert_eq!(kept(&d, 999), None);
        assert_eq!(act(&d, 12), None, "an ungoverned workflow");
        assert_eq!(d.acts.len(), 3);
        // master queued 20 minutes: not starved, nothing yields
        assert_eq!(
            d.trunk
                .as_ref()
                .map(|t| (t.run, t.waited_minutes, t.starved)),
            Some((5, 20, false))
        );
        assert!(!d.trunk_starved);
    }

    /// A train top's superseded head is cancelled like any other: the exemption is for its
    /// current head.
    #[test]
    fn a_train_tops_old_head_is_not_exempt() {
        let d = decide(&snapshot(
            vec![run(
                1,
                V,
                "pull_request",
                "integration/top",
                "old",
                "queued",
                "09:00:00",
                Some(9),
            )],
            vec![pull(9, "new", "integration/top", &["train"])],
        ));
        assert_eq!(act(&d, 1), Some(JanitorActKind::Cancel));
    }

    /// A superseded run that holds a runner reaches its verdict (validate.yml's concurrency,
    /// #576); one in progress whose every unfinished job waits holds none and is cancelled.
    #[test]
    fn a_superseded_run_holding_a_runner_reaches_its_verdict() {
        let job = |status: &str| JanitorJob {
            status: status.into(),
            created_at: "2026-12-03T17:05:00Z".into(),
            conclusion: String::new(),
        };
        let mut holding = run(
            1,
            V,
            "pull_request",
            "f",
            "old",
            "in_progress",
            "17:00:00",
            Some(7),
        );
        holding.jobs = vec![job("completed"), job("in_progress")];
        let mut idle = run(
            2,
            V,
            "pull_request",
            "g",
            "old",
            "in_progress",
            "17:00:00",
            Some(8),
        );
        idle.jobs = vec![job("completed"), job("queued")];
        let d = decide(&snapshot(
            vec![holding, idle],
            vec![pull(7, "new", "f", &[]), pull(8, "new", "g", &[])],
        ));
        assert_eq!(act(&d, 1), None);
        assert!(kept(&d, 1)
            .unwrap()
            .contains("a started run reaches its verdict"));
        assert_eq!(act(&d, 2), Some(JanitorActKind::Cancel));
    }

    /// A run in progress is kept over a waiting duplicate, whatever their ages.
    #[test]
    fn started_work_is_kept_over_a_waiting_duplicate() {
        let d = decide(&snapshot(
            vec![
                run(
                    1,
                    V,
                    "pull_request",
                    "f",
                    "s",
                    "in_progress",
                    "10:00:00",
                    Some(7),
                ),
                run(
                    2,
                    V,
                    "pull_request",
                    "f",
                    "s",
                    "pending",
                    "11:00:00",
                    Some(7),
                ),
            ],
            vec![pull(7, "s", "f", &[])],
        ));
        assert_eq!(act(&d, 2), Some(JanitorActKind::Cancel));
        assert_eq!(act(&d, 1), None);
        assert!(kept(&d, 1).unwrap().contains("current head"));
    }

    /// Two waiting runs of one commit created in the same second: the higher id is the newer
    /// and is kept, whichever order the forge listed them in.
    #[test]
    fn a_tie_in_creation_is_broken_by_the_run_id() {
        for (a, b) in [(1, 2), (2, 1)] {
            let d = decide(&snapshot(
                vec![
                    run(
                        a,
                        V,
                        "pull_request",
                        "f",
                        "s",
                        "queued",
                        "10:00:00",
                        Some(7),
                    ),
                    run(
                        b,
                        V,
                        "pull_request",
                        "f",
                        "s",
                        "queued",
                        "10:00:00",
                        Some(7),
                    ),
                ],
                vec![pull(7, "s", "f", &[])],
            ));
            assert_eq!(act(&d, 1), Some(JanitorActKind::Cancel));
            assert_eq!(act(&d, 2), None);
        }
    }

    /// A run the forge names no pull request for is matched by its branch, when exactly one
    /// open pull request has that branch.
    #[test]
    fn a_run_without_a_named_pull_request_is_matched_by_its_branch() {
        let d = decide(&snapshot(
            vec![
                run(
                    1,
                    M,
                    "pull_request_target",
                    "feature/a",
                    "old",
                    "queued",
                    "10:00:00",
                    None,
                ),
                run(
                    2,
                    M,
                    "pull_request_target",
                    "feature/b",
                    "old",
                    "queued",
                    "10:00:00",
                    None,
                ),
            ],
            vec![
                pull(7, "new", "feature/a", &[]),
                pull(8, "new", "feature/b", &[]),
                pull(18, "new2", "feature/b", &[]),
            ],
        ));
        assert_eq!(act(&d, 1), Some(JanitorActKind::Cancel));
        assert!(
            kept(&d, 2).unwrap().contains("not known"),
            "an ambiguous branch decides nothing"
        );
    }

    /// Master's validate waiting past the policy's minutes makes every pull-request validate
    /// that holds no runner yield, a train top's excepted, and the trunk reads starved.
    #[test]
    fn a_starved_trunk_makes_waiting_pull_request_validates_yield() {
        let mut running = run(
            4,
            V,
            "pull_request",
            "d",
            "d",
            "in_progress",
            "17:00:00",
            Some(10),
        );
        running.jobs = vec![
            JanitorJob {
                status: "completed".into(),
                created_at: "2026-12-03T17:00:00Z".into(),
                conclusion: String::new(),
            },
            JanitorJob {
                status: "in_progress".into(),
                created_at: "2026-12-03T17:05:00Z".into(),
                conclusion: String::new(),
            },
        ];
        let mut planned = run(
            5,
            V,
            "pull_request",
            "e",
            "e",
            "in_progress",
            "17:00:00",
            Some(11),
        );
        planned.jobs = vec![
            JanitorJob {
                status: "completed".into(),
                created_at: "2026-12-03T17:00:00Z".into(),
                conclusion: String::new(),
            },
            JanitorJob {
                status: "queued".into(),
                created_at: "2026-12-03T17:05:00Z".into(),
                conclusion: String::new(),
            },
        ];
        let mut master = run(6, V, "push", "master", "m", "in_progress", "18:00:00", None);
        master.jobs = vec![
            JanitorJob {
                status: "completed".into(),
                created_at: "2026-12-03T18:00:00Z".into(),
                conclusion: String::new(),
            },
            JanitorJob {
                status: "queued".into(),
                created_at: "2026-12-03T18:40:00Z".into(),
                conclusion: String::new(),
            },
            JanitorJob {
                status: "queued".into(),
                created_at: "2026-12-03T18:50:00Z".into(),
                conclusion: String::new(),
            },
        ];
        let d = decide(&snapshot(
            vec![
                run(
                    1,
                    V,
                    "pull_request",
                    "a",
                    "a",
                    "queued",
                    "18:00:00",
                    Some(7),
                ),
                run(
                    2,
                    M,
                    "pull_request_target",
                    "a",
                    "a",
                    "queued",
                    "18:00:00",
                    Some(7),
                ),
                run(
                    3,
                    V,
                    "pull_request",
                    "integration/top",
                    "top",
                    "queued",
                    "18:00:00",
                    Some(9),
                ),
                running,
                planned,
                master,
            ],
            vec![
                pull(7, "a", "a", &[]),
                pull(9, "top", "integration/top", &["train"]),
                pull(10, "d", "d", &[]),
                pull(11, "e", "e", &[]),
            ],
        ));
        let t = d.trunk.as_ref().unwrap();
        assert_eq!((t.run, t.waited_minutes, t.starved), (6, 50, true));
        assert_eq!(
            t.waiting_since, "2026-12-03T18:40:00Z",
            "its oldest queued job"
        );
        assert!(d.trunk_starved);
        assert_eq!(act(&d, 1), Some(JanitorActKind::Yield));
        assert!(d.acts.iter().any(|a| a.run == 1
            && a.reason
                .contains("master's validate run 6 has waited 50 min")));
        assert_eq!(
            act(&d, 5),
            Some(JanitorActKind::Yield),
            "in progress with nothing running"
        );
        assert_eq!(act(&d, 4), None);
        assert!(kept(&d, 4).unwrap().contains("running jobs"));
        assert_eq!(act(&d, 2), None, "only the verdict workflow yields");
        assert!(kept(&d, 2).unwrap().contains("does not hold"));
        assert_eq!(act(&d, 3), None, "a train top never yields");
        assert_eq!(act(&d, 6), None, "master itself");
    }

    /// A trunk run of a commit the trunk has moved past starves nothing (I5266): master's run
    /// of the old commit has waited eighteen hours, its run of the new commit ten minutes, so
    /// the trunk is the new run, it is not starved, and the pull request's validate is kept.
    #[test]
    fn a_trunk_run_of_a_superseded_commit_starves_nothing() {
        let d = decide(&snapshot(
            vec![
                run(1, V, "push", "master", "old", "queued", "01:30:00", None),
                run(2, V, "push", "master", "new", "queued", "19:20:00", None),
                run(
                    3,
                    V,
                    "pull_request",
                    "a",
                    "a",
                    "queued",
                    "19:00:00",
                    Some(7),
                ),
            ],
            vec![pull(7, "a", "a", &[])],
        ));
        let t = d.trunk.as_ref().unwrap();
        assert_eq!(
            (t.run, t.waited_minutes, t.starved),
            (2, 10, false),
            "the trunk's newest commit"
        );
        assert!(!d.trunk_starved);
        assert_eq!(act(&d, 3), None, "nothing to yield to");
        assert_eq!(act(&d, 1), None, "the trunk's runs are never cancelled");
        // with the new commit's run alone past the minutes, the trunk starves again
        let d = decide(&snapshot(
            vec![
                run(1, V, "push", "master", "old", "queued", "01:30:00", None),
                run(2, V, "push", "master", "new", "queued", "18:30:00", None),
                run(
                    3,
                    V,
                    "pull_request",
                    "a",
                    "a",
                    "queued",
                    "19:00:00",
                    Some(7),
                ),
            ],
            vec![pull(7, "a", "a", &[])],
        ));
        let t = d.trunk.as_ref().unwrap();
        assert_eq!((t.run, t.waited_minutes, t.starved), (2, 60, true));
        assert_eq!(act(&d, 3), Some(JanitorActKind::Yield));
    }

    /// A trunk run with a failed job has its verdict, red, so its waiting jobs starve nothing:
    /// the waiting pull-request validates keep their place (I5290, master's ced305d run on
    /// 2026-12-17). The same run with no failure is starved, so the failure is what decides.
    #[test]
    fn a_red_trunk_run_starves_nothing() {
        let job = |status: &str, conclusion: &str, at: &str| JanitorJob {
            status: status.into(),
            created_at: format!("2026-12-03T{at}Z"),
            conclusion: conclusion.into(),
        };
        let master = |jobs: Vec<JanitorJob>| {
            let mut m = run(6, V, "push", "master", "m", "in_progress", "17:00:00", None);
            m.jobs = jobs;
            m
        };
        let waiting = || {
            run(
                1,
                V,
                "pull_request",
                "a",
                "a",
                "queued",
                "18:00:00",
                Some(7),
            )
        };
        let red = master(vec![
            job("completed", "failure", "17:00:00"),
            job("queued", "", "17:10:00"),
        ]);
        let d = decide(&snapshot(
            vec![waiting(), red],
            vec![pull(7, "a", "a", &[])],
        ));
        assert!(
            d.trunk.is_none(),
            "a red trunk run is not waiting for a verdict"
        );
        assert!(!d.trunk_starved);
        assert_eq!(act(&d, 1), None, "nothing yields to a decided verdict");
        let green_so_far = master(vec![
            job("completed", "success", "17:00:00"),
            job("completed", "cancelled", "17:05:00"),
            job("queued", "", "17:10:00"),
        ]);
        let d = decide(&snapshot(
            vec![waiting(), green_so_far],
            vec![pull(7, "a", "a", &[])],
        ));
        assert!(
            d.trunk_starved,
            "without a failure the same wait starves the trunk"
        );
        assert_eq!(act(&d, 1), Some(JanitorActKind::Yield));
    }

    /// No trunk validate waiting, or a clock that cannot be read, starves nothing.
    #[test]
    fn nothing_starves_without_a_waiting_trunk_or_a_clock() {
        let d = decide(&snapshot(
            vec![run(
                1,
                V,
                "pull_request",
                "a",
                "a",
                "queued",
                "01:00:00",
                Some(7),
            )],
            vec![pull(7, "a", "a", &[])],
        ));
        assert!(d.trunk.is_none() && !d.trunk_starved && d.acts.is_empty());
        let mut s = snapshot(
            vec![
                run(
                    1,
                    V,
                    "pull_request",
                    "a",
                    "a",
                    "queued",
                    "01:00:00",
                    Some(7),
                ),
                run(2, V, "push", "master", "m", "queued", "01:00:00", None),
            ],
            vec![pull(7, "a", "a", &[])],
        );
        s.observed_at = "not a time".into();
        let d = decide(&s);
        assert!(!d.trunk_starved && d.acts.is_empty());
        // a master run in progress with no job waiting is not waiting
        let mut m = run(2, V, "push", "master", "m", "in_progress", "01:00:00", None);
        m.jobs = vec![JanitorJob {
            status: "in_progress".into(),
            created_at: "2026-12-03T01:00:00Z".into(),
            conclusion: String::new(),
        }];
        let d = decide(&snapshot(vec![m], vec![]));
        assert!(d.trunk.is_none());
    }

    /// A finished run is not the janitor's, and a waiting run with no readable creation time
    /// cannot starve the trunk.
    #[test]
    fn finished_and_unreadable_runs_decide_nothing() {
        let mut bad = run(2, V, "push", "master", "m", "queued", "01:00:00", None);
        bad.created_at = String::new();
        let d = decide(&snapshot(
            vec![
                run(
                    1,
                    V,
                    "pull_request",
                    "a",
                    "old",
                    "completed",
                    "01:00:00",
                    Some(7),
                ),
                bad,
            ],
            vec![pull(7, "a", "a", &[])],
        ));
        assert!(d.acts.is_empty());
        assert!(d.trunk.is_none());
        assert!(kept(&d, 2).is_some());
    }
}
