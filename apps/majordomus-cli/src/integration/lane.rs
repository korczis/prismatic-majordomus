//! `prs repair --lane`: the repair lane, walking the queue by itself (I4998).
//!
//! # Why it exists
//!
//! [`super::repair`] brings master into one pull request a person names. On 2026-12-04, 137
//! of 153 open pull requests showed conflicting on the forge, most of them only over
//! `merge=derived` files, which the forge cannot resolve and every master move conflicts
//! again. No session can name them fast enough, so the lane names them itself: it walks the
//! open pull requests in the queue's own rank order — the order the landing seat lands in —
//! and decides each with [`super::repair::decide`], the same pure decision a named repair
//! takes. Nothing here classifies.
//!
//! # What it does with each decision
//!
//! - **eligible** (behind master, no authored conflict): brought current, at most `max` per
//!   run. Before anything is pushed the branch is held — an exclusive mesh claim on
//!   `refs/heads/<branch>`, the repair lane's seat scope, refused when another session holds
//!   it, and then the branch is skipped and named — and a rescue ref
//!   `refs/rescue/repair-lane/pr-<n>/<head>` is pushed to origin and read back as the head
//!   that was decided on. A rescue that cannot be proven is a refusal and nothing is pushed.
//!   The act itself is the executor's [`Integrator::refresh_branch`]: merge with the derived
//!   driver in a scratch worktree, `scripts/derive`, one commit, a fast-forward push leased on
//!   the observed head — never forced, never into the base;
//! - **an authored conflict**: the owner's. The pull request is labelled
//!   [`AUTHORED_CONFLICT_LABEL`] and told, once per head, which paths conflict; a second run
//!   at the same head says nothing new;
//! - **drafts** are skipped: a draft is a branch somebody is still pushing to, and a merge
//!   arriving under them is a conflict with their next push;
//! - every other decision — nothing to bring in, a fork, another base, auto-merge armed, a
//!   relation git could not decide — is reported and acted on not at all.
//!
//! The dry run is a read of the recorded observation, as `prs status` is. The act holds the
//! base's integration lease for the whole run, observes the forge afresh and records every
//! step on the trail before it reaches the remote, exactly as [`super::repair::apply`] does.

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::drain::{event, recorded, unless_held, DrainStepOutcome, IntegrationAction, Integrator};
use super::repair::{self, RepairDecision, RepairRefusal, RepairTarget};
use super::{IntegrationQueue, PullRequestAssessment, PullRequestDisposition};

/// How many pull requests one run repairs when the caller names no bound: each costs a derive,
/// and one derive runs at a time on a machine.
pub const DEFAULT_MAX: usize = 3;

/// The label an authored conflict is given: the owner's to settle.
pub const AUTHORED_CONFLICT_LABEL: &str = "conflict:authored";

/// The rescue ref of `pr` at `head`, written before its branch is pushed to.
///
/// ```text
/// use crate::integration::lane::rescue_ref;
/// assert_eq!(rescue_ref(3360, "abc"), "refs/rescue/repair-lane/pr-3360/abc");
/// ```
pub fn rescue_ref(pr: u64, head: &str) -> String {
    format!("refs/rescue/repair-lane/pr-{pr}/{head}")
}

/// The line a comment to the owner carries, so a run finds whether this head was told.
///
/// ```text
/// use crate::integration::lane::told_marker;
/// assert_eq!(told_marker("abc"), "<!-- majordomus-repair-lane head=abc -->");
/// ```
pub fn told_marker(head: &str) -> String {
    format!("<!-- majordomus-repair-lane head={head} -->")
}

/// What the owner of an authored conflict is told: the paths, what the lane did not do, and
/// what they do.
pub fn owner_comment(
    a: &PullRequestAssessment,
    base: &str,
    master: &str,
    paths: &[String],
) -> String {
    let mut body = format!(
        "{}\nThe repair lane did not bring `{base}` into this branch: merging `{base}` {} into head {} conflicts on {} authored file(s), which only the owner can settle:\n\n",
        told_marker(&a.evaluated_against.head_sha),
        short(master),
        short(&a.evaluated_against.head_sha),
        paths.len()
    );
    for p in paths {
        body.push_str(&format!("- `{p}`\n"));
    }
    body.push_str(&format!(
        "\nMerge `{base}` in locally with the derived driver configured (`just derive-merge-driver`), settle these files, run `scripts/derive`, commit and push. Once the head moves the lane decides again; the `{AUTHORED_CONFLICT_LABEL}` label is this note's, and the owner removes it.\n\n---\n_Posted by the repair lane (`majordomus prs repair --lane`, I4998)._\n"
    ));
    body
}

