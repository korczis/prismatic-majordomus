//! What a capability's behaviour is, and what it is allowed to know.
//!
//! A handler is a typed function — `fn(&Context, Input) -> Result<Output, CapabilityError>`
//! — placed behind a JSON boundary by [`handler`]. The boundary is what lets one registry
//! hold capabilities with different input and output types; the typing is what keeps the
//! handler from doing its own deserialisation.
//!
//! # What a handler may know
//!
//! [`Context`] is the whole of it: the index of the repository, the registry it belongs to,
//! the board of peers attached to this process, the Why catalogue, the executor, the
//! resolved web topology, and — only when the call arrived through an MCP session — which
//! peer made it. A handler never learns whether MCP, HTTP or the command line called it,
//! and that is deliberate: an answer that depended on the transport would be a second
//! implementation hiding inside the first.
//!
//! Index, registry and topology are immutable for the life of a process and are shared by
//! `Arc`, so a request never rebuilds canonical state. The peer board is the one thing that
//! changes, and it lives in memory only.
//!
//! # The error model
//!
//! [`CapabilityError`] has four cases and names no status code and no JSON-RPC code. Each
//! transport maps them into its own vocabulary, so adding a transport cannot change what a
//! handler is able to say.
//!
//! ```
//! use majordomus_cli::capability::{CapabilityError, Context, handler::handler};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Deserialize)]
//! struct In { n: u32 }
//! #[derive(Serialize)]
//! struct Out { doubled: u32 }
//!
//! fn double(_: &Context, input: In) -> Result<Out, CapabilityError> {
//!     if input.n > 100 {
//!         return Err(CapabilityError::Refused("n is above the limit".into()));
//!     }
//!     Ok(Out { doubled: input.n * 2 })
//! }
//!
//! // the JSON boundary: the same handler, called the way every transport calls it
//! let boxed = handler::<In, Out, _>(double);
//! assert_eq!(
//!     CapabilityError::Refused("n is above the limit".into()).to_string(),
//!     "refused: n is above the limit"
//! );
//! // an input the type cannot read is the caller's fault, and says so
//! assert!(matches!(
//!     serde_json::from_value::<In>(serde_json::json!({ "n": "twelve" })),
//!     Err(_)
//! ));
//! let _ = boxed;
//! ```

use std::marker::PhantomData;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::index::Index;
use crate::peers::{PeerBoard, PeerId};
use crate::web::Topology;

use super::executor::CapabilityExecutor;

use super::model::Capability;
use super::registry::CapabilityRegistry;

/// Why a call did not produce an output. Transport adapters map these to their own
/// vocabularies; nothing here names a status code or a JSON-RPC code.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CapabilityError {
    #[error("invalid input: {0}")]
    /// The input did not deserialize into the handler's type, or a filter named something the repository does not have.
    InvalidInput(String),
    #[error("not found: {0}")]
    /// The thing asked for does not exist: an object, a capability.
    NotFound(String),
    #[error("refused: {0}")]
    /// The input is well-formed and the call is declined, with the reason (a blank query).
    Refused(String),
    #[error("internal: {0}")]
    /// The handler itself failed; never the caller's fault.
    Internal(String),
    #[error("forbidden: {0}")]
    /// The caller may not run this from where it is: a request from another host for a
    /// capability that changes something and does not authenticate its input (ADR 0126).
    Forbidden(String),
    #[error("conflict: {0}")]
    /// The request contradicts what the server already holds: an idempotency key sent again
    /// with a different input, the message naming what the key already started (I4000).
    Conflict(String),
}

impl CapabilityError {
    /// The category as one word, the same on every transport: the `error.code` of an HTTP
    /// answer and the `_meta.majordomus.error.code` of an MCP tool result that is an error.
    /// A caller branches on this and reads the message; it never has to parse the message
    /// to learn which of the five happened.
    ///
    /// ```
    /// use majordomus_cli::capability::CapabilityError;
    /// assert_eq!(CapabilityError::InvalidInput("x".into()).code(), "invalid_input");
    /// assert_eq!(CapabilityError::NotFound("x".into()).code(), "not_found");
    /// assert_eq!(CapabilityError::Refused("x".into()).code(), "refused");
    /// assert_eq!(CapabilityError::Internal("x".into()).code(), "internal");
    /// assert_eq!(CapabilityError::Forbidden("x".into()).code(), "forbidden");
    /// assert_eq!(CapabilityError::Conflict("x".into()).code(), "conflict");
    /// ```
    pub fn code(&self) -> &'static str {
        match self {
            CapabilityError::InvalidInput(_) => "invalid_input",
            CapabilityError::NotFound(_) => "not_found",
            CapabilityError::Refused(_) => "refused",
            CapabilityError::Internal(_) => "internal",
            CapabilityError::Forbidden(_) => "forbidden",
            CapabilityError::Conflict(_) => "conflict",
        }
    }

    /// The refusal a caller on another host meets when it asks for a capability that
    /// changes something and does not authenticate its input. One sentence on every
    /// transport, so the HTTP route and the MCP tool refuse alike.
    ///
    /// ```
    /// use majordomus_cli::capability::CapabilityError;
    /// let e = CapabilityError::remote("plan.transition");
    /// assert_eq!(e.code(), "forbidden");
    /// assert!(e.to_string().contains("plan.transition"));
    /// ```
    pub fn remote(id: &str) -> Self {
        CapabilityError::Forbidden(format!(
            "'{id}' changes something, and this request came from another host: a caller \
             beyond loopback reads and changes nothing, because this server cannot tell who \
             it is (ADR 0126). Run it on this machine, or reach this server through a tunnel \
             that ends on loopback"
        ))
    }

    /// The refusal a caller an edge delivered meets for a capability its principal is not
    /// granted (I5177): a grant names what changes something, and nothing else does.
    ///
    /// ```
    /// use majordomus_cli::capability::CapabilityError;
    /// let e = CapabilityError::not_granted("plan.transition", "owner");
    /// assert_eq!(e.code(), "forbidden");
    /// assert!(e.to_string().contains("not granted to 'owner'"));
    /// ```
    pub fn not_granted(id: &str, principal: &str) -> Self {
        CapabilityError::Forbidden(format!(
            "'{id}' is not granted to '{principal}': a request an edge delivered reads what a \
             caller on another host may read, and runs nothing else its grant does not name \
             (ADR 0256, I5177)"
        ))
    }

    /// The refusal a caller on another host meets for a capability whose policy does not
    /// admit it: [`CapabilityError::remote`] for one that changes something, and the mesh's
    /// own sentence for a read only this machine may make (ADR 0220 decision 4). Every
    /// transport and every in-process reader answers with this one (ADR 0256).
    ///
    /// ```
    /// use majordomus_cli::capability::{CapabilityError, CapabilityKind, ExecutionPolicy};
    /// let local = ExecutionPolicy::classify(CapabilityKind::Query).reads_only_locally();
    /// let e = CapabilityError::beyond_loopback("mesh.status", local);
    /// assert_eq!(e.code(), "forbidden");
    /// assert!(e.to_string().contains("only to a caller on this machine"));
    /// let write = ExecutionPolicy::classify(CapabilityKind::Command);
    /// assert!(CapabilityError::beyond_loopback("x.y", write).to_string().contains("changes something"));
    /// ```
    pub fn beyond_loopback(id: &str, policy: super::ExecutionPolicy) -> Self {
        if !policy.local_only {
            return Self::remote(id);
        }
        CapabilityError::Forbidden(format!(
            "'{id}' reads this machine's working state (the mesh, its sessions or this \
             process's executions), which this server answers only to a caller on this \
             machine (ADR 0220, ADR 0256): read it through your own trusted node"
        ))
    }
}

