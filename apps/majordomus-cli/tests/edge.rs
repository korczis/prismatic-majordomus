//! The edge end to end (ADR 0257): a real `majordomus serve --edge` in front of a real
//! `majordomus serve` origin, driven by a client over HTTP, MCP and the WebSocket live
//! channel, each process a child on a loopback port.
//!
//! What these tests hold, and where each is proven:
//!
//! - an unauthorized request does nothing — proven at the origin, by its journal and by its
//!   execution store, not by the edge's `401` alone (I5177, I5181);
//! - the authorized owner calls a named capability on the named origin over REST, MCP and
//!   `executions.start`, and opens the live channel (I5173, I5180);
//! - an origin outage while a mutation is in flight does not double it: the edge answers
//!   `unknown_outcome` with the request id, retries nothing, and the client's retry under its
//!   idempotency key finds the one execution (I5174);
//! - a request that bypasses the edge with a forged context, or a proxy header from
//!   loopback, reaches nothing it could not reach from another host (I5175).

mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

use common::{Fixture, Served};
use serde_json::{json, Value};

const OWNER: &str = "edge-e2e-owner-bearer-0123456789abcdef01234";
const READER: &str = "edge-e2e-reader-bearer-0123456789abcdef0123";
const SEED: [u8; 32] = [7; 32];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn public_key() -> String {
    hex(ed25519_dalek::SigningKey::from_bytes(&SEED)
        .verifying_key()
        .as_bytes())
}

/// What the origin grants each principal through an edge.
fn grants() -> Value {
    json!({
        "owner": [
            "health.ready", "executions.start", "executions.demonstrate", "live:events",
            "mcp:initialize", "mcp:notifications/initialized", "mcp:tools/list",
        ],
        "reader": ["health.ready"],
    })
}

struct Rig {
    _fixture: Fixture,
    dir: tempfile::TempDir,
    origin: Served,
    edge: Served,
}

impl Rig {
    /// An origin trusting one edge, and that edge in front of `upstream` (the origin's own
    /// address when `None`).
    fn start(upstream: impl FnOnce(&str) -> String) -> Rig {
        let fixture = Fixture::new();
        let dir = tempfile::tempdir().unwrap();
        let trust = dir.path().join("trust.json");
        std::fs::write(
            &trust,
            json!({
                "schema": "majordomus/edge-trust/v1",
                "audience": "e2e-origin",
                "edges": [{ "id": "e2e-edge", "public_key": public_key() }],
                "grants": grants(),
                "journal": dir.path().join("journal.jsonl"),
            })
            .to_string(),
        )
        .unwrap();
        let origin = Served::start_with_env(
            &fixture.root(),
            &[],
            &[("MAJORDOMUS_EDGE_TRUST", trust.to_str().unwrap())],
        );
        let address = upstream(&origin.address);
        let edge = start_edge(dir.path(), &address);
        Rig {
            _fixture: fixture,
            dir,
            origin,
            edge,
        }
    }

