//! The canonical policy, typed: `.ai/repo/policy.yaml` and the profiles beside it. The
//! policy is the one canonical input of the provider projections; the shell tool reads the
//! same file with the same subset reader, so the two agree byte for byte on what a
//! projection is and which hash it carries.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::metadata::yaml;
use crate::repository::Repository;

/// The manifest section that holds the policy file.
pub const POLICY_SECTION: &str = "policy";
/// The manifest section that holds the profiles directory.
pub const PROFILES_SECTION: &str = "profiles";

/// How a projection owns its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProjectionMode {
    /// The whole file is generated; its first line is the stamp.
    #[default]
    File,
    /// Only the text between `majordomus:begin` and `majordomus:end` markers is generated.
    Region,
}

/// One declared provider projection: `projections[]` in the policy.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Projection {
    /// The provider whose template renders the target: `agents`, `claude-code`, ...
    pub provider: String,
    /// Repository-relative target path, e.g. `AGENTS.md`.
    pub target: String,
    /// Whether every worker loads this target without asking; bounded by the budget.
    #[serde(default)]
    pub always_loaded: bool,
    /// Whole file or a marked region.
    #[serde(default)]
    pub mode: ProjectionMode,
}

/// `context:` of the policy, the part the projections need.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
pub struct ContextPolicy {
    /// Hard cap, in lines, on an `always_loaded` projection.
    #[serde(default)]
    pub always_loaded_budget_lines: Option<u64>,
}

/// `profiles:` of the policy, the part the projections need.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
pub struct ProfilesPolicy {
    /// The profile a worker starts with.
    #[serde(default)]
    pub default: Option<String>,
    /// The checkpoint interval the default profile sets.
    #[serde(default)]
    pub checkpoint_interval_default: Option<String>,
}

/// `session.freshness:` of the policy: how old a continuation record may be before it stops
/// being current.
///
/// These are the only numbers that decide it, and they are declared once. Divergence
/// (`exact`/`advanced`/`diverged`/`different_context`) answers a different question — where
/// the record's commit sits relative to HEAD — and answers it identically on the day a
/// record is written and a month later. Keeping a default here would be a second source of
/// truth for the same thresholds, so absence is carried as absence and reported as
/// `unknown`, naming the missing key.
///
/// Both keys are independently optional, and the pair is what
/// [`Thresholds::judge`](crate::capability::builtin::continuity::Thresholds::judge) needs:
/// with one of them missing it has no band to place a record in and answers `unknown`
/// rather than inventing the other half.
///
/// ```
/// use majordomus_cli::policy::FreshnessPolicy;
/// use serde_json::json;
///
/// // the declared form: the two numbers that draw fresh | aging | stale
/// let declared: FreshnessPolicy =
///     serde_json::from_value(json!({"fresh_minutes": 30, "stale_minutes": 240})).unwrap();
/// assert_eq!(declared.fresh_minutes, Some(30));
/// assert_eq!(declared.stale_minutes, Some(240));
///
/// // a policy that predates the key: absent, not defaulted. Nothing in this file
/// // supplies a number the repository never declared.
/// let silent: FreshnessPolicy = serde_json::from_value(json!({})).unwrap();
/// assert_eq!(silent, FreshnessPolicy::default());
/// assert!(silent.fresh_minutes.is_none() && silent.stale_minutes.is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
pub struct FreshnessPolicy {
    /// Below this age a record is `fresh`.
    #[serde(default)]
    pub fresh_minutes: Option<i64>,
    /// At or beyond this age a record is `stale`, and is never presented as current.
    #[serde(default)]
    pub stale_minutes: Option<i64>,
}