/// What a handler may read: the index of the repository, the registry it belongs to, the
/// board of peers attached to this process, and, when the call came through an MCP
/// session, which peer made it. Index and registry are immutable for the life of a
/// process; the board is the one thing that changes, and it lives in memory only.
#[derive(Clone)]
pub struct Context {
    /// The index of the repository's objects.
    pub index: Arc<Index>,
    /// The registry the handler belongs to, for introspection capabilities.
    pub registry: Arc<CapabilityRegistry>,
    /// The peers attached to this process.
    pub peers: Arc<PeerBoard>,
    /// The execution episodes this process holds: one per client that asked for one, keyed
    /// by the client's own durable identity and driven by the connection (ADR 0103).
    ///
    /// Beside the peer board and not inside it, because a peer and an episode are not the
    /// same thing: a connection holds zero or one episode, and an episode outlives the
    /// connection that opened it so that a client which reconnects comes back to its own.
    pub episodes: Arc<crate::episodes::EpisodeBoard>,
    /// The Why catalogue, derived from the index once when this context is composed and
    /// shared by every projection that reads it. A request never rebuilds it.
    pub why: Arc<crate::why::Catalogue>,
    /// The product model: the features of the layer with every fact a surface may say
    /// about them derived from the registry, the index, the catalogue and the topology.
    /// Built once, after the three it reads, and shared the same way.
    pub product: Arc<crate::product::ProductModel>,
    /// The one execution path: counters, cache, handler dispatch. Shared by every
    /// transport and every session of this process.
    pub executor: Arc<CapabilityExecutor>,
    /// The peer this call came from, when it came through an MCP session; `None` for the
    /// command line and for a plain HTTP request.
    pub caller: Option<PeerId>,
    /// The executions this process is running, and the engine that starts them.
    ///
    /// One per process, so that an execution started from a browser is the same execution
    /// an MCP client asks about and the command line lists. A handler reads it only when
    /// it is itself the execution plane's own capability; every other handler reports
    /// through [`Context::progress`] and never learns whether anything was listening.
    pub executions: Arc<crate::execution::ExecutionEngine>,
    /// What this call reports its steps and progress to, and how it learns it should stop.
    ///
    /// Silent unless the call came through the execution engine, which is why a handler
    /// may report unconditionally and a benchmark sample costs nothing.
    pub progress: crate::execution::Progress,
    /// The repository's web surfaces, resolved once for this process.
    ///
    /// Resolved here and never again: a projection that serves a subset of it narrows this
    /// value rather than discovering its own, so what the HTTP router serves, what the home
    /// page lists and what `web.surfaces` answers are three readings of one resolution.
    pub web: Arc<Topology>,
    /// The mesh runtime: the discovered nodes of this process, and the machinery that
    /// observes them. Inactive (an empty registry with a reason) until a shared server
    /// activates it from the repository's mesh declaration; the capabilities of the
    /// `mesh` module are its projections.
    pub mesh: Arc<crate::mesh::MeshRuntime>,
    /// Which reading of the repository this is: a number no other [`Context::new`] of this
    /// process was given, shared by every view of it ([`Context::for_caller`],
    /// [`Context::reporting`], [`Context::with_web`]). A reload is a new reading. It is what
    /// a [`crate::capability::CachePolicy::Generation`] entry is kept under, because the
    /// registry fingerprint covers what is declared and not the git state an index was read
    /// at.
    pub reading: u64,
    /// Who asked this call (ADR 0256, I5177): this machine, a caller on another host, or a
    /// principal an edge authenticated and this origin verified. Set by the one place each
    /// transport learns where a request came from ([`Context::for_authority`]) and carried into
    /// every capability the call reaches in this process, so that a page, an object resolve
    /// or a resource read that asks a capability in-process is refused what the route of
    /// that capability would refuse.
    pub authority: Caller,
}