    fn journal(&self) -> Vec<Value> {
        std::fs::read_to_string(self.dir.path().join("journal.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).expect("a journal line is JSON"))
            .collect()
    }

    fn events_of(&self, request_id: &str) -> Vec<String> {
        self.journal()
            .iter()
            .filter(|e| e["request_id"] == request_id)
            .map(|e| e["event"].as_str().unwrap_or_default().to_string())
            .collect()
    }

    /// The executions the origin holds under `key`, asked of the origin itself.
    fn executions_keyed(&self, key: &str) -> usize {
        let (status, list) = self.origin.get("/api/v1/executions");
        assert_eq!(status, 200, "{list}");
        list["executions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["idempotency_key"] == key)
            .count()
    }
}

fn policy(dir: &Path, origin: &str) -> PathBuf {
    let path = dir.join("policy.json");
    std::fs::write(
        &path,
        json!({
            "schema": "majordomus/edge-policy/v1",
            "id": "e2e-edge",
            "audience": "e2e-origin",
            "stage": "dark",
            "revision": "e2e",
            "origin": { "address": origin },
            "principals": [
                { "name": "owner", "token_env": "EDGE_E2E_OWNER" },
                { "name": "reader", "token_env": "EDGE_E2E_READER" },
            ],
            "key_env": "EDGE_E2E_KEY",
            "routes": [
                { "path": "/api/v1/ready", "methods": ["GET"], "effect": "read" },
                { "path": "/api/v1/executions/start", "methods": ["POST"], "effect": "mutation" },
                { "path": "/mcp", "methods": ["POST"], "effect": "mutation" },
                { "path": "/events", "methods": ["GET"], "effect": "stream" },
            ],
            "timeout_seconds": 10,
        })
        .to_string(),
    )
    .unwrap();
    path
}

fn start_edge(dir: &Path, origin: &str) -> Served {
    let policy = policy(dir, origin);
    Served::start_with_env(
        dir,
        &["--edge", policy.to_str().unwrap()],
        &[
            ("EDGE_E2E_OWNER", OWNER),
            ("EDGE_E2E_READER", READER),
            ("EDGE_E2E_KEY", &hex(&SEED)),
        ],
    )
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> &'a str {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
        .unwrap_or_default()
}

fn start_body(key: &str) -> String {
    json!({
        "capability": "executions.demonstrate",
        "input": { "steps": 1, "delay_ms": 0 },
        "idempotency_key": key,
    })
    .to_string()
}

#[test]
fn an_unauthorized_request_does_nothing_at_the_origin() {
    let rig = Rig::start(|o| o.to_string());
    let start = "/api/v1/executions/start";

    // no bearer, a wrong one, another scheme: refused at the edge, never forwarded
    for (n, auth) in [
        None,
        Some(bearer("not-a-known-bearer")),
        Some(format!("Basic {OWNER}")),
    ]
    .into_iter()
    .enumerate()
    {
        let key = format!("unauthenticated-{n}");
        let extra: Vec<(&str, &str)> = auth.iter().map(|a| ("Authorization", a.as_str())).collect();
        let (status, headers, body) =
            rig.edge
                .request_with("POST", start, Some(&start_body(&key)), &extra);
        assert_eq!(status, 401, "{body}");
        assert!(header(&headers, "www-authenticate").starts_with("Bearer"));
        let id = header(&headers, "x-request-id");
        assert!(
            rig.events_of(id).is_empty(),
            "the origin never heard of {id}"
        );
        assert_eq!(rig.executions_keyed(&key), 0, "nothing ran for {key}");
    }

    // a path the policy does not publish: refused at the edge, whoever asks
    let (status, _, body) = rig.edge.request_with(
        "GET",
        "/api/v1/repository",
        None,
        &[("Authorization", &bearer(OWNER))],
    );
    assert_eq!(status, 404, "{body}");
    assert!(body.contains("not_exposed"));

    // a known principal the origin does not grant the capability: the edge forwards it, the
    // origin decides, journals the refusal and runs nothing
    let (status, headers, body) = rig.edge.request_with(
        "POST",
        start,
        Some(&start_body("reader-attempt")),
        &[("Authorization", &bearer(READER))],
    );
    assert_eq!(status, 403, "{body}");
    assert!(body.contains("executions.start"), "{body}");
    let id = header(&headers, "x-request-id").to_string();
    assert_eq!(rig.events_of(&id), ["refused"], "decided at the origin");
    assert_eq!(rig.executions_keyed("reader-attempt"), 0);

    // the reader reaches what it is granted, so the refusal above was the grant's
    let (status, _, _) = rig.edge.request_with(
        "GET",
        "/api/v1/ready",
        None,
        &[("Authorization", &bearer(READER))],
    );
    assert_eq!(status, 200);

    // a request that bypasses the edge with a forged context reaches nothing
    let (status, _, body) = rig.origin.request_with(
        "POST",
        start,
        Some(&start_body("forged")),
        &[
            ("X-Majordomus-Edge-Context", "v1.00.00"),
            ("X-Request-Id", "forged"),
        ],
    );
    assert_eq!(status, 401, "{body}");
    assert!(body.contains("edge_context_invalid"));
    assert_eq!(rig.executions_keyed("forged"), 0);

    // and a proxy header from loopback is a caller on another host, who changes nothing
    let (status, _, body) = rig.origin.request_with(
        "POST",
        start,
        Some(&start_body("proxied")),
        &[("X-Forwarded-For", "203.0.113.9")],
    );
    assert!(status == 403 || status == 401, "{status} {body}");
    assert_eq!(rig.executions_keyed("proxied"), 0);
}

#[test]
fn the_owner_calls_a_named_capability_over_rest_mcp_and_the_live_channel() {
    let rig = Rig::start(|o| o.to_string());
    let auth = bearer(OWNER);

    // REST: a read, then executions.start
    let (status, headers, body) =
        rig.edge
            .request_with("GET", "/api/v1/ready", None, &[("Authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let id = header(&headers, "x-request-id").to_string();
    assert_eq!(rig.events_of(&id), ["received", "answered"]);
    let received = rig
        .journal()
        .into_iter()
        .find(|e| e["request_id"] == id.as_str())
        .unwrap();
    assert_eq!(received["principal"], "owner");
    assert_eq!(received["edge"], "e2e-edge");
    assert_eq!(received["targets"], json!(["health.ready"]));

    let (status, _, body) = rig.edge.request_with(
        "POST",
        "/api/v1/executions/start",
        Some(&start_body("owner-rest")),
        &[("Authorization", &auth)],
    );
    assert_eq!(status, 200, "{body}");
    let started: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(started["deduplicated"], false);
    assert_eq!(
        rig.executions_keyed("owner-rest"),
        1,
        "it ran on the origin"
    );

    // MCP: initialize, then tools/call of executions.start — one decision with REST's
    let mcp = |message: Value, session: Option<&str>| {
        let mut extra = vec![("Authorization", auth.as_str())];
        if let Some(s) = session {
            extra.push(("Mcp-Session-Id", s));
        }
        rig.edge
            .request_with("POST", "/mcp", Some(&message.to_string()), &extra)
    };
    let (status, headers, body) = mcp(
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": { "name": "edge-e2e", "version": "0" } } }),
        None,
    );
    assert_eq!(status, 200, "{body}");
    let session = header(&headers, "mcp-session-id").to_string();
    assert!(
        !session.is_empty(),
        "the origin's session id came back through the edge"
    );
    mcp(
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        Some(&session),
    );
    let (status, _, body) = mcp(
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
            "name": "majordomus_execution_start",
            "arguments": { "capability": "executions.demonstrate",
                           "input": { "steps": 1, "delay_ms": 0 },
                           "idempotency_key": "owner-mcp" } } }),
        Some(&session),
    );
    assert_eq!(status, 200, "{body}");
    let answer: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(answer["result"]["isError"], false, "{body}");
    assert_eq!(rig.executions_keyed("owner-mcp"), 1);

    // the same edge, a capability the owner is not granted: refused at the origin
    let (status, _, body) = mcp(
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "majordomus_execution_start",
            "arguments": { "capability": "executions.cancel", "input": { "id": "x" } } } }),
        Some(&session),
    );
    assert_eq!(status, 403, "{body}");
    // and a batch is never decided as its first member
    let (status, _, _) = mcp(
        json!([{ "jsonrpc": "2.0", "id": 4, "method": "tools/list" }]),
        Some(&session),
    );
    assert_eq!(status, 403);

