//! Who may reach this server from another host (I5155).
//!
//! A caller on this machine (loopback, or a request built in this process) is answered as
//! before, and so is a caller on this machine's local network: a peer in the private IPv4
//! ranges of RFC 1918, IPv4 link-local `169.254.0.0/16`, the IPv6 unique local range
//! `fc00::/7` or IPv6 link-local `fe80::/10` (owner decision 2026-12-19: "LAN allowed,
//! outside refused"). Such a caller is still another host's: it reads, and a capability that
//! refuses a remote caller (`admits_remote`) still refuses it.
//!
//! A caller beyond the local network is answered only when it presents the access token this
//! process was started with, as `Authorization: Bearer <token>`, or when it asks for one of
//! the few routes that must answer a stranger:
//!
//! - liveness and readiness, which a platform polls and which carry no repository data;
//! - the mesh routes whose input is a signed message the handler verifies against the
//!   declaration's trusted keys (`mesh.register`, `mesh.link.hello`, `mesh.link.sync`), so
//!   that machines still find and link to each other with no token at all.
//!
//! Everything else (the API, `/mcp`, the UI, the Cockpit, the generated directories, the
//! home page, OpenAPI and Swagger) is refused to it with 401. A process started with no token
//! therefore serves the internet nothing but those routes: the default is closed, and binding
//! `0.0.0.0` no longer hands the read surface to whoever can reach the port.
//!
//! The caller is judged by the socket's peer address and nothing it says about itself. A
//! forwarding header (`Forwarded`, `X-Forwarded-For`, `X-Real-IP`) never admits anyone: a
//! request that carries one came through a proxy, so whoever sent it is a stranger, however
//! local the proxy's own address and whatever address the header names.
//!
//! ```
//! use majordomus_cli::http::access::Access;
//! use majordomus_cli::http::Request;
//! let token = "t".repeat(32);
//! let access = Access::with_token(Some(&token)).unwrap();
//! let from = |peer: &str, headers: &[(&str, &str)]| {
//!     Request::parse_target("GET", "/ui/", vec![])
//!         .with_headers(headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect())
//!         .with_remote(Some(peer.parse().unwrap()))
//! };
//! // this machine and its LAN: no token
//! assert!(!access.stranger(&from("127.0.0.1", &[])));
//! assert!(!access.stranger(&from("192.168.1.20", &[])));
//! // beyond the LAN: the token, or 401
//! assert!(access.stranger(&from("203.0.113.9", &[])));
//! let bearer = format!("Bearer {token}");
//! assert!(!access.stranger(&from("203.0.113.9", &[("Authorization", bearer.as_str())])));
//! assert_eq!(access.refusal().status, 401);
//! // a header claiming the LAN admits nobody
//! assert!(access.stranger(&from("203.0.113.9", &[("X-Forwarded-For", "192.168.1.20")])));
//! assert!(access.stranger(&from("192.168.1.30", &[("X-Forwarded-For", "192.168.1.20")])));
//! ```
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

/// Set to `1` when this process is reached through a proxy on this machine or its network that
/// does not add a forwarding header: every caller is then a stranger, loopback and the local
/// network included.
pub const BEHIND_PROXY_ENV: &str = "MAJORDOMUS_HTTP_BEHIND_PROXY";

/// The shortest token accepted: 32 bytes, the size of `openssl rand -hex 16` and well
/// past what an online guess can reach.
pub const MIN_TOKEN_BYTES: usize = 32;

/// The capabilities a caller beyond the local network reaches without a token, besides those
/// whose input is signed: what a platform's health check polls.
pub const OPEN_CAPABILITIES: &[&str] = &["health.live", "health.ready"];

/// What the policy's `remote_callers.reads` declares a caller beyond the local network may
/// read (ADR 0256). A caller on the local network reads without a token whatever it declares
/// (owner decision 2026-12-19).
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
    /// Nothing but the health and the signed mesh routes, beyond the local network: the
    /// default.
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
    /// Whether a peer on loopback or the local network is the caller itself. False behind a
    /// platform's proxy, where every caller arrives from loopback or the proxy's private
    /// address and none of them is the caller.
    peer_is_caller: bool,
}

impl Default for Access {
    fn default() -> Self {
        Access {
            token: None,
            peer_is_caller: true,
        }
    }
}

