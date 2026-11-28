//! The descriptor: everything a projection may say about a capability, and nothing else.
//!
//! # What this module owns
//!
//! [`Capability`] is the value the whole executable is a projection of. It carries identity
//! ([`CapabilityId`], [`ModuleId`]), what the thing is ([`CapabilityKind`]), the canonical
//! schemas of its input and output, where it came from ([`Provenance`]), where it is
//! projected ([`Exposure`]), where it means anything ([`Availability`]), who it is for
//! ([`Visibility`]), where it stands ([`Stability`]), and the two operational policies a
//! call is subject to ([`CachePolicy`], [`BenchmarkPolicy`]).
//!
//! # What it deliberately does not own
//!
//! There is no handler here and no transport type. A descriptor is plain data: it
//! serialises, it round-trips, and it can be read by something that cannot execute
//! anything — which is what lets the generated reference, the site dataset and the OpenAPI
//! document be built from the same value the executor dispatches on. Execution lives in
//! [`super::handler`]; the collection and its invariants live in [`super::registry`].
//!
//! # Declared against classified
//!
//! Two fields are *classified* rather than declared: [`Availability::classify`] and
//! [`Visibility::classify`] compute their values from the kind and the exposures the
//! declaration already carries. Asking each declaration to restate them would be the same
//! knowledge written twice, and the second copy is the one that goes wrong. Both matches are
//! exhaustive with no fallback arm on purpose, so a new kind or a new transport is a compile
//! error here rather than a silent default in a page that then links to nothing.
//!
//! # Invariants
//!
//! Nothing in this module enforces anything: a descriptor can be built wrong and the
//! registry is what refuses it. What lives here is the vocabulary each check is written
//! against — the grammar of an id, the shape of a route, the states a policy may be in —
//! each with its own validator returning the reason it failed rather than a boolean.
//!
//! ```
//! use majordomus_cli::capability::{
//!     Availability, CapabilityId, CapabilityKind, CliExposure, Exposure, Visibility,
//! };
//!
//! let id = CapabilityId::parse("repository.info").unwrap();
//! assert_eq!(id.namespace(), "repository");
//!
//! // a capability offered only on the command line is developer-facing, and needs a
//! // process to answer at all — neither of which its declaration had to say
//! let exposure = Exposure {
//!     cli: Some(CliExposure { path: vec!["scope".into()] }),
//!     ..Default::default()
//! };
//! assert_eq!(Visibility::classify(&exposure), Visibility::Developer);
//! assert_eq!(
//!     Availability::classify(CapabilityKind::Query, &exposure),
//!     Availability::Runtime
//! );
//! ```

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::schema::CanonicalSchema;

/// A stable, globally meaningful identity: a namespace, a dot, and a local part.
/// `repository.info` and `objects.get` for executables; `<kind>.<identity>` for a
/// declarative object (`rule.majordomus.scope-integrity@1`, `document.docs/CLI.md`,
/// `policy..ai/repo/policy.yaml`).
///
/// Grammar: the namespace matches `[a-z][a-z0-9_-]*`; the local part is non-empty and
/// carries no whitespace or control character, any other Unicode included, because it is
/// opaque: a path, a versioned identity, or a name, as the kind's identity rule produced it.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct CapabilityId(String);

impl CapabilityId {
    /// Parse and validate.
    ///
    /// ```
    /// use majordomus_cli::capability::CapabilityId;
    /// let id = CapabilityId::parse("rule.majordomus.scope-integrity@1").unwrap();
    /// assert_eq!(id.namespace(), "rule");
    /// assert!(CapabilityId::parse("Repository.info").is_err(), "namespace is lowercase");
    /// assert!(CapabilityId::parse("repository").is_err(), "a dot is required");
    /// assert!(CapabilityId::parse("document.docs/Příručka.md").is_ok(), "the local part is opaque");
    /// ```
    pub fn parse(text: &str) -> Result<Self, String> {
        let bytes = text.as_bytes();
        if bytes.is_empty() {
            return Err("empty".into());
        }
        if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err("carries whitespace or a control character".into());
        }
        let Some((namespace, local)) = text.split_once('.') else {
            return Err("needs a namespace, a dot, and a local part".into());
        };
        let mut chars = namespace.chars();
        let ok_namespace = chars.next().is_some_and(|c| c.is_ascii_lowercase())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
        if !ok_namespace {
            return Err(format!("namespace '{namespace}' is not [a-z][a-z0-9_-]*"));
        }
        if local.is_empty() {
            return Err("the local part after the dot is empty".into());
        }
        Ok(CapabilityId(text.to_string()))
    }

    /// For descriptors written in code (the `capability!` macro); validated when the
    /// registry is built, never before.
    pub fn unchecked(text: &str) -> Self {
        CapabilityId(text.to_string())
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The first segment.
    pub fn namespace(&self) -> &str {
        self.0.split('.').next().unwrap_or_default()
    }
}

impl fmt::Display for CapabilityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A module identity: the namespace of every capability the module composes, matching
/// `[a-z][a-z0-9_-]*`. Builtin modules declare theirs in `module!`; a declarative
/// object's module is its kind.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct ModuleId(String);

impl ModuleId {
    /// Parse and validate.
    ///
    /// ```
    /// use majordomus_cli::capability::ModuleId;
    /// assert!(ModuleId::parse("repository").is_ok());
    /// assert!(ModuleId::parse("Repository").is_err());
    /// assert!(ModuleId::parse("").is_err());
    /// ```
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut chars = text.chars();
        let ok = chars.next().is_some_and(|c| c.is_ascii_lowercase())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
        if ok {
            Ok(ModuleId(text.to_string()))
        } else {
            Err(format!("module id '{text}' is not [a-z][a-z0-9_-]*"))
        }
    }

    /// For descriptors written in code; validated when the registry is built.
    pub fn unchecked(text: &str) -> Self {
        ModuleId(text.to_string())
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ModuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Why an executable capability is not benchmarked. Typed, so that a waiver is a
/// reviewable statement and never a convenience; `not_executable` is the registry's own
/// reason for resources and is never written by hand.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WaiverReason {
    /// A resource: read, never executed; nothing to time but `objects.get`, which is.
    NotExecutable,
    /// The capability changes something outside this process and cannot be run in a loop.
    Destructive,
    /// The capability talks to something the benchmark host cannot provide.
    ExternalDependency,
    /// The capability starts, or answers about, work that exists only while it is running.
    /// A benchmark host cannot stage an execution to read, and running the operation in a
    /// loop would measure the work rather than the operation.
    TransientState,
    /// The capability answers about what this repository has *published*, so its input is a
    /// release: a version tag, the commit it points at, and the projection committed there.
    /// A benchmark fixture is a repository that has published nothing, and the honest answer
    /// in one is a refusal — so the case would time an error path and call it coverage.
    /// Distinct from [`WaiverReason::ExternalDependency`]: nothing outside this process is
    /// consulted, and distinct from [`WaiverReason::TransientState`]: the history is durable,
    /// it simply does not exist yet where the benchmark runs.
    PublishedHistory,
    /// The capability answers from a declaration this repository keeps about its own records
    /// (the delivery board's lanes over this repository's milestones, share/board.yaml), and
    /// refuses a record the declaration does not place. A benchmark fixture's records are in
    /// no such declaration, so its honest answer there is a refusal, and timing it would time
    /// an error path. The answer is proved over this repository by the capability's own tests.
    RepositoryDeclaration,
}

