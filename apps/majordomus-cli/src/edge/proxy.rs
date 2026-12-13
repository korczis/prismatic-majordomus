//! The edge process (`serve --edge <policy>`): authenticate, hold to the exposure policy,
//! sign one context, send once, answer what came back — or say exactly how it was lost.
//!
//! The order of the checks is the order of what may be learnt from them. Liveness and
//! readiness answer anyone and carry no data of the origin. Then the bearer: a caller who
//! presents none learns nothing else, not even whether the path exists. Then the stage, the
//! path grammar and the route. Only then is the origin dialled, and a request that was never
//! written to it is `503 origin_unavailable`; a request that was written and whose answer did
//! not come back whole is `504 unknown_outcome` for a mutation and `502 origin_failed` for a
//! read, with the request id the origin journal holds it under. Nothing is ever retried.
//!
//! Headers the client may forge are never forwarded: `Authorization`, `Cookie`,
//! `Forwarded`, `X-Forwarded-*`, `X-Real-IP`, `X-Request-Id` and every `X-Majordomus-*`. The
//! edge writes `X-Forwarded-For` (the address its socket saw), `X-Request-Id` and the signed
//! context itself. `Host` and `Origin` pass unchanged, so the origin's own-origin check on its
//! live channel judges what the browser sent (I5180).

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tiny_http::{Header, Response as HttpResponse, Server, StatusCode};

use super::context::{Claims, Minter};
use super::policy::{streams, uncertain, Policy};
use crate::deploy::edge::{EdgeRoute, Stage};

/// The routes the edge answers itself, under a prefix of its own, so that the origin's own
/// `/api/v1/live` and `/api/v1/ready` stay reachable through a route that publishes them.
pub(crate) const LIVE: &str = "/edge/live";
pub(crate) const READY: &str = "/edge/ready";

/// The largest request body the edge forwards.
pub(crate) const MAX_BODY: usize = 1024 * 1024;

/// How many requests are forwarded at once; past it a request is refused `503 busy`.
pub(crate) const MAX_IN_FLIGHT: usize = 64;

/// How many threads accept connections.
const ACCEPTORS: usize = 4;

/// The minimum length of a principal's bearer, as I5155 holds the access token to.
pub(crate) const MIN_TOKEN_BYTES: usize = 32;

/// Request headers the edge never forwards: the client's credentials, what a proxy writes,
/// what only the edge may write, and the hop-by-hop ones.
const STRIPPED: [&str; 14] = [
    "authorization",
    "cookie",
    "forwarded",
    "x-real-ip",
    "connection",
    "keep-alive",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "content-length",
    "expect",
    "upgrade",
];

/// Response headers the edge does not copy back: hop-by-hop, and the ones it writes itself.
const NOT_RELAYED: [&str; 7] = [
    "connection",
    "upgrade",
    "keep-alive",
    "transfer-encoding",
    "content-length",
    "date",
    "server",
];

/// An edge: its policy, the principals' bearers and its signing key.
pub(crate) struct Edge {
    policy: Policy,
    tokens: Vec<(String, Vec<u8>)>,
    minter: Minter,
}

