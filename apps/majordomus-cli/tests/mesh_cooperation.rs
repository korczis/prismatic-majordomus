//! Mesh cooperation between real processes over real TCP: every test here starts separate
//! `majordomus serve` processes, each with its own repository checkout and its own node
//! identity (its own `XDG_STATE_HOME`, which is what a separate machine is to the mesh),
//! and lets them find each other through a declared seed, link through the signed
//! handshake, and replicate through the signed sync — the same code path a LAN or a
//! tailnet takes, with loopback as the wire. Nothing here is mocked; the in-process
//! transport of the unit tests is not used.
//!
//! What is proven, one test each:
//!
//! - two runtimes link both ways and share sessions, claims, conflicts, reviews and a
//!   handover that lands as a local record (acceptance scenarios A and B);
//! - runtimes of different repositories never form a link, and say why (scenario D);
//! - an untrusted key is refused although it was reachable (discovery is not trust);
//! - a runtime killed without shutdown expires on its peer, its claim stops excluding,
//!   and its restart reconnects as the same runtime without a duplicate (scenario C);
//! - three runtimes in a line converge through the middle one, each event once (E);
//! - malformed, mis-signed and future-protocol messages are typed refusals over HTTP;
//! - two worktrees of one machine are two runtimes under one key, and link;
//! - the command line answers the same state the HTTP surface does.
//!
//! docs/CLAIMS.yaml names this file as the proof of `mesh-cooperation-links`,
//! `mesh-claims-cross-runtime`, `mesh-repository-isolation`, `mesh-liveness-expiry` and
//! `mesh-three-runtime-convergence`; the ids are written here so the link reads from
//! both ends.

mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::{run_in, Fixture, Served};
use serde_json::{json, Value};

use majordomus_cli::mesh::identity::NodeIdentity;
use majordomus_cli::mesh::link::{sign, Domain, Hello, RuntimeCard, HELLO_PATH, SYNC_PATH};

