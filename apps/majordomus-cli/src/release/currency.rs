//! Whether the trunk is released: how much landed work it holds past the last release, since
//! when, and at which version (I3070).
//!
//! The cooperation model's fourth rule says the release seat releases whenever the trunk holds
//! landed work past the last tag (`project.the-cooperation-model-is-the-owners-word`), and the
//! owner's order of 2026-10-19 asks for a measured version after every session and milestone.
//! Neither was measured. The trunk could hold a day of landed work past the last release while
//! every check, the brief, doctor and the delivery screen stayed green. This module is the one
//! measurement: `release.currency` answers it, and every surface that shows it reads that answer.
//!
//! Three readings make it, each of git as it is when asked:
//!
//! - **The release.** The newer of two: the release the layer records
//!   ([`super::compat::last_release`]), and the newest version tag the trunk contains. A tag is
//!   pushed before its record lands, so a tag newer than every record is a release that has
//!   happened and is not recorded yet.
//! - **The landed work.** Every commit the trunk holds past that release, except merges and
//!   release commits (`chore(release)`): what the next release would ship.
//! - **How long it has waited.** A landing is a commit of the trunk's first-parent history: a
//!   merge of a branch or a top, or a commit made on the trunk itself. The work has waited since
//!   the oldest landing that brought anything but release commits arrived on the trunk: when
//!   this clone's remote-tracking trunk first held it, from that ref's reflog. A top is
//!   composed for hours before it is pushed, so its commit time says when it was made, not when
//!   it landed. Where the reflog does not show the landing arrive, the commit time is used as
//!   what it is, an upper bound on the wait, and alone it never makes the work overdue
//!   ([`LandedAt`]).
//!
//! A fourth reading says whether that release was published to the end (I4332), from what the
//! forge was last observed to hold (`deploy.observed`, which `majordomus served forge` records).
//! A publish can stop half-way: after its tag, with no forge Release, or after its Release,
//! with no successful deployment of it. Each half-state is a stance of its own, interrupted or
//! not deployed, and its sentence names the step that finishes it ([`Publication`]). A forge
//! that was not observed, or not since the tag, never produces either: the sentence says so.
//!
//! The answer reads refs and the clock, so it is a runtime read and is never committed. A
//! committed derivation that read refs would go stale with every tag.
//!
//! ```
//! use majordomus_cli::release::currency::{measure, Currency, Stance, OVERDUE_AFTER};
//! use std::time::{Duration, SystemTime};
//!
//! // a directory with no trunk is not measured, and the answer says why
//! let nowhere = tempfile::tempdir().unwrap();
//! let answer: Currency = measure(nowhere.path(), &[], SystemTime::now());
//! assert_eq!(answer.stance, Stance::Unknown);
//!
//! // on a trunk, the stance follows the landed work and how long it has waited
//! assert_eq!(Stance::of(0, OVERDUE_AFTER), Stance::Current);
//! assert_eq!(Stance::of(3, Duration::from_secs(600)), Stance::Owed);
//! assert_eq!(Stance::of(3, OVERDUE_AFTER), Stance::Overdue);
//! ```

use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::model::{Change, ChangeKind};
use super::version::Version;
use crate::capability::registry::CapabilityRegistry;
use crate::model::Object;

/// How long landed work may wait past the last release before it is overdue: six hours, the
/// release seat's word (I3070). That is longer than a session, and shorter than the day of
/// landed work the owner's order closes.
pub const OVERDUE_AFTER: Duration = Duration::from_secs(6 * 60 * 60);

/// The most landed changes an answer lists. The count is exact however long the list.
pub const LISTED: usize = 50;

/// Whether the trunk's landed work is released.
///
/// ```
/// use majordomus_cli::release::currency::{Stance, OVERDUE_AFTER};
/// use std::time::Duration;
/// assert_eq!(Stance::of(0, OVERDUE_AFTER), Stance::Current, "nothing landed, nothing owed");
/// assert_eq!(Stance::of(2, Duration::from_secs(60)), Stance::Owed);
/// assert_eq!(Stance::of(2, OVERDUE_AFTER), Stance::Overdue);
/// assert_eq!(Stance::Overdue.as_str(), "overdue");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ReleaseCurrencyStance")]
pub enum Stance {
    /// Nothing has landed past the last release.
    Current,
    /// Work has landed past it, and has waited less than [`OVERDUE_AFTER`].
    Owed,
    /// Work has landed past it, and has waited at least [`OVERDUE_AFTER`].
    Overdue,
    /// The release is tagged and the forge holds no Release of it: the publish stopped after
    /// its tag (I4332).
    Interrupted,
    /// The forge holds its Release and no successful deployment of it to the release's
    /// environment: the publish stopped after its Release (I4332).
    NotDeployed,
    /// It could not be measured: no trunk, no release, or a release this clone cannot read.
    Unknown,
}

impl Stance {
    /// The stance of `landed` changes, the oldest of which has waited `waited`.
    ///
    /// ```
    /// use majordomus_cli::release::currency::{Stance, OVERDUE_AFTER};
    /// assert_eq!(Stance::of(1, OVERDUE_AFTER / 2), Stance::Owed);
    /// ```
    pub fn of(landed: usize, waited: Duration) -> Stance {
        match (landed, waited >= OVERDUE_AFTER) {
            (0, _) => Stance::Current,
            (_, false) => Stance::Owed,
            (_, true) => Stance::Overdue,
        }
    }

    /// The stance as one word, as the brief, doctor and the delivery screen say it.
    ///
    /// ```
    /// use majordomus_cli::release::currency::Stance;
    /// assert_eq!(Stance::Current.as_str(), "current");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Stance::Current => "current",
            Stance::Owed => "owed",
            Stance::Overdue => "overdue",
            Stance::Interrupted => "interrupted",
            Stance::NotDeployed => "not_deployed",
            Stance::Unknown => "unknown",
        }
    }

    /// The stance once the release's publication is known: a half-published release is its
    /// half-state, whatever landed past it; a release published, still publishing or not
    /// observed keeps the stance of its landed work.
    ///
    /// ```
    /// use majordomus_cli::release::currency::{Published, Stance};
    /// assert_eq!(Stance::Owed.published(Published::Interrupted), Stance::Interrupted);
    /// assert_eq!(Stance::Current.published(Published::NotDeployed), Stance::NotDeployed);
    /// assert_eq!(Stance::Overdue.published(Published::Unobserved), Stance::Overdue);
    /// ```
    pub fn published(self, publication: Published) -> Stance {
        match publication {
            Published::Interrupted => Stance::Interrupted,
            Published::NotDeployed => Stance::NotDeployed,
            Published::Published | Published::Publishing | Published::Unobserved => self,
        }
    }

    /// Whether the stance is a half-published release, which the brief and doctor warn of by
    /// its finishing step.
    ///
    /// ```
    /// use majordomus_cli::release::currency::Stance;
    /// assert!(Stance::Interrupted.half_published() && Stance::NotDeployed.half_published());
    /// assert!(!Stance::Overdue.half_published());
    /// ```
    pub fn half_published(self) -> bool {
        matches!(self, Stance::Interrupted | Stance::NotDeployed)
    }
}

/// How long a publish may take, from its tag to its Release and from its Release to its
/// deployment, before a step it has not taken makes the release half-published: an hour
/// (I4332). A release run builds for longer than a Pages run waits in the queue, and both are
/// done well inside it; a forge that stalls, as OSCILLA's did on 2026-10-28, is not. A failed
/// deployment is final, and is not waited for.
pub const PUBLISH_WINDOW: Duration = Duration::from_secs(60 * 60);

/// How far the release was published, as the forge was last observed (I4332).
///
/// ```
/// use majordomus_cli::release::currency::Published;
/// assert_eq!(serde_json::to_value(Published::NotDeployed).unwrap(), "not_deployed");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ReleaseCurrencyPublished")]
pub enum Published {
    /// Its forge Release is published (a pre-release is; a draft is not), and the release's
    /// environment holds a successful deployment of it, or the forge deploys to no environment
    /// a release could be judged by.
    Published,
    /// A step was not taken yet when the forge was observed, and [`PUBLISH_WINDOW`] has not
    /// passed since: the publish may still be running.
    Publishing,
    /// Tagged, and no forge Release of the tag in an observation made [`PUBLISH_WINDOW`] or
    /// more after it.
    Interrupted,
    /// Released, and no successful deployment of it: the newest that carries it failed, or none
    /// did in an observation made [`PUBLISH_WINDOW`] or more after the Release.
    NotDeployed,
    /// The forge was not observed, not since the tag, not since its window closed, or its
    /// observation cannot be read; or a lightweight tag gives no time to judge it from: neither
    /// half-state is judged.
    Unobserved,
}

/// Whether the release the trunk is measured from was published to the end: its forge Release,
/// and a successful deployment of its commit, or of a newer one, to the release's environment
/// (I4332).
///
/// ```
/// use majordomus_cli::release::currency::{Publication, Published};
/// let unobserved = Publication::unobserved("forge not observed (majordomus served forge records it)");
/// assert_eq!(unobserved.state, Published::Unobserved);
/// assert!(unobserved.summary.starts_with("forge not observed"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ReleaseCurrencyPublication")]
pub struct Publication {
    /// How far it was published.
    pub state: Published,
    /// The publication in words: the sentence of a half-state, with its finishing step, or
    /// the clause the summary carries otherwise.
    pub summary: String,
    /// When the forge was last observed, RFC 3339.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at: Option<String>,
    /// When the release was tagged, RFC 3339: its annotated tag's date; absent for a
    /// lightweight tag, which carries none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tagged_at: Option<String>,
    /// The forge Release's page, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forge_release: Option<String>,
    /// The environment a release is deployed to, as the forge's deployments name it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    /// The commit of the newest deployment that carries the release, else the release's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployed_commit: Option<String>,
    /// How that deployment ended, lower case as the forge states it; absent when none carries
    /// the release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployment_state: Option<String>,
}

