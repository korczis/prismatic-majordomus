//! The `edge:` block of a deployment (ADR 0257): the public process that fronts one origin
//! over the tailnet, declared once and rendered into the provider's files.
//!
//! The block names the edge and the origin identity it addresses its contexts to, where its
//! exposure stands in the lifecycle, the userspace tailnet it joins (a pinned Tailscale
//! release, its checksum, the SOCKS5 port the edge dials through), the one origin, the
//! principals and the environment variable each one's bearer is read from, the environment
//! variable the edge's signing key is read from, and the routes it publishes. Nothing here is
//! a secret: every credential is the *name* of an environment variable the provider holds,
//! and a value that looks like a key where a name belongs is refused.
//!
//! The routes are the exposure policy (I5178): what they do not name the edge refuses, so a
//! capability or a surface added to the registry stays private until a route publishes it.
//! The stage is a lifecycle with evidence (I5181): every stage from `candidate` up to the
//! declared one needs a recorded passing run for this policy's revision, so a changed route,
//! principal or origin re-opens verification by itself.
//!
//! ```
//! use majordomus_cli::deploy::edge::{Edge, Stage};
//! let mut edge: Edge = serde_json::from_value(serde_json::json!({
//!     "id": "e", "audience": "proton", "stage": "dark",
//!     "backbone": { "kind": "tailscale", "version": "1.106.5", "sha256": "0".repeat(64),
//!                   "socks5_port": 1055, "hostname": "e", "tags": ["tag:edge"],
//!                   "authkey_env": "TS_AUTHKEY" },
//!     "origin": { "address": "proton:8741" },
//!     "principals": [{ "name": "owner", "token_env": "OWNER_TOKEN" }],
//!     "key_env": "EDGE_KEY",
//!     "routes": [{ "path": "/mcp", "methods": ["POST"], "effect": "mutation" }],
//! })).unwrap();
//! // declared dark, it owes no evidence and holds
//! assert!(edge.check("x.yaml").is_empty());
//! // moved to candidate without a recorded run for this revision, it is refused
//! edge.stage = Stage::Candidate;
//! assert!(edge.check("x.yaml").iter().any(|r| r.key == "edge.stage"));
//! // the edge process reads the rendered policy, never the block
//! assert_eq!(edge.runtime_policy()["origin"]["socks5"], "127.0.0.1:1055");
//! ```

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Port, Refusal};

/// The schema of the runtime policy file the edge process reads.
pub const POLICY_SCHEMA: &str = "majordomus/edge-policy/v1";

/// Where exposure stands (I5181). `dark`: the artifact and its local proof, nothing public.
/// `candidate`: the same artifact on the real ingress for verification traffic only.
/// `verified`: positive and negative evidence for the target configuration. `published`:
/// the allowed scope is public. `withdrawn`: pulled because an assumption broke; the edge
/// refuses everything but its own health.
///
/// ```
/// use majordomus_cli::deploy::edge::Stage;
/// let s: Stage = serde_json::from_value(serde_json::json!("candidate")).unwrap();
/// assert_eq!(s, Stage::Candidate);
/// assert!(Stage::Published > Stage::Verified, "the stages are ordered");
/// assert_eq!(Stage::Verified.as_str(), "verified");
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "EdgeStage")]
pub enum Stage {
    /// Built and proved locally; nothing public.
    Dark,
    /// On the real ingress for verification traffic only.
    Candidate,
    /// Proved for the target configuration, positively and negatively.
    Verified,
    /// Public within the routes.
    Published,
    /// Pulled; the edge answers nothing but its health.
    Withdrawn,
}

impl Stage {
    /// The stage as the object spells it.
    ///
    /// ```
    /// use majordomus_cli::deploy::edge::Stage;
    /// assert_eq!(Stage::Dark.as_str(), "dark");
    /// assert_eq!(Stage::Withdrawn.as_str(), "withdrawn");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::Dark => "dark",
            Stage::Candidate => "candidate",
            Stage::Verified => "verified",
            Stage::Published => "published",
            Stage::Withdrawn => "withdrawn",
        }
    }

    /// The stages that must carry evidence before this one may be declared.
    ///
    /// ```
    /// use majordomus_cli::deploy::edge::Stage;
    /// assert!(Stage::Dark.owes().is_empty());
    /// assert_eq!(Stage::Verified.owes(), vec![Stage::Candidate, Stage::Verified]);
    /// assert!(Stage::Withdrawn.owes().is_empty(), "pulling owes nothing");
    /// ```
    pub fn owes(self) -> Vec<Stage> {
        match self {
            Stage::Dark | Stage::Withdrawn => Vec::new(),
            s => [Stage::Candidate, Stage::Verified, Stage::Published]
                .into_iter()
                .filter(|o| *o <= s)
                .collect(),
        }
    }
}