    // the live channel: upgraded through the edge, and its first frame relayed
    let mut ws = TcpStream::connect(&rig.edge.address).unwrap();
    ws.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(
        ws,
        "GET /events HTTP/1.1\r\nHost: {}\r\nAuthorization: {auth}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        rig.edge.address
    )
    .unwrap();
    let mut seen = Vec::new();
    let mut chunk = [0u8; 4096];
    while !String::from_utf8_lossy(&seen).contains("stream.ready") {
        let n = ws.read(&mut chunk).unwrap_or_else(|e| {
            panic!(
                "after {:?} the live channel went quiet: {e}",
                String::from_utf8_lossy(&seen)
            )
        });
        assert!(n > 0, "closed early: {}", String::from_utf8_lossy(&seen));
        seen.extend_from_slice(&chunk[..n]);
    }
    let text = String::from_utf8_lossy(&seen);
    assert!(text.starts_with("HTTP/1.1 101"), "{text}");
    assert!(
        text.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="),
        "the origin's accept value: {text}"
    );

    // without a bearer the channel is never opened
    let (status, _, _) = rig.edge.request_with(
        "GET",
        "/events",
        None,
        &[("Upgrade", "websocket"), ("Connection", "Upgrade")],
    );
    assert_eq!(status, 401);
}

