//! Several computers follow one run live, each through its own trusted node (I4884, ADR 0244).
//!
//! Real `majordomus serve` processes over real TCP, each with its own checkout and its own node
//! key (its own `XDG_STATE_HOME`, which is what a separate machine is to the mesh), linked
//! through the signed handshake. One node runs a run; the others follow it through
//! `executions.follow`, which relays it over the mesh's signed relay (`mesh.link.relay`), and
//! serve it on their own loopback `/events` and reads. What is proven, one test each:
//!
//! - two viewers on two other nodes and the node that runs it read the same events, in the
//!   same order, frame for frame, on their own `/events`, and the same history over HTTP;
//! - a caller that is neither on the machine nor a trusted node is refused by name: on the live
//!   channel and the executions reads by the router's reason (ADR 0126, ADR 0220 decision 4),
//!   and on the relay by the link protocol's typed codes;
//! - nothing is started, cancelled or confirmed through a relay: a viewer's cancel of a
//!   relayed run is refused by name and the run goes on, and every writer is refused to a
//!   caller beyond loopback;
//! - one run admits a bounded number of relays, and the next is told why;
//! - a viewer keeps following while the node that runs the work is killed and restarted, and
//!   resumes from its cursor through the restarted node's replay (I4883), to the same history.

mod common;

use std::io::{Read, Write};
use std::net::{IpAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::{Fixture, Served};
use serde_json::{json, Value};

use majordomus_cli::http::{Request, Router};
use majordomus_cli::mesh::identity::NodeIdentity;
use majordomus_cli::mesh::link::{sign, Domain, RuntimeCard, RELAY_PATH};
use majordomus_cli::mesh::relay::{RelayRequest, MAX_RELAYS_PER_EXECUTION};

const HEARTBEAT: u64 = 1;
const EXPIRY: u64 = 4;
const LAN: &str = "192.168.100.30";

/// One node: a checkout, a state directory holding its key, and its public key.
struct Node {
    fixture: Fixture,
    state: PathBuf,
    key: String,
}

impl Node {
    fn new() -> Self {
        let fixture = Fixture::new();
        let state = fixture.parent().join("xdg-state");
        let key = identity(&state).public.public_key;
        Node {
            fixture,
            state,
            key,
        }
    }

    fn declare(&self, allow: &[&str], seeds: &[&Served]) {
        let mut yaml = String::from(
            "schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\nmulticast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: deny_unknown\n  allow:\n",
        );
        for key in allow {
            yaml.push_str(&format!("    - {key}\n"));
        }
        yaml.push_str(&format!(
            "cooperation:\n  heartbeat_seconds: {HEARTBEAT}\n  expiry_seconds: {EXPIRY}\n  repository: viewers\n"
        ));
        if !seeds.is_empty() {
            yaml.push_str("  seeds:\n");
            for s in seeds {
                yaml.push_str(&format!("    - http://{}\n", s.address));
            }
        }
        self.fixture.write(".ai/repo/mesh/majordomus.yaml", &yaml);
    }

    fn serve(&self) -> Served {
        Served::start_with_env(
            &self.fixture.root(),
            &["--discovery", "filesystem"],
            &[("XDG_STATE_HOME", self.state.to_str().unwrap())],
        )
    }
}

fn identity(state: &std::path::Path) -> NodeIdentity {
    NodeIdentity::load_or_create(&state.join("majordomus").join("node.json")).expect("a node key")
}

fn patience() -> u32 {
    std::env::var("MAJORDOMUS_TEST_PATIENCE")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|f| (1..=20).contains(f))
        .unwrap_or(1)
}