impl Publication {
    /// A publication that was not judged, and why.
    ///
    /// ```
    /// use majordomus_cli::release::currency::Publication;
    /// assert_eq!(Publication::unobserved("why").observed_at, None);
    /// ```
    pub fn unobserved(why: impl Into<String>) -> Publication {
        Publication::of(Published::Unobserved, why.into())
    }

    fn of(state: Published, summary: String) -> Publication {
        Publication {
            state,
            summary,
            observed_at: None,
            tagged_at: None,
            forge_release: None,
            environment: None,
            deployed_commit: None,
            deployment_state: None,
        }
    }
}

/// How the oldest landing was dated, and so which way its wait may be wrong (the plan
/// critique of 2026-10-19: a top lands by a fast-forward push hours after its commits).
///
/// ```
/// use majordomus_cli::release::currency::LandedAt;
/// assert_eq!(serde_json::to_value(LandedAt::Reflog).unwrap(), "reflog");
/// assert_eq!(serde_json::to_value(LandedAt::Commit).unwrap(), "commit");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ReleaseCurrencyLandedAt")]
pub enum LandedAt {
    /// When this clone's remote-tracking trunk first held it, from that ref's reflog. A landing
    /// is seen no earlier than it lands, so the wait counted from here is a lower bound, and it
    /// is the one date that can make the stance overdue.
    Reflog,
    /// Its commit time, where the reflog does not show it arrive: a commit lands no earlier than
    /// it is made, so the wait counted from here is an upper bound, and it never makes the
    /// stance overdue by itself.
    Commit,
}

/// The release the trunk is measured from.
///
/// ```
/// use majordomus_cli::release::currency::Released;
/// let tagged = Released {
///     version: "0.30.1".into(),
///     reference: "v0.30.1".into(),
///     at: "v0.30.1".into(),
///     recorded: false,
/// };
/// // a tag pushed before its record landed is read at the tag itself
/// assert_eq!(tagged.at, tagged.reference);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ReleaseCurrencyRelease")]
pub struct Released {
    /// `0.30.1`.
    pub version: String,
    /// `v0.30.1`: the release as a reader recognises it.
    pub reference: String,
    /// What the trunk is measured from: the commit its record names, else its tag.
    pub at: String,
    /// Whether the layer holds a record for it yet.
    pub recorded: bool,
}

/// The answer of `release.currency`: whether the trunk's landed work is released.
///
/// ```
/// use majordomus_cli::release::currency::{measure, Currency, Stance};
/// let nowhere = tempfile::tempdir().unwrap();
/// let answer: Currency = measure(nowhere.path(), &[], std::time::SystemTime::now());
/// // a directory with no trunk is not measured, and says why
/// assert_eq!(answer.stance, Stance::Unknown);
/// assert!(answer.summary.contains("trunk"), "{}", answer.summary);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ReleaseCurrency")]
pub struct Currency {
    /// Whether the landed work is released.
    pub stance: Stance,
    /// The answer in one sentence: the brief's and doctor's line.
    pub summary: String,
    /// The remote-tracking ref of the trunk it was measured on (`origin/master`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trunk: Option<String>,
    /// The last release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<Released>,
    /// Landed commits past the last release, merges and release commits left out.
    pub landed: usize,
    /// The landings of the trunk's first-parent history that brought them.
    pub landings: usize,
    /// When the oldest of those landings landed, RFC 3339, dated as [`landed_at`](Self::landed_at)
    /// says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest_landing: Option<String>,
    /// How [`oldest_landing`](Self::oldest_landing) was dated: when this clone saw it arrive
    /// on the trunk, or its commit time as an upper bound on the wait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landed_at: Option<LandedAt>,
    /// How long the work has waited since then, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waited_seconds: Option<u64>,
    /// How long it may wait before it is overdue ([`OVERDUE_AFTER`]).
    pub overdue_after_seconds: u64,
    /// The version the public contract requires for the landed work (ADR 0051), when it was
    /// decided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// Why that version was not decided, when it was asked for and could not be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_unmeasured: Option<String>,
    /// The landed changes, newest first, at most [`LISTED`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<Change>,
    /// Whether the release was published to the end, as the forge was last observed (I4332);
    /// absent when there is no release to judge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publication: Option<Publication>,
}

impl Currency {
    fn unknown(trunk: Option<String>, reason: String) -> Currency {
        Currency {
            stance: Stance::Unknown,
            summary: reason,
            trunk,
            release: None,
            landed: 0,
            landings: 0,
            oldest_landing: None,
            landed_at: None,
            waited_seconds: None,
            overdue_after_seconds: OVERDUE_AFTER.as_secs(),
            next: None,
            next_unmeasured: None,
            changes: Vec::new(),
            publication: None,
        }
    }
}

/// Measure the trunk of the repository at `root` against its last release, as of `now`. Git
/// is read as it is, the remote-tracking trunk as of the last fetch. The version the contract
/// requires is not decided here ([`decide_next`]), because that reads the last release's
/// registry, and the brief and doctor do not need it.
///
/// ```
/// use majordomus_cli::release::currency::{measure, Stance};
/// let nowhere = tempfile::tempdir().unwrap();
/// let answer = measure(nowhere.path(), &[], std::time::SystemTime::now());
/// assert_eq!((answer.stance, answer.landed), (Stance::Unknown, 0));
/// ```
pub fn measure(root: &Path, objects: &[Object], now: SystemTime) -> Currency {
    let trunk = match crate::delivery::revision::trunk_ref(root) {
        Ok(trunk) => trunk,
        Err(why) => return Currency::unknown(None, format!("the trunk cannot be told: {why}")),
    };
    let release = newest(
        super::compat::last_release(root, objects),
        newest_tag_on(root, &trunk),
    );
    let Some(release) = release.filter(|r| resolves(root, &r.at)) else {
        return Currency::unknown(
            Some(trunk.clone()),
            format!(
                "no release to measure {trunk} from: no release record or version tag whose commit this clone holds"
            ),
        );
    };
    let range = format!("{}..{trunk}", release.at);
    let changes: Vec<Change> = super::commits::in_range(root, &range, objects)
        .into_iter()
        .filter(|c| !is_release(c))
        .collect();
    let landed = changes.len();
    let landings = landings(root, &range);
    let dated = landings
        .first()
        .filter(|_| landed > 0)
        .map(|(sha, committed)| match first_seen(root, &trunk, sha) {
            Some(seen) => (LandedAt::Reflog, seen),
            None => (LandedAt::Commit, *committed),
        });
    let now = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let waited = dated.map(|(_, at)| Duration::from_secs(now.saturating_sub(at)));
    let landed_stance = match (Stance::of(landed, waited.unwrap_or_default()), dated) {
        // a commit time bounds the wait from above: it says the work may be overdue, never that
        // it is, so a top composed hours before it landed does not read overdue as it lands
        (Stance::Overdue, Some((LandedAt::Commit, _))) => Stance::Owed,
        (stance, _) => stance,
    };
    let how = dated.map(|(how, _)| how);
    let publication = publication(
        root,
        &trunk,
        &release,
        crate::deploy::observed::load(root),
        now,
    );
    let stance = landed_stance.published(publication.state);
    let landed_words = summary(
        landed_stance,
        landed,
        landings.len(),
        &release,
        &trunk,
        waited,
        how,
    );
    Currency {
        summary: published_summary(&publication, landed, landed_words),
        stance,
        trunk: Some(trunk),
        release: Some(release),
        landed,
        landings: landings.len(),
        oldest_landing: dated
            .map(|(_, at)| crate::peers::rfc3339(UNIX_EPOCH + Duration::from_secs(at))),
        landed_at: how,
        waited_seconds: waited.map(|w| w.as_secs()),
        overdue_after_seconds: OVERDUE_AFTER.as_secs(),
        next: None,
        next_unmeasured: None,
        changes: changes.into_iter().take(LISTED).collect(),
        publication: Some(publication),
    }
}

/// The answer's sentence once the publication is judged: a half-published release leads with
/// its own sentence and its finishing step, and the landed work past it follows; still
/// publishing, or not observed, is a clause after the landed work; published adds nothing.
fn published_summary(publication: &Publication, landed: usize, landed_words: String) -> String {
    match publication.state {
        Published::Interrupted | Published::NotDeployed if landed > 0 => {
            format!("{}; past it, {landed_words}", publication.summary)
        }
        Published::Interrupted | Published::NotDeployed => publication.summary.clone(),
        Published::Publishing | Published::Unobserved => {
            format!("{landed_words}; {}", publication.summary)
        }
        Published::Published => landed_words,
    }
}

