//! A run's output and steps stream to a client over `/events` as typed execution events, and
//! a cancellation stops the run (I4882).
//!
//! What these tests hold, through a running server and a WebSocket spoken by a client written
//! here, as the page's Implement panel follows a run:
//! - the fixture worker's lines (test/fixtures/ui-implement/worker.sh, never a provider)
//!   arrive as `execution.log` events in the order it wrote them, while it still runs, each
//!   one bounded, its standard error marked as such, and a credential planted in the node's
//!   environment, which the worker prints on purpose, replaced before the line is an event;
//! - the run's steps arrive as `execution.step.started` (and, once it ends,
//!   `execution.step.completed`);
//! - a cancellation from another origin is refused by the server and stops nothing;
//! - a cancellation from the server's own page ends the run as cancelled, the worker's whole
//!   process group is gone (asked by the exact id the worker wrote, never by a pattern), and
//!   the issue's claim is settled released before the last event.
//!
//! They prove the criterion
//! `any-work-is-implemented-from-the-ui-through-the-mesh#the-output-streams-to-the-browser`.

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{Fixture, Served};
use serde_json::{json, Value};

const PLANTED: &str = "planted-credential-4882-plugh";

/// A WebSocket client: enough of RFC 6455 to read what this server writes.
struct Live {
    stream: TcpStream,
    buffer: Vec<u8>,
}

impl Live {
    /// Open the channel and return once the server has said `stream.ready`.
    fn open(address: &str, target: &str) -> Live {
        let mut stream = TcpStream::connect(address).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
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
        assert!(head.starts_with(b"HTTP/1.1 101"), "{head:?}");
        let mut live = Live {
            stream,
            buffer: Vec::new(),
        };
        let ready = live.next().expect("the first frame");
        assert_eq!(ready["type"], "stream.ready", "{ready}");
        live
    }

    /// The next text frame, as JSON; `None` when the connection ended or nothing arrived.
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
                    continue; // a ping or a close: not a message
                }
            }
            let mut chunk = [0u8; 8192];
            match self.stream.read(&mut chunk) {
                Ok(0) | Err(_) => return None,
                Ok(n) => self.buffer.extend_from_slice(&chunk[..n]),
            }
        }
    }

    /// Read execution events until `stop` holds of one, each with when it arrived.
    fn until(&mut self, stop: impl Fn(&Value) -> bool) -> Vec<(Instant, Value)> {
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut seen = Vec::new();
        while Instant::now() < deadline {
            let Some(frame) = self.next() else { break };
            if frame["type"]
                .as_str()
                .is_some_and(|t| t.starts_with("stream."))
            {
                continue;
            }
            let done = stop(&frame);
            seen.push((Instant::now(), frame));
            if done {
                return seen;
            }
        }
        panic!("the stream ended first: {seen:?}");
    }
}

fn worker() -> PathBuf {
    std::fs::canonicalize(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/ui-implement/worker.sh"),
    )
    .unwrap()
}

/// The common fixture, its intent's plan critiqued so that its work may start, and a mesh that
/// runs in the server and links nobody (the declaration of cases 3067, 4003 and 4004), so that
/// a run holds the issue's claim.
fn fixture() -> Fixture {
    let f = Fixture::new();
    f.write(
        ".ai/repo/mesh/majordomus.yaml",
        "schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\nmulticast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: tofu\ncooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 30\n  repository: execution-output-stream\n",
    );
    f.write(
        ".ai/repo/project/critiques/fixture-intent.yaml",
        "intent: fixture-intent
reviewed_at: HEAD
reviewed_by: the test
findings:
  - id: thin
    class: insufficient_work
    subject: fixture-intent#the-case-passes
    finding: The work is thin.
    blocking: true
    resolution:
      state: planned
      issue: I0001
",
    );
    f.commit("the plan is critiqued and the mesh declared");
    f
}

