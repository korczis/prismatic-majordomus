//! The version a landing allocates (ADR 0134): what the integration executor raises the
//! trunk's version to when it lands a pull request, decided from three things and nothing
//! else — the version the trunk declares, how far the pull request moves the public contract
//! (ADR 0051's measurement), and the repository's typed `release:` policy.
//!
//! ```text
//! trunk version ─┐
//! observed impact ─ compat::Policy::required_of ─ required ─┐
//! policy floor ── (an exemption lowers only this) ── floor ─┴─ max ─ selected ─ next
//! ```
//!
//! The decision is a pure function, so the executor, `majordomus release next`, the
//! Cockpit and a test all reach the same answer from the same inputs. Nothing here reads a
//! branch's own version: the number is always the trunk's raised, which is what makes a
//! retried or repeated landing allocate once and two pull requests unable to hold the same
//! number.
//!
//! ```
//! use majordomus_cli::release::compat::Impact;
//! use majordomus_cli::release::landing::{decide, Allocation, ReleasePolicy};
//! use majordomus_cli::release::version::Version;
//!
//! let policy = ReleasePolicy { allocation: Allocation::Landing, floor: Impact::Minor, exempt: vec![] };
//! // a fix behind the boundary still advances a minor under a minor floor
//! let d = decide(Version::parse("0.20.0").unwrap(), Impact::Patch, &policy, &["src/a.rs".into()]);
//! assert_eq!(d.next_version, "0.21.0");
//! assert_eq!(d.selected, Impact::Minor);
//! ```

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::discovery::glob::Glob;
use crate::release::compat::{Impact, Mode, Policy as CompatPolicy};
use crate::release::version::Version;

/// The schema a [`LandingDecision`] carries, so a reader knows which rules reached it.
pub const DECISION_SCHEMA: &str = "majordomus/landing-decision/v1";

/// Whether the integration executor allocates the version when it lands a pull request.
///
/// ```
/// use majordomus_cli::release::landing::Allocation;
/// // a policy that says nothing changes nothing: a pull request raises its own version
/// assert_eq!(Allocation::default(), Allocation::Off);
/// let a: Allocation = serde_json::from_str("\"landing\"").unwrap();
/// assert_eq!(a.as_str(), "landing");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ReleaseAllocation")]
pub enum Allocation {
    /// The version is raised by whoever changes the contract, as before ADR 0134.
    #[default]
    Off,
    /// The integration executor raises it at landing; a pull request does not.
    Landing,
}

impl Allocation {
    /// The word the policy file and every surface use.
    ///
    /// ```
    /// use majordomus_cli::release::landing::Allocation;
    /// assert_eq!(Allocation::Off.as_str(), "off");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Allocation::Off => "off",
            Allocation::Landing => "landing",
        }
    }
}

/// One exemption class of `release.exempt`: a pull request whose every changed path one
/// class covers is not held to the floor. The compatibility requirement still applies.
///
/// ```
/// use majordomus_cli::release::landing::ReleaseExemption;
/// let e = ReleaseExemption {
///     id: "plan-records".into(),
///     description: "plan records".into(),
///     paths: vec![".ai/repo/project/**".into()],
/// };
/// assert!(e.covers(".ai/repo/project/issues/I1.yaml"));
/// assert!(!e.covers("apps/majordomus-cli/src/lib.rs"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReleaseExemption {
    /// The class, as a decision names it.
    pub id: String,
    /// What the class is, in a sentence a reviewer reads.
    pub description: String,
    /// Repository-relative globs, in the `:(glob)` subset `discovery::glob` reads.
    pub paths: Vec<String>,
}

impl ReleaseExemption {
    /// Whether this class covers one changed path.
    ///
    /// ```
    /// use majordomus_cli::release::landing::ReleaseExemption;
    /// let e = ReleaseExemption { id: "x".into(), description: "x".into(), paths: vec!["docs/*.md".into()] };
    /// assert!(e.covers("docs/A.md") && !e.covers("docs/sub/A.md"));
    /// ```
    pub fn covers(&self, path: &str) -> bool {
        self.paths.iter().any(|p| Glob::new(p).matches(path))
    }
}

/// The `release:` block of `.ai/repo/policy.yaml` (ADR 0134).
///
/// ```
/// use majordomus_cli::release::compat::Impact;
/// use majordomus_cli::release::landing::{Allocation, ReleasePolicy};
/// // absent is off with no floor: a repository whose policy predates the block is unchanged
/// let p = ReleasePolicy::default();
/// assert_eq!((p.allocation, p.floor), (Allocation::Off, Impact::None));
/// let p: ReleasePolicy = serde_json::from_str(r#"{"allocation":"landing","floor":"minor"}"#).unwrap();
/// assert_eq!((p.allocation, p.floor), (Allocation::Landing, Impact::Minor));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReleasePolicy {
    /// `release.allocation:` — `off` or `landing`.
    #[serde(default)]
    pub allocation: Allocation,
    /// `release.floor:` — the least an eligible integration advances: `none`, `patch`,
    /// `minor` or `major`.
    #[serde(default = "no_floor")]
    pub floor: Impact,
    /// `release.exempt:` — the classes a pull request may fall in instead of the floor.
    #[serde(default)]
    pub exempt: Vec<ReleaseExemption>,
}

fn no_floor() -> Impact {
    Impact::None
}

impl Default for ReleasePolicy {
    /// Off, with no floor and no exemption: what a policy that says nothing means.
    fn default() -> Self {
        ReleasePolicy {
            allocation: Allocation::Off,
            floor: no_floor(),
            exempt: Vec::new(),
        }
    }
}