/// `knowledge:` of the policy: the bounds on the review queue of derived knowledge records.
///
/// A candidate is a record the deriver wrote at an episode boundary and nobody has judged
/// (ADR 0091). The queue is measured, never emptied by a machine, and both numbers are
/// declared once in the policy and read from it by the shell validator and by
/// `knowledge_base.candidates` alike. Absence is carried as absence: a repository whose
/// policy predates the keys is reported as declaring no cap, never judged against one
/// nobody wrote down.
///
/// ```
/// use majordomus_cli::policy::KnowledgePolicy;
/// let declared: KnowledgePolicy =
///     serde_json::from_str(r#"{"candidates_max_files": 40}"#).expect("a knowledge block");
/// assert_eq!(declared.candidates_max_files, Some(40));
/// assert_eq!(declared.candidate_max_age_minutes, None, "absent is absent, not a default");
/// assert_eq!(KnowledgePolicy::default().candidates_max_files, None);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
pub struct KnowledgePolicy {
    /// More records with status `candidate` than this awaiting review is a finding.
    #[serde(default)]
    pub candidates_max_files: Option<usize>,
    /// A candidate waiting longer than this since it entered the queue is a finding.
    #[serde(default)]
    pub candidate_max_age_minutes: Option<i64>,
}

/// The policy, typed to what the projections consume. Every other key is carried through
/// unread: the policy schema under `share/schemas/majordomus/policy/policy.v1.schema.json` owns the full shape.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
pub struct Policy {
    /// `version:`.
    #[serde(default)]
    pub version: Option<u64>,
    /// `context:`.
    #[serde(default)]
    pub context: ContextPolicy,
    /// `profiles:`.
    #[serde(default)]
    pub profiles: ProfilesPolicy,
    /// `session:`.
    #[serde(default)]
    pub session: SessionPolicy,
    /// `knowledge:`.
    #[serde(default)]
    pub knowledge: KnowledgePolicy,
    /// `projections:`.
    #[serde(default)]
    pub projections: Vec<Projection>,
    /// `server:` — the timings a lease contest between two processes is judged by. Absent
    /// keeps the constants `lease.rs` declares, so a policy that predates the block, or one
    /// that could not be read, does not silently change how a server is taken over.
    #[serde(default)]
    pub server: ServerPolicy,
    /// `commit:` — what this repository holds a commit message to. Absent is the default,
    /// which is what this repository's own history already satisfies.
    #[serde(default)]
    pub commit: crate::commit::CommitPolicy,
    /// `intent:` — whether work must be bound to what it serves before it starts, and the
    /// exemption classes a worker may give instead. Absent is `off`: a repository whose
    /// policy predates the block starts work exactly as it did (ADR 0111).
    #[serde(default)]
    pub intent: IntentPolicy,
    /// `release:` — who raises the version and by at least how much (ADR 0134). Absent is
    /// `allocation: off` with no floor: a repository whose policy predates the block raises
    /// its version exactly as it did.
    #[serde(default)]
    pub release: crate::release::landing::ReleasePolicy,
    /// `checkout:` — what a checkout is held to against the remote trunk. Absent declares
    /// no threshold, and a distance is then reported as unjudged rather than judged by a
    /// number nobody wrote down.
    #[serde(default)]
    pub checkout: CheckoutPolicy,
    /// `build_cache:` — the bound of this machine's local archive level of the build cache
    /// (ADR 0157, I3952). Absent keeps the executable's default.
    #[serde(default)]
    pub build_cache: BuildCachePolicy,
}

/// `build_cache:` — what the machine-wide archive level of `mesh build-cache ensure` may hold.
///
/// ```
/// use majordomus_cli::policy::BuildCachePolicy;
/// assert_eq!(BuildCachePolicy::default().local_max_gib, None, "absent is the default bound");
/// let p: BuildCachePolicy = serde_json::from_str(r#"{"local_max_gib": 20}"#).unwrap();
/// assert_eq!(p.local_max_gib, Some(20));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
pub struct BuildCachePolicy {
    /// `build_cache.local_max_gib:` — the local level is held under this many GiB, oldest
    /// archives first, whenever an archive is added, and `scripts/reap-orphans` reduces it to
    /// the same bound.
    #[serde(default)]
    pub local_max_gib: Option<u64>,
}

