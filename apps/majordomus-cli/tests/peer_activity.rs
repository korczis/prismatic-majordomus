//! A busy peer is not a stalled peer (I5055).
//!
//! The board counts only MCP calls as progress. A client working through shell loops or a
//! long `git push` makes none for half an hour, and was escalated as stalled. The board now
//! also reads the client's process tree. These are the end-to-end proofs, with real child
//! processes standing in for the client pid: one that burns CPU, one that sleeps, and one
//! claiming to live on another machine.

mod common;

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use common::{Fixture, Served};

const HOST: &str = "i5055-test-host";

/// A child process that is killed with the test.
struct Fake(Child);

impl Fake {
    fn busy() -> Self {
        Fake(
            Command::new("sh")
                .args(["-c", "while :; do :; done"])
                .stdout(Stdio::null())
                .spawn()
                .expect("spawn a busy loop"),
        )
    }
    fn sleeping() -> Self {
        Fake(
            Command::new("sleep")
                .arg("600")
                .stdout(Stdio::null())
                .spawn()
                .expect("spawn sleep"),
        )
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `initialize` as a bridge sends it: carrying the address of the client it fronts.
fn attach(served: &Served, client: &str, host: &str, pid: u32) {
    let body = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": client, "version": "0.0.0" },
            "_meta": { "dev.majordomus/address": { "host": host, "pid": pid } },
        },
    });
    let (status, _, _) =
        served.request("POST", "/mcp", Some(&serde_json::to_string(&body).unwrap()));
    assert_eq!(status, 200, "initialize was not accepted");
}

fn row(board: &Value, client: &str) -> Value {
    board["peers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["client"]["name"] == client)
        .unwrap_or_else(|| panic!("no peer {client}: {board}"))
        .clone()
}

#[test]
fn a_busy_silent_client_is_not_idle_and_a_quiet_one_is() {
    let f = Fixture::new();
    // sample on every read, and call progress stale after one second: the defaults (15 s,
    // the mesh session ttl) are the same code with longer waits
    let served = Served::start_with_env(
        &f.root(),
        &[],
        &[
            ("HOSTNAME", HOST),
            ("MAJORDOMUS_PEER_ACTIVITY_SECS", "0"),
            ("MAJORDOMUS_PEER_STALE_SECS", "1"),
        ],
    );
    let (busy, quiet, abroad) = (Fake::busy(), Fake::sleeping(), Fake::busy());
    attach(&served, "busy-client", HOST, busy.0.id());
    attach(&served, "quiet-client", HOST, quiet.0.id());
    attach(&served, "remote-client", "another-machine", abroad.0.id());
    // none of them makes a call from here on, and progress goes stale
    std::thread::sleep(Duration::from_secs(3));

    let deadline = Instant::now() + Duration::from_secs(60);
    let board = loop {
        let (status, board) = served.get("/api/v1/peers");
        assert_eq!(status, 200);
        if row(&board, "busy-client")["standing"] == "busy_silent" || Instant::now() > deadline {
            break board;
        }
        std::thread::sleep(Duration::from_millis(500));
    };

    let b = row(&board, "busy-client");
    assert_eq!(
        b["standing"], "busy_silent",
        "CPU grew, nobody spoke: {board}"
    );
    assert!(
        b["progress_seconds_ago"].as_u64().unwrap_or(99) >= 1
            || b.get("progress_seconds_ago").is_none(),
        "progress alone would call it stalled: {b}"
    );
    assert!(b["activity_seconds_ago"].as_u64().is_some(), "{b}");

    let q = row(&board, "quiet-client");
    assert_eq!(q["standing"], "idle", "a sleeping tree is idle: {board}");
    assert!(
        q["activity_seconds_ago"].as_u64().is_some(),
        "observed: {q}"
    );

    let r = row(&board, "remote-client");
    assert_eq!(
        r["standing"], "unobserved",
        "another host is not probed: {board}"
    );
    assert!(
        r.get("activity_seconds_ago").is_none(),
        "not observed is absent, never 0: {r}"
    );
}
