//! Who may reach this server from another host (I5155).
//!
//! A caller on this machine (loopback, or a request built in this process) is answered as
//! before. A caller on another host is answered only when it presents the access token this
//! process was started with, as `Authorization: Bearer <token>`, or when it asks for one of
//! the few routes that must answer a stranger:
//!
//! - liveness and readiness, which a platform polls and which carry no repository data;
//! - the mesh routes whose input is a signed message the handler verifies against the
//!   declaration's trusted keys (`mesh.register`, `mesh.link.hello`, `mesh.link.sync`), so
//!   that machines still find and link to each other with no token at all.
//!
//! Everything else (the API, `/mcp`, the UI, the Cockpit, the generated directories, the
//! home page, OpenAPI and Swagger) is refused with 401. A process started with no token
//! therefore serves another host nothing but those routes: the default is closed, and
//! binding `0.0.0.0` no longer hands the read surface to whoever can reach the port.
//!
//! On 2026-12-12 the hosted hub answered unauthenticated internet callers on every one of
//! those surfaces, and its provider scaled it to zero
//! (`.ai/repo/knowledge/curated/the-hosted-hub-was-exposed-and-its-key-revoked.md`). This
//! module is the gate that was missing. The token authorises reading only: a capability
//! that refuses a remote caller (`admits_remote`) still refuses one that holds the token.
//!
//! The token is honoured only where the policy declares `remote_callers.reads: token` with a
//! reason, and never behind an ingress (ADR 0256). The lifecycle, from the declaration to a
//! judged request:
//!
//! ```
//! use majordomus_cli::http::access::{Access, RemoteCallers, RemoteReads};
//! use majordomus_cli::http::Request;
//! let token = "t".repeat(32);
//! let declared = RemoteCallers { reads: RemoteReads::Token, reason: Some("the owner's tailnet".into()) };
//! let access = Access::declared(Some(&token), &declared, false).unwrap();
//! let from = |address: &str, bearer: Option<&str>| {
//!     let headers = bearer.map(|t| vec![("Authorization".to_string(), format!("Bearer {t}"))]);
//!     Request::parse_target("GET", "/api/v1/repository", vec![])
//!         .with_headers(headers.unwrap_or_default())
//!         .with_remote(Some(address.parse().unwrap()))
//! };
//! // this machine is judged as it arrived; another host must present the token
//! assert!(access.classify(&from("127.0.0.1", None)).is_none());
//! assert!(access.authenticated(&from("203.0.113.9", Some(&token))));
//! assert!(!access.authenticated(&from("203.0.113.9", None)));
//! assert_eq!(access.refusal().status, 401);
//! // behind an ingress the same declaration opens nothing
//! assert!(!Access::declared(Some(&token), &declared, true).unwrap().configured());
//! ```

use super::router::{Request, Response};

/// The environment variable the token is read from. Set it from the machine's secret store
/// (the macOS Keychain through direnv, or the platform's secret config); it is never a
/// field of a tracked file.
pub const TOKEN_ENV: &str = "MAJORDOMUS_HTTP_TOKEN";

/// Set to `1` when this process is reached through a proxy on this machine that does not add
/// a forwarding header: every caller is then judged as another host's, loopback included.
pub const BEHIND_PROXY_ENV: &str = "MAJORDOMUS_HTTP_BEHIND_PROXY";

/// The shortest token accepted: 32 bytes, the size of `openssl rand -hex 16` and well
/// past what an online guess can reach.
pub const MIN_TOKEN_BYTES: usize = 32;

/// The capabilities a caller on another host reaches without a token, besides those whose
/// input is signed: what a platform's health check polls.
pub const OPEN_CAPABILITIES: &[&str] = &["health.live", "health.ready"];

/// What the policy's `remote_callers.reads` declares a caller on another host may read
/// (ADR 0256).
///
/// ```
/// use majordomus_cli::http::access::RemoteReads;
/// assert_eq!(RemoteReads::default(), RemoteReads::None, "nothing unless declared");
/// let r: RemoteReads = serde_json::from_str(r#""token""#).unwrap();
/// assert_eq!(r, RemoteReads::Token);
/// assert!(serde_json::from_str::<RemoteReads>(r#""everything""#).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RemoteReads {
    /// Nothing but the health and the signed mesh routes: the default.
    #[default]
    None,
    /// What each capability's policy admits beyond loopback, to a holder of the access token.
    Token,
}