/// What the edge does with one request before any socket is opened.
#[derive(Debug, PartialEq)]
pub(crate) enum Decision {
    /// Its own health.
    Health(u16, serde_json::Value),
    /// A refusal: status, code, message.
    Refuse(u16, &'static str, String),
    /// Forward as `principal`, under `route`, to `target`.
    Forward {
        principal: String,
        route: EdgeRoute,
        target: String,
    },
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

impl Edge {
    /// The edge for `policy`, with each principal's bearer and the signing key read through
    /// `env`; a missing or weak credential stops the start.
    pub(crate) fn from_policy(
        policy: Policy,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Edge, String> {
        let mut tokens = Vec::new();
        for p in &policy.principals {
            let token = env(&p.token_env)
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .ok_or_else(|| format!("{} is not set: the bearer of '{}'", p.token_env, p.name))?;
            if token.len() < MIN_TOKEN_BYTES || !token.bytes().all(|b| b.is_ascii_graphic()) {
                return Err(format!(
                    "{} is not a bearer of at least {MIN_TOKEN_BYTES} printable bytes",
                    p.token_env
                ));
            }
            tokens.push((p.name.clone(), token.into_bytes()));
        }
        let seed = env(&policy.key_env)
            .ok_or_else(|| format!("{} is not set: the edge's signing seed", policy.key_env))?;
        let minter = Minter::from_seed_hex(&seed)?;
        Ok(Edge {
            policy,
            tokens,
            minter,
        })
    }

    /// The public key an origin trusts this edge by.
    pub(crate) fn public_key(&self) -> String {
        self.minter.public_hex()
    }

    fn health(&self, ready: bool) -> serde_json::Value {
        json!({
            "status": if ready { "ready" } else { "live" },
            "role": "edge",
            "edge": self.policy.id,
            "audience": self.policy.audience,
            "stage": self.policy.stage,
            "revision": self.policy.revision,
            "version": crate::VERSION,
            "commit": crate::COMMIT,
        })
    }

    /// Who presented a bearer this edge knows.
    fn principal(&self, headers: &[(String, String)]) -> Option<&str> {
        let presented = header(headers, "authorization")?
            .trim()
            .split_once(' ')
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))?
            .1
            .trim()
            .as_bytes();
        let mut found = None;
        // every token is compared, so the time taken does not say which one matched
        for (name, token) in &self.tokens {
            if super::constant_time_eq(presented, token) {
                found = Some(name.as_str());
            }
        }
        found
    }

    /// Decide one request.
    pub(crate) fn decide(
        &self,
        method: &str,
        raw_target: &str,
        headers: &[(String, String)],
    ) -> Decision {
        if method == "GET" && (raw_target == LIVE || raw_target == READY) {
            let withdrawn = self.policy.stage == Stage::Withdrawn;
            return match raw_target {
                LIVE => Decision::Health(200, self.health(false)),
                _ if withdrawn => Decision::Health(503, self.health(false)),
                _ => Decision::Health(200, self.health(true)),
            };
        }
        let Some(principal) = self.principal(headers) else {
            return Decision::Refuse(
                401,
                "unauthorized",
                "this edge forwards a request only with a principal's bearer, sent as `Authorization: Bearer <token>`".into(),
            );
        };
        if self.policy.stage == Stage::Withdrawn {
            return Decision::Refuse(
                503,
                "withdrawn",
                "this edge is withdrawn: it forwards nothing".into(),
            );
        }
        let target = match super::path::canonical(raw_target) {
            Ok(t) => t,
            Err(e) => return Decision::Refuse(400, "invalid_target", e),
        };
        let route = match self.policy.route(method, target.path) {
            Ok(r) => r.clone(),
            Err(true) => {
                return Decision::Refuse(
                    405,
                    "method_not_allowed",
                    format!("{method} {} is not published", target.path),
                )
            }
            Err(false) => {
                return Decision::Refuse(
                    404,
                    "not_exposed",
                    format!("{} is not published by this edge", target.path),
                )
            }
        };
        // the query as the origin will read it: decoded and encoded by the router's own code,
        // so the target the context covers is the target the origin rebuilds
        let target = crate::http::Request::parse_target(method, raw_target, Vec::new()).target();
        Decision::Forward {
            principal: principal.to_string(),
            route,
            target,
        }
    }

    /// The headers sent to the origin.
    pub(crate) fn outbound(
        &self,
        incoming: &[(String, String)],
        client: &str,
        request_id: &str,
        context: &str,
        upgrade: bool,
    ) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = incoming
            .iter()
            .filter(|(k, _)| {
                let k = k.to_ascii_lowercase();
                let hop = STRIPPED.contains(&k.as_str()) && !(upgrade && k == "upgrade");
                let keep_connection = upgrade && k == "connection";
                (keep_connection || !hop)
                    && !k.starts_with("x-forwarded-")
                    && !k.starts_with("x-majordomus-")
                    && k != "x-request-id"
                    && k != "proxy"
            })
            .cloned()
            .collect();
        if header(&out, "host").is_none() {
            out.push(("Host".into(), self.policy.origin.address.clone()));
        }
        out.push(("X-Forwarded-For".into(), client.to_string()));
        out.push((super::REQUEST_ID_HEADER.into(), request_id.to_string()));
        out.push((super::CONTEXT_HEADER.into(), context.to_string()));
        if !upgrade {
            out.push(("Connection".into(), "close".into()));
        }
        out
    }

