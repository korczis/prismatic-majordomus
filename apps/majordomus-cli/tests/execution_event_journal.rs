//! A reload or a late viewer replays a run's events from I4480's journal past the memory bound,
//! then follows live, and a dropped range is named (I4883).
//!
//! A real server with small event bounds (`MAJORDOMUS_EXECUTION_MAX_EVENTS`,
//! `MAJORDOMUS_EXECUTION_JOURNAL_EVENTS`), real HTTP and a WebSocket spoken by a client written
//! here, as the Implement panel follows a run:
//! - a run that emitted more events than memory holds is replayed over `/events?after=0` from
//!   its first event, in order, then live, with no gap and no event twice at the seam;
//! - one that emitted more than its journal keeps is replayed from the first kept event, and
//!   `stream.ready` and `executions.events` name the range the bound dropped, by sequence;
//! - one long run keeps its own bound and pushes no other run's events out;
//! - after the server is killed and started again, the run's channel replays its kept events and
//!   then its `unknown_outcome`.

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use common::{Fixture, Served};
use serde_json::{json, Value};

/// A WebSocket client: enough of RFC 6455 to read what this server writes.
struct Live {
    stream: TcpStream,
    buffer: Vec<u8>,
    ready: Value,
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
            ready: Value::Null,
        };
        live.ready = live.next().expect("the first frame");
        assert_eq!(live.ready["type"], "stream.ready", "{}", live.ready);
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

    /// The execution events read until one of `types` arrives.
    fn until(&mut self, types: &[&str]) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut seen = Vec::new();
        while Instant::now() < deadline {
            let Some(frame) = self.next() else { break };
            let kind = frame["type"].as_str().unwrap_or_default().to_string();
            if kind.starts_with("stream.") {
                continue;
            }
            seen.push(frame);
            if types.contains(&kind.as_str()) {
                return seen;
            }
        }
        panic!("the stream ended first: {} frames", seen.len());
    }
}

fn sequences(frames: &[Value]) -> Vec<u64> {
    frames
        .iter()
        .map(|f| f["sequence"].as_u64().unwrap())
        .collect()
}

/// A server whose memory keeps `memory` events of a run and whose journal keeps `journal`.
fn bounded(f: &Fixture, memory: usize, journal: usize) -> Served {
    Served::start_with_env(
        &f.root(),
        &[],
        &[
            ("MAJORDOMUS_EXECUTION_MAX_EVENTS", &memory.to_string()),
            ("MAJORDOMUS_EXECUTION_JOURNAL_EVENTS", &journal.to_string()),
        ],
    )
}

fn start(s: &Served, steps: u64, delay_ms: u64) -> String {
    let body = json!({
        "capability": "executions.demonstrate",
        "input": { "steps": steps, "delay_ms": delay_ms },
    })
    .to_string();
    let (status, _, text) = s.request("POST", "/api/v1/executions/start", Some(&body));
    assert_eq!(status, 200, "{text}");
    let started: Value = serde_json::from_str(&text).unwrap();
    started["id"].as_str().unwrap().to_string()
}

fn until_state(s: &Served, id: &str, want: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let (_, now) = s.get(&format!("/api/v1/executions/get?id={id}"));
        if now["state"] == want {
            return now;
        }
        assert!(Instant::now() < deadline, "never {want}: {now}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_late_viewer_replays_past_the_memory_bound_then_follows_live_with_no_seam() {
    let f = Fixture::new();
    let s = bounded(&f, 10, 400);
    // a run that is still going when the viewer joins, with far more events than memory holds
    let id = start(&s, 40, 60);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let (_, now) = s.get(&format!("/api/v1/executions/get?id={id}"));
        if now["last_sequence"].as_u64().unwrap() > 40 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the run never went past the bound: {now}"
        );
        std::thread::sleep(Duration::from_millis(30));
    }
    let mut late = Live::open(&s.address, &format!("/events?execution={id}"));
    assert_eq!(late.ready["data"]["truncated"], false, "{}", late.ready);
    assert!(
        late.ready["data"].get("dropped").is_none(),
        "{}",
        late.ready
    );
    let frames = late.until(&["execution.completed"]);
    let seen = sequences(&frames);
    assert_eq!(
        seen.first(),
        Some(&1),
        "from the first event, past the bound"
    );
    assert!(
        seen.windows(2).all(|w| w[1] == w[0] + 1),
        "no gap and nothing twice at the seam: {seen:?}"
    );
    let (_, done) = s.get(&format!("/api/v1/executions/get?id={id}"));
    assert_eq!(seen.last().copied(), done["last_sequence"].as_u64());
    // a reload after the end reads the same run from the journal, page by page
    let (_, page) = s.get(&format!(
        "/api/v1/executions/events?id={id}&after=0&limit=25"
    ));
    assert_eq!(page["events"][0]["sequence"], 1);
    assert_eq!(page["more"], true);
    assert!(page.get("dropped").is_none(), "{page}");
    let mut reload = Live::open(&s.address, &format!("/events?execution={id}"));
    let again = sequences(&reload.until(&["execution.completed"]));
    assert_eq!(again, seen, "a reload reads what the late viewer read");
}