/// What a repository must hold before a conditional benchmark requirement applies to it.
/// Typed, like a waiver's reason, so that the condition is a reviewable statement on the
/// descriptor and never a provider quietly returning nothing.
///
/// ```
/// use majordomus_cli::capability::BenchmarkPrecondition;
/// let p: BenchmarkPrecondition = serde_json::from_str(r#""plan_holds_an_issue""#).unwrap();
/// assert_eq!(p, BenchmarkPrecondition::PlanHoldsAnIssue);
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BenchmarkPrecondition {
    /// The plan holds at least one issue. A command whose every honest case is a refusal
    /// chosen from an issue's own status has no such refusal in a plan with no issue: the
    /// only answer there is a lookup miss, which times an error path and is not the
    /// operation.
    PlanHoldsAnIssue,
}

impl BenchmarkPrecondition {
    /// Does the repository this index describes hold what the precondition names?
    ///
    /// It is answered from the index, so the same capability can be a requirement in one
    /// repository and inapplicable in another without any provider returning nothing.
    ///
    /// ```
    /// use majordomus_cli::capability::BenchmarkPrecondition;
    /// use majordomus_cli::synthetic::SyntheticRepository;
    ///
    /// let repo = SyntheticRepository::small().unwrap();
    /// let p = BenchmarkPrecondition::PlanHoldsAnIssue;
    ///
    /// // a repository whose plan holds nothing: the requirement does not apply here
    /// assert!(!p.holds(&repo.index().unwrap()));
    ///
    /// // declare where issues live, as `majordomus init` does, and put one issue in the plan
    /// let sources = repo.root().join(".ai/repo/knowledge/sources.yaml");
    /// let mut text = std::fs::read_to_string(&sources).unwrap();
    /// text.push_str("  - id: issue\n    kind: issue\n    discovery: vcs\n    pathspec: ':(glob).ai/repo/project/issues/*.yaml'\n    required: false\n");
    /// std::fs::write(&sources, text).unwrap();
    /// let issues = repo.root().join(".ai/repo/project/issues");
    /// std::fs::create_dir_all(&issues).unwrap();
    /// std::fs::write(
    ///     issues.join("I0001.yaml"),
    ///     "id: I0001\nmilestone: M000\ntitle: A first issue\nslug: a-first-issue\n\
    ///      priority: p1\nprofile: implementation\nobjective: \"Do the first thing.\"\n\
    ///      scope:\n  - lib\nacceptance_criteria:\n  - It is done\nvalidation:\n  - \"true\"\n\
    ///      evidence_required:\n  - proof\n",
    /// )
    /// .unwrap();
    ///
    /// // the same precondition now holds, answered from the index alone
    /// assert!(p.holds(&repo.index().unwrap()));
    /// ```
    pub fn holds(self, index: &crate::index::Index) -> bool {
        match self {
            Self::PlanHoldsAnIssue => index.objects.iter().any(|o| o.kind == crate::plan::ISSUE),
        }
    }
}

/// Whether the capability is a benchmark target. `Required` is the default and the norm:
/// every executable capability is timed directly and through every transport it is
/// exposed on, with the cases its input type provides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "policy", rename_all = "snake_case")]
pub enum BenchmarkPolicy {
    /// Timed directly and through every exposure; coverage fails without a case.
    Required,
    /// Required exactly like `Required` in a repository where the precondition holds, and
    /// reported as inapplicable — never covered, never waived — where it does not. Not a
    /// waiver: with the precondition met and no case, the requirement is missing.
    RequiredWhen {
        /// What the repository must hold.
        precondition: BenchmarkPrecondition,
    },
    /// Not timed, for the typed reason; coverage reports it as waived, never as covered.
    Waived {
        /// Why.
        reason: WaiverReason,
    },
}

impl BenchmarkPolicy {
    /// Is the capability a benchmark target at all — required, unconditionally or on a
    /// precondition? Only a waiver says no.
    ///
    /// A conditional requirement is a target even where its precondition does not hold:
    /// being inapplicable to one repository is not the same as being waived, and coverage
    /// only decides applicability after this has said the capability is timed at all.
    ///
    /// ```
    /// use majordomus_cli::capability::{BenchmarkPolicy, BenchmarkPrecondition, WaiverReason};
    ///
    /// assert!(BenchmarkPolicy::Required.is_target());
    ///
    /// // conditional, and still a target: the precondition decides applicability, not this
    /// let conditional = BenchmarkPolicy::RequiredWhen {
    ///     precondition: BenchmarkPrecondition::PlanHoldsAnIssue,
    /// };
    /// assert!(conditional.is_target());
    ///
    /// // only a waiver takes a capability out of the benchmark set
    /// let waived = BenchmarkPolicy::Waived { reason: WaiverReason::PublishedHistory };
    /// assert!(!waived.is_target());
    /// ```
    pub fn is_target(self) -> bool {
        !matches!(self, Self::Waived { .. })
    }
}

/// Whether, and how, the executor keeps results of this capability. Cache lives in the
/// executor and nowhere else, so MCP, HTTP and the command line share one; the key is the
/// canonical id, the normalised input and the registry fingerprint, so a changed
/// repository never answers from an old entry. The two narrower policies add to the key
/// what the registry fingerprint cannot see: the context's own reading of the repository
/// ([`CachePolicy::Generation`]) and the state of the checkout itself
/// ([`CachePolicy::Checkout`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "policy", rename_all = "snake_case")]
pub enum CachePolicy {
    /// Every call runs the handler.
    Disabled,
    /// Results are kept in this process's memory, bounded, for equal inputs.
    Process {
        /// The most entries kept for this capability; the oldest is evicted first.
        max_entries: usize,
        /// Seconds an entry stays valid; `None` for the life of the process.
        #[serde(skip_serializing_if = "Option::is_none")]
        ttl_seconds: Option<u64>,
    },
    /// Results are kept for equal inputs while the context that computed them is the one
    /// asked: for a capability that is a function of the index and the registry alone,
    /// including the git state the index was read at, which the registry fingerprint does
    /// not cover. A reload of the repository is a new context, and so a new key.
    Generation {
        /// The most entries kept for this capability; the oldest is evicted first.
        max_entries: usize,
    },
    /// Results are kept for equal inputs while the context is the same *and* the checkout
    /// is as it was: HEAD, the staging index, the refs and every changed or untracked path
    /// of the work tree, fingerprinted again on every call
    /// (`capability::checkout`). For a capability that reads git, the index and the
    /// files of the work tree, and nothing that fingerprint cannot see: no ignored file, no
    /// other process, no network, no clock. A checkout git cannot fingerprint is not cached.
    Checkout {
        /// The most entries kept for this capability; the oldest is evicted first.
        max_entries: usize,
    },
}

