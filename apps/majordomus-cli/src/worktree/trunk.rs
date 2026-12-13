//! How far a checkout is from the remote trunk: the one measurement behind
//! `project.a-checkout-serves-the-current-trunk`.
//!
//! On 2026-10-16 the primary checkout of this repository was 779 commits behind
//! `origin/master`, and its shared server answered every session's plan questions from that
//! tree; the local `master`, which `worktree create` then used as a base, was as far behind.
//! Nothing said so. This module says so: the checkout's `HEAD` and the local trunk branch,
//! each counted against the remote-tracking trunk, judged against the thresholds the policy
//! declares under `checkout.trunk_distance`, and rendered by `worktree status`, by the
//! shared server's `server.status`, by the MCP `initialize` instructions and by `doctor`.
//!
//! Everything is read from git on every call and nothing is fetched: the answer is "as of
//! the last fetch", and the time of that fetch is part of it. A remote trunk that cannot be
//! named is `unmeasured`, a distance with no declared threshold is `unjudged` — neither is
//! ever reported as current, and no threshold is invented here (ADR 0167 records the
//! cooperation model that asks for an always-current checkout; this module is its
//! measurement, not its restatement).
//!
//! The measurement's life, from git's count to the word every surface shows:
//!
//! ```
//! use majordomus_cli::worktree::trunk::{judge, parse_left_right, TrunkStanding, TrunkThresholds};
//!
//! // `git rev-list --left-right --count HEAD...origin/master` on the primary of 2026-10-16
//! let d = parse_left_right("0\t779").unwrap();
//! let declared: TrunkThresholds =
//!     serde_json::from_str(r#"{"warn_behind": 50, "fail_behind": 300}"#).unwrap();
//! let standing = judge(Some(d.behind), declared);
//! assert_eq!(standing, TrunkStanding::Stale);
//! assert_eq!(standing.as_str(), "stale");
//! // nothing declared: the same distance is reported, never judged current
//! assert_eq!(judge(Some(d.behind), TrunkThresholds::default()), TrunkStanding::Unjudged);
//! ```

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::git;
use super::identity::{RepositoryIdentity, Trunk};

/// The policy key the thresholds are declared under.
pub const POLICY_KEY: &str = "checkout.trunk_distance";

/// How many commits two refs have that the other lacks.
///
/// ```
/// use majordomus_cli::worktree::trunk::Distance;
/// let d = Distance { behind: 779, ahead: 0 };
/// assert_eq!(serde_json::to_value(d).unwrap(), serde_json::json!({"behind": 779, "ahead": 0}));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Distance {
    /// Commits of the remote trunk this ref lacks.
    pub behind: u64,
    /// Commits of this ref the remote trunk lacks.
    pub ahead: u64,
}

/// The thresholds `checkout.trunk_distance` declares, in commits behind the remote trunk.
/// Absent is absent: the reader supplies no default, and a distance with nothing to judge
/// it against is reported as `unjudged`.
///
/// ```
/// use majordomus_cli::worktree::trunk::TrunkThresholds;
/// let t: TrunkThresholds = serde_json::from_str(r#"{"warn_behind": 50, "fail_behind": 300}"#).unwrap();
/// assert_eq!((t.warn_behind, t.fail_behind), (Some(50), Some(300)));
/// assert_eq!(TrunkThresholds::default().warn_behind, None, "absent is not a default");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct TrunkThresholds {
    /// At or past this many commits behind, the checkout is `lagging`: a warning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warn_behind: Option<u64>,
    /// At or past this many commits behind, the checkout is `stale`: a failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fail_behind: Option<u64>,
}

impl TrunkThresholds {
    /// The thresholds the policy of the repository holding `root` declares; none when it
    /// declares none or cannot be read.
    ///
    /// ```
    /// use majordomus_cli::worktree::trunk::TrunkThresholds;
    ///
    /// // a directory no repository holds declares nothing, and nothing is invented for it
    /// let away = std::env::temp_dir().join(format!("mj-no-repo-{}", std::process::id()));
    /// std::fs::create_dir_all(&away).unwrap();
    /// assert_eq!(TrunkThresholds::declared_at(&away), TrunkThresholds::default());
    /// std::fs::remove_dir_all(&away).unwrap();
    /// ```
    pub fn declared_at(root: &Path) -> Self {
        checkout_policy_at(root)
            .and_then(|c| c.trunk_distance)
            .unwrap_or_default()
    }

    fn is_declared(&self) -> bool {
        self.warn_behind.is_some() || self.fail_behind.is_some()
    }
}

/// The `checkout:` section the policy of the repository holding `root` declares, or `None`
/// when no repository holds it or its policy cannot be read. The one discovery of this
/// module: every declaration a checkout given by its path makes is read through it.
fn checkout_policy_at(root: &Path) -> Option<crate::policy::CheckoutPolicy> {
    crate::repository::Repository::discover(root)
        .ok()
        .and_then(|r| crate::policy::LoadedPolicy::load(&r).ok())
        .map(|p| p.policy.checkout)
}

/// Where a checkout stands against the remote trunk.
///
/// ```
/// use majordomus_cli::worktree::trunk::TrunkStanding;
/// let s: TrunkStanding = serde_json::from_str(r#""lagging""#).unwrap();
/// assert_eq!(s, TrunkStanding::Lagging);
/// assert_eq!(serde_json::to_value(TrunkStanding::Unmeasured).unwrap(), "unmeasured");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrunkStanding {
    /// Behind by less than the warn threshold, or not behind at all.
    Current,
    /// At or past the warn threshold: what it serves is old enough to mislead.
    Lagging,
    /// At or past the fail threshold: what it serves is the wrong tree.
    Stale,
    /// Behind, and the policy declares no threshold to judge the distance by.
    Unjudged,
    /// The distance could not be measured: no trunk, no remote-tracking trunk, no `HEAD`.
    Unmeasured,
}

impl TrunkStanding {
    /// The word the JSON answer carries.
    ///
    /// ```
    /// use majordomus_cli::worktree::trunk::TrunkStanding;
    /// for s in [TrunkStanding::Current, TrunkStanding::Lagging, TrunkStanding::Stale,
    ///           TrunkStanding::Unjudged, TrunkStanding::Unmeasured] {
    ///     assert_eq!(serde_json::to_value(s).unwrap(), s.as_str());
    /// }
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            TrunkStanding::Current => "current",
            TrunkStanding::Lagging => "lagging",
            TrunkStanding::Stale => "stale",
            TrunkStanding::Unjudged => "unjudged",
            TrunkStanding::Unmeasured => "unmeasured",
        }
    }
}

/// Judge a distance behind the remote trunk against the declared thresholds. Pure: every
/// branch of the decision is a test.
///
/// ```
/// use majordomus_cli::worktree::trunk::{judge, TrunkStanding, TrunkThresholds};
/// let t = TrunkThresholds { warn_behind: Some(50), fail_behind: Some(300) };
/// assert_eq!(judge(None, t), TrunkStanding::Unmeasured);
/// assert_eq!(judge(Some(0), t), TrunkStanding::Current);
/// assert_eq!(judge(Some(49), t), TrunkStanding::Current);
/// assert_eq!(judge(Some(50), t), TrunkStanding::Lagging);
/// assert_eq!(judge(Some(779), t), TrunkStanding::Stale);
/// // nothing declared: zero is current, anything else has nothing to be judged by
/// assert_eq!(judge(Some(0), TrunkThresholds::default()), TrunkStanding::Current);
/// assert_eq!(judge(Some(3), TrunkThresholds::default()), TrunkStanding::Unjudged);
/// ```
pub fn judge(behind: Option<u64>, thresholds: TrunkThresholds) -> TrunkStanding {
    let Some(behind) = behind else {
        return TrunkStanding::Unmeasured;
    };
    if behind == 0 {
        return TrunkStanding::Current;
    }
    if !thresholds.is_declared() {
        return TrunkStanding::Unjudged;
    }
    if thresholds.fail_behind.is_some_and(|f| behind >= f) {
        TrunkStanding::Stale
    } else if thresholds.warn_behind.is_some_and(|w| behind >= w) {
        TrunkStanding::Lagging
    } else {
        TrunkStanding::Current
    }
}

