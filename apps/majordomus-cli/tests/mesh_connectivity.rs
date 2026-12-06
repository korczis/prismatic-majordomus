//! A link names its path (I3187), between real processes over real TCP: two `majordomus
//! serve` processes, each with its own checkout and node identity, one seeded with the
//! other's address. The dialer's link to the answerer carries the endpoint candidates with
//! their source, the dial attempts with outcome and latency, the endpoint chosen and the rule
//! that chose it; the answerer's link says the peer dialed it. Every surface shows it from the
//! one declaration (`mesh.peers` over HTTP, the command line, `/ui/mesh`), and the path is a
//! local observation: the two runtimes hold different paths and one state digest.
//!
//! The intent `an-authorised-node-connects-from-anywhere` names this file as the test of its
//! criterion `path-is-explained`.

mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::{run_in, Fixture, Served};
use serde_json::{json, Value};

use majordomus_cli::mesh::identity::NodeIdentity;

struct Node {
    fixture: Fixture,
    state: PathBuf,
    key: String,
    name: String,
}

impl Node {
    fn new() -> Self {
        let fixture = Fixture::new();
        let state = fixture.parent().join("xdg-state");
        let identity = NodeIdentity::load_or_create(&state.join("majordomus").join("node.json"))
            .expect("a node identity");
        Node {
            fixture,
            state,
            key: identity.public.public_key.clone(),
            name: identity.public.display_name.clone(),
        }
    }

    fn declare(&self, allow: &[&str], seeds: &[&Served]) {
        let mut yaml = String::from(
            "schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\nmulticast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: deny_unknown\n  allow:\n",
        );
        for key in allow {
            yaml.push_str(&format!("    - {key}\n"));
        }
        yaml.push_str(
            "cooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 4\n  repository: one-repository\n",
        );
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

/// The link of the one remote runtime in a `mesh.peers` answer.
fn remote_link(tree: &Value) -> Value {
    tree["machines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["local"] == json!(false))
        .flat_map(|m| m["runtimes"].as_array().cloned().unwrap_or_default())
        .find_map(|r| r.get("link").cloned())
        .unwrap_or(Value::Null)
}

fn connected(s: &Served) -> bool {
    remote_link(&s.get("/api/v1/mesh/peers").1)["state"] == json!("connected")
}

#[test]
fn test_mesh_connectivity_names_the_path() {
    let a = Node::new();
    let b = Node::new();
    a.declare(&[&a.key, &b.key], &[]);
    let sa = a.serve();
    b.declare(&[&a.key, &b.key], &[&sa]);
    let sb = b.serve();
    wait_until(
        "both runtimes hold a connected link",
        Duration::from_secs(20),
        || connected(&sa) && connected(&sb),
    );

    // The dialer: the seed is the one candidate, declared, dialed once, chosen as the only one.
    let tree = sb.get("/api/v1/mesh/peers").1;
    let path = &remote_link(&tree)["connectivity"];
    assert_eq!(path["chosen"], json!(sa.address), "{path}");
    assert_eq!(path["rule"], json!("only"), "{path}");
    assert!(
        path["reason"]
            .as_str()
            .unwrap_or("")
            .contains("the one live candidate (seed)"),
        "{path}"
    );
    let candidate = &path["candidates"][0];
    assert_eq!(candidate["endpoint"], json!(sa.address));
    assert_eq!(candidate["source"], json!("seed"));
    assert!(candidate["observed_at"].is_string(), "{candidate}");
    assert!(
        candidate.get("expires_at").is_none(),
        "a declared seed does not expire"
    );
    let attempt = path["attempts"]
        .as_array()
        .and_then(|a| a.last())
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(attempt["endpoint"], json!(sa.address), "{path}");
    assert_eq!(attempt["outcome"], json!("linked"), "{path}");
    assert!(attempt["latency_ms"].is_u64(), "{attempt}");

    // The answerer was dialed: it says so instead of inventing a path.
    let answered = sa.get("/api/v1/mesh/peers").1;
    let inbound = &remote_link(&answered)["connectivity"];
    assert_eq!(inbound["rule"], json!("inbound"), "{inbound}");
    assert!(inbound.get("chosen").is_none(), "{inbound}");

    // A local observation: two different paths, one state digest.
    wait_until("the digests agree", Duration::from_secs(10), || {
        let (x, y) = (
            sa.get("/api/v1/mesh/peers").1,
            sb.get("/api/v1/mesh/peers").1,
        );
        x["digest"].is_string() && x["digest"] == y["digest"]
    });
    let state = sb.get("/api/v1/mesh/state?view=full").1;
    assert!(
        !state.to_string().contains("connectivity"),
        "the path is never part of the folded state"
    );

    // The command line prints the same path from the same declaration.
    let (code, out, err) = run_in(&b.fixture.root(), &["mesh", "peers"], "");
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(&format!("path     {} only:", sa.address)),
        "{out}"
    );
    assert!(
        out.contains(&format!("candidate {} seed observed", sa.address)),
        "{out}"
    );
    assert!(out.contains("declared"), "{out}");
    let (code, json_out, err) = run_in(
        &b.fixture.root(),
        &["mesh", "peers", "--format", "json"],
        "",
    );
    assert_eq!(code, 0, "{err}");
    let cli: Value = serde_json::from_str(&json_out).expect("JSON");
    assert_eq!(
        remote_link(&cli)["connectivity"]["chosen"],
        json!(sa.address)
    );

    // And /ui/mesh draws it in the inspector of the machine it reaches.
    let (status, _, html) = sb.request("GET", &format!("/ui/mesh?node={}", a.name), None);
    assert_eq!(status, 200);
    assert!(html.contains("How it is reached"), "{html}");
    assert!(
        html.contains(&format!("{} (chosen: only)", sa.address)),
        "{html}"
    );
}
