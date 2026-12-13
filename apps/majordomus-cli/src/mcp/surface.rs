//! The surface: the registry as resources and tools, independent of any protocol
//! encoding. Every resource is a capability with an MCP resource exposure; every tool is
//! a capability with an MCP tool exposure; every call goes through the registry to the
//! one handler the capability has. Nothing is declared here.

use std::sync::Arc;

use serde::Serialize;
use serde_json::value::RawValue;
use serde_json::{json, Value};

use crate::capability::{builtin, CapabilityError, CapabilityKind, CapabilityRegistry, Context};
use crate::index::Index;
use crate::live::{IntoLive, Live, Memo};

use super::protocol::{resource_json, tool_json};
use crate::peers::PeerId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
/// One resource as a client lists it.
pub struct Resource {
    /// The URI a client reads.
    pub uri: String,
    /// The short name: the identity, or `repository`.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The title, when there is one.
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The description, when there is one.
    pub description: Option<String>,
    /// IANA media type of what a read returns.
    pub media_type: String,
    /// Canonical id, kind and provenance, carried as metadata beside the resource.
    pub meta: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// What a read returns.
pub struct ResourceContent {
    /// The URI read.
    pub uri: String,
    /// IANA media type of `text`.
    pub media_type: String,
    /// The content.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
/// One tool as a client lists it.
pub struct Tool {
    /// The tool name a client calls.
    pub name: String,
    /// The title.
    pub title: String,
    /// The description.
    pub description: String,
    /// The canonical id the tool projects.
    pub id: String,
    /// The canonical input schema.
    pub input_schema: Value,
    /// The canonical output schema.
    pub output_schema: Value,
    /// What the call changes: nothing, this process's memory, or the repository.
    pub effect: crate::capability::Effect,
    /// What a caller may assume before calling, classified from the effect. The tool's
    /// annotations are this value and nothing else.
    pub hints: crate::capability::Hints,
}

impl Tool {
    /// The tool a capability projects, when it projects one.
    ///
    /// The one place a capability becomes a tool: its name is the declared exposure, and
    /// everything else — the schemas, the effect, what a caller may assume — is read from
    /// the capability, so a tool cannot say anything its capability does not.
    ///
    /// ```
    /// use majordomus_cli::capability::{builtin, CapabilityRegistry, Effect};
    /// use majordomus_cli::mcp::surface::Tool;
    /// let registry = CapabilityRegistry::builder().with_builtin(builtin::all()).build().unwrap();
    /// let c = registry.by_mcp_tool("majordomus_plan_transition").unwrap();
    /// let tool = Tool::of(c).unwrap();
    /// assert_eq!(tool.id, "plan.transition");
    /// assert_eq!(tool.effect, Effect::RepositoryMutation);
    /// assert!(tool.hints.destructive, "a tool that writes the repository is announced as one");
    /// ```
    pub fn of(c: &crate::capability::Capability) -> Option<Tool> {
        let name = c.exposure.mcp.as_ref()?.tool.clone()?;
        Some(Tool {
            name,
            title: c.title.clone(),
            description: c.description.clone(),
            id: c.id.to_string(),
            input_schema: c.input.for_mcp(),
            output_schema: c.output.for_mcp(),
            effect: c.execution.effect,
            hints: c.execution.hints(),
        })
    }
}

/// What a tool call produced: a value, or a refusal with the reason. Refusals are
/// results, not protocol errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolOutcome {
    /// The value the handler produced.
    Ok(Value),
    /// The handler declined: the category as one word ([`CapabilityError::code`]) and the
    /// reason as the handler gave it.
    Refused {
        /// `invalid_input`, `not_found`, `refused`, `forbidden` or `conflict`.
        code: &'static str,
        /// The message, category included, as every transport shows it.
        reason: String,
    },
}

/// Why a request to the surface could not be answered.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SurfaceError {
    #[error("unknown resource: {0}")]
    /// No capability projects this URI.
    UnknownResource(String),
    #[error("unknown tool: {0}")]
    /// No capability projects this tool name.
    UnknownTool(String),
    #[error("internal: {0}")]
    /// The handler itself failed.
    Internal(String),
    #[error("forbidden: {0}")]
    /// The reader may not read this from where it is: a resource only a caller on this
    /// machine reads, asked from another host (ADR 0256).
    Forbidden(String),
}