/// The overlay the edge joins. Only Tailscale's userspace mode is known: it needs no TUN
/// device and no `CAP_NET_ADMIN`, which a PaaS slug does not have, and WireGuard's STUN,
/// hole punching and DERP relay are its NAT traversal, not something rebuilt here.
///
/// ```
/// use majordomus_cli::deploy::edge::BackboneKind;
/// let k: BackboneKind = serde_json::from_value(serde_json::json!("tailscale")).unwrap();
/// assert_eq!(k, BackboneKind::Tailscale);
/// assert!(serde_json::from_value::<BackboneKind>(serde_json::json!("ngrok")).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "EdgeBackboneKind")]
pub enum BackboneKind {
    /// `tailscaled --tun=userspace-networking` with a SOCKS5 port.
    Tailscale,
}

/// The pinned overlay release and how the edge joins it.
///
/// ```
/// use majordomus_cli::deploy::edge::{Backbone, BackboneKind};
/// let b: Backbone = serde_json::from_value(serde_json::json!({
///     "kind": "tailscale", "version": "1.106.5", "sha256": "0".repeat(64),
///     "socks5_port": 1055, "hostname": "edge", "tags": ["tag:edge"], "authkey_env": "TS_AUTHKEY",
/// })).unwrap();
/// assert_eq!((b.kind, b.socks5_port.get()), (BackboneKind::Tailscale, 1055));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "EdgeBackbone")]
pub struct Backbone {
    /// Which overlay.
    pub kind: BackboneKind,
    /// The release the compile hook fetches, `major.minor.patch`.
    pub version: String,
    /// The SHA-256 of that release's amd64 tarball, checked before it is unpacked.
    pub sha256: String,
    /// The loopback port the userspace daemon offers SOCKS5 on; the edge dials through it.
    pub socks5_port: Port,
    /// The node's name on the tailnet.
    pub hostname: String,
    /// The ACL tags the node joins with (`tag:edge`).
    pub tags: Vec<String>,
    /// The environment variable holding the ephemeral, tagged join key. A name, never a key.
    pub authkey_env: String,
}

/// The one origin the edge fronts (I5174: one origin first, never a fleet chosen by
/// readiness), as `host:port` on the tailnet.
///
/// ```
/// use majordomus_cli::deploy::edge::EdgeOrigin;
/// let o: EdgeOrigin = serde_json::from_value(serde_json::json!({ "address": "proton:8741" })).unwrap();
/// assert_eq!(o.address, "proton:8741");
/// assert!(serde_json::from_value::<EdgeOrigin>(serde_json::json!({ "address": "a:1", "weight": 2 })).is_err(),
///     "one origin: there is nothing to weigh");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EdgeOrigin {
    /// `host:port`: a tailnet name or address and the origin server's port.
    pub address: String,
}

/// Someone the edge authenticates, and where their bearer is read from.
///
/// ```
/// use majordomus_cli::deploy::edge::Principal;
/// let p: Principal = serde_json::from_value(serde_json::json!({
///     "name": "owner", "token_env": "MAJORDOMUS_EDGE_OWNER_TOKEN",
/// })).unwrap();
/// assert_eq!(p.name, "owner");
/// assert!(serde_json::from_value::<Principal>(serde_json::json!({
///     "name": "owner", "token": "a-secret",
/// })).is_err(), "a bearer is never a field");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "EdgePrincipal")]
pub struct Principal {
    /// The principal's name, carried in the signed context: `owner` in v1.
    pub name: String,
    /// The environment variable holding the principal's bearer token (32 bytes or more).
    pub token_env: String,
}