/// How far `release` was published, judged from `observation` as `deploy.observed` reads it
/// (I4332), as of `now` in seconds since the epoch.
///
/// The forge is asked nothing here, and the record is as old as the last `served forge`, which
/// the brief and doctor never refresh: an observation made while the publish was still running
/// is the common case. So every window is judged as of the observation, never as of now. A tag
/// with no published forge Release, matched by its whole name (so a `-dev.N` pre-release by its
/// own), is interrupted only when the observation was made [`PUBLISH_WINDOW`] or more after
/// the tag; a Release is not deployed when the newest deployment that carries it failed, which
/// is final, or when none succeeded in an observation made the window or more after the
/// Release. An observation made earlier is still publishing while the window is open, and is
/// not observed since the window closed once it has: no fault is read from a record that
/// predates it. A lightweight tag carries no time ([`tagged_at`]), so without its Release in the
/// observation nothing is judged.
fn publication(
    root: &Path,
    trunk: &str,
    release: &Released,
    observation: Result<Option<crate::deploy::observed::DeploymentObservation>, String>,
    now: u64,
) -> Publication {
    let tag = release.reference.as_str();
    let observation = match observation {
        Ok(Some(observation)) => observation,
        Ok(None) => {
            return Publication::unobserved(
                "forge not observed (majordomus served forge records what it holds)",
            )
        }
        Err(why) => return Publication::unobserved(format!("forge not observed: {why}")),
    };
    let tagged = tagged_at(root, release);
    let stamp = |at: u64| crate::peers::rfc3339(UNIX_EPOCH + Duration::from_secs(at));
    let judged = |state: Published, summary: String| Publication {
        observed_at: Some(observation.observed_at.clone()),
        tagged_at: tagged.map(stamp),
        ..Publication::of(state, summary)
    };
    let last = &observation.observed_at;
    let Some(observed) = crate::peers::parse_rfc3339(last) else {
        return judged(
            Published::Unobserved,
            format!("forge not observed: its record says no time it was made ({last})"),
        );
    };
    let age = |since: u64| Duration::from_secs(now.saturating_sub(since));
    let closes = |since: u64| since.saturating_add(PUBLISH_WINDOW.as_secs());
    let Some(forge) = observation.release(tag).filter(|r| !r.draft) else {
        let Some(tagged) = tagged else {
            return judged(
                Published::Unobserved,
                format!(
                    "forge not observed against {tag}: a lightweight tag carries no time, so this clone cannot tell when it was tagged"
                ),
            );
        };
        if observed < tagged {
            return judged(
                Published::Unobserved,
                format!("forge not observed since {tag} was tagged (last observed {last})"),
            );
        }
        if observed < closes(tagged) {
            return if now < closes(tagged) {
                judged(
                    Published::Publishing,
                    format!(
                        "{tag} tagged {} ago, its forge Release not published yet",
                        age_words(age(tagged))
                    ),
                )
            } else {
                judged(
                    Published::Unobserved,
                    format!(
                        "forge not observed since the hour after {tag} was tagged (last observed {last})"
                    ),
                )
            };
        }
        let draft = if observation.release(tag).is_some() {
            " (a draft only)"
        } else {
            ""
        };
        let record = if release.recorded {
            ""
        } else {
            ", then its record"
        };
        return judged(
            Published::Interrupted,
            format!(
                "{tag} tagged {} ago with no forge Release{draft} — the publish stopped after its tag (finish: create the Release for {tag}{record})",
                age_words(age(tagged))
            ),
        );
    };
    // the observation holds the Release, so it postdates the tag: the Release's own time starts
    // the deployment's window, else the tag's, else the observation's, which is no earlier
    let released = forge
        .published_at
        .as_deref()
        .and_then(crate::peers::parse_rfc3339)
        .or(tagged)
        .unwrap_or(observed);
    let commit = git(root, &["rev-parse", &format!("{}^{{commit}}", release.at)])
        .trim()
        .to_string();
    let Some(environment) = observation.release_environment() else {
        return Publication {
            forge_release: Some(forge.url.clone()),
            ..judged(
                Published::Published,
                format!(
                    "{tag} released; the forge deploys to no environment a release is judged by"
                ),
            )
        };
    };
    // a built site is dated against the tag, or, for a lightweight tag, against its commit,
    // which the tag does not predate: an earlier bound can only count a deployment as carrying
    let since = tagged.or_else(|| {
        git(root, &["log", "-1", "--format=%ct", &commit, "--"])
            .trim()
            .parse()
            .ok()
    });
    let carrying: Vec<&crate::deploy::observed::ObservedDeployment> = observation
        .deployments
        .iter()
        .filter(|d| d.environment == environment && carries(root, trunk, &commit, since, d))
        .collect();
    let deployed = carrying.iter().find(|d| d.deployed()).copied();
    let newest = carrying
        .iter()
        .max_by(|a, b| a.created_at.cmp(&b.created_at))
        .copied();
    let named = deployed.or(newest);
    let waited = age(released);
    let failed = newest.is_some_and(|d| d.failed());
    let (state, words) = match deployed {
        Some(d) => (
            Published::Published,
            format!(
                "{tag} released and deployed to {environment} at {}",
                short(&d.sha)
            ),
        ),
        None if !failed && observed < closes(released) && now < closes(released) => (
            Published::Publishing,
            match newest {
                Some(d) => format!(
                    "{tag} released {} ago, its deployment to {environment} not done yet ({}: {})",
                    age_words(waited),
                    short(&d.sha),
                    d.state
                ),
                None => format!(
                    "{tag} released {} ago, not deployed to {environment} yet",
                    age_words(waited)
                ),
            },
        ),
        None if !failed && observed < closes(released) => (
            Published::Unobserved,
            format!(
                "forge not observed since the hour after {tag} was released (last observed {last})"
            ),
        ),
        None => (
            Published::NotDeployed,
            format!(
                "{tag} released {} ago, not deployed — {environment} at {}: {} (finish: redeploy {tag}, then verify it)",
                age_words(waited),
                short(named.map_or(commit.as_str(), |d| d.sha.as_str())),
                named.map_or("none", |d| d.state.as_str())
            ),
        ),
    };
    Publication {
        forge_release: Some(forge.url.clone()),
        environment: Some(environment.to_string()),
        deployed_commit: Some(named.map_or(commit.clone(), |d| d.sha.clone())),
        deployment_state: named.map(|d| d.state.clone()),
        ..judged(state, words)
    }
}

/// When `release` was tagged, as an upper bound the windows can start from: the tagger's date
/// of an annotated tag. A lightweight tag carries no time of its own, and its commit's date is
/// only a lower bound (a commit made at 10:00 may be tagged and pushed at 11:30), so it is
/// `None`, as is a tag this clone does not hold.
fn tagged_at(root: &Path, release: &Released) -> Option<u64> {
    let tag = format!("refs/tags/{}", release.reference);
    git(root, &["for-each-ref", "--format=%(taggerdate:unix)", &tag])
        .trim()
        .parse()
        .ok()
}

/// Whether deployment `d` put the release at `commit` in place, or a newer one: a deployment of
/// a commit of the trunk carries it when it descends from it; one of a commit off the trunk (a
/// publishing branch such as `gh-pages`, which holds built sites, or a commit this clone lacks)
/// is dated by when it was made, and carries it when it was made no earlier than `since`, the
/// tag's time or its commit's.
fn carries(
    root: &Path,
    trunk: &str,
    commit: &str,
    since: Option<u64>,
    d: &crate::deploy::observed::ObservedDeployment,
) -> bool {
    if succeeds(root, &["merge-base", "--is-ancestor", &d.sha, trunk]) {
        succeeds(root, &["merge-base", "--is-ancestor", commit, &d.sha])
    } else {
        crate::peers::parse_rfc3339(&d.created_at)
            .zip(since)
            .is_some_and(|(at, since)| at >= since)
    }
}

/// Decide the version the public contract requires for the landed work, where it can be
/// measured: the release the trunk is measured from must be recorded, because the contract is
/// measured from a recorded release (ADR 0051), and this checkout must be at the trunk, because
/// the contract is this tree's. Otherwise `next_unmeasured` says which of the two it is not.
/// Nothing is decided when nothing has landed.
///
/// ```
/// use majordomus_cli::capability::registry::CapabilityRegistry;
/// use majordomus_cli::release::currency::{decide_next, measure};
/// let nowhere = tempfile::tempdir().unwrap();
/// let mut answer = measure(nowhere.path(), &[], std::time::SystemTime::now());
/// let registry = CapabilityRegistry::builder().build().unwrap();
/// decide_next(&mut answer, nowhere.path(), &registry, &[]);
/// assert_eq!((answer.next, answer.next_unmeasured), (None, None), "nothing landed, nothing decided");
/// ```
pub fn decide_next(
    answer: &mut Currency,
    root: &Path,
    registry: &CapabilityRegistry,
    objects: &[Object],
) {
    let Some(release) = answer.release.as_ref().filter(|_| answer.landed > 0) else {
        return;
    };
    let why = if release.recorded {
        away_from_trunk(root, answer.trunk.as_deref().unwrap_or_default())
    } else {
        Some(format!(
            "{} has no release record yet, and the contract is measured from a recorded release",
            release.reference
        ))
    };
    match why {
        Some(why) => answer.next_unmeasured = Some(why),
        None => {
            let report = super::version::select(root, registry, objects).report;
            answer.next = report.next;
            answer.next_unmeasured = report.contract_unreadable;
        }
    }
}

/// The newer of the recorded release and the newest tag the trunk contains.
fn newest(recorded: Option<super::compat::LastRelease>, tag: Option<String>) -> Option<Released> {
    let from_record = recorded.map(|r| Released {
        version: r.version,
        reference: r.reference,
        at: r.read_at,
        recorded: r.recorded,
    });
    let from_tag = tag.map(|t| Released {
        version: t.trim_start_matches('v').to_string(),
        reference: t.clone(),
        at: t,
        recorded: false,
    });
    match (from_record, from_tag) {
        (Some(r), Some(t)) if Version::parse(&t.version) > Version::parse(&r.version) => Some(t),
        (Some(r), _) => Some(r),
        (None, t) => t,
    }
}