/// `checkout:` — how far a checkout may drift from the remote trunk before what it serves
/// is reported as lagging or stale (`project.a-checkout-serves-the-current-trunk`).
///
/// ```
/// use majordomus_cli::policy::CheckoutPolicy;
/// assert_eq!(CheckoutPolicy::default().trunk_distance, None, "absent is not a default");
/// let p: CheckoutPolicy = serde_json::from_str(
///     r#"{"trunk_distance": {"warn_behind": 50, "fail_behind": 300}}"#).unwrap();
/// assert_eq!(p.trunk_distance.and_then(|t| t.fail_behind), Some(300));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
pub struct CheckoutPolicy {
    /// `checkout.trunk_distance:` — the commits behind the remote trunk at which a checkout
    /// is lagging (`warn_behind`) and stale (`fail_behind`).
    #[serde(default)]
    pub trunk_distance: Option<crate::worktree::TrunkThresholds>,
}

/// How strictly a start is held to its binding.
///
/// ```
/// use majordomus_cli::policy::BindingMode;
/// // a policy that says nothing asks for nothing
/// assert_eq!(BindingMode::default(), BindingMode::Off);
/// let m: BindingMode = serde_json::from_str("\"required\"").unwrap();
/// assert_eq!(m, BindingMode::Required);
/// assert_eq!(m.as_str(), "required");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BindingMode {
    /// Nothing is asked unless the worker names an issue, an intent or an exemption.
    #[default]
    Off,
    /// Every start asks; a refused binding is reported and the work starts.
    Advisory,
    /// Every start asks; a refused or unreadable binding does not start.
    Required,
}

impl BindingMode {
    /// The word the policy file and every surface use.
    ///
    /// ```
    /// use majordomus_cli::policy::BindingMode;
    /// assert_eq!(BindingMode::Advisory.as_str(), "advisory");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            BindingMode::Off => "off",
            BindingMode::Advisory => "advisory",
            BindingMode::Required => "required",
        }
    }
}

/// One exemption class: a named reason work may proceed under no intent.
///
/// ```
/// use majordomus_cli::policy::ExemptionClass;
/// let c: ExemptionClass = serde_json::from_str(
///     r#"{"id": "emergency", "description": "Restoring a broken trunk"}"#,
/// )
/// .unwrap();
/// assert_eq!(c.id, "emergency");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize, JsonSchema)]
pub struct ExemptionClass {
    /// The word a worker gives: `--exempt <id>`.
    pub id: String,
    /// What the class is for, in one line.
    #[serde(default)]
    pub description: String,
}

/// `intent:` — the binding a start is held to (ADR 0111).
///
/// ```
/// use majordomus_cli::policy::{BindingMode, IntentPolicy};
/// // absent: off, and no exemption class exists to give
/// let absent = IntentPolicy::default();
/// assert_eq!(absent.binding, BindingMode::Off);
/// assert!(absent.exemption("maintenance").is_none());
/// let p: IntentPolicy = serde_json::from_str(
///     r#"{"binding": "required", "exemptions": [{"id": "maintenance"}]}"#,
/// )
/// .unwrap();
/// assert!(p.exemption("maintenance").is_some());
/// assert!(p.exemption("because-i-say-so").is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize, JsonSchema)]
pub struct IntentPolicy {
    /// `intent.binding:` — `off`, `advisory` or `required`.
    #[serde(default)]
    pub binding: BindingMode,
    /// `intent.exemptions:` — the classes a worker may give instead of naming work.
    #[serde(default)]
    pub exemptions: Vec<ExemptionClass>,
}

impl IntentPolicy {
    /// The declared class with this id, when the policy declares one.
    ///
    /// ```
    /// use majordomus_cli::policy::IntentPolicy;
    /// assert!(IntentPolicy::default().exemption("x").is_none());
    /// ```
    pub fn exemption(&self, id: &str) -> Option<&ExemptionClass> {
        self.exemptions.iter().find(|c| c.id == id)
    }
}