/// A relay between the edge and the origin that forwards each request whole and then, when
/// told to, drops the origin's answer: the outage that happens after the origin has acted.
fn relay(origin: String, mode: Arc<AtomicU8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let Ok(mut client) = client else { continue };
            let mode = Arc::clone(&mode);
            let origin = origin.clone();
            std::thread::spawn(move || {
                let mut upstream = TcpStream::connect(&origin).unwrap();
                let mut request = Vec::new();
                let mut buf = [0u8; 8192];
                // the edge sends one whole request and keeps its side open for the answer
                client
                    .set_read_timeout(Some(Duration::from_millis(500)))
                    .unwrap();
                while let Ok(n) = client.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&buf[..n]);
                }
                upstream.write_all(&request).unwrap();
                let mut answer = Vec::new();
                let _ = upstream.read_to_end(&mut answer);
                if mode.load(Ordering::SeqCst) == 0 {
                    let _ = client.write_all(&answer);
                }
                // dropped: the connection closes with or without the answer
            });
        }
    });
    address
}

#[test]
fn an_origin_outage_mid_mutation_does_not_double_it() {
    let mode = Arc::new(AtomicU8::new(1));
    let relay_mode = Arc::clone(&mode);
    let rig = Rig::start(move |o| relay(o.to_string(), relay_mode));
    let auth = bearer(OWNER);
    let body = start_body("lost-answer");

    // the origin acts, and its answer is lost on the way back
    let (status, headers, text) = rig.edge.request_with(
        "POST",
        "/api/v1/executions/start",
        Some(&body),
        &[("Authorization", &auth)],
    );
    assert_eq!(status, 504, "{text}");
    let refusal: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(refusal["error"]["code"], "unknown_outcome");
    let id = header(&headers, "x-request-id").to_string();
    assert_eq!(refusal["error"]["request_id"], id.as_str());
    // received once, not retried: the journal holds the id once, and one execution exists
    assert_eq!(rig.events_of(&id), ["received", "answered"]);
    assert_eq!(rig.executions_keyed("lost-answer"), 1);

    // the client asks again under the same idempotency key once the path is back: the origin
    // answers the one execution, and nothing ran twice
    mode.store(0, Ordering::SeqCst);
    let (status, _, text) = rig.edge.request_with(
        "POST",
        "/api/v1/executions/start",
        Some(&body),
        &[("Authorization", &auth)],
    );
    assert_eq!(status, 200, "{text}");
    let again: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(again["deduplicated"], true, "{text}");
    assert_eq!(rig.executions_keyed("lost-answer"), 1);
}

#[test]
fn an_origin_that_cannot_be_reached_is_told_apart_from_a_lost_answer() {
    let closed = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .to_string();
    let rig = Rig::start(move |_| closed);
    let (status, headers, text) = rig.edge.request_with(
        "POST",
        "/api/v1/executions/start",
        Some(&start_body("never-sent")),
        &[("Authorization", &bearer(OWNER))],
    );
    assert_eq!(status, 503, "{text}");
    assert!(text.contains("origin_unavailable"));
    assert!(rig.events_of(header(&headers, "x-request-id")).is_empty());
    assert_eq!(rig.executions_keyed("never-sent"), 0);

    // the edge's own health answers without the origin, and says it is the edge
    let (status, live) = rig.edge.get("/edge/live");
    assert_eq!(status, 200);
    assert_eq!(live["role"], "edge");
    assert_eq!(live["edge"], "e2e-edge");
}

