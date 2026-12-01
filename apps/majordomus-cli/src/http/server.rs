//! The socket: bind, read requests, hand them to the router, write responses. Loopback by
//! default; the bound address is reported so that a caller who asked for port 0, or whose
//! port was taken, learns the one in use. A bound socket is accepted by a few worker
//! threads, and each request is answered on a thread of its own up to a bound, so a slow
//! request queues nothing behind it — not even the probe a client sends before it would
//! take the lease over — and the owner's stdio session never waits on HTTP. Stopping is cooperative: every
//! worker is unblocked and joined, and an in-flight response is finished first. A stopped
//! server refuses the next connection: `stop` returns after the listening socket is closed. A connection
//! that reads no request within the declared deadline is closed ([`super::deadline`]), and a
//! request that finds every handler busy is refused rather than answered on a worker.

use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use tiny_http::{Header, Response as HttpResponse, Server};

use crate::error::{Error, Result};

use super::deadline::Watch;
use super::Router;

/// The largest request body accepted.
pub const MAX_BODY_BYTES: usize = 1024 * 1024;

/// How many threads accept requests on one socket. They only accept: each request is answered
/// on a thread of its own (up to [`MAX_HANDLERS`]), so a worker is free again at once and a
/// lease probe is answered while tool calls run (I2126).
pub const WORKERS: usize = 4;

/// How many requests are answered at once. A bound, so that a flood costs a fixed number of
/// threads; far above what clients of one checkout send, so that a few slow tool calls never
/// hold the probe up. Past it a request is answered 503, except the probe (`GET /`), which a
/// worker answers itself: it is cheap, and it is what decides whether this server keeps its
/// lease (I2156).
pub const MAX_HANDLERS: usize = 64;

/// Requests being answered right now, on threads of their own.
static HANDLERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// When this process last answered a request, in milliseconds since this process started;
/// zero before the first. Read by the idle timer, so that a person reading the Cockpit or a
/// client calling the REST API keeps the server they are using (I2131).
static LAST_REQUEST_MS: AtomicU64 = AtomicU64::new(0);

/// Live `/events` channels open right now: a person watching an execution is using the server
/// for as long as the socket stays open, whether or not they send anything.
static OPEN_CHANNELS: AtomicUsize = AtomicUsize::new(0);

fn epoch() -> std::time::Instant {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    *START.get_or_init(std::time::Instant::now)
}

fn note_request() {
    let ms = epoch().elapsed().as_millis() as u64;
    LAST_REQUEST_MS.store(ms.max(1), Ordering::Relaxed);
}

/// How many live `/events` channels are open right now.
///
/// ```
/// // a process that opened no channel holds none
/// assert_eq!(majordomus_cli::http::server::open_channels(), 0);
/// ```
pub fn open_channels() -> usize {
    OPEN_CHANNELS.load(Ordering::Relaxed)
}

/// Whether this process was used over HTTP within the last `window`: a request a client sent
/// answered in it (machine traffic is not counted: [`crate::idle::counts_as_use`]), or a live
/// channel open now. The idle timer asks this beside the MCP sessions.
///
/// ```
/// use std::time::Duration;
/// use majordomus_cli::http::server::used_within;
/// // a process that has answered nothing over HTTP and holds no channel has not been used
/// assert!(!used_within(Duration::from_secs(60)));
/// ```
pub fn used_within(window: std::time::Duration) -> bool {
    if OPEN_CHANNELS.load(Ordering::Relaxed) > 0 {
        return true;
    }
    let last = LAST_REQUEST_MS.load(Ordering::Relaxed);
    last != 0 && epoch().elapsed().as_millis() as u64 <= last + window.as_millis() as u64
}

/// A socket that is bound and not yet served.
pub struct Bound {
    server: Arc<Server>,
    address: String,
}

/// How long a listener already on a port is given to accept a connection, and then, for
/// the whole exchange rather than for each read, to say what it is, before it is described
/// without its own words. A holder that streams, trickles or keeps the connection open
/// cannot hold a bind longer than the two together.
const HOLDER_CONNECT: std::time::Duration = std::time::Duration::from_millis(500);
const HOLDER_ANSWER: std::time::Duration = std::time::Duration::from_secs(1);

/// The most of a holder's reply that is read: its index is a few hundred bytes, and a
/// listener that sends more is described by its status line alone.
const HOLDER_REPLY_BYTES: usize = 64 * 1024;