/// The exemption a decision applied, by class.
///
/// ```
/// use majordomus_cli::release::landing::AppliedExemption;
/// let e = AppliedExemption { id: "plan-records".into(), reason: "plan records".into() };
/// assert_eq!(e.id, "plan-records");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AppliedExemption {
    /// The class's id.
    pub id: String,
    /// The class's description, which is the reason the floor did not apply.
    pub reason: String,
}

/// What a landing allocates, and why, step by step.
///
/// ```
/// use majordomus_cli::release::compat::Impact;
/// use majordomus_cli::release::landing::{decide, LandingDecision, ReleasePolicy, DECISION_SCHEMA};
/// use majordomus_cli::release::version::Version;
/// let d: LandingDecision = decide(Version::parse("1.2.3").unwrap(), Impact::None, &ReleasePolicy::default(), &[]);
/// assert_eq!(d.schema, DECISION_SCHEMA);
/// assert_eq!(d.next_version, "1.2.3", "nothing moved and nothing is owed");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LandingDecision {
    /// [`DECISION_SCHEMA`].
    pub schema: String,
    /// What the trunk declares: the number the next one is raised from.
    pub trunk_version: String,
    /// How far the change moves the public contract, measured (ADR 0051).
    pub observed: Impact,
    /// What that movement requires under the version's mode.
    pub required_by_compatibility: Impact,
    /// The policy's floor, or `none` when an exemption applied.
    pub floor: Impact,
    /// The exemption that lowered the floor, if one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exemption: Option<AppliedExemption>,
    /// The larger of the requirement and the floor.
    pub selected: Impact,
    /// The trunk's version raised by `selected`.
    pub next_version: String,
    /// Whether the policy allocates at landing; the decision is computed either way.
    pub allocation: Allocation,
    /// The compatibility mode the trunk's version puts in force.
    pub mode: Mode,
    /// One sentence per step, in the order the decision was made.
    pub explanation: Vec<String>,
}

/// The exemption class covering every changed path, when one does. An empty change is
/// covered by nothing: a landing that changed nothing is not an exempt landing, it is no
/// landing.
fn exemption_for<'a>(
    policy: &'a ReleasePolicy,
    changed: &[String],
) -> Option<&'a ReleaseExemption> {
    if changed.is_empty() {
        return None;
    }
    policy
        .exempt
        .iter()
        .find(|class| changed.iter().all(|path| class.covers(path)))
}

/// Where a release's record lives: `<RECORDS>v<version>.yaml`.
const RECORDS: &str = ".ai/repo/releases/";

/// The record of the release `trunk` declares, when the change adds it. A release is tagged
/// at the commit that declares its version and its record follows in a pull request of its
/// own, which may carry more than the record class covers (the v0.20.0 record also changed
/// `.gitattributes` and `docs/INSTALL.md`): held to the floor, it would be raised past the
/// tag it records. What makes it the record is the file it adds, not the paths around it;
/// a change that edits a record already written is no record pull request, and owes the
/// floor like any other.
///
/// The record of an older release lands the same way when the trunk already contains its tag
/// (`contained`, the added records whose `vX` is an ancestor of the trunk, which only
/// [`next_for`] can read from git): a landing between the tag and its record raised the
/// trunk past it, and the record still records a release that is out.
fn records_release_of(trunk: &Version, added: &[String], contained: &[String]) -> Option<String> {
    let path = format!("{RECORDS}v{trunk}.yaml");
    if added.contains(&path) {
        return Some(path);
    }
    contained.iter().find(|p| added.contains(p)).cloned()
}

/// The release a record path names, `.ai/repo/releases/v1.2.3.yaml` naming `v1.2.3`.
fn record_tag(path: &str) -> Option<&str> {
    path.strip_prefix(RECORDS)?
        .strip_suffix(".yaml")
        .filter(|tag| tag.strip_prefix('v').and_then(Version::parse).is_some())
}

/// The policy floor as the version's mode reads it: below 1.0.0 the contract is held by
/// minors (ADR 0051), so a `major` floor there asks what a major asks of compatibility, a
/// minor. Every other floor is taken as written.
fn floor_in(mode: Mode, floor: Impact) -> Impact {
    match (mode, floor) {
        (Mode::Pre1_0Strict, Impact::Major) => Impact::Minor,
        (_, floor) => floor,
    }
}

/// Decide what a landing allocates (ADR 0134 §2-4).
///
/// `selected = max(required_by_compatibility, floor)`, where an exemption covering every
/// changed path sets the floor to `none` and never touches the requirement.
///
/// ```
/// use majordomus_cli::release::compat::Impact;
/// use majordomus_cli::release::landing::{decide, Allocation, ReleaseExemption, ReleasePolicy};
/// use majordomus_cli::release::version::Version;
///
/// let policy = ReleasePolicy {
///     allocation: Allocation::Landing,
///     floor: Impact::Minor,
///     exempt: vec![ReleaseExemption {
///         id: "plan-records".into(),
///         description: "plan records change no product behaviour".into(),
///         paths: vec![".ai/repo/project/**".into()],
///     }],
/// };
/// let trunk = Version::parse("0.20.0").unwrap();
/// // a plan record alone is exempt from the floor, and so allocates nothing
/// let plan = [".ai/repo/project/issues/I9.yaml".to_string()];
/// let d = decide(trunk.clone(), Impact::None, &policy, &plan);
/// assert_eq!(d.next_version, "0.20.0");
/// assert_eq!(d.exemption.unwrap().id, "plan-records");
/// // a breaking change below 1.0.0 costs a minor, which the floor already asks
/// let d = decide(trunk, Impact::Major, &policy, &["src/a.rs".into()]);
/// assert_eq!(d.next_version, "0.21.0");
/// ```
pub fn decide(
    trunk: Version,
    observed: Impact,
    policy: &ReleasePolicy,
    changed: &[String],
) -> LandingDecision {
    decide_adding(trunk, observed, policy, changed, &[])
}