    fn mint(&self, principal: &str, method: &str, target: &str, body: &[u8], id: &str) -> String {
        let now = super::now_ms();
        self.minter.mint(&Claims {
            v: super::context::VERSION,
            edge: self.policy.id.clone(),
            aud: self.policy.audience.clone(),
            principal: principal.to_string(),
            method: method.to_string(),
            target: target.to_string(),
            body_sha256: super::sha256(body),
            request_id: id.to_string(),
            iat: now,
            exp: now + self.policy.context_seconds * 1000,
        })
    }
}

/// A running edge: its address, and what stops it.
pub(crate) struct Running {
    pub(crate) address: String,
    server: Arc<Server>,
    stopping: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Running {
    /// Stop accepting, and wait for the acceptors.
    pub(crate) fn stop(self) {
        self.stopping.store(true, Ordering::SeqCst);
        for _ in &self.threads {
            self.server.unblock();
        }
        for t in self.threads {
            let _ = t.join();
        }
    }
}

/// Bind `host:port` and start answering through `edge`.
pub(crate) fn start(edge: Arc<Edge>, host: &str, port: u16) -> Result<Running, String> {
    let server = Arc::new(
        Server::http((host, port))
            .map_err(|e| format!("the edge cannot bind {host}:{port}: {e}"))?,
    );
    let address = server
        .server_addr()
        .to_ip()
        .map(|a| a.to_string())
        .unwrap_or_else(|| format!("{host}:{port}"));
    let in_flight = Arc::new(AtomicUsize::new(0));
    let stopping = Arc::new(AtomicBool::new(false));
    let threads = (0..ACCEPTORS)
        .map(|n| {
            let server = Arc::clone(&server);
            let edge = Arc::clone(&edge);
            let in_flight = Arc::clone(&in_flight);
            let stopping = Arc::clone(&stopping);
            std::thread::Builder::new()
                .name(format!("edge-{n}"))
                .spawn(move || loop {
                    match server.recv() {
                        Ok(request) => dispatch(&edge, &in_flight, request),
                        Err(_) if stopping.load(Ordering::SeqCst) => break,
                        Err(e) => tracing::warn!("the edge could not accept a connection: {e}"),
                    }
                })
                .expect("spawn an edge acceptor")
        })
        .collect();
    Ok(Running {
        address,
        server,
        stopping,
        threads,
    })
}

fn dispatch(edge: &Arc<Edge>, in_flight: &Arc<AtomicUsize>, request: tiny_http::Request) {
    if in_flight.fetch_add(1, Ordering::SeqCst) >= MAX_IN_FLIGHT {
        in_flight.fetch_sub(1, Ordering::SeqCst);
        let id = super::request_id();
        return refuse(
            request,
            503,
            "busy",
            "every forwarding slot is in use; ask again",
            &id,
        );
    }
    let edge = Arc::clone(edge);
    let counter = Arc::clone(in_flight);
    std::thread::Builder::new()
        .name("edge-request".into())
        .spawn(move || {
            handle(&edge, request);
            counter.fetch_sub(1, Ordering::SeqCst);
        })
        .expect("spawn an edge request thread");
}

fn http_header(name: &str, value: &str) -> Option<Header> {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

fn send(request: tiny_http::Request, status: u16, headers: Vec<Header>, body: Vec<u8>) {
    let length = body.len();
    let mut response = HttpResponse::new(
        StatusCode(status),
        headers,
        std::io::Cursor::new(body),
        Some(length),
        None,
    );
    response.add_header(http_header("Cache-Control", "no-store").expect("static header"));
    if let Err(e) = request.respond(response) {
        tracing::debug!("an edge client went away before its answer: {e}");
    }
}

fn json_headers(request_id: &str) -> Vec<Header> {
    [
        http_header("Content-Type", "application/json"),
        http_header(super::REQUEST_ID_HEADER, request_id),
        http_header("X-Robots-Tag", "noindex, nofollow"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn refuse(request: tiny_http::Request, status: u16, code: &str, message: &str, id: &str) {
    let mut headers = json_headers(id);
    if status == 401 {
        headers.extend(http_header(
            "WWW-Authenticate",
            "Bearer realm=\"majordomus-edge\"",
        ));
    }
    let body = json!({ "error": { "code": code, "message": message, "request_id": id } });
    send(request, status, headers, body.to_string().into_bytes());
}

/// The answer to a request that was written to the origin and whose answer was lost.
fn lost(request: tiny_http::Request, route: &EdgeRoute, id: &str, why: &str) {
    tracing::warn!(request_id = id, path = %route.path, "the origin's answer was lost: {why}");
    if uncertain(route) {
        refuse(
            request,
            504,
            "unknown_outcome",
            &format!("the request was sent to the origin and its answer was lost ({why}); it may have run, and it is not retried. Look it up by its request id before sending it again"),
            id,
        );
    } else {
        refuse(
            request,
            502,
            "origin_failed",
            &format!("the origin's answer was lost ({why}); the request changes nothing and was not retried"),
            id,
        );
    }
}

fn handle(edge: &Edge, mut request: tiny_http::Request) {
    let id = super::request_id();
    let method = request.method().to_string();
    let raw = request.url().to_string();
    let headers: Vec<(String, String)> = request
        .headers()
        .iter()
        .map(|h| (h.field.as_str().to_string(), h.value.as_str().to_string()))
        .collect();
    let client = request
        .remote_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_default();
    let (principal, route, target) = match edge.decide(&method, &raw, &headers) {
        Decision::Health(status, body) => {
            return send(
                request,
                status,
                json_headers(&id),
                body.to_string().into_bytes(),
            )
        }
        Decision::Refuse(status, code, message) => {
            return refuse(request, status, code, &message, &id)
        }
        Decision::Forward {
            principal,
            route,
            target,
        } => (principal, route, target),
    };
    // a request that declares no body has none: an upgrade's socket stays open after its
    // head, and reading it to the end would wait for a close that never comes
    let declared = header(&headers, "content-length").is_some_and(|v| v.trim() != "0")
        || header(&headers, "transfer-encoding").is_some();
    let mut body = Vec::new();
    if declared
        && request
            .as_reader()
            .take(MAX_BODY as u64 + 1)
            .read_to_end(&mut body)
            .is_err()
    {
        return refuse(
            request,
            400,
            "invalid_input",
            "the request body could not be read",
            &id,
        );
    }
    if body.len() > MAX_BODY {
        return refuse(
            request,
            413,
            "too_large",
            &format!("the body is over {MAX_BODY} bytes"),
            &id,
        );
    }
    let upgrade = streams(&route)
        && header(&headers, "upgrade").is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    let context = edge.mint(&principal, &method, &target, &body, &id);
    let out = edge.outbound(&headers, &client, &id, &context, upgrade);
    let bytes = super::wire::request(&method, &target, &out, &body);
    let timeout = Duration::from_secs(edge.policy.timeout_seconds);
    let origin = &edge.policy.origin;
    let mut stream = match super::socks::dial(&origin.address, origin.socks5.as_deref(), timeout) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(request_id = %id, "the origin could not be reached: {e}");
            return refuse(
                request,
                503,
                "origin_unavailable",
                "the origin could not be reached; nothing was sent to it",
                &id,
            );
        }
    };
    if let Err(e) = stream.write_all(&bytes) {
        return lost(request, &route, &id, &e.to_string());
    }
    let (head, rest) = match super::wire::read_head(&mut stream) {
        Ok(h) => h,
        Err(e) => return lost(request, &route, &id, &e.to_string()),
    };
    let mut relayed: Vec<Header> = head
        .headers
        .iter()
        .filter(|(k, _)| !NOT_RELAYED.iter().any(|n| k.eq_ignore_ascii_case(n)))
        .filter_map(|(k, v)| http_header(k, v))
        .collect();
    relayed.extend(http_header(super::REQUEST_ID_HEADER, &id));
    if upgrade && head.status == 101 {
        return relay_upgrade(request, stream, rest, relayed);
    }
    let event_stream = head
        .header("content-type")
        .is_some_and(|v| v.starts_with("text/event-stream"));
    if streams(&route) && event_stream {
        // relayed as it arrives, chunked: a stream has no length to wait for
        stream.set_read_timeout(None).ok();
        let reader = std::io::Cursor::new(rest).chain(stream);
        let response = HttpResponse::new(StatusCode(head.status), relayed, reader, None, None)
            .with_chunked_threshold(0);
        if let Err(e) = request.respond(response) {
            tracing::debug!("an edge stream ended: {e}");
        }
        return;
    }
    match super::wire::read_body(&mut stream, &head, rest) {
        Ok(body) => send(request, head.status, relayed, body),
        Err(e) => lost(request, &route, &id, &e.to_string()),
    }
}

/// Hand the client's socket over and copy what the origin sends until either side closes.
/// The live channel speaks from the server to the client; a client's close reaches the
/// origin when the edge's next write to the client fails and it drops both sockets.
fn relay_upgrade(
    request: tiny_http::Request,
    mut origin: std::net::TcpStream,
    rest: Vec<u8>,
    headers: Vec<Header>,
) {
    let mut response = HttpResponse::empty(StatusCode(101));
    for h in headers {
        response.add_header(h);
    }
    let mut client = request.upgrade("websocket", response);
    origin.set_read_timeout(None).ok();
    // what arrived with the origin's head goes out now: the socket is buffered, and the
    // origin may say nothing more until something happens
    if client
        .write_all(&rest)
        .and_then(|_| client.flush())
        .is_err()
    {
        return;
    }
    let mut buf = [0u8; 8192];
    loop {
        match origin.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                if client
                    .write_all(&buf[..n])
                    .and_then(|_| client.flush())
                    .is_err()
                {
                    return;
                }
            }
        }
    }
}

/// `serve --edge <policy>`: read the policy, take the credentials from the environment,
/// bind, and serve until stopped — or, when stdin is a pipe, until it closes.
pub(crate) fn run(policy: &std::path::Path, host: &str, port: u16) -> Result<u8, String> {
    let policy = Policy::read(policy)?;
    let edge = Arc::new(Edge::from_policy(policy, &|k| std::env::var(k).ok())?);
    let running = start(Arc::clone(&edge), host, port)?;
    tracing::info!(
        edge = %edge.policy.id,
        origin = %edge.policy.origin.address,
        stage = %edge.policy.stage.as_str(),
        public_key = %edge.public_key(),
        "edge {} listening on http://{} fronting {} with {} published route(s); everything else is refused",
        edge.policy.id,
        running.address,
        edge.policy.origin.address,
        edge.policy.routes.len()
    );
    if crate::http::server::stdin_is_a_pipe() {
        let mut sink = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut sink);
        running.stop();
        tracing::info!("edge stopped: its stdin closed");
        return Ok(0);
    }
    for t in running.threads {
        let _ = t.join();
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};