/// An HTTP method a route admits.
///
/// ```
/// use majordomus_cli::deploy::edge::EdgeMethod;
/// let m: EdgeMethod = serde_json::from_value(serde_json::json!("POST")).unwrap();
/// assert_eq!(m.as_str(), "POST");
/// assert_eq!(EdgeMethod::Get.as_str(), "GET");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum EdgeMethod {
    /// A read.
    Get,
    /// A call with a body.
    Post,
}

impl EdgeMethod {
    /// The method as it is written on the wire.
    ///
    /// ```
    /// use majordomus_cli::deploy::edge::EdgeMethod;
    /// assert_eq!(EdgeMethod::Post.as_str(), "POST");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            EdgeMethod::Get => "GET",
            EdgeMethod::Post => "POST",
        }
    }
}

/// What forwarding a route's request can do, which decides the answer when the origin is
/// lost mid-request (I5174).
///
/// ```
/// use majordomus_cli::deploy::edge::Effect;
/// let e: Effect = serde_json::from_value(serde_json::json!("mutation")).unwrap();
/// assert_eq!(e, Effect::Mutation);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "EdgeEffect")]
pub enum Effect {
    /// Reads only: a lost answer is `502 origin_failed`.
    Read,
    /// May change state: a lost answer is `504 unknown_outcome`, never retried.
    Mutation,
    /// A stream (server-sent events or the live channel), relayed as it arrives.
    Stream,
}

/// One published route: a canonical path (a prefix when it ends in `/`), the methods it
/// admits, and its effect.
///
/// ```
/// use majordomus_cli::deploy::edge::{Effect, EdgeMethod, EdgeRoute};
/// let r: EdgeRoute = serde_json::from_value(serde_json::json!({
///     "path": "/api/v1/executions/start", "methods": ["POST"], "effect": "mutation",
/// })).unwrap();
/// assert_eq!((r.methods[0], r.effect), (EdgeMethod::Post, Effect::Mutation));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EdgeRoute {
    /// The canonical path; ending in `/` makes it a prefix.
    pub path: String,
    /// The methods it admits.
    pub methods: Vec<EdgeMethod>,
    /// What forwarding it can do.
    pub effect: Effect,
}

/// One recorded run that proved a stage for one policy revision (I5181).
///
/// ```
/// use majordomus_cli::deploy::edge::{Stage, StageEvidence};
/// let e: StageEvidence = serde_json::from_value(serde_json::json!({
///     "stage": "candidate", "commit": "0".repeat(40), "artifact_sha256": "0".repeat(64),
///     "policy_revision": "0".repeat(64), "origin": "proton", "environment": "gigalixir",
///     "at": "2026-12-13T00:00:00Z", "command": "cargo test --test edge", "result": "pass",
/// })).unwrap();
/// assert_eq!(e.stage, Stage::Candidate);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "EdgeStageEvidence")]
pub struct StageEvidence {
    /// The stage it proves.
    pub stage: Stage,
    /// The commit the artifact was built from.
    pub commit: String,
    /// The SHA-256 of the executable that ran.
    pub artifact_sha256: String,
    /// The policy revision it ran under ([`Edge::policy_revision`]).
    pub policy_revision: String,
    /// The origin's identity that answered.
    pub origin: String,
    /// Where it ran: the ingress and the host the probes came from.
    pub environment: String,
    /// When, RFC 3339.
    pub at: String,
    /// The command that reproduces it.
    pub command: String,
    /// `pass`, or what failed.
    pub result: String,
}

/// The `edge:` block of a deployment.
///
/// ```
/// use majordomus_cli::deploy::edge::{Edge, Stage};
/// let edge: Edge = serde_json::from_value(serde_json::json!({
///     "id": "gigalixir-edge", "audience": "proton", "stage": "dark",
///     "backbone": { "kind": "tailscale", "version": "1.106.5",
///                   "sha256": "260dac5f494b7cac5f15afcf52231295e225d7d4200d3cee5af8ba53bc6ccf60",
///                   "socks5_port": 1055, "hostname": "gigalixir-edge", "tags": ["tag:edge"],
///                   "authkey_env": "TS_AUTHKEY" },
///     "origin": { "address": "proton:8741" },
///     "principals": [{ "name": "owner", "token_env": "MAJORDOMUS_EDGE_OWNER_TOKEN" }],
///     "key_env": "MAJORDOMUS_EDGE_KEY",
///     "routes": [{ "path": "/api/v1/ready", "methods": ["GET"], "effect": "read" }],
/// })).unwrap();
/// assert_eq!(edge.stage, Stage::Dark);
/// assert!(edge.check("x.yaml").is_empty(), "{:?}", edge.check("x.yaml"));
/// assert_eq!(edge.policy_revision().len(), 64);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "DeploymentEdge")]
pub struct Edge {
    /// The edge's identity, signed into every context it mints.
    pub id: String,
    /// The origin identity the contexts are addressed to; the origin refuses another.
    pub audience: String,
    /// Where exposure stands.
    pub stage: Stage,
    /// The overlay it joins.
    pub backbone: Backbone,
    /// The one origin.
    pub origin: EdgeOrigin,
    /// Who it authenticates.
    pub principals: Vec<Principal>,
    /// The environment variable holding the edge's ed25519 signing seed (64 hex).
    pub key_env: String,
    /// What it publishes; everything else is refused.
    pub routes: Vec<EdgeRoute>,
    /// The runs that proved each stage.
    #[serde(default)]
    pub evidence: Vec<StageEvidence>,
}