impl CachePolicy {
    /// Is the policy well-formed? The reason when it is not.
    ///
    /// ```
    /// use majordomus_cli::capability::CachePolicy;
    /// assert!(CachePolicy::Disabled.validate().is_ok());
    /// assert!(CachePolicy::Process { max_entries: 0, ttl_seconds: None }.validate().is_err());
    /// assert!(CachePolicy::Checkout { max_entries: 0 }.validate().is_err());
    /// assert!(CachePolicy::Generation { max_entries: 4 }.validate().is_ok());
    /// ```
    pub fn validate(&self) -> Result<(), String> {
        match self {
            CachePolicy::Disabled => Ok(()),
            _ if self.max_entries() == Some(0) => {
                Err("a process cache with max_entries 0 keeps nothing".into())
            }
            CachePolicy::Process {
                ttl_seconds: Some(0),
                ..
            } => Err("a process cache with ttl_seconds 0 keeps nothing".into()),
            _ => Ok(()),
        }
    }

    /// Does the policy keep anything?
    pub fn is_enabled(&self) -> bool {
        !matches!(self, CachePolicy::Disabled)
    }

    /// The most entries the policy keeps per capability; `None` when it keeps nothing.
    ///
    /// ```
    /// use majordomus_cli::capability::CachePolicy;
    /// assert_eq!(CachePolicy::Disabled.max_entries(), None);
    /// assert_eq!(CachePolicy::Checkout { max_entries: 2 }.max_entries(), Some(2));
    /// ```
    pub fn max_entries(&self) -> Option<usize> {
        match *self {
            CachePolicy::Disabled => None,
            CachePolicy::Process { max_entries, .. }
            | CachePolicy::Generation { max_entries }
            | CachePolicy::Checkout { max_entries } => Some(max_entries),
        }
    }

    /// Seconds an entry stays valid; `None` for as long as its key holds.
    ///
    /// ```
    /// use majordomus_cli::capability::CachePolicy;
    /// let p = CachePolicy::Process { max_entries: 2, ttl_seconds: Some(5) };
    /// assert_eq!(p.ttl_seconds(), Some(5));
    /// assert_eq!(CachePolicy::Generation { max_entries: 2 }.ttl_seconds(), None);
    /// ```
    pub fn ttl_seconds(&self) -> Option<u64> {
        match *self {
            CachePolicy::Process { ttl_seconds, .. } => ttl_seconds,
            _ => None,
        }
    }

    /// The policy in a few words, as the Cockpit and the generated catalogue print it.
    ///
    /// ```
    /// use majordomus_cli::capability::CachePolicy;
    /// assert_eq!(CachePolicy::Disabled.summary(), "—");
    /// assert_eq!(
    ///     CachePolicy::Process { max_entries: 8, ttl_seconds: Some(5) }.summary(),
    ///     "process, 8 entries, 5s"
    /// );
    /// assert_eq!(
    ///     CachePolicy::Checkout { max_entries: 4 }.summary(),
    ///     "process, 4 entries, per checkout state"
    /// );
    /// ```
    pub fn summary(&self) -> String {
        match *self {
            CachePolicy::Disabled => "—".into(),
            CachePolicy::Process {
                max_entries,
                ttl_seconds: Some(ttl),
            } => format!("process, {max_entries} entries, {ttl}s"),
            CachePolicy::Process { max_entries, .. } => format!("process, {max_entries} entries"),
            CachePolicy::Generation { max_entries } => {
                format!("process, {max_entries} entries, per generation")
            }
            CachePolicy::Checkout { max_entries } => {
                format!("process, {max_entries} entries, per checkout state")
            }
        }
    }
}

/// What a capability is. Three kinds exist because three semantics exist: something that
/// is executed and changes nothing, something that is executed and changes this process's
/// own memory, and something that is read. A command may also write the repository's own
/// tracked records, which its kind does not say and its execution policy does
/// ([`ExecutionPolicy::writes_repository`]).
///
/// How *long* a call takes is not a kind. A read that walks every file of the layer is
/// still a read, and the thing that makes it worth watching — that it reports as it goes
/// and stops when it is asked to — is one property of its handler, declared with
/// [`crate::capability::Executable::cancellable`] and carried on [`ExecutionPolicy`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum CapabilityKind {
    /// Executable and read-only: a typed handler, an input schema, an output schema.
    Query,
    /// Executable and changing something: a typed handler, bound to `POST` over HTTP, and
    /// announced to MCP clients as not read-only. Most reach no further than this process's
    /// own memory (a peer announcing itself); one that writes the repository's tracked
    /// records says so on its execution policy, which is where a projection reads it.
    Command,
    /// Declarative content the repository holds: read as it is, never executed.
    Resource,
}

impl CapabilityKind {
    /// Is a capability of this kind called, with a handler, rather than read?
    ///
    /// ```
    /// use majordomus_cli::capability::CapabilityKind;
    /// assert!(CapabilityKind::Query.is_executable() && CapabilityKind::Command.is_executable());
    /// assert!(!CapabilityKind::Resource.is_executable());
    /// ```
    pub fn is_executable(self) -> bool {
        !matches!(self, CapabilityKind::Resource)
    }

    /// Does a call of this kind leave the process as it found it?
    ///
    /// ```
    /// use majordomus_cli::capability::CapabilityKind;
    /// assert!(CapabilityKind::Query.is_read_only());
    /// assert!(!CapabilityKind::Command.is_read_only());
    /// ```
    pub fn is_read_only(self) -> bool {
        !matches!(self, CapabilityKind::Command)
    }

    /// The word as serialised.
    pub fn as_str(self) -> &'static str {
        match self {
            CapabilityKind::Query => "query",
            CapabilityKind::Command => "command",
            CapabilityKind::Resource => "resource",
        }
    }
}