/// A checkout's distance from the remote trunk, judged.
///
/// ```
/// use majordomus_cli::worktree::trunk::{Distance, TrunkDistance, TrunkStanding};
/// let d: TrunkDistance = serde_json::from_value(serde_json::json!({
///     "standing": "stale", "local_trunk_standing": "stale",
///     "worktree": "/repo", "on_trunk": true,
///     "checkout": {"behind": 779, "ahead": 0},
///     "thresholds": {"warn_behind": 50, "fail_behind": 300},
///     "message": "779 commits behind origin/master",
/// })).unwrap();
/// assert_eq!(d.standing, TrunkStanding::Stale);
/// assert_eq!(d.checkout, Some(Distance { behind: 779, ahead: 0 }));
/// // what is absent stays absent in the answer
/// assert!(serde_json::to_value(&d).unwrap().get("remedy").is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrunkDistance {
    /// Where the checkout stands: its `HEAD` — with the commit a merge in progress brings
    /// in — judged against the thresholds. This is what its server serves.
    pub standing: TrunkStanding,
    /// Where the local trunk branch stands, judged the same way: what a branch made from it
    /// starts from. The same as `standing` when the checkout holds the trunk.
    pub local_trunk_standing: TrunkStanding,
    /// The work tree measured.
    pub worktree: String,
    /// The work tree holds the trunk branch itself.
    pub on_trunk: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// The trunk branch, short.
    pub trunk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// The remote-tracking trunk counted against (`origin/master`).
    pub remote_trunk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// The commit the remote-tracking trunk names.
    pub remote_head: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// The checkout's `HEAD` against the remote trunk. While a merge is in progress, the
    /// commits it brings in count as present: the commit being made will hold them, so the
    /// merge that brings a checkout current is never judged by the tree it is replacing.
    pub checkout: Option<Distance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// The local trunk branch against the remote trunk: what a branch made from the local
    /// trunk starts from.
    pub local_trunk: Option<Distance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// When the repository last fetched (the time of `FETCH_HEAD`), RFC 3339: the moment
    /// this answer is true as of. Absent when it never fetched.
    pub fetched_at: Option<String>,
    /// The thresholds judged against, as `checkout.trunk_distance` declares them.
    pub thresholds: TrunkThresholds,
    /// What the standing means here, in one line.
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// The commands that bring the checkout and the local trunk current, when either is
    /// behind. Suggested, never run.
    pub remedy: Option<String>,
}

impl TrunkDistance {
    fn unmeasured(worktree: &Path, trunk: Option<String>, why: String) -> Self {
        TrunkDistance {
            standing: TrunkStanding::Unmeasured,
            local_trunk_standing: TrunkStanding::Unmeasured,
            worktree: worktree.display().to_string(),
            on_trunk: false,
            trunk,
            remote_trunk: None,
            remote_head: None,
            checkout: None,
            local_trunk: None,
            fetched_at: None,
            thresholds: TrunkThresholds::default(),
            message: why,
            remedy: None,
        }
    }
}

/// The remote-tracking ref of the trunk, short (`origin/master`): the trunk's configured
/// upstream, else the remote whose `HEAD` names the trunk, else the first remote that has
/// a branch of the trunk's name. `None` when no remote carries it.
///
/// ```
/// use majordomus_cli::worktree::trunk::remote_trunk_of;
/// use std::{path::Path, process::Command};
/// let git = |dir: &Path, args: &[&str]| assert!(Command::new("git").current_dir(dir).args(args)
///     .env("GIT_AUTHOR_NAME", "a").env("GIT_AUTHOR_EMAIL", "a@b.c")
///     .env("GIT_COMMITTER_NAME", "a").env("GIT_COMMITTER_EMAIL", "a@b.c")
///     .status().unwrap().success());
/// // a clone one commit behind its origin, as of its last fetch
/// let base = std::env::temp_dir().join(format!("mj-remote-trunk-of-{}", std::process::id()));
/// let (up, co) = (base.join("up"), base.join("co"));
/// std::fs::create_dir_all(&up).unwrap();
/// git(&up, &["init", "-q", "-b", "master"]);
/// git(&up, &["commit", "-q", "--allow-empty", "-m", "base"]);
/// git(&base, &["clone", "-q", "up", "co"]);
/// git(&up, &["commit", "-q", "--allow-empty", "-m", "ahead"]);
/// git(&co, &["fetch", "-q"]);
///
/// assert_eq!(remote_trunk_of(&co, "master").as_deref(), Some("origin/master"));
/// // the upstream itself has no remote that carries its trunk
/// assert_eq!(remote_trunk_of(&up, "master"), None);
/// std::fs::remove_dir_all(&base).unwrap();
/// ```
pub fn remote_trunk_of(cwd: &Path, trunk: &str) -> Option<String> {
    // `for-each-ref`, not `rev-parse refs/heads/<trunk>@{upstream}`: git refuses a full ref
    // name before `@{upstream}` ("no such branch"), so that form never named an upstream,
    // and a bare `<trunk>@{upstream}` would read a tag of the trunk's name first. An empty
    // answer is a branch with no upstream, or no such branch.
    let upstream = answer(
        cwd,
        &[
            "for-each-ref",
            "--format=%(upstream)",
            &format!("refs/heads/{trunk}"),
        ],
    )
    .and_then(|t| t.strip_prefix("refs/remotes/").map(str::to_string));
    if upstream.is_some() {
        return upstream;
    }
    let remotes = answer(cwd, &["remote"]).unwrap_or_default();
    let remotes: Vec<&str> = remotes
        .lines()
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .collect();
    for remote in &remotes {
        let head = answer(
            cwd,
            &["symbolic-ref", "-q", &format!("refs/remotes/{remote}/HEAD")],
        );
        if head == Some(format!("refs/remotes/{remote}/{trunk}")) {
            return Some(format!("{remote}/{trunk}"));
        }
    }
    remotes
        .iter()
        .map(|r| format!("{r}/{trunk}"))
        .find(|r| git::rev_exists(cwd, &format!("refs/remotes/{r}")).unwrap_or(false))
}

/// What git printed for `args`, when it ran and succeeded; nothing when it could not run,
/// refused, or printed what is not text. Each reading here treats those alike: as no answer.
fn answer(cwd: &Path, args: &[&str]) -> Option<String> {
    git::try_run(cwd, args)
        .ok()
        .filter(|o| o.status == Some(0))
        .and_then(|o| o.text().ok())
}

/// How far the commits `revs` hold are from `remote_trunk`: the trunk's commits none of
/// them reaches (behind), and the first one's commits the trunk lacks (ahead).
///
/// ```
/// use majordomus_cli::worktree::trunk::{distance, Distance};
/// use std::{path::Path, process::Command};
/// let git = |dir: &Path, args: &[&str]| assert!(Command::new("git").current_dir(dir).args(args)
///     .env("GIT_AUTHOR_NAME", "a").env("GIT_AUTHOR_EMAIL", "a@b.c")
///     .env("GIT_COMMITTER_NAME", "a").env("GIT_COMMITTER_EMAIL", "a@b.c")
///     .status().unwrap().success());
/// // a clone one commit behind its origin, as of its last fetch
/// let base = std::env::temp_dir().join(format!("mj-distance-{}", std::process::id()));
/// let (up, co) = (base.join("up"), base.join("co"));
/// std::fs::create_dir_all(&up).unwrap();
/// git(&up, &["init", "-q", "-b", "master"]);
/// git(&up, &["commit", "-q", "--allow-empty", "-m", "base"]);
/// git(&base, &["clone", "-q", "up", "co"]);
/// git(&up, &["commit", "-q", "--allow-empty", "-m", "ahead"]);
/// git(&co, &["fetch", "-q"]);
///
/// assert_eq!(distance(&co, &["HEAD"], "origin/master"), Some(Distance { behind: 1, ahead: 0 }));
/// assert_eq!(distance(&co, &["HEAD"], "origin/no-such-branch"), None);
/// std::fs::remove_dir_all(&base).unwrap();
/// ```
pub fn distance(cwd: &Path, revs: &[&str], remote_trunk: &str) -> Option<Distance> {
    let remote = format!("refs/remotes/{remote_trunk}");
    let count =
        |args: Vec<&str>| -> Option<u64> { answer(cwd, &args).and_then(|t| t.trim().parse().ok()) };
    let first = *revs.first()?;
    let mut behind = vec!["rev-list", "--count", remote.as_str(), "--not"];
    behind.extend_from_slice(revs);
    let behind = count(behind)?;
    let ahead = count(vec!["rev-list", "--count", first, "--not", remote.as_str()])?;
    Some(Distance { behind, ahead })
}

/// Read `rev-list --left-right --count` output: the left side is ahead, the right behind.
///
/// ```
/// use majordomus_cli::worktree::trunk::{parse_left_right, Distance};
/// assert_eq!(parse_left_right("2\t779"), Some(Distance { ahead: 2, behind: 779 }));
/// assert_eq!(parse_left_right("nonsense"), None);
/// ```
pub fn parse_left_right(text: &str) -> Option<Distance> {
    let mut it = text.split_whitespace().map(str::parse::<u64>);
    let ahead = it.next()?.ok()?;
    let behind = it.next()?.ok()?;
    Some(Distance { behind, ahead })
}