/// Who asked a call: what [`Context::admits`] decides every capability by, whichever
/// transport brought it (REST, MCP `tools/call`, `resources/read`, `executions.start`, a page,
/// or another capability the call reached).
///
/// ```
/// use majordomus_cli::capability::{Caller, Grant};
/// assert!(!Caller::Local.is_remote());
/// assert!(Caller::Remote.is_remote());
/// let g = Caller::Granted(Grant::new("owner", ["plan.transition"]).into());
/// assert!(g.is_remote(), "a principal an edge delivered is never this machine");
/// assert_eq!(Caller::default(), Caller::Local);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Caller {
    /// This machine: loopback with no forwarding header, or a request built in-process.
    #[default]
    Local,
    /// Another host, authenticated by nothing but what each capability's input proves.
    Remote,
    /// A principal an edge authenticated, verified by this origin against the edge's key
    /// (ADR 0257): it reads what [`Caller::Remote`] reads, and runs beyond that exactly the
    /// capabilities its grant names. Never the authority of this machine.
    Granted(Arc<Grant>),
}

impl Caller {
    /// Whether the call came from beyond this machine; a granted principal did.
    ///
    /// ```
    /// use majordomus_cli::capability::{Caller, Grant};
    /// assert!(!Caller::Local.is_remote());
    /// assert!(Caller::Remote.is_remote());
    /// assert!(Caller::Granted(Grant::new("owner", ["a"]).into()).is_remote());
    /// ```
    pub fn is_remote(&self) -> bool {
        !matches!(self, Caller::Local)
    }

    /// What a cached answer made for this caller is kept apart under: nothing for this
    /// machine, one scope for every caller on another host, and one per principal and grant
    /// for a principal an edge delivered, so an answer one grant could read never reaches a
    /// caller with a narrower one.
    ///
    /// ```
    /// use majordomus_cli::capability::{Caller, Grant};
    /// assert_eq!(Caller::Local.cache_scope(), None);
    /// assert_eq!(Caller::Remote.cache_scope().as_deref(), Some("remote"));
    /// let wide = Caller::Granted(Grant::new("owner", ["a", "b"]).into());
    /// let narrow = Caller::Granted(Grant::new("owner", ["a"]).into());
    /// assert_ne!(wide.cache_scope(), narrow.cache_scope());
    /// assert_ne!(wide.cache_scope(), Caller::Remote.cache_scope());
    /// ```
    pub fn cache_scope(&self) -> Option<String> {
        match self {
            Caller::Local => None,
            Caller::Remote => Some("remote".to_string()),
            Caller::Granted(g) => Some(format!(
                "granted {} [{}]",
                g.principal,
                g.capabilities
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(",")
            )),
        }
    }
}

/// What one principal an edge delivered may run beyond reading (I5177): the capability ids
/// named for it in the origin's trust file.
///
/// ```
/// use majordomus_cli::capability::Grant;
/// let g = Grant::new("reader", ["repository.summary"]);
/// assert_eq!(g.principal, "reader");
/// assert!(g.names("repository.summary"));
/// assert!(!g.names("plan.transition"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    /// The principal the edge authenticated.
    pub principal: String,
    /// The capability ids granted to it.
    pub capabilities: std::collections::BTreeSet<String>,
}

impl Grant {
    /// The grant of `capabilities` to `principal`; a capability named twice is named once.
    ///
    /// ```
    /// use majordomus_cli::capability::Grant;
    /// let g = Grant::new("owner", ["a", "b", "a"]);
    /// assert_eq!(g.principal, "owner");
    /// assert_eq!(g.capabilities.len(), 2);
    /// ```
    pub fn new<I, S>(principal: &str, capabilities: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Grant {
            principal: principal.to_string(),
            capabilities: capabilities.into_iter().map(Into::into).collect(),
        }
    }

    /// Whether this grant names `id`, exactly: an id is a name, never a prefix or a pattern,
    /// so granting `plan` grants nothing of `plan.transition`.
    ///
    /// ```
    /// use majordomus_cli::capability::Grant;
    /// let g = Grant::new("owner", ["plan"]);
    /// assert!(g.names("plan"));
    /// assert!(!g.names("plan.transition"));
    /// ```
    pub fn names(&self, id: &str) -> bool {
        self.capabilities.contains(id)
    }
}