/// What running a capability changes outside the caller.
///
/// Classified, never declared: it follows from the kind, which is the field a declaration
/// already carries. A projection reads this to decide whether to ask before running
/// something — the Cockpit's confirmation is derived from it — instead of naming
/// capabilities it must treat carefully, which is a list that goes stale the day after it
/// is written.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
// the component namespace of the OpenAPI document is flat, and `deploy` already has a
// `Concurrency`; each says which it is
#[schemars(rename = "ExecutionEffect")]
pub enum Effect {
    /// Nothing changes. Every query and every resource of this executable.
    Read,
    /// This process's own memory changes, and nothing outside it.
    ProcessState,
    /// The repository changes.
    ///
    /// For most of this executable's life nothing classified to this, because no capability
    /// of any kind wrote to the repository. That day arrived with [ADR 0040]: development
    /// semantics are capabilities of this runtime, and the first of them — `plan.transition`
    /// — stamps a field into an issue's own tracked record. The variant was put on the model
    /// in advance so that when one did, it would say so *here*, where a projection already
    /// reads it and a client already asks before running it, rather than in whichever page
    /// happens to render its button.
    ///
    /// It is not classified from the kind, because the kind cannot know it: a command that
    /// announces a peer and a command that writes a tracked file are the same kind. A
    /// handler that writes the repository says so with
    /// [`ExecutionPolicy::writes_repository`], the way one that stops says so with
    /// [`ExecutionPolicy::stoppable`].
    ///
    /// [ADR 0040]: https://github.com/korczis/prismatic-majordomus/blob/master/.ai/repo/adrs/0040-development-semantics-are-capabilities-of-one-runtime.md
    RepositoryMutation,
    /// Other machines change: the handler reaches, over ssh, machines this process does not
    /// run on, and installs, writes or restarts something there ([ADR 0132]). The strongest
    /// effect a capability can have, and the only one that is open-world: what it changes
    /// outlives this process, this repository and this machine. A handler says so with
    /// [`ExecutionPolicy::changes_other_machines`].
    ///
    /// [ADR 0132]: https://github.com/korczis/prismatic-majordomus/blob/master/.ai/repo/adrs/0132-the-fleet-is-declared-and-rolled-out-by-a-typed-capability.md
    RemoteMutation,
}

/// Whether two executions of one capability may overlap.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ExecutionConcurrency")]
pub enum Concurrency {
    /// Any number at once. Every read is one of these: the index and the registry are
    /// immutable for the life of the process, so concurrent readers cannot interfere.
    Unrestricted,
    /// One at a time. A second execution of the same capability waits for the first, which
    /// is what a capability that changes anything — this process's own memory included —
    /// needs in order to be reasoned about at all.
    Serial,
}

/// What running a capability as an execution means: what it changes, whether asking it to
/// stop achieves anything, and whether two of them may overlap.
///
/// The effect and the concurrency are classified from the kind by
/// [`ExecutionPolicy::classify`], for the same reason [`Availability`] is: the facts are
/// already on the declaration, and asking each `capability!` block to restate them would be
/// one more thing that can disagree with itself.
///
/// Cancellability is the one thing the kind cannot decide, because it is a fact about the
/// handler: whether it looks at its cancellation flag and stops. A handler that does says
/// so with [`crate::capability::Executable::cancellable`], and a client is then told
/// whether a Cancel button will achieve anything instead of being given one that lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExecutionPolicy {
    /// What it changes.
    pub effect: Effect,
    /// Whether asking it to stop does anything. A task looks at its cancellation flag; a
    /// query and a command do not, and a client is told so rather than being given a
    /// button that lies.
    pub cancellable: bool,
    /// Whether two of them may overlap.
    pub concurrency: Concurrency,
    /// Whether the input authenticates its caller.
    ///
    /// A handler whose input is a signed message, and which verifies the signature against
    /// the trust policy before anything changes, admits its caller by that signature and not
    /// by the address the request came from. Only such a handler changes state for a caller
    /// on another host; see [`ExecutionPolicy::admits_remote`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub signed_input: bool,
    /// Whether only a caller on this machine may read it.
    ///
    /// A read that shows the mesh — its sessions, claims, handovers, nodes and journal — is
    /// not the repository's to publish: a server reachable from another host would hand every
    /// trusted node's working state to anyone who asked (ADR 0220 decision 4). Such a read
    /// answers a loopback caller only; a node reads the mesh through its own server, which the
    /// journal already brings up to date. See [`ExecutionPolicy::admits_remote`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local_only: bool,
}

impl ExecutionPolicy {
    /// The policy of a kind.
    ///
    /// ```
    /// use majordomus_cli::capability::{CapabilityKind, Concurrency, Effect, ExecutionPolicy};
    /// let query = ExecutionPolicy::classify(CapabilityKind::Query);
    /// assert_eq!(query.effect, Effect::Read);
    /// assert_eq!(query.concurrency, Concurrency::Unrestricted);
    /// assert!(!query.cancellable, "until its handler says it looks at the flag");
    /// assert!(query.stoppable().cancellable);
    /// let command = ExecutionPolicy::classify(CapabilityKind::Command);
    /// assert_eq!(command.effect, Effect::ProcessState);
    /// assert_eq!(command.concurrency, Concurrency::Serial);
    /// ```
    pub fn classify(kind: CapabilityKind) -> Self {
        match kind {
            // an immutable index and an immutable registry: readers cannot interfere
            CapabilityKind::Query | CapabilityKind::Resource => ExecutionPolicy {
                effect: Effect::Read,
                cancellable: false,
                concurrency: Concurrency::Unrestricted,
                signed_input: false,
                local_only: false,
            },
            // it changes this process's memory, so two of them are made to take turns
            CapabilityKind::Command => ExecutionPolicy {
                effect: Effect::ProcessState,
                cancellable: false,
                concurrency: Concurrency::Serial,
                signed_input: false,
                local_only: false,
            },
        }
    }

    /// The same policy, for a handler that looks at its cancellation flag and stops.
    ///
    /// ```
    /// use majordomus_cli::capability::{CapabilityKind, ExecutionPolicy};
    /// let p = ExecutionPolicy::classify(CapabilityKind::Query).stoppable();
    /// assert!(p.cancellable);
    /// assert_eq!(p.effect, ExecutionPolicy::classify(CapabilityKind::Query).effect);
    /// ```
    pub fn stoppable(self) -> Self {
        ExecutionPolicy {
            cancellable: true,
            ..self
        }
    }

    /// The same policy, for a handler that writes the repository's own tracked files.
    ///
    /// The second and last thing the kind cannot decide. Two commands are the same kind
    /// whether one announces a peer into this process's memory and the other stamps a field
    /// into a record a commit will carry, and the difference is the whole of what a caller
    /// needs to know before saying yes. It is stated by the handler because only the handler
    /// knows it.
    ///
    /// This is a widening and never a narrowing: a query cannot reach for it, because the
    /// registry accepts a declared policy only when it is the kind's own or one of these two
    /// documented additions to it.
    ///
    /// ```
    /// use majordomus_cli::capability::{CapabilityKind, Effect, ExecutionPolicy};
    /// let p = ExecutionPolicy::classify(CapabilityKind::Command).writes_repository();
    /// assert_eq!(p.effect, Effect::RepositoryMutation);
    /// assert!(p.needs_confirmation());
    /// ```
    pub fn writes_repository(self) -> Self {
        ExecutionPolicy {
            effect: Effect::RepositoryMutation,
            ..self
        }
    }