/// When the repository last fetched: the modification time of `FETCH_HEAD` in its common
/// git directory.
fn fetched_at(identity: &RepositoryIdentity) -> Option<String> {
    let modified = std::fs::metadata(identity.git_common_dir().path.join("FETCH_HEAD"))
        .and_then(|m| m.modified())
        .ok()?;
    Some(crate::peers::rfc3339(modified))
}

/// Measure the work tree `worktree` of a discovered repository against the remote trunk,
/// judged by `thresholds`. Never fetches and writes nothing.
///
/// ```
/// use majordomus_cli::worktree::RepositoryIdentity;
/// use majordomus_cli::worktree::trunk::{measure, Distance, TrunkStanding, TrunkThresholds};
/// use std::{path::Path, process::Command};
/// let git = |dir: &Path, args: &[&str]| assert!(Command::new("git").current_dir(dir).args(args)
///     .env("GIT_AUTHOR_NAME", "a").env("GIT_AUTHOR_EMAIL", "a@b.c")
///     .env("GIT_COMMITTER_NAME", "a").env("GIT_COMMITTER_EMAIL", "a@b.c")
///     .status().unwrap().success());
/// // a clone one commit behind its origin, as of its last fetch
/// let base = std::env::temp_dir().join(format!("mj-measure-{}", std::process::id()));
/// let (up, co) = (base.join("up"), base.join("co"));
/// std::fs::create_dir_all(&up).unwrap();
/// git(&up, &["init", "-q", "-b", "master"]);
/// git(&up, &["commit", "-q", "--allow-empty", "-m", "base"]);
/// git(&base, &["clone", "-q", "up", "co"]);
/// git(&up, &["commit", "-q", "--allow-empty", "-m", "ahead"]);
/// git(&co, &["fetch", "-q"]);
///
/// let identity = RepositoryIdentity::discover(&co).unwrap();
/// let worktree = identity.current_worktree().path.clone();
/// let d = measure(&identity, &worktree, TrunkThresholds { warn_behind: Some(1), fail_behind: None });
/// assert_eq!(d.standing, TrunkStanding::Lagging);
/// assert_eq!(d.checkout, Some(Distance { behind: 1, ahead: 0 }));
/// assert!(d.remedy.is_some(), "a checkout behind is told how to come current");
/// std::fs::remove_dir_all(&base).unwrap();
/// ```
pub fn measure(
    identity: &RepositoryIdentity,
    worktree: &Path,
    thresholds: TrunkThresholds,
) -> TrunkDistance {
    let trunk: &Trunk = identity.trunk();
    let Some(name) = trunk.branch.clone() else {
        return TrunkDistance::unmeasured(
            worktree,
            None,
            "the trunk could not be determined, so no distance from it can be measured".into(),
        );
    };
    let Some(remote_trunk) = remote_trunk_of(worktree, &name) else {
        return TrunkDistance::unmeasured(
            worktree,
            Some(name.clone()),
            format!("no remote-tracking branch carries the trunk {name}, so this checkout's distance from it cannot be measured (git fetch <remote>)"),
        );
    };
    let remote_head = git::try_run(
        worktree,
        &[
            "rev-parse",
            "--verify",
            "-q",
            &format!("refs/remotes/{remote_trunk}"),
        ],
    )
    .ok()
    .filter(|o| o.status == Some(0))
    .and_then(|o| o.text().ok());
    let merging = git::rev_exists(worktree, "MERGE_HEAD").unwrap_or(false);
    let checkout = git::head_of(worktree).ok().flatten().and_then(|_| {
        let revs: &[&str] = if merging {
            &["HEAD", "MERGE_HEAD"]
        } else {
            &["HEAD"]
        };
        distance(worktree, revs, &remote_trunk)
    });
    let local_ref = format!("refs/heads/{name}");
    let local_trunk = git::branch_exists(worktree, &name)
        .unwrap_or(false)
        .then(|| distance(worktree, &[local_ref.as_str()], &remote_trunk))
        .flatten();
    let on_trunk = git::branch_of(worktree).ok().flatten().as_deref() == Some(name.as_str());
    let mut d = TrunkDistance {
        standing: judge(checkout.map(|c| c.behind), thresholds),
        local_trunk_standing: judge(local_trunk.map(|l| l.behind), thresholds),
        worktree: worktree.display().to_string(),
        on_trunk,
        trunk: Some(name.clone()),
        remote_trunk: Some(remote_trunk.clone()),
        remote_head,
        checkout,
        local_trunk,
        fetched_at: fetched_at(identity),
        thresholds,
        message: String::new(),
        remedy: None,
    };
    d.message = message_of(&d, &name, &remote_trunk);
    d.remedy = remedy_of(identity, &d, worktree, &name, &remote_trunk);
    d
}

/// Measure the checkout holding `path` with the thresholds its own policy declares. A path
/// git cannot place in a repository is `unmeasured`, with git's reason.
///
/// ```
/// use majordomus_cli::worktree::trunk::{measure_checkout, TrunkStanding};
/// use std::{path::Path, process::Command};
/// let git = |dir: &Path, args: &[&str]| assert!(Command::new("git").current_dir(dir).args(args)
///     .env("GIT_AUTHOR_NAME", "a").env("GIT_AUTHOR_EMAIL", "a@b.c")
///     .env("GIT_COMMITTER_NAME", "a").env("GIT_COMMITTER_EMAIL", "a@b.c")
///     .status().unwrap().success());
/// // a clone one commit behind its origin, as of its last fetch
/// let base = std::env::temp_dir().join(format!("mj-measure-checkout-{}", std::process::id()));
/// let (up, co) = (base.join("up"), base.join("co"));
/// std::fs::create_dir_all(&up).unwrap();
/// git(&up, &["init", "-q", "-b", "master"]);
/// git(&up, &["commit", "-q", "--allow-empty", "-m", "base"]);
/// git(&base, &["clone", "-q", "up", "co"]);
/// git(&up, &["commit", "-q", "--allow-empty", "-m", "ahead"]);
/// git(&co, &["fetch", "-q"]);
///
/// // its policy declares no thresholds: one commit behind is reported, and not judged
/// assert_eq!(measure_checkout(&co).standing, TrunkStanding::Unjudged);
/// // a path no repository holds is unmeasured, never current
/// assert_eq!(measure_checkout(&base).standing, TrunkStanding::Unmeasured);
/// std::fs::remove_dir_all(&base).unwrap();
/// ```
pub fn measure_checkout(path: &Path) -> TrunkDistance {
    match RepositoryIdentity::discover(path) {
        Ok(identity) => {
            let worktree = identity.current_worktree().path.clone();
            measure(
                &identity,
                &worktree,
                TrunkThresholds::declared_at(&worktree),
            )
        }
        Err(e) => TrunkDistance::unmeasured(path, None, e.to_string()),
    }
}

fn message_of(d: &TrunkDistance, trunk: &str, remote_trunk: &str) -> String {
    let mut parts = Vec::new();
    match d.checkout {
        Some(c) => parts.push(format!(
            "this checkout is {} commit(s) behind and {} ahead of {remote_trunk}",
            c.behind, c.ahead
        )),
        None => parts.push("this checkout's HEAD names no commit".into()),
    }
    if let Some(l) = d.local_trunk.filter(|_| !d.on_trunk) {
        parts.push(format!(
            "the local {trunk} is {} behind and {} ahead ({})",
            l.behind,
            l.ahead,
            d.local_trunk_standing.as_str()
        ));
    }
    let judged = match d.standing {
        TrunkStanding::Current => "current".to_string(),
        TrunkStanding::Lagging => format!(
            "lagging: at or past {POLICY_KEY}.warn_behind {}",
            d.thresholds.warn_behind.unwrap_or_default()
        ),
        TrunkStanding::Stale => format!(
            "stale: at or past {POLICY_KEY}.fail_behind {}, so what it serves is not the trunk",
            d.thresholds.fail_behind.unwrap_or_default()
        ),
        TrunkStanding::Unjudged => format!("unjudged: the policy declares no {POLICY_KEY}"),
        TrunkStanding::Unmeasured => "unmeasured".to_string(),
    };
    let since = match &d.fetched_at {
        Some(t) => format!("as of the last fetch at {t}"),
        None => "the repository has never fetched".into(),
    };
    format!("{}; {judged} ({since})", parts.join("; "))
}