    const OWNER: &str = "owner-token-0123456789abcdef0123456789";
    const READER: &str = "reader-token-0123456789abcdef012345678";

    fn env(key: &str) -> Option<String> {
        match key {
            "EDGE_TEST_OWNER_TOKEN" => Some(OWNER.into()),
            "EDGE_TEST_READER_TOKEN" => Some(READER.into()),
            "EDGE_TEST_KEY" => Some(super::super::context::TEST_SEED.into()),
            _ => None,
        }
    }

    fn edge_to(origin: &str, change: impl FnOnce(&mut serde_json::Value)) -> Edge {
        let mut v: serde_json::Value =
            serde_json::from_str(&super::super::policy::sample(origin)).unwrap();
        change(&mut v);
        Edge::from_policy(Policy::parse(&v.to_string()).unwrap(), &env).unwrap()
    }

    /// An origin that accepts one connection, records the request, and answers `answer`
    /// (or closes without answering when it is `None`).
    fn origin(answer: Option<&'static [u8]>) -> (String, std::thread::JoinHandle<Vec<u8>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = s.read(&mut buf).unwrap_or(0);
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got).to_string();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let len = head
                        .lines()
                        .find_map(|l| l.strip_prefix("Content-Length: "))
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(0);
                    if body.len() >= len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            if let Some(a) = answer {
                s.write_all(a).unwrap();
            }
            got
        });
        (addr, t)
    }

    fn call(
        edge: Edge,
        method: &str,
        target: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (u16, Vec<(String, String)>, String) {
        let running = start(Arc::new(edge), "127.0.0.1", 0).unwrap();
        let mut s = TcpStream::connect(&running.address).unwrap();
        let extra: String = headers
            .iter()
            .map(|(k, v)| format!("{k}: {v}\r\n"))
            .collect();
        write!(
            s,
            "{method} {target} HTTP/1.1\r\nHost: edge.example\r\nConnection: close\r\n{extra}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let (head, rest) = super::super::wire::read_head(&mut s).unwrap();
        let mut rest = rest;
        s.read_to_end(&mut rest).unwrap();
        running.stop();
        (
            head.status,
            head.headers,
            String::from_utf8_lossy(&rest).into_owned(),
        )
    }

    fn bearer(token: &str) -> String {
        format!("Bearer {token}")
    }

    #[test]
    fn health_answers_anyone_and_carries_no_origin_data() {
        let e = edge_to("127.0.0.1:9", |_| {});
        let (status, _, body) = call(e, "GET", LIVE, &[], "");
        assert_eq!(status, 200);
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            (v["role"].as_str(), v["status"].as_str()),
            (Some("edge"), Some("live"))
        );
        let e = edge_to("127.0.0.1:9", |_| {});
        assert_eq!(call(e, "GET", READY, &[], "").0, 200);
        let e = edge_to("127.0.0.1:9", |v| v["stage"] = "withdrawn".into());
        assert_eq!(
            call(e, "GET", READY, &[], "").0,
            503,
            "a withdrawn edge is not ready"
        );
    }

    #[test]
    fn nothing_is_forwarded_without_a_bearer_this_edge_knows() {
        let e = edge_to("127.0.0.1:9", |_| {});
        for presented in [
            None,
            Some("Bearer nope"),
            Some("Basic b3duZXI="),
            Some("Bearer"),
        ] {
            let headers: Vec<(&str, &str)> = presented
                .map(|p| ("Authorization", p))
                .into_iter()
                .collect();
            assert_eq!(e.decide("GET", "/api/v1/ready", &headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>()),
                Decision::Refuse(401, "unauthorized", "this edge forwards a request only with a principal's bearer, sent as `Authorization: Bearer <token>`".into()));
        }
        let (status, headers, body) =
            call(edge_to("127.0.0.1:9", |_| {}), "POST", "/mcp", &[], "{}");
        assert_eq!(status, 401, "{body}");
        assert!(headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("www-authenticate")));
        assert!(headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("x-request-id")));
    }

    #[test]
    fn the_stage_the_grammar_and_the_routes_refuse_before_the_origin_is_dialled() {
        let auth = vec![("Authorization".to_string(), bearer(OWNER))];
        let e = edge_to("127.0.0.1:9", |_| {});
        let code = |d: Decision| match d {
            Decision::Refuse(s, c, _) => (s, c),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            code(e.decide("GET", "/api/%2e%2e/mcp", &auth)),
            (400, "invalid_target")
        );
        assert_eq!(
            code(e.decide("GET", "/api/v1/repository", &auth)),
            (404, "not_exposed")
        );
        assert_eq!(
            code(e.decide("GET", "/mcp", &auth)),
            (405, "method_not_allowed")
        );
        let w = edge_to("127.0.0.1:9", |v| v["stage"] = "withdrawn".into());
        assert_eq!(
            code(w.decide("GET", "/api/v1/ready", &auth)),
            (503, "withdrawn")
        );
        match e.decide(
            "GET",
            "/docs/a?x=a+b&y=%41",
            &[("Authorization".into(), bearer(READER))],
        ) {
            Decision::Forward {
                principal, target, ..
            } => {
                assert_eq!(principal, "reader");
                assert_eq!(
                    target,
                    crate::http::Request::parse_target("GET", "/docs/a?x=a+b&y=%41", vec![])
                        .target()
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_authenticated_request_is_signed_stripped_and_answered() {
        let (addr, seen) = origin(Some(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 15\r\nX-From: origin\r\n\r\n{\"ready\":true}\n"));
        let e = edge_to(&addr, |_| {});
        let public = e.public_key();
        let (status, headers, body) = call(
            e,
            "GET",
            "/api/v1/ready",
            &[
                ("Authorization", &bearer(OWNER)),
                ("X-Forwarded-For", "6.6.6.6"),
                ("X-Majordomus-Edge-Context", "v1.forged.forged"),
                ("X-Request-Id", "client-chosen"),
                ("Cookie", "session=1"),
                ("Accept", "application/json"),
            ],
            "",
        );
        assert_eq!(status, 200);
        assert_eq!(body, "{\"ready\":true}\n");
        assert!(headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("x-from") && v == "origin"));
        let id = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("x-request-id"))
            .unwrap()
            .1
            .clone();
        assert_ne!(id, "client-chosen");
        let got = String::from_utf8(seen.join().unwrap()).unwrap();
        assert!(got.starts_with("GET /api/v1/ready HTTP/1.1\r\n"), "{got}");
        assert!(got.contains("X-Forwarded-For: 127.0.0.1\r\n"), "{got}");
        assert!(
            !got.contains("6.6.6.6") && !got.contains("forged") && !got.contains("client-chosen")
        );
        assert!(!got.to_ascii_lowercase().contains("authorization") && !got.contains("session=1"));
        assert!(
            got.contains("Accept: application/json\r\n") && got.contains("Host: edge.example\r\n")
        );
        let context = got
            .lines()
            .find_map(|l| l.strip_prefix("X-Majordomus-Edge-Context: "))
            .unwrap();
        let keys = [(
            "test-edge".to_string(),
            super::super::context::public_key(&public).unwrap(),
        )]
        .into();
        let claims = super::super::context::verify(context, &keys).unwrap();
        assert_eq!(
            (claims.principal.as_str(), claims.aud.as_str()),
            ("owner", "test-origin")
        );
        assert_eq!(claims.request_id, id);
        assert_eq!(claims.body_sha256, super::super::sha256(b""));
    }

    #[test]
    fn an_unreachable_origin_is_503_and_a_lost_answer_is_never_retried() {
        let closed = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .to_string();
        let auth = bearer(OWNER);
        let (status, _, body) = call(
            edge_to(&closed, |_| {}),
            "GET",
            "/api/v1/ready",
            &[("Authorization", &auth)],
            "",
        );
        assert_eq!(status, 503, "{body}");
        assert!(body.contains("origin_unavailable") && body.contains("nothing was sent"));
        // the origin reads the mutation and drops the connection: the outcome is unknown
        let (addr, seen) = origin(None);
        let (status, _, body) = call(
            edge_to(&addr, |_| {}),
            "POST",
            "/api/v1/executions/start",
            &[("Authorization", &auth)],
            "{\"capability\":\"health.live\"}",
        );
        assert_eq!(status, 504, "{body}");
        assert!(body.contains("unknown_outcome"));
        assert!(
            String::from_utf8(seen.join().unwrap())
                .unwrap()
                .contains("health.live"),
            "it was sent once"
        );
        // a read whose answer is cut short failed, and changes nothing
        let (addr, seen) = origin(Some(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nshort"));
        let (status, _, body) = call(
            edge_to(&addr, |_| {}),
            "GET",
            "/api/v1/ready",
            &[("Authorization", &auth)],
            "",
        );
        assert_eq!(status, 502, "{body}");
        assert!(body.contains("origin_failed"));
        seen.join().unwrap();
    }

    #[test]
    fn a_body_over_the_bound_is_refused_and_a_stream_is_relayed_as_it_arrives() {
        let auth = bearer(OWNER);
        let big = "x".repeat(MAX_BODY + 1);
        let (status, _, _) = call(
            edge_to("127.0.0.1:9", |_| {}),
            "POST",
            "/mcp",
            &[("Authorization", &auth)],
            &big,
        );
        assert_eq!(status, 413);
        let (addr, seen) = origin(Some(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\ndata: one\n\ndata: two\n\n",
        ));
        let (status, headers, body) = call(
            edge_to(&addr, |_| {}),
            "GET",
            "/events",
            &[("Authorization", &auth)],
            "",
        );
        assert_eq!(status, 200);
        assert!(headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") && v == "chunked"));
        assert!(
            body.contains("data: one") && body.contains("data: two"),
            "{body}"
        );
        seen.join().unwrap();
    }

    #[test]
    fn a_websocket_upgrade_is_relayed_with_its_origin_header_and_its_frames() {
        let (addr, seen) = origin(Some(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: abc=\r\n\r\n\x81\x05hello"));
        let auth = bearer(OWNER);
        let (status, headers, body) = call(
            edge_to(&addr, |_| {}),
            "GET",
            "/events",
            &[
                ("Authorization", &auth),
                ("Upgrade", "websocket"),
                ("Connection", "Upgrade"),
                ("Origin", "https://edge.example"),
                ("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ=="),
                ("Sec-WebSocket-Version", "13"),
            ],
            "",
        );
        assert_eq!(status, 101);
        assert!(headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("sec-websocket-accept") && v == "abc="));
        assert!(body.contains("hello"));
        let got = String::from_utf8(seen.join().unwrap()).unwrap();
        assert!(
            got.contains("Upgrade: websocket\r\n") && got.contains("Connection: Upgrade\r\n"),
            "{got}"
        );
        assert!(
            got.contains("Origin: https://edge.example\r\n"),
            "the origin's own-origin check judges what was sent"
        );
    }

    #[test]
    fn credentials_it_cannot_hold_stop_the_start() {
        let p = || Policy::parse(&super::super::policy::sample("127.0.0.1:9")).unwrap();
        let without =
            |missing: &'static str| move |k: &str| if k == missing { None } else { env(k) };
        assert!(Edge::from_policy(p(), &without("EDGE_TEST_OWNER_TOKEN"))
            .err()
            .unwrap()
            .contains("is not set"));
        assert!(Edge::from_policy(p(), &without("EDGE_TEST_KEY"))
            .err()
            .unwrap()
            .contains("signing seed"));
        let short = |k: &str| {
            if k == "EDGE_TEST_READER_TOKEN" {
                Some("short".into())
            } else {
                env(k)
            }
        };
        assert!(Edge::from_policy(p(), &short)
            .err()
            .unwrap()
            .contains("at least 32"));
        let bad_key = |k: &str| {
            if k == "EDGE_TEST_KEY" {
                Some("zz".into())
            } else {
                env(k)
            }
        };
        assert!(Edge::from_policy(p(), &bad_key).is_err());
        assert!(
            start(Arc::new(edge_to("127.0.0.1:9", |_| {})), "203.0.113.1", 1).is_err(),
            "an address this host does not have"
        );
        let dir = tempfile::tempdir().unwrap();
        assert!(run(&dir.path().join("missing.json"), "127.0.0.1", 0).is_err());
    }
}