    /// The same policy, for a command whose handler changes other machines — the fifth
    /// documented addition, and like writing the repository only a command may make it. A
    /// caller on another host never runs it ([`ExecutionPolicy::admits_remote`]).
    ///
    /// ```
    /// use majordomus_cli::capability::{CapabilityKind, Effect, ExecutionPolicy};
    /// let p = ExecutionPolicy::classify(CapabilityKind::Command).changes_other_machines();
    /// assert_eq!(p.effect, Effect::RemoteMutation);
    /// assert!(p.needs_confirmation());
    /// assert!(p.hints().open_world);
    /// assert!(!p.admits_remote());
    /// ```
    pub fn changes_other_machines(self) -> Self {
        ExecutionPolicy {
            effect: Effect::RemoteMutation,
            ..self
        }
    }

    /// The same policy, for a command whose input is a signed message the handler verifies
    /// against the trust policy before it changes anything.
    ///
    /// The third documented addition, and the narrowest: the mesh's link and registration
    /// handlers, whose callers are other machines by design and are admitted by a key the
    /// trust policy names. It never combines with writing the repository: a signature
    /// proves who sent a message, not that its sender may change tracked files here.
    ///
    /// ```
    /// use majordomus_cli::capability::{CapabilityKind, ExecutionPolicy};
    /// let p = ExecutionPolicy::classify(CapabilityKind::Command).authenticates_its_input();
    /// assert!(p.signed_input && p.admits_remote());
    /// ```
    pub fn authenticates_its_input(self) -> Self {
        ExecutionPolicy {
            signed_input: true,
            ..self
        }
    }

    /// The same policy, for a read only a caller on this machine may make.
    ///
    /// The fourth documented addition, and a narrowing: a query or resource whose answer is
    /// the mesh's working state rather than the repository's (ADR 0220 decision 4).
    ///
    /// ```
    /// use majordomus_cli::capability::{CapabilityKind, Effect, ExecutionPolicy};
    /// let p = ExecutionPolicy::classify(CapabilityKind::Query).reads_only_locally();
    /// assert!(p.local_only && !p.admits_remote());
    /// assert_eq!(p.effect, Effect::Read);
    /// ```
    pub fn reads_only_locally(self) -> Self {
        ExecutionPolicy {
            local_only: true,
            ..self
        }
    }

    /// May a caller on another host run this?
    ///
    /// A request that arrives from an address that is not loopback has proved nothing about
    /// who sent it: the server has no accounts and no tokens, and the `Origin` check stops a
    /// browser, not a program. Such a caller reads, and changes nothing, unless the input
    /// itself authenticates it ([`ExecutionPolicy::authenticates_its_input`]). A command
    /// that only changes this process's memory is refused too, because some of that memory
    /// is signed by this node and replicated to every runtime that trusts it (ADR 0126).
    ///
    /// ```
    /// use majordomus_cli::capability::{CapabilityKind, ExecutionPolicy};
    /// assert!(ExecutionPolicy::classify(CapabilityKind::Query).admits_remote());
    /// assert!(!ExecutionPolicy::classify(CapabilityKind::Command).admits_remote());
    /// assert!(!ExecutionPolicy::classify(CapabilityKind::Command).writes_repository().admits_remote());
    /// assert!(!ExecutionPolicy::classify(CapabilityKind::Query).reads_only_locally().admits_remote());
    /// ```
    pub fn admits_remote(self) -> bool {
        !self.local_only && (matches!(self.effect, Effect::Read) || self.signed_input)
    }

    /// Should a client ask before running this? True for anything that changes something.
    ///
    /// ```
    /// use majordomus_cli::capability::{CapabilityKind, ExecutionPolicy};
    /// assert!(!ExecutionPolicy::classify(CapabilityKind::Query).needs_confirmation());
    /// assert!(ExecutionPolicy::classify(CapabilityKind::Command).needs_confirmation());
    /// ```
    pub fn needs_confirmation(self) -> bool {
        !matches!(self.effect, Effect::Read)
    }

    /// What a caller may assume about a call before making it, classified from the effect.
    ///
    /// A projection that tells a client how careful to be — MCP's tool annotations, the
    /// site's table of tools, the Cockpit's — renders this value and states none of its
    /// own. Until it existed the MCP projection wrote `destructiveHint: false` and
    /// `idempotentHint: true` as constants, which was true of every tool on the day they
    /// were written and false of the first one that wrote the repository: a sweep that
    /// unlinks files was announced as safe to repeat and unable to destroy anything.
    ///
    /// The classification is conservative in the one direction a caller can survive.
    /// Anything that changes something is not assumed repeatable, because whether a second
    /// call is a no-op is a fact about the handler and no handler has declared it; and
    /// anything that writes the repository may overwrite or remove what was there.
    /// A change to this process's own memory destroys nothing outside it.
    ///
    /// ```
    /// use majordomus_cli::capability::{CapabilityKind, ExecutionPolicy};
    /// let read = ExecutionPolicy::classify(CapabilityKind::Query).hints();
    /// assert!(read.read_only && read.idempotent && !read.destructive);
    /// let memory = ExecutionPolicy::classify(CapabilityKind::Command).hints();
    /// assert!(!memory.read_only && !memory.idempotent && !memory.destructive);
    /// let writer = ExecutionPolicy::classify(CapabilityKind::Command).writes_repository().hints();
    /// assert!(!writer.read_only && !writer.idempotent && writer.destructive);
    /// assert!(!writer.open_world, "writing the repository stays on this machine");
    /// ```
    pub fn hints(self) -> Hints {
        match self.effect {
            Effect::Read => Hints {
                read_only: true,
                destructive: false,
                idempotent: true,
                open_world: false,
            },
            Effect::ProcessState => Hints {
                read_only: false,
                destructive: false,
                idempotent: false,
                open_world: false,
            },
            Effect::RepositoryMutation => Hints {
                read_only: false,
                destructive: true,
                idempotent: false,
                open_world: false,
            },
            Effect::RemoteMutation => Hints {
                read_only: false,
                destructive: true,
                idempotent: false,
                open_world: true,
            },
        }
    }
}