/// The policy's `remote_callers:` block: what a caller on another host may read, and why.
///
/// ```
/// use majordomus_cli::http::access::{RemoteCallers, RemoteReads};
/// assert_eq!(RemoteCallers::default().reads, RemoteReads::None, "absent reads nothing");
/// let p: RemoteCallers = serde_json::from_str(r#"{"reads": "token", "reason": "tailnet"}"#).unwrap();
/// assert_eq!(p.reads, RemoteReads::Token);
/// assert!(serde_json::from_str::<RemoteCallers>(r#"{"reads": "everything"}"#).is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteCallers {
    /// `remote_callers.reads:`.
    #[serde(default)]
    pub reads: RemoteReads,
    /// `remote_callers.reason:` — who reads from another host, and from where.
    #[serde(default)]
    pub reason: Option<String>,
}

/// The access policy of one server process: the token it accepts from another host, if any.
///
/// ```
/// use majordomus_cli::http::access::Access;
/// use majordomus_cli::http::Request;
///
/// let token = "t".repeat(32);
/// let access = Access::with_token(Some(&token)).unwrap();
/// let remote = |auth: Option<&str>| {
///     let headers = auth.map(|a| vec![("Authorization".to_string(), a.to_string())]).unwrap_or_default();
///     Request::parse_target("GET", "/ui/", vec![])
///         .with_headers(headers)
///         .with_remote(Some("203.0.113.9".parse().unwrap()))
/// };
/// assert!(access.authenticated(&remote(Some(&format!("Bearer {token}")))));
/// assert!(!access.authenticated(&remote(Some("Bearer wrong"))));
/// assert!(!access.authenticated(&remote(None)));
/// // no token configured: nobody on another host is authenticated
/// assert!(!Access::default().authenticated(&remote(Some(&format!("Bearer {token}")))));
/// // a token shorter than the minimum is refused, never silently accepted
/// assert!(Access::with_token(Some("short")).is_err());
/// ```
#[derive(Clone)]
pub struct Access {
    token: Option<std::sync::Arc<str>>,
    /// Whether a loopback peer is this machine. False behind a platform's proxy, where every
    /// caller arrives from loopback or the proxy's address and none of them is this machine.
    loopback_is_local: bool,
}

impl Default for Access {
    fn default() -> Self {
        Access {
            token: None,
            loopback_is_local: true,
        }
    }
}

/// The headers a forwarding proxy adds. A request that carries one came through a proxy, and
/// whoever sent it is on another host whatever the socket says: a reverse proxy on this
/// machine (nginx on `127.0.0.1`, a tunnel, a sidecar) would otherwise make every internet
/// caller look like this machine (I5155 review).
pub const FORWARDING_HEADERS: &[&str] = &["forwarded", "x-forwarded-for", "x-real-ip"];

impl std::fmt::Debug for Access {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // the token itself is never printed
        f.debug_struct("Access")
            .field("token", &self.token.as_ref().map(|_| "<set>"))
            .field("loopback_is_local", &self.loopback_is_local)
            .finish()
    }
}

impl Access {
    /// The policy of this process, from what is declared and what it was started with
    /// ([`Access::declared`]): the token in [`TOKEN_ENV`], the policy's `remote_callers:`
    /// block, and whether the process is behind an ingress — because it advertises a public
    /// endpoint or serves a deployment object, or because [`BEHIND_PROXY_ENV`] is `1` (a
    /// proxy on this machine that strips the forwarding headers). The variable can only
    /// close the door; opening it is the policy's (ADR 0256).
    ///
    /// ```
    /// use majordomus_cli::http::access::{Access, RemoteCallers};
    /// // behind an ingress nothing is opened, whatever the environment holds
    /// let hub = Access::from_declaration(&RemoteCallers::default(), true).unwrap();
    /// assert!(!hub.configured());
    /// ```
    pub fn from_declaration(
        declared: &RemoteCallers,
        behind_ingress: bool,
    ) -> Result<Self, String> {
        let token = std::env::var(TOKEN_ENV).ok();
        let behind = behind_ingress
            || matches!(
                std::env::var(BEHIND_PROXY_ENV).as_deref().map(str::trim),
                Ok("1")
            );
        Self::declared(token.as_deref(), declared, behind)
    }