/// [`decide`] for a change that also says which of its `changed` paths it `added`: the
/// record of the trunk's release lands at that release's number only when the change adds
/// it. [`decide`] knows of no added path, so it never grants that.
///
/// ```
/// use majordomus_cli::release::compat::Impact;
/// use majordomus_cli::release::landing::{decide_adding, Allocation, ReleasePolicy};
/// use majordomus_cli::release::version::Version;
///
/// let policy = ReleasePolicy {
///     allocation: Allocation::Landing,
///     floor: Impact::Minor,
///     exempt: vec![],
/// };
/// let trunk = Version::parse("0.20.0").unwrap();
/// let changed = [
///     ".ai/repo/releases/v0.20.0.yaml".to_string(),
///     "docs/INSTALL.md".to_string(),
/// ];
/// // the record pull request adds the record, and lands at the release's number
/// let d = decide_adding(trunk.clone(), Impact::None, &policy, &changed, &changed[..1]);
/// assert_eq!(d.next_version, "0.20.0");
/// // a change that edits the record already written owes the floor
/// let d = decide_adding(trunk, Impact::None, &policy, &changed, &[]);
/// assert_eq!(d.next_version, "0.21.0");
/// ```
pub fn decide_adding(
    trunk: Version,
    observed: Impact,
    policy: &ReleasePolicy,
    changed: &[String],
    added: &[String],
) -> LandingDecision {
    decide_recording(trunk, observed, policy, changed, added, &[])
}

/// [`decide_adding`] for a change whose added records of releases the trunk already
/// contains are `contained`: each lands at the trunk's number with no floor, as the record
/// of the trunk's own release does.
fn decide_recording(
    trunk: Version,
    observed: Impact,
    policy: &ReleasePolicy,
    changed: &[String],
    added: &[String],
    contained: &[String],
) -> LandingDecision {
    let compat = CompatPolicy::for_version(trunk.clone());
    let required = compat.required_of(observed);
    let exemption = exemption_for(policy, changed);
    let record = records_release_of(&trunk, added, contained);
    // a floor speaks the version's mode as compatibility does: below 1.0.0 nothing costs a
    // major, so a `major` floor asks a minor there; a change of nothing is no landing; and
    // the record of the release the trunk already declares lands at that release's number,
    // so no floor applies to either
    let floor = if exemption.is_some() || changed.is_empty() || record.is_some() {
        Impact::None
    } else {
        floor_in(compat.mode, policy.floor)
    };
    let selected = required.max(floor);
    let next = trunk.clone().raised_to(selected);

    let mut explanation = vec![
        format!("the trunk declares {trunk}"),
        format!(
            "the change moves the public contract by {}: {}",
            observed.as_str(),
            compat.statement()
        ),
        format!("compatibility therefore requires {}", required.as_str()),
    ];
    match exemption {
        None if record.as_deref() == Some(format!("{RECORDS}v{trunk}.yaml").as_str()) => explanation.push(format!(
            "the change writes {}, the record of the release the trunk declares, which lands at that release's number, so no policy floor applies",
            record.unwrap_or_default()
        )),
        None if record.is_some() => explanation.push(format!(
            "the change writes {}, the record of a release whose tag the trunk already contains, so no policy floor applies",
            record.unwrap_or_default()
        )),
        None if changed.is_empty() => explanation.push(
            "the change touches no path, which is no landing, so no policy floor applies"
                .to_string(),
        ),
        Some(class) => explanation.push(format!(
            "every changed path is in the exemption class {} ({}), so the policy floor of {} does not apply; the compatibility requirement still does",
            class.id,
            class.description,
            policy.floor.as_str()
        )),
        None if floor != policy.floor => explanation.push(format!(
            "the policy floor is {}, which the version's mode reads as {}",
            policy.floor.as_str(),
            floor.as_str()
        )),
        None => explanation.push(format!("the policy floor is {}", policy.floor.as_str())),
    }
    explanation.push(format!(
        "the larger of the two is {}, so the next version is {next}",
        selected.as_str()
    ));
    if policy.allocation == Allocation::Off {
        explanation.push(
            "the policy does not allocate at landing (release.allocation: off): this is what a landing would raise to, and a pull request still raises its own version"
                .to_string(),
        );
    }

    LandingDecision {
        schema: DECISION_SCHEMA.to_string(),
        trunk_version: trunk.to_string(),
        observed,
        required_by_compatibility: required,
        floor,
        exemption: exemption.map(|class| AppliedExemption {
            id: class.id.clone(),
            reason: class.description.clone(),
        }),
        selected,
        next_version: next.to_string(),
        allocation: policy.allocation,
        mode: compat.mode,
        explanation,
    }
}

/// Why a landing decision could not be made: an input that could not be read. Never a
/// decision of its own — an unreadable trunk or surface is refused, not guessed.
///
/// ```
/// use majordomus_cli::release::landing::Unreadable;
/// let e = Unreadable("no ref nonesuch".into());
/// assert_eq!(e.to_string(), "no ref nonesuch");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable(pub String);

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unreadable {}