/// The number the next [`Context::new`] takes as its [`Context::reading`].
static READINGS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Context {
    /// The repository this context's index was built from, answered from the process's
    /// one discovery (I3014): a capability asks its context rather than opening the
    /// repository again from the index's root, so a served call reads no manifest (I3016).
    ///
    /// It is an error, not a panic, when the root no longer holds a layer: a served
    /// process outlives the checkout it was started in.
    ///
    /// ```
    /// use majordomus_cli::synthetic::SyntheticRepository;
    /// let repo = SyntheticRepository::small().unwrap();
    /// let ctx = repo.context().unwrap();
    /// let repository = ctx.repository().unwrap();
    /// assert_eq!(repository.root(), repo.root().canonicalize().unwrap());
    /// assert_eq!(repository.manifest().local.path, "local");
    /// std::fs::remove_file(repo.root().join(".ai/manifest.yaml")).unwrap();
    /// assert!(ctx.repository().is_err(), "the layer is gone from under the context");
    /// ```
    pub fn repository(&self) -> crate::error::Result<crate::repository::Repository> {
        crate::repository::Repository::open(std::path::Path::new(&self.index.repository.root))
    }

    /// A context over an index and a registry, with an empty board, a fresh executor and
    /// no caller.
    pub fn new(index: Arc<Index>, registry: Arc<CapabilityRegistry>) -> Self {
        let index_root = std::path::PathBuf::from(&index.repository.root);
        let web = Arc::new(resolve_web(&index));
        let why = Arc::new(crate::why::Catalogue::build(&index, &registry));
        let product = Arc::new(crate::product::ProductModel::build(
            &index, &registry, &why, &web,
        ));
        Context {
            index,
            registry,
            why,
            product,
            peers: Arc::new(PeerBoard::new()),
            // The board drives the repository the index was read from: the episode a client
            // opens here is an episode of *this* checkout, written by the same command a
            // provider hook runs. A checkout whose tool cannot be found says so in every
            // episode rather than recording nothing quietly.
            episodes: Arc::new(crate::episodes::EpisodeBoard::for_repository(
                index_root.clone(),
            )),
            executor: Arc::new(CapabilityExecutor::new()),
            executions: Arc::new(crate::execution::ExecutionEngine::default()),
            progress: crate::execution::Progress::silent(),
            caller: None,
            web,
            mesh: Arc::new(crate::mesh::MeshRuntime::new()),
            reading: READINGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            authority: Caller::Local,
        }
    }

    /// This context's reading of the repository, carrying on the in-memory life of an
    /// earlier one: what [`crate::live::Live`] hands out after the repository has moved.
    ///
    /// A reload is not a restart. The index, the registry and everything derived from them
    /// — the Why catalogue, the product model, the web topology — are pictures of the
    /// repository and are replaced wholesale, which is the point. The peer board, the
    /// executions this process is running, the episodes its clients opened and the capability
    /// executor are not pictures of
    /// anything: they are this process's own life, and a peer that announced its intent
    /// must not vanish from the board because somebody else committed. The executor is
    /// carried because its cache is keyed by the registry's fingerprint, so the entries of
    /// an older generation are already unreachable and the ones of an unchanged capability
    /// are still worth having.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::capability::Context;
    /// # fn example(before: Arc<Context>, after: Arc<Context>) {
    /// let renewed = after.continuing(&before);
    /// assert!(Arc::ptr_eq(&renewed.peers, &before.peers), "the board survives a reload");
    /// assert!(Arc::ptr_eq(&renewed.episodes, &before.episodes), "so do the episodes");
    /// assert!(Arc::ptr_eq(&renewed.index, &after.index), "the picture does not");
    /// # }
    /// ```
    pub fn continuing(&self, previous: &Context) -> Self {
        Context {
            peers: Arc::clone(&previous.peers),
            executions: Arc::clone(&previous.executions),
            executor: Arc::clone(&previous.executor),
            // The episode board is this process's life too: the episodes its clients opened
            // and the ones a lost connection detached. A reload that handed out a fresh board
            // would forget every one of them because the repository moved, and an index
            // refresh by `git status` is enough to move it.
            episodes: Arc::clone(&previous.episodes),
            // The mesh runtime is this process's, not this generation's: it holds the
            // sockets that are already announcing and the registry every observation has
            // converged into. A rebuild that handed the surfaces a fresh one would leave
            // the server announcing from a runtime nothing could read.
            mesh: Arc::clone(&previous.mesh),
            ..self.same()
        }
    }

    /// The same context, seen from one peer: what a session hands its handlers.
    pub fn for_caller(&self, caller: PeerId) -> Self {
        Context {
            caller: Some(caller),
            ..self.same()
        }
    }

    /// The same context, seen by one execution: what the engine hands the handler it runs.
    ///
    /// Everything else is shared, the engine included, so a capability that reads the
    /// executions of this process sees its own while it runs.
    pub fn reporting(&self, progress: crate::execution::Progress) -> Self {
        Context {
            progress,
            ..self.same()
        }
    }

    /// The same context with the web topology narrowed to what one projection serves.
    ///
    /// The narrowing is a filter over the value this context already holds, never a second
    /// discovery: a projection cannot serve a surface the process did not resolve.
    pub fn with_web(&self, web: Arc<Topology>) -> Self {
        Context { web, ..self.same() }
    }

    fn same(&self) -> Self {
        Context {
            index: Arc::clone(&self.index),
            registry: Arc::clone(&self.registry),
            why: Arc::clone(&self.why),
            product: Arc::clone(&self.product),
            peers: Arc::clone(&self.peers),
            episodes: Arc::clone(&self.episodes),
            executor: Arc::clone(&self.executor),
            executions: Arc::clone(&self.executions),
            progress: self.progress.clone(),
            caller: self.caller.clone(),
            web: Arc::clone(&self.web),
            mesh: Arc::clone(&self.mesh),
            reading: self.reading,
            authority: self.authority.clone(),
        }
    }

    /// The same context, asked by a caller on another host: what a transport hands the
    /// capabilities it runs for a request whose peer is not this machine (ADR 0256).
    ///
    /// Every capability reached through it, directly or by another capability, a page or a
    /// resource read, is refused when its declared policy refuses a caller beyond loopback
    /// ([`Context::admits`]): the check of the route is repeated wherever the call lands, so
    /// a path that forgot to ask it is closed anyway (defense in depth behind the gate of
    /// `crate::http::access`).
    #[cfg(test)]
    pub(crate) fn for_remote(&self) -> Self {
        self.for_authority(&Caller::Remote)
    }

    /// The same context, asked by `caller`: what a transport hands the capabilities it runs
    /// for a request, once it knows who sent it ([`crate::http::Request::caller`]). A local
    /// caller keeps this context's authority; any other replaces it.
    ///
    /// ```
    /// use majordomus_cli::capability::Caller;
    /// use majordomus_cli::synthetic::SyntheticRepository;
    ///
    /// let repo = SyntheticRepository::small().unwrap();
    /// let ctx = repo.context().unwrap();
    /// assert_eq!(ctx.authority(), &Caller::Local);
    /// assert_eq!(ctx.for_authority(&Caller::Remote).authority(), &Caller::Remote);
    /// ```
    pub fn for_authority(&self, caller: &Caller) -> Self {
        match caller {
            Caller::Local => self.same(),
            other => Context {
                authority: other.clone(),
                ..self.same()
            },
        }
    }

    /// Whether this call was asked by a caller on another host ([`Context::for_authority`]),
    /// a principal an edge delivered included.
    pub(crate) fn is_remote(&self) -> bool {
        self.authority.is_remote()
    }

    /// Who asked this call: this machine, another host, or a principal an edge delivered
    /// with its grant. A cached answer is kept apart per authority ([`Caller::cache_scope`]).
    pub fn authority(&self) -> &Caller {
        &self.authority
    }

    /// Whether this context may run `id`: the one decision every transport and every
    /// in-process call reaches (ADR 0256, I5177).
    ///
    /// - this machine runs anything;
    /// - a caller on another host runs what the capability's declared policy admits beyond
    ///   loopback ([`super::ExecutionPolicy::admits_remote`]): reads, and what authenticates
    ///   its own input;
    /// - a principal an edge delivered runs the same, and beyond it exactly what its grant
    ///   names: a capability that changes something, or reads only this machine's state, is
    ///   refused unless named, however the call reached it.
    ///
    /// An id the registry does not hold is left to the executor, which answers it as not
    /// found.
    ///
    /// ```
    /// use majordomus_cli::capability::{Caller, Grant};
    /// use majordomus_cli::synthetic::SyntheticRepository;
    ///
    /// let repo = SyntheticRepository::small().unwrap();
    /// let ctx = repo.context().unwrap();
    /// // a mutation: this machine runs it, another host does not, a grant must name it
    /// assert!(ctx.admits("plan.transition").is_ok());
    /// assert!(ctx.for_authority(&Caller::Remote).admits("plan.transition").is_err());
    /// let reader = Caller::Granted(Grant::new("reader", Vec::<String>::new()).into());
    /// let e = ctx.for_authority(&reader).admits("plan.transition").unwrap_err();
    /// assert!(e.to_string().contains("not granted to 'reader'"));
    /// let owner = Caller::Granted(Grant::new("owner", ["plan.transition"]).into());
    /// assert!(ctx.for_authority(&owner).admits("plan.transition").is_ok());
    /// // a read is admitted to every caller
    /// assert!(ctx.for_authority(&reader).admits("repository.info").is_ok());
    /// ```
    pub fn admits(&self, id: &str) -> Result<(), CapabilityError> {
        let grant = match &self.authority {
            Caller::Local => return Ok(()),
            Caller::Remote => None,
            Caller::Granted(grant) => Some(grant),
        };
        match self.registry.get(id) {
            Some(_) if grant.is_some_and(|g| g.names(id)) => Ok(()),
            Some(c) if !c.execution.admits_remote() => Err(match grant {
                Some(g) => CapabilityError::not_granted(id, &g.principal),
                None => CapabilityError::beyond_loopback(id, c.execution),
            }),
            _ => Ok(()),
        }
    }

    /// Execute a capability by id: the one way anything calls a handler.
    pub fn execute(&self, id: &str, input: Value) -> Result<Value, CapabilityError> {
        self.executor.execute(self, id, input)
    }

    /// The same, with the cache stepped over: what an execution runs.
    ///
    /// See [`CapabilityExecutor::execute_uncached`] for why watching something happen and
    /// being handed a remembered answer are not the same request.
    pub fn execute_observed(&self, id: &str, input: Value) -> Result<Value, CapabilityError> {
        self.executor.execute_uncached(self, id, input)
    }

    /// The latest reading of a capability, at once, with how old it is: what a page shows.
    ///
    /// Never an answer: see [`crate::capability::readings`] for what it is instead, and
    /// what it costs.
    ///
    /// ```
    /// use majordomus_cli::capability::readings::Freshness;
    /// use majordomus_cli::synthetic::SyntheticRepository;
    ///
    /// let repo = SyntheticRepository::small().unwrap();
    /// let ctx = repo.context().unwrap();
    /// let reading = ctx.read("plan.status", serde_json::json!({}));
    /// // a first reading is waited for, so it holds what `execute` answers, and says how it
    /// // stands: read just now, in the repository as it is
    /// assert_eq!(reading.value.ok(), ctx.execute("plan.status", serde_json::json!({})).ok());
    /// assert_eq!(reading.freshness, Freshness::Current);
    /// assert!(reading.age.is_some());
    /// ```
    pub fn read(&self, id: &str, input: Value) -> super::readings::Latest {
        super::readings::read(self, id, input, super::readings::Patience::of_process())
    }
}