/// An identity: `[a-z][a-z0-9-]*`, at most 63 characters.
fn is_identity(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && s.len() <= 63
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The name of an environment variable: `[A-Z][A-Z0-9_]*`, 3 to 64 characters. A secret's
/// value fails it (a Tailscale key starts `tskey-`, a hex seed is lower case).
fn is_env_name(s: &str) -> bool {
    let mut chars = s.chars();
    (3..=64).contains(&s.len())
        && chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

impl Edge {
    /// The runtime policy the edge process reads (`serve --edge <file>`): the block without
    /// its backbone and evidence, the SOCKS5 address it dials through, and its revision.
    ///
    /// ```
    /// # let edge: majordomus_cli::deploy::edge::Edge = serde_json::from_value(serde_json::json!({
    /// #     "id": "e", "audience": "o", "stage": "dark",
    /// #     "backbone": { "kind": "tailscale", "version": "1.106.5", "sha256": "00",
    /// #                   "socks5_port": 1055, "hostname": "e", "tags": ["tag:edge"],
    /// #                   "authkey_env": "TS_AUTHKEY" },
    /// #     "origin": { "address": "proton:8741" },
    /// #     "principals": [{ "name": "owner", "token_env": "OWNER_TOKEN" }],
    /// #     "key_env": "EDGE_KEY",
    /// #     "routes": [{ "path": "/mcp", "methods": ["POST"], "effect": "mutation" }],
    /// # })).unwrap();
    /// let p = edge.runtime_policy();
    /// assert_eq!(p["schema"], "majordomus/edge-policy/v1");
    /// assert_eq!(p["origin"]["socks5"], "127.0.0.1:1055");
    /// assert_eq!(p["revision"], edge.policy_revision());
    /// assert!(p.get("backbone").is_none() && p.get("evidence").is_none());
    /// ```
    pub fn runtime_policy(&self) -> serde_json::Value {
        let mut p = self.revised_body();
        p["schema"] = serde_json::json!(POLICY_SCHEMA);
        p["stage"] = serde_json::json!(self.stage);
        p["revision"] = serde_json::json!(self.policy_revision());
        p
    }

    /// The part of the policy a verification is about: identity, audience, origin, dial
    /// path, principals, key and routes. Not the stage, which moves *because* of evidence.
    fn revised_body(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "audience": self.audience,
            "origin": {
                "address": self.origin.address,
                "socks5": format!("127.0.0.1:{}", self.backbone.socks5_port),
            },
            "principals": self.principals,
            "key_env": self.key_env,
            "routes": self.routes,
        })
    }

    /// The SHA-256 of the revised body, serialised compactly with its keys in a fixed order:
    /// equal for an equal policy, different for any change a verification is about.
    ///
    /// ```
    /// # let mut edge: majordomus_cli::deploy::edge::Edge = serde_json::from_value(serde_json::json!({
    /// #     "id": "e", "audience": "o", "stage": "dark",
    /// #     "backbone": { "kind": "tailscale", "version": "1.106.5", "sha256": "00",
    /// #                   "socks5_port": 1055, "hostname": "e", "tags": ["tag:edge"],
    /// #                   "authkey_env": "TS_AUTHKEY" },
    /// #     "origin": { "address": "proton:8741" },
    /// #     "principals": [{ "name": "owner", "token_env": "OWNER_TOKEN" }],
    /// #     "key_env": "EDGE_KEY",
    /// #     "routes": [{ "path": "/mcp", "methods": ["POST"], "effect": "mutation" }],
    /// # })).unwrap();
    /// let before = edge.policy_revision();
    /// edge.stage = majordomus_cli::deploy::edge::Stage::Candidate;
    /// assert_eq!(edge.policy_revision(), before, "the stage is not part of the revision");
    /// edge.routes[0].path = "/api/v1/ready".into();
    /// assert_ne!(edge.policy_revision(), before, "a route is");
    /// ```
    pub fn policy_revision(&self) -> String {
        crate::edge::sha256(self.revised_body().to_string().as_bytes())
    }

    /// Every refusal the block earns, each naming the key, the value and the correction.
    ///
    /// ```
    /// # let mut edge: majordomus_cli::deploy::edge::Edge = serde_json::from_value(serde_json::json!({
    /// #     "id": "e", "audience": "o", "stage": "dark",
    /// #     "backbone": { "kind": "tailscale", "version": "1.106.5",
    /// #                   "sha256": "260dac5f494b7cac5f15afcf52231295e225d7d4200d3cee5af8ba53bc6ccf60",
    /// #                   "socks5_port": 1055, "hostname": "e", "tags": ["tag:edge"],
    /// #                   "authkey_env": "TS_AUTHKEY" },
    /// #     "origin": { "address": "proton:8741" },
    /// #     "principals": [{ "name": "owner", "token_env": "OWNER_TOKEN" }],
    /// #     "key_env": "EDGE_KEY",
    /// #     "routes": [{ "path": "/mcp", "methods": ["POST"], "effect": "mutation" }],
    /// # })).unwrap();
    /// assert!(edge.check("x.yaml").is_empty());
    /// edge.backbone.authkey_env = "tskey-auth-k1234567CNTRL-abcdef".into();
    /// let refused = edge.check("x.yaml");
    /// assert_eq!(refused[0].key, "edge.backbone.authkey_env");
    /// ```
    pub fn check(&self, file: &str) -> Vec<Refusal> {
        let mut out = Vec::new();
        let mut refuse = |key: &str, found: &str, problem: &str, correction: &str| {
            out.push(Refusal::new(file, key, found, problem, correction));
        };
        for (key, value) in [("edge.id", &self.id), ("edge.audience", &self.audience)] {
            if !is_identity(value) {
                refuse(key, value, "not an identity", "write `[a-z][a-z0-9-]*`");
            }
        }
        let names = self
            .principals
            .iter()
            .enumerate()
            .map(|(n, p)| (format!("edge.principals.{n}.token_env"), &p.token_env));
        for (key, value) in [
            ("edge.key_env".to_string(), &self.key_env),
            (
                "edge.backbone.authkey_env".to_string(),
                &self.backbone.authkey_env,
            ),
        ]
        .into_iter()
        .chain(names)
        {
            if !is_env_name(value) {
                refuse(
                    &key,
                    "(not shown)",
                    "not the name of an environment variable; a credential is never a value in the repository",
                    "name the variable the provider holds it in, `[A-Z][A-Z0-9_]*`, and set it there",
                );
            }
        }
        // v1 serves the owner only (review 1, P0-1): a second principal would read as a
        // permission model the origin does not have
        if self.principals.len() != 1 || self.principals[0].name != "owner" {
            refuse(
                "edge.principals",
                &self
                    .principals
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
                "v1 of the edge authenticates the owner and nobody else",
                "declare exactly one principal, `owner`",
            );
        }
        match self.origin.address.rsplit_once(':') {
            Some((host, port)) if !host.is_empty() && port.parse::<u16>().is_ok_and(|p| p > 0) => {}
            _ => refuse(
                "edge.origin.address",
                &self.origin.address,
                "not `host:port`",
                "write the origin's tailnet name or address and its port, `proton:8741`",
            ),
        }
        let b = &self.backbone;
        let version_ok = b.version.split('.').count() == 3
            && b.version
                .split('.')
                .all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()));
        if !version_ok {
            refuse(
                "edge.backbone.version",
                &b.version,
                "not a release `major.minor.patch`",
                "pin the release the compile hook fetches",
            );
        }
        if b.sha256.len() != 64 || crate::edge::unhex(&b.sha256).is_none() {
            refuse(
                "edge.backbone.sha256",
                &b.sha256,
                "not a SHA-256",
                "write the 64-hex checksum the release publishes beside its tarball",
            );
        }
        if !is_identity(&b.hostname) {
            refuse(
                "edge.backbone.hostname",
                &b.hostname,
                "not a node name",
                "write `[a-z][a-z0-9-]*`",
            );
        }
        if b.tags.is_empty()
            || !b
                .tags
                .iter()
                .all(|t| t.strip_prefix("tag:").is_some_and(is_identity))
        {
            refuse(
                "edge.backbone.tags",
                &b.tags.join(","),
                "an edge joins tagged, so an ACL grant and not membership decides what it reaches",
                "name at least one `tag:<name>`",
            );
        }
        if self.routes.is_empty() {
            refuse(
                "edge.routes",
                "[]",
                "an edge that publishes nothing is withdrawn, which `stage` says",
                "publish a route, or set `stage: withdrawn`",
            );
        }
        let mut seen = std::collections::BTreeSet::new();
        for (n, r) in self.routes.iter().enumerate() {
            let key = format!("edge.routes.{n}.path");
            match crate::edge::path::canonical(&r.path) {
                Err(e) => refuse(
                    &key,
                    &r.path,
                    &e,
                    "write the canonical path the router serves",
                ),
                Ok(t) if t.query.is_some() => refuse(
                    &key,
                    &r.path,
                    "a route is a path, not a query",
                    "remove the query",
                ),
                Ok(_) => {}
            }
            if !seen.insert(r.path.as_str()) {
                refuse(
                    &key,
                    &r.path,
                    "declared twice",
                    "declare each path once, with all its methods",
                );
            }
            if r.methods.is_empty() {
                refuse(
                    &format!("edge.routes.{n}.methods"),
                    "[]",
                    "a route no method reaches",
                    "name GET, POST or both",
                );
            }
            if r.effect == Effect::Stream && r.methods != [EdgeMethod::Get] {
                refuse(
                    &format!("edge.routes.{n}.effect"),
                    "stream",
                    "a stream is opened with GET alone",
                    "declare `methods: [GET]`",
                );
            }
        }
        let revision = self.policy_revision();
        for owed in self.stage.owes() {
            let proved = self
                .evidence
                .iter()
                .any(|e| e.stage == owed && e.policy_revision == revision && e.result == "pass");
            if !proved {
                refuse(
                    "edge.stage",
                    self.stage.as_str(),
                    &format!(
                        "no passing evidence for `{}` under policy revision {revision}; a changed policy re-opens verification",
                        owed.as_str()
                    ),
                    "record the run under `edge.evidence`, or declare the stage the evidence supports",
                );
            }
        }
        out
    }
}

