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
    /// The policy from [`TOKEN_ENV`]: unset or empty is no token, and a value shorter than
    /// [`MIN_TOKEN_BYTES`] is an error, so a typo cannot open a weak door. With
    /// [`BEHIND_PROXY_ENV`] set to `1`, no peer is taken for this machine: the operator of a
    /// proxy on this machine that strips the forwarding headers says so there.
    pub fn from_env() -> Result<Self, String> {
        let value = std::env::var(TOKEN_ENV).ok();
        let access = Self::with_token(value.as_deref())?;
        Ok(
            match std::env::var(BEHIND_PROXY_ENV).as_deref().map(str::trim) {
                Ok("1") => access.behind_proxy(),
                _ => access,
            },
        )
    }

    /// The policy for `token`, with the same rules as [`Access::from_env`].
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

    /// Whether a token is configured.
    pub fn configured(&self) -> bool {
        self.token.is_some()
    }

    /// Whether `req` presents the configured token as `Authorization: Bearer <token>`.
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
