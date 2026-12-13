//! The runtime policy an edge process reads (`serve --edge <file>`): what the deployment
//! object's `edge:` block renders into the provider's files ([`crate::deploy::edge::Edge::
//! runtime_policy`]), or what a test writes. It is read once at start and checked whole: an
//! edge with a policy it cannot hold does not start.

use serde::Deserialize;

use crate::deploy::edge::{EdgeMethod, EdgeRoute, Effect, Principal, Stage, POLICY_SCHEMA};

/// Where the origin is and how it is dialled.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Origin {
    /// `host:port` of the origin.
    pub(crate) address: String,
    /// `host:port` of a SOCKS5 proxy to dial through (the userspace tailnet daemon); none
    /// dials the origin directly.
    #[serde(default)]
    pub(crate) socks5: Option<String>,
}

/// The policy.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Policy {
    /// The provenance banner a generated policy carries; read past, never trusted.
    #[serde(default)]
    #[allow(dead_code)]
    pub(crate) generated: Option<String>,
    pub(crate) schema: String,
    pub(crate) id: String,
    pub(crate) audience: String,
    pub(crate) stage: Stage,
    pub(crate) revision: String,
    pub(crate) origin: Origin,
    pub(crate) principals: Vec<Principal>,
    pub(crate) key_env: String,
    pub(crate) routes: Vec<EdgeRoute>,
    /// How long a minted context is valid, in seconds.
    #[serde(default = "default_context_seconds")]
    pub(crate) context_seconds: u64,
    /// How long the edge waits on the origin, in seconds, before the answer counts as lost.
    #[serde(default = "default_timeout_seconds")]
    pub(crate) timeout_seconds: u64,
}

fn default_context_seconds() -> u64 {
    30
}

fn default_timeout_seconds() -> u64 {
    60
}

impl Policy {
    /// Read and check the policy at `path`.
    pub(crate) fn read(path: &std::path::Path) -> Result<Policy, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read the edge policy {}: {e}", path.display()))?;
        Self::parse(&text)
    }

    /// Parse and check a policy.
    pub(crate) fn parse(text: &str) -> Result<Policy, String> {
        let policy: Policy =
            serde_json::from_str(text).map_err(|e| format!("not an edge policy: {e}"))?;
        if policy.schema != POLICY_SCHEMA {
            return Err(format!(
                "the edge policy is {}, and this executable reads {POLICY_SCHEMA}",
                policy.schema
            ));
        }
        if policy.principals.is_empty() {
            return Err("the edge policy names no principal: it would authenticate nobody".into());
        }
        if !(1..=300).contains(&policy.context_seconds) {
            return Err("context_seconds is 1 to 300".into());
        }
        if policy.timeout_seconds == 0 {
            return Err("timeout_seconds is at least 1".into());
        }
        for route in &policy.routes {
            match super::path::canonical(&route.path) {
                Ok(t) if t.query.is_none() => {}
                _ => return Err(format!("the route {} is not a canonical path", route.path)),
            }
        }
        Ok(policy)
    }

    /// The route that publishes `method path`, or why none does: `Err(true)` when a route
    /// owns the path but not the method, `Err(false)` when none owns it.
    pub(crate) fn route(&self, method: &str, path: &str) -> Result<&EdgeRoute, bool> {
        let mut owned = false;
        for route in &self.routes {
            if super::path::reaches(&route.path, path) {
                owned = true;
                if route.methods.iter().any(|m| m.as_str() == method) {
                    return Ok(route);
                }
            }
        }
        Err(owned)
    }
}

/// Whether a route's answer, lost after the request was sent, is unknown rather than failed.
pub(crate) fn uncertain(route: &EdgeRoute) -> bool {
    route.effect == Effect::Mutation
}

/// Whether a route is opened with GET and relayed as a stream.
pub(crate) fn streams(route: &EdgeRoute) -> bool {
    route.effect == Effect::Stream && route.methods.contains(&EdgeMethod::Get)
}

#[cfg(test)]
pub(crate) fn sample(origin: &str) -> String {
    serde_json::json!({
        "schema": POLICY_SCHEMA,
        "id": "test-edge",
        "audience": "test-origin",
        "stage": "dark",
        "revision": "r1",
        "origin": { "address": origin },
        "principals": [
            { "name": "owner", "token_env": "EDGE_TEST_OWNER_TOKEN" },
            { "name": "reader", "token_env": "EDGE_TEST_READER_TOKEN" }
        ],
        "key_env": "EDGE_TEST_KEY",
        "routes": [
            { "path": "/api/v1/ready", "methods": ["GET"], "effect": "read" },
            { "path": "/api/v1/executions/start", "methods": ["POST"], "effect": "mutation" },
            { "path": "/mcp", "methods": ["POST"], "effect": "mutation" },
            { "path": "/events", "methods": ["GET"], "effect": "stream" },
            { "path": "/docs/", "methods": ["GET"], "effect": "read" }
        ],
        "timeout_seconds": 5
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_policy_is_read_whole_and_routes_match_exactly_or_under_a_prefix() {
        let p = Policy::parse(&sample("127.0.0.1:9")).unwrap();
        assert_eq!(p.context_seconds, 30);
        assert_eq!(
            p.route("GET", "/api/v1/ready").unwrap().effect,
            Effect::Read
        );
        assert!(
            p.route("POST", "/api/v1/ready").unwrap_err(),
            "owned, not this method"
        );
        assert!(
            !p.route("GET", "/api/v1/repository").unwrap_err(),
            "deny by default"
        );
        assert!(
            !p.route("POST", "/mcpx").unwrap_err(),
            "an exact route is no prefix"
        );
        assert!(p.route("GET", "/docs/MESH.md").is_ok());
        assert!(uncertain(p.route("POST", "/mcp").unwrap()));
        assert!(!uncertain(p.route("GET", "/api/v1/ready").unwrap()));
        assert!(streams(p.route("GET", "/events").unwrap()));
        assert!(!streams(p.route("GET", "/docs/x").unwrap()));
    }

    #[test]
    fn a_policy_it_cannot_hold_is_refused() {
        let base: serde_json::Value = serde_json::from_str(&sample("127.0.0.1:9")).unwrap();
        let with = |key: &str, value: serde_json::Value| {
            let mut v = base.clone();
            v[key] = value;
            Policy::parse(&v.to_string()).unwrap_err()
        };
        assert!(with("schema", "x/v9".into()).contains("reads majordomus/edge-policy/v1"));
        assert!(with("principals", serde_json::json!([])).contains("names no principal"));
        assert!(with("context_seconds", 0.into()).contains("1 to 300"));
        assert!(with("timeout_seconds", 0.into()).contains("at least 1"));
        assert!(with(
            "routes",
            serde_json::json!([{ "path": "/a/../b", "methods": ["GET"], "effect": "read" }])
        )
        .contains("not a canonical path"));
        assert!(with(
            "routes",
            serde_json::json!([{ "path": "/a?b", "methods": ["GET"], "effect": "read" }])
        )
        .contains("not a canonical path"));
        assert!(with("unknown", 1.into()).contains("not an edge policy"));
        assert!(Policy::read(std::path::Path::new("/nonexistent/edge.json"))
            .unwrap_err()
            .contains("cannot read"));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("edge.json");
        std::fs::write(&file, sample("127.0.0.1:9")).unwrap();
        assert_eq!(Policy::read(&file).unwrap().id, "test-edge");
    }
}