/// Whether a socket bound on `host` would also be what a loopback caller reaches: the
/// wildcard addresses, the loopback ones, and a name that resolves to one of them, such as
/// `localhost`. An address of another interface, a name that resolves only to such
/// addresses, and a name that does not resolve leave loopback callers to whoever holds
/// loopback, so nothing is asked about it.
///
/// ```
/// use majordomus_cli::http::server::reaches_loopback;
/// assert!(reaches_loopback("0.0.0.0"));
/// assert!(reaches_loopback("::"));
/// assert!(reaches_loopback("[::1]"));
/// assert!(reaches_loopback("127.0.0.1"));
/// assert!(reaches_loopback("localhost"));
/// assert!(!reaches_loopback("192.0.2.1"));
/// assert!(!reaches_loopback("no-such-host.invalid"));
/// ```
pub fn reaches_loopback(host: &str) -> bool {
    use std::net::ToSocketAddrs;
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let serves_loopback = |ip: std::net::IpAddr| ip.is_unspecified() || ip.is_loopback();
    match bare.parse::<std::net::IpAddr>() {
        Ok(ip) => serves_loopback(ip),
        Err(_) => (bare, 0)
            .to_socket_addrs()
            .is_ok_and(|mut addrs| addrs.any(|a| serves_loopback(a.ip()))),
    }
}

/// What a listener already on a port turned out to be (I4890).
///
/// ```
/// use majordomus_cli::http::server::{probe_listener, HolderKind};
/// // a listener that accepts and never answers is silent
/// let quiet = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
/// let url = format!("http://{}", quiet.local_addr().unwrap());
/// assert_eq!(probe_listener(&url).unwrap().kind, HolderKind::Silent);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HolderKind {
    /// A Majordomus server, by what its index says it serves.
    Majordomus {
        /// The version it answers with.
        version: String,
        /// The repository's name.
        repository: String,
        /// The checkout's identity, the `repository_id` of its index.
        repository_id: String,
    },
    /// An HTTP listener that is not a Majordomus server, by the status it gave `GET /`.
    OtherHttp {
        /// The status code of its reply.
        status: u16,
    },
    /// A listener that accepted the connection and then answered with something that is
    /// not HTTP, closed it, or failed it; the words say which.
    NotHttp {
        /// What it did.
        did: String,
    },
    /// A listener that accepted the connection and said nothing within the bound.
    Silent,
}

/// Who already listens at an address, and what it is (I4890).
///
/// ```
/// use majordomus_cli::http::server::{Holder, HolderKind};
/// let h = Holder { address: "127.0.0.1:8741".into(), kind: HolderKind::OtherHttp { status: 404 } };
/// assert_eq!(h.to_string(), "127.0.0.1:8741 is held by a listener that is not a Majordomus server (HTTP 404 to GET /)");
/// assert_eq!(h.repository_id(), None);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    /// `host:port` as asked.
    pub address: String,
    /// What answered there.
    pub kind: HolderKind,
}

impl Holder {
    /// The checkout a Majordomus holder serves, `None` for any other listener.
    ///
    /// ```
    /// use majordomus_cli::http::server::{Holder, HolderKind};
    /// let ours = Holder { address: "127.0.0.1:8741".into(), kind: HolderKind::Majordomus {
    ///     version: "1.4.0".into(), repository: "r".into(), repository_id: "c0de".into() } };
    /// assert_eq!(ours.repository_id(), Some("c0de"));
    /// let other = Holder { kind: HolderKind::Silent, ..ours };
    /// assert_eq!(other.repository_id(), None);
    /// ```
    pub fn repository_id(&self) -> Option<&str> {
        match &self.kind {
            HolderKind::Majordomus { repository_id, .. } => Some(repository_id),
            _ => None,
        }
    }
}

impl std::fmt::Display for Holder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} is held by ", self.address)?;
        match &self.kind {
            HolderKind::Majordomus {
                version,
                repository,
                repository_id,
            } => write!(
                f,
                "the Majordomus {version} server of repository {repository} ({repository_id})"
            ),
            HolderKind::OtherHttp { status } => write!(
                f,
                "a listener that is not a Majordomus server (HTTP {status} to GET /)"
            ),
            HolderKind::NotHttp { did } => write!(f, "a listener that {did}"),
            HolderKind::Silent => write!(
                f,
                "a listener that does not answer HTTP within {} ms",
                HOLDER_ANSWER.as_millis()
            ),
        }
    }
}