fn wait_until<F: FnMut() -> bool>(what: &str, timeout: Duration, mut check: F) {
    let timeout = timeout * patience();
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if check() {
            return;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    panic!("timed out after {timeout:?} waiting for: {what}");
}

fn post(s: &Served, path: &str, body: &Value) -> (u16, Value) {
    let (status, _, text) = s.request("POST", path, Some(&body.to_string()));
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

fn cooperation(s: &Served) -> Value {
    s.get("/api/v1/mesh/cooperation").1
}

fn runtime_of(s: &Served) -> String {
    cooperation(s)["runtime"]
        .as_str()
        .expect("an active runtime")
        .to_string()
}

fn linked(s: &Served, runtime: &str) -> bool {
    cooperation(s)["peers"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|p| p["runtime"] == json!(runtime) && p["state"] == json!("connected"))
}

/// A demonstration run of `steps` steps, `delay_ms` each, started on `s`.
fn demonstrate(s: &Served, steps: u64, delay_ms: u64) -> String {
    let (status, started) = post(
        s,
        "/api/v1/executions/start",
        &json!({
            "capability": "executions.demonstrate",
            "input": { "steps": steps, "delay_ms": delay_ms },
        }),
    );
    assert_eq!(status, 200, "{started}");
    started["id"].as_str().expect("an execution id").to_string()
}

fn follow(viewer: &Served, origin: &str, id: &str) -> Value {
    let (status, followed) = post(
        viewer,
        "/api/v1/executions/follow",
        &json!({ "execution": id, "node": origin }),
    );
    assert_eq!(status, 200, "{followed}");
    followed
}

/// Every event `s` holds of `id`, over HTTP.
fn history(s: &Served, id: &str) -> Vec<Value> {
    let (status, page) = s.get(&format!("/api/v1/executions/events?id={id}"));
    assert_eq!(status, 200, "{page}");
    page["events"].as_array().cloned().unwrap_or_default()
}

fn state_of(s: &Served, id: &str) -> Value {
    s.get(&format!("/api/v1/executions/get?id={id}")).1["state"].clone()
}

/// Kill a server without shutdown, as a crash or a power cut would.
fn crash(mut s: Served) {
    s.child.kill().expect("kill");
    let _ = s.child.wait();
    drop(s.child.stdin.take());
}

/// A WebSocket client: enough of RFC 6455 to read what this server writes.
struct Live {
    stream: TcpStream,
    buffer: Vec<u8>,
}

impl Live {
    fn open(address: &str, target: &str) -> Live {
        let mut stream = TcpStream::connect(address).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .expect("a read timeout");
        let request = format!(
            "GET {target} HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).expect("write");
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            assert_eq!(stream.read(&mut byte).expect("the handshake"), 1);
            head.push(byte[0]);
        }
        assert!(
            head.starts_with(b"HTTP/1.1 101"),
            "{}",
            String::from_utf8_lossy(&head)
        );
        let mut live = Live {
            stream,
            buffer: Vec::new(),
        };
        let ready = live.next().expect("the first frame");
        assert_eq!(ready["type"], "stream.ready", "{ready}");
        live
    }

    fn next(&mut self) -> Option<Value> {
        loop {
            if self.buffer.len() >= 2 {
                let opcode = self.buffer[0] & 0x0f;
                let (length, header) = match self.buffer[1] & 0x7f {
                    126 if self.buffer.len() >= 4 => (
                        u16::from_be_bytes([self.buffer[2], self.buffer[3]]) as usize,
                        4,
                    ),
                    127 if self.buffer.len() >= 10 => (
                        u64::from_be_bytes(self.buffer[2..10].try_into().unwrap()) as usize,
                        10,
                    ),
                    n if n < 126 => (n as usize, 2),
                    _ => (usize::MAX, 0),
                };
                if length != usize::MAX && self.buffer.len() >= header + length {
                    let payload: Vec<u8> =
                        self.buffer.drain(..header + length).skip(header).collect();
                    if opcode == 0x1 {
                        return Some(serde_json::from_slice(&payload).expect("a frame is JSON"));
                    }
                    continue;
                }
            }
            let mut chunk = [0u8; 8192];
            match self.stream.read(&mut chunk) {
                Ok(0) | Err(_) => return None,
                Ok(n) => self.buffer.extend_from_slice(&chunk[..n]),
            }
        }
    }

    /// The execution events written until one whose type is `last`, control frames left out.
    fn until(&mut self, last: &str) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(90) * patience();
        let mut seen = Vec::new();
        while Instant::now() < deadline {
            let Some(frame) = self.next() else { break };
            if frame["type"]
                .as_str()
                .is_some_and(|t| t.starts_with("stream."))
            {
                continue;
            }
            let done = frame["type"] == json!(last);
            seen.push(frame);
            if done {
                return seen;
            }
        }
        panic!("the stream ended before {last}: {seen:?}");
    }
}

#[test]
fn a_run_is_followed_live_on_two_other_nodes_with_the_same_events_in_the_same_order() {
    let (a, b, c) = (Node::new(), Node::new(), Node::new());
    let keys = [a.key.as_str(), b.key.as_str(), c.key.as_str()];
    a.declare(&keys, &[]);
    let sa = a.serve();
    b.declare(&keys, &[&sa]);
    c.declare(&keys, &[&sa]);
    let (sb, sc) = (b.serve(), c.serve());
    let ra = runtime_of(&sa);
    wait_until(
        "both viewers linked to the origin",
        Duration::from_secs(20),
        || linked(&sb, &ra) && linked(&sc, &ra),
    );

    let id = demonstrate(&sa, 6, 400);
    let mut at_origin = Live::open(&sa.address, &format!("/events?execution={id}"));
    for viewer in [&sb, &sc] {
        let followed = follow(viewer, &ra, &id);
        assert_eq!(followed["started"], json!(true), "{followed}");
        assert_eq!(followed["origin"]["runtime"], json!(ra));
        assert_eq!(
            followed["links"]["origin"]["runtime"],
            json!(ra),
            "the links name the node"
        );
        assert_eq!(
            followed["links"]["cancel"],
            json!(""),
            "and offer no cancel"
        );
        // following it again is the same follower
        assert_eq!(follow(viewer, &ra, &id)["started"], json!(false));
    }
    for viewer in [&sb, &sc] {
        wait_until("the viewer holds the run", Duration::from_secs(20), || {
            viewer.get(&format!("/api/v1/executions/get?id={id}")).0 == 200
        });
    }
    let mut at_b = Live::open(&sb.address, &format!("/events?execution={id}"));
    let mut at_c = Live::open(&sc.address, &format!("/events?execution={id}"));
    let origin_frames = at_origin.until("execution.completed");
    let b_frames = at_b.until("execution.completed");
    let c_frames = at_c.until("execution.completed");
    assert!(origin_frames.len() > 6, "{origin_frames:?}");
    assert_eq!(
        b_frames, origin_frames,
        "the second computer reads the same events"
    );
    assert_eq!(c_frames, origin_frames, "and so does the third");

    // the same history over HTTP, and the snapshot names the node that runs it
    assert_eq!(history(&sb, &id), history(&sa, &id));
    let (_, at_viewer) = sb.get(&format!("/api/v1/executions/get?id={id}"));
    assert_eq!(at_viewer["state"], json!("succeeded"), "{at_viewer}");
    assert_eq!(at_viewer["links"]["origin"]["runtime"], json!(ra));
    let (_, listed) = sb.get("/api/v1/executions");
    let relayed = listed["relayed"].as_array().cloned().unwrap_or_default();
    assert!(relayed.iter().any(|e| e["id"] == json!(id)), "{listed}");
    assert!(
        !listed["executions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == json!(id)),
        "a relayed run is not one this node runs"
    );
    // a page of the history after a cursor, from the mirror as from the store
    let (_, later) = sb.get(&format!(
        "/api/v1/executions/events?id={id}&after=2&limit=2"
    ));
    assert_eq!(later["events"][0]["sequence"], json!(3), "{later}");
    assert_eq!(later["more"], json!(true));

    // a run the viewer neither runs nor follows, and a node nobody linked, are named
    let (status, unknown) = sb.get("/api/v1/executions/events?id=x-20261201T000000Z-0a1b2c3d");
    assert_eq!(status, 404, "{unknown}");
    let (status, nobody) = post(
        &sb,
        "/api/v1/executions/follow",
        &json!({ "execution": id, "node": "nobody" }),
    );
    assert_eq!(status, 404, "{nobody}");
    assert!(
        nobody["error"]["message"]
            .as_str()
            .unwrap()
            .contains("linked runtime"),
        "{nobody}"
    );
    let (status, not_an_id) = post(
        &sb,
        "/api/v1/executions/follow",
        &json!({ "execution": "x", "node": ra }),
    );
    assert_eq!(status, 400, "{not_an_id}");
}

#[test]
fn nothing_is_cancelled_through_a_relay_and_a_foreign_caller_reads_nothing() {
    let (a, b) = (Node::new(), Node::new());
    let keys = [a.key.as_str(), b.key.as_str()];
    a.declare(&keys, &[]);
    let sa = a.serve();
    b.declare(&keys, &[&sa]);
    let sb = b.serve();
    let ra = runtime_of(&sa);
    wait_until("linked", Duration::from_secs(20), || linked(&sb, &ra));
    let id = demonstrate(&sa, 8, 500);
    follow(&sb, &ra, &id);
    wait_until("the viewer holds the run", Duration::from_secs(20), || {
        sb.get(&format!("/api/v1/executions/get?id={id}")).0 == 200
    });

    // a cancel sent to the viewer's node is refused by name, and the run goes on
    let (status, refused) = post(&sb, "/api/v1/executions/cancel", &json!({ "id": id }));
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["error"]["code"], json!("forbidden"));
    let why = refused["error"]["message"].as_str().unwrap();
    assert!(why.contains(&ra) && why.contains("read-only"), "{why}");
    wait_until(
        "the run ends at its origin",
        Duration::from_secs(30),
        || state_of(&sa, &id) == json!("succeeded"),
    );

    // a relay signed by a key no trust.allow lists reads nothing
    let repository = cooperation(&sa)["repository"]["id"]
        .as_str()
        .expect("a repository id")
        .to_string();
    let stranger = NodeIdentity::ephemeral().unwrap();
    let card = |pk: &str, runtime: &str| RuntimeCard {
        pk: pk.to_string(),
        runtime: runtime.to_string(),
        instance: "00000000000000a1".into(),
        repo: repository.clone(),
        name: "viewer".into(),
        version: String::new(),
        features: Vec::new(),
        endpoints: Vec::new(),
    };
    let relay = |signer: &NodeIdentity, card: RuntimeCard| {
        let request = RelayRequest {
            card,
            to: ra.clone(),
            execution: id.clone(),
            after: 0,
            wait_ms: 0,
            ts: majordomus_cli::mesh::protocol::now(),
            nonce: majordomus_cli::mesh::link::fresh_token(),
        };
        let signed = sign(
            signer,
            Domain::RelayRequest,
            serde_json::to_value(request).unwrap(),
        );
        post(&sa, RELAY_PATH, &serde_json::to_value(signed).unwrap())
    };
    let (status, untrusted) = relay(
        &stranger,
        card(&stranger.public.public_key, "00000000000000b1"),
    );
    assert_eq!(
        status, 200,
        "a refusal is a reply that arrived: {untrusted}"
    );
    assert_eq!(
        untrusted["refusal"]["code"],
        json!("untrusted"),
        "{untrusted}"
    );
    assert!(untrusted.get("signed").is_none(), "nothing is read for it");
    let (_, garbage) = post(&sa, RELAY_PATH, &json!({ "body": {}, "sig": "" }));
    assert_eq!(garbage["refusal"]["code"], json!("malformed"), "{garbage}");

    // one run admits a bounded number of relays — the viewer's own follower holds one of
    // them — and the next is told why
    let viewer = identity(&b.state);
    for n in 1..MAX_RELAYS_PER_EXECUTION {
        let (_, read) = relay(&viewer, card(&b.key, &format!("{:016x}", 0xc0 + n)));
        assert_eq!(
            read["signed"]["body"]["relays"],
            json!(n + 1),
            "relay {n}: {read}"
        );
    }
    let (_, full) = relay(&viewer, card(&b.key, "00000000000000ff"));
    assert_eq!(full["refusal"]["code"], json!("capacity"), "{full}");
    assert!(
        full["refusal"]["detail"]
            .as_str()
            .unwrap()
            .contains("MAX_RELAYS_PER_EXECUTION"),
        "{full}"
    );
    // and every refusal is listed with the origin's refused link messages
    let refused = cooperation(&sa)["refused"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        refused
            .iter()
            .any(|r| r["refusal"]["code"] == json!("untrusted")),
        "{refused:?}"
    );
}

#[test]
fn a_caller_beyond_loopback_is_refused_by_the_routers_reason() {
    let f = Fixture::new();
    let app = common::load_app(&f);
    let router = Router::new(app.context.clone(), "test");
    let from = |req: Request| req.with_remote(Some(LAN.parse::<IpAddr>().unwrap()));
    let upgrade = |target: &str| {
        Request::parse_target("GET", target, vec![]).with_headers(vec![
            ("Upgrade".into(), "websocket".into()),
            ("Connection".into(), "Upgrade".into()),
            (
                "Sec-WebSocket-Key".into(),
                "dGhlIHNhbXBsZSBub25jZQ==".into(),
            ),
            ("Sec-WebSocket-Version".into(), "13".into()),
        ])
    };
    let id = "x-20261201T000000Z-0a1b2c3d";
    match router.websocket(&from(upgrade(&format!("/events?execution={id}")))) {
        Some(Err(refused)) => {
            assert_eq!(refused.status, 403);
            assert!(refused
                .body
                .text()
                .contains("only a caller on this machine"));
        }
        _ => panic!("the live channel answers a remote caller"),
    }
    // the reads of executions, and every writer that could start, cancel or follow one
    for (method, path) in [
        ("GET", format!("/api/v1/executions/get?id={id}")),
        ("GET", format!("/api/v1/executions/events?id={id}")),
        ("GET", "/api/v1/executions".to_string()),
        ("POST", "/api/v1/executions/start".to_string()),
        ("POST", "/api/v1/executions/cancel".to_string()),
        ("POST", "/api/v1/executions/follow".to_string()),
        ("POST", "/api/v1/devtask/start".to_string()),
    ] {
        let response = router.handle(&from(Request::parse_target(method, &path, vec![])));
        assert_eq!(
            response.status,
            403,
            "{method} {path}: {}",
            response.body.text()
        );
        let body: Value = serde_json::from_str(&response.body.text()).unwrap();
        assert_eq!(body["error"]["code"], json!("forbidden"), "{path}");
    }
    // the relay is admitted by its signature, not by the address: here, with no mesh, it is
    // answered that cooperation does not run
    let relay = Request::parse_target("POST", RELAY_PATH, br#"{"body":{},"sig":""}"#.to_vec());
    let answered = router.handle(&from(relay));
    assert_eq!(answered.status, 200, "{}", answered.body.text());
    assert!(
        answered.body.text().contains("not_active"),
        "{}",
        answered.body.text()
    );
    // and from this machine, without a mesh, nothing is followed
    let follow = Request::parse_target(
        "POST",
        "/api/v1/executions/follow",
        json!({ "execution": id, "node": "n" })
            .to_string()
            .into_bytes(),
    );
    let refused = router.handle(&follow);
    let body: Value = serde_json::from_str(&refused.body.text()).unwrap();
    assert_eq!(body["error"]["code"], json!("refused"), "{body}");
}

#[test]
fn a_viewer_follows_through_the_origins_restart_to_the_same_history() {
    let (a, b) = (Node::new(), Node::new());
    let keys = [a.key.as_str(), b.key.as_str()];
    // the origin dials the viewer, so that it links again from wherever it restarts
    b.declare(&keys, &[]);
    let sb = b.serve();
    a.declare(&keys, &[&sb]);
    let sa = a.serve();
    let ra = runtime_of(&sa);
    wait_until("linked", Duration::from_secs(20), || linked(&sb, &ra));

    let id = demonstrate(&sa, 40, 500);
    follow(&sb, &ra, &id);
    wait_until("a few steps relayed", Duration::from_secs(30), || {
        sb.get(&format!("/api/v1/executions/events?id={id}")).0 == 200
            && history(&sb, &id).len() >= 4
    });
    let mut at_b = Live::open(&sb.address, &format!("/events?execution={id}"));
    crash(sa);
    let sa = a.serve();
    assert_eq!(runtime_of(&sa), ra, "a restart is the same runtime");
    // the run the killed origin held is answered unknown_outcome after its restart, and the
    // viewer's own channel, which never closed, carries it
    let frames = at_b.until("execution.unknown_outcome");
    assert!(!frames.is_empty());
    wait_until(
        "the viewer holds what the origin holds",
        Duration::from_secs(30),
        || history(&sb, &id) == history(&sa, &id),
    );
    let sequences: Vec<u64> = history(&sb, &id)
        .iter()
        .map(|e| e["sequence"].as_u64().unwrap())
        .collect();
    let dense: Vec<u64> = (1..=sequences.len() as u64).collect();
    assert_eq!(
        sequences, dense,
        "no event lost or repeated across the restart"
    );
}