/// One `GET` to `address` with `auth`, timed, in milliseconds; panics unless it is a 200.
fn timed_get(address: &str, target: &str, auth: Option<&str>) -> f64 {
    let started = std::time::Instant::now();
    let mut s = TcpStream::connect(address).unwrap();
    let auth = auth
        .map(|a| format!("Authorization: {a}\r\n"))
        .unwrap_or_default();
    write!(
        s,
        "GET {target} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n{auth}\r\n"
    )
    .unwrap();
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).unwrap();
    assert!(
        raw.starts_with(b"HTTP/1.1 200"),
        "{}",
        String::from_utf8_lossy(&raw)
    );
    started.elapsed().as_secs_f64() * 1000.0
}

fn distribution(mut ms: Vec<f64>) -> Value {
    ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let at = |q: f64| ms[((ms.len() - 1) as f64 * q).round() as usize];
    let mean = ms.iter().sum::<f64>() / ms.len() as f64;
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    json!({
        "count": ms.len(), "mean_ms": round(mean), "p50_ms": round(at(0.50)),
        "p95_ms": round(at(0.95)), "p99_ms": round(at(0.99)), "max_ms": round(at(1.0)),
    })
}

/// Requests per second with `workers` clients each sending `each` requests.
fn throughput(address: &str, target: &str, auth: Option<&str>, workers: usize, each: usize) -> f64 {
    let started = std::time::Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                for _ in 0..each {
                    timed_get(address, target, auth);
                }
            });
        }
    });
    let rps = (workers * each) as f64 / started.elapsed().as_secs_f64();
    (rps * 10.0).round() / 10.0
}

/// What the kernel says a process holds: resident memory and CPU time, where `/proc` exists.
fn process(pid: u32) -> Value {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let rss_kib = status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse::<u64>().ok());
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let fields: Vec<&str> = stat
        .rsplit_once(") ")
        .map(|(_, rest)| rest.split_whitespace().collect())
        .unwrap_or_default();
    let ticks = |i: usize| fields.get(i).and_then(|v| v.parse::<u64>().ok());
    let cpu_ticks = ticks(11).zip(ticks(12)).map(|(u, s)| u + s);
    json!({ "rss_kib": rss_kib, "cpu_ticks": cpu_ticks })
}

/// I5182: latency and throughput of a read, asked of the origin directly and through the
/// edge, on one host; written to `EDGE_BENCH_OUT` as a benchmark record. A measurement, so
/// it runs only when asked: `EDGE_BENCH_OUT=<file> cargo test --test edge -- --ignored`.
#[test]
#[ignore = "a measurement: EDGE_BENCH_OUT=<file> cargo test --test edge -- --ignored"]
fn the_edge_costs_what_it_is_measured_to_cost() {
    let Some(out) = std::env::var_os("EDGE_BENCH_OUT") else {
        return;
    };
    let n: usize = std::env::var("EDGE_BENCH_N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(500);
    let rig = Rig::start(|o| o.to_string());
    let auth = bearer(OWNER);
    let target = "/api/v1/ready";
    for _ in 0..20 {
        timed_get(&rig.origin.address, target, None);
        timed_get(&rig.edge.address, target, Some(&auth));
    }
    let mut direct = Vec::with_capacity(n);
    let mut edge = Vec::with_capacity(n);
    // interleaved, so a slow second of the host falls on both paths alike
    for _ in 0..n {
        direct.push(timed_get(&rig.origin.address, target, None));
        edge.push(timed_get(&rig.edge.address, target, Some(&auth)));
    }
    let workers = 8;
    let each = (n / workers).max(1);
    let record = json!({
        "schema": "majordomus/edge-benchmark/v1",
        "at_unix": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default(),
        "host": std::fs::read_to_string("/etc/hostname").unwrap_or_default().trim(),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "target": target,
        "path": "loopback: client, edge and origin on one host; no tailnet hop",
        "sequential": { "direct": distribution(direct), "edge": distribution(edge) },
        "throughput_rps": {
            "workers": workers, "per_worker": each,
            "direct": throughput(&rig.origin.address, target, None, workers, each),
            "edge": throughput(&rig.edge.address, target, Some(&auth), workers, each),
        },
        "process": {
            "origin": process(rig.origin.child.id()),
            "edge": process(rig.edge.child.id()),
        },
    });
    std::fs::write(out, serde_json::to_string_pretty(&record).unwrap() + "\n").unwrap();
}