fn remedy_of(
    identity: &RepositoryIdentity,
    d: &TrunkDistance,
    worktree: &Path,
    trunk: &str,
    remote_trunk: &str,
) -> Option<String> {
    let mut steps = Vec::new();
    let here = worktree.display();
    let on_trunk = d.on_trunk;
    if d.checkout.is_some_and(|c| c.behind > 0) {
        steps.push(if on_trunk {
            format!("git -C {here} merge --ff-only {remote_trunk}")
        } else {
            format!("git -C {here} merge {remote_trunk}")
        });
    }
    if !on_trunk && d.local_trunk.is_some_and(|l| l.behind > 0) {
        steps.push(match identity.record_of_branch(trunk) {
            Some(r) => format!("git -C {} merge --ff-only {remote_trunk}", r.path.display()),
            None => format!("git -C {here} fetch . refs/remotes/{remote_trunk}:refs/heads/{trunk}"),
        });
    }
    if steps.is_empty() {
        None
    } else {
        // uncommitted work first: a fast-forward over a dirty tree refuses, and nothing here
        // decides what to do with somebody's changes
        Some(format!(
            "git fetch; commit or rescue uncommitted work, then: {}",
            steps.join("; ")
        ))
    }
}

/// The command that fast-forwards an eligible checkout: what an offer names (I4418).
pub(crate) const FAST_FORWARD_COMMAND: &str = "majordomus serve ensure --fast-forward";

/// Why the checkout measured as `d` may not be fast-forwarded to its remote trunk, or
/// `None` when it may: it holds the trunk branch, is strictly behind the remote-tracking
/// trunk as last fetched (behind > 0, ahead 0), has no staged or modified tracked file, no
/// merge, rebase, cherry-pick, revert or bisect in progress, and no `index.lock`. A
/// fast-forward of such a checkout loses nothing (I4418); anything else is never moved, and
/// the answer names the first condition that held it.
pub(crate) fn fast_forward_refusal(worktree: &Path, d: &TrunkDistance) -> Option<String> {
    let (Some(remote), Some(c)) = (d.remote_trunk.as_deref(), d.checkout) else {
        return Some(format!("no remote trunk: {}", d.message));
    };
    if !d.on_trunk {
        let trunk = d.trunk.as_deref().unwrap_or("the trunk");
        return Some(format!(
            "not the trunk branch: this checkout's HEAD is not {trunk}"
        ));
    }
    if c.ahead > 0 {
        return Some(format!(
            "ahead of the remote trunk: {} commit(s) here are not on {remote}",
            c.ahead
        ));
    }
    if c.behind == 0 {
        return Some(format!(
            "not behind {remote}: there is nothing to fast-forward"
        ));
    }
    if let Some(op) = operation_in_progress(worktree) {
        return Some(format!("an operation in progress: {op}"));
    }
    let status = ["status", "--porcelain", "-z", "--untracked-files=no"];
    let Some(status) = git::try_run(worktree, &status)
        .ok()
        .filter(|o| o.status == Some(0))
    else {
        return Some(
            "uncommitted tracked changes could not be ruled out: git status refused".into(),
        );
    };
    let changed = status
        .stdout
        .split(|b| *b == 0)
        .filter(|e| !e.is_empty())
        .count();
    (changed > 0)
        .then(|| format!("uncommitted tracked changes: {changed} path(s) staged or modified"))
}

/// The git operation a work tree is in the middle of, read from its own git directory:
/// a merge, rebase, cherry-pick, revert or bisect, or another git command holding the index.
fn operation_in_progress(worktree: &Path) -> Option<&'static str> {
    const MARKS: [(&str, &str); 7] = [
        (
            "index.lock",
            "index.lock exists: another git command holds the index",
        ),
        ("MERGE_HEAD", "a merge"),
        ("rebase-merge", "a rebase"),
        ("rebase-apply", "a rebase or an am"),
        ("CHERRY_PICK_HEAD", "a cherry-pick"),
        ("REVERT_HEAD", "a revert"),
        ("BISECT_LOG", "a bisect"),
    ];
    MARKS.iter().find_map(|(mark, what)| {
        let path = answer(worktree, &["rev-parse", "--git-path", *mark])?;
        let path = Path::new(&path);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            worktree.join(path)
        };
        path.exists().then_some(*what)
    })
}

/// Fast-forward the checkout at `worktree` to `refs/remotes/<remote_trunk>` as last fetched:
/// `git merge --ff-only`, nothing fetched. Answers the old and the new `HEAD`, or git's own
/// words when it refuses (an untracked file in the way, for one), and then nothing moved.
/// Ask [`fast_forward_refusal`] first: this runs whatever it is given.
pub(crate) fn fast_forward(
    worktree: &Path,
    remote_trunk: &str,
) -> std::result::Result<(String, String), String> {
    let head = || git::head_of(worktree).ok().flatten().unwrap_or_default();
    let target = format!("refs/remotes/{remote_trunk}");
    let from = head();
    let merge = ["merge", "--ff-only", "--quiet", target.as_str()];
    let out = git::try_run(worktree, &merge).map_err(|e| e.to_string())?;
    if out.status != Some(0) {
        return Err(format!(
            "git merge --ff-only {target} refused: {}",
            out.stderr
        ));
    }
    Ok((from, head()))
}

/// What the checkout's policy declares for `checkout.fast_forward`: the declared mode, and
/// `offer` when nothing is declared or the policy cannot be read.
pub(crate) fn fast_forward_declared_at(root: &Path) -> crate::policy::FastForward {
    checkout_policy_at(root)
        .map(|c| c.fast_forward_mode())
        .unwrap_or(crate::policy::FastForward::Offer)
}

/// The remedy a reader of the distance is handed: [`FAST_FORWARD_COMMAND`] when the policy
/// is not `off` and the checkout may be fast-forwarded, the measured remedy otherwise.
pub(crate) fn remedy_offered(
    worktree: &Path,
    d: &TrunkDistance,
    mode: crate::policy::FastForward,
) -> Option<String> {
    let eligible =
        mode != crate::policy::FastForward::Off && fast_forward_refusal(worktree, d).is_none();
    if eligible {
        Some(format!("{FAST_FORWARD_COMMAND} (it loses nothing)"))
    } else {
        d.remedy.clone()
    }
}

/// Old and new `HEAD` of a fast-forward `serve ensure` made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct FastForwarded {
    /// The commit `HEAD` named before.
    pub from: String,
    /// The commit it names now: the remote-tracking trunk as last fetched.
    pub to: String,
}

/// The checkout's distance to its remote trunk as `serve ensure` reports it, and what the
/// call did about it (I4418). `eligible`, `held` and `command` are absent under
/// `checkout.fast_forward: off`, which reports the distance and nothing else.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct EnsureTrunk {
    /// The judged standing, after any fast-forward this call made.
    pub standing: TrunkStanding,
    /// The remote-tracking trunk counted against.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_trunk: Option<String>,
    /// Commits of the remote trunk this checkout does not have.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub behind: Option<u64>,
    /// Commits of this checkout the remote trunk does not have.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ahead: Option<u64>,
    /// Whether the checkout could be fast-forwarded, losing nothing, when this call began.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eligible: Option<bool>,
    /// The condition that keeps it where it is, when it is not eligible.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
    /// The command that fast-forwards it, offered when it is eligible and was not moved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The fast-forward this call made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fast_forwarded: Option<FastForwarded>,
    /// Git's own words, when it refused the fast-forward; nothing moved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
    /// The measured remedy: fetch, rescue, then merge, for a checkout that is not moved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remedy: Option<String>,
    /// Whether the call asked for the fast-forward (`--fast-forward`).
    #[serde(skip)]
    pub asked: bool,
}

impl EnsureTrunk {
    /// Measure the checkout at `worktree` and, when `mode` is `apply` or `asked` is set
    /// under any mode but `off`, fast-forward it if it is eligible. Nothing is fetched.
    pub(crate) fn ensure(worktree: &Path, mode: crate::policy::FastForward, asked: bool) -> Self {
        use crate::policy::FastForward;
        let before = measure_checkout(worktree);
        let off = mode == FastForward::Off;
        let held = (!off)
            .then(|| fast_forward_refusal(worktree, &before))
            .flatten();
        let held = match (off, asked) {
            (true, true) => Some("checkout.fast_forward is off: nothing is moved".into()),
            _ => held,
        };
        let eligible = (!off).then_some(held.is_none());
        let mut fast_forwarded = None;
        let mut refused = None;
        if eligible == Some(true) && (asked || mode == FastForward::Apply) {
            let remote = before.remote_trunk.as_deref().unwrap_or_default();
            match fast_forward(worktree, remote) {
                Ok((from, to)) => fast_forwarded = Some(FastForwarded { from, to }),
                Err(why) => refused = Some(why.split_whitespace().collect::<Vec<_>>().join(" ")),
            }
        }
        let d = match fast_forwarded {
            Some(_) => measure_checkout(worktree),
            None => before,
        };
        let moved = fast_forwarded.is_some();
        EnsureTrunk {
            standing: d.standing,
            remote_trunk: d.remote_trunk.clone(),
            behind: d.checkout.map(|c| c.behind),
            ahead: d.checkout.map(|c| c.ahead),
            eligible,
            command: (eligible == Some(true) && !moved && refused.is_none())
                .then(|| FAST_FORWARD_COMMAND.to_string()),
            held,
            fast_forwarded,
            refused,
            remedy: if moved { None } else { d.remedy },
            asked,
        }
    }