/// A sound block, for the tests of this module and of the renderer.
#[cfg(test)]
pub(crate) fn sample() -> Edge {
    serde_json::from_value(serde_json::json!({
        "id": "gigalixir-edge", "audience": "proton", "stage": "dark",
        "backbone": { "kind": "tailscale", "version": "1.106.5",
                      "sha256": "260dac5f494b7cac5f15afcf52231295e225d7d4200d3cee5af8ba53bc6ccf60",
                      "socks5_port": 1055, "hostname": "gigalixir-edge", "tags": ["tag:edge"],
                      "authkey_env": "TS_AUTHKEY" },
        "origin": { "address": "proton:8741" },
        "principals": [{ "name": "owner", "token_env": "MAJORDOMUS_EDGE_OWNER_TOKEN" }],
        "key_env": "MAJORDOMUS_EDGE_KEY",
        "routes": [
            { "path": "/api/v1/ready", "methods": ["GET"], "effect": "read" },
            { "path": "/mcp", "methods": ["POST"], "effect": "mutation" },
            { "path": "/events", "methods": ["GET"], "effect": "stream" }
        ],
    }))
    .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(e: &Edge) -> Vec<String> {
        e.check("x.yaml").into_iter().map(|r| r.key).collect()
    }

    #[test]
    fn a_sound_block_is_accepted_and_its_revision_is_stable() {
        let e = sample();
        assert!(e.check("x.yaml").is_empty(), "{:?}", e.check("x.yaml"));
        assert_eq!(e.policy_revision(), sample().policy_revision());
        assert_eq!(e.runtime_policy()["stage"], "dark");
    }

    #[test]
    fn a_literal_credential_is_refused_without_being_echoed() {
        let mut e = sample();
        e.key_env = "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2".into();
        e.principals[0].token_env = "sk".into();
        let refused = e.check("x.yaml");
        let keys: Vec<&str> = refused.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, ["edge.key_env", "edge.principals.0.token_env"]);
        assert!(refused.iter().all(|r| r.found == "(not shown)"));
    }

    #[test]
    fn identities_origin_backbone_and_principals_are_held_to_their_types() {
        let mut e = sample();
        e.id = "Edge".into();
        e.audience = "".into();
        e.origin.address = "proton".into();
        e.backbone.version = "latest".into();
        e.backbone.sha256 = "abc".into();
        e.backbone.hostname = "9x".into();
        e.backbone.tags = vec!["edge".into()];
        e.principals.push(Principal {
            name: "reader".into(),
            token_env: "READER_TOKEN".into(),
        });
        assert_eq!(
            keys(&e),
            [
                "edge.id",
                "edge.audience",
                "edge.principals",
                "edge.origin.address",
                "edge.backbone.version",
                "edge.backbone.sha256",
                "edge.backbone.hostname",
                "edge.backbone.tags",
            ]
        );
        e.origin.address = "proton:0".into();
        assert!(keys(&e).contains(&"edge.origin.address".to_string()));
    }

    #[test]
    fn routes_are_canonical_unique_reachable_and_streams_are_reads() {
        let mut e = sample();
        e.routes = vec![
            EdgeRoute {
                path: "/api/%2e%2e/mcp".into(),
                methods: vec![EdgeMethod::Get],
                effect: Effect::Read,
            },
            EdgeRoute {
                path: "/x?y=1".into(),
                methods: vec![EdgeMethod::Get],
                effect: Effect::Read,
            },
            EdgeRoute {
                path: "/mcp".into(),
                methods: vec![],
                effect: Effect::Mutation,
            },
            EdgeRoute {
                path: "/mcp".into(),
                methods: vec![EdgeMethod::Post],
                effect: Effect::Mutation,
            },
            EdgeRoute {
                path: "/events".into(),
                methods: vec![EdgeMethod::Post],
                effect: Effect::Stream,
            },
        ];
        assert_eq!(
            keys(&e),
            [
                "edge.routes.0.path",
                "edge.routes.1.path",
                "edge.routes.2.methods",
                "edge.routes.3.path",
                "edge.routes.4.effect",
            ]
        );
        e.routes.clear();
        assert_eq!(keys(&e), ["edge.routes"]);
    }

    #[test]
    fn a_stage_needs_passing_evidence_for_the_current_revision() {
        let mut e = sample();
        e.stage = Stage::Verified;
        assert_eq!(
            keys(&e),
            ["edge.stage", "edge.stage"],
            "candidate and verified are owed"
        );
        let proof = |stage: Stage, revision: &str, result: &str| StageEvidence {
            stage,
            commit: "c".into(),
            artifact_sha256: "a".into(),
            policy_revision: revision.into(),
            origin: "proton".into(),
            environment: "e".into(),
            at: "2026-12-13T00:00:00Z".into(),
            command: "cargo test".into(),
            result: result.into(),
        };
        let revision = e.policy_revision();
        e.evidence = vec![
            proof(Stage::Candidate, &revision, "pass"),
            proof(Stage::Verified, &revision, "fail: 1 probe"),
        ];
        assert_eq!(keys(&e), ["edge.stage"], "a failed run proves nothing");
        e.evidence.push(proof(Stage::Verified, &revision, "pass"));
        assert!(keys(&e).is_empty());
        e.routes.pop();
        assert_eq!(
            keys(&e),
            ["edge.stage", "edge.stage"],
            "a changed policy re-opens verification"
        );
        e.stage = Stage::Withdrawn;
        assert!(keys(&e).is_empty(), "withdrawing owes nothing");
        assert_eq!(Stage::Published.owes().len(), 3);
        assert_eq!(Stage::Candidate.as_str(), "candidate");
        assert_eq!(Stage::Published.as_str(), "published");
        assert_eq!(EdgeMethod::Get.as_str(), "GET");
    }
}