/// What runs the lane's own commands: `program args`, its standard output, or the refusal in
/// its own words. The integrator wires `gh` and `git` to it; a test wires a script.
pub type Runner<'r> = dyn FnMut(&str, &[&str]) -> Result<String, String> + 'r;

/// Push the head `a` was decided on to origin as its [`rescue_ref`] and read it back with
/// `run` (`git`): the ref, once origin serves exactly that head. Never a moved ref: a rescue
/// of the same head that exists already is that head, and pushing it again changes nothing.
pub fn push_rescue(run: &mut Runner, a: &PullRequestAssessment) -> Result<String, String> {
    let head = &a.evaluated_against.head_sha;
    let name = rescue_ref(a.number, head);
    run("git", &["push", "origin", &format!("{head}:{name}")])?;
    let listed = run("git", &["ls-remote", "origin", &name])?;
    match listed.split_whitespace().next() {
        Some(sha) if sha == head => Ok(name),
        other => Err(format!(
            "origin serves {} at {name}, not {head}",
            other.unwrap_or("nothing")
        )),
    }
}

/// Label `a` with `label` and post `body` on it with `run` (`gh`), unless a comment already
/// carries this head's [`told_marker`]: `true` when told now, `false` when told before.
pub fn tell(
    run: &mut Runner<'_>,
    a: &PullRequestAssessment,
    label: &str,
    body: &str,
) -> Result<bool, String> {
    let n = a.number;
    let comments = run(
        "gh",
        &[
            "api",
            &format!("repos/{{owner}}/{{repo}}/issues/{n}/comments?per_page=100"),
            "--paginate",
            "--jq",
            ".[].body",
        ],
    )?;
    if comments.contains(&told_marker(&a.evaluated_against.head_sha)) {
        return Ok(false);
    }
    run(
        "gh",
        &[
            "api",
            "-X",
            "POST",
            &format!("repos/{{owner}}/{{repo}}/issues/{n}/labels"),
            "-f",
            &format!("labels[]={label}"),
        ],
    )?;
    run(
        "gh",
        &[
            "api",
            "-X",
            "POST",
            &format!("repos/{{owner}}/{{repo}}/issues/{n}/comments"),
            "-f",
            &format!("body={body}"),
        ],
    )?;
    Ok(true)
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(11)]
}

/// What the lane did, or would do, with one pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "action")]
pub enum LaneAction {
    /// Dry run: it would be brought current.
    WouldRepair,
    /// Brought current: rescued, merged, derived and pushed.
    Repaired {
        /// The rescue ref written and proven first.
        rescue: String,
        /// The head pushed.
        head_after: String,
    },
    /// Eligible, but past this run's bound: the next run takes it.
    Deferred,
    /// Eligible, but another session holds its branch: not touched.
    Held {
        /// Who holds it, in the mesh's words.
        by: String,
    },
    /// A draft: its author is still pushing to it.
    Draft,
    /// Dry run: an authored conflict whose owner would be told.
    WouldTellOwner {
        /// The conflicting authored paths.
        paths: Vec<String>,
    },
    /// An authored conflict: labelled, and its owner told which paths conflict.
    OwnerTold {
        /// The conflicting authored paths.
        paths: Vec<String>,
    },
    /// An authored conflict whose owner was told at this head already.
    OwnerAlreadyTold {
        /// The conflicting authored paths.
        paths: Vec<String>,
    },
    /// Nothing to bring in.
    Nothing {
        /// Why.
        why: String,
    },
    /// Refused, and why.
    Refused {
        /// Why.
        refusal: RepairRefusal,
    },
}