/// Whether `ip` is this machine or on its local network, the peers the owner admits without
/// the access token (decision 2026-12-19): loopback, the private IPv4 ranges of RFC 1918
/// (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`), IPv4 link-local `169.254.0.0/16`, the
/// IPv6 unique local range `fc00::/7` and IPv6 link-local `fe80::/10`, in either family and in
/// the IPv4-mapped IPv6 form a dual-stack socket reports. The tailnet is not the LAN, on
/// either family: its IPv4 range (`100.64.0.0/10`, shared address space) is not private, and
/// its IPv6 prefix [`TAILNET_IPV6_PREFIX`] is cut out of `fc00::/7`, so one peer is never
/// admitted by one family and refused by the other. Every public address is not local either.
///
/// ```
/// use majordomus_cli::http::access::is_local_network;
/// let local = |a: &str| is_local_network(a.parse().unwrap());
/// for a in ["127.0.0.1", "::1", "10.1.2.3", "172.16.0.5", "172.31.255.254", "192.168.1.20",
///           "169.254.10.1", "fd12:3456::1", "fd00::1", "fdab::7", "fc00::1", "fe80::1",
///           "::ffff:192.168.1.20"] {
///     assert!(local(a), "{a}");
/// }
/// for a in ["203.0.113.9", "8.8.8.8", "172.32.0.1", "100.92.246.32", "2001:db8::1",
///           "fd7a:115c:a1e0::1", "fd7a:115c:a1e0:ab12::5", "0.0.0.0", "::",
///           "::ffff:203.0.113.9"] {
///     assert!(!local(a), "{a}");
/// }
/// ```
pub fn is_local_network(ip: std::net::IpAddr) -> bool {
    match ip.to_canonical() {
        std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback()
                || (v6.is_unique_local() && !on_the_tailnet(v6))
                || v6.is_unicast_link_local()
        }
    }
}

/// The first three segments of Tailscale's IPv6 prefix, `fd7a:115c:a1e0::/48`. It lies inside
/// the unique local range `fc00::/7`, and a tailnet peer is not on the LAN: it needs the token
/// on IPv6 as on IPv4 (`100.64.0.0/10`).
pub const TAILNET_IPV6_PREFIX: [u16; 3] = [0xfd7a, 0x115c, 0xa1e0];