/// The topology of the repository the index was read from.
///
/// Discovery reads the site's configuration, the generated web root and the executable's
/// own constants; a malformed producer declaration is reported and leaves the process with
/// the surfaces it answers itself, which is what lets a broken report be diagnosed over
/// the very surfaces that would otherwise be unreachable.
fn resolve_web(index: &Index) -> Topology {
    let root = std::path::Path::new(&index.repository.root);
    match crate::web::discover::discover(root, crate::web::discover::Runtime::full()) {
        Ok(topology) => topology,
        Err(e) => {
            tracing::warn!(
                "a web surface could not be resolved: {e}; this process serves its own routes only"
            );
            Topology::new(crate::web::discover::native(
                crate::web::discover::Runtime::full(),
            ))
        }
    }
}

/// The JSON boundary of a handler.
pub trait Handler: Send + Sync {
    /// Run the handler on a JSON input and answer with a JSON output.
    fn call(&self, ctx: &Context, input: Value) -> Result<Value, CapabilityError>;
}

struct Typed<I, O, F> {
    f: F,
    _io: PhantomData<fn(I) -> O>,
}

impl<I, O, F> Handler for Typed<I, O, F>
where
    I: DeserializeOwned,
    O: Serialize,
    F: Fn(&Context, I) -> Result<O, CapabilityError> + Send + Sync,
{
    fn call(&self, ctx: &Context, input: Value) -> Result<Value, CapabilityError> {
        let input: I = serde_json::from_value(input)
            .map_err(|e| CapabilityError::InvalidInput(e.to_string()))?;
        let output = (self.f)(ctx, input)?;
        serde_json::to_value(output).map_err(|e| CapabilityError::Internal(e.to_string()))
    }
}

/// Wrap a typed function as a handler.
pub fn handler<I, O, F>(f: F) -> Arc<dyn Handler>
where
    I: DeserializeOwned + 'static,
    O: Serialize + 'static,
    F: Fn(&Context, I) -> Result<O, CapabilityError> + Send + Sync + 'static,
{
    Arc::new(Typed {
        f,
        _io: PhantomData,
    })
}