/// One pull request of a lane run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LaneEntry {
    /// The pull request.
    pub pr: u64,
    /// Its head branch.
    pub branch: String,
    /// The head the decision was taken against.
    pub head_sha: String,
    /// What was done.
    #[serde(flatten)]
    pub action: LaneAction,
}

/// The answer of one `prs repair --lane`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LaneReport {
    /// Whether nothing was allowed to change.
    pub dry_run: bool,
    /// The integration base.
    pub base: String,
    /// The master commit the decisions were taken against.
    pub master_sha: String,
    /// When the forge was observed.
    pub observed_at: String,
    /// The most pull requests one run repairs.
    pub max: usize,
    /// Every open pull request, in the queue's rank order, with what the lane did.
    pub entries: Vec<LaneEntry>,
    /// What the observation cannot vouch for.
    #[serde(default)]
    pub diagnostics: Vec<String>,
}

impl LaneReport {
    /// How many entries took `pred`.
    pub fn count(&self, pred: impl Fn(&LaneAction) -> bool) -> usize {
        self.entries.iter().filter(|e| pred(&e.action)).count()
    }
}

/// The lane's word on one assessment before anything is done.
fn intended(queue: &IntegrationQueue, a: &PullRequestAssessment) -> LaneAction {
    if a.disposition == PullRequestDisposition::Draft {
        return LaneAction::Draft;
    }
    match repair::decide(queue, &RepairTarget::Number(a.number)) {
        RepairDecision::Eligible(_) => LaneAction::WouldRepair,
        RepairDecision::Nothing(_, why) => LaneAction::Nothing { why },
        RepairDecision::Refused(_, RepairRefusal::AuthoredConflict { paths }) => {
            LaneAction::WouldTellOwner { paths }
        }
        RepairDecision::Refused(_, refusal) => LaneAction::Refused { refusal },
    }
}

/// The plan over a queue already built: every pull request in rank order with what the lane
/// would do, the eligible past `max` deferred. Pure.
pub fn dry_run(queue: &IntegrationQueue, max: usize) -> LaneReport {
    let mut eligible = 0;
    let entries = queue
        .assessments
        .iter()
        .map(|a| {
            let mut action = intended(queue, a);
            if action == LaneAction::WouldRepair {
                eligible += 1;
                if eligible > max {
                    action = LaneAction::Deferred;
                }
            }
            entry(a, action)
        })
        .collect();
    LaneReport {
        dry_run: true,
        base: queue.base.clone(),
        master_sha: queue.master_sha.clone(),
        observed_at: queue.observed_at.clone(),
        max,
        entries,
        diagnostics: queue.diagnostics.clone(),
    }
}

fn entry(a: &PullRequestAssessment, action: LaneAction) -> LaneEntry {
    LaneEntry {
        pr: a.number,
        branch: a.head_ref.clone(),
        head_sha: a.evaluated_against.head_sha.clone(),
        action,
    }
}

/// The dry run of this checkout, from the last recorded observation: no network, no lease,
/// nothing written.
pub fn plan(root: &Path, max: usize) -> Result<LaneReport, String> {
    Ok(dry_run(&super::queue_of(root)?, max))
}

/// The act. The caller holds the base's integration lease for the whole call. The forge is
/// observed afresh, every pull request decided on that observation in rank order, and each
/// eligible one, up to `max`, is held, rescued and repaired; each authored conflict is told.
/// `Err` when the forge could not be observed, the trail refused a line, or the lease was lost.
pub fn apply(
    root: &Path,
    integrator: &mut dyn Integrator,
    max: usize,
) -> Result<LaneReport, String> {
    let queue = integrator.observe()?;
    let mut report = dry_run(&queue, max);
    report.dry_run = false;
    for (i, a) in queue.assessments.iter().enumerate() {
        let action = match report.entries[i].action.clone() {
            LaneAction::WouldRepair => repair_one(root, integrator, &queue, a)?,
            LaneAction::WouldTellOwner { paths } => tell_one(root, integrator, &queue, a, paths)?,
            other => other,
        };
        report.entries[i].action = action;
    }
    Ok(report)
}

