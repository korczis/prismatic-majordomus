//! Nothing of a run is lost silently (I4885): a worker killed mid-run, and a server killed
//! mid-run and started again, through a real server, its journal and the fixture worker
//! (test/fixtures/ui-implement/worker.sh, never a provider).
//!
//! What these tests hold:
//! - a worker killed mid-run by a signal the run did not send ends the run `failed`, its error
//!   saying `interrupted:`, with every line it wrote kept, and the issue's claim released;
//! - a server killed mid-run leaves its run to the next server, which answers it as
//!   `unknown_outcome` with every kept event and runs nothing again; the worker the killed
//!   server left running is stopped by the next one, through the exact pid it named in
//!   `<id>.worker.pid`, and that is said on the run (`worker_stopped`);
//! - an idempotency key sent again after the restart, with the same input, is answered the
//!   execution it started, not refused;
//! - `executions.reconcile` reads what the lost run left behind and says what it found: here
//!   origin holds no branch of it and no push was kept, so it ends `failed` (`not_delivered`);
//! - implementing again starts a new execution under the next attempt's key once the lost
//!   run's claim has run out, and the first attempt's record is unchanged.
//!
//! They prove the criterion
//! `any-work-is-implemented-from-the-ui-through-the-mesh#nothing-is-lost-silently`.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{Fixture, Served};
use serde_json::{json, Value};

fn worker() -> PathBuf {
    std::fs::canonicalize(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/ui-implement/worker.sh"),
    )
    .unwrap()
}