/// `session:` — what the episode boundary does beyond drawing itself.
///
/// Only the half two entry paths both read is typed here. The rest of the block is carried
/// through unread, as every other key is: the policy schema owns the full shape.
///
/// ```
/// use majordomus_cli::policy::SessionPolicy;
/// // A policy that says nothing about it still converges. The default is what this
/// // repository's policy and the skeleton a new one is written from both declare, and a
/// // policy that could not be read must not silently change behaviour.
/// assert!(SessionPolicy::default().ensure_server_on_start);
/// assert!(SessionPolicy::default().knowledge_on_end);
/// assert!(SessionPolicy::default().knowledge_on_compact);
/// // and a repository that has turned one off is read as having turned it off
/// let off: SessionPolicy =
///     serde_json::from_str(r#"{"ensure_server_on_start": false, "knowledge_on_end": false}"#)
///         .expect("a session block");
/// assert!(!off.ensure_server_on_start);
/// assert!(!off.knowledge_on_end);
/// assert!(off.knowledge_on_compact, "the two switches are independent");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SessionPolicy {
    /// `session.freshness:` — how old a continuation record may be before it stops being
    /// current. A separate question from divergence, which is about git topology and says
    /// nothing about age.
    #[serde(default)]
    pub freshness: FreshnessPolicy,
    /// Whether entering the repository converges on a ready shared server.
    ///
    /// One switch, both entry paths: the provider's start event (ADR 0035) and the file a
    /// shell evaluates on entry (ADR 0043). It defaults to `true` because that is what
    /// this repository's policy and the skeleton a new one is written from both declare,
    /// and because a policy that could not be read must not silently change behaviour —
    /// an unreadable policy is `doctor`'s finding, not a reason to stop converging.
    #[serde(default = "yes")]
    pub ensure_server_on_start: bool,
    /// Whether closing an episode derives the knowledge it produced into candidate records
    /// under the tracked knowledge section (ADR 0091). Read here so that
    /// `knowledge_base.status` judges a silent writer only where the writer is switched on,
    /// and defaults to `true` for the reason `ensure_server_on_start` does: the policy and
    /// the skeleton both declare it, and an unreadable policy must not change behaviour.
    #[serde(default = "yes")]
    pub knowledge_on_end: bool,
    /// Whether a provider's compaction event derives the same records. Independent of
    /// `checkpoint_on_compact`: the two record different things.
    #[serde(default = "yes")]
    pub knowledge_on_compact: bool,
    /// `session.brief_interval_minutes:` — how often a session reports on itself without
    /// being asked (ADR 0136). Absent is the default `brief.session` carries; the provider
    /// mod reads the interval from that answer rather than from this file.
    #[serde(default)]
    pub brief_interval_minutes: Option<u64>,
    /// `session.edits_require_claim:` — whether a provider's tool may write a file of the
    /// checkout only while a claim covers it: the active task's scope, or a live mesh claim
    /// of the writing session (I2735, [`crate::guard`]). Off unless a repository turns it
    /// on, because it refuses edits, and a repository that never asked for that must not
    /// find its workers stopped by an upgrade. Whether an unclaimed edit is refused or only
    /// reported is `edit_guard_mode`.
    #[serde(default)]
    pub edits_require_claim: bool,
    /// `session.edit_guard_mode:` — what the edit guard does with an edit no claim covers,
    /// once `edits_require_claim` asks it to judge one: `advisory` reports it and lets it
    /// through, `refuse` stops it (I3322). Wiring the guard into a provider and refusing with
    /// it are two changes, because a repository whose policy already asked for claims has
    /// workers editing without them the moment the hook is wired; advisory is what the
    /// report of who those workers are is gathered from, before refusal is turned on (I3323).
    ///
    /// ```
    /// use majordomus_cli::policy::{EditGuardMode, SessionPolicy};
    /// assert_eq!(SessionPolicy::default().edit_guard_mode, EditGuardMode::Advisory);
    /// let refusing: SessionPolicy =
    ///     serde_json::from_str(r#"{"edit_guard_mode": "refuse"}"#).expect("a session block");
    /// assert_eq!(refusing.edit_guard_mode, EditGuardMode::Refuse);
    /// // a word the schema does not admit is the schema's finding, and is read as the one
    /// // mode that stops nobody rather than as a policy that does not load at all
    /// let unknown: SessionPolicy =
    ///     serde_json::from_str(r#"{"edit_guard_mode": "enforce"}"#).expect("a session block");
    /// assert_eq!(unknown.edit_guard_mode, EditGuardMode::Advisory);
    /// ```
    #[serde(default, deserialize_with = "edit_guard_mode")]
    pub edit_guard_mode: EditGuardMode,
    /// `session.stranded_after:` — how long an open episode may be silent before its client
    /// is taken to be gone (`90s`, `30m`, `12h`). `majordomus recover` reads it to judge an
    /// episode stranded, and `worktree.uncommitted` reads the same value twice over: an
    /// episode silent this long holds no work, and uncommitted work untouched this long
    /// that nothing holds is abandoned. Absent is absent: no reader carries a default of
    /// its own, because a second copy of the number is the drift the policy exists to stop.
    ///
    /// ```
    /// use majordomus_cli::policy::SessionPolicy;
    /// let declared: SessionPolicy =
    ///     serde_json::from_str(r#"{"stranded_after": "12h"}"#).expect("a session block");
    /// assert_eq!(declared.stranded_after.as_deref(), Some("12h"));
    /// assert_eq!(SessionPolicy::default().stranded_after, None, "absent is not a default");
    /// // a bare number is seconds, as the shell reader takes it, and never a parse failure
    /// // that would take the rest of the policy down with it
    /// let bare: SessionPolicy =
    ///     serde_json::from_str(r#"{"stranded_after": 3600}"#).expect("a session block");
    /// assert_eq!(bare.stranded_after.as_deref(), Some("3600"));
    /// ```
    #[serde(default, deserialize_with = "scalar_text")]
    pub stranded_after: Option<String>,
}