/// A descriptor with its behaviour and its benchmark cases: what the builtin source
/// contributes.
pub struct Executable {
    /// The descriptor.
    pub capability: Capability,
    /// The behaviour, behind the JSON boundary.
    pub handler: Arc<dyn Handler>,
    /// The representative inputs, from the input type's `BenchmarkCases`.
    pub cases: super::benchmark::CaseProvider,
}

impl Executable {
    /// Declare that this handler looks at its cancellation flag and stops.
    ///
    /// The one thing about a capability that its kind cannot decide, because it is a fact
    /// about the handler's own code rather than about what the call means. Everything a
    /// client does with it — whether the Cockpit offers a Cancel button, what
    /// `executions.cancel` reports — is read from here, so a handler that ignores its flag
    /// never produces a control that lies.
    ///
    /// ```
    /// use majordomus_cli::capability;
    /// use majordomus_cli::capability::{BenchmarkCases, CaseContext, Context, CapabilityError, Exposure, NamedCase, Stability};
    /// #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
    /// struct In {}
    /// impl BenchmarkCases for In {
    ///     fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> { vec![NamedCase::new("default", In {})] }
    /// }
    /// #[derive(serde::Serialize, schemars::JsonSchema)]
    /// struct Out { ok: bool }
    /// fn walk(ctx: &Context, _: In) -> Result<Out, CapabilityError> {
    ///     if ctx.progress.cancelled() { return Err(ctx.progress.cancellation()); }
    ///     Ok(Out { ok: true })
    /// }
    /// let e = capability! {
    ///     id: "demo.walk", title: "Walk", description: "Walks.", input: In, output: Out,
    ///     stability: Stability::Experimental, exposure: Exposure::default(), tags: [],
    ///     handler: walk,
    /// }.cancellable();
    /// assert!(e.capability.execution.cancellable);
    /// ```
    pub fn cancellable(mut self) -> Self {
        self.capability.execution = self.capability.execution.stoppable();
        self
    }

    /// Declare that this handler writes the repository's own tracked files.
    ///
    /// The second thing a kind cannot decide, and for the same reason: two commands are the
    /// same kind whether one announces a peer into this process's memory and the other
    /// stamps a field into a record a commit will carry. The difference is the whole of what
    /// a caller needs before saying yes, and every projection reads it from here — the
    /// Cockpit's confirmation, and the exposure ceiling that decides which surfaces may
    /// reach it at all.
    ///
    /// Declaring it is the handler author's obligation, not an optimisation. A handler that
    /// writes a tracked file without saying so is projected as though it did not, onto
    /// surfaces whose ceiling exists to exclude exactly that.
    ///
    /// ```
    /// use majordomus_cli::capability;
    /// use majordomus_cli::capability::{BenchmarkCases, CapabilityKind, CaseContext, Context, CapabilityError, Effect, Exposure, NamedCase, Stability};
    /// #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
    /// struct In {}
    /// impl BenchmarkCases for In {
    ///     fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> { vec![NamedCase::new("default", In {})] }
    /// }
    /// #[derive(serde::Serialize, schemars::JsonSchema)]
    /// struct Out { ok: bool }
    /// fn write(_: &Context, _: In) -> Result<Out, CapabilityError> { Ok(Out { ok: true }) }
    /// let e = capability! {
    ///     id: "demo.write", kind: CapabilityKind::Command, title: "Write", description: "Writes.",
    ///     input: In, output: Out, stability: Stability::Experimental,
    ///     exposure: Exposure::default(), tags: [], handler: write,
    /// }.writes_repository();
    /// assert_eq!(e.capability.execution.effect, Effect::RepositoryMutation);
    /// ```
    pub fn writes_repository(mut self) -> Self {
        self.capability.execution = self.capability.execution.writes_repository();
        self
    }

    /// Declare the short name a person invokes this by from an agent's prompt, and the
    /// input field the text typed after it fills. See [`crate::capability::SkillExposure`];
    /// the registry refuses a name that is malformed, reserved or taken, and an argument
    /// the input does not have.
    ///
    /// ```
    /// use majordomus_cli::capability;
    /// use majordomus_cli::capability::{BenchmarkCases, CapabilityKind, CaseContext, Context, CapabilityError, Exposure, NamedCase, Stability};
    /// #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
    /// struct In { text: String }
    /// impl BenchmarkCases for In {
    ///     fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> { vec![] }
    /// }
    /// #[derive(serde::Serialize, schemars::JsonSchema)]
    /// struct Out {}
    /// fn say(_: &Context, _: In) -> Result<Out, CapabilityError> { Ok(Out {}) }
    /// let e = capability! {
    ///     id: "demo.say", kind: CapabilityKind::Command, title: "Say", description: "Says.",
    ///     input: In, output: Out, stability: Stability::Experimental,
    ///     exposure: Exposure::default(), tags: [], handler: say,
    /// }.skill("say", "text");
    /// let skill = e.capability.skill.unwrap();
    /// assert_eq!((skill.alias.as_str(), skill.argument.as_str()), ("say", "text"));
    /// ```
    pub fn skill(mut self, alias: &str, argument: &str) -> Self {
        self.capability.skill = Some(crate::capability::SkillExposure {
            alias: alias.into(),
            argument: argument.into(),
            follow: None,
        });
        self
    }