/// The common fixture, its intent's plan critiqued so its work may start, a mesh that runs in
/// the server and links nobody with claims that run out in three seconds, and `origin`, a
/// local bare remote holding the trunk.
fn fixture() -> Fixture {
    let f = Fixture::new();
    f.write(
        ".ai/repo/mesh/majordomus.yaml",
        "schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\nmulticast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: tofu\ncooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 3\n  repository: execution-resilience\n",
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
    let origin = f.parent().join("origin.git");
    let made = std::process::Command::new("git")
        .args(["init", "-q", "--bare"])
        .arg(&origin)
        .status()
        .unwrap();
    assert!(made.success());
    f.git(&["remote", "add", "origin", origin.to_str().unwrap()]);
    f.git(&["push", "-q", "origin", "HEAD:refs/heads/master"]);
    f
}

/// A server of the fixture with the fixture worker as this node's adapter.
fn serve(f: &Fixture) -> Served {
    let adapter = worker();
    let state = f.parent().join("xdg-state");
    Served::start_with_env(
        &f.root(),
        &["--discovery", "filesystem"],
        &[
            ("XDG_STATE_HOME", state.to_str().unwrap()),
            ("MAJORDOMUS_WORKER_ADAPTER", adapter.to_str().unwrap()),
            // this machine's room is not what is under test
            ("MAJORDOMUS_MIN_FREE_MB", "0"),
            ("MAJORDOMUS_MAX_BUILDERS", "0"),
            ("MAJORDOMUS_MIN_AVAILABLE_MEM_GIB", "0"),
        ],
    )
}

/// A POST from the server's own page.
fn post(s: &Served, target: &str, body: &Value) -> (u16, Value) {
    let own = format!("http://{}", s.address);
    let (status, _, text) =
        s.request_with("POST", target, Some(&body.to_string()), &[("Origin", &own)]);
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// A confirmed start through the preview a page asks first: the answer for the one issue.
fn implement(s: &Served, body: Value) -> Result<Value, Value> {
    let (status, preview) = post(s, "/api/v1/devtask/start", &body);
    assert_eq!(status, 200, "{preview}");
    let Some(token) = preview["confirmation"]["token"].as_str() else {
        return Err(preview);
    };
    let mut confirmed = body;
    confirmed["confirmation"] = json!(token);
    let (status, started) = post(s, "/api/v1/devtask/start", &confirmed);
    assert_eq!(status, 200, "{started}");
    match started["started"].get(0) {
        Some(one) => Ok(one.clone()),
        None => Err(started),
    }
}

fn get(s: &Served, id: &str) -> Value {
    s.get(&format!("/api/v1/executions/get?id={id}")).1
}

fn events(s: &Served, id: &str) -> Vec<Value> {
    let (_, page) = s.get(&format!("/api/v1/executions/events?id={id}&limit=500"));
    page["events"].as_array().cloned().unwrap_or_default()
}

/// Poll until `holds` of the execution, at most a minute.
fn until(s: &Served, id: &str, holds: impl Fn(&Value, &[Value]) -> bool) -> Value {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let now = get(s, id);
        if holds(&now, &events(s, id)) {
            return now;
        }
        assert!(Instant::now() < deadline, "{id} never got there: {now}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn said(events: &[Value], message: &str) -> bool {
    events
        .iter()
        .any(|e| e["type"] == "execution.log" && e["data"]["message"] == message)
}

/// Whether any process of the group `pgid` is alive, asked by that exact id.
fn group_alive(pgid: libc::pid_t) -> bool {
    // SAFETY: signal 0 delivers nothing; it only asks whether the group has a member
    unsafe { libc::killpg(pgid, 0) == 0 }
}

/// The pid the fixture worker of a run wrote, once it is there.
fn worker_pid(run: &Value) -> libc::pid_t {
    let file = Path::new(run["input"]["worktree"].as_str().unwrap()).join("worker.pid");
    std::fs::read_to_string(file)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

fn gone_within(pgid: libc::pid_t, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while group_alive(pgid) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    !group_alive(pgid)
}

#[test]
fn a_worker_killed_mid_run_ends_the_run_interrupted_with_every_kept_line_and_its_claim_released() {
    let f = fixture();
    let s = serve(&f);
    let started = implement(&s, json!({ "kind": "issue", "id": "I0001" })).unwrap();
    let id = started["execution"]["id"].as_str().unwrap().to_string();
    let running = until(&s, &id, |_, e| said(e, "waiting to be cancelled"));
    let pid = worker_pid(&running);
    // killed from outside, by the exact id it wrote: not a stop this run asked for
    // SAFETY: killpg(2) on the group the fixture worker leads
    unsafe { libc::killpg(pid, libc::SIGKILL) };
    let ended = until(&s, &id, |now, _| now["state"] == "failed");
    let message = ended["error"]["message"].as_str().unwrap();
    assert!(message.starts_with("interrupted: "), "{message}");
    let kept = events(&s, &id);
    for line in [
        "line 1 of the work on I0001",
        "line 2 of the work on I0001",
        "line 3 of the work on I0001",
        "waiting to be cancelled",
    ] {
        assert!(said(&kept, line), "{line} was not kept: {kept:?}");
    }
    let claim = kept
        .iter()
        .rev()
        .find(|e| e["type"] == "execution.issue_claim")
        .unwrap();
    assert_eq!(claim["data"]["standing"], "released", "{claim}");
    assert!(gone_within(pid, Duration::from_secs(10)));
    let _ = std::fs::remove_dir_all(f.container());
}

#[test]
fn a_server_killed_mid_run_is_answered_by_the_next_and_nothing_is_lost_or_run_again() {
    let f = fixture();
    let mut first = serve(&f);
    let started = implement(&first, json!({ "kind": "issue", "id": "I0001" })).unwrap();
    assert_eq!(started["idempotency_key"], "implement-I0001");
    let id = started["execution"]["id"].as_str().unwrap().to_string();
    let running = until(&first, &id, |_, e| said(e, "waiting to be cancelled"));
    let pid = worker_pid(&running);
    // the server names the worker beside its journal, by the same exact pid
    let named = f.path(&format!(".ai/local/state/executions/{id}.worker.pid"));
    let record: Value = serde_json::from_str(&std::fs::read_to_string(&named).unwrap()).unwrap();
    assert_eq!(record["pid"], json!(pid));
    // a keyed start of another execution, sent once before the kill
    let keyed = json!({
        "capability": "executions.demonstrate",
        "input": { "steps": 600, "delay_ms": 100 },
        "idempotency_key": "retry-after-restart",
    });
    let (status, demo) = post(&first, "/api/v1/executions/start", &keyed);
    assert_eq!(status, 200, "{demo}");
    let demo = demo["id"].as_str().unwrap().to_string();

    // the server is killed; its worker keeps running with nobody reading its output
    drop(first.child.stdin.take());
    first.child.kill().unwrap();
    first.child.wait().unwrap();
    assert!(group_alive(pid), "a killed server leaves its worker behind");

    let s = serve(&f);
    assert!(
        gone_within(pid, Duration::from_secs(10)),
        "the next server stopped the worker it was left"
    );
    assert!(!named.exists(), "settled, and no longer named");
    let lost = get(&s, &id);
    assert_eq!(lost["state"], "unknown_outcome", "{lost}");
    let codes: Vec<&str> = lost["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"worker_stopped"), "{codes:?}");
    let kept = events(&s, &id);
    assert!(said(&kept, "line 1 of the work on I0001"), "{kept:?}");
    assert!(said(&kept, "waiting to be cancelled"));
    assert_eq!(
        kept.last().unwrap()["type"],
        "execution.unknown_outcome",
        "{kept:?}"
    );
    let starts = |e: &[Value]| {
        e.iter()
            .filter(|e| e["type"] == "execution.started")
            .count()
    };
    assert_eq!(starts(&kept), 1);

    // the key sent again with the same input is that execution; with another, refused
    let (status, again) = post(&s, "/api/v1/executions/start", &keyed);
    assert_eq!(status, 200, "{again}");
    assert_eq!(
        (again["id"].as_str(), again["deduplicated"].as_bool()),
        (Some(demo.as_str()), Some(true))
    );
    let mut other = keyed.clone();
    other["input"]["steps"] = json!(1);
    let (status, refused) = post(&s, "/api/v1/executions/start", &other);
    assert_eq!(status, 409, "{refused}");

    // a plain Implement is answered the lost run, and nothing runs it again
    let plain = implement(&s, json!({ "kind": "issue", "id": "I0001" })).unwrap();
    assert_eq!(plain["standing"], "deduplicated", "{plain}");
    assert_eq!(plain["execution"]["id"], json!(id));

    // what it left behind is read: origin holds no branch of it, and no push was kept
    let (status, reconciled) = post(&s, "/api/v1/executions/reconcile", &json!({ "id": id }));
    assert_eq!(status, 200, "{reconciled}");
    assert_eq!(reconciled["outcome"], "failed", "{reconciled}");
    assert!(reconciled["found"]
        .to_string()
        .contains("origin holds no branch"));
    let settled = get(&s, &id);
    assert_eq!(settled["error"]["code"], "not_delivered", "{settled}");
    assert_eq!(starts(&events(&s, &id)), 1, "reconciling ran nothing");

    // implementing again is a new execution under the next attempt's key, once the lost
    // run's claim has run out; the first attempt's record is unchanged
    let deadline = Instant::now() + Duration::from_secs(30);
    let next = loop {
        match implement(&s, json!({ "kind": "issue", "id": "I0001", "again": true })) {
            Ok(one) if one["standing"] == "started" => break one,
            other => {
                assert!(Instant::now() < deadline, "never started again: {other:?}");
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    };
    assert_eq!(
        next["idempotency_key"], "implement-I0001-attempt-2",
        "{next}"
    );
    let next_id = next["execution"]["id"].as_str().unwrap().to_string();
    assert_ne!(next_id, id);
    assert_eq!(
        get(&s, &id),
        settled,
        "the first attempt's record is unchanged"
    );
    until(&s, &next_id, |_, e| said(e, "waiting to be cancelled"));
    let (status, _) = post(&s, "/api/v1/executions/cancel", &json!({ "id": next_id }));
    assert_eq!(status, 200);
    until(&s, &next_id, |now, _| now["state"] == "cancelled");
    drop(s);
    let _ = std::fs::remove_dir_all(f.container());
}