    /// The policy for `token` under the declaration `declared` (ADR 0256):
    ///
    /// - behind an ingress, nobody on another host is authenticated, whatever the token and
    ///   the declaration say: a hosted process owes a stranger nothing but its health and the
    ///   signed mesh routes, and the token is ignored with a warning;
    /// - `reads: none` (the default) with a token set is an error, so a token nobody
    ///   declared cannot open reads by being exported;
    /// - `reads: token` without a reason is an error;
    /// - `reads: token` admits the holder of the token ([`Access::with_token`]).
    ///
    /// ```
    /// use majordomus_cli::http::access::{Access, RemoteCallers, RemoteReads};
    /// let token = "t".repeat(32);
    /// let open = RemoteCallers { reads: RemoteReads::Token, reason: Some("the owner's tailnet".into()) };
    /// assert!(Access::declared(Some(&token), &open, false).unwrap().configured());
    /// // nothing declared: a token is refused, never silently honoured
    /// assert!(Access::declared(Some(&token), &RemoteCallers::default(), false).is_err());
    /// // nothing declared and no token: closed, as by default
    /// assert!(!Access::declared(None, &RemoteCallers::default(), false).unwrap().configured());
    /// // behind an ingress the token is ignored: closed
    /// assert!(!Access::declared(Some(&token), &open, true).unwrap().configured());
    /// // a declaration without its reason is refused
    /// let silent = RemoteCallers { reads: RemoteReads::Token, reason: Some("  ".into()) };
    /// assert!(Access::declared(Some(&token), &silent, false).is_err());
    /// ```
    pub fn declared(
        token: Option<&str>,
        declared: &RemoteCallers,
        behind_ingress: bool,
    ) -> Result<Self, String> {
        let token = token.map(str::trim).filter(|t| !t.is_empty());
        if behind_ingress {
            if token.is_some() {
                tracing::warn!(
                    "{TOKEN_ENV} is set and ignored: this process is behind an ingress, and a \
                     caller on another host reads nothing here but the health and the signed \
                     mesh routes (ADR 0256)"
                );
            }
            return Ok(Access::default().behind_proxy());
        }
        match declared.reads {
            RemoteReads::None if token.is_some() => Err(format!(
                "{TOKEN_ENV} is set, and the policy declares no remote reads \
                 (`remote_callers.reads` is `none` or absent in .ai/repo/policy.yaml): unset \
                 it, or declare `reads: token` with the reason (ADR 0256)"
            )),
            RemoteReads::None => Ok(Access::default()),
            RemoteReads::Token
                if declared
                    .reason
                    .as_deref()
                    .is_none_or(|r| r.trim().is_empty()) =>
            {
                Err(
                    "the policy declares `remote_callers.reads: token` without a reason: \
                     say who reads from another host, and from where (ADR 0256)"
                        .to_string(),
                )
            }
            RemoteReads::Token => Self::with_token(token),
        }
    }

    /// The policy for `token`: none is no token, and a value shorter than
    /// [`MIN_TOKEN_BYTES`] or holding a character a header cannot carry is an error, so a
    /// typo cannot open a weak door.
    ///
    /// ```
    /// use majordomus_cli::http::access::Access;
    /// assert!(Access::with_token(Some(&"t".repeat(32))).unwrap().configured());
    /// assert!(!Access::with_token(None).unwrap().configured());
    /// assert!(Access::with_token(Some("short")).unwrap_err().contains("5 bytes"));
    /// assert!(Access::with_token(Some(&"\u{e9}".repeat(32))).is_err(), "not printable ASCII");
    /// ```
    pub fn with_token(token: Option<&str>) -> Result<Self, String> {
        let token = token.map(str::trim).filter(|t| !t.is_empty());
        match token {
            None => Ok(Access::default()),
            Some(t) if t.len() < MIN_TOKEN_BYTES => Err(format!(
                "{TOKEN_ENV} is {} bytes; a token is at least {MIN_TOKEN_BYTES} \
                 (for example `openssl rand -hex 32`)",
                t.len()
            )),
            Some(t) if !t.bytes().all(|b| b.is_ascii_graphic()) => Err(format!(
                "{TOKEN_ENV} holds a character that is not printable ASCII; \
                 a token travels in a header"
            )),
            Some(t) => Ok(Access {
                token: Some(std::sync::Arc::from(t)),
                loopback_is_local: true,
            }),
        }
    }

    /// The same policy for a process behind a platform's proxy (a hosted deployment): no
    /// peer is taken for this machine, loopback included.
    ///
    /// ```
    /// use majordomus_cli::http::access::Access;
    /// use majordomus_cli::http::Request;
    /// let loopback = Request::parse_target("GET", "/", vec![])
    ///     .with_remote(Some("127.0.0.1".parse().unwrap()));
    /// assert!(Access::default().classify(&loopback).is_none());
    /// assert!(Access::default().behind_proxy().classify(&loopback).is_some());
    /// ```
    pub fn behind_proxy(mut self) -> Self {
        self.loopback_is_local = false;
        self
    }