#[test]
fn what_the_journal_dropped_is_named_on_the_socket_and_in_the_history() {
    let f = Fixture::new();
    let s = bounded(&f, 5, 20);
    let short = start(&s, 1, 0);
    until_state(&s, &short, "succeeded");
    let long = start(&s, 30, 0);
    let done = until_state(&s, &long, "succeeded");
    let last = done["last_sequence"].as_u64().unwrap();

    let mut live = Live::open(&s.address, &format!("/events?execution={long}"));
    let data = &live.ready["data"];
    assert_eq!(data["truncated"], true, "{data}");
    let dropped = &data["dropped"][0];
    assert_eq!(dropped["execution_id"], long.as_str(), "{data}");
    assert_eq!(dropped["from"], 1, "{data}");
    let to = dropped["to"].as_u64().unwrap();
    let frames = live.until(&["execution.completed"]);
    let seen = sequences(&frames);
    assert_eq!(
        seen.first(),
        Some(&(to + 1)),
        "the replay starts right after the range"
    );
    assert_eq!(seen.last(), Some(&last));
    assert!(
        seen.len() <= 20 && seen.len() > 5,
        "the journal's bound: {}",
        seen.len()
    );
    let (_, history) = s.get(&format!("/api/v1/executions/events?id={long}"));
    assert_eq!(
        history["dropped"],
        json!({ "from": 1, "to": to }),
        "{history}"
    );
    assert_eq!(history["truncated"], true);

    // the long run pushed nothing of the short one out
    let (_, kept) = s.get(&format!("/api/v1/executions/events?id={short}"));
    assert_eq!(kept["events"][0]["sequence"], 1, "{kept}");
    assert!(kept.get("dropped").is_none(), "{kept}");
    for id in [&short, &long] {
        let file = f.path(&format!(".ai/local/state/executions/{id}.jsonl"));
        let events = std::fs::read_to_string(file)
            .unwrap()
            .lines()
            .filter(|l| l.contains("\"event\""))
            .count();
        assert!(events <= 20, "{id} holds {events} events");
    }
}

#[test]
fn after_a_restart_the_channel_replays_the_kept_events_then_the_unknown_outcome() {
    let f = Fixture::new();
    let mut s = bounded(&f, 5, 400);
    let id = start(&s, 50, 10_000);
    until_state(&s, &id, "running");
    let mut before = Live::open(&s.address, &format!("/events?execution={id}"));
    let seen_before = sequences(&before.until(&["execution.step.started"]));
    s.child.kill().unwrap();
    s.child.wait().unwrap();
    drop(s.child.stdin.take());

    let s = bounded(&f, 5, 400);
    let mut after = Live::open(&s.address, &format!("/events?execution={id}"));
    let frames = after.until(&["execution.unknown_outcome"]);
    let seen = sequences(&frames);
    assert_eq!(seen.first(), Some(&1), "{seen:?}");
    assert!(seen.windows(2).all(|w| w[1] == w[0] + 1), "{seen:?}");
    assert!(
        seen.starts_with(&seen_before),
        "what was seen before the kill is replayed first"
    );
    assert_eq!(
        frames.last().unwrap()["data"]["error"]["code"],
        "unavailable",
        "{:?}",
        frames.last()
    );
    // and a reconnection from the cursor of the kill reads only the restart's own answer
    let cursor = seen_before.last().unwrap();
    let mut resumed = Live::open(
        &s.address,
        &format!("/events?execution={id}&after={cursor}"),
    );
    let rest = sequences(&resumed.until(&["execution.unknown_outcome"]));
    assert_eq!(rest.first(), Some(&(cursor + 1)));
}