    /// Declare what the agent does with the answer of the skill declared by
    /// [`Self::skill`], when that is more than reporting it. One sentence, written into every
    /// projected skill; it does nothing on a capability that declares no skill.
    ///
    /// ```
    /// use majordomus_cli::capability;
    /// use majordomus_cli::capability::{BenchmarkCases, CapabilityKind, CaseContext, Context, CapabilityError, Exposure, NamedCase, Stability};
    /// #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
    /// struct In { text: String }
    /// impl BenchmarkCases for In {
    ///     fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> { vec![] }
    /// }
    /// #[derive(serde::Serialize, schemars::JsonSchema)]
    /// struct Out {}
    /// fn order(_: &Context, _: In) -> Result<Out, CapabilityError> { Ok(Out {}) }
    /// let declared = || capability! {
    ///     id: "demo.order", kind: CapabilityKind::Query, title: "Order", description: "Orders.",
    ///     input: In, output: Out, stability: Stability::Experimental,
    ///     exposure: Exposure::default(), tags: [], handler: order,
    /// };
    /// let e = declared().skill("order", "text").follow("Carry the order out.");
    /// assert_eq!(e.capability.skill.unwrap().follow.as_deref(), Some("Carry the order out."));
    /// // without a skill there is nothing to follow
    /// assert!(declared().follow("Carry it out.").capability.skill.is_none());
    /// ```
    pub fn follow(mut self, instruction: &str) -> Self {
        if let Some(skill) = self.capability.skill.as_mut() {
            skill.follow = Some(instruction.into());
        }
        self
    }

    /// Declare that the input is a signed message the handler verifies before it changes
    /// anything, so a caller on another host is admitted by its key rather than refused by
    /// its address. See [`crate::capability::ExecutionPolicy::authenticates_its_input`].
    ///
    /// ```
    /// use majordomus_cli::capability;
    /// use majordomus_cli::capability::{BenchmarkCases, CapabilityKind, CaseContext, Context, CapabilityError, Effect, Exposure, NamedCase, Stability};
    /// #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
    /// struct Signed {}
    /// impl BenchmarkCases for Signed {
    ///     fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> { vec![NamedCase::new("default", Signed {})] }
    /// }
    /// #[derive(serde::Serialize, schemars::JsonSchema)]
    /// struct Out { ok: bool }
    /// fn hello(_: &Context, _: Signed) -> Result<Out, CapabilityError> { Ok(Out { ok: true }) }
    /// let e = capability! {
    ///     id: "demo.hello", kind: CapabilityKind::Command, title: "Hello", description: "Verifies a signed hello.",
    ///     input: Signed, output: Out, stability: Stability::Experimental,
    ///     exposure: Exposure::default(), tags: [], handler: hello,
    /// }.authenticates_its_input();
    /// assert!(e.capability.execution.signed_input && e.capability.execution.admits_remote());
    /// assert_eq!(e.capability.execution.effect, Effect::ProcessState);
    /// ```
    pub fn authenticates_its_input(mut self) -> Self {
        self.capability.execution = self.capability.execution.authenticates_its_input();
        self
    }

    /// The declaration, answering only a caller on this machine: a read that shows the
    /// mesh's working state (ADR 0220 decision 4). See
    /// [`crate::capability::ExecutionPolicy::reads_only_locally`].
    ///
    /// ```
    /// use majordomus_cli::capability;
    /// use majordomus_cli::capability::{CapabilityKind, Context, CapabilityError, Effect, Exposure, Stability};
    /// use majordomus_cli::capability::builtin::Empty;
    /// #[derive(serde::Serialize, schemars::JsonSchema)]
    /// struct Board { peers: usize }
    /// fn board(_: &Context, _: Empty) -> Result<Board, CapabilityError> { Ok(Board { peers: 0 }) }
    /// let e = capability! {
    ///     id: "demo.board", kind: CapabilityKind::Query, title: "Board", description: "Who works here.",
    ///     input: Empty, output: Board, stability: Stability::Experimental,
    ///     exposure: Exposure::default(), tags: [], handler: board,
    /// }.reads_only_locally();
    /// let policy = e.capability.execution;
    /// assert!(policy.local_only && !policy.admits_remote(), "a caller beyond loopback is refused");
    /// assert_eq!(policy.effect, Effect::Read, "it is still a read");
    /// ```
    pub fn reads_only_locally(mut self) -> Self {
        self.capability.execution = self.capability.execution.reads_only_locally();
        self
    }
}