/// The tool and resource listings, computed once per shared listing and served from
/// memory: `tools/list` and `resources/list` clone prepared JSON, they do not walk the
/// registry.
#[derive(Default)]
struct Listing {
    tools: std::sync::OnceLock<Arc<Vec<Tool>>>,
    tools_json: std::sync::OnceLock<Arc<Vec<Value>>>,
    tools_raw: std::sync::OnceLock<Arc<Box<RawValue>>>,
    resources: std::sync::OnceLock<Arc<Vec<Resource>>>,
    resources_json: std::sync::OnceLock<Arc<Vec<Value>>>,
    resources_raw: std::sync::OnceLock<Arc<Box<RawValue>>>,
}

#[derive(Clone)]
/// The registry seen as resources and tools.
///
/// The context is taken from [`Live`] per call rather than held, because an MCP session
/// outlives many commits: a surface that captured one context would answer a client
/// attached this morning with the repository as it was this morning, for the whole day.
/// The listings are memoised per generation of the repository, so a client that lists its
/// tools a thousand times builds them once, and a client that lists them after a commit
/// that added a capability sees it.
pub struct Surface {
    live: Arc<Live>,
    caller: Option<PeerId>,
    listing: Arc<Memo<Listing>>,
}

impl std::fmt::Debug for Surface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Surface")
            .field("capabilities", &self.context().registry.len())
            .finish()
    }
}

impl Surface {
    /// A surface over a view of the repository.
    pub fn new(live: impl IntoLive) -> Self {
        Surface {
            live: live.into_live(),
            caller: None,
            listing: Arc::new(Memo::default()),
        }
    }

    /// The same surface, seen from one peer: every call it makes carries that identity,
    /// which is how `peers.announce` knows who is speaking. The listings are shared.
    pub fn for_peer(&self, peer: PeerId) -> Self {
        Surface {
            live: Arc::clone(&self.live),
            caller: Some(peer),
            listing: Arc::clone(&self.listing),
        }
    }

    /// The listings of the generation that is current, built once for it.
    fn listing(&self) -> Arc<Listing> {
        self.listing
            .get_or_init(self.live.view().generation, Listing::default)
    }

    /// The tool listing as `tools/list` answers it, prepared once per generation.
    pub fn tools_json(&self) -> Arc<Vec<Value>> {
        let listing = self.listing();
        Arc::clone(
            listing
                .tools_json
                .get_or_init(|| Arc::new(self.tools().iter().map(tool_json).collect())),
        )
    }

    /// The resource listing as `resources/list` answers it, prepared once per generation.
    pub fn resources_json(&self) -> Arc<Vec<Value>> {
        let listing = self.listing();
        Arc::clone(
            listing
                .resources_json
                .get_or_init(|| Arc::new(self.resources().iter().map(resource_json).collect())),
        )
    }

    /// The whole `tools/list` result, `{"tools": [...]}`, serialised once: a frame that
    /// carries it copies bytes and builds nothing.
    pub fn tools_result(&self) -> Arc<Box<RawValue>> {
        let listing = self.listing();
        Arc::clone(listing.tools_raw.get_or_init(|| {
            let text = serde_json::to_string(&json!({ "tools": *self.tools_json() }))
                .unwrap_or_else(|_| "{\"tools\":[]}".into());
            Arc::new(RawValue::from_string(text).expect("serialised JSON"))
        }))
    }

    /// The whole `resources/list` result, `{"resources": [...]}`, serialised once.
    pub fn resources_result(&self) -> Arc<Box<RawValue>> {
        let listing = self.listing();
        Arc::clone(listing.resources_raw.get_or_init(|| {
            let text = serde_json::to_string(&json!({ "resources": *self.resources_json() }))
                .unwrap_or_else(|_| "{\"resources\":[]}".into());
            Arc::new(RawValue::from_string(text).expect("serialised JSON"))
        }))
    }