/// A scalar read as the text it was written as: the subset reader hands `12h` over as a
/// string and `3600` as a number, and both are the same kind of value to a duration.
fn scalar_text<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<String>, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => Some(s),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
}

impl Default for SessionPolicy {
    fn default() -> Self {
        SessionPolicy {
            freshness: FreshnessPolicy::default(),
            ensure_server_on_start: true,
            knowledge_on_end: true,
            knowledge_on_compact: true,
            brief_interval_minutes: None,
            edits_require_claim: false,
            edit_guard_mode: EditGuardMode::Advisory,
            stranded_after: None,
        }
    }
}

/// `session.edit_guard_mode:` — what the edit guard does with an unclaimed edit (I3322).
///
/// Absent is `advisory`, for the reason `edits_require_claim` is absent-off: the guard is
/// wired by `capture install`, and a repository whose policy turned claims on before the hook
/// existed must not find its workers stopped by the upgrade that wires it. Refusal is a
/// decision a repository writes down.
///
/// ```
/// use majordomus_cli::policy::EditGuardMode;
/// assert_eq!(EditGuardMode::default(), EditGuardMode::Advisory);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditGuardMode {
    /// Say the edit was unclaimed, on stderr and in the checkout's record of unclaimed edits,
    /// and let it through.
    #[default]
    Advisory,
    /// Refuse it: the provider's pre-tool hook exits 2 with the reason and the remedy.
    Refuse,
}

/// `refuse` is the one word that refuses; anything else, a misspelling included, is advisory.
/// The schema names the two words and `doctor` reports a third; reading it here as a parse
/// failure would take the whole policy down with one key, and every reader of it.
fn edit_guard_mode<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<EditGuardMode, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) if s == "refuse" => EditGuardMode::Refuse,
        _ => EditGuardMode::Advisory,
    })
}

fn yes() -> bool {
    true
}

/// The policy as loaded: the typed value, where it came from, and the hash the stamps
/// carry.
#[derive(Debug, Clone)]
pub struct LoadedPolicy {
    /// The typed policy.
    pub policy: Policy,
    /// Repository-relative path of the policy file.
    pub path: String,
    /// SHA-256 (hex) of the [`normal_form`] of the policy file followed by that of every
    /// profile file, in name order, concatenated: exactly what the shell tool's
    /// `mj_policy_cat` hashes. A comment or a blank line does not move it (I1991).
    pub sha256: String,
}