/// The one canonical declaration of an executable capability. From it every projection is
/// derived: the MCP tool and its schemas, the HTTP route and its OpenAPI operation, the
/// Swagger UI entry, the command line's introspection, the benchmark targets for every
/// transport it is exposed on, the cache policy the executor applies, and the generated
/// reference. Nothing is declared a second time anywhere.
///
/// Fields, in this order: `id`, an optional `kind` (a query by default;
/// `CapabilityKind::Command` for one that changes this process's memory), `title`,
/// `description`, `input`, `output`, `stability`, `exposure`, `tags`, an optional `cache`
/// (`CachePolicy::Disabled` by default), an optional `benchmark`
/// (`BenchmarkPolicy::Required` by default), and `handler`. `$input` and `$output` derive
/// `schemars::JsonSchema` (and serde), and `$input` implements
/// [`super::benchmark::BenchmarkCases`]: their schemas become the canonical schemas,
/// their doc comments the descriptions a client reads, and the input's cases the
/// benchmark inputs of every transport. The provenance is the Rust module the macro is
/// expanded in; the capability's module is stamped by [`crate::module!`]. Nothing here
/// registers anything: the result is composed explicitly into a module.
///
/// ```
/// use majordomus_cli::capability;
/// use majordomus_cli::capability::{BenchmarkCases, CachePolicy, CaseContext, Context, CapabilityError, Exposure, NamedCase, Stability};
/// #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
/// struct In {}
/// impl BenchmarkCases for In {
///     fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> { vec![NamedCase::new("default", In {})] }
/// }
/// #[derive(serde::Serialize, schemars::JsonSchema)]
/// struct Out { ok: bool }
/// fn ping(_: &Context, _: In) -> Result<Out, CapabilityError> { Ok(Out { ok: true }) }
/// let e = capability! {
///     id: "demo.ping", title: "Ping", description: "Answers.", input: In, output: Out,
///     stability: Stability::Experimental, exposure: Exposure::default(), tags: ["demo"],
///     cache: CachePolicy::Process { max_entries: 8, ttl_seconds: None },
///     handler: ping,
/// };
/// assert_eq!(e.capability.id.as_str(), "demo.ping");
/// assert!(e.capability.cache.is_enabled());
/// ```
#[macro_export]
macro_rules! capability {
    // ---- the full form: every field present
    (
        id: $id:expr,
        kind: $kind:expr,
        title: $title:expr,
        description: $description:expr,
        input: $input:ty,
        output: $output:ty,
        stability: $stability:expr,
        exposure: $exposure:expr,
        tags: [$($tag:expr),* $(,)?],
        cache: $cache:expr,
        benchmark: $benchmark:expr,
        handler: $handler:expr $(,)?
    ) => {{
        // classified here, from the kind and the exposure this declaration already
        // carries, so that no declaration restates what it has just said and no
        // projection decides it later
        let kind = $kind;
        let exposure = $exposure;
        $crate::capability::Executable {
            capability: $crate::capability::Capability {
                id: $crate::capability::CapabilityId::unchecked($id),
                module: $crate::capability::ModuleId::unchecked(""),
                kind,
                title: String::from($title),
                description: String::from($description),
                input: $crate::capability::CanonicalSchema::of::<$input>(),
                output: $crate::capability::CanonicalSchema::of::<$output>(),
                provenance: $crate::capability::Provenance::Builtin { module: String::from(module_path!()) },
                availability: $crate::capability::Availability::classify(kind, &exposure),
                visibility: $crate::capability::Visibility::classify(&exposure),
                exposure,
                stability: $stability,
                tags: vec![$(String::from($tag)),*],
                benchmark: $benchmark,
                cache: $cache,
                execution: $crate::capability::ExecutionPolicy::classify(kind),
                skill: None,
            },
            handler: $crate::capability::handler::handler::<$input, $output, _>($handler),
            cases: <$input as $crate::capability::BenchmarkCases>::benchmark_cases_json,
        }
    }};
    // ---- defaults: kind Query, cache Disabled, benchmark Required, in every combination
    ( id: $id:expr, title: $title:expr, description: $d:expr, input: $i:ty, output: $o:ty, stability: $s:expr, exposure: $e:expr, tags: [$($t:expr),* $(,)?], handler: $h:expr $(,)? ) => {
        $crate::capability! { id: $id, kind: $crate::capability::CapabilityKind::Query, title: $title, description: $d, input: $i, output: $o, stability: $s, exposure: $e, tags: [$($t),*], cache: $crate::capability::CachePolicy::Disabled, benchmark: $crate::capability::BenchmarkPolicy::Required, handler: $h }
    };
    ( id: $id:expr, kind: $k:expr, title: $title:expr, description: $d:expr, input: $i:ty, output: $o:ty, stability: $s:expr, exposure: $e:expr, tags: [$($t:expr),* $(,)?], handler: $h:expr $(,)? ) => {
        $crate::capability! { id: $id, kind: $k, title: $title, description: $d, input: $i, output: $o, stability: $s, exposure: $e, tags: [$($t),*], cache: $crate::capability::CachePolicy::Disabled, benchmark: $crate::capability::BenchmarkPolicy::Required, handler: $h }
    };
    ( id: $id:expr, title: $title:expr, description: $d:expr, input: $i:ty, output: $o:ty, stability: $s:expr, exposure: $e:expr, tags: [$($t:expr),* $(,)?], cache: $c:expr, handler: $h:expr $(,)? ) => {
        $crate::capability! { id: $id, kind: $crate::capability::CapabilityKind::Query, title: $title, description: $d, input: $i, output: $o, stability: $s, exposure: $e, tags: [$($t),*], cache: $c, benchmark: $crate::capability::BenchmarkPolicy::Required, handler: $h }
    };
    ( id: $id:expr, kind: $k:expr, title: $title:expr, description: $d:expr, input: $i:ty, output: $o:ty, stability: $s:expr, exposure: $e:expr, tags: [$($t:expr),* $(,)?], cache: $c:expr, handler: $h:expr $(,)? ) => {
        $crate::capability! { id: $id, kind: $k, title: $title, description: $d, input: $i, output: $o, stability: $s, exposure: $e, tags: [$($t),*], cache: $c, benchmark: $crate::capability::BenchmarkPolicy::Required, handler: $h }
    };
    ( id: $id:expr, title: $title:expr, description: $d:expr, input: $i:ty, output: $o:ty, stability: $s:expr, exposure: $e:expr, tags: [$($t:expr),* $(,)?], benchmark: $b:expr, handler: $h:expr $(,)? ) => {
        $crate::capability! { id: $id, kind: $crate::capability::CapabilityKind::Query, title: $title, description: $d, input: $i, output: $o, stability: $s, exposure: $e, tags: [$($t),*], cache: $crate::capability::CachePolicy::Disabled, benchmark: $b, handler: $h }
    };
    ( id: $id:expr, kind: $k:expr, title: $title:expr, description: $d:expr, input: $i:ty, output: $o:ty, stability: $s:expr, exposure: $e:expr, tags: [$($t:expr),* $(,)?], benchmark: $b:expr, handler: $h:expr $(,)? ) => {
        $crate::capability! { id: $id, kind: $k, title: $title, description: $d, input: $i, output: $o, stability: $s, exposure: $e, tags: [$($t),*], cache: $crate::capability::CachePolicy::Disabled, benchmark: $b, handler: $h }
    };
    ( id: $id:expr, title: $title:expr, description: $d:expr, input: $i:ty, output: $o:ty, stability: $s:expr, exposure: $e:expr, tags: [$($t:expr),* $(,)?], cache: $c:expr, benchmark: $b:expr, handler: $h:expr $(,)? ) => {
        $crate::capability! { id: $id, kind: $crate::capability::CapabilityKind::Query, title: $title, description: $d, input: $i, output: $o, stability: $s, exposure: $e, tags: [$($t),*], cache: $c, benchmark: $b, handler: $h }
    };
}