const HEARTBEAT: u64 = 1;
const EXPIRY: u64 = 4;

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
        let key = NodeIdentity::load_or_create(&state.join("majordomus").join("node.json"))
            .expect("a node identity")
            .public
            .public_key;
        Node {
            fixture,
            state,
            key,
        }
    }

    /// A second checkout on the same machine: a new fixture, the same key.
    fn beside(other: &Node) -> Self {
        Node {
            fixture: Fixture::new(),
            state: other.state.clone(),
            key: other.key.clone(),
        }
    }

    fn declare(&self, repository: &str, allow: &[&str], seeds: &[&Served]) {
        let mut yaml = String::from(
            // the tailnet stays quiet: a fixture on a machine that runs Tailscale would
            // otherwise register with the real hubs of the tailnet and meet its siblings there
            "schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\nmulticast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: deny_unknown\n  allow:\n",
        );
        for key in allow {
            yaml.push_str(&format!("    - {key}\n"));
        }
        yaml.push_str(&format!(
            "cooperation:\n  heartbeat_seconds: {HEARTBEAT}\n  expiry_seconds: {EXPIRY}\n  repository: {repository}\n"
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

fn post(s: &Served, path: &str, body: Value) -> (u16, Value) {
    let (status, _, text) = s.request("POST", path, Some(&body.to_string()));
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// How much longer than the written bound to wait. These tests run real servers over real
/// sockets, so every bound here is wall-clock; under coverage instrumentation the same work
/// takes several times as long and a bound that is generous on a developer's machine expires
/// on the runner. `MAJORDOMUS_TEST_PATIENCE` lets the slow environment say so, rather than
/// every bound being written for the slowest one — which would turn a real hang into a
/// ten-minute wait for everybody.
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

fn peers(s: &Served) -> Vec<Value> {
    s.get("/api/v1/mesh/cooperation").1["peers"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn connected(s: &Served) -> usize {
    peers(s)
        .iter()
        .filter(|p| p["state"] == json!("connected"))
        .count()
}

fn state(s: &Served) -> Value {
    s.get("/api/v1/mesh/state?view=full").1["state"].clone()
}

fn claims_in(s: &Served, st: &str) -> Vec<Value> {
    state(s)["claims"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c["state"]["state"] == json!(st))
        .collect()
}

fn runtime_of(s: &Served) -> String {
    s.get("/api/v1/mesh/cooperation").1["runtime"]
        .as_str()
        .expect("an active runtime")
        .to_string()
}

/// Kill a server without shutdown, as a crash or a power cut would.
fn crash(mut s: Served) {
    s.child.kill().expect("kill");
    let _ = s.child.wait();
    drop(s.child.stdin.take());
}

const HANDOVER: &str = "---\nschema_version: 1\ncreated_at: 2026-09-15T12:00:00Z\ntask_id: t-20260915120000-abcd\nprofile: implementation\nowner: \"a\"\nrepository_id: /machine-a/repo/.git\nworktree: /machine-a/repo\nbranch: feature/mesh\nhead: 0123456789abcdef0123456789abcdef01234567\nworking_tree: clean\nchanged_files:\n---\n\n# Objective\nMake the mesh real.\n\n# Current State\nLinks work; the Cockpit does not show them.\n\n# Next Action\nRender the machine tree.\n";

#[test]
fn two_runtimes_link_and_share_sessions_claims_reviews_and_a_handover() {
    // mesh-cooperation-links, mesh-claims-cross-runtime
    let a = Node::new();
    let b = Node::new();
    a.declare("one-repository", &[&a.key, &b.key], &[]);
    let sa = a.serve();
    b.declare("one-repository", &[&a.key, &b.key], &[&sa]);
    let sb = b.serve();

    wait_until(
        "both runtimes hold one connected link",
        Duration::from_secs(15),
        || connected(&sa) == 1 && connected(&sb) == 1,
    );
    let (ra, rb) = (runtime_of(&sa), runtime_of(&sb));
    assert_ne!(ra, rb);
    assert_eq!(
        peers(&sa)[0]["runtime"],
        json!(rb),
        "A holds B, by runtime key"
    );
    assert_eq!(
        peers(&sb)[0]["runtime"],
        json!(ra),
        "B holds A, by runtime key"
    );
    assert_eq!(peers(&sb)[0]["trust"]["state"], json!("trusted"));

    // A session and an exclusive claim on A become visible on B.
    let (status, opened) = post(
        &sa,
        "/api/v1/mesh/sessions",
        json!({"session": "a1", "client": "claude-code", "intent": "implement #184", "issue": "#184", "branch": "feature/mesh"}),
    );
    assert_eq!(status, 200, "{opened}");
    let (status, claimed) = post(
        &sa,
        "/api/v1/mesh/claims",
        json!({"session": "a1", "scope": ["apps/majordomus-cli"], "issue": "#184", "intent": "the link layer"}),
    );
    assert_eq!(status, 200, "{claimed}");
    let claim_key = claimed["key"].as_str().unwrap().to_string();
    wait_until("B sees A's claim held", Duration::from_secs(10), || {
        claims_in(&sb, "held")
            .iter()
            .any(|c| c["key"] == json!(claim_key))
    });
    let sessions = state(&sb)["sessions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        sessions
            .iter()
            .any(|s| s["info"]["issue"] == json!("#184") && s["runtime"] == json!(ra)),
        "B sees A's session and the issue it works on: {sessions:?}"
    );

    // B's conflicting exclusive claim is refused, naming A's claim.
    let (status, refused) = post(
        &sb,
        "/api/v1/mesh/claims",
        json!({"session": "b1", "scope": ["apps"]}),
    );
    assert_eq!(status, 422, "{refused}");
    let message = refused["error"]["message"].as_str().unwrap_or_default();
    assert!(message.starts_with("claim_conflict"), "{message}");
    assert!(
        message.contains(&claim_key),
        "the refusal names the claim it meets: {message}"
    );
    // A non-overlapping claim is fine.
    let (status, _) = post(
        &sb,
        "/api/v1/mesh/claims",
        json!({"session": "b1", "scope": ["docs"]}),
    );
    assert_eq!(status, 200);

    // B asks A for a review; A answers; B sees the answer.
    let (status, requested) = post(
        &sb,
        "/api/v1/mesh/reviews",
        json!({"session": "b1", "subject": "feature/mesh", "issue": "#184", "reviewer": ra}),
    );
    assert_eq!(status, 200, "{requested}");
    let review = requested["key"].as_str().unwrap().to_string();
    wait_until("A sees B's review request", Duration::from_secs(10), || {
        state(&sa)["reviews"]
            .as_array()
            .is_some_and(|r| r.iter().any(|x| x["key"] == json!(review)))
    });
    let (status, _) = post(
        &sa,
        "/api/v1/mesh/reviews/answer",
        json!({"request": review, "session": "a1", "verdict": "approved", "note": "ship it"}),
    );
    assert_eq!(status, 200);
    wait_until("B sees the answer", Duration::from_secs(10), || {
        state(&sb)["reviews"].as_array().is_some_and(|r| {
            r.iter()
                .any(|x| x["key"] == json!(review) && x["state"] == json!("answered"))
        })
    });

    // B asks again, with a body; nobody else may end it, B withdraws it with its result,
    // and A folds the request withdrawn with that result and no answer.
    let (status, requested) = post(
        &sb,
        "/api/v1/mesh/reviews",
        json!({"session": "b1", "subject": "pre-flight", "body": "45 gates\n12 cases"}),
    );
    assert_eq!(status, 200, "{requested}");
    let preflight = requested["key"].as_str().unwrap().to_string();
    wait_until("A sees the request's body", Duration::from_secs(10), || {
        state(&sa)["reviews"].as_array().is_some_and(|r| {
            r.iter()
                .any(|x| x["key"] == json!(preflight) && x["body"] == json!("45 gates\n12 cases"))
        })
    });
    let (status, refused) = post(
        &sa,
        "/api/v1/mesh/reviews/withdraw",
        json!({"request": preflight, "session": "a1"}),
    );
    assert_eq!(status, 400, "only the asker withdraws: {refused}");
    let (status, withdrawn) = post(
        &sb,
        "/api/v1/mesh/reviews/withdraw",
        json!({"request": preflight, "session": "b1", "note": "clean"}),
    );
    assert_eq!(status, 200, "{withdrawn}");
    wait_until("A sees the withdrawal", Duration::from_secs(10), || {
        state(&sa)["reviews"].as_array().is_some_and(|r| {
            r.iter().any(|x| {
                x["key"] == json!(preflight)
                    && x["state"] == json!("withdrawn")
                    && x["result"] == json!("clean")
                    && x["answers"] == json!([])
            })
        })
    });

    // A says what it did; B reads it once, with its bytes, and the two digests still agree.
    let told = json!({"session": "a1", "subject": "disk prune", "text": "3 caches", "bytes": 4096});
    let (status, sent) = post(&sa, "/api/v1/mesh/notices", told.clone());
    assert_eq!(status, 200, "{sent}");
    let (status, refused) = post(&sa, "/api/v1/mesh/notices", told);
    assert_eq!(status, 400, "a second within the minute: {refused}");
    wait_until("B reads A's notice", Duration::from_secs(10), || {
        let there = sb.get("/api/v1/mesh/state?kind=notices").1;
        there["notices"].as_array().is_some_and(|n| {
            n.len() == 1 && n[0]["event"] == sent["event"] && n[0]["bytes"] == json!(4096)
        })
    });

    // A publishes its handover; B consumes it into its own handovers directory.
    a.fixture.write(
        ".ai/local/state/handovers/20260915T120000Z--feature-mesh--0123456--00000000000000aa.md",
        HANDOVER,
    );
    let (status, published) = post(&sa, "/api/v1/mesh/handovers", json!({"issue": "#184"}));
    assert_eq!(status, 200, "{published}");
    let handover = published["key"].as_str().unwrap().to_string();
    wait_until("B holds A's handover", Duration::from_secs(10), || {
        state(&sb)["handovers"]
            .as_array()
            .is_some_and(|h| h.iter().any(|x| x["id"] == json!(handover)))
    });
    let (status, consumed) = post(
        &sb,
        "/api/v1/mesh/handovers/consume",
        json!({"handover": handover, "session": "b1"}),
    );
    assert_eq!(status, 200, "{consumed}");
    let record = b.fixture.path(consumed["path"].as_str().unwrap());
    let text = std::fs::read_to_string(&record).expect("the consumed handover is a local record");
    assert!(text.contains("branch: feature/mesh"));
    assert!(text.contains("issue: \"#184\""));
    assert!(text.contains("# Next Action\nRender the machine tree."));
    assert!(
        !text.contains("/machine-a/repo\n"),
        "no path of A's disk is written on B"
    );
    wait_until("A sees that B consumed it", Duration::from_secs(10), || {
        state(&sa)["handovers"].as_array().is_some_and(|h| {
            h.iter().any(|x| {
                x["id"] == json!(handover)
                    && x["consumed_by"].as_array().is_some_and(|c| !c.is_empty())
            })
        })
    });

    // One state, two runtimes.
    wait_until("the digests agree", Duration::from_secs(10), || {
        state(&sa)["digest"] == state(&sb)["digest"]
    });

    // The command line answers from the same server the HTTP surface is.
    let (code, out, err) = run_in(
        &b.fixture.root(),
        &["mesh", "peers", "--format", "json"],
        "",
    );
    assert_eq!(code, 0, "{err}");
    let cli: Value = serde_json::from_str(&out).expect("mesh peers --format json is JSON");
    let http = sb.get("/api/v1/mesh/peers").1;
    assert_eq!(cli["runtime"], http["runtime"]);
    assert_eq!(cli["repository"], http["repository"]);
    assert_eq!(http["view"], json!("summary"), "the default is the summary");

    // The state's default answer is the summary too: bounded, closed by the whole fold's
    // digest; a filter narrows the full view and never changes that digest.
    let whole = state(&sb)["digest"].clone();
    let summary = sb.get("/api/v1/mesh/state").1;
    assert_eq!(summary["view"], json!("summary"));
    assert!(
        summary["state"].is_null(),
        "the summary does not carry the fold"
    );
    assert_eq!(summary["summary"]["digest"], whole);
    assert!(summary.to_string().len() < 16 * 1024);
    let nobody = sb
        .get("/api/v1/mesh/state?view=full&claims=live&session=nobody")
        .1;
    assert_eq!(nobody["state"]["claims"], json!([]));
    assert_eq!(nobody["state"]["sessions"], json!([]));
    assert_eq!(nobody["state"]["digest"], whole);
    let (status, refused) = sb.get("/api/v1/mesh/state?view=everything");
    assert_eq!(
        status, 400,
        "an unknown view is refused, not read as the default: {refused}"
    );
    let (code, _, _) = run_in(
        &b.fixture.root(),
        &[
            "mesh",
            "claim",
            "apps/majordomus-cli/src",
            "--session",
            "b2",
            "--format",
            "json",
        ],
        "",
    );
    assert_eq!(code, 10, "a refused claim exits 10 on the command line");
    let (code, out, err) = run_in(
        &b.fixture.root(),
        &["mesh", "verify", "--format", "json"],
        "",
    );
    let verified: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
    assert_eq!(code, 0, "mesh verify: {out}\n{err}");
    assert_eq!(verified["ok"], json!(true), "{verified}");
}

#[test]
fn runtimes_of_different_repositories_never_link_and_say_why() {
    // mesh-repository-isolation
    let x = Node::new();
    let y = Node::new();
    x.declare("repository-x", &[&x.key, &y.key], &[]);
    let sx = x.serve();
    y.declare("repository-y", &[&x.key, &y.key], &[&sx]);
    let sy = y.serve();

    wait_until("Y records X's refusal", Duration::from_secs(15), || {
        sy.get("/api/v1/mesh/cooperation").1["refused"]
            .as_array()
            .is_some_and(|r| {
                r.iter()
                    .any(|x| x["refusal"]["code"] == json!("repository_mismatch"))
            })
    });
    let (_, xs) = sx.get("/api/v1/mesh/cooperation");
    assert!(
        xs["refused"]
            .as_array()
            .is_some_and(|r| r.iter().any(|v| v["direction"] == json!("inbound")
                && v["refusal"]["code"] == json!("repository_mismatch"))),
        "X refused Y's hello: {xs}"
    );
    post(
        &sx,
        "/api/v1/mesh/claims",
        json!({"session": "x1", "scope": ["apps"]}),
    );
    std::thread::sleep(Duration::from_secs(HEARTBEAT * 3));
    assert!(
        peers(&sx).is_empty() && peers(&sy).is_empty(),
        "no cooperative relationship formed"
    );
    assert!(
        state(&sy)["claims"]
            .as_array()
            .is_some_and(|c| c.is_empty()),
        "nothing of X's repository reached Y"
    );
    // The same two machines serving the same repository do link.
    let z = Node::beside(&y);
    z.declare("repository-x", &[&x.key, &y.key], &[&sx]);
    let sz = z.serve();
    wait_until(
        "a runtime of the same repository links",
        Duration::from_secs(15),
        || connected(&sz) == 1,
    );
}

#[test]
fn a_reachable_but_untrusted_key_is_refused() {
    let a = Node::new();
    let stranger = Node::new();
    a.declare("one-repository", &[&a.key], &[]);
    let sa = a.serve();
    stranger.declare("one-repository", &[&a.key, &stranger.key], &[&sa]);
    let ss = stranger.serve();
    wait_until(
        "the stranger is refused as untrusted",
        Duration::from_secs(15),
        || {
            ss.get("/api/v1/mesh/cooperation").1["refused"]
                .as_array()
                .is_some_and(|r| r.iter().any(|x| x["refusal"]["code"] == json!("untrusted")))
        },
    );
    assert!(peers(&sa).is_empty(), "A linked nobody");
}

#[test]
fn a_killed_runtime_expires_and_its_restart_reconnects_as_the_same_runtime() {
    // mesh-liveness-expiry
    let a = Node::new();
    let b = Node::new();
    a.declare("one-repository", &[&a.key, &b.key], &[]);
    let sa = a.serve();
    b.declare("one-repository", &[&a.key, &b.key], &[&sa]);
    let sb = b.serve();
    wait_until("linked", Duration::from_secs(15), || {
        connected(&sa) == 1 && connected(&sb) == 1
    });
    let rb = runtime_of(&sb);

    let (status, claimed) = post(
        &sb,
        "/api/v1/mesh/claims",
        json!({"session": "b1", "scope": ["apps"]}),
    );
    assert_eq!(status, 200, "{claimed}");
    wait_until("A sees B's claim", Duration::from_secs(10), || {
        claims_in(&sa, "held").len() == 1
    });
    let (status, _) = post(
        &sa,
        "/api/v1/mesh/claims",
        json!({"session": "a1", "scope": ["apps/x"]}),
    );
    assert_eq!(status, 422, "B's live claim excludes A");

    // Crash B: no shutdown, no release.
    let killed_at = Instant::now();
    crash(sb);
    wait_until(
        "A expires B's link",
        Duration::from_secs(EXPIRY + 8),
        || {
            peers(&sa)
                .iter()
                .any(|p| p["runtime"] == json!(rb) && p["state"] == json!("expired"))
        },
    );
    wait_until(
        "B's claim expires at A",
        Duration::from_secs(EXPIRY + 8),
        || claims_in(&sa, "expired").len() == 1,
    );
    assert!(
        killed_at.elapsed() >= Duration::from_secs(EXPIRY - 1),
        "expiry is the declared expiry, not an instant guess"
    );
    let (status, reclaimed) = post(
        &sa,
        "/api/v1/mesh/claims",
        json!({"session": "a1", "scope": ["apps/x"]}),
    );
    assert_eq!(
        status, 200,
        "an expired lease no longer excludes: {reclaimed}"
    );

    // Restart B in the same checkout with the same key: the same runtime, a new instance.
    let sb = b.serve();
    assert_eq!(runtime_of(&sb), rb, "a restart is the same runtime");
    wait_until("B reconnects", Duration::from_secs(15), || {
        connected(&sa) == 1 && connected(&sb) == 1
    });
    let listed = peers(&sa);
    assert_eq!(listed.len(), 1, "no duplicate peer: {listed:?}");
    assert!(
        listed[0]["restarts"].as_u64().unwrap_or(0) >= 1,
        "{listed:?}"
    );
    // B's previous claim stays expired: a restart resurrects no ownership.
    wait_until(
        "the state converges after the restart",
        Duration::from_secs(10),
        || state(&sa)["digest"] == state(&sb)["digest"],
    );
    let at_b = state(&sb);
    let held: Vec<&Value> = at_b["claims"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["state"]["state"] == json!("held"))
        .collect();
    assert_eq!(held.len(), 1, "only A's new claim holds: {at_b}");
    assert_eq!(held[0]["key"], reclaimed["key"]);
}

#[test]
fn three_runtimes_in_a_line_converge_through_the_middle_without_loops() {
    // mesh-three-runtime-convergence
    let a = Node::new();
    let b = Node::new();
    let c = Node::new();
    let keys = [a.key.as_str(), b.key.as_str(), c.key.as_str()];
    a.declare("one-repository", &keys, &[]);
    c.declare("one-repository", &keys, &[]);
    let sa = a.serve();
    let sc = c.serve();
    b.declare("one-repository", &keys, &[&sa, &sc]);
    let sb = b.serve();
    wait_until("B links to both ends", Duration::from_secs(15), || {
        connected(&sb) == 2
    });
    assert_eq!(peers(&sa).len(), 1, "A links to B only");
    assert_eq!(peers(&sc).len(), 1, "C links to B only");

    post(
        &sa,
        "/api/v1/mesh/claims",
        json!({"session": "a1", "scope": ["apps"]}),
    );
    post(
        &sc,
        "/api/v1/mesh/claims",
        json!({"session": "c1", "scope": ["docs"]}),
    );
    wait_until(
        "C sees A's claim through B, and A sees C's",
        Duration::from_secs(15),
        || claims_in(&sc, "held").len() == 2 && claims_in(&sa, "held").len() == 2,
    );
    wait_until("three digests agree", Duration::from_secs(10), || {
        let d = state(&sa)["digest"].clone();
        d == state(&sb)["digest"] && d == state(&sc)["digest"]
    });
    // Each event once everywhere: two sessions opened and two claims, four events.
    for s in [&sa, &sb, &sc] {
        let events = s.get("/api/v1/mesh/events?limit=1000").1;
        assert_eq!(events["count"], json!(4), "{events}");
        // The journal as it stands now: `newest` answers its last events, in the same order,
        // and names the newest stamp, where the default page answers its first ones.
        let newest = s.get("/api/v1/mesh/events?limit=2&newest=true").1;
        assert_eq!(newest["count"], json!(2), "{newest}");
        assert_eq!(newest["events"][0], events["events"][2], "{newest}");
        assert_eq!(newest["events"][1], events["events"][3], "{newest}");
        assert_eq!(newest["lamport"], events["lamport"], "{newest}");
        let first = s.get("/api/v1/mesh/events?after=0&limit=2").1;
        assert_eq!(first["events"][0], events["events"][0], "{first}");
        // The default walk is by arrival: resumed from the cursor each page answers, it
        // returns the same four events, each once, whatever order they arrived in (I2733).
        let identity = |e: &Value| format!("{}/{}", e["stream"], e["seq"]);
        let mut walked = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let page = match &cursor {
                None => s.get("/api/v1/mesh/events?limit=1").1,
                Some(c) => s.get(&format!("/api/v1/mesh/events?limit=1&cursor={c}")).1,
            };
            cursor = Some(
                page["cursor"]
                    .as_str()
                    .expect("a cursor walk answers one")
                    .into(),
            );
            let list = page["events"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                break;
            }
            walked.extend(list.iter().map(identity));
        }
        let mut held: Vec<_> = events["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(identity)
            .collect();
        walked.sort();
        held.sort();
        assert_eq!(walked, held, "every event once over the walk");
    }

    // Quiet rounds carry nothing further: replication stopped rather than looping.
    let served = |s: &Served| {
        s.get("/api/v1/mesh/cooperation").1["counters"]["events_served"]
            .as_u64()
            .unwrap_or(0)
    };
    let sent = |s: &Served| {
        s.get("/api/v1/mesh/cooperation").1["counters"]["events_sent"]
            .as_u64()
            .unwrap_or(0)
    };
    let before = (served(&sa) + served(&sc), sent(&sb));
    std::thread::sleep(Duration::from_secs(HEARTBEAT * 4));
    assert_eq!(
        (served(&sa) + served(&sc), sent(&sb)),
        before,
        "no event travels twice"
    );
    // A runtime of the line can still be refused an overlapping claim held at the far end.
    let (status, _) = post(
        &sa,
        "/api/v1/mesh/claims",
        json!({"session": "a2", "scope": ["docs/MESH.md"]}),
    );
    assert_eq!(status, 422, "C's claim excludes A through B");
    // The Observatory follows this journal from a cursor (I2679): the newest page, then only
    // what was appended above the cursor, a duplicate delivery carries the same identity, and
    // a cursor this journal never reached is expired rather than answered empty.
    let newest = sa.get("/api/v1/observatory/events").1;
    assert_eq!(newest["active"], json!(true), "{newest}");
    let marks = newest["events"].as_array().cloned().unwrap_or_default();
    assert!(!marks.is_empty(), "{newest}");
    assert!(
        marks.iter().all(|m| m.get("body").is_none()),
        "a mark carries no body: {newest}"
    );
    let cursor = newest["cursor"].as_u64().expect("a cursor");
    let quiet = sa
        .get(&format!("/api/v1/observatory/events?after={cursor}"))
        .1;
    assert_eq!(
        (quiet["events"].clone(), quiet["expired"].clone()),
        (json!([]), json!(false)),
        "{quiet}"
    );
    post(
        &sa,
        "/api/v1/mesh/claims",
        json!({"session": "a3", "scope": ["site"]}),
    );
    let mut appended = Value::Null;
    wait_until(
        "the appended claim reaches the cursor",
        Duration::from_secs(10),
        || {
            appended = sa
                .get(&format!("/api/v1/observatory/events?after={cursor}"))
                .1;
            appended["events"].as_array().is_some_and(|e| !e.is_empty())
        },
    );
    assert!(appended["cursor"].as_u64().unwrap() > cursor, "{appended}");
    let again = sa
        .get(&format!("/api/v1/observatory/events?after={cursor}"))
        .1;
    assert_eq!(
        again["events"][0]["id"], appended["events"][0]["id"],
        "the same event, the same identity"
    );
    let lost = sa
        .get(&format!(
            "/api/v1/observatory/events?after={}",
            cursor + 1_000_000
        ))
        .1;
    assert_eq!(lost["expired"], json!(true), "{lost}");
    assert_eq!(lost["events"], json!([]), "{lost}");
}

#[test]
fn malformed_forged_and_future_link_messages_are_typed_refusals_over_http() {
    let a = Node::new();
    a.declare("one-repository", &[&a.key], &[]);
    let sa = a.serve();
    let code = |v: &Value| v["refusal"]["code"].as_str().unwrap_or("").to_string();

    let (status, reply) = post(&sa, HELLO_PATH, json!({"body": {"nope": 1}, "sig": ""}));
    assert_eq!(status, 200);
    assert_eq!(code(&reply), "malformed");

    let stranger = NodeIdentity::ephemeral().unwrap();
    let card = RuntimeCard {
        pk: stranger.public.public_key.clone(),
        runtime: "00000000000000ff".into(),
        instance: stranger.public.instance_id.as_str().into(),
        repo: "0".repeat(32),
        name: "stranger".into(),
        version: "9.9.9".into(),
        features: vec!["claims".into()],
        endpoints: vec![],
    };
    let hello = |min: u32, max: u32| Hello {
        proto_min: min,
        proto_max: max,
        card: card.clone(),
        nonce: majordomus_cli::mesh::link::fresh_token(),
        ts: majordomus_cli::mesh::protocol::now(),
        to: None,
    };
    let future = sign(
        &stranger,
        Domain::Hello,
        serde_json::to_value(hello(7, 9)).unwrap(),
    );
    let (_, reply) = post(&sa, HELLO_PATH, serde_json::to_value(&future).unwrap());
    assert_eq!(code(&reply), "protocol_unsupported");
    assert_eq!(reply["refusal"]["proto_max"], json!(1));

    let mut forged = sign(
        &stranger,
        Domain::Hello,
        serde_json::to_value(hello(1, 1)).unwrap(),
    );
    forged.body["card"]["name"] = json!("impostor");
    let (_, reply) = post(&sa, HELLO_PATH, serde_json::to_value(&forged).unwrap());
    assert_eq!(code(&reply), "signature");

    let wrong_repo = sign(
        &stranger,
        Domain::Hello,
        serde_json::to_value(hello(1, 1)).unwrap(),
    );
    let (_, reply) = post(&sa, HELLO_PATH, serde_json::to_value(&wrong_repo).unwrap());
    assert_eq!(code(&reply), "repository_mismatch");

    let (_, reply) = post(
        &sa,
        SYNC_PATH,
        serde_json::to_value(sign(
            &stranger,
            Domain::SyncRequest,
            json!({"link": "0".repeat(32), "counter": 1, "instance": "0".repeat(16), "marks": {}, "events": []}),
        ))
        .unwrap(),
    );
    assert_eq!(code(&reply), "unknown_link");

    let huge = format!(
        "{{\"body\":{{\"x\":\"{}\"}},\"sig\":\"\"}}",
        "y".repeat(1_100_000)
    );
    let (status, _, _) = sa.request("POST", HELLO_PATH, Some(&huge));
    assert_eq!(
        status, 413,
        "the transport bound refuses before the protocol reads"
    );

    // The runtime is still healthy after all of it.
    let (_, cooperation) = sa.get("/api/v1/mesh/cooperation");
    assert_eq!(cooperation["active"], json!(true));
    assert!(
        cooperation["counters"]["refused_in"]["malformed"]
            .as_u64()
            .unwrap_or(0)
            >= 1
    );
}

#[test]
fn two_worktrees_of_one_machine_are_two_runtimes_under_one_key() {
    let a = Node::new();
    let b = Node::beside(&a);
    a.declare("one-repository", &[&a.key], &[]);
    let sa = a.serve();
    b.declare("one-repository", &[&a.key], &[&sa]);
    let sb = b.serve();
    wait_until("the two checkouts link", Duration::from_secs(15), || {
        connected(&sa) == 1 && connected(&sb) == 1
    });
    let (ra, rb) = (runtime_of(&sa), runtime_of(&sb));
    assert_eq!(ra[..32], rb[..32], "one machine, one node key");
    assert_ne!(ra, rb, "two checkouts, two runtimes");
    assert_eq!(peers(&sa)[0]["local"], json!(true));
    let (status, _) = post(
        &sa,
        "/api/v1/mesh/claims",
        json!({"session": "wt1", "scope": ["site"]}),
    );
    assert_eq!(status, 200);
    wait_until(
        "the sibling checkout sees the claim",
        Duration::from_secs(10),
        || claims_in(&sb, "held").len() == 1,
    );
    let (status, _) = post(
        &sb,
        "/api/v1/mesh/claims",
        json!({"session": "wt2", "scope": ["site/content"]}),
    );
    assert_eq!(
        status, 422,
        "a claim in one worktree excludes the other worktree's session"
    );
}

/// One runtime on its own: a session opened from the command line carries the client
/// process it names, by pid or found by `auto`, and `mesh events --cursor` resumes the walk
/// exactly after the page that cursor closed. A cursor the walk cannot take is refused.
#[test]
fn the_command_line_names_its_client_and_resumes_the_event_walk_from_a_cursor() {
    let a = Node::new();
    a.declare("one-repository", &[&a.key], &[]);
    let sa = a.serve();
    let root = a.fixture.root();

    // this test's own process is the client: alive, and on this machine
    let pid = std::process::id().to_string();
    for (session, client) in [("named", pid.as_str()), ("found", "auto")] {
        let (code, out, err) = run_in(
            &root,
            &[
                "mesh",
                "session",
                "open",
                "--session",
                session,
                "--client-pid",
                client,
                "--format",
                "json",
            ],
            "",
        );
        assert_eq!(code, 0, "mesh session open {session}: {out}\n{err}");
    }
    let sessions = state(&sa)["sessions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let named = sessions
        .iter()
        .find(|s| s["info"]["session"] == json!("named"))
        .unwrap_or_else(|| panic!("the named session is held: {sessions:?}"));
    assert_eq!(named["info"]["client_pid"], json!(std::process::id()));
    assert!(named["info"]["client_started"].is_string(), "{named}");
    assert!(
        sessions
            .iter()
            .any(|s| s["info"]["session"] == json!("found")),
        "{sessions:?}"
    );

    // the first page, one event long, and the rest resumed from its cursor
    let (status, first) = sa.get("/api/v1/mesh/events?limit=1");
    assert_eq!(status, 200, "{first}");
    let cursor = first["cursor"].as_str().expect("a cursor walk answers one");
    let (code, out, err) = run_in(
        &root,
        &["mesh", "events", "--cursor", cursor, "--format", "json"],
        "",
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let rest: Value = serde_json::from_str(&out).expect("mesh events --format json is JSON");
    let all = sa.get("/api/v1/mesh/events?limit=1000").1;
    assert_eq!(
        rest["count"].as_u64().unwrap() + 1,
        all["count"].as_u64().unwrap(),
        "every event but the first page's: {rest}"
    );
    assert!(
        !rest["events"]
            .as_array()
            .unwrap()
            .contains(&first["events"][0]),
        "{rest}"
    );

    // two walks at once, a cursor that is not one, and one another run issued
    let (status, both) = sa.get(&format!("/api/v1/mesh/events?after=0&cursor={cursor}"));
    assert_eq!(status, 400, "{both}");
    assert!(both.to_string().contains("two different walks"), "{both}");
    let (status, malformed) = sa.get("/api/v1/mesh/events?cursor=nope");
    assert_eq!(status, 400, "{malformed}");
    let (instance, arrival) = cursor.split_once(':').unwrap();
    let other = if instance == "0000000000000000" {
        "1111111111111111"
    } else {
        "0000000000000000"
    };
    let (status, stale) = sa.get(&format!("/api/v1/mesh/events?cursor={other}:{arrival}"));
    assert_eq!(status, 422, "a cursor of another run is refused: {stale}");
}