/// What a caller may assume about a call before making it: the four facts MCP names tool
/// annotations, held once on the model so that no projection states its own.
///
/// Classified by [`ExecutionPolicy::hints`], never declared.
///
/// ```
/// use majordomus_cli::capability::{CapabilityKind, ExecutionPolicy, Hints};
/// let read: Hints = ExecutionPolicy::classify(CapabilityKind::Query).hints();
/// assert_eq!(
///     serde_json::to_value(read).unwrap(),
///     serde_json::json!({ "read_only": true, "destructive": false, "idempotent": true, "open_world": false })
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ExecutionHints")]
pub struct Hints {
    /// The call changes nothing, anywhere.
    pub read_only: bool,
    /// The call may overwrite or remove something that outlives this process.
    pub destructive: bool,
    /// A second identical call changes nothing the first did not.
    pub idempotent: bool,
    /// The call reaches beyond this machine. Only a handler that changes other machines
    /// does ([`Effect::RemoteMutation`]): observing the forge and talking to an advisor are
    /// commands a person runs, not capabilities.
    pub open_world: bool,
}

/// Where a capability stands, in the repository's own vocabulary for claims. A capability
/// that is `Planned` or `Unsupported` may be listed but is never executable through any
/// projection; the registry refuses to build otherwise.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Stability {
    /// Implemented, and no behavioural test names it yet.
    Implemented,
    /// Implemented and proved by a behavioural test.
    BehaviorallyVerified,
    /// Implemented, executable, and expected to change.
    Experimental,
    /// Specified and not implemented: listed, never executable.
    Planned,
    /// Considered and refused: listed with the reason, never executable.
    Unsupported,
}

impl Stability {
    /// May this capability be exposed as executable through any projection?
    pub fn executable(self) -> bool {
        matches!(
            self,
            Stability::Implemented | Stability::BehaviorallyVerified | Stability::Experimental
        )
    }
}

/// Where a capability came from. Never an absolute path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "source", rename_all = "lowercase")]
#[schemars(rename = "CapabilityProvenance")]
pub enum Provenance {
    /// Written in Rust, in the named module of this executable.
    /// Written in Rust, composed in `builtin.rs`.
    Builtin {
        /// The Rust module the descriptor was composed in.
        module: String,
    },
    /// Read from the repository's layer.
    Declarative {
        /// Repository-relative path.
        path: String,
        /// The directory the path sits in, repository-relative; `.` for the root.
        directory: String,
        /// The `sources.yaml` class that discovered the file.
        source_class: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        /// The manifest section the path falls under, when it falls under one.
        section: Option<String>,
        /// IANA media type of the object's content.
        media_type: String,
        /// For one member of a collection file, its key path in the file (`claims.3`).
        #[serde(skip_serializing_if = "Option::is_none")]
        member: Option<String>,
    },
}

/// Where this crate lives in the repository, so that a builtin descriptor's Rust module
/// path names a file a reader can open. A fact of the tree's layout; the site generator
/// refuses a path that does not exist.
pub const CRATE_DIR: &str = "apps/majordomus-cli";

impl Provenance {
    /// The repository-relative path of the source: a declarative object's file, or the
    /// Rust file a builtin descriptor was composed in, by the crate's layout
    /// (`majordomus_cli::capability::builtin::objects` is
    /// `apps/majordomus-cli/src/capability/builtin/objects.rs`).
    ///
    /// ```
    /// use majordomus_cli::capability::Provenance;
    /// let p = Provenance::Builtin { module: "majordomus_cli::capability::builtin::objects".into() };
    /// assert_eq!(p.source_path(), "apps/majordomus-cli/src/capability/builtin/objects.rs");
    /// ```
    pub fn source_path(&self) -> String {
        match self {
            Provenance::Builtin { module } => {
                let inner = module
                    .strip_prefix("majordomus_cli::")
                    .unwrap_or(module.as_str());
                format!("{CRATE_DIR}/src/{}.rs", inner.replace("::", "/"))
            }
            Provenance::Declarative { path, .. } => path.clone(),
        }
    }
}

impl fmt::Display for Provenance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Provenance::Builtin { module } => write!(f, "builtin {module}"),
            Provenance::Declarative {
                path,
                member: Some(m),
                ..
            } => write!(f, "{path}#{m}"),
            Provenance::Declarative {
                path, member: None, ..
            } => write!(f, "{path}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// An MCP resource: its URI and the short name a client lists.
pub struct McpResource {
    /// `majordomus://<kind>/<identity>`, or `majordomus://repository`.
    pub uri: String,
    /// The short name a client lists; the identity for a declarative object.
    pub name: String,
}

/// How, if at all, a capability appears to an MCP client.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct McpExposure {
    /// As a tool with this name (`[a-z0-9_]+`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// As a readable resource.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource: Option<McpResource>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "UPPERCASE")]
/// The HTTP methods a capability may be bound to.
pub enum HttpMethod {
    /// Read-only; the input is bound from the query string.
    Get,
    /// The input is bound from the JSON body. Every mutating capability uses it.
    Post,
}

impl HttpMethod {
    /// The method as it appears on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
        }
    }
    /// The method for a wire name; `None` for one this projection does not serve.
    ///
    /// ```
    /// use majordomus_cli::capability::HttpMethod;
    /// assert_eq!(HttpMethod::parse("GET"), Some(HttpMethod::Get));
    /// assert_eq!(HttpMethod::parse("DELETE"), None);
    /// ```
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "GET" => Some(HttpMethod::Get),
            "POST" => Some(HttpMethod::Post),
            _ => None,
        }
    }
}

/// How a capability appears over HTTP. `GET` binds every top-level input property as a
/// query parameter; `POST` binds the input as the JSON request body. Paths are absolute
/// and live under [`HttpExposure::PREFIX`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HttpExposure {
    /// The method.
    pub method: HttpMethod,
    /// The absolute path, under [`HttpExposure::PREFIX`].
    pub path: String,
}

impl HttpExposure {
    /// Every capability route starts here; the version is part of the contract.
    pub const PREFIX: &'static str = "/api/v1/";

    /// Is the path one this projection can serve? The reason when it is not.
    ///
    /// ```
    /// use majordomus_cli::capability::{HttpExposure, HttpMethod};
    /// let ok = HttpExposure { method: HttpMethod::Get, path: "/api/v1/objects".into() };
    /// assert!(ok.validate().is_ok());
    /// let bad = HttpExposure { method: HttpMethod::Get, path: "/objects".into() };
    /// assert!(bad.validate().unwrap_err().contains("/api/v1/"));
    /// ```
    pub fn validate(&self) -> Result<(), String> {
        let p = &self.path;
        if !p.starts_with(Self::PREFIX) {
            return Err(format!("path '{p}' is not under {}", Self::PREFIX));
        }
        if p.ends_with('/') || p.contains("//") || p.contains('?') || p.contains('#') {
            return Err(format!(
                "path '{p}' has a trailing slash, an empty segment, or a query or fragment"
            ));
        }
        if !p
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b))
        {
            return Err(format!(
                "path '{p}' carries a character outside [A-Za-z0-9/-_.]"
            ));
        }
        Ok(())
    }
}

/// How a capability appears on the command line: the words after `majordomus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CliExposure {
    /// The words after `majordomus`, e.g. `["capabilities", "list"]`.
    pub path: Vec<String>,
}