/// What a landing of `head` onto `base` allocates in the repository at `root`: the trunk's
/// version is the manifest at `base`; the movement is the committed registry where `head`
/// forked from `base` against `head`'s, and the changed paths are git's over the same span.
/// Measuring from the fork point is what makes the movement the pull request's own: a head
/// that is behind `base` lacks what `base` added since, and read against `base` itself that
/// absence would count as a removal it never made. Everything is read from git, so the
/// answer is the same in any checkout and does not depend on which executable runs.
///
/// ```
/// use majordomus_cli::release::landing::{next_for, ReleasePolicy};
/// // a directory that is no repository has no trunk to raise from
/// let err = next_for(std::path::Path::new("/"), "origin/master", "HEAD", &ReleasePolicy::default());
/// assert!(err.is_err());
/// ```
pub fn next_for(
    root: &std::path::Path,
    base: &str,
    head: &str,
    policy: &ReleasePolicy,
) -> Result<LandingDecision, Unreadable> {
    use crate::release::surface::Surface;
    let git = |args: &[&str]| git_in(root, args);
    let manifest = git(&[
        "show",
        &format!("{base}:{}", crate::release::version::MANIFEST),
    ])?;
    let trunk = crate::release::version::declared_in(&manifest)
        .and_then(|v| Version::parse(&v))
        .ok_or_else(|| {
            Unreadable(format!(
                "{base}:{} declares no version of three numbers",
                crate::release::version::MANIFEST
            ))
        })?;
    let fork = git(&["merge-base", base, head])?.trim().to_string();
    let before = Surface::read_ref(root, &fork).map_err(|e| Unreadable(e.to_string()))?;
    let after = Surface::read_ref(root, head).map_err(|e| Unreadable(e.to_string()))?;
    let observed = crate::release::compat::diff(&before, &after)
        .iter()
        .map(|c| c.impact)
        .max()
        .unwrap_or(Impact::None);
    let names = |text: String| -> Vec<String> {
        text.lines()
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect()
    };
    git(&["diff", "--name-only", "--no-renames", &fork, head]).and_then(|changed| {
        git(&[
            "diff",
            "--name-only",
            "--no-renames",
            "--diff-filter=A",
            &fork,
            head,
        ])
        .map(|added| {
            let added = names(added);
            // a record of a release whose tag the base already contains
            let contained: Vec<String> = added
                .iter()
                .filter(|path| {
                    record_tag(path).is_some_and(|tag| {
                        git(&[
                            "merge-base",
                            "--is-ancestor",
                            &format!("refs/tags/{tag}"),
                            base,
                        ])
                        .is_ok()
                    })
                })
                .cloned()
                .collect();
            decide_recording(trunk, observed, policy, &names(changed), &added, &contained)
        })
    })
}