impl LoadedPolicy {
    /// Read the policy and profiles of a repository.
    pub fn load(repository: &Repository) -> Result<Self> {
        let rel =
            repository
                .section_path(POLICY_SECTION)
                .ok_or_else(|| Error::InvalidManifest {
                    path: repository.root().join(crate::repository::MANIFEST),
                    reason: format!("the manifest names no `{POLICY_SECTION}` section"),
                })?;
        let path = repository.root().join(&rel);
        let text = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
        let policy: Policy = yaml::parse_into(&text).map_err(|reason| Error::InvalidPolicy {
            path: path.clone(),
            reason,
        })?;
        // The one point a repository's policy is read, and therefore the one place the lease
        // timings can be declared for this process. `declare_timings` is a OnceLock set, so
        // reading the policy twice does not move a judgement already in flight.
        crate::lease::declare_timings(&policy.server);
        let mut hasher = Sha256::new();
        hasher.update(normal_form(&text).as_bytes());
        for profile in profile_files(repository)? {
            let bytes = std::fs::read(&profile).map_err(|e| Error::io(&profile, e))?;
            hasher.update(normal_form(&String::from_utf8_lossy(&bytes)).as_bytes());
        }
        Ok(LoadedPolicy {
            policy,
            path: rel,
            sha256: format!("{:x}", hasher.finalize()),
        })
    }
}