/// Hold, rescue and repair one eligible pull request.
fn repair_one(
    root: &Path,
    integrator: &mut dyn Integrator,
    queue: &IntegrationQueue,
    a: &PullRequestAssessment,
) -> Result<LaneAction, String> {
    // held for the whole act, released when dropped
    let _hold = match integrator.hold_branch(&a.head_ref) {
        Ok(hold) => hold,
        Err(by) => {
            recorded(
                root,
                integrator,
                event(
                    IntegrationAction::RepairRefused,
                    Some(a),
                    format!("the repair lane left it: its branch is held: {by}"),
                ),
            )?;
            return Ok(LaneAction::Held { by });
        }
    };
    recorded(
        root,
        integrator,
        event(
            IntegrationAction::RepairSelected,
            Some(a),
            "chosen by the repair lane, in the queue's rank order",
        )
        .with_evidence(a),
    )?;
    if let Some(DrainStepOutcome::LeaseLost { reason, .. }) =
        unless_held(root, integrator, a, "repairing")?
    {
        return Err(format!(
            "the repair lane stopped at #{}: the integration lease was lost: {reason}",
            a.number
        ));
    }
    // the head as it was, on origin, before anything is pushed to its branch
    let rescue = match integrator.rescue(a) {
        Ok(rescue) => rescue,
        Err(reason) => {
            return refused(
                root,
                integrator,
                a,
                format!("no rescue ref could be proven, so nothing was pushed: {reason}"),
            )
        }
    };
    recorded(
        root,
        integrator,
        event(
            IntegrationAction::RepairAttempted,
            Some(a),
            format!(
                "master {} into {}, pushed leased on {}; rescued at {rescue}",
                queue.master_sha, a.head_ref, a.evaluated_against.head_sha
            ),
        ),
    )?;
    match integrator.refresh_branch(a, &queue.base) {
        Ok(head_after) => {
            let mut e = event(
                IntegrationAction::Repaired,
                Some(a),
                format!("new head {head_after}; rescued at {rescue}"),
            );
            e.master_after = Some(queue.master_sha.clone());
            e.head_after = Some(head_after.clone());
            recorded(root, integrator, e)?;
            Ok(LaneAction::Repaired { rescue, head_after })
        }
        Err(reason) => refused(root, integrator, a, reason),
    }
}

/// A refused act: recorded with its class, and reported.
fn refused(
    root: &Path,
    integrator: &mut dyn Integrator,
    a: &PullRequestAssessment,
    reason: String,
) -> Result<LaneAction, String> {
    let refusal = RepairRefusal::ActFailed {
        class: super::drain::FailureClass::of_refresh_failure(&reason),
        reason,
    };
    let mut e = event(
        IntegrationAction::RepairRefused,
        Some(a),
        refusal.to_string(),
    );
    e.class = Some(refusal.class());
    recorded(root, integrator, e)?;
    Ok(LaneAction::Refused { refusal })
}

/// Label an authored conflict and tell its owner which paths conflict, once per head.
fn tell_one(
    root: &Path,
    integrator: &mut dyn Integrator,
    queue: &IntegrationQueue,
    a: &PullRequestAssessment,
    paths: Vec<String>,
) -> Result<LaneAction, String> {
    let body = owner_comment(a, &queue.base, &queue.master_sha, &paths);
    let refusal = RepairRefusal::AuthoredConflict {
        paths: paths.clone(),
    };
    match integrator.tell_owner(a, AUTHORED_CONFLICT_LABEL, &body) {
        Ok(false) => Ok(LaneAction::OwnerAlreadyTold { paths }),
        Ok(true) => {
            let mut e = event(
                IntegrationAction::RepairRefused,
                Some(a),
                format!("{refusal}; labelled {AUTHORED_CONFLICT_LABEL} and its owner told"),
            );
            e.class = Some(refusal.class());
            recorded(root, integrator, e)?;
            Ok(LaneAction::OwnerTold { paths })
        }
        Err(reason) => {
            let mut e = event(
                IntegrationAction::RepairRefused,
                Some(a),
                format!("{refusal}; its owner could not be told: {reason}"),
            );
            e.class = Some(refusal.class());
            recorded(root, integrator, e)?;
            Ok(LaneAction::Refused { refusal })
        }
    }
}