    /// The context behind the surface, as the repository is now.
    ///
    /// Owned rather than borrowed: the context this answers with is replaced when the
    /// repository moves, so a reference into the surface would be a promise it cannot
    /// keep. Callers hold the `Arc` for as long as they read it, which is what keeps one
    /// answer built from one generation.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mcp::Surface;
    /// # fn example(ctx: Arc<majordomus_cli::capability::Context>) {
    /// let surface = Surface::new(ctx);
    /// // the peer board is this process's own life and is the same across every reading
    /// assert!(Arc::ptr_eq(&surface.context().peers, &surface.context().peers));
    /// # }
    /// ```
    pub fn context(&self) -> Arc<Context> {
        match &self.caller {
            Some(peer) => Arc::new(self.live.current().for_caller(peer.clone())),
            None => self.live.current(),
        }
    }

    /// The peer this surface speaks for, when it speaks for one.
    pub fn peer(&self) -> Option<&PeerId> {
        self.caller.as_ref()
    }

    /// The index behind the surface, as the repository is now.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mcp::Surface;
    /// # fn example(ctx: Arc<majordomus_cli::capability::Context>) {
    /// let surface = Surface::new(ctx);
    /// assert_eq!(surface.index().objects.len(), surface.context().index.objects.len());
    /// # }
    /// ```
    pub fn index(&self) -> Arc<Index> {
        Arc::clone(&self.context().index)
    }

    /// The registry behind the surface, as the repository is now.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use majordomus_cli::mcp::Surface;
    /// # fn example(ctx: Arc<majordomus_cli::capability::Context>) {
    /// let surface = Surface::new(ctx);
    /// assert_eq!(surface.registry().len(), surface.context().registry.len());
    /// # }
    /// ```
    pub fn registry(&self) -> Arc<CapabilityRegistry> {
        Arc::clone(&self.context().registry)
    }

    /// Every resource: executable ones (a query read as a document) first, then the
    /// declarative ones, each group by canonical id. Computed once and shared.
    pub fn resources(&self) -> Arc<Vec<Resource>> {
        let listing = self.listing();
        Arc::clone(
            listing
                .resources
                .get_or_init(|| Arc::new(self.compute_resources())),
        )
    }

    fn compute_resources(&self) -> Vec<Resource> {
        let ctx = self.context();
        let _phase = crate::perf::phase(crate::perf::Phase::McpProjectionBuild);
        crate::perf::Counters::bump(&crate::perf::COUNTERS.mcp_projection_builds);
        let mut out: Vec<(u8, Resource)> = Vec::new();
        for c in ctx.registry.iter() {
            let Some(res) = c.exposure.mcp.as_ref().and_then(|m| m.resource.as_ref()) else {
                continue;
            };
            let (rank, media_type, meta) = match c.kind {
                CapabilityKind::Query | CapabilityKind::Command => (
                    0,
                    "application/json".to_string(),
                    json!({ "id": c.id, "kind": "query", "provenance": c.provenance }),
                ),
                CapabilityKind::Resource => {
                    let object = ctx.index.get(&res.uri);
                    (
                        1,
                        object
                            .map(|o| o.media_type.to_string())
                            .unwrap_or_else(|| "text/plain".into()),
                        json!({
                            "id": c.id,
                            "kind": object.map(|o| o.kind.as_str()).unwrap_or("resource"),
                            "identity": object.map(|o| o.identity.as_str()).unwrap_or(&res.name),
                            "provenance": object.map(|o| serde_json::to_value(&o.provenance).unwrap_or(Value::Null)).unwrap_or(Value::Null),
                        }),
                    )
                }
            };
            out.push((
                rank,
                Resource {
                    uri: res.uri.clone(),
                    name: res.name.clone(),
                    title: Some(c.title.clone()),
                    description: (!c.description.is_empty()).then(|| c.description.clone()),
                    media_type,
                    meta,
                },
            ));
        }
        out.sort_by_key(|(rank, _)| *rank);
        out.into_iter().map(|(_, r)| r).collect()
    }