/// Who listens at `url` (`http://host:port`), or `None` when nothing accepts a connection
/// there (I4890). Bounded as a whole: half a second to accept, then one second for the
/// request and the entire reply, however the holder sends it.
///
/// ```
/// use majordomus_cli::http::server::probe_listener;
/// // nothing listens on port 1 of the loopback address, and an address that is not one
/// // names no listener
/// assert_eq!(probe_listener("http://127.0.0.1:1"), None);
/// assert_eq!(probe_listener("http://"), None);
/// ```
pub fn probe_listener(url: &str) -> Option<Holder> {
    use std::net::ToSocketAddrs;
    let address = url.strip_prefix("http://").unwrap_or(url);
    let socket = address.to_socket_addrs().ok()?.next()?;
    let stream = std::net::TcpStream::connect_timeout(&socket, HOLDER_CONNECT).ok()?;
    let kind = match ask_index(stream, address) {
        Ok((status, body)) => {
            let index: serde_json::Value =
                serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
            if index["name"] == "majordomus" {
                let field = |key: &str| index[key].as_str().unwrap_or("unknown").to_string();
                HolderKind::Majordomus {
                    version: field("version"),
                    repository: field("repository"),
                    repository_id: field("repository_id"),
                }
            } else {
                HolderKind::OtherHttp { status }
            }
        }
        Err(kind) => kind,
    };
    Some(Holder {
        address: address.to_string(),
        kind,
    })
}

/// [`probe_listener`] in words, the form a log line or a reason carries.
///
/// ```
/// use majordomus_cli::http::server::describe_listener;
/// assert_eq!(describe_listener("http://127.0.0.1:1"), None);
/// ```
pub fn describe_listener(url: &str) -> Option<String> {
    probe_listener(url).map(|h| h.to_string())
}

/// Send `GET /` marked as a probe, so that asking who holds a port does not keep that server
/// alive, and read the reply until it is whole, the holder closes, or the deadline passes.
/// The status and the body when a status line arrived; otherwise what the holder did.
fn ask_index(
    mut stream: std::net::TcpStream,
    address: &str,
) -> std::result::Result<(u16, String), HolderKind> {
    use std::io::{Read, Write};
    let deadline = std::time::Instant::now() + HOLDER_ANSWER;
    let left = || deadline.saturating_duration_since(std::time::Instant::now());
    let failed = |e: std::io::Error| HolderKind::NotHttp {
        did: format!("accepts a connection and then fails it ({e})"),
    };
    stream
        .set_write_timeout(Some(HOLDER_ANSWER))
        .map_err(failed)?;
    write!(
        stream,
        "GET / HTTP/1.1\r\nHost: {address}\r\n{}: 1\r\nConnection: close\r\n\r\n",
        crate::idle::PROBE_HEADER
    )
    .map_err(failed)?;
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut timed_out = false;
    loop {
        let wait = left();
        if wait.is_zero() {
            timed_out = true;
            break;
        }
        if reply_is_whole(&raw) || raw.len() >= HOLDER_REPLY_BYTES {
            break;
        }
        stream.set_read_timeout(Some(wait)).map_err(failed)?;
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                timed_out = true;
                break;
            }
            Err(e) => {
                if raw.is_empty() {
                    return Err(failed(e));
                }
                break;
            }
        }
    }
    if raw.is_empty() {
        return Err(if timed_out {
            HolderKind::Silent
        } else {
            HolderKind::NotHttp {
                did: "accepts a connection and closes it without answering".into(),
            }
        });
    }
    let text = String::from_utf8_lossy(&raw);
    let status = text
        .strip_prefix("HTTP/")
        .and_then(|rest| rest.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| HolderKind::NotHttp {
            did: "answers with something that is not HTTP".into(),
        })?;
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
        .unwrap_or_default();
    Ok((status, body))
}

/// Whether `raw` holds a reply's head and as many body bytes as its `Content-Length` says,
/// so that a holder keeping the connection open after a whole reply is not waited for.
fn reply_is_whole(raw: &[u8]) -> bool {
    let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return false;
    };
    let head = String::from_utf8_lossy(&raw[..end]);
    head.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .is_some_and(|length| raw.len() >= end + 4 + length)
}

/// Who already listens on the loopback address of `port`: [`probe_listener`] of
/// `127.0.0.1:<port>`, the address every local client of a checkout's server calls, and of
/// `[::1]:<port>` when nothing answers on the first.
///
/// ```
/// use majordomus_cli::http::server::loopback_holder;
/// // nothing listens on port 1 of the loopback address
/// assert_eq!(loopback_holder(1), None);
/// ```
pub fn loopback_holder(port: u16) -> Option<Holder> {
    probe_listener(&format!("http://127.0.0.1:{port}"))
        .or_else(|| probe_listener(&format!("http://[::1]:{port}")))
}