/// Whether `v6` is in [`TAILNET_IPV6_PREFIX`].
fn on_the_tailnet(v6: std::net::Ipv6Addr) -> bool {
    v6.segments()[..3] == TAILNET_IPV6_PREFIX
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
            .field("peer_is_caller", &self.peer_is_caller)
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
                peer_is_caller: true,
            }),
        }
    }

    /// The same policy for a process behind a platform's proxy (a hosted deployment): no
    /// peer is taken for the caller, loopback and the local network included, since a
    /// platform's proxy reaches its process from a private address of its own.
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
        self.peer_is_caller = false;
        self
    }

    /// `req` as the gate must judge it: a request from a peer on loopback or the local
    /// network that came through a proxy (it carries a forwarding header), or that reached a
    /// process behind one, is a stranger's, and is returned with the unspecified address as
    /// its peer. `None` when the request is judged as it arrived: a request built in this
    /// process, one from a peer beyond the local network (already a stranger, whatever its
    /// headers say), or one from a local peer that is the caller itself.
    ///
    /// ```
    /// use majordomus_cli::http::access::Access;
    /// use majordomus_cli::http::Request;
    /// let from = |peer: &str, headers: Vec<(String, String)>| {
    ///     Request::parse_target("GET", "/", vec![])
    ///         .with_headers(headers)
    ///         .with_remote(Some(peer.parse().unwrap()))
    /// };
    /// let forwarded = vec![("X-Forwarded-For".to_string(), "192.168.1.20".to_string())];
    /// // a proxy on this machine or on the LAN forwarded it: a stranger's request
    /// assert!(Access::default().classify(&from("127.0.0.1", forwarded.clone())).unwrap().is_remote());
    /// assert!(Access::default().stranger(&from("10.0.0.5", forwarded.clone())));
    /// // this machine's own request, and a LAN peer's, are judged as they arrived
    /// assert!(Access::default().classify(&from("127.0.0.1", vec![])).is_none());
    /// assert!(Access::default().classify(&from("192.168.1.20", vec![])).is_none());
    /// // behind a platform's proxy nobody is the caller
    /// assert!(Access::default().behind_proxy().classify(&from("127.0.0.1", vec![])).unwrap().is_remote());
    /// assert!(Access::default().behind_proxy().stranger(&from("10.0.0.5", vec![])));
    /// // a request built in this process has no peer and stays this machine's
    /// assert!(Access::default().behind_proxy().classify(&Request::parse_target("GET", "/", vec![])).is_none());
    /// ```
    pub fn classify(&self, req: &Request) -> Option<Request> {
        let peer = req.remote?;
        if !is_local_network(peer) {
            return None;
        }
        let forwarded = FORWARDING_HEADERS.iter().any(|h| req.header(h).is_some());
        if self.peer_is_caller && !forwarded {
            return None;
        }
        Some(
            req.clone()
                .with_remote(Some(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))),
        )
    }

    /// Whether `req` comes from a stranger: a caller beyond this machine and its local network
    /// (judged by [`Access::classify`], so a forwarded request is one) that does not present
    /// the access token. A stranger reaches nothing but the health and the signed mesh routes.
    /// A request built in this process is never a stranger's.
    ///
    /// ```
    /// use majordomus_cli::http::access::Access;
    /// use majordomus_cli::http::Request;
    /// let from = |peer: &str| Request::parse_target("GET", "/ui/", vec![])
    ///     .with_remote(Some(peer.parse().unwrap()));
    /// assert!(!Access::default().stranger(&from("127.0.0.1")));
    /// assert!(!Access::default().stranger(&from("192.168.1.20")));
    /// assert!(Access::default().stranger(&from("203.0.113.9")));
    /// assert!(!Access::default().stranger(&Request::parse_target("GET", "/", vec![])));
    /// ```
    pub fn stranger(&self, req: &Request) -> bool {
        let judged = self.classify(req);
        let req = judged.as_ref().unwrap_or(req);
        let local = req.remote.is_none_or(is_local_network);
        !local && !self.authenticated(req)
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
            "this server answers a caller beyond its local network only with its access \
             token, sent as `Authorization: Bearer <token>`"
                .to_string()
        } else {
            format!(
                "this server answers a caller beyond its local network nothing but its health \
                 and the signed mesh routes: it was started without {TOKEN_ENV}"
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

/// The owner's decision of 2026-12-19, "LAN allowed, outside refused": a caller on loopback
/// or the local network reaches the server without a token, every other caller without it is
/// refused with 401, and the caller is judged by the socket's peer address alone.
#[cfg(test)]
mod tests {
    use super::{is_local_network, Access, FORWARDING_HEADERS, MIN_TOKEN_BYTES};
    use crate::http::Request;

    const PUBLIC: &[&str] = &[
        "203.0.113.9",
        "8.8.8.8",
        "172.32.0.1",
        "100.92.246.32",
        "2001:db8::1",
        "::ffff:203.0.113.9",
        // the tailnet, on both families: not the LAN (100.92.246.32 above)
        "fd7a:115c:a1e0::1",
        "fd7a:115c:a1e0:ab12::5",
    ];
    const LAN: &[&str] = &[
        "10.0.0.2",
        "172.16.0.5",
        "172.31.255.254",
        "192.168.1.20",
        "169.254.10.1",
        "fd00::1",
        "fdab::7",
        "fc00::1",
        "fe80::1",
        "::ffff:192.168.1.20",
    ];
    const LOOPBACK: &[&str] = &["127.0.0.1", "127.8.9.10", "::1", "::ffff:127.0.0.1"];

    fn from(peer: &str, headers: &[(&str, &str)]) -> Request {
        Request::parse_target("GET", "/api/v1/repository", Vec::new())
            .with_headers(
                headers
                    .iter()
                    .map(|(n, v)| (n.to_string(), v.to_string()))
                    .collect(),
            )
            .with_remote(Some(peer.parse().unwrap()))
    }

    fn token() -> String {
        "t".repeat(MIN_TOKEN_BYTES)
    }

    #[test]
    fn a_lan_address_passes_without_a_token() {
        for access in [
            Access::default(),
            Access::with_token(Some(&token())).unwrap(),
        ] {
            for peer in LAN {
                assert!(is_local_network(peer.parse().unwrap()), "{peer}");
                let req = from(peer, &[]);
                assert!(
                    access.classify(&req).is_none(),
                    "{peer} is judged as it came"
                );
                assert!(
                    !access.stranger(&req),
                    "{peer} reaches the server without a token"
                );
                // it is still another host's: the per-capability rule keeps refusing it writes
                assert!(req.is_remote(), "{peer} is not this machine");
            }
        }
    }

    #[test]
    fn a_public_address_is_refused_with_401() {
        let configured = Access::with_token(Some(&token())).unwrap();
        for access in [Access::default(), configured.clone()] {
            for peer in PUBLIC {
                assert!(!is_local_network(peer.parse().unwrap()), "{peer}");
                assert!(access.stranger(&from(peer, &[])), "{peer} without a token");
                let wrong = format!("Bearer {}", "x".repeat(MIN_TOKEN_BYTES));
                assert!(
                    access.stranger(&from(peer, &[("Authorization", wrong.as_str())])),
                    "{peer} with a wrong token"
                );
            }
            let refusal = access.refusal();
            assert_eq!(refusal.status, 401);
            assert!(refusal
                .headers
                .iter()
                .any(|(n, v)| n == "WWW-Authenticate" && v.starts_with("Bearer")));
        }
        // the token, and only the token, lets a public caller through
        let bearer = format!("Bearer {}", token());
        for peer in PUBLIC {
            assert!(
                !configured.stranger(&from(peer, &[("Authorization", bearer.as_str())])),
                "{peer}"
            );
            assert!(
                Access::default().stranger(&from(peer, &[("Authorization", bearer.as_str())])),
                "{peer}: no token configured, so none is accepted"
            );
        }
    }

    #[test]
    fn a_forwarded_header_claiming_a_lan_address_never_lets_a_public_peer_pass() {
        let access = Access::default();
        for &header in FORWARDING_HEADERS {
            for claimed in [
                "192.168.1.20",
                "10.0.0.2",
                "127.0.0.1",
                "fd00::1",
                "for=10.0.0.2",
            ] {
                for peer in PUBLIC {
                    let req = from(peer, &[(header, claimed)]);
                    assert!(
                        access.classify(&req).is_none(),
                        "{peer}: the header is not read"
                    );
                    assert!(access.stranger(&req), "{header}: {claimed} let {peer} pass");
                }
                // a proxy on this machine or the LAN forwarded it: the sender is a stranger too
                for peer in LOOPBACK.iter().chain(LAN) {
                    let req = from(peer, &[(header, claimed)]);
                    let judged = access
                        .classify(&req)
                        .expect("a forwarded request is judged");
                    assert!(judged.is_remote() && !is_local_network(judged.remote.unwrap()));
                    assert!(access.stranger(&req), "{header} through {peer}");
                }
            }
        }
    }

    #[test]
    fn loopback_passes_without_a_token() {
        for peer in LOOPBACK {
            let req = from(peer, &[]);
            assert!(!req.is_remote(), "{peer} is this machine");
            assert!(!Access::default().stranger(&req), "{peer}");
            // behind a platform's proxy no peer is the caller, loopback and the LAN included
            assert!(
                Access::default().behind_proxy().stranger(&req),
                "{peer} behind a proxy"
            );
        }
        for peer in LAN {
            assert!(
                Access::default().behind_proxy().stranger(&from(peer, &[])),
                "{peer}"
            );
        }
        // a request built in this process has no peer, and is this machine's
        let built = Request::parse_target("GET", "/", Vec::new());
        assert!(!Access::default().stranger(&built));
        assert!(!Access::default().behind_proxy().stranger(&built));
    }

    /// The token is never printed: the debug form of a policy says whether a token is set,
    /// never what it is, and says so for a policy without one too.
    #[test]
    fn the_debug_form_never_prints_the_token() {
        let set = format!("{:?}", Access::with_token(Some(&token())).unwrap());
        assert!(set.contains("<set>"), "{set}");
        assert!(!set.contains(&token()), "the token was printed: {set}");
        let unset = format!("{:?}", Access::default().behind_proxy());
        assert!(unset.contains("token: None"), "{unset}");
        assert!(unset.contains("peer_is_caller: false"), "{unset}");
    }

    /// Every arm of [`Access::with_token`]: a token too short to keep a guess out and one a
    /// header cannot carry are refused with what is wrong with them, and a good one, trimmed,
    /// admits its holder from beyond the local network.
    #[test]
    fn a_token_is_refused_short_or_unprintable_and_honoured_otherwise() {
        let short = Access::with_token(Some("short")).unwrap_err();
        assert!(short.contains("5 bytes; a token is at least 32"), "{short}");
        let accented = "\u{e9}".repeat(MIN_TOKEN_BYTES);
        let unprintable = Access::with_token(Some(&accented)).unwrap_err();
        assert!(unprintable.contains("not printable ASCII"), "{unprintable}");
        let spaced = format!("{} {}", "t".repeat(16), "t".repeat(16));
        let inner_space = Access::with_token(Some(&spaced)).unwrap_err();
        assert!(inner_space.contains("not printable ASCII"), "{inner_space}");
        let good = Access::with_token(Some(&format!("  {}\n", token()))).unwrap();
        assert!(good.configured());
        let bearer = format!("Bearer {}", token());
        assert!(!good.stranger(&from("203.0.113.9", &[("Authorization", bearer.as_str())])));
        let blank = Access::with_token(Some("   ")).unwrap();
        assert!(!blank.configured(), "a blank token is no token");
    }
}