/// A capability as a skill a person invokes by a short name from an agent's prompt:
/// `/intent <sentence>` in Claude Code. The name and the one input field the typed text
/// fills are declared here, once; the file an agent product reads is generated from them
/// (the `editors` module) and carries no description of what the capability does beyond
/// the capability's own.
///
/// ```
/// use majordomus_cli::capability::SkillExposure;
/// let s = SkillExposure { alias: "intent".into(), argument: "statement".into(), follow: None };
/// assert!(s.validate().is_ok());
/// // a name an agent product already owns is refused, and so is one that is not a name
/// let taken = SkillExposure { alias: "review".into(), argument: "x".into(), follow: None };
/// assert!(taken.validate().unwrap_err().contains("reserved"));
/// let shouted = SkillExposure { alias: "Intent".into(), argument: "x".into(), follow: None };
/// assert!(shouted.validate().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SkillExposure {
    /// The name typed after the slash: lowercase letters, digits and hyphens, at most 64.
    pub alias: String,
    /// The input field the text typed after the name fills, verbatim.
    pub argument: String,
    /// What the agent does with the answer, when that is more than reporting it: a
    /// capability that answers a work order says here that the order is carried out. One
    /// sentence of the declaration's own, written into every projected skill; absent, the
    /// skill only reports the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<String>,
}

/// Names a skill may not take: commands and bundled skills of the agent products that read
/// the projection (Claude Code 2.1), and the words the repository's own workflow skills are
/// most likely to want. A capability that would be one of these is reached by its MCP tool.
pub const RESERVED_SKILL_NAMES: &[&str] = &[
    "add-dir",
    "agents",
    "bug",
    "clear",
    "compact",
    "config",
    "context",
    "cost",
    "doctor",
    "exit",
    "export",
    "help",
    "hooks",
    "ide",
    "init",
    "login",
    "logout",
    "mcp",
    "memory",
    "model",
    "peers",
    "permissions",
    "plan",
    "pr-comments",
    "release-notes",
    "resume",
    "review",
    "rewind",
    "security-review",
    "skills",
    "status",
    "terminal-setup",
    "todos",
    "usage",
    "vim",
];

impl SkillExposure {
    /// Is the alias a name an agent product will accept and does not already own, and is
    /// an argument named?
    ///
    /// ```
    /// use majordomus_cli::capability::{SkillExposure, RESERVED_SKILL_NAMES};
    /// let skill = |alias: &str, argument: &str| SkillExposure {
    ///     alias: alias.into(),
    ///     argument: argument.into(),
    ///     follow: None,
    /// };
    /// assert!(skill("propose-intent", "statement").validate().is_ok());
    /// assert!(skill("-intent", "statement").validate().is_err());
    /// assert!(skill("intent", "").validate().unwrap_err().contains("no input field"));
    /// // every reserved name is refused, by name
    /// for reserved in RESERVED_SKILL_NAMES {
    ///     assert!(skill(reserved, "x").validate().unwrap_err().contains("reserved"));
    /// }
    /// // what the agent does with the answer is a sentence, or nothing at all
    /// let blank = SkillExposure { follow: Some(" ".into()), ..skill("step", "x") };
    /// assert!(blank.validate().unwrap_err().contains("follow"));
    /// let said = SkillExposure { follow: Some("Carry it out.".into()), ..skill("step", "x") };
    /// assert!(said.validate().is_ok());
    /// ```
    pub fn validate(&self) -> Result<(), String> {
        let a = self.alias.as_str();
        if a.is_empty()
            || a.len() > 64
            || a.starts_with('-')
            || a.ends_with('-')
            || !a
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(format!(
                "alias '{a}' is not lowercase letters, digits and inner hyphens, at most 64"
            ));
        }
        if RESERVED_SKILL_NAMES.contains(&a) {
            return Err(format!(
                "alias '{a}' is reserved: an agent product already answers to it"
            ));
        }
        if self.argument.is_empty() {
            return Err("names no input field for the typed text".into());
        }
        if self.follow.as_deref().is_some_and(|f| f.trim().is_empty()) {
            return Err("declares a follow that says nothing; leave it out instead".into());
        }
        Ok(())
    }
}

/// The projections a capability declares. Absence is explicit: `None` means not exposed
/// there, and nothing infers an exposure a descriptor did not declare.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Exposure {
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The MCP projection, when declared.
    pub mcp: Option<McpExposure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The HTTP projection, when declared.
    pub http: Option<HttpExposure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The command-line projection, when declared.
    pub cli: Option<CliExposure>,
}

impl Exposure {
    /// Exposed nowhere?
    pub fn is_empty(&self) -> bool {
        self.mcp.is_none() && self.http.is_none() && self.cli.is_none()
    }
}

/// Where a capability means anything: the environment a caller must be in for it to
/// answer at all.
///
/// The published site and the running server are genuinely different places. Without this
/// on the model, every template grows its own idea of what works where — and the usual
/// shape that takes is a condition on the page's own address, which is a rule hidden
/// where nobody will find it and nothing can test it. This is the only thing a projection
/// may ask.
///
/// It is classified rather than declared: the facts that decide it — what kind of thing
/// this is and which transports it is projected through — are already on the descriptor,
/// and asking each declaration to restate them would be the same knowledge written twice.
/// [`Availability::classify`] is the one place the rule lives.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
// Three things in this executable answer to `Availability` — a capability's, a
// surface's, and whether a surface is answering right now. The schema component namespace
// is flat, so each says which it is.
#[schemars(rename = "CapabilityAvailability")]
pub enum Availability {
    /// True in every environment, a published page with no server included: the layer's
    /// own content, which a build renders and a process serves from the same index.
    Always,
    /// A process must be running to answer: everything with a handler, whether it is
    /// reached over HTTP, over MCP or from the command line.
    Runtime,
    /// A value captured when the site was generated, rendered afterwards as the capture
    /// it is. Nothing classifies to this yet; the static projection of the graph is what
    /// will declare it, and it is on the model so that a captured value can be labelled
    /// as captured instead of being shown as current.
    BuildTime,
    /// A process must be running and the caller must be one it has authenticated. Nothing
    /// in this repository authenticates a caller yet; a surface that does will say so
    /// here rather than in the template that renders its link.
    Authenticated,
}