/// Bind `host:port`; `0` picks a free port. The error names the address when it fails.
///
/// A port whose loopback address another listener already answers is taken, even when the
/// kernel would bind it (I4890). macOS binds `0.0.0.0:8741` beside another process's
/// `127.0.0.1:8741` without an error, and from then on every loopback caller (the browser,
/// the CLI, the MCP clients) reaches the other listener, which on 2026-11-30 was another
/// repository's server answering for this one. So the loopback address is asked first, and
/// the error says who holds it.
pub fn bind(host: &str, port: u16) -> Result<Bound> {
    if port != 0 && reaches_loopback(host) {
        if let Some(holder) = loopback_holder(port) {
            return Err(Error::Http {
                reason: format!(
                    "cannot bind {host}:{port}: {holder}, and a loopback caller of port {port} \
                     would reach it rather than this server"
                ),
            });
        }
    }
    let server = Arc::new(Server::http((host, port)).map_err(|e| Error::Http {
        reason: format!("cannot bind {host}:{port}: {e}"),
    })?);
    let address = server
        .server_addr()
        .to_ip()
        .map(|a| a.to_string())
        .unwrap_or_else(|| format!("{host}:{port}"));
    if address
        .parse::<std::net::SocketAddr>()
        .is_ok_and(|a| !a.ip().is_loopback())
    {
        tracing::warn!(
            address = %address,
            "bound to {address}, which is not a loopback address: every host that can reach this interface can read this repository's AI layer, its diagnostics and its peers, unencrypted; it can change nothing but through a signed mesh message (ADR 0126); bind 127.0.0.1 unless that is intended"
        );
    }
    Ok(Bound { server, address })
}

/// Bind the address a deployment object declared. The accidental-bind warning does not
/// fire here and is not suppressed either: it asks "did you mean this", and `source` is the
/// answer — the canonical object that said so, named in the log so the operator can read
/// which file decided the address. A hosted process that bound loopback would be
/// unreachable inside its own machine, which is why this path exists at all.
///
/// The loopback check of [`bind`] (I4890) is not made here, on purpose: the declared
/// address is the contract, a fallback port would break it, and a deployment's host runs no
/// second repository's development server whose loopback port it could shadow.
pub fn bind_declared(host: &str, port: u16, source: &str) -> Result<Bound> {
    let server = Arc::new(Server::http((host, port)).map_err(|e| Error::Http {
        reason: format!("cannot bind {host}:{port}: {e}"),
    })?);
    let address = server
        .server_addr()
        .to_ip()
        .map(|a| a.to_string())
        .unwrap_or_else(|| format!("{host}:{port}"));
    tracing::info!(
        address = %address,
        source = %source,
        "bound {address}, the address {source} declares; this repository's AI layer is readable by every host that can reach this interface, which is what a deployment means"
    );
    Ok(Bound { server, address })
}

/// Bind `host:port`, and when that port is taken bind a free one instead, saying so on
/// stderr. For a server whose port is a convenience rather than a contract.
pub fn bind_or_fallback(host: &str, port: u16) -> Result<Bound> {
    match bind(host, port) {
        Ok(b) => Ok(b),
        Err(e) if port != 0 => {
            tracing::warn!("{e}; taking a free port instead");
            bind(host, 0)
        }
        Err(e) => Err(e),
    }
}

impl Bound {
    /// `host:port` as bound.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// `http://host:port`.
    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Start [`WORKERS`] threads answering requests through `router`, and the sweeper that
    /// holds their connections to the declared read deadline.
    pub fn start(self, router: Router) -> Running {
        let stopping = Arc::new(AtomicBool::new(false));
        let local = self
            .address
            .parse()
            .unwrap_or(std::net::SocketAddr::from(([0, 0, 0, 0], 0)));
        let watch = Arc::new(Watch::new(local, crate::lease::timings().read_deadline));
        let mut threads: Vec<JoinHandle<()>> = (0..WORKERS)
            .map(|n| {
                let server = Arc::clone(&self.server);
                let router = router.clone();
                let stopping = Arc::clone(&stopping);
                let watch = Arc::clone(&watch);
                std::thread::Builder::new()
                    .name(format!("http-{n}"))
                    .spawn(move || worker(&server, &router, &watch, &stopping))
                    .expect("spawn an http worker")
            })
            .collect();
        let sweeper = {
            let stopping = Arc::clone(&stopping);
            std::thread::Builder::new()
                .name("http-deadline".into())
                .spawn(move || watch.run(&stopping))
                .expect("spawn the http deadline sweeper")
        };
        threads.push(sweeper);
        Running {
            server: self.server,
            address: self.address,
            stopping,
            threads,
        }
    }
}