    /// Read one resource: an object's content, or a query with a resource exposure answered
    /// as JSON. The resolution is `objects.get`'s ([`builtin::resolve`]), so the tool, the
    /// HTTP route and this read answer one URI alike.
    pub fn read(&self, uri: &str) -> Result<ResourceContent, SurfaceError> {
        self.read_from(uri, &crate::capability::Caller::Local)
    }

    /// Read one resource as `caller`: one on another host is refused a resource whose
    /// capability its policy does not admit, and a principal an edge delivered one its
    /// grant does not name, with the sentence the HTTP route and the tool answer (ADR 0256,
    /// I5177). The resolve itself runs as the reader, so the refusal holds however the URI
    /// is spelled.
    pub(crate) fn read_from(
        &self,
        uri: &str,
        caller: &crate::capability::Caller,
    ) -> Result<ResourceContent, SurfaceError> {
        let ctx = Arc::new(self.context().for_authority(caller));
        let resolved = builtin::resolve(&ctx, uri).map_err(|e| match e {
            CapabilityError::NotFound(_) => SurfaceError::UnknownResource(uri.to_string()),
            CapabilityError::Forbidden(reason) => SurfaceError::Forbidden(reason),
            other => SurfaceError::Internal(other.to_string()),
        })?;
        Ok(ResourceContent {
            uri: uri.to_string(),
            media_type: resolved.media_type(),
            text: resolved.text(),
        })
    }

    /// Every tool, by canonical id. Computed once and shared.
    pub fn tools(&self) -> Arc<Vec<Tool>> {
        let listing = self.listing();
        Arc::clone(listing.tools.get_or_init(|| Arc::new(self.compute_tools())))
    }

    fn compute_tools(&self) -> Vec<Tool> {
        let ctx = self.context();
        let _phase = crate::perf::phase(crate::perf::Phase::McpProjectionBuild);
        crate::perf::Counters::bump(&crate::perf::COUNTERS.mcp_projection_builds);
        ctx.registry.iter().filter_map(Tool::of).collect()
    }

    /// Call a tool by name, for a caller on this machine.
    pub fn call(&self, name: &str, args: &Value) -> Result<ToolOutcome, SurfaceError> {
        self.call_from(name, args, &crate::capability::Caller::Local)
    }

    /// Call a tool by name as `caller`. One on another host is refused a tool that changes
    /// something and does not authenticate its input, and a principal an edge delivered one
    /// its grant does not name, with the same word and sentence the HTTP route answers: both
    /// reach [`crate::capability::Context::admits`] (ADR 0126, ADR 0256, I5177).
    pub(crate) fn call_from(
        &self,
        name: &str,
        args: &Value,
        caller: &crate::capability::Caller,
    ) -> Result<ToolOutcome, SurfaceError> {
        let ctx = self.context();
        let c = ctx
            .registry
            .by_mcp_tool(name)
            .ok_or_else(|| SurfaceError::UnknownTool(name.to_string()))?;
        // the tool runs as its caller: one on another host reaches, through it, nothing its
        // own call would be refused (ADR 0256). A signed input verified its caller itself.
        let id = c.id.as_str().to_string();
        let ctx = if caller.is_remote() && !c.execution.signed_input {
            Arc::new(ctx.for_authority(caller))
        } else {
            ctx
        };
        if let Err(e) = ctx.admits(&id) {
            return Ok(ToolOutcome::Refused {
                code: e.code(),
                reason: e.to_string(),
            });
        }
        match ctx.execute(&id, args.clone()) {
            Ok(v) => Ok(ToolOutcome::Ok(v)),
            Err(CapabilityError::Internal(e)) => Err(SurfaceError::Internal(e)),
            Err(e) => Ok(ToolOutcome::Refused {
                code: e.code(),
                reason: crate::redaction::redact_secrets(&e.to_string()).text,
            }),
        }
    }

    /// The repository report, as the `repository.info` capability answers it.
    pub fn repository_info(&self) -> Result<Value, SurfaceError> {
        self.context()
            .execute("repository.info", json!({}))
            .map_err(|e| SurfaceError::Internal(e.to_string()))
    }
}