/// What git prints for `args` in the clone at `root`, or why it could not answer: git that
/// cannot start, or a command that fails, named with git's own words.
fn git_in(root: &std::path::Path, args: &[&str]) -> Result<String, Unreadable> {
    let out = std::process::Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|e| Unreadable(format!("git could not run: {e}")))?;
    if !out.status.success() {
        return Err(Unreadable(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The trailer a commit carries when it took the number a landing allocates: the
/// executor's refresh writes it (ADR 0134, slice B).
pub const TRAILER: &str = "Version-Allocated";

/// `git show REV:PATH` in the clone at `root`, or `None` when git cannot answer.
pub(crate) fn show(root: &std::path::Path, rev: &str, path: &str) -> Option<String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["show", &format!("{rev}:{path}")])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The release policy `base` commits, in the clone at `root`.
///
/// Read from the commit, never from a working tree: the relation of a head to master is
/// cached by the pair of commit ids as a fact forever (the integration relation cache),
/// so whatever it depends on must be a fact of those commits; and the trunk's policy is the
/// one a landing onto it obeys, whatever a branch or the executor's own checkout says. A
/// directory with no `.ai/manifest.yaml`, and a base that commits no policy, allocate
/// nothing: the default, `off`. A committed policy that cannot be read is an error, never
/// `off`, because a refresh made without its allocation lands a head that owes a number.
///
/// ```
/// use majordomus_cli::release::landing::{policy_at, Allocation};
/// let p = policy_at(std::path::Path::new("/"), "master").unwrap();
/// assert_eq!(p.allocation, Allocation::Off);
/// ```
pub fn policy_at(root: &std::path::Path, base: &str) -> Result<ReleasePolicy, String> {
    if !root.join(".ai/manifest.yaml").is_file() {
        return Ok(ReleasePolicy::default());
    }
    let repo = crate::repository::Repository::open(root)
        .map_err(|e| format!("the repository could not be opened: {e}"))?;
    let rel = repo
        .section_path(crate::policy::POLICY_SECTION)
        .ok_or_else(|| "the manifest names no policy section".to_string())?;
    let Some(text) = show(root, base, &rel) else {
        return Ok(ReleasePolicy::default());
    };
    crate::metadata::yaml::parse_into::<crate::policy::Policy>(&text)
        .map(|p| p.release)
        .map_err(|e| format!("{base}:{rel} could not be read: {e}"))
}

/// What the `version-surface` gate holds a tree to when the trunk it lands on allocates the
/// version at landing (ADR 0134, slice C): the numbers a pull request may carry, and what
/// its landing will raise the version to.
///
/// A pull request does not choose its version there, so the numbers it may carry are the
/// ones it did not choose: the version where it forked ([`LandingGate::fork_version`]),
/// the version its landing allocates ([`LandingGate::allocated`]), and a number a
/// `Version-Allocated` trailer between the fork and the head says a landing already took
/// ([`LandingGate::trailers`]). Anything else is a hand bump.
///
/// ```
/// use majordomus_cli::release::compat::Impact;
/// use majordomus_cli::release::landing::{decide, Allocation, LandingGate, ReleasePolicy};
/// use majordomus_cli::release::version::Version;
/// let policy = ReleasePolicy { allocation: Allocation::Landing, floor: Impact::Minor, exempt: vec![] };
/// let gate = LandingGate {
///     base: "origin/master".into(),
///     on_trunk: false,
///     fork: "c0ffee".into(),
///     fork_version: "0.4.0".into(),
///     allocated: decide(Version::parse("0.5.0").unwrap(), Impact::None, &policy, &["a.rs".into()]),
///     trailers: vec!["0.5.0".into()],
/// };
/// assert!(gate.allows("0.4.0") && gate.allows("0.6.0") && gate.allows("0.5.0"));
/// assert!(!gate.allows("0.7.0"), "a number nobody allocated is a hand bump");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ReleaseLandingGate")]
pub struct LandingGate {
    /// The trunk the tree lands on, as it was named.
    pub base: String,
    /// Whether the tree judged is the trunk itself. Its version is then no pull request's,
    /// and a version below what the contract requires is refused as it always was.
    pub on_trunk: bool,
    /// The commit where the tree's history forked from the trunk.
    pub fork: String,
    /// The version the fork declares: what a pull request that leaves the version alone
    /// carries.
    pub fork_version: String,
    /// What the landing of this tree onto the trunk allocates, and why.
    pub allocated: LandingDecision,
    /// The numbers `Version-Allocated` trailers name on the commits between the fork and the
    /// head, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trailers: Vec<String>,
}

impl LandingGate {
    /// Whether a tree declaring `version` carries a number it did not choose by hand.
    ///
    /// ```
    /// # use majordomus_cli::release::compat::Impact;
    /// # use majordomus_cli::release::landing::{decide, LandingGate, ReleasePolicy};
    /// # use majordomus_cli::release::version::Version;
    /// # let gate = LandingGate { base: "m".into(), on_trunk: false, fork: "f".into(),
    /// #   fork_version: "1.1.0".into(), trailers: vec![],
    /// #   allocated: decide(Version::parse("1.1.0").unwrap(), Impact::Minor, &ReleasePolicy::default(), &[]) };
    /// assert!(gate.allows("1.1.0") && gate.allows("1.2.0") && !gate.allows("1.3.0"));
    /// ```
    pub fn allows(&self, version: &str) -> bool {
        version == self.fork_version
            || version == self.allocated.next_version
            || self.trailers.iter().any(|t| t == version)
    }
}

/// The gate a tree at `head` is held to when it lands on `base`, in the clone at `root`:
/// `None` when the policy `base` commits does not allocate at landing, which leaves the
/// gate exactly as it was. Everything is read from git — the base's committed policy
/// ([`policy_at`]), the fork's manifest, [`next_for`] and the trailers in `fork..head` — so
/// a branch that writes a landing policy of its own changes nothing.
///
/// ```
/// use majordomus_cli::release::landing::landing_gate;
/// // a directory that is no layer commits no policy, and so is held to nothing new
/// assert_eq!(landing_gate(std::path::Path::new("/"), "master", "HEAD"), Ok(None));
/// ```
pub fn landing_gate(
    root: &std::path::Path,
    base: &str,
    head: &str,
) -> Result<Option<LandingGate>, Unreadable> {
    let policy = policy_at(root, base).map_err(Unreadable)?;
    if policy.allocation != Allocation::Landing {
        return Ok(None);
    }
    let git = |args: &[&str]| git_in(root, args).map(|out| out.trim().to_string());
    let commit = |rev: &str| git(&["rev-parse", "--verify", &format!("{rev}^{{commit}}")]);
    let on_trunk = commit(head)? == commit(base)?;
    let fork = git(&["merge-base", base, head])?;
    let fork_version = show(root, &fork, crate::release::version::MANIFEST)
        .and_then(|m| crate::release::version::declared_in(&m))
        .ok_or_else(|| {
            Unreadable(format!(
                "the fork {fork} declares no version in {}",
                crate::release::version::MANIFEST
            ))
        })?;
    let allocated = next_for(root, base, head, &policy)?;
    let format = format!("--format=%(trailers:key={TRAILER},valueonly)");
    let trailers = git(&["log", "--reverse", &format, &format!("{fork}..{head}")])?
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_string)
        .collect();
    Ok(Some(LandingGate {
        base: base.to_string(),
        on_trunk,
        fork,
        fork_version,
        allocated,
        trailers,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The decision read from git at two refs, in this crate's own repository: its head
    /// landed onto itself moves nothing, the trunk's version is the one committed at that
    /// head, and every step is said. A ref git cannot resolve is refused by name. HEAD on
    /// both sides holds in a shallow clone, where origin/master may not exist.
    #[test]
    fn a_head_landed_onto_itself_is_read_from_git_and_moves_nothing() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let d =
            next_for(&root, "HEAD", "HEAD", &ReleasePolicy::default()).expect("readable at HEAD");
        assert_eq!(d.observed, Impact::None);
        let committed = std::process::Command::new("git")
            .current_dir(&root)
            .args([
                "show",
                &format!("HEAD:{}", crate::release::version::MANIFEST),
            ])
            .output()
            .expect("git");
        let committed =
            crate::release::version::declared_in(&String::from_utf8_lossy(&committed.stdout));
        assert_eq!(Some(d.trunk_version.clone()), committed);
        assert!(!d.explanation.is_empty());
        assert_eq!(
            (Allocation::Off.as_str(), Allocation::Landing.as_str()),
            ("off", "landing")
        );
        let refused = next_for(
            &root,
            "no-such-ref-of-ours",
            "HEAD",
            &ReleasePolicy::default(),
        )
        .expect_err("an unknown base is refused");
        assert!(refused.0.contains("no-such-ref-of-ours"), "{}", refused.0);
    }

    /// Every input that cannot be read refuses the decision by name: git that cannot start
    /// in the directory, a head git cannot find, and a trunk whose manifest declares no
    /// version of three numbers.
    #[test]
    fn an_unreadable_input_refuses_the_decision_by_name() {
        let p = ReleasePolicy::default();
        let refused = next_for(std::path::Path::new("/no\0where"), "HEAD", "HEAD", &p)
            .expect_err("no git there");
        assert!(refused.0.contains("git could not run"), "{}", refused.0);

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let refused = next_for(&root, "HEAD", "no-such-head-of-ours", &p).expect_err("unknown");
        assert!(refused.0.contains("merge-base"), "{}", refused.0);

        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(dir.path())
                .args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@example.com")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@example.com")
                .output()
                .expect("git");
            assert!(out.status.success(), "git {args:?}: {out:?}");
        };
        git(&["init", "-q"]);
        let manifest = dir.path().join(crate::release::version::MANIFEST);
        std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        std::fs::write(&manifest, "[package]\nname = \"x\"\nversion = \"one\"\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-qm", "base"]);
        let refused = next_for(dir.path(), "HEAD", "HEAD", &p).expect_err("no version");
        assert!(refused.0.contains("declares no version"), "{}", refused.0);
    }

    fn v(text: &str) -> Version {
        Version::parse(text).expect("a version")
    }

    fn landing(floor: Impact) -> ReleasePolicy {
        ReleasePolicy {
            allocation: Allocation::Landing,
            floor,
            exempt: vec![
                ReleaseExemption {
                    id: "plan-records".into(),
                    description: "plan records change no product behaviour".into(),
                    paths: vec![".ai/repo/project/**".into(), ".ai/repo/sessions/**".into()],
                },
                ReleaseExemption {
                    id: "release-record".into(),
                    description: "the record a release writes of itself".into(),
                    paths: vec![
                        ".ai/repo/releases/**".into(),
                        "site/static/releases/**".into(),
                    ],
                },
            ],
        }
    }

    fn src() -> Vec<String> {
        vec!["apps/majordomus-cli/src/lib.rs".into()]
    }

    #[test]
    fn the_selected_increment_is_the_larger_of_compatibility_and_the_floor() {
        let p = landing(Impact::Minor);
        for (observed, trunk, next) in [
            (Impact::None, "0.20.0", "0.21.0"),
            (Impact::Patch, "0.20.0", "0.21.0"),
            (Impact::Minor, "0.20.0", "0.21.0"),
            (Impact::Major, "0.20.0", "0.21.0"),
            (Impact::Patch, "1.4.2", "1.5.0"),
            (Impact::Major, "1.4.2", "2.0.0"),
        ] {
            let d = decide(v(trunk), observed, &p, &src());
            assert_eq!(
                d.next_version, next,
                "{observed:?} on {trunk}: {:#?}",
                d.explanation
            );
        }
    }

    #[test]
    fn below_one_a_breaking_change_costs_a_minor_and_from_one_a_major() {
        let p = landing(Impact::None);
        assert_eq!(
            decide(v("0.9.0"), Impact::Major, &p, &src()).selected,
            Impact::Minor
        );
        assert_eq!(
            decide(v("0.9.0"), Impact::Major, &p, &src()).mode,
            Mode::Pre1_0Strict
        );
        assert_eq!(
            decide(v("1.0.0"), Impact::Major, &p, &src()).selected,
            Impact::Major
        );
        assert_eq!(
            decide(v("1.0.0"), Impact::Major, &p, &src()).mode,
            Mode::Semver
        );
    }

    #[test]
    fn with_no_floor_a_change_behind_the_boundary_advances_nothing() {
        let d = decide(v("0.20.0"), Impact::Patch, &landing(Impact::None), &src());
        assert_eq!(
            (d.selected, d.next_version.as_str()),
            (Impact::None, "0.20.0")
        );
    }

    #[test]
    fn an_exemption_lowers_the_floor_and_never_the_compatibility_requirement() {
        let p = landing(Impact::Minor);
        let plan = vec![".ai/repo/project/issues/I9.yaml".to_string()];
        let d = decide(v("1.0.0"), Impact::None, &p, &plan);
        assert_eq!(
            d.exemption.as_ref().map(|e| e.id.as_str()),
            Some("plan-records")
        );
        assert_eq!((d.floor, d.next_version.as_str()), (Impact::None, "1.0.0"));
        // the same paths, had they moved the contract, still owe what the movement owes
        let d = decide(v("1.0.0"), Impact::Major, &p, &plan);
        assert_eq!(
            (d.selected, d.next_version.as_str()),
            (Impact::Major, "2.0.0")
        );
    }

    #[test]
    fn a_change_one_class_covers_only_in_part_is_not_exempt() {
        let p = landing(Impact::Minor);
        let mixed = vec![
            ".ai/repo/project/issues/I9.yaml".to_string(),
            "apps/majordomus-cli/src/lib.rs".to_string(),
        ];
        let d = decide(v("0.20.0"), Impact::None, &p, &mixed);
        assert!(d.exemption.is_none());
        assert_eq!(d.next_version, "0.21.0");
        // nor is a change two classes cover between them: one class must cover it all
        let split = vec![
            ".ai/repo/project/issues/I9.yaml".to_string(),
            ".ai/repo/releases/v0.20.0.yaml".to_string(),
        ];
        assert!(decide(v("0.20.0"), Impact::None, &p, &split)
            .exemption
            .is_none());
    }

    #[test]
    fn the_same_inputs_give_the_same_decision_and_explanation() {
        let p = landing(Impact::Minor);
        let a = decide(v("0.20.0"), Impact::Minor, &p, &src());
        let b = decide(v("0.20.0"), Impact::Minor, &p, &src());
        assert_eq!(a, b);
        assert!(a.explanation[0].contains("0.20.0"));
        assert!(a
            .explanation
            .iter()
            .any(|line| line.contains("floor is minor")));
    }

    #[test]
    fn a_policy_that_does_not_allocate_says_so_and_still_decides() {
        let p = ReleasePolicy {
            allocation: Allocation::Off,
            ..landing(Impact::Minor)
        };
        let d = decide(v("0.20.0"), Impact::Minor, &p, &src());
        assert_eq!(d.next_version, "0.21.0");
        assert!(d
            .explanation
            .last()
            .unwrap()
            .contains("release.allocation: off"));
    }

    #[test]
    fn the_default_policy_changes_nothing() {
        let d = decide(
            v("0.20.0"),
            Impact::Patch,
            &ReleasePolicy::default(),
            &src(),
        );
        assert_eq!(
            (d.allocation, d.floor, d.next_version.as_str()),
            (Allocation::Off, Impact::None, "0.20.0")
        );
    }

    #[test]
    fn the_policy_block_reads_from_the_shape_the_policy_file_has() {
        let p: ReleasePolicy = serde_json::from_value(serde_json::json!({
            "allocation": "landing",
            "floor": "minor",
            "exempt": [{"id": "plan-records", "description": "plans", "paths": [".ai/repo/project/**"]}],
        }))
        .expect("the block");
        assert_eq!(
            p,
            ReleasePolicy {
                exempt: p.exempt.clone(),
                ..landing(Impact::Minor)
            }
        );
        assert!(
            serde_json::from_value::<ReleasePolicy>(serde_json::json!({"skip": true})).is_err(),
            "there is no switch outside the declared keys"
        );
    }

    #[test]
    fn a_change_of_nothing_is_no_exempt_landing_and_owes_no_floor() {
        let d = decide(v("0.20.0"), Impact::None, &landing(Impact::Minor), &[]);
        assert!(d.exemption.is_none());
        assert_eq!((d.floor, d.selected), (Impact::None, Impact::None));
        assert_eq!(d.next_version, "0.20.0");
        assert!(
            d.explanation.iter().any(|l| l.contains("no landing")),
            "{:?}",
            d.explanation
        );
    }

    #[test]
    fn a_major_floor_below_one_asks_a_minor_and_from_one_a_major() {
        let changed = ["apps/majordomus-cli/src/x.rs".to_string()];
        let below = decide(v("0.20.0"), Impact::None, &landing(Impact::Major), &changed);
        assert_eq!(
            (below.floor, below.next_version.as_str()),
            (Impact::Minor, "0.21.0")
        );
        assert!(
            below
                .explanation
                .iter()
                .any(|l| l.contains("reads as minor")),
            "{:?}",
            below.explanation
        );
        let above = decide(v("1.4.0"), Impact::None, &landing(Impact::Major), &changed);
        assert_eq!(
            (above.floor, above.next_version.as_str()),
            (Impact::Major, "2.0.0")
        );
    }

    #[test]
    fn the_record_of_the_trunks_release_lands_at_its_number() {
        let changed = [
            ".ai/repo/releases/v0.20.0.yaml".to_string(),
            "docs/INSTALL.md".to_string(),
            ".gitattributes".to_string(),
        ];
        let added = &changed[..1];
        let d = decide_adding(
            v("0.20.0"),
            Impact::None,
            &landing(Impact::Minor),
            &changed,
            added,
        );
        assert_eq!((d.floor, d.next_version.as_str()), (Impact::None, "0.20.0"));
        assert!(
            d.explanation
                .iter()
                .any(|l| l.contains("record of the release")),
            "{:?}",
            d.explanation
        );
        // a change that edits the record already written is no record pull request
        let d = decide_adding(
            v("0.20.0"),
            Impact::None,
            &landing(Impact::Minor),
            &changed,
            &[],
        );
        assert_eq!(d.next_version, "0.21.0");
        // nor is a change that adds the record of another release
        let other = [
            ".ai/repo/releases/v0.19.0.yaml".to_string(),
            "docs/INSTALL.md".to_string(),
        ];
        let d = decide_adding(
            v("0.20.0"),
            Impact::None,
            &landing(Impact::Minor),
            &other,
            &other,
        );
        assert_eq!(d.next_version, "0.21.0");
    }

    /// A layer in a temporary clone whose master commits `manifest` as the crate's manifest,
    /// this repository's own committed registry (so every ref publishes the same surface)
    /// and `release` as its policy's release block; `git` runs in it.
    fn layer(
        manifest: &str,
        release: &str,
    ) -> (
        crate::synthetic::SyntheticRepository,
        impl Fn(&[&str]) -> String,
    ) {
        let repo = crate::synthetic::SyntheticRepository::small().expect("a synthetic repository");
        let root = repo.root().to_path_buf();
        let git = move |args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@example.com")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@example.com")
                .output()
                .expect("git");
            assert!(out.status.success(), "git {args:?}: {out:?}");
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let root = repo.root();
        git(&["init", "-q", "-b", "master"]);
        write(root, crate::release::version::MANIFEST, manifest);
        let registry = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(crate::release::surface::REGISTRY),
        )
        .expect("this repository's registry");
        write(root, crate::release::surface::REGISTRY, &registry);
        let policy = root.join(".ai/repo/policy.yaml");
        let text = std::fs::read_to_string(&policy).expect("the policy");
        std::fs::write(&policy, format!("{text}release:\n{release}")).expect("the policy");
        git(&["add", "-A"]);
        git(&["commit", "-qm", "base"]);
        (repo, git)
    }

    fn write(root: &std::path::Path, rel: &str, body: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
        std::fs::write(path, body).expect("written");
    }

    const LANDING: &str = "  allocation: landing\n  floor: minor\n";

    fn manifest(version: &str) -> String {
        format!("[package]\nname = \"x\"\nversion = \"{version}\"\n")
    }

    /// The gate on a real history: a branch that forked at 0.1.0 and took 0.2.0 under a
    /// `Version-Allocated` trailer, after master moved on to 0.2.0 by a landing of its own.
    /// The fork's number, the allocation from master as it is now and the trailer's number
    /// are each what the gate reads; the trunk is the trunk; and a base that commits no
    /// landing policy is held to nothing new.
    #[test]
    fn the_gate_reads_the_fork_the_allocation_and_the_trailers_from_git() {
        let (repo, git) = layer(&manifest("0.1.0"), LANDING);
        let root = repo.root();
        git(&["checkout", "-q", "-b", "topic"]);
        write(root, "src/work.rs", "// work\n");
        git(&["add", "-A"]);
        git(&["commit", "-qm", "feat: the work"]);
        write(root, crate::release::version::MANIFEST, &manifest("0.2.0"));
        git(&[
            "commit",
            "-qam",
            "chore: the number\n\nVersion-Allocated: 0.2.0 (minor from 0.1.0)",
        ]);
        git(&["checkout", "-q", "master"]);
        write(root, crate::release::version::MANIFEST, &manifest("0.2.0"));
        git(&["commit", "-qam", "another landing"]);

        let gate = landing_gate(root, "master", "topic")
            .expect("readable")
            .expect("master allocates at landing");
        assert_eq!(gate.base, "master");
        assert!(!gate.on_trunk);
        assert_eq!(gate.fork, git(&["merge-base", "master", "topic"]));
        assert_eq!(gate.fork_version, "0.1.0");
        assert_eq!(gate.allocated.trunk_version, "0.2.0");
        assert_eq!(gate.allocated.next_version, "0.3.0");
        assert_eq!(gate.trailers, vec!["0.2.0".to_string()]);
        for carried in ["0.1.0", "0.2.0", "0.3.0"] {
            assert!(gate.allows(carried), "{carried} is not a hand bump");
        }
        assert!(!gate.allows("0.4.0"), "nobody allocated 0.4.0");

        let trunk = landing_gate(root, "master", "master")
            .expect("readable")
            .expect("master allocates at landing");
        assert!(trunk.on_trunk && trunk.trailers.is_empty());

        assert_eq!(
            landing_gate(root, "no-such-base-of-ours", "topic"),
            Ok(None)
        );
        let refused = landing_gate(root, "master", "no-such-head-of-ours").expect_err("unknown");
        assert!(refused.0.contains("rev-parse"), "{}", refused.0);
    }

    /// Every input of the gate that cannot be read refuses it by name: a committed policy
    /// that does not parse, a fork whose manifest declares no version, and a trunk whose
    /// allocation cannot be decided.
    #[test]
    fn an_unreadable_gate_is_refused_by_what_made_it_unreadable() {
        let (repo, git) = layer("[package]\nname = \"x\"\n", LANDING);
        let root = repo.root();
        git(&["branch", "topic"]);
        let refused = landing_gate(root, "master", "topic").expect_err("no fork version");
        assert!(refused.0.contains("declares no version"), "{}", refused.0);

        write(root, crate::release::version::MANIFEST, &manifest("0.1.0"));
        git(&["commit", "-qam", "a version"]);
        git(&["checkout", "-q", "-B", "topic", "master"]);
        git(&["rm", "-q", "--cached", crate::release::surface::REGISTRY]);
        git(&["commit", "-qm", "the registry goes"]);
        let refused = landing_gate(root, "master", "topic").expect_err("no registry at head");
        assert!(refused.0.contains("registry"), "{}", refused.0);

        let policy = root.join(".ai/repo/policy.yaml");
        let text = std::fs::read_to_string(&policy).expect("the policy");
        std::fs::write(
            &policy,
            text.replace("allocation: landing", "allocation: sideways"),
        )
        .expect("written");
        git(&["commit", "-qam", "an unreadable policy"]);
        let refused = landing_gate(root, "topic", "topic").expect_err("unreadable");
        assert!(refused.0.contains("could not be read"), "{}", refused.0);
    }

    /// The record of a release whose tag the trunk already contains lands with no floor,
    /// though the trunk was raised past it; a record the trunk does not contain the tag of,
    /// or a path that names no release, owes the floor.
    #[test]
    fn the_record_of_a_contained_release_owes_no_floor() {
        let record = ".ai/repo/releases/v0.4.0.yaml".to_string();
        let changed = [record.clone(), "docs/INSTALL.md".to_string()];
        let p = landing(Impact::Minor);
        let d = decide_recording(
            v("0.5.0"),
            Impact::None,
            &p,
            &changed,
            &changed[..1],
            &changed[..1],
        );
        assert_eq!((d.floor, d.next_version.as_str()), (Impact::None, "0.5.0"));
        assert!(
            d.explanation
                .iter()
                .any(|l| l.contains("tag the trunk already contains")),
            "{:?}",
            d.explanation
        );
        let d = decide_recording(v("0.5.0"), Impact::None, &p, &changed, &changed[..1], &[]);
        assert_eq!((d.floor, d.next_version.as_str()), (Impact::Minor, "0.6.0"));
        // contained, but edited rather than added: no record pull request
        let d = decide_recording(v("0.5.0"), Impact::None, &p, &changed, &[], &changed[..1]);
        assert_eq!(d.floor, Impact::Minor);
        assert_eq!(record_tag(&record), Some("v0.4.0"));
        assert_eq!(record_tag(".ai/repo/releases/README.md"), None);
        assert_eq!(record_tag(".ai/repo/releases/vnext.yaml"), None);
        assert_eq!(record_tag("docs/v0.4.0.yaml"), None);
    }
}