/// A served socket.
pub struct Running {
    server: Arc<Server>,
    address: String,
    stopping: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Running {
    /// `host:port` as bound.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// `http://host:port`.
    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Unblock every worker and wait for it; an in-flight response is finished first. When
    /// this returns the address refuses a connection: the next caller learns that nothing was
    /// sent, not that an answer was lost.
    pub fn stop(self) {
        self.stopping.store(true, Ordering::SeqCst);
        // one more than there are workers is harmless; the sweeper reads `stopping` itself
        for _ in &self.threads {
            self.server.unblock();
        }
        for t in self.threads {
            let _ = t.join();
        }
        // the requests already handed off are answered before the process goes on to stop,
        // within a bound: a handler stuck forever does not hold the stop forever
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while HANDLERS.load(Ordering::SeqCst) > 0 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        drop(self.server);
        closed(&self.address);
        tracing::info!(address = %self.address, "http stopped");
    }
}

/// How long [`Running::stop`] waits for the listening socket to close.
const CLOSE_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// Wait until `address` refuses a connection, within [`CLOSE_GRACE`].
///
/// Dropping the server only asks its accept thread to end: the listening socket is closed by
/// that thread, some time after the drop returns. Until then the kernel still completes a
/// connection nobody will read, and the caller is reset after it has sent its request, so it
/// cannot tell whether the request ran. A stopped server is one that refuses, and `stop`
/// returns only when this one does. Another process bound to the same port keeps answering;
/// the bound is what ends the wait then.
fn closed(address: &str) {
    let Ok(address) = address.parse::<std::net::SocketAddr>() else {
        return;
    };
    let deadline = std::time::Instant::now() + CLOSE_GRACE;
    let attempt = std::time::Duration::from_millis(100);
    while std::time::Instant::now() < deadline {
        if std::net::TcpStream::connect_timeout(&address, attempt).is_err() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    tracing::warn!(%address, "the listening socket still accepts after the server stopped");
}

fn worker(server: &Server, router: &Router, watch: &Arc<Watch>, stopping: &AtomicBool) {
    loop {
        match server.recv() {
            Ok(request) => hand_off(router, watch, request),
            Err(_) if stopping.load(Ordering::SeqCst) => break,
            Err(e) => tracing::warn!("accepting a connection failed: {e}"),
        }
    }
}

/// Answer `request` on a thread of its own while fewer than [`MAX_HANDLERS`] are, so that the
/// worker accepts the next request at once. Past the bound the probe is answered here and
/// anything else is refused 503: a worker that read a slow body itself would be held by it.
fn hand_off(router: &Router, watch: &Arc<Watch>, request: tiny_http::Request) {
    if HANDLERS.fetch_add(1, Ordering::SeqCst) >= MAX_HANDLERS {
        HANDLERS.fetch_sub(1, Ordering::SeqCst);
        let probe = matches!(
            request.method(),
            tiny_http::Method::Get | tiny_http::Method::Head
        ) && request.url() == "/";
        if probe {
            answer(router, watch, request);
        } else {
            super::deadline::refused();
            watch.stop_reading(request.remote_addr());
            let busy = super::router::Response::error(
                503,
                "busy",
                &format!("{MAX_HANDLERS} requests are being answered; ask again"),
            )
            .with_header("Retry-After", "1");
            respond(request, busy, false);
        }
        return;
    }
    let router = router.clone();
    let watch = Arc::clone(watch);
    let spawned = std::thread::Builder::new()
        .name("http-request".into())
        .spawn(move || {
            answer(&router, &watch, request);
            HANDLERS.fetch_sub(1, Ordering::SeqCst);
        });
    released_unless_spawned(spawned, &HANDLERS);
}

/// A request whose thread could not be spawned went with the closure, and the client sees its
/// connection close: give back the slot it took in `handlers`, and say so.
fn released_unless_spawned(spawned: std::io::Result<JoinHandle<()>>, handlers: &AtomicUsize) {
    if let Err(e) = spawned {
        handlers.fetch_sub(1, Ordering::SeqCst);
        tracing::warn!("a request could not be given a thread: {e}");
    }
}

fn answer(router: &Router, watch: &Watch, request: tiny_http::Request) {
    // another Majordomus process keeping the machine's servers in touch — a mesh link, a
    // probe, a sibling's board gather — is not somebody using this one (I4007)
    let probe = request
        .headers()
        .iter()
        .any(|h| h.field.equiv(crate::idle::PROBE_HEADER));
    if crate::idle::counts_as_use(&request.method().to_string(), request.url(), probe) {
        note_request();
    }
    let peer = request.remote_addr().copied();
    watch.reading(peer.as_ref());
    if let Some(request) = upgrade(router, watch, request) {
        answer_http(router, watch, request);
    }
    watch.answered(peer.as_ref());
}

/// Hand the socket to the live channel when the request asks for it, on a thread of its
/// own so the worker goes back to answering requests.
///
/// Returns the request when it was not an upgrade, and nothing when the socket has been
/// given away. This is the one thing the router cannot do for itself: `tiny_http` yields
/// the stream only by consuming the request.
fn upgrade(
    router: &Router,
    watch: &Watch,
    request: tiny_http::Request,
) -> Option<tiny_http::Request> {
    let headers: Vec<(String, String)> = request
        .headers()
        .iter()
        .map(|h| (h.field.as_str().to_string(), h.value.as_str().to_string()))
        .collect();
    let probe =
        super::Request::parse_target(&request.method().to_string(), request.url(), Vec::new())
            .with_headers(headers)
            .with_remote(request.remote_addr().map(|a| a.ip()));
    let accepted = match router.websocket(&probe) {
        None => return Some(request),
        Some(Ok(accepted)) => accepted,
        Some(Err(response)) => {
            watch.busy(request.remote_addr());
            respond(request, response, false);
            return None;
        }
    };
    // a live channel is never closed by the read deadline: it waits by design
    watch.live(request.remote_addr());
    // and it ends when its client hangs up, not at its next write: an open channel keeps the
    // server in use, so a closed one must stop counting within the idle timer's tick (I2131)
    let hung_up = watch.hung_up(request.remote_addr());
    let key = accepted.accept.clone();
    let response = HttpResponse::empty(101).with_header(
        Header::from_bytes("Sec-WebSocket-Accept", key.as_bytes())
            .expect("the accept value is header-safe"),
    );
    let socket = request.upgrade("websocket", response);
    let spawned = std::thread::Builder::new()
        .name("events".into())
        .spawn(move || {
            OPEN_CHANNELS.fetch_add(1, Ordering::Relaxed);
            accepted.serve_until(Box::new(socket), hung_up);
            OPEN_CHANNELS.fetch_sub(1, Ordering::Relaxed);
            note_request();
        });
    if let Err(e) = spawned {
        tracing::warn!("a live channel could not be started: {e}");
    }
    None
}

fn answer_http(router: &Router, watch: &Watch, mut request: tiny_http::Request) {
    let method = request.method().to_string();
    let head = method == "HEAD";
    let method = if head { "GET".to_string() } else { method };
    let target = request.url().to_string();
    let remote = request.remote_addr().map(|a| a.ip());
    let headers: Vec<(String, String)> = request
        .headers()
        .iter()
        .map(|h| (h.field.as_str().to_string(), h.value.as_str().to_string()))
        .collect();
    let mut body = Vec::new();
    if let Err(e) = request
        .as_reader()
        .take(MAX_BODY_BYTES as u64 + 1)
        .read_to_end(&mut body)
    {
        tracing::warn!("cannot read a request body: {e}");
        return;
    }
    if !watch.busy(request.remote_addr()) {
        // the deadline closed the connection under the body: what was read is short
        return;
    }
    let response = if body.len() > MAX_BODY_BYTES {
        // the rest of the body is never read, and dropping the request would read it
        watch.stop_reading(request.remote_addr());
        super::router::Response::error(
            413,
            "too_large",
            &format!("the body is over {MAX_BODY_BYTES} bytes"),
        )
    } else {
        router.handle(
            &super::Request::parse_target(&method, &target, body)
                .with_headers(headers)
                .with_remote(remote),
        )
    };
    // the target carries the query string, where a careless client puts a token
    tracing::debug!(
        method = %method,
        target = %crate::redaction::redact_secrets(&target).text,
        status = response.status,
        "response"
    );
    respond(request, response, head);
}

/// Write one response and let the client go.
fn respond(request: tiny_http::Request, response: super::router::Response, head: bool) {
    // always Content-Length, never chunked: one less thing a small client must decode;
    // a HEAD gets the GET's headers and no body
    let (body, length) = wire_body(&response, head);
    let mut out = HttpResponse::new(
        response.status.into(),
        Vec::new(),
        std::io::Cursor::new(body),
        Some(length),
        None,
    )
    .with_chunked_threshold(usize::MAX)
    .with_status_code(response.status)
    .with_header(Header::from_bytes("Content-Type", response.content_type).expect("static header"));
    // `no-store` is right for an answer derived from a repository that a person is editing;
    // a response that named its own caching (a Cockpit asset whose URL carries its digest)
    // keeps what it said
    if !response
        .headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("cache-control"))
    {
        out.add_header(Header::from_bytes("Cache-Control", "no-store").expect("static header"));
    }
    for (name, value) in &response.headers {
        // the length is the server's to write, and `wire_body` has already read it
        if name.eq_ignore_ascii_case("content-length") {
            continue;
        }
        if let Ok(h) = Header::from_bytes(name.as_bytes(), value.as_bytes()) {
            out.add_header(h);
        }
    }
    if let Err(e) = request.respond(out) {
        tracing::debug!("client went away before the response was written: {e}");
    }
}

/// The bytes to write and the `Content-Length` to announce. A HEAD writes nothing. A
/// `304 Not Modified` writes nothing either, and announces the length its producer names in
/// a `Content-Length` header — the 200's, the only value RFC 9110 section 8.6 allows a 304
/// to carry — or none of its own, an empty body's 0.
fn wire_body(response: &super::router::Response, head: bool) -> (Vec<u8>, usize) {
    if response.status == 304 {
        let named = response
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, value)| value.trim().parse().ok());
        return (Vec::new(), named.unwrap_or(0));
    }
    let body: Vec<u8> = if head {
        Vec::new()
    } else {
        response.body.as_bytes().to_vec()
    };
    let length = body.len();
    (body, length)
}