/// The newest version tag whose commit the trunk contains.
fn newest_tag_on(root: &Path, trunk: &str) -> Option<String> {
    super::compat::tags(root)
        .into_iter()
        .rev()
        .find(|tag| succeeds(root, &["merge-base", "--is-ancestor", tag, trunk]))
}

/// Whether `rev` names a commit this clone holds.
fn resolves(root: &Path, rev: &str) -> bool {
    succeeds(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rev}^{{commit}}"),
        ],
    )
}

/// Why this checkout is not where `trunk` is, when it is not.
fn away_from_trunk(root: &Path, trunk: &str) -> Option<String> {
    let head = git(root, &["rev-parse", "HEAD"]);
    let there = git(root, &["rev-parse", trunk]);
    (head.trim() != there.trim()).then(|| {
        format!(
            "this checkout is at {}, not at {trunk} ({}): the contract is measured where the trunk is checked out",
            short(&head),
            short(&there)
        )
    })
}

fn short(sha: &str) -> &str {
    let sha = sha.trim();
    &sha[..sha.len().min(11)]
}

/// A release commit: what releasing writes (`chore(release): ...`), which no release ships.
fn is_release(change: &Change) -> bool {
    change.kind == ChangeKind::Chore && change.scope.as_deref() == Some("release")
}

/// One landing of the trunk's first-parent history.
#[derive(Debug, PartialEq, Eq)]
struct Landing<'a> {
    sha: &'a str,
    /// Its committer time, in seconds since the epoch: when it was made, which is no later than
    /// when it landed.
    at: u64,
    merge: bool,
}

/// The landings of `log` (`--format=%H %ct %P`), in its order. A line that is not one is left
/// out rather than guessed.
fn first_parents(log: &str) -> Vec<Landing<'_>> {
    log.lines()
        .filter_map(|line| {
            let mut words = line.split(' ');
            let sha = words.next().filter(|w| !w.is_empty())?;
            let at = words.next()?.parse().ok()?;
            Some(Landing {
                sha,
                at,
                merge: words.count() > 1,
            })
        })
        .collect()
}

/// Every landing in `range` that brought anything but release commits, oldest first: its
/// commit and its commit time.
fn landings(root: &Path, range: &str) -> Vec<(String, u64)> {
    let log = git(
        root,
        &[
            "log",
            "--first-parent",
            "--reverse",
            "--format=%H %ct %P",
            range,
        ],
    );
    first_parents(&log)
        .into_iter()
        .filter(|l| brings_work(root, l))
        .map(|l| (l.sha.to_string(), l.at))
        .collect()
}

/// When this clone's `trunk` first held `sha`, from the trunk's reflog: the time of the oldest
/// entry of the run of entries, newest first, that contain it. `None` when no entry contains
/// it, or when every entry does, because then the reflog does not show it arrive (the clone
/// was made after it landed, or its reflog was expired).
fn first_seen(root: &Path, trunk: &str, sha: &str) -> Option<u64> {
    let log = git(
        root,
        &["reflog", "show", "--date=unix", "--format=%H %gd", trunk],
    );
    let mut seen = None;
    for (held, at) in reflog_entries(&log) {
        if succeeds(root, &["merge-base", "--is-ancestor", sha, held]) {
            seen = Some(at);
        } else {
            return seen;
        }
    }
    None
}

/// The entries of `git reflog show --date=unix --format='%H %gd'`, newest first, as git lists
/// them: the commit each entry set the ref to, and when, in seconds since the epoch. A line that
/// is not one is left out rather than guessed.
fn reflog_entries(log: &str) -> Vec<(&str, u64)> {
    log.lines()
        .filter_map(|line| {
            let (sha, selector) = line.split_once(' ')?;
            let at = selector
                .rsplit_once("@{")?
                .1
                .strip_suffix('}')?
                .parse()
                .ok()?;
            Some((sha, at))
        })
        .collect()
}

/// Whether a landing brought a commit that is not a release commit: a merge, every commit its
/// second parent added; a commit made on the trunk, itself.
fn brings_work(root: &Path, landing: &Landing<'_>) -> bool {
    let range = if landing.merge {
        format!("{0}^1..{0}", landing.sha)
    } else {
        format!("{}^!", landing.sha)
    };
    git(root, &["log", "--no-merges", "--format=%s", &range])
        .lines()
        .any(|subject| !is_release(&super::commits::parse("", subject, "")))
}

fn summary(
    stance: Stance,
    landed: usize,
    landings: usize,
    release: &Released,
    trunk: &str,
    waited: Option<Duration>,
    how: Option<LandedAt>,
) -> String {
    let unrecorded = if release.recorded {
        ""
    } else {
        " (tagged, its record not landed yet)"
    };
    match stance {
        Stance::Current => format!(
            "{trunk} holds no landed work past {}{unrecorded}",
            release.reference
        ),
        _ => {
            let waited = waited.unwrap_or_default();
            let mut s = format!(
                "{landed} landed commit(s) in {landings} landing(s) wait past {}{unrecorded} on {trunk}",
                release.reference
            );
            match how {
                Some(LandedAt::Commit) => s.push_str(&format!(
                    ", the oldest for at most {}: this clone holds no record of when it landed, so its commit time bounds the wait",
                    age_words(waited)
                )),
                _ => s.push_str(&format!(
                    ", the oldest for {} since this clone saw it land",
                    age_words(waited)
                )),
            }
            if stance == Stance::Overdue {
                s.push_str(&format!(
                    ", longer than the {} a release may wait",
                    age_words(OVERDUE_AFTER)
                ));
            } else if how == Some(LandedAt::Commit) && waited >= OVERDUE_AFTER {
                s.push_str(&format!(
                    "; that bound is past the {} a release may wait, which alone makes nothing overdue",
                    age_words(OVERDUE_AFTER)
                ));
            }
            s
        }
    }
}