impl Availability {
    /// Classify from what the descriptor already declares.
    ///
    /// The match is exhaustive on purpose and has no fallback arm: a new kind, or a
    /// transport that changes what an environment can offer, is a compile error here
    /// rather than a silent `Always` in a page that then links to nothing.
    ///
    /// ```
    /// use majordomus_cli::capability::{Availability, CapabilityKind, Exposure};
    /// let nowhere = Exposure::default();
    /// assert_eq!(Availability::classify(CapabilityKind::Resource, &nowhere), Availability::Always);
    /// assert_eq!(Availability::classify(CapabilityKind::Query, &nowhere), Availability::Runtime);
    /// ```
    pub fn classify(kind: CapabilityKind, _exposure: &Exposure) -> Availability {
        match kind {
            // the content is the layer's, and the index that holds it is read the same way
            // by a build and by a process
            CapabilityKind::Resource => Availability::Always,
            // a handler answers, and a handler needs a process to run in — the transport
            // decides who may call it, not whether anything can
            CapabilityKind::Query | CapabilityKind::Command => Availability::Runtime,
        }
    }
}

/// Who a capability is for, and whether anything offers it.
///
/// Internal is a statement, not an omission: a capability nothing projects is invisible
/// either way, and the difference between deliberate and forgotten is exactly what this
/// records.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "CapabilityVisibility")]
pub enum Visibility {
    /// Offered to anyone who can reach the process: an HTTP route or an MCP entry.
    Public,
    /// Offered to whoever runs the executable, and to nobody over a network.
    Developer,
    /// Projected nowhere. It exists, it is listed as existing, and no surface offers it.
    Internal,
}

impl Visibility {
    /// Classify from the transports the descriptor declares.
    ///
    /// ```
    /// use majordomus_cli::capability::{CliExposure, Exposure, Visibility};
    /// assert_eq!(Visibility::classify(&Exposure::default()), Visibility::Internal);
    /// let cli = Exposure { cli: Some(CliExposure { path: vec!["scope".into()] }), ..Default::default() };
    /// assert_eq!(Visibility::classify(&cli), Visibility::Developer);
    /// ```
    pub fn classify(exposure: &Exposure) -> Visibility {
        if exposure.mcp.is_some() || exposure.http.is_some() {
            Visibility::Public
        } else if exposure.cli.is_some() {
            Visibility::Developer
        } else {
            Visibility::Internal
        }
    }
}

/// The canonical descriptor. Everything a projection may say about a capability is here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Capability {
    /// The canonical identity.
    pub id: CapabilityId,
    /// The module that composes it: the id's namespace for a builtin, the kind for a
    /// declarative object.
    pub module: ModuleId,
    /// Query, command or resource.
    pub kind: CapabilityKind,
    /// The short name every projection shows.
    pub title: String,
    /// The one-paragraph description every projection shows.
    pub description: String,
    /// The canonical schema of the input; an empty object for a resource.
    pub input: CanonicalSchema,
    /// The canonical schema of the output; the object view for a resource.
    pub output: CanonicalSchema,
    /// Where it came from.
    pub provenance: Provenance,
    /// Where it is projected; absence is explicit.
    pub exposure: Exposure,
    /// Where it means anything: classified from the kind and the transports above, so
    /// that a projection reads a field instead of deciding for itself.
    pub availability: Availability,
    /// Who it is for: classified from the same transports.
    pub visibility: Visibility,
    /// Where it stands.
    pub stability: Stability,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    /// Free tags, from the declarative object's `tags` or the descriptor.
    pub tags: Vec<String>,
    /// Whether it is a benchmark target; the cases come from the input type.
    pub benchmark: BenchmarkPolicy,
    /// Whether the executor keeps its results.
    pub cache: CachePolicy,
    /// What running it as an execution means: classified from the kind, so that a client
    /// reads a fact rather than deciding for itself.
    pub execution: ExecutionPolicy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// The short name a person invokes it by from an agent's prompt, when it has one.
    pub skill: Option<SkillExposure>,
}

/// A capability is presented by its id: the command line's table, the site's registry pages
/// and the closure matrix all list it that way, and a title is neither unique nor stable
/// enough to be the thing a reader navigates by.
impl crate::order::Ordered for Capability {
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        crate::order::OrderKey::plain(self.id.as_str(), self.id.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_follows_with_a_sentence_or_not_at_all() {
        let skill = |follow: Option<&str>| SkillExposure {
            alias: "step".into(),
            argument: "x".into(),
            follow: follow.map(str::to_string),
        };
        assert!(skill(None).validate().is_ok());
        assert!(skill(Some("Carry it out.")).validate().is_ok());
        assert!(skill(Some("  "))
            .validate()
            .unwrap_err()
            .contains("a follow that says nothing"));
    }

    #[test]
    fn id_grammar() {
        assert!(CapabilityId::parse("repository.info").is_ok());
        assert!(CapabilityId::parse("rule.majordomus.scope-integrity@1").is_ok());
        assert!(CapabilityId::parse("document.docs/CLI.md").is_ok());
        for bad in [
            "",
            "repository",
            "Repository.info",
            "a.",
            "a b.c",
            "1a.b",
            "a.b\u{7}",
        ] {
            assert!(CapabilityId::parse(bad).is_err(), "{bad:?} accepted");
        }
        assert_eq!(
            CapabilityId::parse("objects.get").unwrap().namespace(),
            "objects"
        );
    }

    #[test]
    fn http_exposure_validation() {
        let ok = HttpExposure {
            method: HttpMethod::Get,
            path: "/api/v1/objects".into(),
        };
        assert!(ok.validate().is_ok());
        for bad in [
            "/objects",
            "/api/v1/objects/",
            "/api/v1//x",
            "/api/v1/x?y",
            "/api/v1/x y",
        ] {
            assert!(
                HttpExposure {
                    method: HttpMethod::Get,
                    path: bad.into()
                }
                .validate()
                .is_err(),
                "{bad}"
            );
        }
    }
    #[test]
    fn the_model_draws_the_four_environments_apart() {
        // the distinctions exist so a surface can say which environment it means; two of
        // them have no member yet, and the classifier says so rather than pretending
        let all = [
            Availability::Always,
            Availability::Runtime,
            Availability::BuildTime,
            Availability::Authenticated,
        ];
        let names: Vec<String> = all
            .iter()
            .map(|a| serde_json::to_string(a).unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "\"always\"",
                "\"runtime\"",
                "\"build_time\"",
                "\"authenticated\""
            ]
        );
        for a in all {
            assert_eq!(
                serde_json::from_str::<Availability>(&serde_json::to_string(&a).unwrap()).unwrap(),
                a
            );
        }
    }

    #[test]
    fn what_is_projected_nowhere_is_internal_and_says_so() {
        let nowhere = Exposure::default();
        assert!(nowhere.is_empty());
        assert_eq!(Visibility::classify(&nowhere), Visibility::Internal);
        let over_http = Exposure {
            http: Some(HttpExposure {
                method: HttpMethod::Get,
                path: "/api/v1/thing".into(),
            }),
            ..Default::default()
        };
        assert_eq!(Visibility::classify(&over_http), Visibility::Public);
        assert_eq!(
            Availability::classify(CapabilityKind::Query, &over_http),
            Availability::Runtime
        );
    }
}