/// The normal form of a file in the layer's YAML subset, which the policy hash covers in
/// place of its bytes: trailing spaces, tabs and carriage returns dropped; blank lines and
/// whole-line comments dropped; a trailing comment (a `#` after a space or tab) dropped
/// from a line that holds no quote, since inside a quoted scalar ` #` may be text.
/// Indentation, order and every value are kept, and every line ends in a newline.
///
/// It is the shell tool's `mj_yaml_normal` (lib/common.sh), line for line: the two must
/// agree, or each renderer would call the other's bootstraps stale. The subset refuses
/// block scalars, so no `#` line is ever content.
///
/// ```
/// use majordomus_cli::policy::normal_form;
///
/// let edited = "# a new comment\nversion: 1   # the schema\n\ncontext:\n  name: \"a #b\"\n";
/// assert_eq!(normal_form(edited), "version: 1\ncontext:\n  name: \"a #b\"\n");
/// assert_eq!(normal_form(edited), normal_form("version: 1\ncontext:\n  name: \"a #b\"\n"));
/// assert_ne!(normal_form("a: 1\n"), normal_form("a: 2\n"));
/// ```
pub fn normal_form(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for raw in text.split('\n') {
        let mut line = raw.trim_end_matches([' ', '\t', '\r']);
        let body = line.trim_start_matches([' ', '\t']);
        if body.is_empty() || body.starts_with('#') {
            continue;
        }
        if !line.contains(['\'', '"']) {
            let b = line.as_bytes();
            if let Some(i) =
                (1..b.len()).find(|&i| b[i] == b'#' && (b[i - 1] == b' ' || b[i - 1] == b'\t'))
            {
                line = line[..i].trim_end_matches([' ', '\t']);
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The profile files, `<profiles>/*.yaml`, sorted by name. An absent directory is no
/// profile, not an error.
pub fn profile_files(repository: &Repository) -> Result<Vec<PathBuf>> {
    let Some(rel) = repository.section_path(PROFILES_SECTION) else {
        return Ok(Vec::new());
    };
    let dir = repository.root().join(rel);
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(&dir, e)),
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "yaml") && p.is_file())
        .collect();
    files.sort();
    Ok(files)
}

/// The repository-relative directory where a repository may override a provider template.
pub fn repository_providers_dir(repository: &Repository) -> PathBuf {
    repository
        .ai_dir()
        .join(&repository.manifest().repo.path)
        .join("providers")
}

/// Hex SHA-256 of a text.
pub fn sha256_hex(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    format!("{:x}", h.finalize())
}

/// Hex SHA-256 of arbitrary bytes: the same digest [`sha256_hex`] takes, for content that
/// is not necessarily text. A file the repository tracks may hold anything, and decoding it
/// to hash it would be a decision about its encoding that nothing here is entitled to make.
///
/// ```
/// use majordomus_cli::policy::{sha256_bytes_hex, sha256_hex};
/// assert_eq!(sha256_bytes_hex(b"majordomus"), sha256_hex("majordomus"));
/// assert_ne!(sha256_bytes_hex(&[0xff, 0xfe]), sha256_bytes_hex(&[0xfe, 0xff]));
/// ```
pub fn sha256_bytes_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

/// A path is inside `root` after lexical normalisation: no absolute path, no `..`
/// component, nothing empty.
pub fn is_safe_relative(path: &str) -> bool {
    let p = Path::new(path);
    !path.is_empty()
        && !p.is_absolute()
        && p.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `session.stranded_after` is read as the text it was written as: a duration as a
    /// string, a bare number as its digits, anything else as absent, and a value that is
    /// not even well-formed as the parse failure it is.
    #[test]
    fn a_stranded_after_is_text_a_number_or_absent() {
        let read = |json: &str| serde_json::from_str::<SessionPolicy>(json);
        let text = read(r#"{"stranded_after": "12h"}"#).unwrap();
        assert_eq!(text.stranded_after.as_deref(), Some("12h"));
        let number = read(r#"{"stranded_after": 3600}"#).unwrap();
        assert_eq!(number.stranded_after.as_deref(), Some("3600"));
        let other = read(r#"{"stranded_after": true}"#).unwrap();
        assert_eq!(other.stranded_after, None);
        assert!(read(r#"{"stranded_after": tru}"#).is_err());
    }

    /// `session.edit_guard_mode` refuses only on the word `refuse`: any other word or value is
    /// advisory, and a value that is not even well-formed is the parse failure it is.
    #[test]
    fn an_edit_guard_mode_refuses_only_on_its_word() {
        let read = |json: &str| serde_json::from_str::<SessionPolicy>(json);
        let mode = |json: &str| read(json).unwrap().edit_guard_mode;
        assert_eq!(
            mode(r#"{"edit_guard_mode": "refuse"}"#),
            EditGuardMode::Refuse
        );
        assert_eq!(
            mode(r#"{"edit_guard_mode": "advisory"}"#),
            EditGuardMode::Advisory
        );
        assert_eq!(
            mode(r#"{"edit_guard_mode": "enforce"}"#),
            EditGuardMode::Advisory
        );
        assert_eq!(mode(r#"{"edit_guard_mode": 2}"#), EditGuardMode::Advisory);
        assert_eq!(mode("{}"), EditGuardMode::Advisory);
        assert!(read(r#"{"edit_guard_mode": tru}"#).is_err());
    }

    #[test]
    fn a_comment_or_a_blank_line_is_not_part_of_the_normal_form() {
        let plain = "version: 1\ncontext:\n  budget: 150\n  list: [a, b]\n";
        let commented = "# head\nversion: 1 # v\r\n\ncontext:   \n  # inside\n  budget: 150\t# cap\n  list: [a, b] #l\n";
        assert_eq!(normal_form(commented), plain);
        // a quoted line keeps what follows its quote, and a `#` with no space before it is text
        assert_eq!(normal_form("a: 'x' # c\n"), "a: 'x' # c\n");
        assert_eq!(normal_form("a: b#c\n"), "a: b#c\n");
        // the last line needs no newline, and indentation is significant
        assert_eq!(normal_form("a:\n  b: 1"), "a:\n  b: 1\n");
        assert_ne!(normal_form("a:\n  b: 1\n"), normal_form("a:\nb: 1\n"));
    }

    #[test]
    fn the_intent_block_is_read_from_the_policy_file_and_absent_means_off() {
        let absent: Policy = yaml::parse_into("version: 1\n").expect("a policy");
        assert_eq!(absent.intent.binding, BindingMode::Off);
        assert!(absent.intent.exemptions.is_empty());
        let p: Policy = yaml::parse_into(
            "version: 1\nintent:\n  binding: required\n  exemptions:\n    - id: emergency\n      description: Restoring a broken trunk\n    - id: maintenance\n",
        )
        .expect("a policy with an intent block");
        assert_eq!(p.intent.binding, BindingMode::Required);
        let class = p.intent.exemption("emergency").expect("the declared class");
        assert_eq!(class.description, "Restoring a broken trunk");
        assert_eq!(p.intent.exemption("maintenance").unwrap().description, "");
        assert!(p.intent.exemption("whim").is_none());
        // each mode is the word the file spells it with
        for (mode, word) in [
            (BindingMode::Off, "off"),
            (BindingMode::Advisory, "advisory"),
            (BindingMode::Required, "required"),
        ] {
            assert_eq!(mode.as_str(), word);
            let read: BindingMode = serde_json::from_value(serde_json::json!(word)).unwrap();
            assert_eq!(read, mode);
        }
    }

    #[test]
    fn projection_defaults_are_file_mode_and_not_always_loaded() {
        let p: Policy = yaml::parse_into(
            "version: 1\nprojections:\n  - provider: agents\n    target: AGENTS.md\n",
        )
        .unwrap();
        assert_eq!(p.projections.len(), 1);
        assert_eq!(p.projections[0].mode, ProjectionMode::File);
        assert!(!p.projections[0].always_loaded);
        assert_eq!(p.profiles.default, None);
    }

    #[test]
    fn unknown_projection_keys_are_refused() {
        let r: std::result::Result<Policy, String> = yaml::parse_into(
            "projections:\n  - provider: agents\n    target: AGENTS.md\n    colour: red\n",
        );
        assert!(r.unwrap_err().contains("colour"));
    }

    #[test]
    fn safe_relative_paths() {
        assert!(is_safe_relative("AGENTS.md"));
        assert!(is_safe_relative("docs/x/y.md"));
        assert!(is_safe_relative("./AGENTS.md"));
        assert!(!is_safe_relative(""));
        assert!(!is_safe_relative("/etc/passwd"));
        assert!(!is_safe_relative("../x"));
        assert!(!is_safe_relative("a/../../x"));
    }
}

/// `server:` — what a lease contest is judged by.
///
/// Every field is optional and absent means "keep the compiled default", which is why there
/// is no reader-side default *value* here: the defaults live in one place, `lease::Timings`,
/// and this block only says which of them this repository overrides.
///
/// ```
/// use majordomus_cli::policy::ServerPolicy;
/// // a policy that predates the block: absent, not defaulted to zero
/// assert_eq!(ServerPolicy::default().probe_timeout_seconds, None);
/// let p: ServerPolicy =
///     serde_json::from_str(r#"{"probe_timeout_seconds": 5}"#).expect("a server block");
/// assert_eq!(p.probe_timeout_seconds, Some(5));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
pub struct ServerPolicy {
    /// `server.probe_timeout_seconds:` — how long a probe waits for the current owner before
    /// that silence counts as evidence that it is gone.
    #[serde(default)]
    pub probe_timeout_seconds: Option<u64>,
    /// `server.bind_grace_seconds:` — how long a lease naming no URL yet is left alone,
    /// because a server writes its lease before it can serve.
    #[serde(default)]
    pub bind_grace_seconds: Option<u64>,
    /// `server.join_timeout_seconds:` — how long a process waits to join or create the lease
    /// file before refusing rather than waiting forever.
    #[serde(default)]
    pub join_timeout_seconds: Option<u64>,
    /// `server.busy_grace_seconds:` — how long a live owner that does not answer is waited
    /// on, and asked again, before its lease is taken over.
    #[serde(default)]
    pub busy_grace_seconds: Option<u64>,
    /// `server.read_deadline_seconds:` — how long the shared server lets a connection go
    /// without a request read in full on it before it closes the connection.
    #[serde(default)]
    pub read_deadline_seconds: Option<u64>,
    /// `server.idle_seconds:` — how long a server started for a checkout no client owns
    /// (`serve ensure`, a shell entering the checkout) outlives its last peer before it stops
    /// by itself. `--idle` on the command line overrides it.
    #[serde(default)]
    pub idle_seconds: Option<u64>,
}