    /// The clause `serve ensure` appends to its one-line answer, or `None` when there is
    /// nothing to say: a checkout at its remote trunk that this call did not move. Why a
    /// checkout was held is said only when the call asked for the fast-forward; otherwise
    /// the distance alone is named, as it is under `off`.
    pub(crate) fn phrase(&self) -> Option<String> {
        let remote = self.remote_trunk.as_deref().unwrap_or("the remote trunk");
        if let Some(f) = &self.fast_forwarded {
            return Some(format!(
                "trunk fast-forwarded {}..{} to {remote}",
                short(&f.from),
                short(&f.to)
            ));
        }
        let distance = match self.behind.filter(|b| *b > 0) {
            Some(b) => format!("trunk {b} commit(s) behind {remote}"),
            None => format!("trunk not behind {remote}"),
        };
        let remedy = self
            .remedy
            .as_deref()
            .unwrap_or("bring the checkout current");
        match (&self.command, &self.refused, &self.held) {
            (Some(c), _, _) => Some(format!(
                "{distance}: `{c}` fast-forwards it, losing nothing"
            )),
            (_, Some(why), _) => Some(format!("{distance}, the fast-forward was refused: {why}")),
            (_, _, Some(h)) if self.asked => {
                Some(format!("{distance}, not fast-forwarded ({h}): {remedy}"))
            }
            _ => self.behind.filter(|b| *b > 0).map(|_| distance),
        }
    }
}

/// The first twelve characters of a commit id, the way the answer names it in a line.
fn short(sha: &str) -> &str {
    &sha[..sha.len().min(12)]
}

/// Repositories behind their remote trunk, for the tests of every surface that renders the
/// distance: this module's, `worktree status` and `worktree trunk`, and the MCP instructions.
#[cfg(test)]
pub(crate) mod fixture {
    use std::path::Path;
    use std::process::Command;

    use crate::synthetic::SyntheticRepository;

    /// `git -C <cwd> <args>`, with an identity of its own and none of the caller's hooks or
    /// signing, refusing anything but success.
    pub(crate) fn git(cwd: &Path, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(cwd)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Put the repository at `repo`, one commit on `master`, `behind` commits behind a
    /// remote `origin` of its own as of its last fetch, `master` tracking `origin/master`.
    /// The remote lives in the directory returned; it goes when that does.
    pub(crate) fn behind_its_origin(repo: &Path, behind: usize) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let origin = dir.path().join("origin");
        let origin_arg = origin.to_str().unwrap();
        git(
            dir.path(),
            &["clone", "-q", repo.to_str().unwrap(), origin_arg],
        );
        for i in 0..behind {
            git(
                &origin,
                &["commit", "-q", "--allow-empty", "-m", &format!("u{i}")],
            );
        }
        git(repo, &["remote", "add", "origin", origin_arg]);
        git(repo, &["fetch", "-q", "origin"]);
        git(repo, &["branch", "-q", "-u", "origin/master", "master"]);
        dir
    }

    /// A repository with a Majordomus layer, `behind` commits behind its remote trunk, whose
    /// policy declares `checkout.trunk_distance` as `(warn_behind, fail_behind)`, or nothing.
    pub(crate) fn layered(
        behind: usize,
        thresholds: Option<(u64, u64)>,
    ) -> (SyntheticRepository, tempfile::TempDir) {
        let tail = match thresholds {
            Some((warn, fail)) => format!(
                "checkout:\n  trunk_distance:\n    warn_behind: {warn}\n    fail_behind: {fail}\n"
            ),
            None => String::new(),
        };
        layered_with(behind, &tail)
    }

    /// A repository with a Majordomus layer, `behind` commits behind its remote trunk, whose
    /// policy ends with `tail`.
    pub(crate) fn layered_with(
        behind: usize,
        tail: &str,
    ) -> (SyntheticRepository, tempfile::TempDir) {
        let repo = SyntheticRepository::small().unwrap();
        let policy = repo.root().join(".ai/repo/policy.yaml");
        let mut text = std::fs::read_to_string(&policy).unwrap();
        text.push_str(tail);
        std::fs::write(&policy, text).unwrap();
        git(repo.root(), &["init", "-q", "-b", "master"]);
        git(repo.root(), &["add", "-A"]);
        git(repo.root(), &["commit", "-q", "-m", "the layer"]);
        let origin = behind_its_origin(repo.root(), behind);
        (repo, origin)
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{behind_its_origin, git, layered};
    use super::*;

    /// A remote with `n` commits on its trunk, and a clone of it.
    fn remote_and_clone(n: usize) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let origin = dir.path().join("origin");
        std::fs::create_dir_all(&origin).unwrap();
        git(&origin, &["init", "-q", "-b", "master"]);
        for i in 0..n {
            git(
                &origin,
                &["commit", "-q", "--allow-empty", "-m", &format!("c{i}")],
            );
        }
        let clone = dir.path().join("clone");
        git(
            dir.path(),
            &[
                "clone",
                "-q",
                origin.to_str().unwrap(),
                clone.to_str().unwrap(),
            ],
        );
        (dir, clone)
    }

    /// The checkout and the local trunk are each counted against the remote trunk, the
    /// larger distance is judged, and the remedy fast-forwards the trunk checkout.
    #[test]
    fn a_checkout_behind_the_remote_trunk_is_measured_and_judged() {
        let (dir, clone) = remote_and_clone(1);
        let origin = dir.path().join("origin");
        for i in 0..5 {
            git(
                &origin,
                &["commit", "-q", "--allow-empty", "-m", &format!("n{i}")],
            );
        }
        git(&clone, &["fetch", "-q"]);
        let identity = RepositoryIdentity::discover(&clone).unwrap();
        let t = TrunkThresholds {
            warn_behind: Some(2),
            fail_behind: Some(5),
        };
        let d = measure(&identity, &identity.current_worktree().path.clone(), t);
        assert_eq!(d.remote_trunk.as_deref(), Some("origin/master"));
        assert_eq!(
            d.checkout,
            Some(Distance {
                behind: 5,
                ahead: 0
            })
        );
        assert_eq!(
            d.local_trunk,
            Some(Distance {
                behind: 5,
                ahead: 0
            })
        );
        assert_eq!(d.standing, TrunkStanding::Stale);
        assert_eq!(d.local_trunk_standing, TrunkStanding::Stale);
        assert!(d.on_trunk);
        assert!(d.fetched_at.is_some(), "a clone has fetched");
        assert!(d.message.contains("5 commit(s) behind"), "{}", d.message);
        assert!(
            d.remedy
                .as_deref()
                .is_some_and(|r| r.contains("merge --ff-only origin/master")),
            "{:?}",
            d.remedy
        );
        let lagging = measure(
            &identity,
            &identity.current_worktree().path.clone(),
            TrunkThresholds {
                warn_behind: Some(2),
                fail_behind: Some(50),
            },
        );
        assert_eq!(lagging.standing, TrunkStanding::Lagging);
        git(&clone, &["merge", "-q", "--ff-only", "origin/master"]);
        let current = measure(&identity, &identity.current_worktree().path.clone(), t);
        assert_eq!(current.standing, TrunkStanding::Current);
        assert_eq!(current.remedy, None);
    }