/// A wait in the words a person reads it in: minutes, then hours, then days.
fn age_words(waited: Duration) -> String {
    let minutes = waited.as_secs() / 60;
    match (minutes / (24 * 60), (minutes / 60) % 24, minutes % 60) {
        (0, 0, m) => format!("{m} min"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default()
}

fn succeeds(root: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .is_ok_and(|out| out.status.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const HOUR: u64 = 60 * 60;

    /// A clone of a bare origin, its trunk `master`, with every commit dated `at`.
    struct Fixture {
        dir: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Fixture {
            let dir = tempfile::tempdir().expect("a temporary directory");
            let clone = Fixture { dir };
            clone.run(
                &[
                    "init",
                    "-q",
                    "--bare",
                    "--initial-branch=master",
                    "origin.git",
                ],
                0,
            );
            clone.run(&["clone", "-q", "origin.git", "work"], 0);
            clone.git(&["config", "user.email", "t@example.com"], 0);
            clone.git(&["config", "user.name", "t"], 0);
            clone
        }

        fn work(&self) -> std::path::PathBuf {
            self.dir.path().join("work")
        }

        fn command(&self, cwd: &Path, args: &[&str], at: u64) -> String {
            let out = Command::new("git")
                .current_dir(cwd)
                .args(args)
                .env("GIT_AUTHOR_DATE", format!("@{at} +0000"))
                .env("GIT_COMMITTER_DATE", format!("@{at} +0000"))
                .output()
                .expect("git runs");
            assert!(out.status.success(), "git {args:?}: {out:?}");
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        }

        fn run(&self, args: &[&str], at: u64) -> String {
            self.command(self.dir.path(), args, at)
        }

        fn git(&self, args: &[&str], at: u64) -> String {
            self.command(&self.work(), args, at)
        }

        /// A commit of `subject` on the checked-out branch, dated `at`, and its sha.
        fn commit(&self, subject: &str, at: u64) -> String {
            self.git(&["commit", "-q", "--allow-empty", "-m", subject], at);
            self.git(&["rev-parse", "HEAD"], at)
        }

        /// Push the checked-out branch to the trunk and fetch it back, at `at`: the time the
        /// remote-tracking trunk's reflog records the landing at.
        fn push(&self, at: u64) {
            self.git(&["push", "-q", "origin", "HEAD:master", "--tags"], at);
            self.git(&["fetch", "-q", "origin"], at);
        }
    }

    /// A release record object of the layer's own kind, naming `commit`.
    fn record(version: &str, commit: &str) -> Object {
        let mut metadata = serde_json::Map::new();
        metadata.insert("version".into(), version.into());
        metadata.insert("tag".into(), format!("v{version}").into());
        metadata.insert("commit".into(), commit.into());
        Object {
            kind: super::super::changelog::RELEASE_KIND.into(),
            identity: format!("v{version}"),
            uri: format!("majordomus://release-record/v{version}"),
            title: None,
            description: None,
            metadata: Value::Object(metadata),
            body: String::new(),
            content: String::new(),
            media_type: "application/yaml",
            provenance: crate::model::Provenance {
                path: format!(".ai/repo/releases/v{version}.yaml"),
                directory: ".ai/repo/releases".into(),
                source_class: "release".into(),
                section: None,
                bytes: 0,
                member: None,
            },
        }
    }

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    /// A release with nothing landed past it is current; a fix landed past it is owed, then
    /// overdue once it has waited past the threshold; a release commit is no landed work; and a
    /// tag pushed past the record is the release the trunk is measured from.
    #[test]
    fn landed_work_past_the_release_is_owed_then_overdue() {
        let c = Fixture::new();
        let t0 = 1_700_000_000;
        let released = c.commit("feat: the first", t0);
        c.git(&["tag", "v0.1.0"], t0);
        c.push(t0);
        let objects = vec![record("0.1.0", &released)];
        let work = c.work();

        let current = measure(&work, &objects, at(t0 + HOUR));
        assert_eq!(current.stance, Stance::Current, "{}", current.summary);
        assert_eq!(current.trunk.as_deref(), Some("origin/master"));
        assert!(current.release.as_ref().is_some_and(|r| r.recorded));
        assert!(current.summary.contains("no landed work past v0.1.0"));

        c.commit("fix: the second", t0 + 2 * HOUR);
        c.commit("chore(release): record v0.1.0", t0 + 2 * HOUR);
        c.push(t0 + 2 * HOUR);
        let owed = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(owed.stance, Stance::Owed, "{}", owed.summary);
        assert_eq!(owed.landed, 1, "the release commit is no landed work");
        assert_eq!(
            owed.landings, 1,
            "the release commit's landing brought no work"
        );
        assert_eq!(owed.waited_seconds, Some(HOUR));
        assert_eq!(owed.landed_at, Some(LandedAt::Reflog));
        assert_eq!(owed.changes[0].subject, "the second");
        assert!(owed.oldest_landing.is_some());
        assert!(owed
            .summary
            .contains("1 landed commit(s) in 1 landing(s) wait past v0.1.0"));

        let overdue = measure(&work, &objects, at(t0 + 2 * HOUR + OVERDUE_AFTER.as_secs()));
        assert_eq!(overdue.stance, Stance::Overdue);
        assert!(
            overdue.summary.contains("longer than the 6 h 0 min"),
            "{}",
            overdue.summary
        );

        c.git(&["tag", "v0.1.1"], 0);
        c.push(t0 + 3 * HOUR);
        let tagged = measure(&work, &objects, at(t0 + 30 * HOUR));
        assert_eq!(tagged.stance, Stance::Current, "{}", tagged.summary);
        let release = tagged.release.expect("the tag");
        assert_eq!(
            (release.reference.as_str(), release.recorded),
            ("v0.1.1", false)
        );
        assert!(tagged.summary.contains("record not landed yet"));
    }

    /// A top composed hours before it lands waits from when it reached the trunk, as this
    /// clone's reflog saw it. Where the reflog does not show it arrive, its commit time bounds
    /// the wait, and that bound alone never makes the work overdue (the plan critique of
    /// 2026-10-19).
    #[test]
    fn a_landing_waits_from_when_it_reached_the_trunk() {
        let c = Fixture::new();
        let t0 = 1_700_000_000;
        let released = c.commit("feat: the first", t0);
        c.push(t0);
        let objects = vec![record("0.1.0", &released)];
        let work = c.work();

        // composed at t0 + 1 h, pushed to the trunk at t0 + 7 h
        c.commit("fix: a top composed long before it landed", t0 + HOUR);
        c.push(t0 + 7 * HOUR);
        let landed = measure(&work, &objects, at(t0 + 8 * HOUR));
        assert_eq!(
            landed.landed_at,
            Some(LandedAt::Reflog),
            "{}",
            landed.summary
        );
        assert_eq!(
            landed.waited_seconds,
            Some(HOUR),
            "from the push, not the commit"
        );
        assert_eq!(landed.stance, Stance::Owed, "{}", landed.summary);
        assert!(
            landed.summary.contains("since this clone saw it land"),
            "{}",
            landed.summary
        );

        // the same landing in a clone whose reflog does not show it arrive
        std::fs::remove_file(work.join(".git/logs/refs/remotes/origin/master"))
            .expect("the trunk's reflog");
        let bounded = measure(&work, &objects, at(t0 + 8 * HOUR));
        assert_eq!(
            bounded.landed_at,
            Some(LandedAt::Commit),
            "{}",
            bounded.summary
        );
        assert_eq!(
            bounded.waited_seconds,
            Some(7 * HOUR),
            "an upper bound, from the commit"
        );
        assert_eq!(
            bounded.stance,
            Stance::Owed,
            "a bound alone is never overdue: {}",
            bounded.summary
        );
        assert!(
            bounded.summary.contains("at most 7 h 0 min"),
            "{}",
            bounded.summary
        );
        assert!(
            bounded
                .summary
                .contains("which alone makes nothing overdue"),
            "{}",
            bounded.summary
        );
    }

    /// A reflog line that is not an entry is left out rather than guessed.
    #[test]
    fn a_reflog_line_that_is_not_an_entry_is_left_out() {
        // a blank line, no selector, no time, a selector with no braces, an unclosed one, a time
        // that is no number, and the entries around them
        let log = "a origin/master@{1700003600}\nb origin/master@{1700000100}\n\nc\nf origin/master\ng origin/master@{12\nd origin/master@{x}\ne origin/master@{1}";
        assert_eq!(
            reflog_entries(log),
            vec![("a", 1_700_003_600), ("b", 1_700_000_100), ("e", 1)]
        );
    }

    /// A merge is one landing, whatever it brought; a merge that brought only release commits
    /// is none.
    #[test]
    fn a_merge_is_one_landing_and_a_release_merge_is_none() {
        let c = Fixture::new();
        let t0 = 1_700_000_000;
        let released = c.commit("feat: the first", t0);
        c.push(t0);
        let objects = vec![record("0.1.0", &released)];
        c.git(&["checkout", "-q", "-b", "side"], 0);
        c.commit("fix: one", t0 + HOUR);
        c.commit("fix: two", t0 + HOUR);
        c.git(&["checkout", "-q", "master"], 0);
        c.git(
            &["merge", "-q", "--no-ff", "-m", "merge: side", "side"],
            t0 + 2 * HOUR,
        );
        c.push(t0 + 2 * HOUR);
        c.git(&["checkout", "-q", "-b", "record"], 0);
        c.commit("chore(release): record v0.1.0", t0 + 3 * HOUR);
        c.git(&["checkout", "-q", "master"], 0);
        c.git(
            &["merge", "-q", "--no-ff", "-m", "merge: record", "record"],
            t0 + 3 * HOUR,
        );
        c.push(t0 + 3 * HOUR);
        let answer = measure(&c.work(), &objects, at(t0 + 4 * HOUR));
        assert_eq!(
            (answer.landed, answer.landings),
            (2, 1),
            "{}",
            answer.summary
        );
        assert_eq!(
            answer.waited_seconds,
            Some(2 * HOUR),
            "from the merge, not the commits"
        );
    }

    /// What cannot be measured says why: no trunk, or no release this clone can read.
    #[test]
    fn what_cannot_be_measured_says_why() {
        let nowhere = tempfile::tempdir().unwrap();
        let answer = measure(nowhere.path(), &[], SystemTime::now());
        assert_eq!(answer.stance, Stance::Unknown);
        assert!(answer.release.is_none() && answer.trunk.is_none());

        let c = Fixture::new();
        c.commit("feat: the first", 1_700_000_000);
        c.push(1_700_000_000);
        let unreleased = measure(&c.work(), &[], SystemTime::now());
        assert_eq!(unreleased.stance, Stance::Unknown);
        assert!(unreleased
            .summary
            .contains("no release to measure origin/master from"));
        let elsewhere = measure(
            &c.work(),
            &[record("0.1.0", &"f".repeat(40))],
            SystemTime::now(),
        );
        assert_eq!(
            elsewhere.stance,
            Stance::Unknown,
            "a record of a commit this clone lacks"
        );
    }

    /// The version is decided only for landed work, from a recorded release, at the trunk; each
    /// other case says which it is not.
    #[test]
    fn the_version_is_decided_only_where_the_contract_can_be_measured() {
        let c = Fixture::new();
        let t0 = 1_700_000_000;
        let released = c.commit("feat: the first", t0);
        c.push(t0);
        let registry = CapabilityRegistry::builder().build().unwrap();
        let objects = vec![record("0.1.0", &released)];
        let work = c.work();

        let mut nothing = measure(&work, &objects, at(t0));
        decide_next(&mut nothing, &work, &registry, &objects);
        assert_eq!(
            (nothing.next.as_ref(), nothing.next_unmeasured.as_ref()),
            (None, None)
        );

        c.commit("fix: the second", t0 + HOUR);
        c.push(t0 + HOUR);
        let mut here = measure(&work, &objects, at(t0 + HOUR));
        decide_next(&mut here, &work, &registry, &objects);
        // this fixture published no registry, so the contract's own refusal is carried
        assert!(here.next.is_none());
        assert!(here.next_unmeasured.is_some(), "{here:?}");

        c.git(&["checkout", "-q", "-b", "side"], 0);
        c.commit("fix: elsewhere", t0 + HOUR);
        let mut away = measure(&work, &objects, at(t0 + HOUR));
        decide_next(&mut away, &work, &registry, &objects);
        assert!(away
            .next_unmeasured
            .as_deref()
            .is_some_and(|w| w.contains("not at origin/master")));

        c.git(&["checkout", "-q", "master"], 0);
        c.git(&["tag", "v0.1.1"], 0);
        c.commit("fix: after the tag", t0 + 2 * HOUR);
        c.push(t0 + 2 * HOUR);
        let mut unrecorded = measure(&work, &objects, at(t0 + 2 * HOUR));
        decide_next(&mut unrecorded, &work, &registry, &objects);
        assert!(unrecorded
            .next_unmeasured
            .as_deref()
            .is_some_and(|w| w.contains("v0.1.1 has no release record yet")));
    }

    /// The newer of a record and a tag is the release; a lone record or tag is it; none is none.
    #[test]
    fn the_newer_of_the_record_and_the_tag_is_the_release() {
        let last = |version: &str| super::super::compat::LastRelease {
            version: version.into(),
            reference: format!("v{version}"),
            read_at: "c0ffee".into(),
            recorded: true,
        };
        let newer = newest(Some(last("0.1.0")), Some("v0.2.0".into())).unwrap();
        assert_eq!(
            (newer.reference.as_str(), newer.recorded),
            ("v0.2.0", false)
        );
        let older = newest(Some(last("0.3.0")), Some("v0.2.0".into())).unwrap();
        assert_eq!((older.at.as_str(), older.recorded), ("c0ffee", true));
        assert_eq!(newest(Some(last("0.1.0")), None).unwrap().version, "0.1.0");
        assert_eq!(newest(None, Some("v0.1.0".into())).unwrap().at, "v0.1.0");
        assert_eq!(newest(None, None), None);
    }

    /// A log line that is not a landing is left out rather than guessed.
    #[test]
    fn a_line_that_is_not_a_landing_is_left_out() {
        let log = "a 10 p\nb 20 p q\n\nc\nd x\n";
        assert_eq!(
            first_parents(log),
            vec![
                Landing {
                    sha: "a",
                    at: 10,
                    merge: false
                },
                Landing {
                    sha: "b",
                    at: 20,
                    merge: true
                },
            ]
        );
    }

    /// A wait reads in minutes, then hours, then days; every stance has its word.
    #[test]
    fn a_wait_and_a_stance_read_as_words() {
        assert_eq!(age_words(Duration::from_secs(59)), "0 min");
        assert_eq!(age_words(Duration::from_secs(3 * HOUR + 120)), "3 h 2 min");
        assert_eq!(age_words(Duration::from_secs(50 * HOUR)), "2 d 2 h");
        for (stance, word) in [
            (Stance::Current, "current"),
            (Stance::Owed, "owed"),
            (Stance::Overdue, "overdue"),
            (Stance::Interrupted, "interrupted"),
            (Stance::NotDeployed, "not_deployed"),
            (Stance::Unknown, "unknown"),
        ] {
            assert_eq!(stance.as_str(), word);
        }
        assert_eq!(short(" 0123456789abcdef \n"), "0123456789a");
    }

    // ------------------------------------------------------------ I4332: how far it published

    use crate::deploy::observed::{DeploymentObservation, ObservedDeployment, ObservedRelease};

    /// A trunk released at v1.1.0 (recorded, at t0 - 1 h) whose newest tag, `tag`, annotated at
    /// t0, is on the commit made at t0, pushed at t0: the fixture, the tagged commit and t0.
    fn tagged(tag: &str) -> (Fixture, String, u64, Vec<Object>) {
        let c = Fixture::new();
        let t0 = 1_700_000_000;
        let first = c.commit("feat: the first", t0 - HOUR);
        c.git(&["tag", "v1.1.0"], 0);
        let sha = c.commit("feat: the second", t0);
        c.git(&["tag", "-a", "-m", tag, tag], t0);
        c.push(t0);
        (c, sha, t0, vec![record("1.1.0", &first)])
    }

    /// A forge release of `tag`.
    fn forge(tag: &str, draft: bool, published: Option<u64>) -> ObservedRelease {
        ObservedRelease {
            tag: tag.into(),
            name: None,
            published_at: published.map(|t| crate::peers::rfc3339(at(t))),
            url: format!("https://forge.example/o/r/releases/tag/{tag}"),
            prerelease: tag.contains('-'),
            draft,
        }
    }

    /// A deployment of `sha` to `environment`, made at `created`, ended `state`.
    fn deployment(environment: &str, sha: &str, state: &str, created: u64) -> ObservedDeployment {
        ObservedDeployment {
            id: format!("{created}"),
            environment: environment.into(),
            sha: sha.into(),
            git_ref: None,
            created_at: crate::peers::rfc3339(at(created)),
            creator: None,
            state: state.into(),
            environment_url: None,
            log_url: None,
        }
    }

    /// Record what the forge was observed to hold at `observed` in the fixture's clone.
    fn observe(
        c: &Fixture,
        observed: u64,
        releases: Vec<ObservedRelease>,
        deployments: Vec<ObservedDeployment>,
    ) {
        crate::deploy::observed::store(
            &c.work(),
            &DeploymentObservation {
                schema: crate::deploy::observed::SCHEMA,
                repository: "o/r".into(),
                repository_url: "https://forge.example/o/r".into(),
                observed_at: crate::peers::rfc3339(at(observed)),
                deployments,
                releases,
                merged_pull_requests: None,
            },
        )
        .expect("the observation is recorded");
    }

    const WINDOW: u64 = PUBLISH_WINDOW.as_secs();

    /// The acceptance's first criterion: a trunk tag v1.2.0 with forge releases up to v1.1.0,
    /// observed the window or more after the tag, is interrupted, its sentence naming the
    /// finishing step; a draft of it is no Release; a recorded release owes no record (I4332).
    #[test]
    fn a_tag_with_no_forge_release_is_interrupted() {
        let (c, _, t0, objects) = tagged("v1.2.0");
        let work = c.work();
        observe(
            &c,
            t0 + WINDOW,
            vec![forge("v1.1.0", false, Some(t0 - HOUR))],
            vec![],
        );

        let stopped = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(stopped.stance, Stance::Interrupted, "{}", stopped.summary);
        assert_eq!(
            stopped.summary,
            "v1.2.0 tagged 3 h 0 min ago with no forge Release — the publish stopped after its tag (finish: create the Release for v1.2.0, then its record)"
        );
        let p = stopped.publication.expect("judged");
        assert_eq!(p.state, Published::Interrupted);
        assert_eq!(p.tagged_at.as_deref(), Some("2023-11-14T22:13:20Z"));
        assert_eq!(p.observed_at.as_deref(), Some("2023-11-14T23:13:20Z"));
        assert_eq!(p.forge_release, None);

        observe(
            &c,
            t0 + WINDOW,
            vec![
                forge("v1.2.0", true, None),
                forge("v1.1.0", false, Some(t0 - HOUR)),
            ],
            vec![],
        );
        let draft = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(draft.stance, Stance::Interrupted);
        assert!(
            draft
                .summary
                .contains("with no forge Release (a draft only) — "),
            "{}",
            draft.summary
        );

        let mut recorded = objects.clone();
        recorded.push(record(
            "1.2.0",
            &c.git(&["rev-parse", "v1.2.0^{commit}"], 0),
        ));
        let owes_no_record = measure(&work, &recorded, at(t0 + 3 * HOUR));
        assert_eq!(owes_no_record.stance, Stance::Interrupted);
        assert!(
            owes_no_record
                .summary
                .ends_with("(finish: create the Release for v1.2.0)"),
            "{}",
            owes_no_record.summary
        );
    }

    /// The review's case: an observation made while the publish ran (no Release yet two minutes
    /// after the tag, a deployment in progress two minutes after the Release) is still
    /// publishing while the window is open, and not observed since the window closed once it
    /// has, never a half-state (I4332).
    #[test]
    fn a_mid_publish_observation_is_never_a_fault() {
        let (c, sha, t0, objects) = tagged("v1.2.0");
        let work = c.work();
        observe(
            &c,
            t0 + 120,
            vec![forge("v1.1.0", false, Some(t0 - HOUR))],
            vec![],
        );
        let running = measure(&work, &objects, at(t0 + WINDOW - 1));
        assert_eq!(running.stance, Stance::Current, "{}", running.summary);
        assert_eq!(running.publication.unwrap().state, Published::Publishing);
        assert_eq!(
            running.summary,
            "origin/master holds no landed work past v1.2.0 (tagged, its record not landed yet); v1.2.0 tagged 59 min ago, its forge Release not published yet"
        );
        let later = measure(&work, &objects, at(t0 + WINDOW));
        assert_eq!(later.stance, Stance::Current, "{}", later.summary);
        assert_eq!(later.publication.unwrap().state, Published::Unobserved);
        assert!(
            later.summary.ends_with(
                "; forge not observed since the hour after v1.2.0 was tagged (last observed 2023-11-14T22:15:20Z)"
            ),
            "{}",
            later.summary
        );
        // one second short of the window is still mid-publish; at the window it is a finding
        observe(&c, t0 + WINDOW - 1, vec![], vec![]);
        assert_eq!(
            measure(&work, &objects, at(t0 + 3 * HOUR)).stance,
            Stance::Current
        );
        observe(&c, t0 + WINDOW, vec![], vec![]);
        assert_eq!(
            measure(&work, &objects, at(t0 + 3 * HOUR)).stance,
            Stance::Interrupted
        );

        let release = vec![forge("v1.2.0", false, Some(t0 + 600))];
        observe(
            &c,
            t0 + 720,
            release.clone(),
            vec![deployment("github-pages", &sha, "in_progress", t0 + 660)],
        );
        let deploying = measure(&work, &objects, at(t0 + 600 + WINDOW - 1));
        assert_eq!(deploying.stance, Stance::Current, "{}", deploying.summary);
        assert!(
            deploying.summary.ends_with(&format!(
                "; v1.2.0 released 59 min ago, its deployment to github-pages not done yet ({}: in_progress)",
                &sha[..11]
            )),
            "{}",
            deploying.summary
        );
        let closed = measure(&work, &objects, at(t0 + 600 + WINDOW));
        assert_eq!(
            closed.publication.unwrap().state,
            Published::Unobserved,
            "the hour has closed"
        );
        let unseen = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(unseen.stance, Stance::Current, "{}", unseen.summary);
        assert!(
            unseen.summary.ends_with(
                "; forge not observed since the hour after v1.2.0 was released (last observed 2023-11-14T22:25:20Z)"
            ),
            "{}",
            unseen.summary
        );
        observe(
            &c,
            t0 + 600 + WINDOW - 1,
            release.clone(),
            vec![deployment("github-pages", &sha, "in_progress", t0 + 660)],
        );
        assert_eq!(
            measure(&work, &objects, at(t0 + 3 * HOUR)).stance,
            Stance::Current
        );
        observe(
            &c,
            t0 + 600 + WINDOW,
            release,
            vec![deployment("github-pages", &sha, "in_progress", t0 + 660)],
        );
        let stalled = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(stalled.stance, Stance::NotDeployed, "{}", stalled.summary);
        assert!(
            stalled
                .summary
                .contains(": in_progress (finish: redeploy v1.2.0"),
            "{}",
            stalled.summary
        );
    }

    /// The observation comes from another host, whose clock this reader's may trail: an
    /// observation made at the hour's close, or after it, that holds no successful deployment
    /// is a finding even while this clock still reads before the close, 30 s behind the
    /// observer's. The reader's clock alone would call it still publishing (I4332).
    #[test]
    fn a_reader_whose_clock_trails_the_observer_judges_as_of_the_observation() {
        let (c, sha, t0, objects) = tagged("v1.2.0");
        let work = c.work();
        let released = t0 + 600;
        let release = vec![forge("v1.2.0", false, Some(released))];
        let running = vec![deployment("github-pages", &sha, "in_progress", t0 + 660)];
        for observed in [released + WINDOW, released + WINDOW + 10] {
            observe(&c, observed, release.clone(), running.clone());
            let behind = measure(&work, &objects, at(observed - 30));
            assert_eq!(
                behind.stance,
                Stance::NotDeployed,
                "observed at {observed}, read 30 s earlier: {}",
                behind.summary
            );
            assert!(
                behind
                    .summary
                    .contains(": in_progress (finish: redeploy v1.2.0"),
                "{}",
                behind.summary
            );
        }
        // the same trailing clock, an observation inside the hour: still publishing
        observe(&c, released + WINDOW - 1, release, running);
        let inside = measure(&work, &objects, at(released + WINDOW - 31));
        assert_eq!(inside.publication.unwrap().state, Published::Publishing);
    }

    /// A lightweight tag carries no time: with no Release observed nothing is judged, however
    /// late the observation; with its Release observed, the deployment is judged from the
    /// Release, and a built site is dated against the tag's commit (I4332).
    #[test]
    fn a_lightweight_tag_is_judged_only_from_its_release() {
        let c = Fixture::new();
        let t0 = 1_700_000_000;
        let first = c.commit("feat: the first", t0 - HOUR);
        c.commit("feat: the second", t0);
        c.git(&["tag", "v1.2.0"], 0);
        c.push(t0 + 2 * HOUR);
        let objects = vec![record("1.1.0", &first)];
        let work = c.work();
        observe(&c, t0 + HOUR, vec![], vec![]);
        let answer = measure(&work, &objects, at(t0 + 5 * HOUR));
        assert_eq!(answer.stance, Stance::Current, "{}", answer.summary);
        let p = answer.publication.unwrap();
        assert_eq!((p.state, p.tagged_at), (Published::Unobserved, None));
        assert_eq!(
            p.summary,
            "forge not observed against v1.2.0: a lightweight tag carries no time, so this clone cannot tell when it was tagged"
        );

        let built = "b".repeat(40);
        observe(
            &c,
            t0 + 3 * HOUR,
            vec![forge("v1.2.0", false, Some(t0 + 2 * HOUR))],
            vec![deployment("github-pages", &built, "success", t0)],
        );
        let released = measure(&work, &objects, at(t0 + 5 * HOUR));
        assert_eq!(
            released.publication.unwrap().state,
            Published::Published,
            "made as its commit was"
        );
        observe(
            &c,
            t0 + 3 * HOUR,
            vec![forge("v1.2.0", false, Some(t0 + 2 * HOUR))],
            vec![deployment("github-pages", &built, "success", t0 - 1)],
        );
        let older = measure(&work, &objects, at(t0 + 5 * HOUR));
        assert_eq!(older.stance, Stance::NotDeployed, "{}", older.summary);
        assert!(
            older.summary.starts_with("v1.2.0 released 3 h 0 min ago"),
            "{}",
            older.summary
        );
    }

    /// A `-dev.N` pre-release tag is judged by its own forge Release: a pre-release Release of
    /// it is a Release, and neither its final's nor another dev number's is (I4332, #3212).
    #[test]
    fn a_pre_release_tag_is_judged_by_its_own_release() {
        let (c, sha, t0, objects) = tagged("v1.2.0-dev.1");
        let work = c.work();
        observe(
            &c,
            t0 + WINDOW,
            vec![
                forge("v1.2.0-dev.10", false, Some(t0)),
                forge("v1.2.0", false, Some(t0)),
                forge("v1.1.0", false, Some(t0 - HOUR)),
            ],
            vec![],
        );
        let missing = measure(&work, &objects, at(t0 + 2 * HOUR));
        assert_eq!(missing.stance, Stance::Interrupted, "{}", missing.summary);
        assert!(missing
            .summary
            .starts_with("v1.2.0-dev.1 tagged 2 h 0 min ago"));

        observe(
            &c,
            t0 + WINDOW,
            vec![forge("v1.2.0-dev.1", false, Some(t0 + 600))],
            vec![deployment("github-pages", &sha, "success", t0 + 900)],
        );
        let released = measure(&work, &objects, at(t0 + 2 * HOUR));
        assert_eq!(released.stance, Stance::Current, "{}", released.summary);
        let p = released.publication.unwrap();
        assert_eq!(p.state, Published::Published);
        assert_eq!(
            p.forge_release.as_deref(),
            Some("https://forge.example/o/r/releases/tag/v1.2.0-dev.1")
        );
    }

    /// The acceptance's second criterion: a forge Release, a successful deployment of its commit
    /// and no record read as today's "tagged, its record not landed yet", and nothing more.
    #[test]
    fn a_released_and_deployed_tag_reads_as_today() {
        let (c, sha, t0, objects) = tagged("v1.2.0");
        let work = c.work();
        observe(
            &c,
            t0 + 2 * HOUR,
            vec![forge("v1.2.0", false, Some(t0 + 600))],
            vec![
                deployment("github-pages", &sha, "failure", t0 + 700),
                deployment("github-pages", &sha, "success", t0 + 800),
                deployment("github-pages", &sha, "failure", t0 + 900),
            ],
        );
        let answer = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(answer.stance, Stance::Current);
        assert_eq!(
            answer.summary,
            "origin/master holds no landed work past v1.2.0 (tagged, its record not landed yet)"
        );
        let p = answer.publication.unwrap();
        assert_eq!(
            p.state,
            Published::Published,
            "any success that carries it: {p:?}"
        );
        assert_eq!(p.deployment_state.as_deref(), Some("success"));
        assert_eq!(p.deployed_commit.as_deref(), Some(sha.as_str()));
        assert_eq!(p.environment.as_deref(), Some("github-pages"));
        assert_eq!(
            p.summary,
            format!(
                "v1.2.0 released and deployed to github-pages at {}",
                &sha[..11]
            )
        );
    }

    /// The acceptance's third criterion: a Release whose deployment of its commit failed, and
    /// none newer, is not deployed at once, naming the environment, the commit and the state;
    /// the newest that carries it is the one named; no deployment at all is "none" in an
    /// observation made the window or more after the Release, and still publishing in one made
    /// before while the window is open (I4332).
    #[test]
    fn a_release_whose_deployment_failed_is_not_deployed() {
        let (c, sha, t0, objects) = tagged("v1.2.0");
        let work = c.work();
        let release = vec![forge("v1.2.0", false, Some(t0 + 600))];
        observe(
            &c,
            t0 + 1000,
            release.clone(),
            vec![
                deployment("github-pages", &sha, "error", t0 + 700),
                deployment("github-pages", &sha, "failure", t0 + 900),
                deployment("github-pages", &sha, "queued", t0 + 800),
            ],
        );
        let failed = measure(&work, &objects, at(t0 + 1200));
        assert_eq!(
            failed.stance,
            Stance::NotDeployed,
            "a failure is not waited for: {}",
            failed.summary
        );
        assert_eq!(
            failed.summary,
            format!(
                "v1.2.0 released 10 min ago, not deployed — github-pages at {}: failure (finish: redeploy v1.2.0, then verify it)",
                &sha[..11]
            )
        );
        let p = failed.publication.unwrap();
        assert_eq!(
            (p.deployment_state.as_deref(), p.environment.as_deref()),
            (Some("failure"), Some("github-pages"))
        );

        // the one environment is the release's, and its only deployment, a built site made
        // before the tag, does not carry it
        let built = "b".repeat(40);
        let elsewhere = vec![deployment("other", &built, "success", t0 - 10)];
        observe(&c, t0 + 600 + WINDOW, release.clone(), elsewhere.clone());
        let none = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(none.stance, Stance::NotDeployed, "{}", none.summary);
        assert!(
            none.summary.contains(&format!(
                "not deployed — other at {}: none (finish",
                &sha[..11]
            )),
            "{}",
            none.summary
        );
        let p = none.publication.unwrap();
        assert_eq!(
            (p.deployment_state, p.deployed_commit.as_deref()),
            (None, Some(sha.as_str()))
        );
        observe(&c, t0 + 700, release.clone(), elsewhere);
        let soon = measure(&work, &objects, at(t0 + 600 + WINDOW - 1));
        assert_eq!(soon.stance, Stance::Current);
        assert!(
            soon.summary
                .ends_with("; v1.2.0 released 59 min ago, not deployed to other yet"),
            "{}",
            soon.summary
        );
    }

    /// A Release with no publication time is dated by its annotated tag (I4332).
    #[test]
    fn a_release_with_no_time_of_its_own_is_dated_by_its_tag() {
        let (c, sha, t0, objects) = tagged("v1.2.0");
        let work = c.work();
        let release = vec![forge("v1.2.0", false, None)];
        let pending = vec![deployment("github-pages", &sha, "pending", t0 + 60)];
        observe(&c, t0 + WINDOW - 1, release.clone(), pending.clone());
        let unseen = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(unseen.publication.unwrap().state, Published::Unobserved);
        observe(&c, t0 + WINDOW, release, pending);
        let stalled = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(stalled.stance, Stance::NotDeployed, "{}", stalled.summary);
        assert!(
            stalled.summary.starts_with("v1.2.0 released 3 h 0 min ago"),
            "{}",
            stalled.summary
        );
    }

    /// A deployment carries the release when it deployed a trunk commit that descends from the
    /// tag's, never an older one; one off the trunk (a built-site branch such as gh-pages, or a
    /// commit this clone lacks) carries it when it was made no earlier than the tag (I4332).
    #[test]
    fn a_deployment_carries_the_release_by_descent_or_by_its_time() {
        let (c, sha, t0, objects) = tagged("v1.2.0");
        let work = c.work();
        let older = c.git(&["rev-parse", "v1.1.0"], 0);
        let newer = c.commit("fix: after the tag", t0 + 60);
        c.push(t0 + 60);
        let release = vec![forge("v1.2.0", false, Some(t0))];
        let judge = |deployments: Vec<ObservedDeployment>| {
            observe(&c, t0 + 2 * HOUR, release.clone(), deployments);
            measure(&work, &objects, at(t0 + 3 * HOUR))
                .publication
                .unwrap()
                .state
        };
        assert_eq!(
            judge(vec![deployment(
                "github-pages",
                &newer,
                "success",
                t0 + 120
            )]),
            Published::Published
        );
        assert_eq!(
            judge(vec![deployment(
                "github-pages",
                &older,
                "success",
                t0 + 120
            )]),
            Published::NotDeployed,
            "a trunk commit older than the tag does not carry it, whenever it was deployed"
        );
        let built = "b".repeat(40);
        assert_eq!(
            judge(vec![deployment("github-pages", &built, "success", t0)]),
            Published::Published,
            "made as it was tagged"
        );
        assert_eq!(
            judge(vec![deployment("github-pages", &built, "success", t0 - 1)]),
            Published::NotDeployed,
            "a built site made before the tag does not carry it"
        );
        let mut undated = deployment("github-pages", &built, "success", t0);
        undated.created_at = "yesterday".into();
        assert_eq!(
            judge(vec![undated]),
            Published::NotDeployed,
            "an undated one carries nothing"
        );
        // the release's environment is github-pages, so a success elsewhere carries nothing
        assert_eq!(
            judge(vec![
                deployment("production", &sha, "success", t0 + 120),
                deployment("github-pages", &sha, "failure", t0 + 120),
            ]),
            Published::NotDeployed
        );
    }

    /// A Release of a forge that deploys to no environment a release is judged by is
    /// published (I4332).
    #[test]
    fn a_release_with_no_environment_to_judge_is_published() {
        let (c, sha, t0, objects) = tagged("v1.2.0");
        let work = c.work();
        observe(
            &c,
            t0 + 2 * HOUR,
            vec![forge("v1.2.0", false, Some(t0))],
            vec![
                deployment("production", &sha, "failure", t0),
                deployment("staging", &sha, "failure", t0),
            ],
        );
        let answer = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(answer.stance, Stance::Current);
        let p = answer.publication.unwrap();
        assert_eq!(p.state, Published::Published);
        assert_eq!(
            p.summary,
            "v1.2.0 released; the forge deploys to no environment a release is judged by"
        );
        assert_eq!(p.environment, None);
        assert!(p.forge_release.is_some());
    }

    /// The acceptance's fourth criterion: with no observation, one made before the tag, one
    /// whose time cannot be read, or one that cannot be read at all, neither half-state is
    /// answered and the line says the forge was not observed; one made the second the tag was
    /// is judged (I4332).
    #[test]
    fn an_unobserved_forge_decides_neither_half_state() {
        let (c, _, t0, objects) = tagged("v1.2.0");
        let work = c.work();
        let never = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(never.stance, Stance::Current, "{}", never.summary);
        assert!(
            never
                .summary
                .ends_with("; forge not observed (majordomus served forge records what it holds)"),
            "{}",
            never.summary
        );
        assert_eq!(never.publication.unwrap().state, Published::Unobserved);

        observe(
            &c,
            t0 - 1,
            vec![forge("v1.1.0", false, Some(t0 - HOUR))],
            vec![],
        );
        let stale = measure(&work, &objects, at(t0 + 600));
        assert_eq!(stale.stance, Stance::Current, "{}", stale.summary);
        assert!(
            stale.summary.ends_with(
                "; forge not observed since v1.2.0 was tagged (last observed 2023-11-14T22:13:19Z)"
            ),
            "{}",
            stale.summary
        );
        observe(
            &c,
            t0,
            vec![forge("v1.1.0", false, Some(t0 - HOUR))],
            vec![],
        );
        let same_second = measure(&work, &objects, at(t0 + 600));
        assert!(
            same_second
                .summary
                .ends_with("; v1.2.0 tagged 10 min ago, its forge Release not published yet"),
            "an observation of the tag's own second is judged: {}",
            same_second.summary
        );

        let mut undated = crate::deploy::observed::load(&work).unwrap().unwrap();
        undated.observed_at = "now".into();
        crate::deploy::observed::store(&work, &undated).unwrap();
        let no_time = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(no_time.stance, Stance::Current);
        assert!(
            no_time
                .summary
                .ends_with("; forge not observed: its record says no time it was made (now)"),
            "{}",
            no_time.summary
        );

        std::fs::write(
            crate::integration::state_path(&work, crate::deploy::observed::FILE),
            "{\"schema\": 99}",
        )
        .unwrap();
        let unreadable = measure(&work, &objects, at(t0 + 3 * HOUR));
        assert_eq!(unreadable.stance, Stance::Current);
        assert!(
            unreadable.summary.contains("; forge not observed: "),
            "{}",
            unreadable.summary
        );
        assert!(
            unreadable.summary.contains("schema 99"),
            "{}",
            unreadable.summary
        );
    }

    /// Landed work past a half-published release follows its sentence; past a release still
    /// publishing, the clause follows the landed work (I4332).
    #[test]
    fn landed_work_follows_a_half_published_release() {
        let (c, _, t0, objects) = tagged("v1.2.0");
        let work = c.work();
        c.commit("fix: past the tag", t0 + 60);
        c.push(t0 + 60);
        observe(&c, t0 + 2 * HOUR, vec![], vec![]);
        let answer = measure(&work, &objects, at(t0 + 2 * HOUR));
        assert_eq!(
            (answer.stance, answer.landed),
            (Stance::Interrupted, 1),
            "{}",
            answer.summary
        );
        assert!(
            answer.summary.ends_with(
                "(finish: create the Release for v1.2.0, then its record); past it, 1 landed commit(s) in 1 landing(s) wait past v1.2.0 (tagged, its record not landed yet) on origin/master, the oldest for 1 h 59 min since this clone saw it land"
            ),
            "{}",
            answer.summary
        );
    }

    /// An annotated tag is dated by its tagger; a lightweight tag, and a tag this clone does
    /// not hold, have no time (I4332).
    #[test]
    fn only_an_annotated_tag_has_a_time() {
        let c = Fixture::new();
        let t0 = 1_700_000_000;
        c.commit("feat: the first", t0);
        c.git(&["tag", "-a", "-m", "v1.0.0", "v1.0.0"], t0 + 5 * HOUR);
        c.git(&["tag", "v1.0.1"], t0 + 6 * HOUR);
        c.push(t0 + 6 * HOUR);
        let release = |tag: &str| Released {
            version: tag.trim_start_matches('v').into(),
            reference: tag.into(),
            at: "HEAD".into(),
            recorded: false,
        };
        assert_eq!(
            tagged_at(&c.work(), &release("v1.0.0")),
            Some(t0 + 5 * HOUR)
        );
        assert_eq!(
            tagged_at(&c.work(), &release("v1.0.1")),
            None,
            "a lightweight tag"
        );
        assert_eq!(
            tagged_at(&c.work(), &release("v2.0.0")),
            None,
            "no such tag"
        );
    }

    /// A half-published release is its half-state whatever landed past it, and every other
    /// publication keeps the landed work's stance; each new stance has its word (I4332).
    #[test]
    fn a_half_published_release_is_its_stance() {
        for landed in [Stance::Current, Stance::Owed, Stance::Overdue] {
            assert_eq!(
                landed.published(Published::Interrupted),
                Stance::Interrupted
            );
            assert_eq!(
                landed.published(Published::NotDeployed),
                Stance::NotDeployed
            );
            for kept in [
                Published::Published,
                Published::Publishing,
                Published::Unobserved,
            ] {
                assert_eq!(landed.published(kept), landed);
            }
            assert!(!landed.half_published());
        }
        assert!(Stance::Interrupted.half_published() && Stance::NotDeployed.half_published());
        assert!(!Stance::Unknown.half_published());
        assert_eq!(Stance::Interrupted.as_str(), "interrupted");
        assert_eq!(Stance::NotDeployed.as_str(), "not_deployed");
        assert_eq!(
            serde_json::to_value(Stance::NotDeployed).unwrap(),
            serde_json::json!("not_deployed")
        );
        let unobserved = Publication::unobserved("why");
        assert_eq!(
            (unobserved.state, unobserved.summary.as_str()),
            (Published::Unobserved, "why")
        );
    }
}