/// Is stdin a pipe or a socket, as when a parent process spawned us and holds the other end?
/// Asked of descriptor 0 itself (`fstat`), never of the path `/dev/stdin`: the path
/// resolves through `/dev/fd`, which some harnesses (a coverage runner, a sandbox) do not
/// expose, and a wrong "no" here sends `serve` into the run-forever branch while its
/// parent waits for it to end.
#[cfg(unix)]
pub fn stdin_is_a_pipe() -> bool {
    use std::os::fd::FromRawFd;
    use std::os::unix::fs::FileTypeExt;
    // SAFETY: descriptor 0 is the process's stdin for the process's lifetime; ManuallyDrop
    // keeps this `File` from closing it.
    let stdin = std::mem::ManuallyDrop::new(unsafe { std::fs::File::from_raw_fd(0) });
    stdin
        .metadata()
        .map(|m| m.file_type().is_fifo() || m.file_type().is_socket())
        .unwrap_or(false)
}

/// Is stdin a pipe or a socket? Not known on this platform.
#[cfg(not(unix))]
pub fn stdin_is_a_pipe() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A listener of another process on `127.0.0.1:<port>`, answering every request with
    /// `status` and `body`, as another repository's server would.
    fn foreign_listener(status: u16, body: &'static str) -> u16 {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        port
    }

    /// I4890: on macOS a wildcard bind succeeds beside another process's loopback bind of the
    /// same port, and every loopback caller then reaches the other process. The port is
    /// taken, the error names the repository whose server holds it, and the fallback binds
    /// another port. Before the fix `bind("0.0.0.0", port)` succeeded here on macOS (and on
    /// Linux failed without naming the holder).
    #[test]
    fn a_port_another_repositorys_server_holds_on_loopback_is_taken() {
        let port = foreign_listener(
            200,
            r#"{"name":"majordomus","version":"1.2.0","repository":"another-repository","repository_id":"f0a2337d"}"#,
        );
        let err = match bind("0.0.0.0", port) {
            Err(e) => e.to_string(),
            Ok(b) => panic!(
                "bound {} beside another server's loopback port",
                b.address()
            ),
        };
        assert!(
            err.contains(&format!(
                "127.0.0.1:{port} is held by the Majordomus 1.2.0 server of repository \
                 another-repository (f0a2337d)"
            )),
            "{err}"
        );
        let fallback = bind_or_fallback("0.0.0.0", port).unwrap();
        assert_ne!(
            fallback.address().rsplit(':').next(),
            Some(port.to_string().as_str()),
            "the server took a port of its own rather than sitting behind the other one"
        );
    }

    #[test]
    fn a_listener_that_is_not_majordomus_is_described_by_what_it_did() {
        let port = foreign_listener(404, "not found");
        assert_eq!(
            loopback_holder(port).map(|h| h.to_string()),
            Some(format!(
                "127.0.0.1:{port} is held by a listener that is not a Majordomus server \
                 (HTTP 404 to GET /)"
            ))
        );
        // a listener that accepts and never answers
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = silent.local_addr().unwrap().port();
        let said = loopback_holder(port).unwrap().to_string();
        assert!(said.contains("does not answer HTTP within"), "{said}");
        // and an address of another interface is not asked about loopback at all
        assert!(!reaches_loopback("192.0.2.1"));
    }

    /// A holder that answers on its own terms: `serve` hands each accepted connection to
    /// `answer` on a thread of its own, as another process would.
    fn holder(answer: fn(std::net::TcpStream)) -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || answer(stream));
            }
        });
        port
    }

    /// Review of I4890: the probe's timeout bounded each read, and the reply was read to the
    /// end of the connection, so a holder that streams kept `bind` waiting without a bound.
    /// The whole exchange is bounded now, and what arrived is still described.
    #[test]
    fn a_holder_that_streams_cannot_hold_a_bind_past_the_probe_bound() {
        use std::io::{Read, Write};
        let port = holder(|mut s| {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n");
            while s.write_all(b"data: tick\n\n").is_ok() {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
        let started = std::time::Instant::now();
        let said = loopback_holder(port).expect("a holder").to_string();
        let took = started.elapsed();
        assert!(
            took < HOLDER_CONNECT + HOLDER_ANSWER + std::time::Duration::from_millis(500),
            "the probe took {took:?}"
        );
        assert!(
            said.ends_with(
                "is held by a listener that is not a Majordomus server (HTTP 200 to GET /)"
            ),
            "{said}"
        );
        let started = std::time::Instant::now();
        assert!(bind("127.0.0.1", port).is_err());
        assert!(
            started.elapsed()
                < HOLDER_CONNECT + HOLDER_ANSWER + std::time::Duration::from_millis(500)
        );
    }

    /// Review of I4890: a holder that sends a whole reply and keeps the connection open was
    /// described as one that does not answer. A whole reply is read by its length.
    #[test]
    fn a_keep_alive_holder_is_named_by_its_whole_reply() {
        use std::io::{Read, Write};
        let port = holder(|mut s| {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let body = r#"{"name":"majordomus","version":"1.3.0","repository":"kept-alive","repository_id":"0ac1"}"#;
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
                body.len()
            );
            std::thread::sleep(std::time::Duration::from_secs(5));
        });
        let started = std::time::Instant::now();
        let found = loopback_holder(port).expect("a holder");
        assert!(started.elapsed() < HOLDER_ANSWER, "it waited for the close");
        assert_eq!(found.repository_id(), Some("0ac1"));
        assert_eq!(
            found.to_string(),
            format!("127.0.0.1:{port} is held by the Majordomus 1.3.0 server of repository kept-alive (0ac1)")
        );
    }

    /// Review of I4890: every probe failure read as "does not answer HTTP". A holder that
    /// closes at once, and one that answers in another protocol, are said to be that.
    #[test]
    fn a_holder_is_described_by_what_it_did_with_the_probe() {
        use std::io::{Read, Write};
        // reads the request, so that its close is a close and not a reset
        let closes = holder(|mut s| {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
        });
        let said = loopback_holder(closes).expect("a holder");
        assert_eq!(
            said.kind,
            HolderKind::NotHttp {
                did: "accepts a connection and closes it without answering".into()
            },
            "{said}"
        );
        let speaks_other = holder(|mut s| {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"SSH-2.0-OpenSSH_9.9\r\n");
        });
        let said = loopback_holder(speaks_other).expect("a holder");
        assert_eq!(
            said.to_string(),
            format!("127.0.0.1:{speaks_other} is held by a listener that answers with something that is not HTTP")
        );
        assert_eq!(said.repository_id(), None);
    }

    /// Review of I4890: every host name counted as loopback, so a bind to a named interface
    /// was refused whenever anything held the loopback port. A name is asked about loopback
    /// only when it resolves there.
    #[test]
    fn only_a_name_that_resolves_to_loopback_is_checked_against_it() {
        assert!(reaches_loopback("localhost"));
        assert!(!reaches_loopback("no-such-host.invalid"));
        assert!(!reaches_loopback("[2001:db8::1]"));
        assert!(reaches_loopback("[::]"));
    }

    #[test]
    fn a_304_writes_no_body_and_announces_the_length_it_names() {
        use super::super::router::Response;
        let not_modified = Response::new(304, "text/css", "").with_header("Content-Length", "1234");
        assert_eq!(wire_body(&not_modified, false), (Vec::new(), 1234));
        let unnamed = Response::new(304, "text/css", "ignored");
        assert_eq!(wire_body(&unnamed, false), (Vec::new(), 0));
        let ok = Response::new(200, "text/css", "body{}");
        assert_eq!(wire_body(&ok, false), (b"body{}".to_vec(), 6));
        assert_eq!(
            wire_body(&ok, true),
            (Vec::new(), 0),
            "a HEAD writes nothing"
        );
    }

    #[test]
    fn a_request_that_could_not_be_given_a_thread_gives_back_its_slot() {
        let handlers = AtomicUsize::new(3);
        released_unless_spawned(Err(std::io::Error::other("no threads left")), &handlers);
        assert_eq!(handlers.load(Ordering::SeqCst), 2);
        let spawned = std::thread::Builder::new().spawn(|| {});
        released_unless_spawned(spawned, &handlers);
        assert_eq!(
            handlers.load(Ordering::SeqCst),
            2,
            "a request on its thread keeps its slot until it is answered"
        );
    }
}