    /// A repository without a remote has nothing to be measured against: unmeasured, said
    /// so, never current.
    #[test]
    fn a_repository_without_a_remote_is_unmeasured() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q", "-b", "master"]);
        git(dir.path(), &["commit", "-q", "--allow-empty", "-m", "c"]);
        let d = measure_checkout(dir.path());
        assert_eq!(d.standing, TrunkStanding::Unmeasured);
        assert!(
            d.message.contains("no remote-tracking branch"),
            "{}",
            d.message
        );
        assert_eq!((d.checkout, d.local_trunk), (None, None));
    }

    /// A merge in progress counts the commits it brings in: the commit that makes a stale
    /// branch current is not judged stale by the tree it replaces, and a feature branch is
    /// judged on its own distance while a stale local trunk is reported beside it.
    #[test]
    fn a_merge_in_progress_counts_what_it_brings_in() {
        let (dir, clone) = remote_and_clone(1);
        let origin = dir.path().join("origin");
        git(&clone, &["checkout", "-q", "-b", "feature/x"]);
        std::fs::write(clone.join("f"), "x").unwrap();
        git(&clone, &["add", "f"]);
        git(&clone, &["commit", "-q", "-m", "feature"]);
        for i in 0..4 {
            git(
                &origin,
                &["commit", "-q", "--allow-empty", "-m", &format!("n{i}")],
            );
        }
        git(&clone, &["fetch", "-q"]);
        let identity = RepositoryIdentity::discover(&clone).unwrap();
        let t = TrunkThresholds {
            warn_behind: Some(2),
            fail_behind: Some(4),
        };
        let here = identity.current_worktree().path.clone();
        let before = measure(&identity, &here, t);
        assert!(!before.on_trunk);
        assert_eq!(
            before.checkout,
            Some(Distance {
                behind: 4,
                ahead: 1
            })
        );
        assert_eq!(before.standing, TrunkStanding::Stale);
        assert_eq!(before.local_trunk_standing, TrunkStanding::Stale);
        assert!(
            before
                .remedy
                .as_deref()
                .is_some_and(|r| r.contains("merge origin/master")
                    && r.contains("fetch . refs/remotes/origin/master:refs/heads/master")),
            "{:?}",
            before.remedy
        );
        git(
            &clone,
            &["merge", "-q", "--no-commit", "--no-ff", "origin/master"],
        );
        let merging = measure(&identity, &here, t);
        assert_eq!(
            merging.checkout,
            Some(Distance {
                behind: 0,
                ahead: 1
            })
        );
        assert_eq!(merging.standing, TrunkStanding::Current);
        assert_eq!(
            merging.local_trunk_standing,
            TrunkStanding::Stale,
            "the local trunk did not move"
        );
    }

    /// Every standing has the word its JSON carries, and every branch of the judgment is
    /// reached: a threshold declared alone is a declaration, and judges by itself.
    #[test]
    fn every_standing_says_its_word_and_every_judgment_is_reached() {
        let words = [
            TrunkStanding::Current,
            TrunkStanding::Lagging,
            TrunkStanding::Stale,
            TrunkStanding::Unjudged,
            TrunkStanding::Unmeasured,
        ]
        .map(TrunkStanding::as_str);
        assert_eq!(
            words,
            ["current", "lagging", "stale", "unjudged", "unmeasured"]
        );
        let both = TrunkThresholds {
            warn_behind: Some(1),
            fail_behind: Some(2),
        };
        assert_eq!(judge(None, both), TrunkStanding::Unmeasured);
        assert_eq!(
            judge(Some(3), TrunkThresholds::default()),
            TrunkStanding::Unjudged
        );
        let fail_only = TrunkThresholds {
            warn_behind: None,
            fail_behind: Some(10),
        };
        assert_eq!(judge(Some(9), fail_only), TrunkStanding::Current);
        assert_eq!(judge(Some(10), fail_only), TrunkStanding::Stale);
        let warn_only = TrunkThresholds {
            warn_behind: Some(5),
            fail_behind: None,
        };
        assert_eq!(judge(Some(4), warn_only), TrunkStanding::Current);
        assert_eq!(
            judge(Some(500), warn_only),
            TrunkStanding::Lagging,
            "no fail threshold, never stale"
        );
    }

    /// `--left-right --count` puts the left side, ahead, first; anything that is not two
    /// counts is no distance.
    #[test]
    fn left_right_counts_are_read_ahead_first_and_nothing_else_is_a_distance() {
        assert_eq!(
            parse_left_right("2\t779\n"),
            Some(Distance {
                behind: 779,
                ahead: 2
            })
        );
        assert_eq!(
            parse_left_right("0 0"),
            Some(Distance {
                behind: 0,
                ahead: 0
            })
        );
        for text in ["", "7", "x\t1", "1\tx", "-1\t2"] {
            assert_eq!(parse_left_right(text), None, "{text:?}");
        }
    }

    /// An upstream that is a local branch is not a remote-tracking trunk: the remote whose
    /// `HEAD` names the trunk is asked next, and without that `HEAD`, the remote that has a
    /// branch of the trunk's name.
    #[test]
    fn the_remote_trunk_is_found_past_an_upstream_that_is_no_remote() {
        let (_dir, clone) = remote_and_clone(1);
        git(&clone, &["branch", "-q", "other"]);
        git(&clone, &["branch", "-q", "-u", "other", "master"]);
        assert_eq!(
            remote_trunk_of(&clone, "master").as_deref(),
            Some("origin/master"),
            "found through origin/HEAD"
        );
        git(&clone, &["remote", "set-head", "origin", "-d"]);
        assert_eq!(
            remote_trunk_of(&clone, "master").as_deref(),
            Some("origin/master"),
            "found through the remote's branch of that name"
        );
        assert_eq!(remote_trunk_of(&clone, "develop"), None);
    }

    /// A reading is true as of the last fetch, and one that never happened is said; a path
    /// no repository holds is unmeasured, with git's reason.
    #[test]
    fn a_reading_says_the_repository_never_fetched_and_a_path_outside_one_is_unmeasured() {
        // `git clone` writes no FETCH_HEAD
        let (_dir, clone) = remote_and_clone(1);
        let d = measure_checkout(&clone);
        assert_eq!(d.standing, TrunkStanding::Current);
        assert_eq!(d.fetched_at, None);
        assert!(
            d.message
                .ends_with("; current (the repository has never fetched)"),
            "{}",
            d.message
        );
        let away = tempfile::tempdir().unwrap();
        let d = measure_checkout(away.path());
        assert_eq!(d.standing, TrunkStanding::Unmeasured);
        assert_eq!((d.trunk, d.checkout), (None, None));
        assert!(!d.message.is_empty(), "the reason is git's");
    }

    /// The trunk's configured upstream is its remote trunk, ahead of any remote whose `HEAD`
    /// names a branch of the trunk's name; without one, that remote is asked.
    #[test]
    fn the_trunks_configured_upstream_is_its_remote_trunk() {
        let (dir, clone) = remote_and_clone(1);
        let origin = dir.path().join("origin");
        git(
            &clone,
            &["remote", "add", "zz-fork", origin.to_str().unwrap()],
        );
        git(&clone, &["fetch", "-q", "zz-fork"]);
        git(&clone, &["branch", "-q", "-u", "zz-fork/master", "master"]);
        assert_eq!(
            remote_trunk_of(&clone, "master").as_deref(),
            Some("zz-fork/master")
        );
        git(&clone, &["branch", "-q", "--unset-upstream", "master"]);
        assert_eq!(
            remote_trunk_of(&clone, "master").as_deref(),
            Some("origin/master")
        );
    }

    /// A distance is two counts git made, or none: nothing to count from, a remote trunk
    /// that is not there, a rev git cannot read, or a second count refused after the first
    /// was made.
    #[test]
    fn a_count_git_cannot_make_is_no_distance() {
        let (_dir, clone) = remote_and_clone(1);
        assert_eq!(distance(&clone, &[], "origin/master"), None);
        assert_eq!(distance(&clone, &["HEAD"], "origin/gone"), None);
        assert_eq!(distance(&clone, &["no-such-rev"], "origin/master"), None);
        // taken after `--not` by the behind count, refused before it by the ahead count:
        // half a distance is not reported as one
        assert_eq!(
            distance(&clone, &["--end-of-options"], "origin/master"),
            None
        );
        assert_eq!(
            distance(&clone, &["HEAD"], "origin/master"),
            Some(Distance {
                behind: 0,
                ahead: 0
            })
        );
    }

    /// No remote `HEAD`, no conventional or configured branch and a detached primary: no
    /// trunk can be named, so nothing is measured, and the answer says why.
    #[test]
    fn a_repository_whose_trunk_cannot_be_named_is_unmeasured() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q", "-b", "line-a"]);
        git(dir.path(), &["commit", "-q", "--allow-empty", "-m", "c"]);
        git(dir.path(), &["checkout", "-q", "--detach"]);
        let d = measure_checkout(dir.path());
        assert_eq!(d.standing, TrunkStanding::Unmeasured);
        assert_eq!(d.local_trunk_standing, TrunkStanding::Unmeasured);
        assert_eq!(d.trunk, None);
        assert!(
            d.message.contains("the trunk could not be determined"),
            "{}",
            d.message
        );
        assert_eq!(d.remedy, None);
    }

    /// A checkout on an unborn branch has no `HEAD` to count: it is unmeasured, while the
    /// local trunk beside it is still measured, judged and given its remedy.
    #[test]
    fn a_head_that_names_no_commit_is_unmeasured_beside_a_measured_local_trunk() {
        let (dir, clone) = remote_and_clone(1);
        let origin = dir.path().join("origin");
        for i in 0..2 {
            git(
                &origin,
                &["commit", "-q", "--allow-empty", "-m", &format!("n{i}")],
            );
        }
        git(&clone, &["fetch", "-q"]);
        git(&clone, &["checkout", "-q", "--orphan", "fresh"]);
        let identity = RepositoryIdentity::discover(&clone).unwrap();
        let here = identity.current_worktree().path.clone();
        let t = TrunkThresholds {
            warn_behind: Some(1),
            fail_behind: Some(5),
        };
        let d = measure(&identity, &here, t);
        assert_eq!(d.checkout, None);
        assert_eq!(d.standing, TrunkStanding::Unmeasured);
        assert!(!d.on_trunk);
        assert_eq!(
            d.local_trunk,
            Some(Distance {
                behind: 2,
                ahead: 0
            })
        );
        assert_eq!(d.local_trunk_standing, TrunkStanding::Lagging);
        assert!(
            d.message.starts_with(
                "this checkout's HEAD names no commit; \
                 the local master is 2 behind and 0 ahead (lagging); unmeasured ("
            ),
            "{}",
            d.message
        );
        // no work tree holds the local trunk: it is moved by a fetch into the branch
        assert!(
            d.remedy.as_deref().is_some_and(|r| r
                .contains("fetch . refs/remotes/origin/master:refs/heads/master")
                && !r.contains(" merge origin/master")),
            "{:?}",
            d.remedy
        );
    }

    /// A policy that declares nothing leaves a distance reported, unjudged, and still given
    /// its remedy.
    #[test]
    fn a_distance_the_policy_declares_nothing_about_is_unjudged() {
        let (dir, clone) = remote_and_clone(1);
        git(
            &dir.path().join("origin"),
            &["commit", "-q", "--allow-empty", "-m", "n"],
        );
        git(&clone, &["fetch", "-q"]);
        let identity = RepositoryIdentity::discover(&clone).unwrap();
        let here = identity.current_worktree().path.clone();
        let d = measure(&identity, &here, TrunkThresholds::default());
        assert_eq!(d.standing, TrunkStanding::Unjudged);
        assert!(
            d.message
                .contains("; unjudged: the policy declares no checkout.trunk_distance ("),
            "{}",
            d.message
        );
        assert!(d.remedy.is_some());
    }

    /// From a feature worktree, the local trunk is brought current where it is checked out:
    /// the remedy names the work tree that holds it, not a fetch into a branch in use.
    #[test]
    fn a_local_trunk_held_by_another_worktree_is_fast_forwarded_there() {
        let (dir, clone) = remote_and_clone(1);
        let origin = dir.path().join("origin");
        for i in 0..3 {
            git(
                &origin,
                &["commit", "-q", "--allow-empty", "-m", &format!("n{i}")],
            );
        }
        git(&clone, &["fetch", "-q"]);
        let wt = dir.path().join("wt");
        git(
            &clone,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feature/y",
                wt.to_str().unwrap(),
            ],
        );
        let identity = RepositoryIdentity::discover(&wt).unwrap();
        let here = identity.current_worktree().path.clone();
        let t = TrunkThresholds {
            warn_behind: Some(2),
            fail_behind: Some(10),
        };
        let d = measure(&identity, &here, t);
        assert!(!d.on_trunk);
        assert_eq!(d.standing, TrunkStanding::Lagging);
        assert!(
            d.message
                .contains("the local master is 3 behind and 0 ahead (lagging)"),
            "{}",
            d.message
        );
        let holder = identity
            .record_of_branch("master")
            .expect("the clone holds master")
            .path
            .display()
            .to_string();
        let remedy = d.remedy.expect("both are behind");
        assert!(
            remedy.contains(&format!("git -C {} merge origin/master", here.display()))
                && remedy.contains(&format!("git -C {holder} merge --ff-only origin/master")),
            "{remedy}"
        );
    }

    /// The thresholds are the ones the repository's own policy declares, and the checkout
    /// is judged by them; a policy without them declares nothing.
    #[test]
    fn a_checkout_is_judged_by_the_thresholds_its_policy_declares() {
        let (repo, _origin) = layered(3, Some((2, 5)));
        assert_eq!(
            TrunkThresholds::declared_at(repo.root()),
            TrunkThresholds {
                warn_behind: Some(2),
                fail_behind: Some(5),
            }
        );
        let d = measure_checkout(repo.root());
        assert_eq!(d.standing, TrunkStanding::Lagging, "{}", d.message);
        assert!(
            d.message
                .contains("lagging: at or past checkout.trunk_distance.warn_behind 2"),
            "{}",
            d.message
        );
        let (bare, _origin) = layered(1, None);
        assert_eq!(
            TrunkThresholds::declared_at(bare.root()),
            TrunkThresholds::default()
        );
        // an origin of its own, and nothing between: one commit behind is just that
        let plain = tempfile::tempdir().unwrap();
        git(plain.path(), &["init", "-q", "-b", "master"]);
        git(plain.path(), &["commit", "-q", "--allow-empty", "-m", "c"]);
        let _origin = behind_its_origin(plain.path(), 1);
        assert_eq!(
            measure_checkout(plain.path()).checkout,
            Some(Distance {
                behind: 1,
                ahead: 0
            })
        );
    }

    /// A clean clone strictly behind its remote trunk may be fast-forwarded, and is: to the
    /// remote-tracking trunk as last fetched, whatever its origin did since (I4418).
    #[test]
    fn a_clean_trunk_checkout_strictly_behind_is_fast_forwarded() {
        let (dir, clone) = remote_and_clone(1);
        let origin = dir.path().join("origin");
        for i in 0..3 {
            git(
                &origin,
                &["commit", "-q", "--allow-empty", "-m", &format!("n{i}")],
            );
        }
        git(&clone, &["fetch", "-q"]);
        let fetched = answer(&clone, &["rev-parse", "origin/master"]).unwrap();
        // the origin moves on after the last fetch: nothing here fetches it
        git(
            &origin,
            &["commit", "-q", "--allow-empty", "-m", "after the fetch"],
        );
        let d = measure_checkout(&clone);
        assert_eq!(fast_forward_refusal(&clone, &d), None, "{}", d.message);
        let before = git::head_of(&clone).unwrap().unwrap();
        let (from, to) = fast_forward(&clone, "origin/master").unwrap();
        assert_eq!(
            (from.as_str(), to.as_str()),
            (before.as_str(), fetched.as_str())
        );
        let after = measure_checkout(&clone);
        assert_eq!(after.checkout.map(|c| c.behind), Some(0));
        assert!(
            fast_forward_refusal(&clone, &after)
                .unwrap()
                .starts_with("not behind origin/master"),
            "a current checkout has nothing to fast-forward"
        );
    }

    /// A checkout with anything to lose is never eligible, and the answer names the
    /// condition that held it: each of the five the issue names, and a merge in progress.
    #[test]
    fn a_checkout_with_anything_to_lose_is_never_eligible() {
        let refusal = |prepare: &dyn Fn(&Path)| -> String {
            let (dir, clone) = remote_and_clone(1);
            let origin = dir.path().join("origin");
            std::fs::write(origin.join("tracked"), "one\n").unwrap();
            git(&origin, &["add", "tracked"]);
            git(&origin, &["commit", "-q", "-m", "tracked"]);
            git(&clone, &["pull", "-q", "--ff-only"]);
            git(
                &origin,
                &["commit", "-q", "--allow-empty", "-m", "ahead of the clone"],
            );
            git(&clone, &["fetch", "-q"]);
            prepare(&clone);
            let d = measure_checkout(&clone);
            fast_forward_refusal(&clone, &d).expect("not eligible")
        };
        let modified = refusal(&|c| std::fs::write(c.join("tracked"), "two\n").unwrap());
        assert_eq!(
            modified,
            "uncommitted tracked changes: 1 path(s) staged or modified"
        );
        let staged = refusal(&|c| {
            std::fs::write(c.join("new"), "n\n").unwrap();
            git(c, &["add", "new"]);
        });
        assert!(
            staged.starts_with("uncommitted tracked changes: 1"),
            "{staged}"
        );
        let ahead = refusal(&|c| git(c, &["commit", "-q", "--allow-empty", "-m", "mine"]));
        assert!(
            ahead.starts_with("ahead of the remote trunk: 1 commit(s)"),
            "{ahead}"
        );
        let feature = refusal(&|c| git(c, &["checkout", "-q", "-b", "feature/x"]));
        assert_eq!(
            feature,
            "not the trunk branch: this checkout's HEAD is not master"
        );
        let locked = refusal(&|c| std::fs::write(c.join(".git/index.lock"), "").unwrap());
        assert!(
            locked.starts_with("an operation in progress: index.lock exists"),
            "{locked}"
        );
        let bisecting = refusal(&|c| std::fs::write(c.join(".git/BISECT_LOG"), "").unwrap());
        assert_eq!(bisecting, "an operation in progress: a bisect");
        let lonely = tempfile::tempdir().unwrap();
        git(lonely.path(), &["init", "-q", "-b", "master"]);
        git(lonely.path(), &["commit", "-q", "--allow-empty", "-m", "c"]);
        let d = measure_checkout(lonely.path());
        assert!(fast_forward_refusal(lonely.path(), &d)
            .unwrap()
            .starts_with("no remote trunk: "));
        // a distance read elsewhere, asked of a directory git does not know
        let mut d = measure_checkout(&remote_and_clone(1).1);
        d.on_trunk = true;
        d.checkout = Some(Distance {
            behind: 1,
            ahead: 0,
        });
        let away = tempfile::tempdir().unwrap();
        assert_eq!(
            fast_forward_refusal(away.path(), &d).as_deref(),
            Some("uncommitted tracked changes could not be ruled out: git status refused")
        );
    }

    /// A fast-forward git refuses — an untracked file where the trunk adds one — is reported
    /// in git's words, and nothing moves.
    #[test]
    fn a_refused_fast_forward_moves_nothing_and_says_why() {
        let (dir, clone) = remote_and_clone(1);
        let origin = dir.path().join("origin");
        std::fs::write(origin.join("added"), "theirs\n").unwrap();
        git(&origin, &["add", "added"]);
        git(&origin, &["commit", "-q", "-m", "adds a file"]);
        git(&clone, &["fetch", "-q"]);
        std::fs::write(clone.join("added"), "mine\n").unwrap();
        let d = measure_checkout(&clone);
        assert_eq!(
            fast_forward_refusal(&clone, &d),
            None,
            "an untracked file is not a condition"
        );
        let before = git::head_of(&clone).unwrap();
        let why = fast_forward(&clone, "origin/master").unwrap_err();
        assert!(
            why.starts_with("git merge --ff-only refs/remotes/origin/master refused: "),
            "{why}"
        );
        assert!(why.contains("untracked"), "{why}");
        assert_eq!(git::head_of(&clone).unwrap(), before);
        assert_eq!(
            std::fs::read_to_string(clone.join("added")).unwrap(),
            "mine\n"
        );
        assert!(fast_forward(&dir.path().join("nowhere"), "origin/master").is_err());
    }

    /// `serve ensure`'s step under each mode: offer names the command and moves nothing,
    /// `--fast-forward` and apply move a clean trunk checkout, off reports the distance
    /// alone, and the one-line clause says each (I4418).
    #[test]
    fn the_ensure_step_offers_applies_or_reports_by_the_policy() {
        use super::fixture::layered_with;
        use crate::policy::FastForward;
        let head = |p: &Path| git::head_of(p).unwrap().unwrap();
        let (repo, _origin) = layered_with(3, "");
        assert_eq!(fast_forward_declared_at(repo.root()), FastForward::Offer);
        let before = head(repo.root());
        let offer = EnsureTrunk::ensure(repo.root(), FastForward::Offer, false);
        assert_eq!(
            (offer.behind, offer.ahead, offer.eligible),
            (Some(3), Some(0), Some(true))
        );
        assert_eq!(offer.command.as_deref(), Some(FAST_FORWARD_COMMAND));
        assert_eq!(head(repo.root()), before, "an offer moves nothing");
        assert_eq!(
            offer.phrase().as_deref(),
            Some("trunk 3 commit(s) behind origin/master: `majordomus serve ensure --fast-forward` fast-forwards it, losing nothing")
        );
        let json = serde_json::to_value(&offer).unwrap();
        assert!(
            json.get("fast_forwarded").is_none() && json.get("asked").is_none(),
            "{json}"
        );
        let d = measure_checkout(repo.root());
        assert_eq!(
            remedy_offered(repo.root(), &d, FastForward::Offer).as_deref(),
            Some("majordomus serve ensure --fast-forward (it loses nothing)")
        );
        assert_eq!(remedy_offered(repo.root(), &d, FastForward::Off), d.remedy);

        let moved = EnsureTrunk::ensure(repo.root(), FastForward::Offer, true);
        let f = moved.fast_forwarded.clone().expect("a fast-forward");
        assert_eq!(f.from, before);
        assert_eq!(f.to, head(repo.root()));
        assert_eq!(
            (moved.behind, moved.command.clone(), moved.remedy.clone()),
            (Some(0), None, None)
        );
        assert_eq!(
            moved.phrase(),
            Some(format!(
                "trunk fast-forwarded {}..{} to origin/master",
                &f.from[..12],
                &f.to[..12]
            ))
        );
        // now current, and not asked: nothing to say
        assert_eq!(
            EnsureTrunk::ensure(repo.root(), FastForward::Offer, false).phrase(),
            None
        );

        let (applied, _origin) = layered_with(2, "checkout:\n  fast_forward: apply\n");
        assert_eq!(fast_forward_declared_at(applied.root()), FastForward::Apply);
        let a = EnsureTrunk::ensure(applied.root(), FastForward::Apply, false);
        assert!(a.fast_forwarded.is_some() && a.behind == Some(0), "{a:?}");

        let (off, _origin) = layered_with(3, "checkout:\n  fast_forward: off\n");
        let before = head(off.root());
        let quiet = EnsureTrunk::ensure(off.root(), FastForward::Off, false);
        let json = serde_json::to_value(&quiet).unwrap();
        assert_eq!(json["behind"], 3);
        assert!(
            json.get("eligible").is_none() && json.get("command").is_none(),
            "{json}"
        );
        assert_eq!(
            quiet.phrase().as_deref(),
            Some("trunk 3 commit(s) behind origin/master")
        );
        let asked = EnsureTrunk::ensure(off.root(), FastForward::Off, true);
        assert_eq!(head(off.root()), before, "off moves nothing, asked or not");
        assert!(
            asked.phrase().unwrap().starts_with(
                "trunk 3 commit(s) behind origin/master, not fast-forwarded (checkout.fast_forward is off: nothing is moved): git fetch;"
            ),
            "{:?}",
            asked.phrase()
        );
        assert_eq!(
            fast_forward_declared_at(tempfile::tempdir().unwrap().path()),
            FastForward::Offer,
            "no repository, no declaration: offer"
        );
    }

    /// A checkout held by a condition says it when asked, and one git refuses to move says
    /// git's words on one line; neither moves (I4418).
    #[test]
    fn a_held_or_refused_checkout_is_named_and_unmoved() {
        use super::fixture::layered_with;
        use crate::policy::FastForward;
        let (repo, origin) = layered_with(1, "");
        let origin = origin.path().join("origin");
        std::fs::write(origin.join("added"), "theirs\n").unwrap();
        git(&origin, &["add", "added"]);
        git(&origin, &["commit", "-q", "-m", "adds a file"]);
        git(repo.root(), &["fetch", "-q", "origin"]);
        std::fs::write(repo.root().join("added"), "mine\n").unwrap();
        let before = git::head_of(repo.root()).unwrap();
        let refused = EnsureTrunk::ensure(repo.root(), FastForward::Offer, true);
        assert_eq!(git::head_of(repo.root()).unwrap(), before);
        let why = refused.refused.clone().expect("git refused");
        assert!(!why.contains('\n') && why.contains("untracked"), "{why}");
        assert!(refused.command.is_none() && refused.fast_forwarded.is_none());
        assert!(
            refused.phrase().unwrap().starts_with(
                "trunk 2 commit(s) behind origin/master, the fast-forward was refused: git merge --ff-only"
            ),
            "{:?}",
            refused.phrase()
        );
        std::fs::remove_file(repo.root().join("added")).unwrap();
        std::fs::write(repo.root().join(".ai/repo/policy.yaml"), "changed\n").unwrap();
        let held = EnsureTrunk::ensure(repo.root(), FastForward::Apply, true);
        assert_eq!(git::head_of(repo.root()).unwrap(), before);
        assert_eq!(held.eligible, Some(false));
        let phrase = held.phrase().unwrap();
        assert!(
            phrase.contains("not fast-forwarded (uncommitted tracked changes: 1 path(s) staged or modified): git fetch; commit or rescue"),
            "{phrase}"
        );
        // held but not asked: the distance alone
        let quiet = EnsureTrunk::ensure(repo.root(), FastForward::Offer, false);
        assert_eq!(
            quiet.phrase().as_deref(),
            Some("trunk 2 commit(s) behind origin/master")
        );
    }
}