    /// `req` as the gate must judge it: a request from a loopback peer that came through a
    /// proxy, or that reached a process behind one, is a caller on another host. `None`
    /// when the request is judged as it arrived.
    ///
    /// ```
    /// use majordomus_cli::http::access::Access;
    /// use majordomus_cli::http::Request;
    /// let local = |headers: Vec<(String, String)>| Request::parse_target("GET", "/", vec![])
    ///     .with_headers(headers)
    ///     .with_remote(Some("127.0.0.1".parse().unwrap()));
    /// let forwarded = vec![("X-Forwarded-For".to_string(), "203.0.113.9".to_string())];
    /// // a proxy on this machine forwarded it: another host's request
    /// assert!(Access::default().classify(&local(forwarded)).unwrap().is_remote());
    /// // this machine's own request
    /// assert!(Access::default().classify(&local(vec![])).is_none());
    /// // behind a platform's proxy nobody is this machine
    /// assert!(Access::default().behind_proxy().classify(&local(vec![])).unwrap().is_remote());
    /// // a request built in this process has no peer and stays this machine's
    /// assert!(Access::default().behind_proxy().classify(&Request::parse_target("GET", "/", vec![])).is_none());
    /// ```
    pub fn classify(&self, req: &Request) -> Option<Request> {
        if req.remote.is_none() || req.is_remote() {
            return None;
        }
        let forwarded = FORWARDING_HEADERS.iter().any(|h| req.header(h).is_some());
        if self.loopback_is_local && !forwarded {
            return None;
        }
        Some(
            req.clone()
                .with_remote(Some(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))),
        )
    }

    /// Whether a token is configured, which is what decides whether a caller on another
    /// host can be authenticated at all: without one every such caller is a stranger.
    ///
    /// ```
    /// use majordomus_cli::http::access::Access;
    /// assert!(!Access::default().configured());
    /// ```
    pub fn configured(&self) -> bool {
        self.token.is_some()
    }

    /// Whether `req` presents the configured token as `Authorization: Bearer <token>`,
    /// compared in constant time; no token configured authenticates nobody.
    ///
    /// ```
    /// use majordomus_cli::http::access::Access;
    /// use majordomus_cli::http::Request;
    /// let token = "t".repeat(32);
    /// let ask = |value: String| Request::parse_target("GET", "/", vec![])
    ///     .with_headers(vec![("Authorization".to_string(), value)]);
    /// let access = Access::with_token(Some(&token)).unwrap();
    /// assert!(access.authenticated(&ask(format!("bearer {token}"))));
    /// assert!(!access.authenticated(&ask(format!("Bearer {token}x"))));
    /// assert!(!access.authenticated(&ask(token.clone())), "no scheme");
    /// assert!(!Access::default().authenticated(&ask(format!("Bearer {token}"))));
    /// ```
    pub fn authenticated(&self, req: &Request) -> bool {
        let Some(token) = self.token.as_deref() else {
            return false;
        };
        let Some(value) = req.header("authorization") else {
            return false;
        };
        let Some((scheme, presented)) = value.trim().split_once(' ') else {
            return false;
        };
        scheme.eq_ignore_ascii_case("bearer")
            && constant_time_eq(presented.trim().as_bytes(), token.as_bytes())
    }

    /// The refusal a caller on another host gets for a route it may not reach.
    ///
    /// ```
    /// use majordomus_cli::http::access::Access;
    /// let r = Access::default().refusal();
    /// assert_eq!(r.status, 401);
    /// assert!(r.headers.iter().any(|(n, v)| n == "WWW-Authenticate" && v.starts_with("Bearer")));
    /// assert!(r.body.text().contains("MAJORDOMUS_HTTP_TOKEN"));
    /// ```
    pub fn refusal(&self) -> Response {
        let message = if self.configured() {
            "this server answers a caller on another host only with its access token, \
             sent as `Authorization: Bearer <token>`"
                .to_string()
        } else {
            format!(
                "this server answers a caller on another host nothing but its health and the \
                 signed mesh routes: it was started without {TOKEN_ENV}"
            )
        };
        Response::error(401, "unauthorized", &message)
            .with_header("WWW-Authenticate", "Bearer realm=\"majordomus\"")
    }
}

/// Compare two byte strings in time that depends on their lengths only, never on where they
/// first differ.
///
/// ```
/// use majordomus_cli::http::access::constant_time_eq;
/// assert!(constant_time_eq(b"abc", b"abc"));
/// assert!(!constant_time_eq(b"abc", b"abd"));
/// assert!(!constant_time_eq(b"abc", b"abcd"));
/// assert!(constant_time_eq(b"", b""));
/// ```
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The body of `/robots.txt`: nothing here is for a crawler.
pub const ROBOTS_TXT: &str = "User-agent: *\nDisallow: /\n";

/// The path [`ROBOTS_TXT`] is served at, to every caller.
pub const ROBOTS_PATH: &str = "/robots.txt";

/// The walk ADR 0256 and rule `project.remote-callers-are-denied-by-default` name as their
/// proof: every route, page, directory, MCP method, tool and resource a caller could name,
/// derived from the registry, the web topology, the UI's screens and panels, the Cockpit's
/// navigation and the MCP surface, never typed here, asked as a stranger, as a holder of the
/// token and as this machine.
#[cfg(test)]
mod walk;