/// A POST from `origin`, or from the server's own page when `origin` is `None`.
fn post(s: &Served, target: &str, body: &Value, origin: Option<&str>) -> (u16, Value) {
    let own = format!("http://{}", s.address);
    let (status, _, text) = s.request_with(
        "POST",
        target,
        Some(&body.to_string()),
        &[("Origin", origin.unwrap_or(&own))],
    );
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// A confirmed start of `issue`, through the preview the page asks first: its execution id.
fn implement(s: &Served, issue: &str) -> String {
    let (status, preview) = post(
        s,
        "/api/v1/devtask/start",
        &json!({ "kind": "issue", "id": issue }),
        None,
    );
    assert_eq!(status, 200, "{preview}");
    let token = preview["confirmation"]["token"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, started) = post(
        s,
        "/api/v1/devtask/start",
        &json!({ "kind": "issue", "id": issue, "confirmation": token }),
        None,
    );
    assert_eq!(status, 200, "{started}");
    assert_eq!(started["started"][0]["standing"], "started", "{started}");
    started["started"][0]["execution"]["id"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Whether any process of the group `pgid` is alive, asked by that exact id (`killpg(2)` with
/// no signal).
fn group_alive(pgid: &str) -> bool {
    let pgid: libc::pid_t = pgid.parse().unwrap();
    // SAFETY: signal 0 delivers nothing; it only asks whether the group has a member
    unsafe { libc::killpg(pgid, 0) == 0 }
}

fn log_lines(frames: &[(Instant, Value)]) -> Vec<(Instant, String, String)> {
    frames
        .iter()
        .filter(|(_, f)| f["type"] == "execution.log")
        .map(|(at, f)| {
            (
                *at,
                f["data"]["stream"].as_str().unwrap().to_string(),
                f["data"]["message"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[test]
fn a_run_streams_its_lines_in_order_bounded_and_scrubbed_and_cancel_stops_its_process_group() {
    let f = fixture();
    let adapter = worker();
    let state = f.parent().join("xdg-state");
    let s = Served::start_with_env(
        &f.root(),
        &["--discovery", "filesystem"],
        &[
            ("XDG_STATE_HOME", state.to_str().unwrap()),
            ("MAJORDOMUS_WORKER_ADAPTER", adapter.to_str().unwrap()),
            ("GH_TOKEN", PLANTED),
            // this machine's room is not what is under test
            ("MAJORDOMUS_MIN_FREE_MB", "0"),
            ("MAJORDOMUS_MAX_BUILDERS", "0"),
            ("MAJORDOMUS_MIN_AVAILABLE_MEM_GIB", "0"),
        ],
    );
    let id = implement(&s, "I0001");
    let mut live = Live::open(&s.address, &format!("/events?execution={id}"));

    // the lines, live: the worker waits after its last line until it is stopped
    let frames = live.until(|f| f["data"]["message"] == "waiting to be cancelled");
    let (_, now) = s.get(&format!("/api/v1/executions/get?id={id}"));
    assert_eq!(now["state"], "running", "streamed while it runs: {now}");
    let sequences: Vec<u64> = frames
        .iter()
        .map(|(_, f)| f["sequence"].as_u64().unwrap())
        .collect();
    assert!(
        sequences.windows(2).all(|w| w[1] == w[0] + 1),
        "dense and in order: {sequences:?}"
    );
    let steps: Vec<&Value> = frames
        .iter()
        .filter(|(_, f)| f["type"] == "execution.step.started")
        .map(|(_, f)| &f["data"]["name"])
        .collect();
    assert_eq!(steps, [&json!("work")], "{frames:?}");
    let held = frames
        .iter()
        .filter(|(_, f)| f["type"] == "execution.issue_claim")
        .map(|(_, f)| f["data"]["standing"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        held.last(),
        Some(&"held"),
        "the run holds the issue's claim: {held:?}"
    );
    let lines = log_lines(&frames);
    let stdout: Vec<&str> = lines
        .iter()
        .filter(|(_, stream, _)| stream == "stdout")
        .map(|(_, _, m)| m.as_str())
        .collect();
    assert_eq!(
        &stdout[..3],
        [
            "line 1 of the work on I0001",
            "line 2 of the work on I0001",
            "line 3 of the work on I0001",
        ]
    );
    assert_eq!(
        stdout[3], "the worker sees GH_TOKEN=«credential»",
        "{stdout:?}"
    );
    assert_eq!(stdout.last(), Some(&"waiting to be cancelled"));
    assert!(lines
        .iter()
        .any(|(_, stream, m)| stream == "stderr" && m == "line 4 goes to standard error"));
    // each line is bounded: the 5005-character line is cut, and says so
    let long = stdout.iter().find(|m| m.starts_with("long:")).unwrap();
    assert!(long.chars().count() <= 2_000, "{}", long.chars().count());
    assert!(long.ends_with('…'), "the cut is marked");
    // arriving as written, a fifth of a second apart, never in one batch at the end
    let first = lines.iter().find(|l| l.2.starts_with("line 1")).unwrap().0;
    let last = lines
        .iter()
        .find(|l| l.2 == "waiting to be cancelled")
        .unwrap()
        .0;
    assert!(
        last.duration_since(first) >= Duration::from_millis(500),
        "the lines arrived together: {:?}",
        last.duration_since(first)
    );
    let worktree = now["input"]["worktree"].as_str().unwrap();
    let pid = std::fs::read_to_string(Path::new(worktree).join("worker.pid")).unwrap();
    let pid = pid.trim();
    assert!(group_alive(pid), "the worker's group runs");

    // another origin may not stop it
    let (status, refusal) = post(
        &s,
        "/api/v1/executions/cancel",
        &json!({ "id": id }),
        Some("https://evil.example"),
    );
    assert_eq!(status, 403, "{refusal}");
    assert!(
        refusal["error"]["message"]
            .as_str()
            .unwrap()
            .contains("origin 'https://evil.example' is refused"),
        "{refusal}"
    );
    let (_, still) = s.get(&format!("/api/v1/executions/get?id={id}"));
    assert_eq!(still["state"], "running", "{still}");

    // the page's own Cancel stops it, its process group with it, and its claim is released
    let (status, asked) = post(&s, "/api/v1/executions/cancel", &json!({ "id": id }), None);
    assert_eq!(status, 200, "{asked}");
    let end = live.until(|f| f["type"] == "execution.cancelled");
    let kinds: Vec<&str> = end
        .iter()
        .map(|(_, f)| f["type"].as_str().unwrap())
        .collect();
    assert!(kinds.contains(&"execution.cancelling"), "{kinds:?}");
    let work_done = end
        .iter()
        .find(|(_, f)| f["type"] == "execution.step.completed")
        .map(|(_, f)| f["data"].clone())
        .unwrap();
    assert_eq!(work_done["name"], "work");
    assert_eq!(work_done["ok"], false);
    let claim = end
        .iter()
        .rev()
        .find(|(_, f)| f["type"] == "execution.issue_claim")
        .map(|(_, f)| f["data"].clone())
        .unwrap_or_else(|| panic!("no claim settled: {kinds:?}"));
    assert_eq!(claim["standing"], "released", "{claim}");
    // killed at once; a member reparented to init is gone once init has reaped it
    let reaped = Instant::now() + Duration::from_secs(10);
    while group_alive(pid) && Instant::now() < reaped {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!group_alive(pid), "the worker's process group is gone");
    let (_, after) = s.get(&format!("/api/v1/executions/get?id={id}"));
    assert_eq!(after["state"], "cancelled");

    // the planted credential is in no event of the run
    let (_, history) = s.get(&format!("/api/v1/executions/events?id={id}&limit=1000"));
    assert!(!history.to_string().contains(PLANTED), "{history}");
    // nor in the journal a restart reads it back from (I4480), which holds the scrubbed line
    let journal =
        std::fs::read_to_string(f.path(&format!(".ai/local/state/executions/{id}.jsonl"))).unwrap();
    assert!(
        journal.contains("the worker sees GH_TOKEN=«credential»"),
        "{journal}"
    );
    assert!(!journal.contains(PLANTED), "{journal}");
    let _ = std::fs::remove_dir_all(f.container());
}
